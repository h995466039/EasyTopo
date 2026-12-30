# M0 桌面工作台实现说明

`apps/desktop` 提供 EasyTopo M0 的纯 CPU Iced 桌面窗口。普通模式用于打开样本或 `.topo.json` 并交互查看，基准模式复用同一套读盘、校验、布局、场景构建、投影、图块栅格化、Canvas 绘制和输入处理路径。实现只启用 Iced 的 `tiny-skia`、`thread-pool`、`image-without-codecs`、`canvas` 和 `advanced-shaping` 特性，不包含 `iced_wgpu`、`wgpu`、`metal`、`glutin`、`glow` 或 `ash`。

## 模块分层

| 模块 | 职责 |
| --- | --- |
| `cli.rs` | 解析 `--file`、`--bench-*` 和 `--smoke-exit-ms`，校验冷/暖模式约束 |
| `pipeline.rs` | 读盘、SHA-256、信息包校验、布局、`Scene` 构建、分组后代解析和组框计算 |
| `worker.rs` | 四个 CPU 图块 worker、内容键去重、96 个 inflight 上限、取消和结果回收 |
| `canvas.rs` | Iced Canvas 绘制、图块合成、标签、组框、选区/悬停、拖动动态层和缩放预览 |
| `replay.rs` | 60 Hz 轨迹采样、缩放锚点、`InputFrameTracker`、JSONL 记录类型和协议判断 |
| `app.rs` | 窗口与 Canvas 生命周期、普通交互和完整 benchmark 状态机 |

## 线程模型与图块管线

- `TilePool` 启动 4 个 CPU 线程，worker 使用 `tiny-skia` 独立栅格化图块。
- 调度器以 `TileContentKey` 去重，同一内容键只保留一个 inflight 任务。
- inflight 队列上限为 96，超过上限时等待现有任务回收，避免小内存机器上无界堆积。
- 取消通过共享原子代次与取消令牌传播，切换文件、重置轨迹或提交拖动位置时会取消旧任务。
- 主线程在 `handle_tick` 和 `handle_frame` 中回收结果，写入 `TileCache`、构造 `image::Handle` 并更新 Canvas 模型。
- `TileCache` 保存原始 RGBA 数据，缓存命中时直接复用，未命中时回到 CPU worker 栅格化。

## 普通交互

- 启动参数提供文件时自动打开，否则显示空态和“打开文件 / 打开样本”入口。
- 顶栏支持打开文件、打开样本、适应全图、100%、放大和缩小。
- 滚轮缩放先更新 `zoom_preview`，停止滚轮 180 ms 后提交正式投影并刷新图块。
- 空格加左键或中键拖动平移。左键拖动节点提交 `Scene::update_positions`，拖动组标题移动组内全部后代节点。
- 拖动开始时把移动节点写入 `ProjectionConfig::drag_excluded_nodes`，静态图块排除这些节点及关联链路，Canvas 动态绘制临时位置。
- 提交拖动位置时调用 `PositionUpdateReport` 的世界脏矩形失效缓存，重建组框和标签，并请求新的可见图块。
- 图层面板可切换物理、L2 和 L3 图层，切换后重建投影、标签和图块。
- 选择节点、链路、端口、聚合或组时更新右栏检查器，点击左栏组条目可定位并高亮该组。

### 手势简化

交互手势进行期间，`rebuild_labels` 保留 `Focused`、`Selected`、`Hovered` 和 `Abnormal` 标签，隐藏普通标签。`CanvasModel::simplify_gesture` 同时隐藏未选中的组框和组标题，避免在 3000 节点、180 个组的 D3 夹具上每帧绘制大量文字和圆角路径。单节点拖动仍绘制一个选中节点标签，组拖动保留选中组标题。

拖动动态边只绘制端点之间的直线，自环保留原始小环几何。拖动静态选区环被关闭，避免原位置残影，动态层负责移动节点轮廓和选中环。

手势结束后，平移释放、缩放提交、取消预览或拖动提交都会重建完整标签和组框，增加状态代次并等待下一帧。`ClearTrack` 从最后一个输入时刻开始计时，直到最终投影的可见图块就绪且 Canvas 写入对应 `drawn_ready_revision` 与 `drawn_projection_generation`，因此 clear recovery 包含恢复完整标签和静态图块的成本。

每条轨迹的 `simplification` 保持与最终投影的 `simplification_reasons` 一致，满足 Runner 校验。新增附加字段 `gesture_simplification` 记录手势期简化原因，取值为：

- 平移和缩放：`normal_labels_hidden+group_boxes_hidden`
- 节点拖动和组拖动：`normal_labels_hidden+group_boxes_hidden+drag_exclusion+dynamic_straight_links`

## 基准状态机

基准流程按以下阶段推进：

1. 后台加载文件，记录读盘、校验、布局和场景构建耗时。
2. 等待 Canvas 尺寸和目标窗口尺寸稳定，用 `Camera::fit_all` 创建首屏投影并记录 `first_projection`。
3. 请求并等待全部可见图块就绪，记录 `first_tiles`。
4. 等待 Canvas 实际绘制首屏，记录 `first_draw_and_submit_proxy`。
5. 通过当前投影的拾取几何找到目标节点或聚合表示，走真实按下/释放路径选择，等待覆盖选区的下一帧，记录 `probe_click_to_frame_proxy` 和 `open_command_to_first_interactive_ms`。
6. 若提供截图目录，调用 `window::screenshot` 保存 PNG 和摘要 JSON。
7. 每条轨迹开始前重建 `Scene`，清空图块缓存、Handle 缓存、选区、悬停、拖动和预览，相机设为 100% 并对准目标节点或组标题。
8. 按 `k = 0..samples_expected - 1` 处理到期样本，`t = k / 60`，`s = sin(2πt / 5)`。
9. 轨迹结束后进入 `ClearTrack`，等待最终投影、图块和 Canvas 绘制全部就绪。
10. 追加一行 `m0-bench-1` JSON，执行 `write_all`、`flush` 和 `sync_data`。

暖模式在同一进程内逐轮运行。每轮写出后调用 `clear_loaded_state` 清空信息包、`Scene`、缓存、选区、相机和预览，等待空场景帧绘制完成，再重新读盘进入下一轮。`round_index` 从 `--bench-round-index` 递增。

## 窗口尺寸

macOS 普通模式保留系统标题栏，请求 1440×974 以抵消标题栏高度。基准模式使用 `decorations: false` 的 borderless 软件窗口，请求内容区 1440×900，同时设置最小内容尺寸 1440×900，避免 macOS 按 Dock 可见区域压缩窗口。当前实测值为：

- 内容逻辑尺寸 1440×900
- 物理尺寸 2880×1800
- DPI scale factor 2.0
- Canvas 逻辑尺寸 904×820

`bench_window_target_ready` 会检查内容尺寸、Canvas 尺寸和 macOS 下 DPI scale，并写入每轮 `window` 字段。基准记录不接受把 1440×815 当作 1440×900。

## CLI 与 JSONL 契约

普通模式：

```sh
desktop [--file <path>] [--bench-capture-dir <dir>] [--smoke-exit-ms <ms>]
```

基准模式：

```sh
desktop --file <path> --bench-mode cold|warm --bench-runs <n> \
  --bench-round-index <k> --bench-set <SET> --bench-output <jsonl> \
  [--bench-capture-dir <dir>] \
  [--bench-tracks pan,zoom,node_drag,group_drag] \
  [--bench-seconds <seconds>]
```

`cold` 只允许 `--bench-runs 1`。缩短轨迹只用于开发诊断，`standard_protocol` 会保持为 `false`。JSONL 顶层使用 `schema_version: "m0-bench-1"`，包含 `window`、`startup`、`tracks`、`diagnostics`、`fixture_path`、`fixture_sha256` 和 `capture`。轨迹包含输入计数、pending/unresponsive/timeout、帧观测序列、输入延迟、clear recovery、缓存命中与字节变化、图块栅格化耗时与 p95、dirty tile ratio、初始/最终投影和简化状态。

`presentation_proxy` 固定为：

```text
iced_frame_observed_after_draw_and_present_call; not platform scanout
```

`window::frames()` 消息在 Iced `RedrawRequested` 的界面更新、绘制和软件 compositor `present` 调用返回后的应用侧 `update` 中记录。它代表软件提交侧代理，不能证明 WindowServer 扫描输出。

## 帧节奏定位

当前实现没有在 `drawn_revision` 上人为隔帧消费输入。`CanvasProgram::draw` 每帧写入当前 `model.revision`，`InputFrameTracker::observe_frame` 消费所有 `target_revision <= drawn_revision` 的待处理输入。

D3 0.5 秒短回放中，4 ms 定时 tick 会把多个到期样本合并到同一输入时刻，`inputs_merged` 达到 16 至 20。一次 `window::frames()` 观测通常覆盖多个已绘制 revision，例如从 17 跳到 20 或从 27 跳到 32，说明不存在“每两帧才更新一次 `drawn_revision`”的额外滞后。

帧间隔仍约为 28 至 69 ms，主要来自 Iced 全窗软件合成与 Canvas 重绘。平移命中缓存时约 28 至 39 ms，缩放预览需要缩放绘制 64 张图块，节点与组拖动需要叠加动态层，D3 提交后还会栅格化 64 至 112 张图块。临时帧追踪显示 `window::frames()` 消息在事件循环中排队，单个 `RedrawRequested` 事件到应用处理时刻的年龄可达到 50 至 130 ms。保留真实结果，不以伪造帧消息或绕过 `window::frames()` 的方式压缩指标。

## 验证记录

本轮已执行以下验证：

| 命令 | 结果 |
| --- | --- |
| `cargo fmt -p desktop -- --check` | 通过 |
| `cargo check -p desktop --locked` | 通过 |
| `cargo test -p desktop --locked` | 11 个单元测试全部通过 |
| `cargo clippy -p desktop --all-targets --locked --no-deps -- -D warnings` | 通过 |
| `cargo build --release -p desktop --locked` | 通过 |
| `cargo tree --locked -p desktop --target aarch64-apple-darwin -e normal,build,features` 精确过滤 GPU 包 | 0 个匹配 |
| `target/release/topo-bench replay --sets D3 --runs 1 --modes cold --tracks pan,zoom,node_drag,group_drag --seconds 0.25 ...` | 1 轮完成，0 失败 |

真实窗口冒烟产物位于 `artifacts/m0/desktop_smoke/`：

| 产物 | 结果摘要 |
| --- | --- |
| `sample-pan.jsonl` | SAMPLE 0.25 秒平移，首屏交互 334.5 ms，clear recovery 35.1 ms |
| `sample-tracks.jsonl` | SAMPLE 四轨迹，首屏交互 297.4 ms，四轨迹均无超时，clear recovery 33.6 至 70.4 ms |
| `d3-pan.jsonl` | D3 0.5 秒平移，首屏交互 308.3 ms，clear recovery 38.3 ms |
| `d3-tracks.jsonl` | D3 四轨迹，首屏交互 348.8 ms，首屏 3000 节点/9000 链路/26 聚合，组拖动移动 100/100，四轨迹 clear recovery 38.2 至 81.8 ms |
| `sample-warm.jsonl` | SAMPLE 暖模式 2 轮，round 3 和 round 4，同进程追加两行，逐轮清空缓存并重建场景，全部无超时 |

D3 四轨迹 0.5 秒短测的 p95 帧间隔与输入延迟为平移约 39.7/39.5 ms、缩放约 64.3/64.1 ms、节点拖动约 59.2/60.3 ms、组拖动约 69.2/71.8 ms。该数据属于 `standard_protocol=false` 的开发诊断，不能替代默认 15 秒、20 轮的正式 Runner 数据。

## 已知限制

- 纯 CPU Iced 软件窗口在 2880×1800 物理画布上仍以约 20 至 30 FPS 合成，缩放预览与大规模拖动未达到 60 FPS。
- `window::frames()` 只能证明提交侧调用完成，不能证明显示器实际扫描输出。
- 图块栅格化并行在 CPU worker，最终图块合成与文字栅格化仍在主线程完成。
- 当前标签与组框为 M0 原型布局，后续 UI 增强会扩展视图切换、组网识别、事故爆炸半径和依赖层级功能。
