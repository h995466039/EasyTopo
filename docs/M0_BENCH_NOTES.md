# EasyTopo M0 Benchmark Runner Notes

`apps/topo-bench` 是 M0 的基准夹具生成与桌面回放编排工具。它与
`apps/desktop` 只通过命令行参数、stdout/stderr 日志和 `m0-bench-1` JSONL
契约耦合，不依赖 `topo-render` 的内部 API。

## Commands

### Fixtures

```sh
cargo run --release -p topo-bench -- generate \
  --seed 42 --sets D3,D10 --out /tmp/easytopo-bench-fixtures
```

- `--seed` 默认 `42`。
- `--sets` 默认 `D3,D10`，支持 `D3`、`D10`、`D50`。
- `--out` 默认 workspace 的 `fixtures/bench`。
- 集合文件和 `manifest.json` 复用 `topo_fixtures::generate` 与
  `build_manifest`。
- 已存在且字节完全相同的集合文件保持不动。已存在但内容不同，或 manifest
  语义不同的目标会整体拒绝，不会覆盖已有夹具。
- 输出摘要包含每个集合的节点/链路/组数量、字节数、SHA-256、写入状态和
  manifest 的磁盘 SHA-256。

### Replay

```sh
cargo run --release -p topo-bench -- replay \
  --sets D3,D10 --runs 20 --modes cold,warm \
  [--fixtures fixtures/bench] \
  [--desktop-bin target/release/desktop] \
  [--out target/topo-bench] \
  [--tracks pan,zoom,node_drag,group_drag] \
  [--seconds 15] \
  [--round-timeout-seconds 105] \
  [--bench-capture-dir <dir>]
```

`--seconds` 必须位于 `(0, 600]`，`--round-timeout-seconds` 必须位于
`(0, 3600]`。CLI 解析与回放入口共用这些上限。

默认 desktop 路径是 workspace 根的 `target/release/desktop`。找不到时命令
失败并提示先执行：

```sh
cargo build --release -p desktop
```

回放开始前会用严格 JSON 解析读取 `manifest.json`，核验每个目标夹具的字节数和
SHA-256。任一夹具摘要不匹配时会在启动 desktop 前失败。Runner 还会记录 manifest
的 generator version、seed 和标准夹具判定结果。

## Desktop Invocation

### Cold

每轮启动一个新进程：

```text
desktop --file <fixture>
  --bench-mode cold --bench-runs 1 --bench-round-index <r>
  --bench-set <SET> --bench-output <out/desktop/SET-cold/round-rrrrr.jsonl>
  --bench-tracks <csv> --bench-seconds <seconds>
  [--bench-capture-dir <dir>]
```

### Warm

每份集合启动一个进程：

```text
desktop --file <fixture>
  --bench-mode warm --bench-runs <N> --bench-round-index 0
  --bench-set <SET> --bench-output <out/desktop/SET-warm/rounds.jsonl>
  --bench-tracks <csv> --bench-seconds <seconds>
  [--bench-capture-dir <dir>]
```

Warm desktop 必须逐轮追加、flush 一行 JSON。Runner 每 10 ms 检查输出文件的
新换行。只有当新行通过严格 JSON 解析、完整契约校验且 `failures` 为空，并且
`round_index` 严格等于期望的下一轮序号时，Runner 才把下一轮 wall deadline
重置为 `round_timeout`。因此，合法逐轮输出可以让总进程时长超过单个
round timeout；空行、坏 JSON、截断行、契约错误、重复或乱序轮次都不会续期。

`--bench-capture-dir <base>` 先创建 `<base>`，再为每次启动传入隔离目录：
cold 为 `<base>/<SET>/cold/round-<r:05>`，warm 为 `<base>/<SET>/warm`。
cold 每轮独享 round 目录，desktop 在该目录内写入
`round-<r:05>.png`/`round-<r:05>-summary.json`；warm 单进程共享
`<SET>/warm`，靠同名的 round 文件隔离各轮。报告
`protocol.bench_capture_dir` 记录 `<base>`。

## Timeout and Failure Policy

默认单轮 wall timeout：

```text
round_timeout_ms = ceil((seconds * tracks.len() + 45) * 1000)
```

`--round-timeout-seconds` 可覆盖该值。报告在 `protocol.round_timeout_ms`
记录最终值，并记录来源是 default 还是 override。`--seconds` 上限为 600 秒，
`--round-timeout-seconds` 上限为 3600 秒；CLI 与回放入口执行相同上限。未显式
指定 timeout 时，默认值也必须不超过 3600 秒；在四条标准轨迹且
`seconds <= 600` 时，默认值最大为 2445 秒。

- Cold 从进程启动计时到单轮 deadline。
- Warm 从进程启动开始计时，只有出现通过严格解析和完整契约校验、且
  `round_index` 严格按序递增的完整 JSONL 行时才把 deadline 重置。
- 超时先向 Runner 创建的进程组发送 `SIGTERM`，等待 1.5 s，再发送
  `SIGKILL`，从而同时终止 desktop 的后代进程。
- 进程崩溃、非零退出、信号退出、空输出、损坏 JSON、末行缺换行、缺字段、
  缺少请求轨迹、fixture 摘要不符、未响应输入、输入/帧超时、清晰恢复超时、
  命中失败和探针失败都会让对应轮次失败。
- 不重跑、不补轮、不删除失败轮。`completed_rounds + failed_rounds` 始终等于
  `expected_rounds`。
- Cold 若桌面已写出可校验记录但随后非零退出，记录仍写入 `raw/`，附
  `runner.status = "failed"` 与失败原因，并同时写入 `failures/`。
- Warm 若前几轮已完整写出、后续轮损坏或进程失败，前面可校验记录仍保留，
  失败和未执行轮次逐轮写入 `failures/` 与 `report.json`。
- 损坏、空行、截断或其他非法 JSONL 原始输出完整保留在 `desktop/`，并在
  failure/report 中以 `invalid_jsonl` 或 `incomplete_jsonl` 报告；这些行不会
  被忽略，也不会续期 Warm deadline。失败元数据写入
  `failures/<set>-<mode>.jsonl`。无法通过严格解析的内容不会冒充 raw 记录。
- 缺失指标写 `null`，不填零。聚合时 `count` 只计实际存在的数值。

## Process Sampling

Runner 每 50 ms 尝试采样一次 desktop 进程树；若一次循环延迟超过采样周期，
下一次尝试目标重置为当前时刻后 50 ms。每次成功尝试从根 PID 递归收集所有
后代，并把各进程的 RSS 相加；失败的尝试不写入样本，也不推进 CPU 归一化基线。

- RSS 来源：`sysinfo::Process::memory()`，单位 bytes。
- CPU 来源：每次刷新读取各当前 PID 的 `accumulated_cpu_time()` 毫秒增量并求和。
  首次成功样本只建立基线并记 0；后续样本除以当前 `Instant` 与上一次成功样本
  `Instant` 的真实间隔，不使用固定 50 ms 或计划采样时点。中途缺失的尝试不更新
  基线，恢复后的样本因此覆盖整个间隔。这里不使用
  `sysinfo::Process::cpu_usage()`，避免 macOS `MINIMUM_CPU_UPDATE_INTERVAL`
  让 50 ms 样本复用过期的 CPU 百分比。
- `cpu_percent` 是全部逻辑核口径：进程树 CPU 时间增量 / wall 时间增量 /
  逻辑核数，范围通常为 0..100。
- `cpu_percent_single_core_equivalent` 保留单核等效口径，多线程时可超过 100。
- 原始样本写入 `process/<set>-<mode>.jsonl`，包含时间戳、RSS、两种 CPU 口径、
  PID 列表和进程数。
- Cold 的 raw `process` 字段以 `association = "process_lifetime"` 汇总该轮专用
  进程的完整生命周期样本。
- Warm 的 raw `process` 字段按桌面记录的
  `round_started_unix_ms..=round_finished_unix_ms` 闭区间匹配样本，并记录
  `association = "round_started_unix_ms..=round_finished_unix_ms"`、窗口、样本数、
  峰值和样本文件引用。
- 若 warm 某轮窗口内没有样本，峰值保持 `null` 并把该轮记为
  `missing_process_samples`。
- 根进程缺席时会记录
  `root process <pid> was missing during process-tree sample` 和每次缺失尝试的
  epoch 毫秒时间 `sampling_error_times_unix_ms`。一次缺失只有在同一次采样循环内
  `try_wait` 立即确认进程以 0 正常退出时才豁免；进程仍运行、异常退出或
  `try_wait` 失败都会记录该时刻。已经记录的错误不会被后续成功采样或正常退出
  清除。
- Cold 的采样错误会使该轮失败，即使进程最终以 0 退出。`process.sampling_error`
  保留错误文本，`process.sampling_error_times_unix_ms` 与失败原因中的
  `process_sampling_error: ...; sampling_error_times_unix_ms=[...]` 标注缺失时刻。
- Warm 的采样错误按时间戳归入所有包含该时刻的
  `round_started_unix_ms..=round_finished_unix_ms` 闭区间轮次，各轮分别保留
  排序后的时间列表并使该轮失败。没有时间戳或未命中任何已知轮窗的错误进入
  进程级回退：进程级原因并入首个没有有效记录的轮次；若所有轮次都有有效记录，
  则并入最后一轮。该归属轮之后尚未运行的轮次记为
  `not_run_after_timeout`（超时）或 `not_run_after_process_failure`。

## Validation

JSON 与 JSONL 使用严格解析。UTF-8 BOM、非法 UTF-8、重复对象键、尾随数据和
非有限数都会失败；空行或仅含空白字符的行也视为 `invalid_jsonl`，不会被跳过。

每条桌面 JSONL 记录至少核验：

- `schema_version == "m0-bench-1"`。
- `presentation_proxy == "iced_frame_observed_after_draw_and_present_call; not platform scanout"`；
  缺失或不同值会失败。
- `set`、`mode` 和 `round_index` 与当前场景/轮次一致。
- `fixture_sha256` 与 manifest 和实际文件 SHA-256 一致。
- `window` 的内容逻辑尺寸接近 1440×900、画布逻辑尺寸接近 904×820，且
  physical 尺寸与 `scale_factor` 自洽。
- `startup` 的 `open_command_to_first_interactive_ms`、8 个固定
  `phases_ms` 键和 `probe` 字段完整；probe 的 sample IDs、member count、
  expected/hit 状态相互一致，`hit_kind == "none"` 或伪造的 `hit_ok` 会失败。
- 启动投影的计数完整，且满足非空场景、可见节点/聚合成员、可见链路和可见
  瓦片等不变量。
- 请求的每个 track 都存在且唯一。`duration_ms` 必须与请求的
  `seconds * 1000` 一致，允许误差为
  `max(expected_ms * 0.01, 50 ms)`；例如请求 0.1 秒时，1 ms 会被拒绝为
  `duration_mismatch`，该完整记录保留为失败轮次。
- `samples_expected` 必须等于 `round(seconds * 60) + 1`。请求 seconds 先在
  `(0, 600]` 内校验，浮点转整数检查有限性、整数值和 `u64` 上界，再使用
  checked addition，最大值为 36001，不会上溢或回绕。
- 全部输入计数及 `inputs_total`/`valid`/`no_change`/`effective`/`merged`/
  `unresponsive` 的守恒关系符合契约。
- `frame_observed_ms`、`frame_intervals_ms` 和 `input_latencies_ms` 的长度与
  `effective_frame_count` 一致，帧观测时间单调，timeout 计数不越界。
- clear recovery、hit、成员移动、最终 zoom、缓存、瓦片栅格化、dirty ratio、
  简化状态，以及 `initial_projection` / `final_projection` 的固定字段和
  不变量一致。
- `diagnostics` 必须是数组，且每个元素都是对象。

允许桌面附加字段，Runner 原样保留，并添加：

- `process`：Runner 进程采样摘要与原始样本引用。
- `runner`：`m0-bench-runner-1` 状态和失败原因。

## Outputs

```text
<out>/
  raw/<set>-<mode>.jsonl
  process/<set>-<mode>.jsonl
  failures/<set>-<mode>.jsonl
  desktop/<set>-<mode>/...
  logs/<set>-<mode>*.stdout.log
  logs/<set>-<mode>*.stderr.log
  report.json
  report.md
```

`report.json` 的 schema 是 `m0-report-1`，包含：

- 生成时间、CPU 型号/逻辑核/内存/OS/架构、1 分钟系统负载、尽力采集的热状态、
  PingFang/Noto 字体候选路径存在性、desktop 路径/大小/SHA-256、fixture
  manifest 路径/SHA-256/generator/seed/标准状态、各使用夹具的路径/字节数/
  SHA-256、`Cargo.lock` 路径/SHA-256 以及 Rust/Cargo 版本。
- 协议参数、`standard_protocol`、`standard_protocol_reasons`、round timeout、
  采样间隔和呈现代理说明。
- 每个 `set/mode` 的 expected/raw/completed/failed 数、失败明细、逐轮摘要。
- 首屏各阶段、四条轨迹的 `frame_observed_ms`、帧间隔、输入延迟、清晰恢复、
  输入计数、缓存起止/增量、瓦片栅格次数/耗时数组/总计/p95、dirty ratio
  峰值、简化分布，以及进程 RSS/CPU 峰值统计。
- startup、各轨迹 initial/final projection 的可见节点、聚合、聚合成员、链路、
  瓦片、缓存字节、标签、detail level、简化、zoom、DPI 和逻辑尺寸统计。
- `render_timing` 中每个非负数值字段的聚合；对应轨迹完全没有渲染数据时，
  `render_timing` 聚合为空对象 `{}`，无数据记录数由
  `render_timing_missing_count` 记录，不用 `null` 表示聚合。Markdown 报告会
  明确说明未提供。
- 每个统计组都使用 `{count, p50, p95, max, min}`，空组写 `null`。

百分位采用升序第 `ceil(q * n)` 个元素。`p95` 在 `n < 20` 时按该规则取到
最大值，在 `n = 20` 时取第 19 个，在 `n = 21` 时取第 20 个。

`standard_protocol` 仅在以下条件同时满足时为 `true`，否则报告会在
`protocol.standard_protocol_reasons` 中逐项列出原因：

- 请求集合恰为 `D3,D10`，`runs == 20`，同时运行 `cold` 和 `warm`，
  tracks 恰为默认四条，且 `seconds == 15`。
- manifest 的 `generator_version == "1.0.0"`、`seed == 42`，且 D3/D10 条目
  的 generator/seed/set 与节点、端口、链路、组、父子组、physical/L3 链路
  数量、字节数和 SHA-256 均与标准夹具一致。

## Presentation Scope

`report.json` 与 `report.md` 都保留契约中的
`presentation_proxy`：

```text
iced_frame_observed_after_draw_and_present_call; not platform scanout
```

报告明确标注“提交侧代理、非平台扫描输出”。这些数值来自 desktop 在 Iced
绘制与软件 `present` 调用后的帧消息观测，不能替代平台扫描输出确认，也不能
据此声称平台呈现或部署在无 GPU 真机上的表现达标。

## Tests

```sh
cargo test -p topo-bench --locked
cargo clippy -p topo-bench --all-targets --locked -- -D warnings
```

截至本次更新，源码共 41 个单元测试和 10 个集成测试（51 项）。测试数量会随
源码变化，建议以实际 `cargo test -p topo-bench --locked` 结果为准，以免再次
过时；下述 2026-12-29 验证记录中的 30+9 是当时实际运行快照，保留不改。
单元测试覆盖分位数 ceiling 规则、
严格 JSON/JSONL 解析、完整契约负例、duration 容差、seconds/samples 边界与
checked 转换、标准 manifest 判定、fixture 摘要、成功样本真实间隔归一化、
采样窗口关联，以及冷/暖采样错误的时间归属和进程级回退。集成测试使用进程内
缓存编译的 fake desktop 可执行程序，不启动 GUI，覆盖：

- cold 每轮新进程和 warm 单进程多轮参数。
- `--bench-capture-dir` 的 set/mode/round 隔离目录。
- warm 增量 flush 与逐轮 timeout deadline 重置。
- 空行、坏 JSON、截断行、契约错误和重复轮次不续期 deadline，并被保留和报告。
- 进程树 RSS/CPU 采样与 warm 轮次窗口关联。
- 非零退出、损坏 JSON、截断 JSONL、超时卡死、缺字段、严格解析/契约负例失败保留。
- 错配 `duration_ms` 会作为协议违规拒绝，并保留 raw 与 failure 中的失败轮次。
- 失败不重试、报告 `null` 口径与 fixture 摘要预检。
- manifest seed 错误或标准统计不匹配会令 `standard_protocol` 为 false，但不会
  中止回放。

### Verification Record (2026-12-29)

- `cargo fmt -p topo-bench -- --check`：退出码 0。
- `cargo test -p topo-bench --locked`：退出码 0；30 个单元测试、9 个集成测试，
  共 39 项通过。
- `cargo clippy -p topo-bench --all-targets --locked -- -D warnings`：退出码 0。
- `cargo build --release -p topo-bench --locked`：退出码 0。
- release fake desktop 探针（`--seconds 0.1`、`duration_ms=1.0`、
  `samples_expected=7`）：Runner 退出码 1；报告为 expected=1、raw=1、
  completed=0、failed=1，raw 中 `runner.status="failed"`，failure 原因为
  `duration_mismatch:pan`。
- release CLI 对 `--seconds 1e300 --round-timeout-seconds 2` 与
  `--round-timeout-seconds 3600.001` 均返回退出码 2，并在解析阶段拒绝。
