# EasyTopo 系统架构设计

**文档编号**：03 · 系统架构

**适用对象**：架构评审、宿主实现、解析器运行时、知识与分析引擎、性能与可靠性验收

**协议与接口状态**：标准信息包 v1.0、离线 `.etplugin` Wasm 插件（wasmi 0.46 + `plugin-runner` 子进程）、注册/版本/匹配与桌面插件入口在开发基线已有实现；任意语言托管包/JSONL、最小图草案、知识/证据层与增强语义层（含 `org.easytopo.service.network_services`、业务台账/用户知识与 `W_EXTENSION_REF`）、AI/SKILL 代理与 `.etproj` 持久化仍为拟议设计，文中逐项标注

**开发基线**：本册以 `origin/main` 的已核实提交 `4da42212af6b9724967135de6d57406a948b19ce` 为开发目标基线（领先当前工作树分支 `release/windows-m0` 的 `8dadbd767b67e88faf03d7cb9a4b23e8e3ef5723` 8 个提交）。凡标注“主线 4da4221”的源码/测试路径均按该提交 `git ls-tree`/`git show` 只读核对；未在旧工作树检出的文件以该提交为准，不把旧目录缺失误判为“不存在”。

**引用基线**：工作树 `Spec.md`（8dadbd7）§3.2/§3.3 仍写 Wasmtime 与旧运行器描述；本册引用 `Spec.md` 的引擎、运行器与资源条款时以主线 4da4221 版本（`wasmi 0.46`、`apps/plugin-runner`）为准。主线独有的源码/文档只以“提交 + 相对路径 + 符号”文本标注，不在旧目录建立可能失效的相对链接。

> **三册分工**
>
> - [01-product.md](./01-product.md) 是产品需求、流程、指标与验收的唯一来源；本册只引用其语义，不重新定义产品指标。
> - [02-parser-design.md](./02-parser-design.md) 是标准信息包字段、解析器对外契约、交互、开发手册、样例与错误码的唯一规范来源；本册提到字段、命令、错误码时只引用语义。
> - 本册（03-architecture.md）回答：**宿主、数据、知识、运算如何组织，如何在低资源、离线、无 GPU 的条件下安全承载第三方解析器、华为数通知识、拓扑渲染与业务分析。**

> **状态标记**
>
> - **现有**：仓库中已有代码与测试可直接验证。
> - **有条件支持**：已有基础能力，但只覆盖部分场景或存在明确缺口。
> - **拟议**：设计提案，仓库中尚无对应实现。
> - **待验证**：有目标但缺基准、部署环境或完整验收证据。

## 目录

1. [架构目标、约束与质量属性](#1-架构目标约束与质量属性)
2. [现状实证与目标架构](#2-现状实证与目标架构)
3. [关键架构决策](#3-关键架构决策)
4. [宿主、解析器与编码流程（R1/R2）](#4-宿主解析器与编码流程r1r2)
5. [标准包校验、索引与拓扑投影（R3）](#5-标准包校验索引与拓扑投影r3)
6. [知识、方案与影响分析（R4/R5）](#6-知识方案与影响分析r4r5)
7. [AI SKILL 与受控模型代理（R6）](#7-ai-skill-与受控模型代理r6)
8. [低资源、性能与可观察性（R7）](#8-低资源性能与可观察性r7)
9. [兼容、迁移、回滚与演进](#9-兼容迁移回滚与演进)
10. [可验证不变量与验收证据矩阵](#10-可验证不变量与验收证据矩阵)
11. [风险、未验证事项与开放问题](#11-风险未验证事项与开放问题)
12. [附录 A：源码与文档定位索引](#附录-a源码与文档定位索引)

---

## 1. 架构目标、约束与质量属性

### 1.1 目标

EasyTopo 是一个**离线、低资源、CPU 软件渲染**的华为数通拓扑工作台。架构需要同时满足四类目标：

| 目标 | 架构含义 |
|---|---|
| **开放解析** | 任意语言、任意进程、任意工具链的开发者在离线环境里产出标准信息包；宿主不要求解析器理解 UI、数据库或 Rust |
| **可信承载** | 未受信解析器不能读写宿主工程、不能越权访问文件或网络、不能拖垮界面；失败不能污染上一次有效图 |
| **语义拓扑** | 标准信息包承载稳定身份与连接端点；宿主补足归一化、证据、上下文与投影；数通知识、业务映射与影响分析可独立演进 |
| **极低资源** | 无 GPU、无外网；CPU 与内存预算分阶段收敛；大图可交互、可取消、可降级；渲染、索引、分析均可增量或按需 |

### 1.2 已确认约束

以下是需求基线，后续所有设计不得违背：

1. **面向华为数通**：园区/WLAN、AR/NE 广域、S/CE 数据中心、防火墙场景及型号/版本能力差异必须在知识层有位置，而不是硬编码在 UI 或渲染器。
2. **离线优先**：默认不联网；模型调用属于显式授权的增强能力，不是启动前提。
3. **高响应、高性能、极低资源占用**：以 CPU 软件渲染与受限后台线程池为准；性能目标以 [01-product.md](./01-product.md) 为准。
4. **解析器由用户开发**：宿主提供开放协议、验证、隔离与资源预算；解析器可独立发布、升级、回退、禁用。
5. **统一信息包直接渲染拓扑**：解析器只负责把采集数据转成标准信息包；拓扑投影、布局、拾取、渲染由宿主统一处理。
6. **AI 可选**：支持设置模型 API Base URL、Key、模型名与基础参数；解析器可声明并调用自己的 SKILL；解析器可以是纯代码、纯 AI 或混合。
7. **知识与分析**：理解解决方案知识；支持“由采集识别业务、由业务找设备、从异常判断影响范围”。
8. **共同设计决策**：语言无关、离线可验的 UTF-8 JSON 文件入口优先；离线直接产包必须输出标准信息包 v1.0，最小图草案仅在拟议的受管路径由宿主展开后进入同一校验；宿主补足上下文、规范化及投影；可选托管包（拟议）用清单声明入口、版本、权限及 SKILL，受控宿主提供模型调用，密钥留在宿主。当前 `.etplugin` v1.0 清单只有 `manifest_version`/`id`/`name`/`version`/`abi_version`/`output_version`/`module`/`match_any` 八个字段，无权限/入口/SKILL 字段，`et_v1` 无模型通道。

### 1.3 需求到架构章节映射

| 需求 | 主题 | 主要架构章节 |
|---|---|---|
| R1 | 首次接入与预览 | §2.6、§4.6、§5.8 |
| R2 | 包校验、扩展、兼容 | §4.7、§5.1–§5.2、§6.8、§9 |
| R3 | 数据归一与可追溯拓扑 | §5.1–§5.7 |
| R4 | 方案及业务双向查询 | §6.1–§6.3、§6.8、§5.9 |
| R5 | 异常影响 | §6.4、§5.9 |
| R6 | AI 与权限 | §4.4、§7 |
| R7 | 性能与恢复 | §8、§5.7、§9 |

### 1.4 质量属性场景（架构级）

| 场景 | 期望响应 | 架构手段 |
|---|---|---|
| 解析器崩溃或死循环 | 有界时间失败；上一张图仍可操作、可保存 | 独立进程 + 限额 + 看门狗 + 取消；候选结果通过校验才可切换 |
| 采集文件含非法 UTF-8 / 重复键 / 版本号过高 | 明确诊断、可定位、不进入渲染 | 严格 JSON 解码 + 版本优先检查 + 结构化诊断（现有） |
| 两次导入同一采集包 | 结果、实体数、证据集合完全一致 | 稳定 ID + 证据去重 + 快照哈希幂等（现有基础 + 拟议增量） |
| 10,000 设备 / 30,000 链路 | 可交互首屏 ≤ 5 s、持续帧间隔 ≤ 51 ms（目标，待验证） | 有界 CPU 池、保留式场景、256×256 图块、96 MiB 缓存、降级 |
| 解析器请求模型 API | 只有获授权的数据离开宿主；密钥不进入解析器 | 宿主模型代理 + 字段白名单/脱敏 + 外发确认 + 审计 |
| 业务受影响判断 | 区分“物理连通”与“业务可用”，能处理冗余与容量 | 证据图 + 业务绑定 + 承载容量/冗余规则 + 证据缺口表达 |

---

## 2. 现状实证与目标架构

### 2.1 现状技术栈与代码地图（现有）

仓库是一个 Rust workspace（主线 4da4221 的 `Cargo.toml`：edition 2021、rust-version 1.88；成员含 `apps/desktop`、`apps/plugin-runner`、`apps/topo-bench`、`crates/topo-core`、`crates/topo-layout`、`crates/topo-fixtures`、`crates/topo-plugin`、`crates/topo-render`；`plugins/examples/campus-dual-table` 独立于 workspace）。关键依赖：`wasmi = 0.46.0`（`default-features=false, features=["std"]`）、`wasmparser = 0.228.0`（`features/std/validate`）、`zip = 2.6.1`（`deflate-miniz`）、`tempfile`、`unicode-normalization`。

| 路径 | 现状职责 | 关键符号 / 文件 | 状态 / 基线 |
|---|---|---|---|
| `crates/topo-core` | 严格 JSON 解码、结构与跨记录校验、诊断、规范化快照、稠密索引、数通扩展提取 | `validate_bytes`、`validate_file`（`src/lib.rs:88,101`）；`ValidatedPackage`（`src/lib.rs:62`）；`Parser`/`parse_json`（`src/parser.rs`）；`validate_*`（`src/validate.rs`）；`DiagnosticCode`（`src/diagnostics.rs:30`）；`NetworkIndex`（`src/index.rs:132`）；`Datacom`（`src/datacom.rs:235`） | 现有 |
| `crates/topo-layout` | 保留源坐标的确定性初排、缺位补齐、碰撞报告、可取消 | `place`（`src/lib.rs:120`）、`LayoutOptions`（间距 120/180，候选 64）、`LayoutResult` | 现有 |
| `crates/topo-render` | 保留式场景、相机/细节档、CPU 图块栅格化、图块缓存、空间拾取、远景聚合、文字避让 | 4da4221 与 8dadbd7 均含（按版本+符号+相对路径核对，行号两分支不同故不写）：`crates/topo-render/src/render.rs`（`TILE_SIZE`、`DEFAULT_TILE_CACHE_LIMIT_BYTES`、`rasterize_tile`、`TileCache`）、`scene.rs`（`Scene`、`Scene::from_validated`）、`camera.rs`（`DetailLevel`、`TileContentKey`）、`pick.rs`（`pick_at`）；`labels.rs`、`aggregate.rs` | 现有 |
| `crates/topo-fixtures` | D3/D10/D50 确定性夹具生成与摘要 | `apps/topo-bench/src/generate.rs`、`fixtures/bench/manifest.json` | 现有 |
| `crates/topo-plugin` | 离线 `.etplugin` 包校验、清单、输入快照、本地登记/版本、wasmi 运行器与 `plugin-runner` 监督 | `verify_bundle_file/bytes`、`MAX_PACKAGE_BYTES`（`src/bundle.rs`）；`Manifest`/`PluginVersion`/`matches_names`（`src/manifest.rs`）；`InputSnapshot`/`InputLimits`（`src/input.rs`）；`PluginRegistry`/`InstalledPlugin`/`Candidate`（`src/registry.rs`）；`PluginRunner`/`RunLimits`/`execute_job_directory`/`execute_in_process`（`src/runner.rs`）；`validate_wasm_module`/`HostFunction`/`ModuleSummary`（`src/wasm.rs`）；`package_bundle`/`prepare_sdk_module`（`src/packager.rs`）；`ErrorCode`/`PluginError`（`src/error.rs`）；`platform.rs`（子进程内存预算） | **现有（主线 4da4221）** |
| `apps/plugin-runner` | 一次一任务的隔离插件子进程入口：`--job-dir <DIR>`，执行已校验 job 目录并输出 `result.json` / `output.json` | `main.rs`（`--help`/`--job-dir`）；`topo_plugin::execute_job_directory` | **现有（主线 4da4221）** |
| `plugins/examples/campus-dual-table` | 双表解析器示例（`no_std`、`cdylib`、wasm32；通过 `et_v1` 宿主函数读取/输出） | `src/lib.rs`（`parse`、`parse_inputs`、`read_entry`、`emit_chunked`）、`manifest.json`（`com.example.campus` v1.2.0，`match_any` 两组）、`Cargo.toml` | **现有（主线 4da4221）** |
| `samples/plugins/campus-dual-table.etplugin` + `samples/plugin-inputs/campus-dual-table/` | 已构建的黄金示例插件（20,176 字节）、双表输入（`dual-table/{inventory,circuits}.csv`）、合并输入（`merged/campus.dump`）、期望包 `expected.topo.json` | 输入 2 设备/2 端口/1 链路 `phy-2`（down）；双表与 dump 输出逐字节相同 | **现有（主线 4da4221）** |
| `scripts/build-sample-plugin.{sh,ps1}` 与 `docs/解析插件指南.md` | 示例插件构建/打包脚本；插件包格式、ABI、限额、隔离边界与示例运行步骤指南 | `scripts/build-sample-plugin.sh`（`RUSTFLAGS="-C link-arg=--max-memory=268435456"`、`etplugin-pack`）；`docs/解析插件指南.md`（主线 4da4221 独有；旧工作树无此路径，仅以文本标注） | **现有（主线 4da4221）** |
| `apps/desktop` | Iced 0.14（tiny-skia 软件后端、thread-pool、canvas）与 `iced_tiny_skia` 软件工作台；文件路由；加载管线；插件中心/匹配/运行/取消/诊断；布局、分析、工作台状态 | `apps/desktop/src/pipeline.rs`（`load_pipeline_cancellable`、`save_layout_copy`、`finish_load`、`LoadPhases`；两分支均有）、`load_pipeline_bytes_cancellable`（**仅主线 4da4221**）、`worker::TilePool`、`analysis::IncidentAnalysis`、`RelationDirectory`、`app/plugin_ui.rs`（`PluginUiState`、`install_bundled_plugin`、`begin_input`、`execute_plugin_run`、`route_dropped_path`、`normalize_input_job`；主线 4da4221）、`samples.rs`（`SAMPLE_CATALOG` 21 份目录样例，其中 `featured` 6 份首页精选） | **现有**（直接路径两条分支均有；`load_pipeline_bytes_cancellable` 与插件部分主线 4da4221） |
| `apps/topo-bench` | 夹具生成、真实窗口冷暖回放、进程采样与 JSONL 报告 | `src/replay.rs`、`src/records.rs` | 现有 |
| `contracts/information-package-1.0.schema.json` | 信息包 v1.0 JSON Schema | 与 `Spec.md` §2.2 一致 | 现有 |
| `fixtures/sample/*.topo.json`（11 份契约/加载测试夹具）与 `samples/*.topo.json`（主线 4da4221，21 份目录样例） | 完整样例（园区、分支双机、EVPN、运营商双归、WLAN、安全边界等）；`samples/README.md` 列 21 份（19 场景 + 2 规模；首页精选卡 6 份，与目录数量分开计数） | `docs/数通信息包指南.md`、`samples/README.md` | 现有 |
| `fixtures/invalid/*` + `manifest.json` | 负例与期望错误码/定位 | 15 个反例（重复键、反支撑、组环等） | 现有 |
| `crates/topo-core/tests/*` | `package_contract.rs`、`datacom_contract.rs` | 校验、诊断、取消、数通词表与层级/冗余契约 | 现有 |
| `crates/topo-plugin/tests/*` | `manifest_bundle.rs`、`input_registry.rs`、`wasm_runner.rs` | 清单/包校验、输入快照/登记/版本、Wasm ABI 与限额 | 主线 4da4221 |
| `apps/plugin-runner/tests/sample_e2e.rs` | 子进程端到端、双表/dump 等价、BOM、取消/超时/trap/诊断错误、错误输入 | 黄金样例通过子进程与 `topo-core` 严格校验；双表与 dump 输出逐字节一致；2/2/1、`phy-2` down | 主线 4da4221 |
| `apps/desktop/tests/*` | `scenario_packages.rs`、`datacom_layout.rs`、`plugin_flow.rs`、`curated_samples.rs` | 样例分类、布局、示例插件“登记→匹配→子进程/进程内运行→严格管线”，21 份目录样例校验（`SAMPLE_CATALOG`，另断言 `featured` 6 份） | 主线 4da4221 |

**现状调用链（已验证可运行）**：

```text
入口 A：标准信息包（现有）
文件字节
  → pipeline::load_pipeline_cancellable / load_pipeline_bytes_cancellable
      (读盘 64 KiB 分块 + 取消检查)
  → topo_core::validate_bytes                  (UTF-8/BOM → parse_json → validate → build_*)
      → NetworkIndex::from_snapshot_cancellable (稠密索引 + CSR 邻接 + supports 反向表)
      → Datacom::from_snapshot_cancellable      (cn.easytopo.datacom 可选语义)
  → datacom_layout / topo_layout::place        (带锚点的确定性初排)
  → Scene::from_validated                      (保留式场景 + 曲线/网格索引)
  → Projection / TilePool / rasterize_tile     (细节档、裁剪、CPU 图块、拾取)
  → analysis::IncidentAnalysis / RelationDirectory (跳数、支撑闭包、上下游边界)

入口 B：离线 .etplugin（现有，主线 4da4221）
采集文件/目录/ZIP
  → InputSnapshot::from_path/from_file/from_directory/from_zip (规范路径+限额+只读快照)
  → PluginRegistry::match_candidates (只匹配 enabled+active；按 basename 组)
  → 用户确认（单候选预选、多候选按 id 排序选择）
  → PluginRunner::run_with_progress
      → 私有 job 目录（parser.wasm + request.json + input/）
      → 子进程 plugin-runner --job-dir <DIR>
      → wasmi 0.46 实例化 Core Wasm；et_v1 七个宿主函数；fuel/StoreLimits
      → child 写 output.json / result.json；父进程读 events.ndjson、写 cancel.flag
  → 父进程校验标准输出（topo_core::validate_bytes）→ StagedJson
  → pipeline::load_pipeline_bytes_cancellable → 布局/场景 → 插件成功结果切入工作台
```

关键实证：

- `validate_bytes` 依次执行：取消检查 → 字节上限 → BOM 检测 → UTF-8 → `parse_json` → 根对象与版本检查 → 未知字段检查 → 实体字段校验 → ID 唯一性 → 跨记录引用/层/自连校验 → 告警（孤点/同机回环/重合坐标）→ 构建不可变 `Snapshot` → 索引 → 数通扩展（`crates/topo-core/src/validate.rs::validate_bytes`:19）。
- 标准输入上限为 `DEFAULT_MAX_BYTES = 256 MiB`、`DEFAULT_MAX_ENTITIES = 2_000_000`、`MAX_JSON_DEPTH = 64`（`crates/topo-core/src/lib.rs:23-29`）。
- 诊断详情最多保留 `DETAIL_RECORD_LIMIT = 1_000` 条，总数与分码计数仍精确（`crates/topo-core/src/diagnostics.rs:6`）。
- 布局算法是确定性的，平局按稳定 ID 解决；源坐标保持精确并报告碰撞（`crates/topo-layout/tests/layout_contract.rs`）。
- 渲染是纯 CPU：图块 256×256 物理像素（`crates/topo-render/src/render.rs` 的 `TILE_SIZE`，4da4221 与 8dadbd7 一致）、默认缓存 96 MiB（同文件 `DEFAULT_TILE_CACHE_LIMIT_BYTES`）；栅格线程最多 4、在途任务 96（`apps/desktop/src/worker.rs` 的 `MAX_TILE_WORKERS`/`MAX_INFLIGHT_TILES`）。
- 当前桌面“保存”实际是**另存布局副本 `.topo.json`**（`save_layout_copy` → 临时文件 + 原子替换 + 目录同步），不是 `.etproj` 工程保存；加载失败时保留当前场景并显示错误（`apps/desktop/src/app.rs::handle_loaded`，主线 4da4221 L2143；`load_error` 保留重试请求）。
- 主线 4da4221 已实现离线插件闭环：`crates/topo-plugin` + `apps/plugin-runner` + `apps/desktop/src/app/plugin_ui.rs` + `plugins/examples/campus-dual-table` + 黄金样例；`apps/plugin-runner/tests/sample_e2e.rs` 与 `apps/desktop/tests/plugin_flow.rs` 直接验证双表与合并 dump 输出等价且进入同一严格管线。

### 2.2 现状能力与目标差距（迁移边界）

| 能力 | 现状 | 差距 | 迁移边界 |
|---|---|---|---|
| 标准信息包直读与校验 | **现有**：完整 v1.0 校验、诊断、索引 | 无 | 直接复用 `validate_bytes`；不重写规则 |
| 数通扩展归一与层级 | **现有**：`Datacom`、词表、层级解析、冗余语境歧义、平面/协议/保护 | 无业务对象与规则引擎 | 扩展为独立知识层，不改 `Snapshot` 原值 |
| 离线解析插件（`.etplugin`） | **现有（主线 4da4221）**：`crates/topo-plugin` 校验 ZIP/清单/Wasm、`PluginRegistry` 登记/版本/匹配、`PluginRunner` + `apps/plugin-runner` 子进程（wasmi 0.46）、`et_v1` 7 宿主函数、超时/取消/内存预算、桌面 `plugin_ui` 安装/运行/管理、示例插件与黄金输入 | 无任意语言托管入口、无最小图草案、无 SKILL/模型代理；清单无权限字段（能力由 Wasm ABI 限制） | 以 v1.0 `.etplugin` 为既有路径继续演进；新能力需新版本/ABI 决策，不覆盖当前清单与 `et_v1` |
| 插件运行器的 OS 权限边界 | **现有（主线 4da4221）**：`plugin-runner` 子进程以当前用户权限与继承的宿主环境变量启动（`runner.rs::supervise_runner` 未 `env_clear`），无 chroot/namespace 文件系统沙箱；Wasm 模块本身仅 `et_v1` 七函数、无 WASI/网络/文件导入；父进程按平台强制 1 GiB 子进程内存预算 | 无 OS 沙箱、无签名分发或在线市场 | 不把 Wasm ABI 限制写成 OS 隔离；发布封装按最小权限运行并清理环境；后续评估 OS 沙箱与签名分发（02 §5.2.4） |
| 任意语言托管包 / JSONL / 最小图草案 | **拟议（02 §4/§5.3，独立后续设计选项）**：仓库无 `parser.json` 托管清单与进程型 stdout JSONL 执行器；当前 `.etplugin` 任务目录里的 `request.json` 是内部运行格式，不是用户清单；当前 `.etplugin` 也不读取草案字段 | 无原生入口进程协议、无权限声明、无草案展开 | 作为独立后续设计选项，不加入当前 `.etplugin` 安装步骤、不改变默认执行方式；需版本与安全评审 |
| 工程持久化（`.etproj`） | **拟议**：设计文档有 SQLite 方案；仓库无 `topo-store` | 无写锁、恢复、迁移、更新合并 | 新增 store crate；现状 `save_layout_copy` 作为文件原子写模式参考 |
| 重新导入差异/确认/撤销 | **拟议**：`Spec.md` §4.3 有规则 | 无快照差异、无合并 UI | 先在宿主内存中做键控 diff，再接入 store |
| 布局与渲染 | **现有**：确定性初排、场景、图块、拾取、聚合、降级 | 选区局部精排、多视图（P1） | 复用 `topo-render` 协议，不改变快照语义 |
| 影响分析 | **有条件支持**：1–8 跳邻域、方向、层/平面过滤、支撑闭包、边界、上下游依赖、控制面排除（`LinkFacts::is_control_only` 只读 `cn.easytopo.datacom`） | `bypass_candidates` 恒空（`apps/desktop/src/analysis.rs:1678`）；不解释 `org.easytopo.service/capacity/wlan/evidence`；无容量/冗余阈值；无业务反向索引；无网络服务（VPN/VRF）索引；无时间/置信度模型 | 在现有证据图上增量扩展；保留现有分析契约与测试；新增拟议语义层解释 `org.easytopo.*`（含 §6.8 网络服务与 `W_EXTENSION_REF` 分层诊断） |
| 业务/方案知识 | **拟议**：`fixtures/sample/*` 与 `samples/*` 有方案/业务字段，无规则文件与查询 API；无 `network_services` 索引，无台账/用户知识加载 | 无知识加载、无业务映射、无网络服务（VPN/VRF）索引 | 新增知识层与查询；网络服务（VPN/VRF）与业务台账/用户知识按 §6.8 与 02 §8.7 拟议；渲染适配器只读知识投影 |
| AI / SKILL | **拟议**：主线与旧工作树均无网络调用、无模型配置、无审批记录；当前 `et_v1` 无 AI 宿主函数 | 无代理、无密钥库、无配额与脱敏、无 `ai_request` 通道 | 作为未来扩展（02 §7 的托管协议）经新版本/新 ABI 引入；不得写成当前 `.etplugin` 能力 |
| 可观察性 | **有条件支持**：M0 回放采样 CPU/RSS、阶段耗时、缓存、简化、JSONL 报告；主线 4da4221 `RunStats` 记录调用/读取/输出/fuel/耗时/峰值内存 | 无统一诊断事件、无生产态计数器导出 | 复用 `apps/topo-bench` 指标定义；新增轻量事件结构 |

> **重要边界**：本册不把拟议能力写成已可用。`.etplugin` 离线插件（Wasm/wasmi）是当前真实既有路径；`.etproj`、任意语言托管包/JSONL、最小图草案、SKILL、模型代理、证据/业务语义层（含 `network_services`、业务台账/用户知识与增强语义诊断 `W_EXTENSION_REF`）为设计提案。文中的迁移阶段明确说明引入边界。

### 2.3 目标组件架构

```mermaid
flowchart TB
    subgraph UserLayer["用户与外部输入（不受信）"]
        Raw["采集文件 / 目录 / 压缩包"]
        ParserPkg["离线解析器包 .etplugin（manifest.json + parser.wasm）"]
        StandardPkg["标准信息包 .topo.json（UTF-8 JSON）"]
        FuturePkg["后续设计选项（拟议）：任意语言托管包/SKILL"]
        AIEndpoint["外部模型 API（拟议；仅显式授权时）"]
    end

    subgraph TrustBoundary["宿主进程（可信）"]
        direction TB
        Entry["桌面入口路由 plugin_ui / 文件识别"]
        Registry["PluginRegistry：登记、版本、启用/激活、匹配"]
        Runner["PluginRunner：私有 job 目录、子进程监督、限额/取消"]
        Validator["标准包校验器 topo-core + 管线 load_pipeline_bytes"]
        Evidence["证据/归一化与身份合并（拟议语义层）"]
        Projector["拓扑投影与布局 topo-layout / topo-render"]
        Knowledge["知识层：设备/方案/业务/规则（拟议）"]
        Analysis["运算层：业务反查、影响分析、容量/冗余（拟议扩展）"]
        AIProxy["AI 代理（拟议）：密钥、配额、脱敏、结构校验、审计"]
        Store["工程存储（拟议）：SQLite 单文件 + 恢复"]
        UI["CPU 软件工作台（Iced + tiny-skia）"]
    end

    subgraph Sandbox["隔离边界（不受信代码）"]
        Child["plugin-runner 子进程（wasmi 0.46）"]
        Code["Core Wasm 模块：et_v1 七宿主函数 / parse() -> i32"]
    end

    Raw --> Entry
    ParserPkg --> Entry
    Entry --> Registry
    Registry -->|"选中启用版本"| Runner
    Runner --> Child
    Child --> Code
    Code -->|"output.json + result.json（标准信息包字节/诊断）"| Runner
    Runner -->|"StagedJson（先过同一校验）"| Validator
    StandardPkg --> Validator
    Validator --> Evidence
    Evidence --> Projector
    Knowledge --> Evidence
    Knowledge --> Analysis
    Projector --> Analysis
    Analysis --> UI
    Projector --> UI
    UI --> Store
    Store --> Projector
    FuturePkg -. "拟议独立后续选项，非当前 .etplugin" .-> Registry
    AIEndpoint -. "拟议：宿主代发，密钥不出宿主" .-> AIProxy
    AIProxy -. "拟议：仅未来托管协议可调用；当前 et_v1 无此通道" .-> Runner
```

**分层职责**：

1. **入口层**：`apps/desktop/src/app/plugin_ui.rs::route_dropped_path`（主线 4da4221）把落点分为标准包（`.json`）、插件包（`.etplugin`）、采集输入（目录、`.zip` 与 `COLLECTION_EXTENSIONS`）和未识别；专用后缀损坏直接报错，不转交插件；只做路由与限额，不做语义猜测。工程文件路由（`.etproj`）属拟议。
2. **解析器宿主**：`PluginRegistry` 负责登记/版本/启用/激活/回退/匹配；`PluginRunner` 负责私有 job 目录、子进程监督、资源预算与取消；输出永远是“待校验的标准信息包字节”。**当前唯一可执行的解析器形态是 `.etplugin`（Core Wasm / wasmi 0.46 + `plugin-runner` 子进程）；安装、匹配、运行、取消与回退在主线 4da4221 已实现**。未来托管协议与最小图草案仍为拟议，不改变当前默认执行方式。
3. **校验与归一**：`topo-core` 一站完成结构校验、引用校验、索引、数通扩展提取；证据/身份/时间与 `org.easytopo.*` 业务语义解释为独立的拟议元层，不污染 `Snapshot` 原始事实。
4. **知识层**：设备知识、方案知识、业务映射、分析规则、渲染适配版本化加载（拟议）；是**数据**，不是编译进渲染器的分支。
5. **运算层**：业务反查、影响分析、容量/冗余判断（拟议扩展），读快照 + 索引 + 知识；输出带置信度与证据引用的结论。
6. **呈现层**：`topo-render` 只读快照/视图/投影，CPU 渲染与拾取；不承担业务判断。
7. **存储层**：拟议 SQLite 单文件工程；与标准信息包保持清晰边界（标准包是交换格式，工程是本地状态）。当前桌面保存仍是 `.topo.json` 布局副本。
8. **后续扩展边界**：任意语言托管协议/JSONL（02 §5.3）、最小图草案（02 §4）、AI/SKILL（02 §7）是独立后续设计选项，不是当前 `.etplugin` 的安装步骤或默认执行方式；引入需版本/ABI 决策与安全评审。

### 2.4 责任边界、入出数据与信任边界

| 组件 | 拥有 | 输入 | 输出 | 不得跨越的边界 |
|---|---|---|---|---|
| 入口路由（`plugin_ui::route_dropped_path` / `DropRoute`，主线 4da4221） | 文件分类、限额、拖放路由 | 用户选择的路径/字节 | 标准包 / `.etplugin` 安装 / 采集条目 / 未识别 | 不对“专用后缀损坏”的文件回退给解析器（`Spec.md` §1）；`.etproj` 工程路由属拟议 |
| `PluginRegistry` | 本地 `registry.json`、已安装版本、启用/激活状态、来源与摘要 | `.etplugin`、`InputSnapshot` 基本名 | 候选列表、`LoadedPlugin` | 安装只校验不执行；匹配只看 manifest；不把宿主路径/工程交给解析器 |
| `packager` / `etplugin-pack` | 清单与 Wasm 校验、白名单导出裁剪、确定性 ZIP 生成 | `manifest.json` + 编译后的 `parser.wasm` | `.etplugin` 字节（同输入同摘要） | 不改写内部定义/索引，只移除 `__heap_base`/`__data_end` 白名单导出；其他导出拒绝 |
| `PluginRunner` | 私有 job 目录、子进程、事件/结果读取、预算与取消 | `LoadedPlugin`、`InputSnapshot`、取消令牌 | `StagedJson`（经同一校验） | 不把工程/密钥/网络句柄交给子进程；子进程失败不污染当前图 |
| `plugin-runner` 子进程 | 单次 job 目录执行（wasmi 内部） | job 目录（`parser.wasm`、`request.json`、`input/`） | `result.json`、`output.json`、`events.ndjson` | Wasm 模块无文件系统/网络导入（仅 `et_v1` 只读输入与输出/诊断/进度/取消）；**进程本身以当前用户权限和继承环境启动，无 chroot/namespace 文件系统沙箱**；受 fuel/StoreLimits/墙钟/1 GiB 内存预算约束（02 §5.2.4） |
| Core Wasm 模块 | `parse()` 与 `et_v1` 七宿主函数 | `entry_meta`/`read_at` 只读分块 + 取消/进度 | `emit` 标准包字节、`diagnostic`、`progress` | 不能访问宿主内存/文件/网络；不能写包以外文件；超限/越界返回负值 |
| 校验器 | 标准包语义 | 字节 + `Limits` + 取消令牌 | `ValidatedPackage`（快照+索引+数通+诊断） | 不依赖 UI/数据库/解析器运行时（`Spec.md` §4.1） |
| 知识层（拟议） | 版本化知识、规则、证据要求 | 宿主签名的知识文件 | 规则解析结果、业务映射、能力匹配 | 不修改源快照原值；未知即未知 |
| 分析引擎 | 业务反查与影响结论 | 快照、索引、知识、故障假设 | 带证据/置信度的结果集 | 不把推断写成采集事实；不自动执行修复 |
| AI 代理（拟议） | 密钥、请求、配额、审计 | 未来协议下的受控请求、用户授权 | 结构化候选或拒绝 | 密钥不离开宿主；未授权数据不出宿主；当前 `et_v1` 无此通道 |
| 渲染层 | 场景、缓存、拾取 | 快照、视图、投影 | 像素与命中 ID | 不修改快照；聚合不丢真实 ID |
| 工程存储（拟议） | 持久化项目与恢复 | 冻结的会话/快照/编排/视图 | 修订与恢复副本 | 单写者；失败不覆盖原文件 |

### 2.5 端到端数据流（现有主线 + 拟议语义层）

```mermaid
flowchart LR
    A["采集条目"] --> B["InputSnapshot 规范化（现有）"]
    B --> C["PluginRegistry 匹配 / 用户确认（现有）"]
    C --> D["PluginRunner → plugin-runner → wasmi（现有）"]
    D --> E["StagedJson：强制标准包校验（现有）"]
    F["直接 .topo.json（现有）"] --> E
    E --> G["校验/归一/索引"]
    G --> H["证据与身份合并（拟议）"]
    H --> I["业务绑定与反查索引（拟议）"]
    I --> J["拓扑投影/布局/场景（现有）"]
    J --> K["CPU 渲染/拾取（现有）"]
    H --> L["方案规则/影响分析（拟议扩展）"]
    I --> L
    L --> K
    G --> M["原子快照发布"]
    M --> H
    M --> N["工程保存/恢复（拟议）"]
```

关键点：

- **两条既有用户路径**：直接导入标准信息包 v1.0；或安装/选择 `.etplugin` 解析器包，由 `plugin-runner`（wasmi）产出标准包。两者**进入同一校验、布局、场景与诊断链路**（`load_pipeline_bytes_cancellable` / `validate_bytes`）。
- **解析器不是唯一入口**：离线直出只认标准信息包 v1.0；最小图草案（02 §4）是拟议后续选项，不是当前 `.etplugin` 输出格式。
- **宿主补足上下文**：解析器按 v1.0 提供设备/端口/链路；宿主做归一化、索引、投影与（拟议的）证据/业务/时间/冲突处理。
- **所有下游只读不可变快照**：布局、渲染、分析、保存共享 `Arc<Snapshot>`（现有 `ValidatedPackage.snapshot`），切换以快照身份为界。

### 2.6 首次接入与预览时序（现有主线入口）

```mermaid
sequenceDiagram
    autonumber
    participant U as 用户
    participant UI as 桌面 plugin_ui / 入口
    participant R as PluginRegistry
    participant H as PluginRunner（父进程）
    participant P as plugin-runner（wasmi 子进程）
    participant V as 校验/管线
    participant L as 布局/场景

    U->>UI: 选择 .topo.json / .etplugin / 采集目录·文件·ZIP
    alt 直接标准包
        UI->>V: 字节 → validate_bytes / load_pipeline_bytes_cancellable
    else 安装 .etplugin
        UI->>R: install_bundle（校验 ZIP/清单/Wasm，只登记不执行）
        R-->>UI: InstalledPlugin（enabled/active/sha256）
    else 导入采集输入
        UI->>UI: InputSnapshot::from_path（规范路径/限额/原始字节）
        UI->>R: match_candidates（enabled+active；match_any 基本名）
        R-->>UI: Candidate 列表（按 id 排序；单候选预选）
        U->>UI: 确认开始
        UI->>H: run_with_progress(LoadedPlugin, InputSnapshot, cancel)
        H->>H: 创建私有 job 目录；写 parser.wasm/request.json/input/
        H->>P: spawn plugin-runner --job-dir（cwd=job；空 stdio）
        P->>P: wasmi 实例化；et_v1 七宿主函数；output/events/result
        P-->>H: result.json + output.json（或错误）
        H->>V: 校验标准输出（topo_core::validate_bytes）
    end
    V->>V: 严格解码 → 结构/引用/层校验 → 索引 → 数通扩展
    alt 校验失败/插件失败/超时/取消
        V-->>UI: 诊断（可定位）；保留上一有效图
    else 校验成功
        V->>L: ValidatedPackage
        L->>L: 初排（保留源坐标/缺位补齐）
        L-->>UI: LoadedScene（含候选首帧与拾取索引）
        UI->>UI: 核对会话/任务/代次后同步切换（PluginRunSuccess）
        UI-->>U: 可交互拓扑 + 计数/诊断
    end
```

**现状对照（主线 4da4221）**：桌面已实现“直接标准包”与“.etplugin 插件”两条路径，插件成功结果经 `load_pipeline_bytes_cancellable` 进入同一管线；`plugin_ui` 提供安装、启用/禁用、激活/回退、候选选择、运行/取消、进度与诊断。仍缺候选差异预览、工程保存/恢复（`.etproj`）与拟议语义层；`plugin_flow.rs` 与 `sample_e2e.rs` 覆盖示例插件闭环。运行器以当前用户权限与继承环境运行、stdio 为空，模块内无 WASI/网络/文件导入；隔离是“进程 + wasmi 限额”，不是 OS 文件沙箱（02 §5.2.4）。

### 2.7 失败与恢复模型

| 失败点 | 现状行为（主线 4da4221 含插件） | 目标行为 |
|---|---|---|
| 读盘/解码/校验失败 | 返回 `LoadFailure::Diagnostics`/`Io`；`handle_loaded` 不替换当前 `Scene`，保存 `load_error` 与重试请求（`apps/desktop/src/app.rs::handle_loaded`，主线 4da4221 L2143） | 同左 + 诊断定位到条目/字段 |
| 插件安装/清单/包失败 | `verify_bundle_file/bytes` 拒绝并返回 `E_MANIFEST`/`E_INPUT`/`E_ABI` 等；不登记、不执行 | 同左 + 保留旧版本 |
| 插件运行失败/诊断 | 子进程失败、trap、超时、取消、非法输出分别映射 `E_TRAP`/`E_TIMEOUT`/`E_CANCEL`/`E_LIMIT`/`E_PROCESS`/`E_ABI`/`E_PLUGIN_DIAGNOSTIC`；`PluginRunFailure` 展示阶段与诊断；当前图不变 | 同左 + 可查看 job 调试信息（拟议） |
| 插件超时/取消 | `PluginRunner` 写 `cancel.flag`，宽限 500 ms 后终止子进程；超时终止；临时 job 目录随 `TempDir` 清理；仅正常返回 0 且校验成功才交付 `StagedJson` | 同左 |
| 插件内存超限 | 运行中内存预算：Linux `RLIMIT_AS 1 GiB`、Windows Job Object 1 GiB、macOS 周期采样 `phys_footprint`；wasmi Store 另有 256 MiB 线性内存限制；超限失败（主线 4da4221 `platform.rs`/`runner.rs`） | 同左；记录峰值 `RunStats.peak_memory_bytes`（macOS 采样、Windows Job Object） |
| 布局失败 | 可回退/报告 `LayoutError` | 同样保留旧图；最多重试一次 |
| 渲染/图块失败 | 旧图块/简化画面继续可用（M0 设计目标） | 同左 + 可视化降级与状态栏提示 |
| 保存失败 | `save_layout_copy` 原子写：临时文件 + 同步 + 替换 + 目录同步，失败清理临时文件 | 工程保存同样采用事务/临时库 + 原子替换；保留脏状态与恢复副本 |
| 进程崩溃/断电 | 工程恢复副本拟议；插件 job 为私有临时目录，异常退出由 TempDir/启动清理 | 写前日志/恢复副本 + 启动预览，禁止自动覆盖原文件 |
| 快照切换失败 | 现状成功才切换；插件成功同样经 `load_pipeline_bytes_cancellable` 才提交 | 候选首帧与命中索引同版准备；主线程一次性切换工程、画面、拾取与历史 |

```mermaid
stateDiagram-v2
    [*] --> Current
    Current --> Staging: 用户发起导入/更新/解析
    Staging --> Current: 取消/失败（旧图保持可用）
    Staging --> Validating: 字节/诊断收齐
    Validating --> Current: 校验失败（诊断可定位）
    Validating --> Preparing: 快照+索引+数通就绪
    Preparing --> Current: 首帧/布局失败（保留旧图）
    Preparing --> Committing: 候选首帧+拾取索引就绪
    Committing --> Current: 核对会话/代次后原子切换
```

---

## 3. 关键架构决策

### 3.1 ADR-01：标准信息包是唯一交换边界（文件优先）

**决策**：解析器输出、直接导入、工程导出均以 UTF-8 JSON 文件为交换边界；先支持离线可验的文件入口，再扩展托管入口。

**选项**：

| 选项 | 收益 | 代价 | 结论 |
|---|---|---|---|
| A. 文件入口（UTF-8 JSON） | 语言无关、离线可验、可用任何语言生成、便于黄金快照对照 | 大包需流式处理；无code 级 API | **采用，基线** |
| B. 进程内 SDK（动态库） | 零序列化、性能高 | 绑定语言/ABI、崩溃拖垮宿主、版本矩阵复杂 | 不采用为主入口；可作为后续优化适配器 |
| C. 常驻 RPC 服务 | 多语言、可远程 | 需网络/端口/认证，违背离线极简、攻击面大 | 不采用 |
| D. 直接写数据库 | 省一次解析 | 绑定宿主 schema、绕过校验、破坏原子性 | **禁止** |

**后果**：标准信息包字段、版本、错误码只在 [02-parser-design.md](./02-parser-design.md) 定型；宿主只需遵守单一规范，解析器无需了解 SQLite、UI 或 Rust。

### 3.2 ADR-02：解析器只提供最小事实，宿主负责归一化与投影

**决策**：

- **离线直出路径（现状可用）**：解析器必须输出标准信息包 v1.0；宿主负责默认值归一（`status`/`tier` 缺省 `unknown`、缺省 `name`、空 `supports` 等）、索引、证据语义解释、层级/方案/业务投影与布局。
- **受管路径（拟议，02 §4）**：解析器可输出“最小图草案”（稳定设备身份、连接端点、必要版本），由宿主按确定性规则展开为标准包 v1.0 后再走同一校验；草案不是 `.topo.json`，当前校验器会拒绝。

**理由**：

- 避免每个解析器重复实现坐标、层级、业务、UI 状态，减少不一致。
- 让“证据”“推断”“人工修订”在宿主侧统一建模，解析器不必理解整条分析链。
- 标准包直出保证任何旧工具可直接使用；受管草案只降低托管路径的样板成本。

**后果**：`Snapshot` 保持规范事实；坐标、布局、折叠、业务结论不写回快照；重导入时按稳定键叠加编排（`Spec.md` §4.3）。

### 3.3 ADR-03：开放交换协议、`.etplugin` Wasm 受控进程与后续托管选项

| 形态 | 隔离强度 | 开发门槛 | 资源开销 | 语言支持 | 阶段 |
|---|---|---|---|---|---|
| 标准信息包文件（外部程序自行运行） | 进程外、完全解耦 | 最低（任意语言） | 仅文件读写 | 任意 | **现有（P0 基线）** |
| `.etplugin` Core Wasm 离线插件（`plugin-runner` 子进程 + wasmi 0.46） | 强：独立子进程 + wasmi StoreLimits/fuel + 仅 `et_v1` 七宿主函数；无 WASI/网络/任意文件系统；父进程墙钟/取消/内存预算 | 中（wasm32 + 宿主函数；示例 `campus-dual-table` 可直接照写） | 低启动；job 目录 + wasmi 执行；内存/输出/调用有界 | 编译到 wasm32 的语言（Rust `no_std` 示例） | **现有（主线 4da4221）** |
| 宿主内 `execute_in_process`（同一 wasmi） | 中：同进程、无 OS 进程隔离；用于测试/嵌入辅助，不是桌面默认执行路径 | 低 | 低 | 同上 | **现有（测试/嵌入辅助）** |
| 后续任意语言托管进程 + JSONL 协议（02 §5.3） | 依赖 OS 沙箱能力（**待验证**），需显式信任 | 中 | 进程启动/IPC/暂存 | 任意可执行/解释器 | **拟议独立后续选项（非当前 `.etplugin`）** |
| 嵌入宿主进程的动态库/脚本 | 弱：宿主崩溃/漏洞即受影响 | 中低 | 低启动 | 取决于运行时 | 不采用为默认路径 |

**决策**：

1. 文件入口始终保留，任何用户都能用最熟悉的语言独立产包；**直接产包只输出标准信息包 v1.0**。
2. **当前托管路径以 `.etplugin` 为准**：`PluginRegistry` 登记/匹配/版本管理，`PluginRunner` 创建私有 job 目录并拉起独立子进程 `plugin-runner`；子进程内由 **wasmi 0.46** 执行 Core Wasm（ABI 与引擎解耦，Spec §3.2 允许后续替换为 Wasmtime，但不是当前现状）。`wasmparser` 静态校验导入/导出/内存/表/feature；`et_v1` 仅七个宿主函数。父进程持有采集输入快照、工程、用户授权与网络边界。当前实现细节（主线 4da4221）：`wasmi::Config` 开启 fuel 并关闭 multi-memory/memory64/tail-call/extended-const；`StoreLimits` 限制内存 256 MiB、表 16,384 项、1 memory/1 table/1 instance；模块必须导出 `memory` 与 `parse() -> i32`，禁止 `start` 节、WASI、线程与未列出的导入（`wasm.rs`、`runner.rs`）。
3. **未来扩展不混入当前 ABI**：02 §4 的最小图草案、02 §5.3 的任意语言托管包/`parser.json`/JSONL 协议、02 §7 的 AI/SKILL 代理是独立的后续设计选项；不是当前 `.etplugin` 的安装步骤，也不得作为当前默认执行方式。引入需提升协议/ABI 版本并做兼容与安全评审；当前 `.etplugin` 清单不包含 `permissions`/`skill`/`entry` 字段，当前 `et_v1` 也没有 `ai_request`。
4. 不把“嵌入宿主进程的动态库/脚本”作为默认路径；若未来为性能引入进程内适配器，必须明确标注为可信模式或额外沙箱。

**协议细节**：当前 `.etplugin` 清单（`manifest.json`）、`et_v1` 签名、返回码、错误码与限额以主线 `Spec.md` §3 和 `crates/topo-plugin` 实际实现为准；主线 `Spec.md`（4da4221）§3.2 已写 wasmi 0.46，工作树 `Spec.md`（8dadbd7）仍写 Wasmtime，以主线为准。未来托管协议字段（`parser.json`、`permissions`/`skill`、JSONL）只在 [02-parser-design.md](./02-parser-design.md) §5.3/§7 定型。本册只约束边界与资源语义。

### 3.4 ADR-04：知识、规则与方案是版本化数据

**决策**：设备知识、方案知识、业务映射、分析规则、渲染适配不硬编码在渲染器或分析器中，而是以带版本、来源、适用范围的只读数据加载；宿主提供查询与匹配，结果带证据引用与置信度。

**理由**：

- 华为数通设备/型号/版本差异大，硬编码会让渲染器和分析器持续分叉。
- 知识更新不应要求重新编译整个应用。
- 方案规则需要“必需/可选证据、反例、时间、未知”的表达，放回渲染器会失去可审计性。

**后果**：知识文件必须可离线验签/校验；加载失败不能悄悄降级为“全知”；未知设备/版本必须输出“未知”，而不是猜测。

### 3.5 ADR-05：AI 由宿主模型代理执行，密钥留在宿主

**决策（拟议：仅适用于未来托管协议/新 ABI）**：解析器声明 SKILL 与所需模型能力，但**不直接持有密钥、不直接联网**。宿主代理负责请求构造、数据范围过滤、脱敏、外发授权、超时/重试/取消、配额、响应结构校验与审计；模型输出视为不可信建议，需经校验与人工确认才能影响事实。**当前 `.etplugin` v1.0 清单没有 `permissions`/`skill`/`ai_proxy` 字段，`et_v1` 没有 `ai_request`/`ai_response` 宿主函数，插件不能要求宿主代调模型**；模型代理与 SKILL 只能随未来独立协议与新 ABI 版本引入。

**后果**：

- 离线环境默认拒绝任何外发请求；用户按解析器/SKILL 显式授权。
- 模型调用是“可拒绝的增强”，不改变确定性文件入口路径。
- 审计记录包含模型、参数摘要、输入摘要/范围、输出摘要与确认人，不记录明文密钥。

### 3.6 ADR-06：增量归一、原子快照与可追溯证据

**决策**：

- 快照是不可变的，所有派生（索引、布局、场景、分析）由快照 + 视图 + 知识版本决定。
- 导入/更新先在后台准备候选（快照、索引、证据、布局、首帧），校验与准备全部成功后在主线程一次性提交。
- 重导入按 `(实体种类, 稳定 ID)` 做键控 diff；双向证据归并但保留并行边；失败与取消不触及当前快照。
- 快照内容哈希用于幂等与缓存键；同一采集重复导入应产生相同规范快照哈希与相同证据集合。

**后果**：同一份事实可被多视图共享；撤销以快照引用/差量记录，不依赖重新解析；取消与崩溃恢复以“未提交暂存即可丢弃”为原则。

### 3.7 ADR-07：工程持久化采用单文件事务存储（拟议）

**决策**：`.etproj` 采用 SQLite 单文件工程（独立 `application_id` 与版本），保存完整规范快照、用户编排、视图、来源摘要与修订号；单写者、事务、原子替换/恢复副本；较高版本拒绝写入，低版本先备份再迁移。

**现状**：仓库尚无 `crates/topo-store`；现有 `pipeline::save_layout_copy` 展示了同目录临时文件 + 同步 + 原子替换的写法，可作为文件级发布模式复用。**迁移边界**：在 store 落地前，桌面“保存”仍是 `.topo.json` 布局副本；不会假装已支持 `.etproj`。

### 3.8 ADR-08：CPU 软件渲染与保留式场景（现有）

**决策**：只启用 CPU 软件渲染（Iced 0.14 的 tiny-skia 软件后端与 `iced_tiny_skia`），保留世界坐标场景、空间索引、细节档、256×256 图块缓存与并行拾取；不使用 GPU 作为启动前提。

**后果**：在无 GPU 环境可用；代价是必须严格控制图块、文字、像素缓存与重绘范围；已有 `TileContentKey` 绑定快照/场景/层/平面/缩放/DPI/简化/折叠/过滤等，避免过期图块复用。

### 3.9 为什么开放协议不会把外部解析器绑定到 UI、数据库或语言

| 耦合风险 | 若直接绑定 | 开放协议下的隔离 |
|---|---|---|
| UI 框架 | 解析器需要知道 Iced 控件与消息 | 解析器只产标准 JSON；UI 版本独立演进 |
| 数据库 schema | 解析器直接写 SQLite，绕过校验与迁移 | 解析器只产出字节；存储 schema 由宿主管理 |
| 编程语言 | 只能使用宿主同语言 | 任意语言生成 UTF-8 JSON；当前托管路径为 wasm32 Core Wasm；后续任意语言托管进程为独立选项 |
| 渲染细节 | 解析器写坐标/样式/图层开关 | 坐标可选，布局与渲染由宿主统一；解析器不必知道 DPI/图块 |
| 校验与错误 | 每个解析器自定义错误格式 | 宿主统一诊断结构与定位（语义见 02）；插件输出强制过 `topo-core` 校验 |
| 版本升级 | 解析器与宿主同版本发布 | `.etplugin` 声明 `abi_version`/`output_version`；注册表保留多版本、可激活/回退；宿主按版本选择/拒绝 |
| 权限 | 解析器直接读文件/联网 | 当前 v1.0 无清单权限字段，能力由 Wasm ABI 天然限制（仅 `et_v1` 只读输入/输出/进度/诊断/取消）；宿主路径/工程不可见；后续托管包的权限声明为拟议 |

### 3.10 独立演进矩阵

| 演进对象 | 独立版本 | 变更示例 | 不影响 |
|---|---|---|---|
| 标准信息包协议 | `schema_version` | 新增可选扩展、诊断规则 | 已有解析器/工程可按版本拒绝或迁移 |
| `.etplugin` 清单 / Wasm ABI | `manifest_version` / `abi_version` / `output_version` | 新增宿主函数、资源项或字段 | 当前 v1.0 模块锁定 ABI；旧版本可保留/回退；新字段需版本升级 |
| 后续托管协议（拟议） | `protocol_version` / `output_profile` | 任意语言入口、权限、SKILL、JSONL | 与当前 `.etplugin` 分离；不改变现有 v1.0 安装/执行 |
| 设备知识 | 知识版本 | 型号能力、接口命名、版本特性 | 渲染器/分析器代码不变 |
| 方案知识 / 规则 | 规则版本 | 新增组网模板、必需证据 | 快照原值不变；结论带规则版本 |
| 业务映射 | 映射版本 | 新增业务对象与绑定 | 反查索引与影响分析只读新映射 |
| 分析引擎 | 分析版本 | 容量模型、影响算法 | 结果带版本与证据，可对比 |
| 渲染适配 | 样式/细节档版本 | 图形形状、标签预算 | 不影响校验、存储与分析 |

---

## 4. 宿主、解析器与编码流程（R1/R2）

### 4.1 注册、发现与选择

```mermaid
flowchart TD
    A["解析器包（离线文件）"] --> B["安装：结构/清单/摘要/兼容性检查"]
    B -->|通过| C["登记到本地解析器目录（同 ID 可保留多版本）"]
    B -->|失败| X["拒绝安装，显示原因"]
    C --> D["管理器：启用/停用/激活版本/回退"]
    D --> E["导入采集条目"]
    E --> F["宿主按清单匹配文件名集合"]
    F -->|1 个候选| G["预选，等待开始"]
    F -->|多个候选| H["按稳定顺序让用户选择"]
    F -->|0 个候选| I["提示缺少文件 / 手选兼容解析器 / 安装"]
    G --> J["用户确认后创建一次性任务"]
    H --> J
    J --> K["启动受限解析器进程"]
```

**语义要点**（字段、清单格式、退出码与错误码以 [02-parser-design.md](./02-parser-design.md) §5–§6 为准）：

- **当前 `.etplugin` v1.0 安装（主线 4da4221 已实现）**：包是 ZIP，根目录仅 `manifest.json` + `parser.wasm` 两个普通文件（`bundle.rs::verify_bundle_bytes`；`MAX_PACKAGE_BYTES = 32 MiB`、清单 ≤ 64 KiB、Wasm ≤ 32 MiB）。安装校验 ZIP 结构/解压字节、清单 8 个必填字段（`manifest_version`/`id`/`name`/`version`/`abi_version`/`output_version`/`module`/`match_any`，未知字段拒绝）与 `parser.wasm` 的 ABI 静态校验（`validate_wasm_module`），记录包摘要 `sha256` 与模块摘要 `module_sha256`；安装只登记、不执行模块。相同 `id`+`version`+相同摘要幂等复用，摘要不同拒绝覆盖（`E_MANIFEST`）；安装更高版本成功后自动激活，旧版本保留。
- **版本与启用状态（现有）**：`PluginRegistry` 原子保存 `registry.json`（`installed/<id>/<version>/` 下两份文件）；每个 `id` 只激活一个版本，可 `activate` 任意已安装版本、`rollback` 到低于当前激活版本的最高已安装版本、`disable`/`enable` 控制后续候选匹配。运行中任务在启动时经 `registry.load(id, version)` 重新校验清单、ABI 与模块摘要并锁定该版本字节，禁用或后续切换不影响进行中的任务（02 §5.2.3）。
- **候选选择（现有）**：`match_candidates` 只对 `enabled && active` 的插件按 `match_any` 匹配（表内全部命中即匹配，任一表命中即可；NFC 后区分大小写，忽略目录前缀）；多候选按 `id` ASCII 字节序展示并由用户选择，单候选可预选但仍需确认“开始解析”，零候选列出缺少文件并可手选兼容插件、安装本地包或返回；不同插件间禁止静默重试或自动切换。
- **输出形态**：当前 `.etplugin` v1.0 的 `output_version` 固定 `"1.0"`，模块必须 emit 一份完整标准信息包 v1.0，由宿主用同一 `topo_core::validate_bytes` 复核（`runner.rs::validate_standard_output_with_limits`）。`output_profile`/`output.draft.json` 与最小图草案只出现在拟议的托管协议（02 §4、§5.3）；离线直出与当前 `.etplugin` 都只产 v1.0，不做草案展开。
- **未来托管协议（拟议，02 §5.3）**：`parser.json`、`protocol_version`、`permissions`、`skill`、`entry`、`runtime` 等字段在主线 4da4221 的清单、注册表、运行器中**不存在**（v1.0 清单出现任一即 `E_MANIFEST`）；它们只是独立后续设计选项，不加入当前 `.etplugin` 安装步骤，也不改变默认执行方式。升级新增权限需重新同意（01 §9.6）仅适用于这种未来带权限声明的协议。
- **登记/匹配实现位置**：`crates/topo-plugin/src/{manifest,bundle,registry,input,runner,wasm,packager}.rs`、`apps/desktop/src/app/plugin_ui.rs`（主线 4da4221；工作树 8dadbd7 不含）；接口语义沿用 `Spec.md`（主线 4da4221）§3.1 与 02 §5.2。`架构设计方案.md` §5 为早期提案，与主线 v1.0 实现不一致时以主线实现与 02 §5.2 为准。

### 4.2 多文件匹配、编解码与条目快照

**匹配语义**：

- 输入是用户选择的文件、目录或压缩包；宿主清点条目，形成规范路径（UTF-8、统一 NFC 与 `/`），拒绝绝对路径、盘符、反斜线、空段、点段、双点段、NUL、设备、加密项和规范化后重名条目。
- 每个候选子表列出文件名基本名集合；表内全部命中即匹配，任一表命中即可。
- 匹配只看元数据与文件名，不执行代码；每次导入按稳定顺序展示候选。

**编解码边界**：

- 宿主只对清单与标准信息包要求 UTF-8；采集条目保持原始字节（可为二进制或任意编码文本）。
- **编码、分隔、字段映射、关联**由解析器负责（例如 CSV、华为 VRP 配置、日志、dump）；宿主不内置格式猜测。
- 宿主负责路径约束、解压字节计量、私有临时目录与条目快照；压缩包只接受 stored/deflate（具体限制以 02 为准）。
- 解压到私有暂存时按实际字节复核尺寸（`input.rs`/`zip_support.rs`），避免压缩炸弹；任务目录为私有临时目录，正常与失败路径随 `TempDir` 清理；进程崩溃遗留的系统临时目录清理尚无专门启动扫描代码（待补充，与 02 §5.5 的暂存清理描述分开）。

**最小图草案与上下文补足**：

- **离线直出（现状可用）**：解析器输出完整标准信息包 v1.0（02 §3）；宿主做默认值归一、索引、证据语义解释、投影与布局。
- **受管草案（拟议，02 §4）**：解析器可只给最小图（`draft_version`、设备、端点、连接、必要版本）；宿主按 02 §4.3 补网络展示名、设备名、层集合、端口名称/状态、链路层/方向/默认状态，展开为标准包 v1.0 后走同一校验。草案不是新后缀，也不能直接保存为 `.topo.json`。

| 解析器应提供（标准包 / 草案） | 宿主补足 |
|---|---|
| 设备稳定身份与显示名（草案可省显示名） | 默认状态、层级/方案推导、站点/域归一 |
| 端口/端点身份与所属设备（草案可省标签/状态） | 索引、层集合推导（草案由连接推导）、并行边/自环识别 |
| 连接两端与层、方向（草案层/方向可默认） | 支撑关系校验、证据合并、布局坐标 |
| 必要的版本/来源（草案可带 `evidence`） | 证据与时间、冲突、业务映射、业务反查索引 |

### 4.3 生命周期、权限、依赖与最小授权

**解析器任务生命周期**：

```text
安装(installed)：校验 ZIP/清单/Wasm 并登记，不执行
  → 启用(enabled) / 停用(disabled)        # 按 id 控制后续候选匹配；不删除版本
  → 激活(active)：同一 id 仅一个激活版本；activate 切任意已装版本，rollback 退到较低的最高已装版本
  → 选择(selected)：按 match_any 由 enabled+active 插件匹配，用户确认开始
  → 载入(loaded)：registry.load 重新校验清单/ABI/模块摘要并锁定版本字节
  → 运行(running)：PluginRunner 建私有 job 目录并拉起 plugin-runner 子进程（wasmi）
  → 成功(succeeded) / 失败(failed：E_MANIFEST/E_INPUT/E_ABI/E_TRAP/E_TIMEOUT/E_LIMIT/E_PROCESS/E_PLUGIN_DIAGNOSTIC)
  → 取消(cancelled：E_CANCEL)
失败/取消/超时/崩溃 → 暂存丢弃，宿主保留上一有效图与诊断；job 目录随任务清理
运行中任务锁定已载入版本：禁用/切换版本只影响之后的新任务
```

**权限模型（分现状与拟议）**：

- **当前 `.etplugin` v1.0（现有，主线 4da4221）**：清单没有 `permissions`/`entry`/`skill`/`runtime`/`limits` 字段（出现即 `E_MANIFEST`，02 §5.2.2）。能力边界由 Wasm ABI 决定：模块只能导入 `et_v1` 七个宿主函数（按规范路径索引读只读输入快照、分块 `read_at`、`emit` 标准包字节、进度、诊断、取消），没有 WASI、网络、文件系统或环境变量导入。安装只读静态声明；匹配只看 `manifest.match_any` 的文件基本名。运行器子进程以当前用户权限与继承环境启动，无 chroot/namespace 文件系统沙箱（02 §5.2.4）。
- **未来托管协议（拟议，02 §5.3；当前不存在）**：下表字段只在未来的进程型托管清单中出现，不进入 v1.0 `.etplugin` 安装或 `et_v1` ABI：

| 权限/能力（拟议清单 `permissions`） | 默认 | 谁授予 | 边界 |
|---|---|---|---|
| 读取所选采集条目 `input_read` | 必须 `true` | 用户在导入确认时 | 仅宿主提供的本次只读输入快照；不能访问任意路径（v1.0 对应能力即 `entry_meta`/`read_at`） |
| 写入任务私有目录 `job_write` | 必须 `true` | 协议内 | 只写任务目录内的输出/暂存；不能直接写工程（v1.0 对应能力为 `emit` 到宿主内存缓冲） |
| 声明诊断与进度 | 协议内事件 | 协议内 | stdout 严格 JSONL，有界条数与大小，UTF-8（v1.0 走 `diagnostic`/`progress` 宿主函数） |
| 调用模型代理 `ai_proxy` | `"none"`（关闭） | 用户显式开启并配置范围 | 只能通过宿主代理；不能拿到 Key/Base URL；`required` 在无代理时直接失败（v1.0 无此通道） |
| 直接联网 `network` | 必须 `false` | 不接受 | 清单写 `true` 拒绝安装；外呼只能经宿主代理（v1.0 模块无网络导入） |
| 额外环境变量 `env` | `[]` | 用户/策略 | 只允许显式列出的名称；`EASYTOPO_JOB` 等由宿主提供（v1.0 无该声明，子进程继承宿主环境） |
| 其他权限 | 拒绝 | — | 未知字段导致拒绝安装 |

**依赖**：拟议清单 `runtime` 仅作安装前提示与缺失诊断；当前 `.etplugin` v1.0 无 `runtime` 字段，宿主不自动安装、不下载依赖，模块也不可能联网。未来原生托管入口的依赖应由用户预先安装；缺失时给出 `P_DEPENDENCY_MISSING`/`E_PROCESS`（拟议）。

### 4.4 隔离、资源预算与并发（对未受信进程保持严谨）

**真实边界**：

- 托管路径分三类，隔离强度必须分开表述：**当前 `.etplugin` Wasm 插件**（主线 4da4221 已实现）由 Core Wasm ABI + `plugin-runner` 子进程约束：`wasmparser` 静态校验只允许 `et_v1` 七函数、导出仅 `memory`+`parse`、单内存（必须声明最大页数 ≤ 4,096）、最多 1 表 ≤ 16,384、禁用 WASI/线程/memory64/多内存/tail-call/扩展常量/start 节；`wasmi 0.46` 以 fuel + `StoreLimits` 执行；父进程建私有 job 目录，以空 stdio 拉起 `plugin-runner --job-dir <DIR>`（cwd=job 目录），按平台施加 1 GiB 子进程内存预算、120 s 墙钟与 500 ms 取消宽限（`runner.rs`、`wasm.rs`、`platform.rs`）。**但运行器仍以当前用户权限、继承宿主环境变量运行，无 chroot/namespace/文件系统沙箱，也没有签名信任分发或在线插件市场；不得把 Wasm ABI 限制表述为 OS 沙箱**（02 §5.2.4）。**原生入口**（任意语言/可执行，拟议，02 §5.3.7）由宿主直接 `exec`，只有工作目录/环境/输入快照/输出/超时/取消约束，文件系统/网络隔离取决于 OS 沙箱能力（**待验证**），安装前必须展示入口命令、权限与来源摘要并要求显式信任。
- 父进程持有：采集条目快照、暂存区、工程连接、密钥、网络句柄与用户授权；子进程只拿到只读输入快照与受限 IPC/宿主函数。拟议原生入口的 stdin/stdout 是 JSON Lines 控制通道（事件/取消/AI 请求，02 §5.3.2）；当前 `.etplugin` 子进程 stdio 为 null、无该通道，`et_v1` 也无 AI 函数。宿主不向任何解析器下发密钥、Base URL 或任意路径。
- 宿主每次调用都校验内存区间、溢出与长度；文本/字节按协议拷贝，不把宿主指针暴露给模块（`runner.rs::checked_range`、`begin_call`）。
- 取消先撤销“结果可提交资格”，再通知子进程（当前写 `cancel.flag`，宽限 500 ms 后终止子进程）；超时由父进程终止（子进程看门狗以退出码 124 结束，父进程映射 `E_TIMEOUT`）；运行中任务锁定启动时载入版本。
- 外部程序自运行（路径 A）不在宿主沙箱内，宿主只把其输出的标准包文件当不可信输入重新校验；这是文件入口的天然边界。

**资源预算（当前 `.etplugin` 常量为主线 4da4221 实测；拟议数值需按原型误杀率校准）**：

| 边界 | 当前 `.etplugin` v1.0（主线 4da4221 实现常量） | 拟议托管协议（02 §5.3.7 / Spec §3.3） | 超限行为 |
|---|---|---|---|
| 包安装 | ZIP ≤ 32 MiB（`MAX_PACKAGE_BYTES`）；清单 ≤ 64 KiB（`MAX_MANIFEST_BYTES`）；Wasm ≤ 32 MiB（`MAX_WASM_BYTES`）；ZIP 仅 stored/deflate，拒绝目录项/额外根条目 | 目录/ZIP 32 MiB；清单 64 KiB；`skill/SKILL.md` 64 KiB | 拒绝安装（`E_MANIFEST`/`E_ABI`） |
| 采集条目 | 至多 10,000 文件；单路径 1,024 字节；单文件 512 MiB；合计 2 GiB；压缩输入 2 GiB（`input.rs`：`MAX_INPUT_*`） | 同左 | 有界失败，不截断后提交（`E_INPUT`/`E_LIMIT`） |
| 输出/诊断/调用 | 输出 ≤ 256 MiB（`MAX_OUTPUT_BYTES`）；单次 `emit` ≤ 1 MiB（`MAX_EMIT_CHUNK`）；`result.json` ≤ 16 MiB（`MAX_RESULT_BYTES`）；诊断 ≤ 1,000 条、单条 ≤ 8 KiB（`MAX_DIAGNOSTICS`/`MAX_DIAGNOSTIC_BYTES`）；宿主调用 ≤ 1,000,000（`MAX_HOST_CALLS`）；单次 `read_at` ≤ 1 MiB（`MAX_READ_CHUNK`）且累计 ≤ 4 GiB（`MAX_READ_TOTAL`） | 输出 ≤ 256 MiB；stdout 事件 ≤ 64 MiB 或 100,000 行；stderr ≤ 1 MiB；诊断详情 ≤ 1,000 条 | 失败并丢弃暂存（`E_LIMIT`/`E_PLUGIN_DIAGNOSTIC`/`E_ABI`） |
| 执行预算 | 线性内存 256 MiB（`MAX_MEMORY_PAGES = 4096`，模块须声明最大值）；最多 1 表 ≤ 16,384 项（`MAX_TABLES`/`MAX_TABLE_ELEMENTS`）；fuel 5,000,000,000（`DEFAULT_FUEL`）；墙钟 120 s（`RunnerConfig.timeout` 夹紧 1 ms–120 s）；取消宽限 500 ms（`CANCEL_GRACE`）；子进程内存预算 1 GiB（`platform.rs::CHILD_MEMORY_LIMIT_BYTES`：Linux `RLIMIT_AS`、macOS `proc_pid_rusage` 采样 `phys_footprint`、Windows Job Object） | 原生进程树内存默认 1 GiB（清单可收紧 64–4096 MiB，宿主上限优先）；墙钟默认 120 s（最多 600 s）；不跨平台承诺 CPU 配额 | trap/超时/超限/内存超限终止并丢弃暂存（`E_TRAP`/`E_TIMEOUT`/`E_LIMIT`/`E_PROCESS`） |
| 宿主与 IPC | 七个 `et_v1` 宿主函数（`entry_count`/`entry_meta`/`read_at`/`emit`/`progress`/`diagnostic`/`cancelled`），负返回 `-1…-6`；`wasmi` fuel 耗尽映射 `E_LIMIT`，trap 映射 `E_TRAP` | 进程型 JSONL 控制通道 + `request.json`/输出文件；`EASYTOPO_JOB` 环境变量 | 负值锁定终态；限流/拒绝/背压 |
| 标准包 | 256 MiB；JSON 深度 64；实体合计 2,000,000（`topo_core::Limits::default()`；插件输出复核也用它） | 同左 | `E_LIMIT`/`E_JSON` 等（由校验器统一返回） |

> 余项说明：主线 `Spec.md`（4da4221）§3.3 另列“队列最多 8 个 1 MiB 数据块”与“子进程 1 GiB 预算由发布封装按平台强制并记录实测峰值”。当前 `runner.rs` 以 `MAX_EMIT_CHUNK` + `MAX_OUTPUT_BYTES` 的累计缓冲实现，未观察到独立 8 块队列符号；1 GiB 预算在 `platform.rs` 分平台实现，其中 macOS 为周期采样、Linux 为 `RLIMIT_AS`、Windows 为 Job Object，发布封装仍需按目标平台记录实测峰值。

**并发与背压**：

- 同一会话同一时刻至多一个前台导入；重复导入/更新请求按会话序号取代旧任务（现状：`load_request_seq` 校验）。
- 解析器输出经有界队列/事件上限传给宿主，消费端落后时生产端等待；等待必须可取消；暂存满即失败而非无限占用磁盘。
- 解码/索引/布局/图块共用受限计算池；图块线程上限 4、在途 96（现有 `MAX_TILE_WORKERS` / `MAX_INFLIGHT_TILES`）；`TilePool::submit` 在满载时返回 `false`，由界面延后/取消需求（现有 `apps/desktop/src/worker.rs:106-120`）。
- 取消令牌贯穿：读盘、解析、校验、索引、数通、布局、场景、渲染；取消后迟到结果必须因代次/请求序号失效。

**残余风险（必须如实记录）**：

| 风险 | 说明 | 缓解 |
|---|---|---|
| 原生包隔离不足 | 原生入口可执行任意代码；文件/网络隔离依赖 OS 沙箱，能力待验证 | 显式信任确认；最小权限/独立用户；工作目录与输入快照；超时与进程树终止；敏感数据不进入 job 目录 |
| 运行时漏洞 | Wasm 子进程内沙箱逃逸可能获得子进程 OS 权限；当前运行器以用户权限与继承环境启动（未 `env_clear`），无 chroot/namespace 文件沙箱 | 子进程以最小权限运行并清理环境；无网络/工程连接；父进程监护与终止；及时更新运行时；后续评估 OS 沙箱与签名分发；不声称 Wasm 等于 OS 隔离 |
| 内存/CPU 瞬时超限 | 操作系统内存计量非瞬时精确 | 父进程监护 + 进程预算 + 限额并行生效；记录超量；不以“平均低”替代峰值 |
| 阻塞宿主调用 | 燃料/epoch 无法中断阻塞 I/O | IPC 带期限、可关闭管道；父进程超时终止 |
| 暂存占满磁盘 | 输出/解压过大 | 独立配额、流式计量、失败清理、启动清遗留 |
| 恶意标准包 | 超大、深嵌套、重复键、坏 UTF-8、数字溢出 | 现有严格解码与 `Limits` 先行；先校验再索引 |
| 模型外泄/注入 | 采集数据含敏感信息或恶意提示 | 宿主代理外发授权/脱敏/结构校验/审计（§7） |

### 4.5 当前差距与迁移阶段

| 阶段 | 能力 | 退出条件 |
|---|---|---|
| 工作树 8dadbd7（旧版） | 直接 `.topo.json` 校验/布局/渲染；**无** `crates/topo-plugin`、`apps/plugin-runner` 与桌面插件入口 | 已有契约测试与夹具 |
| 主线 4da4221（当前开发基线） | 上述直接路径 + `.etplugin` v1.0 闭环：包校验/清单/输入快照/登记-版本-回退/匹配/wasmi 子进程运行/桌面插件管理；示例插件 `com.example.campus` 与双表/dump 黄金输入 | `sample_e2e`/`plugin_flow`/`topo-plugin` 测试覆盖 2/2/1、`phy-2` `down`、双表与 dump 字节一致、BOM/取消/超时/trap/诊断；平台内存监护仍需目标平台实测 |
| 拟议后续（不改变 v1.0 路径） | 未来托管协议/JSONL 与任意语言入口、最小图草案展开、LLDP 等更多 `.etplugin` 示例、SKILL/模型代理、OS 沙箱与签名分发 | 需新协议/ABI 版本 + 安全评审 + 02/01 对应验收 |

### 4.6 R1 首次接入与预览（全链路）

**R1 验收路径**（输入与期望包以 02 §1.2/§1.4 为唯一来源；本册 §5.8 给出 02 数据到 03 结论的复算表）：

1. 用户选择 02 §1.2 的合成 LLDP 邻居 CSV（表头 `local_device,local_port,remote_device,remote_port`；两行对向记录），或直接提供 02 §1.4 的等价标准包。
2. 若走文件转包：按 02 最短路径 `lldp_min.py` 或 §1.3 `lldp_to_package.py` 离线生成 `campus-lldp.topo.json`。现有 `.etplugin` 托管入口（主线 4da4221）需要能处理该 CSV 的 wasm32 插件：宿主清点条目 → `match_candidates` → 用户确认 → 解析器经 `et_v1` 输出标准包 → 宿主暂存；但仓库随附的示例插件 `campus-dual-table` 只匹配 `inventory.csv`/`circuits.csv` 或 `campus.dump`（输入与 ID 不同，共同验收是 2/2/1），因此 R1 LLDP 样本在当前仓库仍走外部程序直出，或由开发者自写 LLDP `.etplugin`。最小图草案（`output_profile:"draft"`，02 §4）只在拟议托管协议中由宿主展开，当前 `.etplugin` 与离线直出都不使用草案。
3. 标准包进入 `validate_bytes`：严格解码 → 版本/结构 → 引用/层校验 → 归一化 `Snapshot` → `NetworkIndex`（+ 可选 `Datacom`）。
4. 校验通过：布局 → 场景 → 首帧与拾取索引；主线程核对会话/任务/代次后切换；界面显示 2 设备、2 端口、1 物理链路，链路 `lldp-556ab3c7ff21893d` 方向 `both`。
5. 证据追溯：链路扩展 `org.easytopo.evidence` 的 `sides:["a","b"]` 与 `sources` 行号 2/3 可定位回 CSV；证据语义解释与 UI 追溯为拟议，当前校验器只保留扩展。
6. 重复导入：同一输入连续执行两次输出逐字节一致；宿主再次导入同一包按无变化处理；追加重复两行后仍为 1 条链路，`sources` 保留 4 条（行 2–5，02 §1.6.1）。
7. 悬空端点（02 §1.6.3）：`links[0].target_port` 改为 `CORE-01:GE9_9_9` → `E_REF`、`pointer=/links/0/target_port`、`entry=CORE-01:GE9_9_9`、`entity_id=lldp-556ab3c7ff21893d`；本次不提交，上次有效图仍可用。
8. 失败/取消/超限：丢弃暂存，旧图保持；可重试或改选解析器（02 §1.6.4）。

**现状对照（主线 4da4221 / 工作树 8dadbd7）**：步骤 1、3、4 的标准包直读、校验、索引、布局、场景与拾取在两条分支都已有代码；步骤 2 的外部程序直出是当前可运行路径（02 的 `verify_package.py`/`test_lldp.py` 是文档脚本，不是仓库可执行程序）。`.etplugin` 安装/匹配/子进程运行闭环在主线 4da4221 已实现并由 `campus-dual-table` 示例覆盖（`apps/plugin-runner/tests/sample_e2e.rs`、`apps/desktop/tests/plugin_flow.rs`），工作树 8dadbd7 不含该实现；它验证的是另一份输入（双表/dump）的同一 2/2/1 验收，不是 LLDP 样本。步骤 4 的证据追溯 UI、步骤 5 的宿主重导入合并、步骤 7 的参考校验器与步骤 9 的草案展开仍为 02 文档/拟议能力；仓库现有 `topo-core` 校验与 `fixtures/invalid` 覆盖同构反例，对应契约测试为 `crates/topo-core/tests/package_contract.rs`。

### 4.7 R2 包校验、扩展与兼容

- **校验顺序**：版本支持优先于字段错误；严格 JSON（BOM、重复键、多根值、非法数字、非法 UTF-8）先于结构；结构先于跨记录引用/层/自连；错误阻止提交，告警允许打开（现有 `validate.rs` 与 `fixtures/invalid/manifest.json`）。
- **扩展策略**：未知根字段报错；厂商/私有数据只可置于 `extensions`；数通语义扩展固定命名空间 `cn.easytopo.datacom`，未知字段在语义层忽略并保留原 JSON（现有 `Datacom` 行为，`DATACOM_EXTENSION`、`DATACOM_ISSUE_LIMIT = 256`）。
- **兼容映射**：解析器声明输出协议版本；宿主只接收兼容版本；版本不匹配给出明确诊断而不是猜测转换。历史标准包无需重新解析，直接由当前校验器按 v1.0 规则读取。
- **跨文件前向引用**：标准包内 `ID` 允许前向引用（引用先解析后校验）；跨文件（例如解析器把多份采集汇总成一份包）必须先合并到同一标准包再校验，不在宿主侧引入隐式跨包引用。
- **协议细节**：清单字段、ABI、错误码、限额数值以 [02-parser-design.md](./02-parser-design.md) 为准。

---

## 5. 标准包校验、索引与拓扑投影（R3）

### 5.1 从字节到拓扑投影的数据路径

| 阶段 | 输入 | 输出 | 失败语义 | 现有实现 |
|---|---|---|---|---|
| 1. 读取 | 文件/暂存字节 | 字节流（≤ 256 MiB） | `E_IO`/`E_LIMIT`/`E_CANCEL` | `load_pipeline_cancellable`、`validate_file` |
| 2. 解码 | 字节 | 严格语法树 + 位置 | `E_JSON`（BOM/UTF-8/重复键/多根/溢出） | `parser::parse_json`、`validate_bytes` |
| 3. 版本/结构 | 语法树 | 原始记录 | `E_VERSION`、`E_SCHEMA` | `validate_required_schema_version`、`validate_*` |
| 4. 跨记录校验 | 原始记录 | 规范化实体 | `E_DUP`、`E_REF`、`E_GROUP`、`E_LAYER`、`E_ENDPOINT` | `validate_groups/nodes/ports/links` |
| 5. 告警与归一 | 校验后记录 | `Snapshot`（不可变） | `W_LOOP`、`W_ISOLATED`、`W_COINCIDENT` | `build_*`、`Snapshot` |
| 6. 索引 | `Snapshot` | `NetworkIndex`（稠密 ID、邻接、支撑反向表） | 取消 → `E_CANCEL` | `NetworkIndex::from_snapshot_cancellable` |
| 7. 数通语义 | `Snapshot`+索引 | `Datacom`（可选、非致命问题） | 仅取消失败 | `Datacom::from_snapshot_cancellable` |
| 8. 证据/身份与业务语义层（拟议） | 快照 + 来源/证据 + 扩展 | 证据图、冲突、时间、服务索引 | 扩展引用失效报拟议 `W_EXTENSION_REF` 并隔离，基本图保留（§6.8） | 尚无；在 §5.4–§5.7、§6.8 设计 |
| 9. 布局 | 快照（+数通语义/锚点） | 坐标建议 | `LayoutError`（含取消） | `topo_layout::place` / `datacom_layout` |
| 10. 场景/投影 | 快照 + 坐标 + 视图 | `Scene`、`Projection`、拾取索引 | `RenderError` | `Scene::from_validated`、`Projection::new` |
| 11. 分析（可选） | 场景 + 索引 + 知识 | 关系/影响结果 | 返回 `None`/空 | `IncidentAnalysis`、`RelationDirectory` |

### 5.2 核心不变量

| 编号 | 不变量 | 执行点 | 验证 |
|---|---|---|---|
| INV-01 | 同种类实体 ID 全局唯一；端口也按全网唯一 | 校验器 ID map | `package_contract`、`fixtures/invalid/duplicate-id.json` |
| INV-02 | 所有引用（端口→节点、链路→端口、组父、supports）必须可解析 | 跨记录校验 | `missing-endpoint.json`、`diff` 测试 |
| INV-03 | 链路两端设备必须包含该链路层；supports 方向只允许 l3→l2/physical、l2→physical | `validate_links` | `reverse-support.json` |
| INV-04 | 组森林无环且深度 ≤ 32 | `validate_groups` | `group-cycle.json`、组深度测试 |
| INV-05 | 标准包是单个 UTF-8 JSON，无 BOM、无重复键、无多根值、深度 ≤ 64、数值有限 | 解码/校验 | `fixtures/invalid/*` |
| INV-06 | 实体合计 ≤ 2,000,000，字节 ≤ 256 MiB；不截断提交 | `Limits` | `limits_are_enforced_before_commit` |
| INV-07 | 双向链路只占一条实体；`both` 在两个方向各建邻接项；并行边与自环全部保留 | 索引 | `index.rs`、渲染测试 |
| INV-08 | 状态只来自源快照，不由 UI 猜测补全 | 归一/渲染 | `Status` 默认 `unknown` |
| INV-09 | 聚合/折叠只影响呈现，不丢失真实 ID | 场景/渲染/拾取 | `render_contract`、`scenario_packages` |
| INV-10 | 候选失败不替换当前快照；快照切换携带匹配的命中/画面 | 管线/应用 | `handle_loaded`、M0 设计 |
| INV-11 | 同一输入连续执行两次输出逐字节一致；重复行不生成第二实体/链路，来源按原始记录保留（02 §1.6.1：追加两行后仍 2/2/1、`sources` 4 条）；宿主重导入同一包按无变化/合并证据处理 | 解析器输出/归一（拟议） | 02 §1.6.1、R1 幂等验收 |
| INV-12 | 证据、观测、推断、候选、人工修订可区分，不互相覆盖；`candidate` 不进入默认事实统计与“仅已证实” | 证据层（拟议，02 §3.11/§7.5） | 证据模型测试 |
| INV-13 | 分析结论必须带证据引用；未知/缺证据不得伪装成确定；主例 `missing_evidence` 必须暴露 | 分析层（拟议） | 反例与置信度测试（01 §8.5） |
| INV-14 | 模型输出永远不能产生 `confirmed`；非法 schema/伪造证据引用丢弃；最终标准包仍过同一校验 | AI 代理（拟议，02 §7.3） | 02 §7.9 R6 用例 |

### 5.3 增量算法与不变量

**目标**：大图与重复导入不应全量重建所有派生结构；但“增量”必须可证明地等价于“全量”。

**规范化哈希**：

```text
canonical_hash(package):
    write schema_version, network_id, name
    for kind in [groups, nodes, ports, links] sorted by id:
        write canonical JSON of record (由 02 定义的规范序列化)
    write canonical JSON of root extensions (键排序)
    → sha256
```

**键控差异（重导入）**：

```text
diff(old, new):
    for kind in [groups, nodes, ports, links]:
        old_by_id = map(old[kind], id)
        new_by_id = map(new[kind], id)
        for id in old_by_id ∩ new_by_id: compare canonical field set
            unchanged | modified(fields)
        for id in new_by_id - old_by_id: added
        for id in old_by_id - new_by_id: removed
    # 位置：固定点 > 人工位置 > 新包坐标 > 旧自动位置 > 自动补位（Spec §4.3）
```

**派生重建策略**：

| 派生 | 何时全量 | 何时增量 | 正确性条件 |
|---|---|---|---|
| `NetworkIndex` | 快照身份变化（新包/撤销/重做） | 无（现有由快照重建） | 新快照全部引用已校验 |
| 数通 `Datacom` | 快照身份变化 | 无（基于快照提取） | 结果按快照缓存，不跨快照复用 |
| 布局 | 初次/方案重排/强制分层 | 局部精排、单点拖动只算受影响区域（拟议） | 固定点/人工位置边界不移动 |
| 场景几何 | 新快照/重投影 | 位置更新报告仅处理移动节点及关联边（现有 `PositionUpdateReport`） | 未变几何的图块内容键不变 |
| 图块缓存 | 快照/视图/层/DPI/折叠等变化按 `TileContentKey` 失效 | 平移复用同键；局部变化使受影响块失效（现有） | 内容键覆盖全部呈现输入 |
| 业务反查索引 | 映射版本/快照变化 | 按业务键增量更新（拟议） | 索引可重建且与全量等价 |
| 影响分析 | 按请求计算 | 邻域 BFS 在请求内完成；不做跨请求缓存（先保证正确） | 结果只读快照/规则版本 |

**复杂度目标**：

- 校验与索引：`O(N + E + P + G)`（N 设备、P 端口、E 链路、G 组）；哈希/排序另计 `O(n log n)`。
- 布局初排：目标 `O(N + E)` 加稳定排序/局部碰撞成本（`docs/架构设计方案.md` 的设计目标）。
- 邻域分析：`O(V + E)`（受半径/层/方向/平面过滤，实际访问更少）。
- 重导入 diff：`O(n log n)`（按 ID 排序）；避免按名称或数组顺序匹配。

### 5.4 证据、观测、推断、人工修订；身份、命名、时间与多源冲突

**证据扩展约定（拟议，唯一规范来源为 02 §3.11）**：标准包不定义证据与时间字段；推荐使用 `org.easytopo.evidence`。实体级字段：`state`（`confirmed`/`candidate`/`conflicted`/`missing`，有来源时默认 `confirmed`）、`sides`（`a`/`b`，双向为 `["a","b"]`，单侧为 `["a"]` 或 `["b"]`）、`observed_at`（RFC 3339 UTC，未知不写）、`sources[]`（`file`/`uri`/`pointer`、`line` 从 1 起、`record`、`side`、`assumed`、`sha256`）、`parser`（`{id,version}`）。根级 `org.easytopo.evidence.claims[]` 承载跨实体声明/缺口：`subject.kind` 可取 `node|port|link|group|service`，`state`、`statement`、`sources[]`、`rationale`、`assumed`。`assumed:true` 必须用于合成/假设数据；`confirmed` 无来源时宿主标“无来源声明”，不当作已证实；`candidate` 不参与默认事实统计与“仅已证实”视图。**现状边界**：`topo-core` 只校验扩展外层（反向域名命名空间 + 对象值）并原样保留 JSON，不解释 `org.easytopo.evidence` 语义；证据合并、候选过滤、追溯 UI 与业务投影为拟议宿主能力。扩展引用的分层诊断边界见 §6.8：标准校验错误按既有 `E_*`，已识别扩展中悬空/归属错误的业务引用由拟议增强语义层报 `W_EXTENSION_REF`（warning）。

| 类别 | 定义 | 例子 | 写入位置 | 可否覆盖采集事实 |
|---|---|---|---|---|
| **证据（evidence）** | 来自原始采集的可追溯片段 | 一条 LLDP 邻居记录、一条接口状态日志 | 标准包 `extensions["org.easytopo.evidence"]`（扩展约定，拟议语义）或宿主证据层 | 否；作为来源保留 |
| **观测（observation）** | 对同一事实的多次独立证据 | 双向 LLDP 互相确认、同端口多次采样 | 证据层聚合（`sides`/`sources` 累积） | 否；合并为观测集合 |
| **归一事实（normalized fact）** | 通过校验的标准包实体 | 设备、端口、链路、状态 | `Snapshot`（标准字段） | 是（由导入生成，每次新快照） |
| **推断（inference）** | 规则或分析基于事实/知识得出的结论 | “此业务受影响”“冗余降级” | 分析结果（带规则版本/置信度） | 否；只读输出 |
| **候选声明（candidate）** | 未证实的关系/属性/缺失补全，含 AI 候选 | 转发模式候选、候选业务绑定 | `org.easytopo.evidence.claims[]`（`state:"candidate"`） | 否；默认不进入事实统计 |
| **人工修订（manual revision）** | 用户明确编辑 | 位置、分组、固定、折叠、人工确认的业务映射 | 编排/工程存储 | 不覆盖采集原值；以覆盖/标注表达 |

**身份与命名作用域**：

- 实体身份是 `(network_id, kind, id)`；`id` 按 ASCII 整串、区分大小写、不可含空白或控制字符。
- **显示名不是身份**：重名允许（端口名可跨设备重名），匹配与差异必须用稳定 ID。
- 命名作用域：`network_id` 限定了整张网络；端口 ID 全网唯一；组、设备、链路各自唯一。
- 设备替换必须换新 ID；改 ID 视为删除+新增，不能按名称猜测。
- 来源证据可以记录原始名称/接口号，但规范图只引用稳定 ID。

**时间与多源冲突**：

| 维度 | 策略 |
|---|---|
| 采集时间 | 证据携带观测时间；快照表达“本次采集视图”，不假装实时 |
| 多份采集 | 同一 `network_id` 的重复导入按时间/来源对比；冲突项列出“来源 A 值 vs 来源 B 值 + 时间”，不静默合并 |
| 不同 `network_id` | 禁止叠加；新建工程 |
| 版本差异 | 设备型号/版本作为知识匹配输入；能力未知则输出未知 |
| 顺序冲突 | 端口移属、链路换端、`forward` 反转列为结构变更需确认；`both` 只交换两端顺序视为等价 |

### 5.5 LLDP 双向归并、并行边与悬空端点

**输入语义**：每条 LLDP 邻居记录给出本端设备/端口与对端设备/端口（合成 CSV 见 02 §1.2，本文 §5.8 只做复算）。一条物理链路在两个方向上通常会被两端各报告一次。

**归并规则（与 02 §1.2/§1.6/§9.3 对齐；证据字段以 02 §3.11 为准）**：

1. **端点身份与层声明**：设备 ID 使用稳定设备键（R1 直接使用设备名 `ACC-01`、`CORE-01`）；端口 ID 为 `<设备ID>:<净化接口名>`（仅保留 `[A-Za-z0-9._:-]`，其余字符替换为 `_`；全局冲突时按 `base.N` 递增，N 从 2 起，02 §1.3 `build_port_ids`），接口原名放端口 `name`（R1：`ACC-01:GE0_0_48`/`GE0/0/48`，`CORE-01:GE1_0_1`/`GE1/0/1`）。**层必须区分四件事**：① R1 的节点 `layers:["physical"]` 由解析器/脚本在标准包中显式声明（02 §1.3 输出），不是宿主从链路反推；② 宿主用 `crates/topo-core/src/model.rs` 的 `Node.layers: LayerMask` 保存声明，`crates/topo-core/src/validate.rs::check_endpoint_layer` 校验链路两端设备包含该链路层（`E_LAYER`），`crates/topo-core/src/index.rs` 的 `NetworkIndex::node_layers`（`LayerBitset`）按声明层建索引；③ 真实协议层是 `Layer::{Physical,L2,L3}`（链路的 `layer` 与 `supports` 约束、节点声明层），与布局行无关；④ 布局自动分层只决定纵坐标：`crates/topo-layout/src/lib.rs` 的 `place`/`compute_row_levels` 使用 `Tier::layer_row()`/`Tier` 与 BFS 排布 `node.tier`，`apps/desktop/src/pipeline/datacom_layout.rs` 的 `resolve_levels`/`layered_positions` 使用 `Datacom::resolve_level`（`LevelFacts`、`LevelSource::{Explicit,CustomRoles,SolutionRole,TopologyRole,BaseTier}`）做语义分层，均不修改 `Node.layers`；`Tier` 缺省 `unknown`。仅拟议的最小图草案展开（02 §4.3，未实现）会由宿主从连接推导设备 `layers`；R1 直出与当前宿主不把布局分层当协议层。
2. **无向键与确定性 ID**：归一化端点为 `(port_id)`；按无序端点对归并（规范化后取 `a ≤ b`），链路 ID 为 `sha256(f"{a}\n{b}")` 前 16 位十六进制加 `lldp-` 前缀（02 §1.3），对输入行顺序不敏感（R1 为 `lldp-556ab3c7ff21893d`）。输出按 ID 排序节点/端口/链路，保证同一输入逐字节一致。
3. **双向证据合并**：两条镜像记录归并为一条 `direction:"both"` 链路，`sources` 保留两条来源（`file`、`line`、`side`、`record`）；`sides` 为 `["a","b"]`。**重复输入**（02 §1.6.1）：追加两行相同记录后实体仍为 2/2/1，链路 ID 不变，`sources` 变为 4 条（行 2–5 均保留）；同一输入连续执行两次输出逐字节相同；宿主再次导入同一包按无变化处理或合并证据，而不是新增第二张图。
4. **并行边保留**：只有同一稳定链路 ID 的镜像记录才合并证据；不同链路 ID 即使端口对相同也不得按端口对去重（02 §9.3 硬规则 7）。同一对设备、不同端口对必须是不同链路（02 §1.6.2：追加 `ACC-01:GE0_0_47 ↔ CORE-01:GE1_0_2` 后为 **2 设备、4 端口、2 链路**，第二条 ID 为 `lldp-e4eb31764fde6167`）。同机不同端口自环保留（现有校验器允许并告警）。
5. **悬空端点**：任一端无法解析到设备/端口时不创建虚构设备或接口；R1 反例（02 §1.6.3）把 `links[0].target_port` 改为 `CORE-01:GE9_9_9`，标准校验报 `E_REF`，`pointer=/links/0/target_port`、`entry=CORE-01:GE9_9_9`、`entity_id=lldp-556ab3c7ff21893d`；本次导入不提交。解析器自身发现缺设备/缺配对依据时可用 `P_*` 诊断（02 §6.3）。
6. **证据可追溯**：最终图中每条链路可反查到其证据条目（来源文件、行号、方向侧、原始记录），满足 R1“双向证据可追溯”。单侧记录（如 02 §8 的 `wlan-assoc`）用 `sides:["a"]` 表达，不能伪造成双侧。

**与现有能力的衔接**：标准包 v1.0 支持链路 `direction: both`、`supports` 承载关系、`extensions` 保留扩展；`NetworkIndex` 已经为 `both` 在两个方向建立邻接项而不复制实体（`crates/topo-core/src/index.rs`）。`org.easytopo.evidence` 是扩展约定：当前校验器只保留扩展对象，不解释证据语义；证据合并与追溯 UI 属拟议宿主能力，不改标准字段语义。

### 5.6 重复 IP/VLAN/VRF、版本差异与跨文件前向引用

| 情形 | 处理原则 |
|---|---|
| 同一 IP 出现在多个端口/设备 | 不自动去重；保留所有归属，作为“冲突/多归属”证据；业务映射需规则判断（VRF/VLAN/接口关系） |
| 同一 VLAN 同名/同号多实例 | 按作用域（设备/VRF/接口/聚合）建模；未知作用域不合并 |
| 同一 `vrf` 字符串跨设备 | 不在全局做唯一化；按作用域（网络/站点/设备/实例，§6.8）与知识/规则解释，同名跨域不合并；字符串原值保留（现有 `LinkFacts.vrf` 保留原值） |
| 同一 `vni` 重复 | 不改写、不猜测；作为潜在冲突证据，交规则层判断 |
| 设备型号/版本不同 | 知识层给出能力差异；无法确认能力时降低置信度，不把“某型号不支持”硬编码为全局规则 |
| 跨文件前向引用 | 先合并到一个标准包再校验；包内允许前向引用；不建立跨包隐式引用 |

### 5.7 坏包、原子发布、重试幂等、取消/崩溃恢复与快照差异

**坏包处理**（现有 + 拟议）：

- 解码/结构/引用/层/组/自连/限额失败：返回诊断，旧图保留。现有 `fixtures/invalid/manifest.json` 覆盖 15 类反例，每类带期望代码与定位。
- 解析器产出“非完整 JSON/附带日志/多文档”：宿主拒绝（`Spec.md` §3.2 语义），不把部分结果提交。
- 解析器输出超出限额：明确失败，不截断后以成功状态提交。
- 只有通过完整校验且无 error 诊断的输出才可进入提交候选。

**原子发布**：

```text
prepare_candidate(bytes):
    staged = parser_or_file_bytes
    package = validate_bytes(staged)      # 失败 → 丢弃 staged
    positions = layout(package)            # 失败 → 丢弃
    scene, hit = build_scene_and_pick(...) # 失败 → 丢弃
    return Candidate(package, positions, scene, hit)
commit(candidate):
    if session/task/base_edit_gen/projection still match:
        swap snapshot + scene + hit + history atomically (主线程单点)
    else:
        drop candidate (迟到结果)
```

- 图块/命中/文字层必须与快照同版；过期帧禁止上屏（现有 `TileContentKey` 与投影代次）。
- 取消/关闭：撤销候选提交资格，唤醒/终止阻塞 I/O，计算在分块边界检查取消；清理暂存。
- 崩溃恢复（拟议）：工程可恢复副本；解析器任务暂存以任务目录为单位，异常退出后下次启动清理；不自动覆盖原工程。

**重试幂等**：

- 同一输入重试：应得到相同规范快照哈希与相同实体集合。
- 解析器输出中的随机 ID、时间戳、顺序若影响规范哈希，应在解析器或归一化规则中稳定化；否则不能承诺幂等。
- 失败重试不累积证据、不产生半成品实体。
- 更新应用（同一 `network_id` 的新快照）只在新包校验与首帧准备完成后提交；失败保留旧快照与编排。

**快照差异**：

- 差异按实体种类 + 稳定 ID 计算新增/删除/修改/不变/结构冲突。
- 冲突必须明确展示；删除受人工编排保护的对象列出受影响视图/组。
- `both` 仅交换两端顺序视为等价；`forward` 反转、换端、端口移属为结构变更需确认。
- 变更摘要可用于预检和验收（R1 幂等、R3 追溯、R5 影响）。

### 5.8 R1 全链路推演：合成 LLDP 邻居 CSV（唯一数据源：02 §1.2/§1.4）

**输入（与 02 §1.2 完全相同）**：

```csv
local_device,local_port,remote_device,remote_port
ACC-01,GE0/0/48,CORE-01,GE1/0/1
CORE-01,GE1/0/1,ACC-01,GE0/0/48
```

**期望标准信息包**：完整 JSON 以 **02 §1.4** 为唯一规范来源（本文不再复制整段 JSON，避免与 02 漂移）。复现路径：按 02 最短路径的 `lldp_min.py` 运行 `python3 -B lldp_min.py`，或按 02 §1.3 的 `lldp_to_package.py lldp_neighbors.csv campus-lldp.topo.json` 生成，结果应与 02 §1.4 逐字节一致。

**从 02 §1.4 提取的关键事实（03 的输入）**：

| 对象 | 02 §1.4 的实际值 | 宿主归一化 |
|---|---|---|
| 根 | `schema_version="1.0"`、`network_id="campus-lldp"`、`name="LLDP 邻居快照"` | `groups=[]`、根 `extensions` 缺省空对象 |
| 节点（2） | `ACC-01`、`CORE-01`；`layers=["physical"]`；省略 `tier`/`status`/`group_id`/`position` | `tier=unknown`、`status=unknown`、无组、无源坐标 |
| 端口（2） | `ACC-01:GE0_0_48`（`node_id=ACC-01`，`name=GE0/0/48`）、`CORE-01:GE1_0_1`（`node_id=CORE-01`，`name=GE1/0/1`）；省略 `status` | `status=unknown` |
| 链路（1） | `id=lldp-556ab3c7ff21893d`、`layer=physical`、`source_port=ACC-01:GE0_0_48`、`target_port=CORE-01:GE1_0_1`、`direction=both`；省略 `name`/`status`/`supports` | `name` 缺省为链路 ID、`status=unknown`、`supports=[]` |
| 证据（链路扩展） | `extensions["org.easytopo.evidence"] = {state:"confirmed", sides:["a","b"], sources:[{file:"lldp_neighbors.csv", line:2, side:"a", record:"ACC-01,GE0/0/48,CORE-01,GE1/0/1"}, {file:"lldp_neighbors.csv", line:3, side:"b", record:"CORE-01,GE1/0/1,ACC-01,GE0/0/48"}]}` | 扩展原样保留；语义解释属拟议宿主能力 |

**逐步复算到 03 结论**：

1. **校验**：把 02 §1.4 包交给现有 `topo_core::validate_bytes`（`crates/topo-core/src/lib.rs:88`）。结果应为 `Ok(ValidatedPackage)`：2 节点、2 端口、1 链路；无 error、无 warning（无自环、无孤点、无重合坐标）。若用 02 参考校验器 `verify_package.py`，期望 `errors=0 warnings=0`（02 §1.5）。
2. **索引**（`crates/topo-core/src/index.rs`）：`nodes_by_id` 2 项、`ports_by_id` 2 项、`links_by_id` 1 项；`link_edges[0]` 的稠密索引经 ID 表解析后对应 `source_port=ACC-01:GE0_0_48`、`target_port=CORE-01:GE1_0_1`、`source_node=ACC-01`、`target_node=CORE-01`、`layer=Physical`、`direction=Both`；`links_by_layer[physical]` 含 1 项；`node_layers` 中两台设备都含 `physical` 位；`adjacency` 为 `both` 在两台设备各建 1 条方向为 `Both` 的邻接项（共 2 条邻接项），但实体链路仍只有 1 条；`supports_by_link`/`supported_by` 为空；`ports_by_node`、`links_by_port` 各设备/端口 1 项。
3. **数通语义**：该包没有 `cn.easytopo.datacom` 扩展 → `Datacom` 为空（`has_data()==false`）、无数通问题；布局走 `topo_layout::place`（`crates/topo-layout/src/lib.rs:120`），因无源坐标而自动放置，结果确定性且按稳定 ID 解决平局。
4. **投影与渲染**：`Scene` 统计应为 2 节点 / 2 端口 / 1 链路、0 并行组、0 自环；物理层投影显示 1 条链路；`pick_at` 可命中两台设备与链路；证据追溯（拟议 UI）读取 `org.easytopo.evidence.sources` 可定位到 `lldp_neighbors.csv:2` 与 `:3`，并显示 `sides=["a","b"]`。
5. **幂等**（02 §1.6.1）：同一输入连续执行两次，输出逐字节一致；在 CSV 末尾追加两行相同记录后重新生成，实体仍为 2/2/1、链路 ID 不变，`sources` 变为 4 条（行号 2、3、4、5 均保留）；宿主再次导入同一包应按“无变化/合并证据”处理，不新增第二张图（02 §3.9）。
6. **并行变体**（02 §1.6.2）：追加 `ACC-01,GE0/0/47,CORE-01,GE1/0/2` 及对向记录后，期望 **2 设备、4 端口、2 链路**；第二条链路 ID 为 `lldp-e4eb31764fde6167`。宿主不得因“同一对设备”而合并；渲染可按并行边分槽，但原始链路 ID 不能丢。
7. **悬空端点**（02 §1.6.3）：把 `links[0].target_port` 改为 `CORE-01:GE9_9_9` 后，标准校验返回 `E_REF`、`pointer="/links/0/target_port"`、`entry="CORE-01:GE9_9_9"`、`entity_id="lldp-556ab3c7ff21893d"`；本次不提交，上一次有效图/输出保持可用。仓库同构反例见 `fixtures/invalid/missing-endpoint.json`（`/links/1/target_port` + `missing`）。
8. **失败不覆盖**（02 §1.6.4）：转换器用临时文件 + 原子替换；宿主在解析/校验/布局任一失败时只丢弃暂存，保留旧图与旧工程；修正后重验通过即可。
9. **草案边界**（02 §4）：02 §4.2 的最小图草案只用于拟议托管路径；宿主展开后与 §1.4 语义等价（证据位于根 `extensions["org.easytopo.evidence"].claims[]` 而非链路扩展，属两种合法放法）；**R1 验收以 02 §1.4 标准包为准**。草案不是 `.topo.json`，当前校验器会以 `E_SCHEMA` 拒绝 `draft_version`。

**现状对照**：仓库已实现步骤 1–4 的标准包直读、校验、索引、布局、场景与拾取；`desktop --file campus-lldp.topo.json` 是 02 §1.7 列出的现有入口。步骤 4 的证据追溯 UI、步骤 5 的宿主重导入合并、步骤 9 的草案展开均为拟议；02 的 `verify_package.py`/`test_lldp.py` 是文档脚本，不是仓库可执行程序。仓库对应契约测试为 `crates/topo-core/tests/package_contract.rs`；`.etplugin` 插件闭环测试见 §9.3（主线 4da4221）。

**两条接入路径的输入与共同验收（02 §5.2.5）**：

| 路径 | 输入 | 产出 | 共同验收 |
|---|---|---|---|
| 外部程序直出（R1 LLDP，现有） | `lldp_neighbors.csv`：`ACC-01,GE0/0/48,CORE-01,GE1/0/1` 及其反向记录 | `campus-lldp.topo.json`：2 节点/2 端口/1 链路 `lldp-556ab3c7ff21893d`，`direction=both`，证据 `sides=["a","b"]` 行 2/3 | 2 设备 / 2 端口 / 1 物理链路；通过同一 `topo-core` 校验并进入同一布局/画布 |
| `.etplugin` 离线插件（主线 4da4221 示例） | `dual-table/{inventory,circuits}.csv` 或 `merged/campus.dump`（`pe-01`、`ag-01`） | 插件输出经 `validate_bytes` 与 `expected.topo.json` 快照一致：2 设备/2 端口/1 链路 `phy-2`（`down`） | 同左（2/2/1）；双表与 dump 输出逐字节相同（`apps/plugin-runner/tests/sample_e2e.rs`、`apps/desktop/tests/plugin_flow.rs`） |

两者输入与 ID 不同，**不能互相替代或混用**：示例插件不解析 LLDP CSV，外部脚本也不走插件 ABI；共同点是同样输出标准信息包 v1.0、经同一校验与管线，并同样验收 2/2/1。

### 5.9 R4/R5 全链路推演：仓储 PDA 经 WLAN 访问 WMS（唯一数据源：02 §8 / 01 §8）

> **假设声明**：本案例全部设备名、地址、容量、业务关系均为合成假设，与 [02-parser-design.md](./02-parser-design.md) §8 和 [01-product.md](./01-product.md) §8 同源，不对应真实网络/设备/配置。包 `network_id="warehouse-wlan-demo"`，共 **5 台设备、14 个端口、8 条链路**；02 §8.3 在根 `org.easytopo.service`、`org.easytopo.evidence.claims[]` 各项、`org.easytopo.wlan`、`org.easytopo.capacity` 及证据 `sources[]` 带 `assumed:true`（`wms-access`/`wms-l3` 未附扩展，仅标准字段；`trunk-m1` 无 evidence 来源条目，只有 capacity 扩展）；这些扩展是 02 §8.2 定型的【拟议】语义约定，当前校验器只校验扩展外层并保留 JSON，不解释语义。完整 JSON 以 **02 §8.3** 为准，本文不重复整包，只列复算所需事实与推导。

#### 5.9.1 输入包事实（02 §8.2/§8.3）

**设备（5）**：

| 设备 | 层级 / 层 | 状态 | 说明 |
|---|---|---|---|
| `PDA-01` | `access` / `l2` | `up` | 仓储手持终端（客户端）；仅无线关联，无物理端口 |
| `AP-01` | `access` / `physical,l2,l3` | `up` | 无线接入点；CAPWAP 控制端点；上联 `GE0_0_24` 接 `CORE-01` |
| `CORE-01` | `core` / `physical,l2,l3` | `degraded` | 核心交换机；连接 AP、AC 聚合与 WMS 服务器（本案例无独立汇聚/防火墙设备） |
| `AC-01` | `aggregation` / `physical,l2,l3` | `degraded` | 无线控制器；CAPWAP 控制端点；是否承载数据取决于转发模式（未知） |
| `WMS-SRV-01` | `unknown` / `physical,l2,l3` | `up` | WMS 服务器（服务端） |

**端口（14）**：`PDA-01:WLAN0`、`AP-01:Radio0`、`AP-01:GE0_0_24`、`AP-01:capwap0`、`CORE-01:GE0_0_24`、`CORE-01:10GE1_0_1`、`CORE-01:10GE1_0_2`、`CORE-01:Eth-Trunk1`、`CORE-01:GE0_0_10`、`AC-01:10GE1_0_1`、`AC-01:10GE1_0_2`、`AC-01:Eth-Trunk1`、`AC-01:capwap0`、`WMS-SRV-01:eth0`。其中 `10GE1_0_2` 在 `CORE-01` 与 `AC-01` 均为 `down`；`Eth-Trunk1` 两端均为 `degraded`；`capwap0` 两端为 `unknown`。

**链路（8）**：

| 链路 ID | 层 / 方向 | 两端 | 状态 | 支撑 / 作用（02 §8.2） |
|---|---|---|---|---|
| `wlan-assoc` | `l2` / `both` | `PDA-01:WLAN0` ↔ `AP-01:Radio0` | `up` | 无线关联；逻辑 L2 链路；证据 `sides:["a"]`（单侧） |
| `ap-uplink` | `physical` / `both` | `AP-01:GE0_0_24` ↔ `CORE-01:GE0_0_24` | `up` | AP 物理上联；双向证据 `sides:["a","b"]` |
| `trunk-m1` | `physical` / `both` | `CORE-01:10GE1_0_1` ↔ `AC-01:10GE1_0_1` | `up` | Eth-Trunk1 成员 1；标称 10,000 Mbps（假设） |
| `trunk-m2` | `physical` / `both` | `CORE-01:10GE1_0_2` ↔ `AC-01:10GE1_0_2` | `down` | Eth-Trunk1 成员 2；标称 10,000 Mbps（假设）；**故障对象**；证据 `confirmed`，来源 `interface_status_assumed.csv` 第 3/4 行 |
| `ac-agg` | `l2` / `both` | `CORE-01:Eth-Trunk1` ↔ `AC-01:Eth-Trunk1` | `degraded` | `supports:["trunk-m1","trunk-m2"]`；标称 20,000 Mbps、存活成员标称合计 10,000 Mbps（假设，`basis` 写明未采利用率/哈希） |
| `capwap-ctrl` | `l3` / `both` | `AP-01:capwap0` ↔ `AC-01:capwap0` | `up` | `supports:["ap-uplink","ac-agg"]`；`org.easytopo.wlan.plane="control"`、`protocol="CAPWAP"`（**控制依赖**） |
| `wms-access` | `physical` / `both` | `CORE-01:GE0_0_10` ↔ `WMS-SRV-01:eth0` | `up` | 服务器接入 |
| `wms-l3` | `l3` / `forward` | `WMS-SRV-01:eth0` → `CORE-01:GE0_0_10` | `up` | `supports:["wms-access"]` 是同一服务器接入段上的跨层支撑（不另计一跳）；仅“服务端→核心”一个 L3 段，不含反向/回程；正向可达与回程证据不足（§5.9.4） |

**业务映射（`org.easytopo.service`，假设）**：`svc-wms`（名称“仓储 PDA 访问 WMS”）；`application: {protocol:"https", port:443}`；`client: {device_id:"PDA-01", port_id:"PDA-01:WLAN0"}`；`server: {device_id:"WMS-SRV-01", port_id:"WMS-SRV-01:eth0"}`；`bearers: ["wlan-assoc","ap-uplink","ac-agg","wms-access","wms-l3"]` 是**候选承载资源关联集合**（JSON 数组顺序仅用于稳定展示，不表示拓扑顺序、路径方向或跳数，也不是已验证的实际路径；按转发模式投影为隧道/本地候选集合见 §5.9.4）；`dependencies: ["capwap-ctrl","ac-agg"]`（`capwap-ctrl` 为控制依赖、独列且不并入承载资源集合；`ac-agg` 仅属隧道候选集合）；`wlan: {ssid:"WH-WMS", ac_device_id:"AC-01", ap_device_id:"AP-01", control_link_id:"capwap-ctrl", forwarding_mode:"unknown", forwarding_mode_candidates:["tunnel","local"], assumed:true}`；`missing_evidence: ["forwarding_mode_config","traffic_counters","role_assignment_evidence"]`。根级 `org.easytopo.evidence.claims[]` 另有两条 `state:"candidate"` 声明：`claim:svc-wms-forwarding`（隧道转发未证实）与 `claim:svc-wms-impact`（容量上界下降是否影响 WMS 取决于转发模式与流量）。

**时间缺失**：02 §8.3 包未提供 `observed_at`，采集时间未知，不得补造采集日期或默认当前时间（01 §7.7、R4-AC-06）；工单/变化时间关联亦未提供（§5.9.2）。**包原值保持不变**：5 台设备 / 14 个端口 / 8 条链路、`wms-l3` forward、`wms-access` both、`bearers` 原数组顺序均不改写，也不通过翻端/改 `both`/虚构链路补方向。

#### 5.9.2 包中事实 / 假设故障注入 / 缺失证据

| 类别 | 内容 | 依据 |
|---|---|---|
| **包中事实** | 5 设备 / 14 端口 / 8 链路（包原值不变）；`trunk-m2` 为 `down`（有假设来源行 `interface_status_assumed.csv:3/4`）；`trunk-m1` 为 `up`（无 evidence 来源条目，仅 `capacity` 扩展）；`ac-agg` 为 `degraded` 且 `supports` 两条成员；`ac-agg` 标称 20,000 Mbps、存活成员标称合计 10,000 Mbps；`capwap-ctrl` 为 `up` 且 `plane:"control"`（控制依赖，独列、不并入承载资源集合）；`wlan-assoc` 为单侧证据 `sides:["a"]`；`wms-l3` 为 `forward`（源 `WMS-SRV-01:eth0` → 宿 `CORE-01:GE0_0_10`，仅服务端→核心一个 L3 段；`supports:["wms-access"]` 为跨层同段支撑不另计跳）；`svc-wms` 业务声明（假设，`bearers` 为候选承载资源关联集合、数组顺序仅稳定展示）；根级两条 `candidate` 声明 | 02 §8.3 标准字段 + 扩展；`assumed:true`；方向/完整性边界见 02 §8.2 裁定与 01 §8.3 |
| **假设故障注入（不在包内，需显式声明）** | ① 反事实把 `trunk-m1` 也置为 `down`（01 R5-AC-02）；② 控制专用链路故障夹具（01 R5-AC-05）；③ 把 `trunk-m1` 置为 `unknown` 且 `ac-agg` 不声明状态（01 R5-AC-03）；④ “WMS 变慢”工单场景（01 §8.2/§8.3、R5-AC-04，工单本身不在包内） | 01 §8.5 验收用例；仅作为分析输入/反事实，不改写包事实 |
| **缺失证据** | `forwarding_mode_config`、`traffic_counters`、`role_assignment_evidence`（包内 `missing_evidence`）；包内未提供 `observed_at`（采集时间未知，不得补造）；另无 LACP 会话状态、接口利用率/哈希结果、STA 会话/射频明细、WMS 应用日志、采集时间/变化时间关联、`wms-l3` 反向/回程 L3 记录与正向路由/会话/策略证据（01 §8.2–§8.3、R4-AC-06） | 不得用推断补齐；影响“能否下结论” |

#### 5.9.3 R4 业务双向查询（按 02 §8.4.2/§8.6 复算）

| 查询 | 入口 | 期望结果（候选与已证实分开） |
|---|---|---|
| 由业务找设备 | 选 `svc-wms` | 客户端 `PDA-01:WLAN0`、服务端 `WMS-SRV-01:eth0`；候选承载资源集合（集合，非路径）：隧道候选 `{wlan-assoc, ap-uplink, ac-agg, wms-access, wms-l3}`、本地候选 `{wlan-assoc, ap-uplink, wms-access, wms-l3}`；端点设备 `PDA-01`、`AP-01`、`CORE-01`、`WMS-SRV-01`，`AC-01` 仅属隧道候选集合（条件性）；依赖 `capwap-ctrl`（控制依赖，独列）与 `ac-agg`（仅隧道候选集合，条件性）；不输出端到端有向路径 |
| 由设备找业务 | 选 `AC-01` | 关联 `capwap-ctrl`（控制依赖）与 `ac-agg`（仅隧道候选资源端点，条件依赖）；**不直接断言** AC-01 承载 WMS 流量或流量方向 |
| 由设备找业务 | 选 `AP-01` / `CORE-01` / `WMS-SRV-01` / `PDA-01` | `AP-01`：`wlan-assoc`、`ap-uplink`、`capwap-ctrl` 端点；`CORE-01`：`ap-uplink`、`ac-agg`（仅隧道候选集合）、`wms-access`、`wms-l3` 端点；`WMS-SRV-01`：服务端，`wms-access`/`wms-l3` 端点；`PDA-01`：客户端，`wlan-assoc` 端点 |
| 由异常找影响 | 选 `trunk-m2`（`down`） | 上层 `ac-agg`（`degraded`）、`capwap-ctrl` 依赖、`svc-wms` 候选影响；显示按模式分列的候选承载资源集合与证据缺口；不输出端到端路径或方向结论 |
| 正向可达性/回程（证据不足反例） | 请求 `PDA-01 → WMS-SRV-01` 正向路径或完整回程 | 返回候选承载资源集合、`wms-l3` 仅为 `WMS-SRV-01:eth0 → CORE-01:GE0_0_10` 的 `forward` 一个 L3 段、证据缺口（`missing_evidence` 三项 + 反向/回程、路由、会话、策略、流量）与 §5.9.4 补证清单；明确标“未证实”，不建议翻转端点或改 `both` |
| 承载顺序/跳数 | 查看 `bearers` 或按数组顺序展开 | 不把数组顺序当路径顺序；`wms-access` 与 `wms-l3` 为同一接入段的跨层支撑，不计为两跳；`ac-agg` 仅在隧道候选集合出现 |
| 只看已证实 | 启用“仅已证实” | 只显示标准字段事实（成员中断、聚合劣化、存活成员、标称容量字段、`wms-l3` 仅 `forward` 端点事实）与有来源的 `confirmed`；隐藏 `candidate` 声明与候选承载资源集合显示 |
| 查看原文 | 点击 `wlan-assoc` 证据 | 定位 `wlan_assoc_assumed.csv:2`，显示 `assumed:true` 与单侧证据提示 |
| 数据缺口 | 打开业务详情 | 列出 3 项 `missing_evidence`、采集时间未知、正向/回程补证清单；提示补充采集后可重导 |

**反查索引**（拟议，§6.2）从 `svc-wms` 的 `client`/`server`/`bearers`/`dependencies` 生成设备→业务倒排：`bearers` 按 `forwarding_mode` 投影为隧道/本地候选承载资源集合（集合运算，JSON 数组顺序不参与）；`capwap-ctrl` 只进入控制依赖，不并入承载资源集合；`AC-01` 只得到控制依赖与隧道候选资源（条件性）；没有证据时返回“候选/未知 + 置信度”，不强行绑定；由采集识别业务只能提出候选，需人工确认。

#### 5.9.4 控制面 vs 转发面、网络承载 vs 应用映射

- `capwap-ctrl` 是 **CAPWAP 控制隧道**（`l3`、`plane:"control"`），`supports` `ap-uplink` 与 `ac-agg`。**控制隧道存在不等于业务数据经过 AC**；`capwap-ctrl` 是**控制依赖**，独列且不并入承载资源集合，不是 WMS 数据路径的证明。
- WLAN 数据转发模式在包中为 `forwarding_mode:"unknown"`、候选 `["tunnel","local"]`，这是候选字段，不能当作事实。`svc-wms.bearers` 是**候选承载资源关联集合**（JSON 数组顺序仅稳定展示，不表示拓扑顺序、路径方向或跳数）；按转发模式投影为两组候选资源集合：
  - **隧道转发候选集合**：`{wlan-assoc, ap-uplink, ac-agg, wms-access, wms-l3}`（含 `ac-agg`）。
  - **本地转发候选集合**：`{wlan-assoc, ap-uplink, wms-access, wms-l3}`（不含 `ac-agg`）；`ac-agg` 故障主要影响控制/管理与其他依赖 AC 的业务，但实际是否经过 AC、正向可达与回程仍缺证据。
  - 因为转发模式未知，不得断言“所有 PDA 都经 AC”或“AC 故障不影响业务”，也不得把任一组候选集合当成已证实路径或按数组顺序画单向链/计跳。
- **“网络承载”不等于已证明路径**：标准字段可确认的只是各链路/关系自身存在与状态——`wlan-assoc`（L2，both，单侧证据）、`ap-uplink`（物理，both）、`ac-agg`（L2，both，degraded，`supports:["trunk-m1","trunk-m2"]`）、`wms-access`（物理，both）、`wms-l3`（L3，`WMS-SRV-01:eth0 → CORE-01:GE0_0_10`，forward，`supports:["wms-access"]`）；不能按 `bearers` 数组顺序直接拼成一条已证实的端到端路径。**应用映射**（`org.easytopo.service`，拟议扩展）：客户端/服务端、`https/443` 与候选承载/依赖关系；属于业务声明，不是链路连通性事实或端到端可达性证明。
- **跨层支撑与跳数去重**：`wms-l3.supports=["wms-access"]` 是同一服务器接入段（`CORE-01:GE0_0_10 ↔ WMS-SRV-01:eth0`）上的跨层支撑，不是额外一跳；二者同列于 `bearers` 时对应同一段，不得按数组先后重复计为两跳，也不得把共享段当成独立并行路径。
- **方向与完整性缺口（证据不足反例）**：`wms-l3` 固定为 `source_port="WMS-SRV-01:eth0"`、`target_port="CORE-01:GE0_0_10"`、`direction="forward"`，只说明“服务端→核心”一个 L3 段；包内没有 `CORE-01 → WMS-SRV-01` 的反向 L3/回程记录，也没有 `PDA-01 → WMS-SRV-01` 的正向三层可达性证据（路由/会话/策略/流量）。**不得**通过颠倒 `wms-l3` 端点、把 `direction` 改为 `both`、虚构链路/邻接或把候选集合/`supports` 当邻接来抹掉该缺口；本包保留为证据不足反例，5/14/8 与 JSON 原值不变。当前只能输出“候选承载资源集合 + 依赖 + 证据缺口 + 未证实结论”，不能得出“PDA 正向可达 WMS”或“完整回程已成立”。
- **正向验证补证条件**（补齐后再判定，不以推断代替）：
  1. `forwarding_mode_config`：确认 WLAN 数据转发为 `tunnel` 或 `local`（决定 `ac-agg` 是否为数据承载、是否经过 AC）；
  2. 服务端侧回程方向证据：`CORE-01 → WMS-SRV-01` 的 L3 路由/VRF/子网与 ARP/ND/转发表条目，或方向明确的反向 L3 链路/记录；
  3. 客户端到服务端的正向可达性与反向回程的会话/流量证据：带方向的双向流表/会话表/抓包，覆盖 `PDA-01 ↔ AP-01 ↔ CORE-01 ↔ WMS-SRV-01` 两个方向；若隧道转发还须覆盖 `CORE-01 ↔ AC-01` 段；
  4. 策略放行证据：ACL/NAT/防火墙策略与服务端口（TCP 443）放行记录；
  5. `traffic_counters` 与 `role_assignment_evidence`：流量计数、客户端/服务端/接口角色绑定，以及采集时间与拓扑变化关联证据。
  只有上述证据齐备并经复核后，才可把相应关系升为 `confirmed` 或给出端到端方向/回程结论；缺失时结论必须停在“候选资源集合 + 缺口”。
- **可验证断言（回归）**：
  - **重排集合不变**：对 `svc-wms.bearers` 数组做任意置换（如 `["wms-l3","ac-agg","wlan-assoc","ap-uplink","wms-access"]`）后，候选资源集合、隧道/本地投影、控制依赖清单与界面结论保持同一集合语义，不出现按顺序生成的路径或跳数。
  - **跨层去重**：`wms-access` 与 `wms-l3` 同列时只计同一服务器接入段一次；`wms-l3.supports=["wms-access"]` 不新增一跳，不把 `supports` 当邻接。
  - **候选集合不证明可达**：仅凭 `bearers` 集合、`supports` 或 `capwap-ctrl` 控制关系时，任何查询/分析结果都不得输出 `PDA-01 → WMS-SRV-01` 正向可达或完整回程已证实。
  - **反向边不等于业务已通**：现有 `NetworkIndex` 中 `wms-l3` 在 `CORE-01` 侧为 `Reverse`（沿 `Forward` 不可从 `CORE-01` 到 `WMS-SRV-01`）；不得凭反向边、`both` 邻接或图结构可达性认定 WMS 业务已通。
  - **控制依赖分离**：`capwap-ctrl` 只出现在控制依赖列表，不出现在隧道/本地候选承载资源集合；`AC-01` 仅在隧道候选集合中出现。
  - **原包不变**：`warehouse-wlan-demo` 保持 5/14/8、`wms-l3` forward、`wms-access` both、`bearers` 原数组顺序；不得通过翻转端点、改 `both` 或新增虚构链路修复缺口。
  - 以上与 01 §7.4/§8.3 和 02 §8.2/§8.4.2 的裁定一致。

#### 5.9.5 R5 影响分析：`trunk-m2` 中断（包内已含故障）

| 维度 | 已证实（来自包） | 推断/候选（需证据） | 不得声称 |
|---|---|---|---|
| 冗余 | `trunk-m2` `down`；`ac-agg` `degraded`；`trunk-m1` 仍 `up`，聚合仍有 1 条存活成员 | 若 `trunk-m1` 也故障则聚合完全中断（当前未发生，反事实见 §5.9.6）；LACP 会话状态未采集 | “Eth-Trunk 已完全中断”或“完全冗余丢失” |
| 容量 | 成员各标称 10,000 Mbps（假设）；`ac-agg` 标称 20,000 Mbps、存活成员标称合计 10,000 Mbps；按“存活成员标称带宽求和”得**容量上界 10,000 Mbps**（较双成员 20,000 下降） | 实际可用吞吐取决于哈希、流量、拥塞、双工/协商；无流量计数器与接口利用率 | “业务带宽一定只剩 10 Gbps”或“已拥塞” |
| 控制面 | `capwap-ctrl` 仍 `up`；其 `supports` 含 `ap-uplink` 与 `ac-agg` | 控制隧道是否受瞬时丢包/切换影响未知；无 CAPWAP 统计；CAPWAP up 不等于 WMS 业务正常 | “AC 脱管”“AP 掉线”或“CAPWAP up 即业务正常” |
| 数据面（隧道转发假设） | 无转发模式证据；无流量证据；`wms-l3` 仅 `WMS-SRV-01 → CORE-01` 一个 L3 段 | 若隧道转发，隧道候选承载资源集合含 `ac-agg`（`{wlan-assoc, ap-uplink, ac-agg, wms-access, wms-l3}`），容量上界下降可能影响性能/新会话；正向可达性与完整回程仍缺证据（§5.9.4） | “WMS 业务中断”“PDA 无法访问 WMS”或“端到端路径已证实” |
| 数据面（本地转发假设） | 同上 | 若本地转发，本地候选承载资源集合为 `{wlan-assoc, ap-uplink, wms-access, wms-l3}`（不含 `ac-agg`）；`ac-agg` 故障主要影响控制/管理与其他依赖 AC 的业务；实际路径仍缺正向/回程证据 | “PDA 业务一定不受影响”或“已确认不经过 AC” |
| 影响范围 | 直接涉及链路：`trunk-m2`、`ac-agg`；关联依赖：`capwap-ctrl`（控制依赖，独列）；业务：`svc-wms`（候选） | 其他未声明业务/流量未知；`AC-01` 上其他 AP 的业务未采集 | 把候选范围当确定范围或扩大到“全仓/全部用户” |

**结论表达**：在缺少 `forwarding_mode_config`、`traffic_counters`、`role_assignment_evidence` 时，只能给出：“已证实：成员 2 中断、聚合劣化、存活成员 1 条、标称容量上界 10 Gbps，`wms-l3` 仅为 `WMS-SRV-01 → CORE-01` 的 `forward` 段；候选：`svc-wms.bearers` 是候选承载资源集合，隧道候选集合含 `ac-agg`、本地候选集合不含 `ac-agg`，若隧道转发则可能受容量/冗余影响；未证实：PDA 到 WMS 的正向可达性、完整回程及实际业务是否受影响”。用户点击候选声明应看到 `rationale` 与 `missing_evidence`，而不是红色“中断”结论；也不得把 `bearers` 数组顺序渲染成已证实路径或跳数。

#### 5.9.6 假设故障注入（反事实，不在 02 包内）

| 注入 | 结果表达 |
|---|---|
| 把 `trunk-m1` 与 `trunk-m2` 都置为 `down`（01 R5-AC-02） | 聚合不可用为（注入后的）事实；`svc-wms` 业务影响标“潜在”，取决于转发模式、候选承载资源集合与正向/回程证据；仍需流量/会话/应用证据才能说“已影响”，不能直接说“WMS 已中断” |
| 把 `trunk-m1` 置为 `unknown`、`ac-agg` 状态不声明（01 R5-AC-03） | 冗余与容量标“无法判定”，不输出“仍有冗余”或“双成员失效”；列出补采项 |
| 控制专用链路故障夹具（如注入 `capwap-ctrl` down，01 R5-AC-05） | 只提示控制面/两端风险，不扩散为 WMS 业务中断；数据路径保持候选/未知；本地转发候选资源集合为 `{wlan-assoc, ap-uplink, wms-access, wms-l3}`（不含 `ac-agg`），但仍不构成 `PDA-01 → WMS-SRV-01` 正向可达或完整回程证明 |
| “WMS 变慢”工单（01 §8.2/§8.3、R5-AC-04） | 包内无工单时间关联、采集时间未知、无流量/LACP/角色/应用日志；候选原因按证据强度排序：已证实且位于候选承载资源关联上的 `trunk-m2`/`ac-agg` 变化在前（标注“可能因素，未证实因果”），其次为待补采项与范围外项；不出现“根因已确认”，不把候选集合当实测路径 |

#### 5.9.7 从 02 §8.3 包逐步复算到 03 结论

1. **校验**：把 02 §8.3 完整 JSON 交给现有 `validate_bytes`。期望 5 设备 / 14 端口 / 8 链路，`errors=0 warnings=0`（02 §8.3 已用 `verify_package.py` 实测）；`Snapshot` 保留原状态与层，缺省值按标准归一化；8 条链路均满足层约束（`ac-agg` l2→physical、`capwap-ctrl` l3→l2/physical、`wms-l3` l3→physical 均为允许方向）。
2. **索引**：`nodes_by_id` 5、`ports_by_id` 14、`links_by_id` 8、`link_edges` 8；每条链路在两端设备各产生 1 条邻接项（共 16 条）：`both` 链路两端均为 `AdjacencyDirection::Both`（7 条：`wlan-assoc`、`ap-uplink`、`trunk-m1`、`trunk-m2`、`ac-agg`、`capwap-ctrl`、`wms-access`）；`wms-l3` 为 `forward`，源端 `WMS-SRV-01` 为 `Forward`、宿端 `CORE-01` 为 `Reverse`（下游查询只沿 `Forward` 方向可达；从 `CORE-01` 沿 `Forward` 不能穿过 `wms-l3` 到 `WMS-SRV-01`，反向边/候选集合不构成业务已通或可返回证明，见 §5.9.4）；`supports_by_link`：`ac-agg → [trunk-m1, trunk-m2]`、`capwap-ctrl → [ap-uplink, ac-agg]`、`wms-l3 → [wms-access]`；`supported_by` 反向：`trunk-m1 → [ac-agg]`、`trunk-m2 → [ac-agg]`、`ap-uplink → [capwap-ctrl]`、`ac-agg → [capwap-ctrl]`、`wms-access → [wms-l3]`。
3. **数通语义**：根 `cn.easytopo.datacom` 提供 `solution:"wlan"`、`topology:"hierarchical"` 与 3 层 `levels`（`access` order 0 roles `ap/access`；`aggregation` order 1 roles `ac/aggregation`；`core` order 2 roles `core`）；该包节点/端口/链路没有 `cn.easytopo.datacom` 事实。**现状缺口**：`LinkFacts::is_control_only()` 只识别 `cn.easytopo.datacom` 的 `kind`/`plane`；`capwap-ctrl` 的 `plane:"control"` 位于拟议的 `org.easytopo.wlan`，当前 `Datacom` 不会把它识别为控制专用链路。宿主需新增拟议的知识/证据层解释 `org.easytopo.wlan`、`org.easytopo.service`、`org.easytopo.capacity`、`org.easytopo.evidence`；在此之前现有 `IncidentAnalysis` 只能做通用邻接/支撑/边界分析，不能自动得出本节的业务/容量/控制面结论。
4. **证据/业务投影（拟议）**：`org.easytopo.service.services[]` 生成 `svc-wms` 绑定；`bearers` 按 `forwarding_mode` 投影为隧道候选资源集合 `{wlan-assoc, ap-uplink, ac-agg, wms-access, wms-l3}` 与本地候选资源集合 `{wlan-assoc, ap-uplink, wms-access, wms-l3}`（集合运算，JSON 数组顺序不参与）；`capwap-ctrl` 独列控制依赖，不并入承载资源集合；`wms-access`/`wms-l3` 为同一接入段跨层支撑（`wms-l3.supports=["wms-access"]`），不重复计跳；`org.easytopo.capacity` 提供 `nominal_mbps=20000`/`active_mbps=10000` 与 `basis`；根 `claims[]` 保持 `candidate`，不进入“仅已证实”。
5. **故障与影响**：以 `trunk-m2` 为故障源，直接受影响链路为 `trunk-m2` 与其上层 `ac-agg`（`degraded`）；`capwap-ctrl` 作为 `supports` 上层与控制依赖被列入；`wms-access`/`wms-l3` 不在 `trunk-m2` 的支撑闭包内。容量上界由存活成员 `trunk-m1` 得 10,000 Mbps；冗余为 1 条存活成员。控制面 `capwap-ctrl` 仍 `up`，但控制影响因无统计未知。数据面：`forwarding_mode:"unknown"` → 隧道候选资源集合含 `ac-agg`，本地候选资源集合不含 `ac-agg`；`wms-l3` 仅服务端→核心 forward 一段，`PDA-01 → WMS-SRV-01` 正向可达与完整回程缺证据（补证清单见 §5.9.4）；因此 `svc-wms` 影响只能标候选/未知，并列出 3 项 `missing_evidence` 与采集时间未知。
6. **输出**：与 §5.9.5 的结论表一致；`candidate` 声明与 `confirmed` 事实分开呈现，支持“仅已证实”过滤；不得输出按 `bearers` 顺序生成的路径/跳数或端到端正向可达/回程结论，并满足 §5.9.4 的“重排集合不变”“跨层去重”“反向边不等于业务已通”等断言。

#### 5.9.8 证据缺口与界面呈现（02 §8.5）

| 数据缺口 | 包内表达 | 界面呈现（拟议） |
|---|---|---|
| 转发模式未采集 | `svc-wms.wlan.forwarding_mode:"unknown"` + `missing_evidence` + 候选 claim | 业务详情显示“转发模式：未知（隧道/本地均可能）”；数据路径按“隧道候选集合 / 本地候选集合”分别标注，不画成有序路径 |
| 方向/回程证据不足（证据不足反例） | `wms-l3` `direction:"forward"`（`WMS-SRV-01:eth0 → CORE-01:GE0_0_10`）；无 `CORE-01 → WMS-SRV-01` 反向 L3/回程记录；`missing_evidence` 仅列三项 | 链路检查器显示“仅服务端→核心 forward”；业务详情显示“PDA→WMS 正向可达性与完整回程未证实”，不显示端到端可达路径；提示 §5.9.4 补证清单 |
| 候选资源集合 vs 路径 | `svc-wms.bearers`（数组顺序仅稳定展示）与 `wms-l3.supports:["wms-access"]` | 显示“候选承载资源（集合）”；不按数组顺序画箭头/计跳；`wms-access` 与 `wms-l3` 为同一接入段的跨层支撑，合并为同一段不重复计 |
| 采集时间缺失 | 包内未提供 `observed_at`；无工单/变化时间关联 | 显示“采集时间未提供/时间未知”，不得默认当前时间或最新台账；测试时间差需用独立带时间样本变体，不改原包（01 §7.7、R4-AC-06） |
| 单侧证据 | `wlan-assoc` 的 `sides:["a"]` | 链路检查器显示“单侧证据（仅本端记录）” |
| 无流量/利用率 | `ac-agg` 容量 `basis` 写明无利用率；无 `traffic_counters` | 容量只显示“标称/存活成员合计（假设）”；不显示利用率或“拥塞” |
| 角色证据缺失 | `missing_evidence` 列 `role_assignment_evidence` | 角色/层级标“假设/未证实”，不作为结论依据 |
| 候选声明 | 根 `org.easytopo.evidence.claims[]` `state:"candidate"` | 独立“候选”列表/徽标；可展开 `rationale`；不参与“仅已证实”过滤 |
| 已证实证据 | 链路扩展 `state:"confirmed"` + `sources[]` | 可跳转原始文件行；假设来源带 `assumed` 标记 |

**现状对照**：02 §8.3 包可被现有校验器按标准结构/引用校验并保留扩展（具体业务/容量/控制面解释未实现）；`warehouse-wlan-demo` 的 R4/R5 查询、证据跳转、候选过滤与容量/冗余结论均属拟议宿主能力。现有 `IncidentAnalysis` 的 1–8 跳邻域、方向、层/平面过滤、支撑闭包、边界与上下游依赖可用于通用结构影响；其 `bypass_candidates` 目前恒为空（`apps/desktop/src/analysis.rs:1678`），且不解析 `org.easytopo.*` 语义。

---

## 6. 知识、方案与影响分析（R4/R5）

### 6.1 知识分层与版本化

| 知识层 | 内容 | 消费者 | 现状 |
|---|---|---|---|
| 设备知识 | 设备类型/角色/能力（型号、版本、接口命名、最大成员数、是否支持 VXLAN/CAPWAP 等） | 归一、布局提示、影响规则 | **部分现有**：`DeviceCategory`、`NodeFacts.model/site`、`LinkFacts`；能力库拟议 |
| 方案知识 | 园区/WLAN、AR/NE 广域、S/CE 数据中心、防火墙等方案的结构模板与角色顺序 | 布局、规则、展示 | **部分现有**：`solution`/`topology` 规范码与角色映射（`datacom/vocab.rs`） |
| 网络服务 | VPN/VRF 配置实例、绑定网元/端口、作用域（网络/站点/设备/实例）与活跃性证据门槛（02 §8.7） | 服务索引、双向查询、业务与影响引用 | 拟议（§6.8；当前校验器只保留扩展外壳） |
| 业务映射 | 应用业务对象、绑定条件、证据要求；业务台账与用户知识（版本、来源、生效区间） | 业务反查、影响分析 | 拟议（§6.2、§6.8） |
| 分析规则 | 冗余阈值、容量、替代路径、控制/数据面、时间、置信度 | 影响分析 | 拟议 |
| 渲染适配 | 图标、形状、标签、细节档、样式 | `topo-render` / `apps/desktop` | 现有内置形状/细节档；知识驱动适配拟议 |

**知识文件约束（架构级）**：

- 只读、版本化、带来源与适用范围；可离线校验（结构/引用/签名，若启用）。
- 加载失败/不兼容版本：明确报错或降级为“无知识”，不能静默套用过时规则。
- 规则结果附带规则版本与知识版本，便于复核与回归。
- 具体文件格式、字段、命令只在 [02-parser-design.md](./02-parser-design.md) 定型。

### 6.2 业务反向索引

**目标**：支持“由业务找设备”和“由设备/端口找业务”。

**边界（应用业务 vs 网络服务）**：本节是**应用业务**（如 WMS）的反向索引；VPN/VRF 等**网络服务**由配置证据推导、按作用域归一并与应用业务分开建模（§6.8、02 §8.7）。两者可经显式证据关联，但同名 VPN/VRF 或网络服务“已配置”不能替代业务映射，也不能据此断言业务在线或归并不同业务。

**拟议结构**：

```text
BusinessBinding {
    business_id, name, scope(network_id, site, ...),   # 应用业务作用域；网络服务作用域独立建模（§6.8）
    endpoints: [ { side: client|server, device_id?, port_id?, address?, service? } ],
    evidence_refs: [...], confidence, source(manual|rule|ai_confirmed)
}
ReverseIndex:
    by_device:  device_id -> [business_id]      # 由显式/推断绑定生成
    by_port:    port_id   -> [business_id]
    by_key:     (vlan, vrf, vni, address, service) -> [business_id]   # 键含作用域；同名跨域不合并
    by_service: service_name -> [business_id]
```

- 索引可全量重建：`O(B × bindings_per_business)`，随快照/映射版本缓存。
- 设备侧查询使用稳定 ID；名称仅用于展示与搜索，不用于绑定唯一性。
- 无证据时返回候选与置信度；人工确认后写入 `manual` 绑定，AI 建议只有确认后才进入正式索引。
- 业务台账与用户知识按宿主侧版本化声明输入处理：生效区间左闭右开、按快照采集时间过滤；缺采集时间不猜最新、冲突并列待决；人工校正保留原值/校正值/作者/时间并可审计，只重算受影响部分（§6.8、01 §7.5/§7.7/§7.8）。

### 6.3 方案规则模型：必需/可选证据与反例

**语义模型（具体字段以 02 为准）**：

```text
Rule {
    id, version, scope(solution/topology/device_types/...),
    required_evidence: [evidence predicate],   # 缺任一 → 规则不成立/结论降级
    optional_evidence: [predicate],             # 有则增强置信度
    counterexamples: [predicate],               # 命中则否定结论
    plane: control|data|any,
    direction: forward|both|any,
    redundancy_threshold: min_members / min_paths / ...,
    capacity: required_bandwidth / utilization,
    alternate_path: allowed_constraints,
    time: as_of / freshness,
    unknown_policy: unknown|unsupported
}
```

**示例规则（拟议；以 §5.9 / 02 §8 的 `warehouse-wlan-demo` 为主例）**：下表前两行（园区/WLAN 数据转发、园区冗余）直接由主例数据支撑；AR/NE 广域、S/CE 数据中心、防火墙与 VPN/VRF 网络服务四行为**独立教学/裁定示例**，本册不为它们引用 02 §8 的同源数据包，也不把其结论当作主例结果，只展示同一规则模型（必需/可选证据、反例、未知策略）；VPN/VRF 拟议语义与格式以 02 §8.7 为准，证据门槛见 §6.8。

| 场景 | 必需证据 | 可选证据 | 反例 | 结论语义 |
|---|---|---|---|---|
| 园区/WLAN 数据转发 | AP 角色、AC 关系、SSID/`WH-WMS` 映射、转发模式（`tunnel`/`local`） | 信道/漫游、AC 主备 | 包内 `forwarding_mode:"unknown"` 且无配置证据；本地转发候选资源集合不含 `ac-agg`；`wms-l3` 仅 `WMS-SRV-01 → CORE-01` forward 一段；正向可达/回程缺证据（证据不足反例） | 区分控制面与数据面；`capwap-ctrl` 为控制依赖独列；缺转发模式时只能给候选承载资源集合与低置信度，不得按 `bearers` 顺序推断路径/方向/跳数，不得断言正向可达、中断或不受影响 |
| 园区冗余 | Eth-Trunk1 成员 `trunk-m1`/`trunk-m2` 与状态、容量、保护方式 | LACP 会话、告警、利用率 | 单成员且规则允许单链路；`trunk-m1` 为 `unknown` 时不得判“仍有冗余” | 成员失效 → 冗余下降/容量上界变化，非自动全断；实际吞吐需流量证据 |
| AR/NE 广域 | 角色（PE/CE/P）、VPN/VRF 绑定、承载链路 supports、主备/保护 | 带宽、IPSec、QoS | 无业务映射证据 | 主备切换需保护关系与证据；未知即未知 |
| S/CE 数据中心 | spine-leaf 角色、EVPN/VXLAN、VNI、M-LAG/peer-link、ECMP | 型号/版本支持、容量 | 未采集 VNI/任何承载 | 控制面 peer-link 与数据面分离；容量/ECMP 需证据 |
| 防火墙 | 主备/HRP 状态、安全策略与会话依赖 | 会话同步、吞吐 | 无状态证据 | 主备用尽才可能全断；主备切换不等于业务不受影响；**本案例包内无防火墙设备**，仅作方案规则示例 |
| VPN/VRF 网络服务（R4-AC-02） | 配置声明与来源（实例、作用域、绑定设备/端口）；活跃性另需运行状态/路由/接口 up/流量等有效证据 | 流量计数、路由/转发表、接口利用率 | 只有配置声明、无活跃证据或接口状态未知；同名跨作用域被当作同一实例；快照无采集时间却套用最新台账 | 配置成立但无有效活跃证据 → 只输出“已配置，活跃性未验证”并列补采项；同名跨域不合并；不得显示“业务在线”；证据门槛与正反例见 §6.8、02 §8.7 |

**反例原则**：规则必须能表达“为什么不算受影响”。例如：`forwarding_mode:"unknown"` 时不能仅凭 `capwap-ctrl` 控制隧道存在就断言 WMS 数据经过 AC；本地转发候选承载资源集合不含 `ac-agg`，不应把 `trunk-m2` 故障直接判为 WMS 业务中断；不得把候选承载资源集合、`supports` 或反向边当成已证实路径或正向可达；没有业务绑定时，不得从任意链路故障外推业务影响；VPN/VRF 仅有配置声明时不得输出“业务在线”或用同名跨域服务互相补足活跃证据（§6.8）。

### 6.4 影响分析：超越简单邻接遍历

**为什么简单 BFS 不够**：

1. 邻接遍历只看连通性，不看**冗余成员/阈值**、**容量**、**保护模式**。
2. 不区分**控制面/数据面**；CAPWAP、心跳、keepalive 等控制链路会污染数据面影响。
3. 不处理**方向**（`forward`）与层/VRF/VLAN 约束。
4. 不处理**支撑闭包**的“全断 vs 部分降级”。
5. 不输出**边界、上下游依赖、可替代路径**及**证据缺口/置信度**。
6. 无法区分“规则推断”与“采集事实”。

**网络服务（VPN/VRF）与配置≠在线的门槛（R4-AC-02，§6.8）**：`org.easytopo.service.network_services` 的配置证据只生成按作用域（网络/站点/设备/实例）归一的服务索引；配置成立但无有效活跃证据时，只输出“已配置，活跃性未验证”与补采项，不进入“业务在线/业务受影响”结论。该门槛与 §6.2 的应用业务映射、§5.9.4 的方向/回程证据分开：网络服务配置不能替代应用业务映射，候选承载集合或 `supports` 也不能证明正向可达/回程；异常影响仍要求失败事件 + 规则版本 + 证据门槛。

**算法（拟议；在现有 `IncidentAnalysis` 证据图能力之上扩展）**：

```text
analyze_impact(snapshot, index, knowledge, business_bindings, failure_event, as_of):
    # 1. 证据解析与身份合并（LLDP 等）：已在校验/证据层完成，失败事件映射到稳定 ID
    F = resolve_failure(failure_event)                 # 设备/端口/链路/成员集合
    if not F: return Unknown("故障对象无法定位")

    # 2. 构建带属性的业务相关图
    G = graph of links visible under business layers/vlan/vrf
        edge attrs: layer, plane, direction, status, bundle_id, protection,
                    capacity_mbps, evidence_confidence, support_refs

    # 3. 应用故障并计算 bundle 聚合状态（单调固定点）
    for bundle in bundles(G):
        up = members(bundle) \ F where status == up
        bundle.status = up? Up : Down
        bundle.capacity = sum(capacity(m) for m in up)
        bundle.redundancy = len(up) / len(members(bundle))
        # 迭代直到不再变化；bundle 状态只下降，最多 |bundles| 轮
    repeat:
        for logical link in G:
            carriers = supports(logical)                 # 由 supported_by 反向得到
            if carriers 全部无效: logical.state = Down
            else if 容量/冗余规则要求未满足: logical.state = Degraded
        until no change

    # 4. 候选承载资源集合（集合运算，不依赖 bearers 数组顺序/跳数）与方向性可达
    for b in business_bindings:
        cands = project_candidate_resources(b.bearers, b.forwarding_mode)
            # tunnel 集合含 ac-agg；local 集合不含 ac-agg；capwap-ctrl 独列控制依赖
            # supports 为跨层同段支撑（wms-l3↔wms-access），去重不加跳；数组顺序不参与
        # 方向性可达仅在方向证据齐备时计算：路由/转发、会话/流量、回程与转发模式
        if not has_directional_evidence(b):        # 如主例缺正向/回程与流量证据
            impact = UNVERIFIED_DIRECTION
            reasons = missing_evidence_list(b)     # 候选集合 + 缺口，不把“未知”判成“已通”或“已中断”
            alt = []                               # 不得用反向边、both 邻接或候选集合替代
            attach candidate_resources=cands, evidence_refs, missing_evidence, confidence
            continue
        sources = b.client_endpoints ∩ nodes; targets = b.server_endpoints ∩ nodes
        reach = directed_bfs(G_data_plane, sources, allowed={layer, vlan, vrf, plane=data})
                   # 忽略控制/管理链路；方向遵循 forward/both；反向边不可当正向
        if no target reachable:
            impact = UNREACHABLE; reasons = cut_edges(boundary(G))
            alt = search_alternate_paths(G, sources, targets, b.constraints)
            # 只有 alt 满足证据约束才降低影响等级；否则列为候选
        else:
            bottleneck = min_capacity_on_paths / required_bandwidth
            red = count_member_coverage_on_paths
            if bottleneck < 1 or red < rule.redundancy_threshold:
                impact = DEGRADED(reason)
            else:
                impact = AVAILABLE
        attach candidate_resources=cands, evidence_refs, missing_evidence, confidence

    # 5. 控制面独立评估
    control_impact = analyze_control_plane(F, G_control)
        # 控制面故障不等于数据业务中断；若未知转发模式则 confidence=low

    # 6. 边界与上下游
    boundary = nodes in affected set with edges to unaffected
    upstream/downstream = cut edges by direction（沿用现有语义）

    return ImpactReport{impact, reasons, boundary, alt_candidates,
                        control_impact, missing_evidence, confidence,
                        rule_versions, evidence_refs}
```

**收敛与复杂度**：

- 邻域/可达性 BFS/DFS：`O(V + E)`；访问集合保证环路（ring、dual-homing）不会无限递归。
- `supports` 闭包：现有实现用队列按深度收敛；规则化后需按层与 bundle 固定点迭代。因为状态只会从 `up` 降为 `down/degraded`（单调），最多 `O(|V| + |E|)` 轮/次访问即可收敛；若允许时间变化导致恢复，则在一次“as-of 快照”内仍视为单调，跨快照比较另算。
- 规则匹配：`O(R × (V + E))` 最坏；可按规则作用域/类型预索引，常见园区/广域/DC 场景线性或接近线性。
- 现有 `IncidentAnalysis::compute_filtered` 已实现：源可见性策略、方向过滤、层/平面过滤、控制面排除（`LinkFacts::is_control_only`，只读 `cn.easytopo.datacom`）、支撑闭包 `supported_by`、边界节点、上下游依赖、受影响业务链路；**尚未实现**：`bypass_candidates`（恒为空）、容量/冗余阈值、业务绑定、时间/置信度、规则引擎，以及从 `org.easytopo.wlan`/`org.easytopo.service`/`org.easytopo.capacity` 解释控制面与业务语义。

**小数据演算（主例 `warehouse-wlan-demo`，数据取自 02 §8.3）**：

```text
输入（包中事实）：
  trunk-m1: CORE-01:10GE1_0_1 ↔ AC-01:10GE1_0_1, status=up, nominal=10000 Mbps（无 evidence 来源条目）
  trunk-m2: CORE-01:10GE1_0_2 ↔ AC-01:10GE1_0_2, status=down, nominal=10000 Mbps（来源 interface_status_assumed.csv:3/4）
  ac-agg:   CORE-01:Eth-Trunk1 ↔ AC-01:Eth-Trunk1, status=degraded,
            supports=[trunk-m1, trunk-m2], nominal=20000, active=10000 (basis: 存活成员标称和)
  capwap-ctrl: AP-01:capwap0 ↔ AC-01:capwap0, status=up, plane=control,
               supports=[ap-uplink, ac-agg]
  svc-wms:  client=PDA-01:WLAN0, server=WMS-SRV-01:eth0, https/443,
            bearers=[wlan-assoc, ap-uplink, ac-agg, wms-access, wms-l3],
            dependencies=[capwap-ctrl, ac-agg],
            forwarding_mode=unknown, candidates=[tunnel, local]
  missing: forwarding_mode_config, traffic_counters, role_assignment_evidence

朴素邻接遍历：
  删除 trunk-m2；仍可经 trunk-m1 到 AC-01 → 可达
  → 可能直接判“WMS 无影响”（忽略冗余/容量/转发模式）
  或把 capwap-ctrl 当普通边 → 把控制面误并入数据影响（假阳性）

本架构（拟议分析层）：
  bundle ac-agg: 存活成员={trunk-m1}; 存活 1 条;
    容量上界 = sum(nominal(存活成员)) = 10000 Mbps（从 20000 下降）
  支撑闭包：trunk-m2 → ac-agg → capwap-ctrl（控制依赖）
    wms-access/wms-l3 不在 trunk-m2 的 supports 闭包内
  控制面：capwap-ctrl status=up；控制隧道影响因无 CAPWAP 统计未知
  数据面（候选承载资源集合，非路径；集合运算不依赖 bearers 数组顺序）：
    若 tunnel：隧道候选资源集合 {wlan-assoc, ap-uplink, ac-agg, wms-access, wms-l3}（含 ac-agg）；
              容量上界下降可能影响性能/新会话；是否中断未知（无流量/会话/应用证据）
    若 local：本地候选资源集合 {wlan-assoc, ap-uplink, wms-access, wms-l3}（不含 ac-agg）
    两组合集中 wms-access 与 wms-l3 为同一服务器接入段的跨层支撑（wms-l3.supports=["wms-access"]），不重复计跳；
    两组都只是候选资源关联，不按数组顺序拼路径/方向/跳数；wms-l3 仅为 WMS-SRV-01:eth0 → CORE-01:GE0_0_10 的 forward 一个 L3 段，
    PDA-01 → WMS-SRV-01 正向可达与完整回程证据不足（补证清单见 §5.9.4）
    由于 forwarding_mode=unknown → 数据影响=候选/未知，confidence 低
  结论：
    已证实：trunk-m2 down、ac-agg degraded、存活 1 条、容量上界 10000 Mbps；wms-l3 仅服务端→核心一个 forward 段
    候选：svc-wms.bearers 是候选承载资源集合（隧道候选集合含 ac-agg、本地候选集合不含 ac-agg），若隧道转发则可能受容量/冗余影响
    未证实：PDA 到 WMS 的正向可达性、完整回程及 WMS 业务是否受影响（缺 3 项证据 + LACP/流量/会话/应用日志）
  → 不是“无影响”，也不是“WMS 中断”

反事实（假设注入，不在包内）：
  若 trunk-m1 也 down：ac-agg 无存活成员 → 聚合不可用（注入后事实）；
    WMS 影响仍标潜在，需转发模式/流量/会话/应用证据，不能直接说“已中断”
  若 trunk-m1=unknown：冗余/容量“无法判定”，不输出“仍有冗余/双成员失效”
```

这个演算说明：影响分析的关键增量不是“多跳一层”，而是**把链路属性（成员/容量/保护/平面/方向/证据）与业务约束纳入可达性与结论等级**。没有这些，结论会在“无影响”和“全断”之间给出错误答案，或把控制面故障误报成业务中断。

### 6.5 型号与版本能力适配

- 设备知识以“型号 + 版本条件 + 能力事实 + 来源”表达；能力事实例如：是否支持某协议/最大 Eth-Trunk 成员/接口速率/是否支持 VXLAN/CAPWAP/主备模式。
- 匹配时优先精确型号/版本；仅有型号无版本时按“可能支持”降级置信度；未知型号不得默认拥有全部能力。
- 知识只影响“解释/规则/展示”，不修改采集事实；当型号/版本缺失时，分析结果明确标记未知。

### 6.6 时间变化、未知与置信度

- **时间**：快照表达一次采集的 as-of 状态；证据可带观测时间。跨时间对比是“快照差异”；实时刷新不属于当前离线范围（产品范围见 01）。
- **生效区间与冲突**：业务台账与用户知识的版本、来源与生效区间是显式声明输入，区间左闭右开 `[start, end)`，按快照采集时间过滤；快照无采集时间时不猜最新台账，要求用户显式选择版本并标“采集时间未提供/时间未知，需确认”；同范围/同端点冲突并列待决，不静默覆盖；人工校正保留原值/校正值/作者/时间并可审计，只重算受影响部分（§6.8、01 §7.5/§7.7/§7.8）。
- **未知**：缺失状态保留 `unknown`；缺失关系不推断存在；缺失能力不默认支持；配置存在不等于活跃——仅有配置声明时只输出“已配置，活跃性未验证”，不得提升为“业务在线”（§6.8、R4-AC-02）。
- **置信度**（拟议等级，具体表达以 02 为准）：
  - 高：直接采集证据 + 规则必需证据齐全；
  - 中：部分采集 + 合理规则/知识，或存在单一方向证据；
  - 低：推断/知识匹配/缺关键证据（如 02 §8 的 `forwarding_mode_config` 缺失、只有 `forwarding_mode:"unknown"` 候选 `tunnel`/`local`）；
  - 未验证活跃性：只有配置声明、无活跃状态/路由/接口/流量证据，输出“已配置，活跃性未验证”，不进入已证实结论；
  - 未知：无法评估。
- 所有结论必须携带：证据引用、规则/知识版本、缺失证据列表、置信度；人工确认可提升绑定/映射的置信度，但不能伪造采集证据。主例 `svc-wms` 的 `missing_evidence`（`forwarding_mode_config`、`traffic_counters`、`role_assignment_evidence`）以及未采集的 LACP 会话/接口利用率、STA 会话/WMS 应用日志必须原样暴露。

### 6.7 R4/R5 结论与边界

- R4（方案及业务双向查询）：现有项目已具备方案/拓扑/角色/层级/平面/协议等数通语义与关系目录（`RelationDirectory`：直接、上下行、支撑、承载、成员），**但业务对象（`org.easytopo.service`）、应用业务反向索引与 VPN/VRF 网络服务索引（`network_services`，§6.8）仍为拟议**；不能在文档或界面中宣称已有“业务反查”或网络服务索引可用。当前 `topo-core` 只校验标准包结构与扩展外壳（命名空间 + 对象值原样保留），不解释 `org.easytopo.*` 语义；增强语义层的 `W_EXTENSION_REF`（warning）与业务台账/用户知识亦为拟议。
- R5（异常影响）：现有 `IncidentAnalysis` 已超出简单邻接遍历（方向、层/平面、控制面、支撑闭包、边界、上下游依赖），但 `org.easytopo.*` 语义解释、容量/冗余/替代路径/业务绑定/置信度仍为拟议；`LinkFacts::is_control_only` 目前只读 `cn.easytopo.datacom`，不识别 `org.easytopo.wlan.plane`。因此当前可交付的是“基于标准字段与数通扩展的邻域与支撑影响”，不是完整业务 SLA 判定；配置存在且无有效活跃证据只输出“已配置，活跃性未验证”（§6.8、R4-AC-02），主例结论以 §5.9 为准。

### 6.8 网络服务（VPN/VRF）证据推导、分层校验与 R4-AC-02

**状态与唯一规范**：VPN/VRF 网络服务是 `org.easytopo.service` 内可选 `network_services` 的**拟议语义**，字段、约束、示例与诊断码以 [02-parser-design.md](./02-parser-design.md) §8.7 为唯一规范来源；本节只给架构职责、证据门槛与验收行为，不重复字段定义。现有标准信息包 v1.0、八字段 `.etplugin` 清单、wasmi 0.46 与 `et_v1` 七函数 ABI 原样兼容：不新增必填字段或修改清单/ABI；缺省 `network_services` 时基础图与既有校验行为不变。**当前 `topo-core` 只校验标准包（结构/引用/层/限额等）与扩展外壳（命名空间 + 对象值原样保留），不解释 `network_services` 或任何 `org.easytopo.*` 语义**；增强语义层、最小图草案、`easytopo` CLI 与 AI/SKILL 均为**拟议**，不得写成当前可用。

**配置证据 → 作用域归一的服务索引**：

- 输入是配置类证据：VPN/VRF 配置实例及其绑定的网元/端口（经 02 §8.7 的 `network_services` 声明，带来源与假设标记）。**配置声明只证明“已配置”，不证明活跃或在线**。
- 作用域区分网络（network）/站点（site）/设备（device）/实例（instance）；服务索引的归一键包含作用域，不只按名称。**同名跨域不合并**：不同网络、不同站点、不同设备上的同名 VPN/VRF 是独立服务对象，不得互相补足证据或合并计数。
- 归一后的服务索引支持**双向查询**：服务 → 绑定设备/端口/配置实例及其来源；设备/端口 → 所属服务、作用域与声明来源。查询结果始终携带作用域、来源、证据等级与缺失证据。
- **R4-AC-02（配置不等于在线）**：配置成立（声明存在、引用完整）但无有效活跃证据（如运行状态、路由/转发表、接口 up 或流量计数器缺失、接口状态未知）时，只输出**“已配置，活跃性未验证”**，并列出需补采项；不得显示“业务在线”“运行中”或“已承载业务”。不得用配置声明或跨域同名服务推断活跃性。

**不同证据门槛（与相邻能力分开）**：

| 能力 | 最少证据 | 证据不足时允许的输出 | 不得声称 |
|---|---|---|---|
| 网络服务（VPN/VRF）已配置 | 配置声明 + 绑定设备/端口 + 来源（来自台账/知识时附版本与生效区间） | “已配置，活跃性未验证” + 补采项 | “业务在线”；同名跨域合并为同一服务 |
| 网络服务活跃性 | 有效活跃证据（运行状态/路由/转发表/接口 up/流量等，可带观测时间） | “活跃性未验证” | 由配置存在推断活跃 |
| 应用业务（`org.easytopo.service` 业务声明/台账/人工映射，§6.2） | 业务名、应用端点、显式映射与来源；台账版本/生效时间（01 §7.4–§7.5） | 候选/未知 + 缺口；未映射业务标未知 | 仅凭 VPN/VRF 同名、同网段或经验猜测业务归属 |
| 方向/回程（§5.9.4） | 显式方向性证据（链路方向、L3 路由/转发、会话/流量/应用日志）与完整回程 | 候选承载资源集合 + 证据缺口 | 用配置、候选 `bearers` 或 `supports` 推断正向可达/回程 |
| 异常影响（§6.4） | 失败事件 + 规则版本 + 上述对应证据 | 未证实/候选；“未映射业务未知” | 把配置存在当业务中断或在线；把跨域同名服务计入影响范围 |

**简明正反例**：

- 正例：设备 `PE-01` 的配置声明 `vrf-mgmt` 实例及绑定端口并有来源行，但无路由/流量/接口状态证据 → 服务索引显示“`vrf-mgmt`（设备 `PE-01` 作用域）：已配置，活跃性未验证”，反查 `PE-01` 列出该服务与来源，并给出补采项。
- 反例 1（同名跨域）：`PE-01` 与 `PE-02` 各有一个同名 `vpn-corp`/`vrf-mgmt` → 两条独立记录，不合并、不共享活跃证据、不合并查询计数。
- 反例 2（配置≠在线）：仅有配置声明、无活跃证据或接口状态未知 → 不得输出“VPN 在线/业务正常”，也不得把该 VPN 直接等同于某个应用业务。
- 反例 3（同名≠业务）：应用业务 `svc-x` 与某 VPN/VRF 同名，但无显式映射证据 → 两者仍分开建模，不产生业务关联，不进入“已证实影响”。

**台账/用户知识：版本、生效区间、冲突与重算**：

- 业务台账与用户知识是**宿主侧**版本化、带来源的声明性输入（不写回标准包、不修改扩展原值），每项带版本、来源（台账/人工/知识）、作用域与显式生效区间；同一业务/服务所用版本随结果展示（01 §7.5、§7.8）。
- 生效区间为**左闭右开** `[start, end)`，按快照采集时间（§6.6）过滤。**缺采集时间不猜最新台账**：要求用户显式选择采用的版本，标“采集时间未提供/时间未知，需确认”（01 §7.7、R4-AC-06）。
- 区间未覆盖、无时间或来源冲突（同端点多设备、台账与人工不一致、同范围多版本）时状态为**冲突/待决**：并列显示各来源与区间，不按导入顺序静默覆盖，不自动取最新；不同作用域/域之间不得误合并。
- **人工校正可审计**：保留原值、校正值、作者、时间、原因与作用域，并记录覆盖优先级；重新导入旧台账不覆盖人工校正；新版本不追溯改写已保存历史结论，除非用户显式“按新版本重算”并保留新旧对照。
- **只重算受影响部分**：修改台账/知识/人工校正时按作用域/服务键/受影响业务精确失效相关服务索引、查询与依赖它的分析结果；基础快照、`NetworkIndex`、布局与未受影响业务不重算（§5.3、§8.5 的增量原则）。

**分层校验与诊断边界**：

| 层 | 校验对象 | 诊断/行为 | 现状 |
|---|---|---|---|
| 标准校验（`topo-core`） | 标准信息包结构、引用、层、限额等 | 原 `E_*`（如 `E_REF`/`E_SCHEMA`）与 `W_LOOP`/`W_ISOLATED`/`W_COINCIDENT`；失败阻止提交并保留旧图；未知扩展原样保留 | **现有**；只校验标准包与扩展外层，不解释 `org.easytopo.*` 语义 |
| 增强语义层 | 已识别扩展（如 `org.easytopo.service` 的 `network_services`/业务声明、`evidence`/`capacity`/`wlan`）内的业务引用与归属 | **拟议 `W_EXTENSION_REF`**（warning，含定位与对象 ID）：悬空或归属错误的业务引用（指向不存在的设备/端口/实例，或对象不属于该作用域/服务）；隔离失效关联、保留基础图与其他有效关系，冲突待用户确认；不阻止基础图打开 | **拟议**；当前无该诊断码与处理器 |

- **分层边界**：标准结构/引用错误仍按原 `E_*` 失败并阻止提交；只有“已识别扩展”中的悬空或归属错误业务引用才由增强语义层报 `W_EXTENSION_REF`（warning），不改变标准校验语义，也不把扩展 warning 升级为整包拒绝。
- **未知扩展**：未识别命名空间或不可识别形状原样保留，不猜测、不报 `W_EXTENSION_REF`；只对已识别扩展中的失效业务引用告警。
- **隔离与保留**：失效引用不进入服务索引/业务查询/影响结论；基础图继续可用，相关冲突与缺失进入待确认清单；不得因局部扩展失效丢弃整包或静默丢弃全部扩展。

**R4-AC-02 验收要点**（与 01 §7.9 R4-AC-02 对应）：

1. Given 设备存在 VPN/VRF 配置但无活跃路由或接口状态未知；When 查看网络服务；Then 显示“已配置，活跃性未验证”，不显示“业务在线”，并列出需补采项。
2. Given 两设备/两站点各有同名 VPN/VRF；Then 按作用域分别索引、不合并；双向查询可回到各自绑定设备/端口与来源。
3. Given 已识别扩展中出现悬空或归属错误的业务引用；Then 标准校验不因此改变 `E_*` 语义，增强语义层（拟议）报 `W_EXTENSION_REF`（含定位与对象 ID），隔离该关联、保留基础图，冲突待确认；未知扩展原样保留。
4. Given 台账/用户知识带版本与 `[start, end)` 生效区间、快照无采集时间或来源冲突；Then 按时间过滤或要求显式选版本，冲突并列待决、不猜最新；人工校正保留原值与校正值并可审计，重算仅影响受影响部分。
5. 以上网络服务索引、增强语义层、诊断、草案、`easytopo` CLI 与 AI/SKILL 均为**拟议**；当前可交付仅为标准包校验（含扩展外壳保留）与既有分析。

---

## 7. AI SKILL 与受控模型代理（R6）

> **状态：拟议**。当前仓库没有模型调用或密钥配置代码，也没有应用级 HTTP/模型客户端或外发网络请求行为；离线接入路径不依赖网络客户端，证据口径与传递依赖边界见 §7.8。本节定义目标架构与安全边界。模型配置字段、`ai_request`/`ai_response` 事件、`candidate_claims/v1` 与 `P_AI_*` 错误码以 [02-parser-design.md](./02-parser-design.md) §7 为唯一规范来源；产品授权与失败体验以 [01-product.md](./01-product.md) §9 为准。本节调用链只适用于 02 §5.3 的拟议进程型协议与未来 ABI；当前 `.etplugin` v1.0 的 `plugin-runner` 子进程 stdio 为 null、`et_v1` 无 AI 宿主函数、清单无 `permissions`/`skill`，因此 v1.0 插件不能请求宿主模型代理。

### 7.1 角色与调用链

```mermaid
sequenceDiagram
    autonumber
    participant P as 解析器进程（不受信）
    participant H as 解析器宿主/代理入口
    participant A as 宿主模型代理
    participant U as 用户
    participant M as 外部模型 API

    P->>H: stdout JSONL: ai_request（id, purpose, 有界 input, evidence_refs, output_schema）
    H->>H: 检查 permissions.ai_proxy、enabled、allow_external、max_calls、输入字节
    alt 未授权/离线/超配额
        H-->>P: ai_response ok=false（P_AI_DENIED / P_AI_UNAVAILABLE）
    else 允许
        H->>H: 若清单声明 skill.path，读取并注入 SKILL；按 data_policy 脱敏
        H->>U: 首次/范围变化/公网外发时展示端点、模型、数据范围并确认
        U-->>H: 仅本次/记住本解析器版本/拒绝
        H->>A: 受控请求（只传脱敏后有界片段；Key 仅在宿主）
        A->>M: HTTPS（base_url/model/params；禁止静默重定向换主机）
        M-->>A: 响应（只允许候选声明的结构化 JSON）
        A->>A: 解析 JSON、校验 candidate_claims/v1、证据引用存在性、禁止 confirmed
        alt 非法/超时/取消/超配额
            A-->>H: P_AI_INVALID / P_AI_UNAVAILABLE（丢弃，不写入）
        else 合法候选
            A-->>H: claims + missing_evidence + 模型/参数/输入摘要 + 审计
            H-->>P: ai_response ok=true（content 仅为结构化候选）
            P->>P: 映射为包内 org.easytopo.evidence.claims[]（state 只能 candidate）
            P->>H: 输出标准包；宿主仍执行同一结构/引用/语义校验
        end
    end
```

**关键不变量**（02 §7.1/§7.3/§7.5）：模型调用只发生在宿主代理；Key/Base URL/模型配置不进入解析器；模型不直接写包，只返回 `candidate_claims/v1` 候选；解析器计算最终标准包并写候选声明；AI 候选永远不能成为 `confirmed`（模型若输出 `confirmed` 判 `P_AI_INVALID`）；离线默认不发起任何请求；最终包仍过同一校验。**图示的 “解析器进程 + stdout JSONL” 属于 02 §5.3 的拟议协议形态，不是当前 `.etplugin` 的运行协议。**

**当前 v1.0 边界**：`et_v1` 只有 `entry_count`/`entry_meta`/`read_at`/`emit`/`progress`/`diagnostic`/`cancelled` 七个宿主函数，没有 `ai_request`/`ai_response`；清单 8 字段无 `permissions`/`skill`；`plugin-runner` 子进程 stdin/stdout/stderr 为 null。v1.0 插件需要模型能力时只能由用户在外部程序中处理（不属于插件协议），或等待未来独立协议与安全评审。

### 7.2 配置项与归属（字段与默认值以 02 §7.2 为准）

| 配置（`model_proxy`） | 归属 | 默认 | 说明 |
|---|---|---|---|
| `enabled` | 宿主用户配置 | **`false`** | 宿主级总开关；关闭时所有任务视为 AI 不可用 |
| `base_url` | 宿主用户配置 | 未设置 | 启用时必填；`https://`（仅 `http://localhost` 开发例外）；禁止静默重定向到其他主机 |
| `api_key_ref` | 宿主安全存储引用 | 未设置 | 是**密钥引用**（OS Keychain/秘密存储），不是明文；配置文件权限 0600 或等价；仅宿主在 HTTP Authorization 头使用 |
| `model` | 宿主用户配置 | 未设置 | 非空字符串；不自动切换模型（除非用户已授权回退规则）；更换模型需重新确认数据授权 |
| `params` | 宿主用户配置 | `temperature:0.0`、`top_p:1.0`、`max_tokens:2048`、`timeout_seconds:30`、`max_retries:2` | 取值上限与范围见 02 §7.2；参数变化可见 |
| `data_policy.allow_external` | 宿主用户配置 | **`false`** | 为 `false` 时只允许回环/内网端点；公网端点需用户显式开启并逐任务确认 |
| `data_policy.max_input_bytes_per_call` | 宿主策略 | 65,536 | 超限宿主拒绝并回 `P_AI_DENIED` |
| `data_policy.max_calls_per_job` | 宿主策略 | 20 | 超限拒绝（第 21 次起） |
| `data_policy.redact` | 宿主策略 | 内置词表（`password`、`secret`、`token`、`community`、`snmp`、`api_key` 等） | 发送前替换为 `[REDACTED]`；脱敏不是绝对保证，需用户预览确认 |
| 离线/禁用 | 宿主 | 离线/未配置 | 不发起网络请求，显示“AI 不可用（离线）”；代码路径仍可工作 |
| 数据范围与授权 | 宿主按解析器/SKILL/版本记录 | 空（不发送） | 默认不发送任何采集数据；按类别显式授权；升级新增权限/扩大范围需重新同意 |

**默认状态示例**：`enabled:false` 且 `allow_external:false`；只有用户在宿主设置中主动打开模型代理、并在首次外发前确认目标端点与数据范围后，才允许发送。解析器与清单不能自行开启或替用户确认（02 §7.2、01 §9.3）。**以上配置与密钥存储均为拟议，仓库当前没有对应读取/存储代码；主线 4da4221 的 `.etplugin` 运行时不读取这些配置，也没有应用级 HTTP/模型客户端或外发请求（离线路径不依赖模型/HTTP 客户端；传递依赖口径见 §7.8）。**

### 7.3 数据范围、脱敏与外发授权

- **默认拒绝外发**：拟议协议字段 `permissions.ai_proxy` 默认 `"none"`（当前 v1.0 清单没有该字段）；即使非 `"none"`，也需宿主 `enabled:true` 且数据范围/授权匹配。解析器只能通过 `ai_request` 事件请求宿主代理（仅未来协议）；宿主按“解析器 ID + 版本 + SKILL + 会话”检查；未授权回 `P_AI_DENIED`。
- **最小数据范围**：每次 `ai_request.input` ≤ 64 KiB（宿主可配置更小），只发与 `purpose` 相关的有界片段/摘要，不发整份采集包/配置；`evidence_refs` 必须指向本次 job 输入快照的条目与行范围（`entry:line` 或 `entry:line-range`），宿主校验引用存在性；模型输出的每条 claim 必须回引本次请求范围内的引用。
- **脱敏**：发送前按 `data_policy.redact` 替换口令、Token、SNMP 团体字、API Key 等为 `[REDACTED]`；解析器构造 `input` 时也不得包含这些值；日志/stderr 同样不得输出；向用户显示“已脱敏 N 处”。
- **预览与确认**：外发前展示目标端点域名、模型名、解析器/SKILL 版本、数据类别与规模/预览；用户可缩小范围、拒绝、选择“仅本次”或“记住本解析器版本”；更换模型、扩大数据类别、升级新增权限需重新授权。`allow_external:false` 时公网端点一律拒绝；公网端点需用户显式开启并逐任务确认。
- **审计**：记录时间、解析器/版本、SKILL 摘要、端点域名、模型名、参数摘要、数据类别/字节规模、脱敏数量、确认结果、成功/失败/拒绝/取消；不记录 Key，不默认保存完整请求正文，不发送遥测；审计归属本地，用户可查看/清除（01 §9.5）。

### 7.4 密钥存放

- 配置中保存的是 `api_key_ref`（如 `keychain:easytopo/model-proxy/default`），不是明文；密钥本身在 OS Keychain/受保护秘密存储中；配置文件权限 0600 或等价。
- 宿主调用时取出密钥并**仅在 HTTP Authorization 头使用**；不传给解析器、不写 job 目录、不写日志/审计/标准包/工程/导出/崩溃报告；界面只显示掩码；支持轮换与删除。
- 若平台无钥匙串而退化为本地文件，必须明确风险与权限限制，且不得在调试输出中打印。

### 7.5 结构验证、超时、重试、取消、配额与离线（协议以 02 §7.3/§7.7 为准）

| 维度 | 要求 |
|---|---|
| 输出 schema | 模型只能返回 `candidate_claims/v1` JSON：`claims[]`（≤100 条）、`missing_evidence[]`；`claims[].kind` 枚举 `link_candidate`/`forwarding_mode`/`role`/`service_binding`/`impact_hypothesis`/`other`；`subject`、`value`；`state` **只能是 `candidate`**（输出 `confirmed` → `P_AI_INVALID`）；`evidence_refs[]` 必须逐项命中本次请求或子范围；`confidence` 0–1 仅展示；`rationale` ≤500 字符。宿主拒绝非 JSON/不符合 schema/引用伪造/引入未出现 ID 的输出（`P_AI_INVALID`）。 |
| 两层结构 | `candidate_claims/v1` 是**模型输出 schema**；落盘到标准包的是 `org.easytopo.evidence.claims[]`（`id`、`subject:{kind,id}`、`state`、`statement`、`sources[]`、`rationale`、`assumed`）。解析器负责映射，只能写 `state:"candidate"`，不得把模型 JSON 原样塞进包或提升为 `confirmed`。 |
| 超时 | 单次模型调用默认 30 s（1–120 s，计入任务墙钟）；超时取消请求并释放连接；解析器任务墙钟默认 120 s（最多 600 s）覆盖 AI 等待 |
| 重试 | 仅对可重试错误（超时/429/5xx）默认最多 2 次退避（0–5 可配）；401/403 不重试凭据；非法输出不无限重试（最多减少输入重试一次）；重试不改变已授权范围 |
| 取消 | 用户取消/任务取消立即撤销提交资格，写 `{"type":"cancel"}` 并关闭输入管道；解析器应尽快退出 3，不等待模型；500 ms 后终止进程树；迟到响应丢弃 |
| 配额 | 每任务默认 ≤20 次模型调用、单次输入 ≤64 KiB、单次超时 30 s；超限回 `P_AI_DENIED`；解析器有界退出 |
| 离线/失败码 | 总开关关闭/未配置/离线/端点不可达 → `P_AI_UNAVAILABLE`；权限或配额拒绝 → `P_AI_DENIED`；模型输出非法/引用伪造 → `P_AI_INVALID`；模型拒答 → `P_AI_REFUSED`；`skill.ai_required=true` 且不可用时任务失败 `P_AI_UNAVAILABLE`，否则回退代码路径并在 `missing_evidence` 标明 |
| 提示注入 | 采集内容可能含恶意指令；模型输出始终是不可信文本，不得驱动宿主工具、文件或网络；只作为候选经结构校验与用户裁决 |
| SSRF/目标限制 | `base_url` 只接受 `https://`（`http://localhost` 仅开发例外）；禁止静默重定向换主机；默认阻止未授权访问内网/元数据地址；`allow_external` 默认 `false` |
| 降级不静默 | 最终结果必须让用户看到：哪些字段依赖 AI、本次是否可用、哪些是候选、缺什么证据（02 §7.7、01 §9.7） |

### 7.6 证据、候选与人工确认

- 模型生成的任何内容先作为**候选（`candidate`）**：带模型名、参数摘要、输入摘要、时间、SKILL/解析器版本；不直接成为采集证据或标准字段。
- **候选 vs 已证实**（02 §7.5）：`confirmed` 必须来自直接结构化记录/确定性代码规则且有 `sources[]`；模型永远不能直接产生 `confirmed`。`candidate` 允许 `sources:[]` 但须写 `rationale` 与 `missing_evidence`，不参与默认事实统计与“仅已证实”过滤；画布以虚线/徽标区分；问答必须说明“基于候选/缺少证据”。
- **人工确认**：影响业务绑定、影响结论或设备能力时，用户可接受/拒绝；接受应转为带来源的 `confirmed` 或明确记录用户裁决；拒绝/撤销后不进入正式索引；审计保留（可按策略清理）。
- 代码解析结果优先：同一条链路既有代码解析又有 AI 候选时，不得因模型自信度高而改写代码解析出的链路 ID、端点或状态。

### 7.7 威胁模型摘要

| 威胁 | 边界与缓解 |
|---|---|
| 恶意解析器读取工程/密钥 | 进程隔离；只给只读输入快照；代理独立；密钥/Base URL 不下发；原生包需显式信任（§4.4） |
| 恶意解析器耗尽资源 | 进程限额 + 看门狗 + 暂存/事件配额 + 取消（§4.4） |
| 采集内容提示注入 | 输出不可信；`candidate_claims/v1` 结构校验；禁止 `confirmed`；人工确认；模型无工具权限 |
| 数据外泄 | 默认 `enabled:false`/`allow_external:false`；范围白名单；脱敏；外发确认；审计 |
| Base URL 被指向内网/重定向 | 协议/目标限制；禁止静默重定向换主机；默认拒绝危险目标；用户明确授权 |
| 模型响应过大/畸形/伪造引用 | 大小上限、超时、严格解析、`evidence_refs` 存在性校验、丢弃非法 |
| 密钥泄漏到日志/标准包/job | 仅宿主 `api_key_ref` 秘密存储；日志/审计脱敏；标准包无密钥字段；job 目录不含配置 |
| SKILL 绕过宿主约束 | SKILL 仅注入模型系统约束，不覆盖宿主固定安全约束（只输出 JSON、禁止 confirmed、不暴露密钥）；记录 SKILL 摘要 |

### 7.8 现状与阶段

- **现状（主线 4da4221 与工作树 8dadbd7）**：无 AI 代理实现。离线接入路径不依赖 HTTP/模型客户端、应用无外发网络请求行为；可检查证据为：工作区直接依赖清单不含 HTTP/模型客户端（桌面直接依赖为 `iced`/`rfd`/`png`/serde/topo-* 等，其余 crate 为本地与 `serde`/`zip`/`wasmi`/`sysinfo` 等）、工作区源码无 `std::net`/HTTP 客户端调用、`.etplugin` 运行器子进程 stdio 为 null 且模块无网络导入。**不把该结论扩大为“整个依赖图零网络相关 crate”**：`Cargo.lock` 中 `rfd` 有两条独立的传递链：`rfd`→`ashpd`→`async-net`/`url`/`zbus`（Linux 桌面系统门户/本地 IPC 集成）与 `rfd`→`js-sys`→`tokio`（Wasm/JS 目标依赖）；锁文件关系不等同于所有平台的实际运行时路径，这些属于桌面系统集成/目标平台传递依赖，不是应用外发 HTTP/模型调用；跨平台实测仍需按目标环境记录。`org.easytopo.service`/`org.easytopo.evidence`/`org.easytopo.capacity`/`org.easytopo.wlan` 当前只被校验器原样保留，不被语义解释。已交付的解析路径是外部程序直出与 `.etplugin` v1.0（Core Wasm/wasmi，`et_v1` 七宿主函数，无 AI 通道、清单无权限/SKILL），两者都是纯代码路径。
- **阶段**：AI/SKILL 只随未来独立协议（02 §5.3/§7）与新 ABI 版本引入，并须安全评审；默认关闭模型（`enabled:false`）与公网外发（`allow_external:false`）。任何“AI 可用”的宣称必须以配置、授权、脱敏、审计、结构校验与 02 §7.9 / 01 R6 验收全部落地为前提。

---

## 8. 低资源、性能与可观察性（R7）

> 产品级性能指标与验收口径以 [01-product.md](./01-product.md) 与 [Spec.md](../../../Spec.md) §6 为准；本节给出架构预算、数据规模与测量方法。所有数字除“现有代码常量”外均为**工程假设/待基准确认**。

### 8.1 数据规模与硬上限

| 项目 | 规模/上限 | 来源 |
|---|---|---|
| 标准包字节 | 256 MiB | 现有 `DEFAULT_MAX_BYTES` |
| 实体合计 | 2,000,000 | 现有 `DEFAULT_MAX_ENTITIES` |
| JSON 深度 | 64（根计 1） | 现有 `MAX_JSON_DEPTH` |
| 组深度 | 32 | 现有 `MAX_GROUP_DEPTH` |
| 诊断详情 | 1,000（总数精确） | 现有 `DETAIL_RECORD_LIMIT` |
| 数通问题详情 | 256（总数精确） | 现有 `DATACOM_ISSUE_LIMIT` |
| 基准样本 | S 100/600/300（拟议）；M/D3 3,000/18,000/9,000；L/D10 10,000/60,000/30,000；XL/D50 50,000/待定/150,000（设备/端口/链路） | [01-product.md](./01-product.md) §10.3、`fixtures/bench`、`docs/M0_BENCH_NOTES.md` |
| 解析器输入 | 10,000 文件 / 单路径 1,024 字节 / 单文件 512 MiB / 合计 2 GiB / 压缩输入 2 GiB | 现有（主线 4da4221 `crates/topo-plugin/src/input.rs` 常量 `MAX_INPUT_*`）；与 `Spec.md`（4da4221）§3.3、02 §5.3.7 一致 |
| 解析器输出与事件 | 当前 `.etplugin`：输出 ≤256 MiB（`MAX_OUTPUT_BYTES`）、单次 `emit` ≤1 MiB（`MAX_EMIT_CHUNK`）、`result.json` ≤16 MiB（`MAX_RESULT_BYTES`）、诊断 1,000 条×8 KiB（`MAX_DIAGNOSTICS`/`MAX_DIAGNOSTIC_BYTES`）；拟议进程协议：stdout 事件 ≤64 MiB 或 100,000 行、stderr ≤1 MiB | 现有（主线 4da4221 `runner.rs`）/ 02 §5.3.7（拟议） |

### 8.2 分阶段预算与背压

**阶段预算（假设目标，待基准校准）**：

| 阶段 | 资源要点 | 约束手段 | 备注 |
|---|---|---|---|
| 读盘 | 64 KiB 分块（现有）；字节上限前置 | 取消检查、`metadata` 预检大小 | `pipeline.rs` |
| 解码/校验 | 单线程为主，可取消；详情有界 | `Limits`、`DETAIL_RECORD_LIMIT`、阶段检查 | 现有 |
| 索引/数通 | 线性构建，`Arc` 共享不可变快照 | 取消轮询、稀疏数通映射 | 现有 |
| 布局 | 受控计算；候选池小；平局按 ID | `LayoutOptions`、取消、局部候选上限 64 | 现有 |
| 场景/投影 | 世界坐标 + 网格索引；细节档裁剪 | 图块/标签预算、聚合 | 现有 |
| 图块栅格化 | ≤ 4 线程、在途 ≤ 96、缓存 96 MiB | `TilePool`、`TileCache`、内容键失效 | 现有 |
| 标签 | 四档预算 80/180/400/650 | 屏幕空间避让、优先级 | 现有 |
| 解析器（原生托管） | 独立进程；进程树内存默认 1 GiB（清单可收紧 64–4096）；墙钟默认 120 s（最多 600 s）；输出 ≤256 MiB；事件 ≤64 MiB/100k 行 | 看门狗 + 有界 IPC/事件 + 暂存配额 + 取消 | 拟议；OS 沙箱能力待验证（02 §5.3.7） |
| 解析器（Wasm 变体） | 线性内存 256 MiB；表 ≤16,384；fuel 50 亿；子进程内存预算 1 GiB；墙钟 120 s；取消宽限 500 ms；`Spec.md` §3.3 另列输出队列 8×1 MiB（当前实现以 `MAX_EMIT_CHUNK`/`MAX_OUTPUT_BYTES` 累计缓冲） | wasmi 0.46 + StoreLimits/fuel + 父进程监护 | 现有（主线 4da4221 `runner.rs`/`wasm.rs`/`platform.rs`；Spec §3.3） |
| AI 代理 | 每任务默认 ≤20 次、单次输入 ≤64 KiB、单次超时 30 s、重试默认 2 次、响应大小上限 | 取消、重试上限、配额、外发授权 | 拟议（02 §7.2/§5.3.7） |
| 工程存储 | 单写者、事务、恢复副本 | 写队列、修订校验、原子替换 | 拟议 |

**背压原则**：

1. **生产端等待可取消**：解析器输出/暂存队列满时阻塞生产端并检查取消；不能无限堆积。
2. **消费端保留最新**：投影/相机只保留最新请求（现有投影代次与内容键），旧整帧不提交。
3. **图块池满载即拒绝**：`TilePool::submit` 返回 `false`，界面推迟或取消不再可见的需求（现有）。
4. **计算分块检查取消**：读盘、解码长字面量、校验、索引、布局、场景构建、图块栅格化均有取消轮询（现有实现见各阶段注释/常量）。
5. **降级优先于崩溃**：减少标签 → 简化线型 → 聚合并行边 → 仅交互期降低底图分辨率；选择/高亮/选框/检查器保持清晰（设计目标）。

### 8.3 延迟与测量口径

- 产品指标（首屏、帧间隔、输入至呈现、松手至清晰画面、RSS）以 01 为准。
- 架构侧测量必须区分：
  - **真实呈现 vs 提交侧代理**：当前 `apps/topo-bench` 记录的是 Iced 重绘/提交侧代理（`cli::help_text` 明确说明非平台扫描输出）；不能把代理指标声称为正式达标。
  - **冷/暖进程**：分开统计；冷进程无工程结果复用。
  - **首屏阶段拆分**：`LoadPhases` 的 `read_ms`、`validate_ms`、`layout_ms`、`scene_build_ms`（现有 `pipeline.rs`）。
  - **图块/缓存**：脏块比例、缓存命中率、重栅格/转换/整窗复制耗时（`RasterStats`/`TileCacheStats`/`RenderMetrics`）。
  - **解析器**：启动、编译、解析、IPC/读取分别计时；未知采集格式单列。
  - **p95 口径**：按 [Spec.md](../../../Spec.md) §6（升序第 `ceil(0.95 × n)` 个）；超时/未响应不剔除。
- 现状基准工具：`apps/topo-bench` 当前只有 `generate` 与 `replay` 两个子命令（`generate` 可生成 D3/D10/D50 夹具；`replay` 的 CLI `--sets` 也接受 D50，但默认集合与标准协议为 D3/D10，仓库 `fixtures/bench/manifest.json` 仅入库 D3/D10，未提供 D50 夹具时运行期因 manifest 缺项报缺夹具；`cli.rs::parse` 将其他子命令判为用法错误）与 `m0-bench-1` JSONL 契约（`docs/M0_BENCH_NOTES.md`）。`stress` 子命令及 D50 回放/取消观测仍属拟议（见 [Spec.md](../../../Spec.md) §7），不得在现状或报告中当作已实现。

### 8.4 存储与索引

| 数据 | 存储形态 | 索引 | 内存/磁盘策略 |
|---|---|---|---|
| 标准信息包 | UTF-8 JSON（交换） | 不入库 | 直读后内存不可变 |
| 运行期快照 | `Arc<Snapshot>` | `NetworkIndex`（HashMap ID、Vec 分区、CSR 邻接、支撑反向表、层位集） | 稠密 u32 索引；可共享；随快照切换 |
| 数通语义 | 稀疏映射 `Datacom`（只存有声明字段者） | 层级/冗余上下文索引 | 不改变源 JSON |
| 场景/几何 | 保留式场景 + 空间网格 + 曲线 | 节点/链路网格、图块内容键 | 图块缓存 96 MiB（现有），可回收 |
| 知识/规则 | 版本化文件/目录（拟议） | 规则作用域索引、设备能力索引 | 只读加载、可缓存 |
| 工程（拟议） | SQLite 单文件 | 主键/外键、视图/位置/快照表 | 单写者、事务、恢复副本 |
| 证据（拟议） | 与快照分离的证据存储/记录 | 按链路/端点/来源索引 | 去重、摘要、可审计 |

### 8.5 增量重算与按需加载

- **按快照身份缓存**：同一快照的索引、数通、布局、场景可复用；重导入生成新快照后按需重建。
- **局部更新**：渲染场景已有 `PositionUpdateReport` 报告移动节点/关联边/受影响包围盒（现有 `crates/topo-render/src/scene.rs`），只失效相关图块。
- **按需加载（拟议）**：
  - 大图的分析/关系列表按页加载（现有 `RelationDirectory` 分页语义，`MAX_RELATION_ITEMS = 200` 等上限）；
  - 知识规则按方案/设备类型匹配后加载；
  - 解析器条目录像按需读取，不把整包读入内存（现有协议语义：分块读取）；
  - 证据详情按对象展开时加载。
- **按带宽/内存预算释放**：图块缓存 LRU/回收、文字缓存预算、分析结果只保留当前焦点。

### 8.6 前端响应与降级

- 交互优先：输入、投影、拾取在 UI 线程轻量完成；检查是否采用“过期结果不可提交”规则（现有投影代次、请求序号、内容键）。
- 大图渲染：细节档阈值 25%/65%/150%（现有 `DetailLevel::from_zoom`）；远景聚合保留真实成员；折叠/聚合只影响呈现。
- 长任务：加载/布局/图块都在后台或有界步骤；界面持续显示旧图；取消即时反馈。
- 降级可观察：状态栏说明简化项、可见数与真实数（设计目标/既有 UI 结构），不隐藏降级。

### 8.7 可观察性与运行诊断

- **结构化诊断**：校验/解析器/存储/渲染统一可定位（pointer/entry/行/列/实体 ID）；现有 `Diagnostic` 已覆盖校验侧。
- **运行指标（拟议统一导出）**：阶段耗时、队列长度、在途任务、缓存字节/命中、降级级别、脏块比例、取消/失败计数、解析器版本与阶段、模型请求/拒绝/配额、存储事务/恢复事件。
- **基准报告**：`topo-bench` 已输出 JSONL 与汇总（`apps/topo-bench/src/report.rs`），可作为性能回归证据；生产态应与诊断日志分离，避免日志拖慢主路径。
- **隐私**：诊断与审计不记录密钥；采集原文默认留在本地。

### 8.8 当前实测与待验证

| 项 | 状态 |
|---|---|
| 无 GPU 窗口运行、软件渲染路径、图块/拾取/细节档 | **现有**（M0 原型与测试；无加速桌面全流程仍待目标机验收） |
| 01 §10.3 S/M/L/XL 指标（D3/D10/D50） | **待验证**：目标与口径在 01 §10.3 与 `Spec.md` §6；M0 提供工具与代理指标，不能替代平台呈现与目标机证据 |
| `.etplugin` 闭环（安装/匹配/版本/回退/子进程/示例） | **现有（主线 4da4221）**：`sample_e2e`/`plugin_flow`/`topo-plugin` 测试；工作树 8dadbd7 不含该实现；发布级 1 GiB 内存监护与 Linux `RLIMIT_AS` 仍需各目标平台实测 |
| 解析器/存储/AI 的资源预算 | **部分现有/部分待验证**：`.etplugin` v1.0 常量在 `crates/topo-plugin` 已实现；拟议托管协议与 AI 数值为拟定上限，需原型误杀率与峰值实测校准 |
| R1 真实解析器路径 | **分两路**：标准包直读现有；`.etplugin` v1.0 运行时现有（主线 4da4221，示例 `campus-dual-table` 覆盖另一输入的双表/dump 2/2/1）；仓库无 LLDP `.etplugin`，R1 LLDP 走 02 §1 文档脚本或自写程序；拟议托管协议与草案展开未实现 |

---

## 9. 兼容、迁移、回滚与演进

### 9.1 旧数据迁移与回滚

- **标准信息包**：`schema_version` 精确匹配（v1.0）；高版本/未知版本明确拒绝，不猜测转换（现有 `E_VERSION`）。旧包由当前校验器直接读取；未来升级需先发布兼容说明与夹具，再允许迁移。
- **工程（拟议）**：先备份原文件/生成可独立打开的旧版副本，再在副本上逐版本迁移并校验；成功后才替换。高版本拒绝写入并提示所需版本。迁移失败保留原版与恢复副本。
- **解析器**：升级失败保留原版本；可回退到保留版本；禁用阻断新任务。
- **知识/规则**：版本化加载；不兼容或校验失败时拒绝/降级为无知识，不静默使用旧规则。
- **回滚**：以快照/工程修订/版本记录为边界；导入失败、取消、崩溃不改变当前有效快照；工程保存失败保留旧文件与脏状态。

### 9.2 降级策略

| 触发 | 降级行为 |
|---|---|
| 解析器不可用/未安装 | 可直读标准包；提示安装/手选；不自动调用其他解析器 |
| AI 未配置/离线/超配额 | 纯代码路径继续；需要 AI 的 SKILL 明确失败或跳过；不阻塞基本导入 |
| 知识/台账加载失败或扩展引用失效 | 基本拓扑与标准校验可用；依赖知识的结论（含 VPN/VRF 服务索引、业务反查）标为未知/待确认，不猜测；已识别扩展的失效业务引用按拟议 `W_EXTENSION_REF` 隔离并保留基础图；缺采集时间不套用最新台账，冲突待决（§6.8） |
| 渲染超预算 | 标签减少 → 线型简化 → 并行边聚合 → 交互期降低底图分辨率；保留选择/追溯/保存 |
| 图块失败/取消 | 保留与当前工程一致的画面或简化画面；禁止过期命中执行编辑 |
| 工程只读/被占用/版本较高 | 只读查看/另存新文件；禁止覆盖写入 |
| 存储迁移失败 | 保留原文件；报告失败阶段；不切换身份 |

### 9.3 契约测试矩阵

| 契约 | 测试位置（现有/拟议） | 验证点 |
|---|---|---|
| 标准包 v1.0 | `crates/topo-core/tests/package_contract.rs`、`fixtures/invalid/manifest.json` | 通过、15 类反例、限额、取消、诊断上限、严格解码 |
| 数通扩展 | `crates/topo-core/tests/datacom_contract.rs` | 词表别名、层级优先级、冗余歧义、非法可选字段降级、取消 |
| 布局 | `crates/topo-layout/tests/layout_contract.rs` | 锚点、缺位、分组块、确定性、取消、D3/D10 不碰撞 |
| 渲染/拾取 | `crates/topo-render/tests/*` | 细节档、图块、并行边/自环、聚合、折叠、拾取、取消 |
| 样例场景 | `apps/desktop/tests/scenario_packages.rs`、`datacom_layout.rs`；主线 4da4221 `curated_samples.rs`、`apps/desktop/src/samples.rs` | 11 份 `fixtures/sample` 分类与端口/支撑/影响追溯；21 份 `samples/` 目录样例校验（`SAMPLE_CATALOG`，其中 `featured` 首页精选 6 份单独断言，目录与 UI 精选分开计数） |
| 解析器 R1 样例（文档脚本） | 02 §1.2–§1.6（`lldp_min.py`/`lldp_to_package.py`/`verify_package.py`/`test_lldp.py`，均为 02 文档脚本，不是仓库可执行程序） | 2/2/1、`lldp-556ab3c7ff21893d`、`sides=["a","b"]` 行 2/3、重复输入/并行边/悬空端点/失败保留；仓库同构契约测试为 `crates/topo-core/tests/package_contract.rs` |
| `.etplugin` v1.0 示例（主线 4da4221） | `apps/plugin-runner/tests/sample_e2e.rs`、`crates/topo-plugin/tests/{manifest_bundle,input_registry,wasm_runner}.rs`、`apps/desktop/tests/plugin_flow.rs` | 双表与 dump 输出逐字节一致、2/2/1、`phy-2` `down`、BOM、取消/超时/trap/诊断、清单/包/ABI 复验、登记/匹配/版本 |
| 解析器托管协议（未来，拟议） | 02 §5.3、§6.3；`Spec.md` §3 的 A03/A04 | `parser.json`/`permissions`/SKILL/JSONL、原生进程与 Wasm 变体隔离、退出码、越界/崩溃/超时/取消/超限、最小图草案展开 |
| R4/R5 主例 | 02 §8、01 §8.5（R5-AC-01…10） | 5/14/8、`trunk-m2` down、`ac-agg` degraded、容量上界 10,000 Mbps、控制/数据面、候选/未知/缺口 |
| R4-AC-02 网络服务（VPN/VRF） | 拟议；02 §8.7、01 §7.4–§7.7/§7.9（R4-AC-02、R4-AC-05…07） | 配置声明按网络/站点/设备/实例作用域归一并双向查询、同名跨域不合并；配置成立无有效活跃证据只输出“已配置，活跃性未验证”+补采项；台账/用户知识版本与 `[start, end)` 生效区间、缺采集时间不猜最新、冲突待决、人工校正审计与仅重算受影响部分；已识别扩展悬空/归属错误业务引用报 `W_EXTENSION_REF`（warning，含定位与对象 ID）并隔离，保留基础图；未知扩展原样保留；标准失败仍 `E_*` |
| 存储恢复 | 拟议（`Spec.md` §4 的 A08/A09） | 锁、事务、恢复副本、迁移、高版本保护 |
| AI 代理 | 拟议（02 §7.9、01 §9.8 R6-AC-01…08） | 密钥隔离、权限拒绝、禁止 `confirmed`、证据伪造拒绝、脱敏、离线/必需 AI 缺失、SKILL 注入、调用限额 |
| 性能 | `apps/topo-bench`（现有） | 夹具 SHA、冷暖回放、过程采样、代理指标标注 |

### 9.4 从现状到目标的迁移边界

| 目标组件 | 现状可复用 | 必须新增 | 不得破坏 |
|---|---|---|---|
| 解析器宿主/运行时 | `Spec.md`（4da4221）协议语义、`topo-core` 校验/诊断/`Limits`；主线 4da4221 的 `crates/topo-plugin`、`apps/plugin-runner`、`apps/desktop/src/app/plugin_ui.rs`、示例插件与黄金输入 | 面向 R1 LLDP 的插件/约定；未来托管协议/草案/AI；OS 沙箱与签名分发；v1.0 的 OS 级隔离与平台内存监护实测 | 标准包直读路径与 `.etplugin` v1.0 清单/ABI |
| 证据/身份层 | `Snapshot`、`extensions`、`NetworkIndex`、`Datacom` | 证据存储、去重、合并、时间/冲突、置信度；增强语义层与拟议 `W_EXTENSION_REF` 分层诊断（标准失败仍 `E_*`；未知扩展原样保留） | 不改标准字段语义与源 JSON |
| 知识/业务/规则 | `datacom` 词表、方案/角色映射；11 份 `fixtures/sample` 与 21 份 `samples/` 目录样例 | 知识加载、业务台账/用户知识（版本化、来源、左闭右开生效区间、冲突待决、人工校正审计）、业务反查、VPN/VRF 网络服务索引与双向查询（`network_services`，配置≠在线）、规则模型、版本化 | 渲染/校验不依赖知识才能工作；同范围不静默覆盖、同名跨域不合并；既有 `E_*` 与扩展现有行为不变 |
| 影响分析扩展 | `IncidentAnalysis`、`RelationDirectory`、`incident_support/path` | bundle/容量/冗余/规则/替代路径/业务绑定/缺口 | 现有 1–8 跳、方向、层/平面、支撑、边界语义与测试 |
| 工程存储 | `save_layout_copy` 原子写模式 | SQLite store、写锁、恢复、迁移、更新合并 | 标准包作为交换格式保持独立 |
| AI 代理 | 无 | 配置/密钥/授权/脱敏/校验/配额/审计 | 默认离线；不阻塞纯代码路径 |
| 观察与回归 | `topo-bench`、`LoadPhases`、`RasterStats`、`TileCacheStats` | 统一事件/计数器、平台呈现证据 | 不把代理指标冒充平台指标 |

**迁移硬规则（与 02 §9.3 对齐）**：

1. 既有 `fixtures/sample/*.topo.json`、`fixtures/bench/*.topo.json` 与 `Spec.md` §2.1 样本必须继续通过校验；不得引入使其失效的必填字段。
2. 直接路径只认标准信息包；`draft_version` 只在受管路径由宿主展开，不得写进 `.topo.json`。
3. 扩展只增不改；`cn.easytopo.datacom` 已有字段语义不变；`org.easytopo.evidence`/`service`（含可选 `network_services`）/`capacity`/`wlan` 为拟议约定，字段与诊断以 02 §8.7 为唯一来源；当前校验器只保留扩展外层。已识别扩展中悬空或归属错误的业务引用由拟议增强语义层报 `W_EXTENSION_REF`（warning，含定位与对象 ID），隔离失效关联、保留基础图、冲突待确认；标准结构/引用失败仍按原 `E_*` 处理，未知扩展原样保留。
4. 当前 `.etplugin` v1.0 清单是既有契约（`manifest_version`/`id`/`name`/`version`/`abi_version`/`output_version`/`module`/`match_any`）；任何未来托管协议只能以新版本/新命名空间增加 `entry`/`permissions`/`skill` 等字段，不得改写 v1.0 清单或向 `et_v1` 私增导入，也不要求已有 `.etplugin` 迁移。
5. 不要求解析器实现 AI：当前 v1.0 等价默认是“无 AI 通道”（清单无 `ai_proxy`，`et_v1` 无 AI 函数）；拟议协议的 `permissions.ai_proxy:"none"` 同义；纯代码解析器是一等公民。
6. 未实现能力不冒充：`.etplugin` v1.0 安装/管理 UI 与子进程运行器在主线 4da4221 **已实现**；未来任意语言托管包 UI、最小图草案、证据追溯、模型配置界面与 `easytopo ...` CLI 在实现前一律标【拟议】。
7. 跨包合并不自动猜测：不同 `network_id` 不合并；同 ID 冲突显式解决；不同链路 ID 不按端口对去重。
8. 业务台账与用户知识仅在宿主侧作为版本化、带来源的声明性输入保存，不写回标准包或扩展原值；生效区间左闭右开 `[start, end)`；缺采集时间不猜最新、冲突/无时间待决、人工校正保留原值与校正值并可审计、重算仅影响受影响部分（§6.8、01 §7.5/§7.7/§7.8）。

### 9.5 演进路线

| 阶段 | 架构交付 | 验收证据 |
|---|---|---|
| **现状（主线 4da4221；工作树 8dadbd7 落后）** | 标准包校验、数通语义、确定性布局、CPU 渲染、样例与回放工具；`.etplugin` v1.0 包校验/清单/输入快照/登记-版本-回退/匹配/wasmi 子进程运行/桌面插件入口/示例插件与黄金输入 | 现有契约测试与 M0 笔记；`sample_e2e`/`plugin_flow`/`topo-plugin` 测试（2/2/1 `phy-2` down、双表=dump） |
| **M1 纵向闭环** | 编辑/编排/保存（拟议优先 store 或先文件副本）、重导入差异与撤销 | 端口追溯、保存重开、更新确认与撤销 |
| **M2 解析器通路（基线已落地，剩余收尾）** | 已落地：`.etplugin` v1.0 登记、匹配、受限子进程、暂存、诊断、取消、版本回退；剩余：LLDP/更多插件示例、发布级 1 GiB 内存监护与 Linux/Windows/macOS 实测、OS 沙箱与签名评估 | 已有黄金样例等价与失败保留；A03/A04 目标机证据补齐 |
| **M2+ 知识与分析** | 证据层、业务台账/用户知识（版本/生效区间/冲突/人工校正）、业务反查、VPN/VRF 网络服务索引与双向查询（配置≠在线，R4-AC-02）、增强语义层与拟议 `W_EXTENSION_REF`、规则/容量/冗余、置信度；WLAN/广域/DC/防火墙场景规则 | R4/R5 假设案例（`warehouse-wlan-demo` 5/14/8）与反例测试；R4-AC-02 配置≠在线与同名跨域不合并反例；未知/缺口表达 |
| **M3 发布门槛** | 工程恢复/迁移、故障注入、无加速目标机验收、打包 | A01–A12（见 `Spec.md`）、目标机独立报告 |
| **M4+ 增强** | 多视图、局部精排、未来托管协议/最小图草案、SKILL 宿主代理（需安全评审与 ABI 版本）、更多语言绑定 | 安全评审 + 审计 + 回归 |

---

## 10. 可验证不变量与验收证据矩阵

| 需求 | 关键不变量 | 验收证据（现有/拟议） |
|---|---|---|
| **R1 首次接入与预览** | 直读与解析器路径得到等价规范快照；02 §1.4 样例 2 设备/2 端口/1 物理链路（`lldp-556ab3c7ff21893d`）；`sides=["a","b"]` 行 2/3 可追溯；重复输入仍 1 条链路、追加重复行保留 4 条来源；并行变体 2/4/2；悬空 `CORE-01:GE9_9_9` 报 `E_REF` 且旧图保留；`.etplugin` 示例以不同输入（`campus-dual-table`）验证同一 2/2/1 与 `phy-2` `down` | 现有：标准包直读、计数、链路方向、诊断；02 §1.2–§1.6 文档脚本/夹具；主线 4da4221 `.etplugin` 安装/匹配/子进程运行与示例（`sample_e2e`/`plugin_flow`）；拟议：R1 LLDP 的 `.etplugin` 等价、证据 UI、宿主重导入合并、最小图草案 |
| **R2 包校验/扩展/兼容** | 严格解码与限额；未知字段拒绝；扩展保留；版本不匹配明确拒绝；坏包不提交；`.etplugin` 输出与清单/ABI 复验 | 现有：`package_contract`、`datacom_contract`、15 个无效夹具；主线 4da4221 `crates/topo-plugin/tests/{manifest_bundle,wasm_runner,input_registry}.rs`；拟议：未来托管协议清单兼容、草案展开 |
| **R3 数据归一与可追溯拓扑** | 稳定 ID 为身份；引用完整；层/组/自连规则；双向实体唯一；并行边保留；原子提交；取消/失败不改旧图；`.etplugin` 输出复用同一 `validate_bytes` | 现有：`NetworkIndex`、`Scene`、`validate`、`handle_loaded`；主线 4da4221 `runner.rs::validate_standard_output_with_limits`；拟议：证据层、快照 diff、重导入幂等 |
| **R4 方案及业务双向查询** | 业务绑定必须有证据/来源；反查结果可回到设备/端口；无证据给候选+置信度；`svc-wms` → `PDA-01:WLAN0`/`WMS-SRV-01:eth0` 与候选 bearers/dependencies；VPN/VRF 网络服务按作用域归一并可双向查询，同名跨域不合并 | 现有：方案/角色/层级与关系目录；拟议：`org.easytopo.service` 解析、业务索引、VPN/VRF 服务索引、查询 API 测试（02 §8.6、§8.7） |
| **R4-AC-02 配置不等于在线（拟议语义层）** | 配置声明（按网络/站点/设备/实例作用域归一）不等于活跃；无有效活跃证据只输出“已配置，活跃性未验证”并列补采项；同名跨域不合并；业务台账/用户知识版本+来源+左闭右开生效区间，缺采集时间不猜最新、冲突待决、人工校正可审计且只重算受影响部分；已识别扩展的悬空/归属错误业务引用报拟议 `W_EXTENSION_REF`（warning，含定位与对象 ID），隔离失效关联并保留基础图；标准校验失败仍按原 `E_*`；未知扩展原样保留 | 现有：`topo-core` 仅校验标准包结构/引用/限额与扩展外壳、原样保留未知扩展；拟议：02 §8.7 语义、增强语义层 `W_EXTENSION_REF`、网络服务索引/双向查询、业务台账与用户知识版本/生效区间（01 §7.9 R4-AC-02、R4-AC-05…07） |
| **R5 异常影响** | 控制/数据面分离；方向/层/VRF 约束；冗余/容量/替代路径显式；已知/未知与置信度；结论带证据与规则版本；主例 `trunk-m2` down → `ac-agg` degraded、存活 1 条、容量上界 10,000 Mbps，WMS 影响取决于未知转发模式；`wms-l3` 仅为 `WMS-SRV-01:eth0 → CORE-01:GE0_0_10` 的 `forward` 单段，正向可达与完整回程证据不足；候选 `bearers` 集合（数组顺序仅稳定展示）不作有向可达、路径或跳数证明（§5.9.4） | 现有：`IncidentAnalysis`（邻域/方向/层/平面/控制面/支撑/边界/上下游）；拟议：`org.easytopo.*` 语义、bundle/容量/规则/业务/缺口测试与 01 §8.5 R5-AC-01…10 |
| **R6 AI 与权限** | 默认 `enabled:false`/`allow_external:false`；密钥不出宿主（`api_key_ref`）；数据范围最小；外发需授权；模型只能输出 `candidate`；输出结构校验；审计可追溯；失败不影响确定性路径 | 拟议：02 §7.9 / 01 §9.8 用例（密钥隔离、权限拒绝、禁止 confirmed、证据伪造、脱敏、离线、配额） |
| **R7 性能与恢复** | 预算分阶段、背压有界、取消可测、失败不污染、保存/恢复保留最后一版、降级可观察 | 现有：`topo-bench`、`LoadPhases`、`TilePool`/`TileCache`、原子写；待验证：目标机指标（01 §10.3 S/M/L/XL）、解析器/存储/AI 基准、恢复注入测试 |

**关键验收场景摘录**（完整产品验收在 [01-product.md](./01-product.md)）：

- R1：直接导入 02 §1.4 标准包；`.etplugin` 示例以 `campus-dual-table`（不同输入）验证同一 2/2/1 验收（双表=dump、`phy-2` down）；重复输入/追加重复行按 02 §1.6.1；并行边 02 §1.6.2；悬空端点 02 §1.6.3；失败保留 02 §1.6.4。
- R2：15 个现有反例 + 解析器输出非法/超限/不完整；解析器未注册/禁用/版本不兼容均不得“偷偷”运行；`draft` 只在受管路径展开。
- R3：重导入改名/删除/换端/结构冲突预览正确；`both` 交换视为等价；失败/取消/迟到结果不切换快照。
- R4/R5：02 §8 的 `warehouse-wlan-demo`（5/14/8）；`trunk-m2` down 时已证实/候选/未证实按 §5.9.5 表达；双成员失效（反事实）与未知状态按 01 §8.5；AC 控制面故障不误判为数据业务中断；`missing_evidence` 必须显式列出。
- R4-AC-02：设备有 VPN/VRF 配置但无活跃路由或接口状态未知时，只显示“已配置，活跃性未验证”+补采项；同名跨域不合并；失效扩展业务引用报拟议 `W_EXTENSION_REF` 且基础图保留；台账/知识版本与生效区间过滤、无时间/冲突待决、人工校正审计与仅重算受影响部分按 §6.8 与 02 §8.7 验收。
- R6：未授权调用被拒；密钥不出现在标准包/日志/job/解析器返回；模型输出 `confirmed` 或伪造证据引用判 `P_AI_INVALID`；离线/超时/取消/配额有界；`ai_required=true` 离线失败且旧图保留。
- R7：D3/D10 指标按 01 §10.3 与 `Spec.md` §6 重复测量；D50 可取消；保存/恢复/迁移失败保留旧文件；无加速桌面全流程证据。

---

## 11. 风险、未验证事项与开放问题

| 风险/未验证项 | 影响 | 当前状态 | 后续动作 |
|---|---|---|---|
| 目标机/无加速桌面实测缺失 | 无法宣称性能达标 | 待验证（Spec A11） | 按 Spec §6 在目标机采集真实呈现与进程峰值 |
| `.etplugin` 运行时覆盖与基线差异 | 工作树 8dadbd7 无 `crates/topo-plugin`/`apps/plugin-runner`/插件 UI；主线 4da4221 有 v1.0 闭环，但没有 LLDP 示例插件、未来托管协议、草案或 AI | 现状分叉（主线 4da4221 为开发基线） | 以主线 4da4221 与 02 §5.2 为准；R1 LLDP 继续走外部程序直出；新建插件以 `campus-dual-table` 为模板 |
| 运行器 OS 权限/环境继承 | `plugin-runner` 以当前用户权限与继承环境启动，无 chroot/namespace 文件沙箱；Wasm 模块虽无 OS 导入，运行器缺陷或环境中的敏感值不受 ABI 保护 | 主线 4da4221 现状（02 §5.2.4） | 发布封装按最小权限运行并清理环境；后续评估 OS 沙箱与签名分发；不声称 Wasm 等于 OS 隔离 |
| 证据层/业务映射/网络服务与规则未实现 | R4/R5 只能做到现有邻域与支撑分析；VPN/VRF 配置不能自动展示为“已配置，活跃性未验证”（R4-AC-02） | 拟议（语义格式以 02 §8.7 为准，架构见 §6.8） | 按 02 §8.7 实现网络服务/证据/业务数据模型与测试夹具，再扩展 `IncidentAnalysis`；未实现前不得宣称可用 |
| 容量/冗余数值缺真实基准 | 影响结论可能基于假设参数 | 待验证 | 从采集/配置获取带宽、成员数、保护模式；未获取则标低置信度 |
| 模型代理安全边界复杂 | 数据外泄/提示注入风险 | 拟议 | 默认离线；范围白名单；脱敏；人工确认；安全评审后再开放；当前 v1.0 无 AI 通道 |
| 原生托管包隔离不足 | 任意代码可执行；文件/网络隔离依赖 OS 沙箱（待验证） | 已知风险（拟议协议） | 安装显式信任确认、最小权限、工作目录/输入快照、超时与进程树终止；优先推荐 Wasm 变体 |
| `org.easytopo.*` 语义层未实现 | 02 §8 的业务/容量/控制面扩展及 `org.easytopo.service.network_services` 目前只被校验器保留外层，不能被现有分析自动解释；增强语义层与 `W_EXTENSION_REF` 亦未实现 | 拟议（字段/诊断以 02 §8.7 为准；当前 `topo-core` 只校验标准包与扩展外壳） | 新增知识/证据/增强语义层解释 `service`（含 `network_services`）/`capacity`/`wlan`/`evidence`；对已识别扩展的悬空/归属错误业务引用报 `W_EXTENSION_REF`（warning）并隔离失效关联、保留基础图；当前 `LinkFacts::is_control_only` 仅识别 `cn.easytopo.datacom` |
| VPN/VRF 配置被误读为在线或同名跨域误合并 | 把配置声明当“业务在线”，或把不同网络/站点/设备的同名 VPN/VRF 合并，导致服务查询与影响结论错误 | 边界已裁定（R4-AC-02、§6.8、02 §8.7），能力未实现 | 索引键含作用域、同名跨域不合并；无有效活跃证据只输出“已配置，活跃性未验证”并列补采项；应用业务映射、方向/回程、异常影响各有独立证据门槛；UI/查询测试覆盖正反例 |
| `wms-l3` 方向与正向可达/回程证据不足（证据不足反例） | 02 §8.3 包内 `wms-l3` 固定为 `WMS-SRV-01:eth0 → CORE-01:GE0_0_10` 的 `forward` 一个 L3 段；`svc-wms.bearers` 是候选承载资源关联集合（JSON 数组顺序仅稳定展示，不表示顺序、方向、邻接或跳数）；包内无 `CORE-01 → WMS-SRV-01` 反向/回程记录，也无 `PDA-01 → WMS-SRV-01` 正向可达证据（路由/会话/策略/流量） | 已裁定（以 01 §8.3、02 §8.2/§8.4.2 为准；包原值 5/14/8 不变，不翻端/不改 `both`/不虚构链路） | 按 §5.9.4 只输出候选承载资源集合（隧道候选含 `ac-agg`、本地候选不含 `ac-agg`；`capwap-ctrl` 控制依赖独列）、依赖与证据缺口；补证条件见 §5.9.4 与 01 §8.2；补证前不输出正向可达/完整回程结论 |
| 本册与 02/01 的样本一致性 | 两案 ID/计数/结论需持续同步；VPN/VRF 语义与诊断码需与 02 §8.7 一致 | 以 02 为唯一规范来源，按固定对照表核对（§5.8、§5.9、A.4） | 03 不复制 R1/WMS 整包 JSON，仅引用与复算；主例固定 `warehouse-wlan-demo` 5/14/8；R1 固定 `campus-lldp` 2/2/1；样本扩展以 02 为准；网络服务字段/`W_EXTENSION_REF` 以 02 §8.7 为准 |
| 大图/解析器/存储基准误差 | 预算过松或误杀 | 待校准 | 原型记录误杀率与峰值，更新拟定限额 |
| 现有 `bypass_candidates` 为空 | 替代路径分析未实现 | 有条件支持 | 作为 R5 扩展实现并补测试 |
| 现有保存仅为布局副本 | 无工程级恢复/迁移 | 现有差距 | M1/M3 落地 store 与恢复测试 |
| 知识/规则/台账版本与来源治理 | 旧规则误用；缺采集时间套用最新台账；同名跨域/冲突静默覆盖；人工校正不可追溯 | 拟议（§6.8、01 §7.5/§7.7/§7.8） | 版本化、带来源、左闭右开 `[start, end)` 生效区间按快照采集时间过滤；缺时间不猜最新并显式选版本；冲突并列待决；人工校正保留原值/校正值/作者/时间并可审计；重算仅影响受影响部分；加载失败降级、结果附版本号 |

---

## 附录 A：源码与文档定位索引

### A.1 现有实现（用于核对）

| 主题 | 定位 |
|---|---|
| 校验入口与限额 | `crates/topo-core/src/lib.rs:23-106`（`DEFAULT_MAX_BYTES`/`DEFAULT_MAX_ENTITIES`/`MAX_JSON_DEPTH`、`Limits`:33、`ValidatedPackage`:62、`validate_bytes`:88、`validate_file`:101） |
| 严格 JSON 解码 | `crates/topo-core/src/parser.rs`（`Parser`、`ParsedValue`、取消轮询常量） |
| 校验实现 | `crates/topo-core/src/validate.rs`（`validate_bytes`、`validate_links`、`support_layer_allowed`、`MAX_GROUP_DEPTH`:16）；只校验标准包与扩展外壳（`extensions` 原样保留），不解释 `org.easytopo.*` 语义（§6.8） |
| 诊断 | `crates/topo-core/src/diagnostics.rs`（`DiagnosticCode`:30、`Diagnostic`、`DETAIL_RECORD_LIMIT`:6） |
| 模型 | `crates/topo-core/src/model.rs`（`Snapshot`、`Node`、`Port`、`Link`、`Group`、`LayerMask`、`Tier`、`Status`、`Direction`） |
| 稠密索引 | `crates/topo-core/src/index.rs`（`NetworkIndex`:132、`LinkEdge`、`AdjacencyEntry`、`LayerBitset`） |
| 数通语义 | `crates/topo-core/src/datacom.rs`（`Datacom`:235、`LinkFacts::is_control_only`:120、`DATACOM_EXTENSION`:28、`DATACOM_ISSUE_LIMIT`:34）、`src/datacom/vocab.rs`（规范码） |
| 布局 | `crates/topo-layout/src/lib.rs:120`（`place`）、`LayoutOptions`:17 |
| 场景/投影/渲染 | 主线 4da4221（按版本 + 符号 + 相对路径核对，省略易漂移行号）：`crates/topo-render/src/scene.rs`（`Scene`、`Scene::from_validated`）、`camera.rs`（`DetailLevel`、`TileContentKey`）、`render.rs`（`TILE_SIZE`、`DEFAULT_TILE_CACHE_LIMIT_BYTES`、`rasterize_tile`、`TileCache`）、`pick.rs`（`pick_at`）、`labels.rs`、`aggregate.rs`；`render.rs` 的 `rasterize_tile`/`TileCache` 在 8dadbd7 也存在但行号不同 |
| 加载管线 | 主线 4da4221：`apps/desktop/src/pipeline.rs`（`load_pipeline_cancellable`、`load_pipeline_bytes_cancellable`、`finish_load`、`save_layout_copy`、`LoadPhases`；行号省略）；`load_pipeline_bytes_cancellable` 仅主线 4da4221 有，工作树 8dadbd7 只有 `load_pipeline`/`load_pipeline_cancellable` |
| 图块池 | `apps/desktop/src/worker.rs`（`MAX_TILE_WORKERS`:12、`MAX_INFLIGHT_TILES`:13、`TilePool`:72） |
| 影响分析 | `apps/desktop/src/analysis.rs`（`IncidentAnalysis`、`IncidentSource`、`IncidentDirection`、`RelationDirectory`；`bypass_candidates` 恒空于 :1678）、`analysis/incident_support.rs`、`analysis/incident_path.rs`、`analysis/datacom_summary.rs` |
| 应用状态/失败处理 | `apps/desktop/src/app.rs::handle_loaded`（主线 4da4221 L2143；`load_error` 保留重试请求）、`app/history.rs`（几何撤销栈） |
| 离线插件包校验 | 主线 4da4221：`crates/topo-plugin/src/bundle.rs`（`verify_bundle_file/bytes`、`MAX_PACKAGE_BYTES`）、`manifest.rs`（`Manifest`、`PluginVersion`、`matches_names`）、`error.rs`（`ErrorCode`、`PluginDiagnostic`）、`packager.rs`（`package_bundle`、`prepare_sdk_module`）、`zip_support.rs` |
| 插件输入快照 | 主线 4da4221：`crates/topo-plugin/src/input.rs`（`InputSnapshot`、`InputLimits`、`MAX_INPUT_ENTRIES`/`MAX_INPUT_PATH_BYTES`/`MAX_INPUT_FILE_BYTES`/`MAX_INPUT_TOTAL_BYTES`/`MAX_INPUT_ZIP_BYTES`） |
| 插件登记/版本/匹配 | 主线 4da4221：`crates/topo-plugin/src/registry.rs`（`PluginRegistry`、`InstalledPlugin`、`Candidate`、`install_bundle`、`load`、`activate`、`rollback`、`set_enabled`、`match_candidates`、`default_registry_root`、`PLUGIN_DIR_ENV`） |
| 插件 Wasm ABI 与运行器 | 主线 4da4221：`crates/topo-plugin/src/wasm.rs`（`validate_wasm_module`、`HostFunction`、`MAX_MEMORY_PAGES=4096`、`MAX_TABLES=1`、`MAX_TABLE_ELEMENTS=16384`）、`runner.rs`（`PluginRunner`、`RunLimits`、`execute_job_directory`、`execute_in_process`、`DEFAULT_TIMEOUT=120s`、`CANCEL_GRACE=500ms`、`DEFAULT_FUEL=5e9`、`MAX_HOST_CALLS=1e6`、`MAX_READ_TOTAL=4GiB`、`MAX_OUTPUT_BYTES=256MiB`、`MAX_EMIT_CHUNK=1MiB`、`MAX_DIAGNOSTICS=1000`、`MAX_DIAGNOSTIC_BYTES=8KiB`、`MAX_RESULT_BYTES=16MiB`）、`platform.rs`（`CHILD_MEMORY_LIMIT_BYTES=1GiB` 及平台内存预算） |
| 运行器子进程入口 | 主线 4da4221：`apps/plugin-runner/src/main.rs`（`--help`/`--job-dir`）、`topo_plugin::execute_job_directory` |
| 桌面插件入口 | 主线 4da4221：`apps/desktop/src/app/plugin_ui.rs`（`PluginUiState`、`install_bundled_plugin`:598、`install_bundle_path`:594、`begin_input`:638、`select_candidate`:736、`start_run`:754、`cancel_run`:834、`finish_run`:855、`execute_plugin_run`:1076、`route_dropped_path`:1283、`normalize_input_job`:991、`COLLECTION_EXTENSIONS`） |
| 示例插件与黄金输入 | 主线 4da4221：`plugins/examples/campus-dual-table/{manifest.json,src/lib.rs,Cargo.toml}`、`samples/plugins/campus-dual-table.etplugin`（20,176 字节）、`samples/plugin-inputs/campus-dual-table/{dual-table,merged,expected.topo.json}` |
| 插件测试与脚本 | 主线 4da4221：`apps/plugin-runner/tests/sample_e2e.rs`、`crates/topo-plugin/tests/{manifest_bundle,input_registry,wasm_runner}.rs`、`apps/desktop/tests/plugin_flow.rs`、`scripts/build-sample-plugin.{sh,ps1}`、`docs/解析插件指南.md`（后两项在工作树 8dadbd7 不存在，仅文本标注） |
| 基准 | `apps/topo-bench/src/*`、`docs/M0_BENCH_NOTES.md` |

### A.2 规范与设计文档

| 文档 | 关系 |
|---|---|
| [01-product.md](./01-product.md) | 产品需求、流程、指标与验收（指标以它为准） |
| [02-parser-design.md](./02-parser-design.md) | 字段、协议、ABI、命令、错误码、样例与开发手册的唯一规范来源 |
| [02-parser-design.md](./02-parser-design.md) §8.7（拟议） | `org.easytopo.service.network_services` 及 VPN/VRF 网络服务拟议语义、`W_EXTENSION_REF` 与业务台账/用户知识输入的**唯一格式来源**；本册 §6.8 只引用语义与证据门槛，不重复字段定义 |
| [Spec.md](../../../Spec.md) | 开发规格与验收（v1.0 信息包、解析器协议、性能协议）；**工作树 8dadbd7 版本 §3.2/§3.3 仍写 Wasmtime，主线 4da4221 版本已更新为 wasmi 0.46 与 `apps/plugin-runner`，本册以主线为准** |
| [产品设计方案.md](../../../产品设计方案.md) | 交互与视觉设计 |
| [架构设计方案.md](../../../架构设计方案.md) | 早期架构设计与渲染/插件/存储取舍（§5 的 Wasm 提案不代表当前主线实现） |
| [数通信息包指南.md](../../数通信息包指南.md) | 数通扩展字段、词表与样例 |
| `docs/解析插件指南.md`（主线 4da4221） | 主线插件包格式、ABI、限额、隔离边界与示例运行步骤；工作树 8dadbd7 无此文件，故只作文本标注，不建相对链接 |
| [M0_CORE_NOTES.md](../../M0_CORE_NOTES.md)、[M0_BENCH_NOTES.md](../../M0_BENCH_NOTES.md)、[M0_PLAN.md](../../M0_PLAN.md) | M0 现状实证与边界；`M0_PLAN` 的“M0 不做插件”描述只适用于旧工作树，主线 4da4221 已加入 `.etplugin` 实现 |

### A.3 本文状态汇总

| 类别 | 内容 |
|---|---|
| **现有** | 标准包校验/诊断/索引/数通扩展（`extensions` 只校验外壳并原样保留，不解释 `org.easytopo.*` 语义）；确定性布局；CPU 渲染/图块/拾取/聚合；关系目录与邻域/支撑/边界分析；文件原子写布局副本；基准工具；**主线 4da4221 的 `.etplugin` v1.0**（包/清单/ABI 校验、输入快照、登记/版本/回退/匹配、`plugin-runner` + wasmi 子进程、桌面插件入口、`campus-dual-table` 示例与测试） |
| **有条件支持** | 影响分析（缺容量/冗余/替代路径/业务绑定/置信度）；可观察性（基准有、生产计数缺）；保存（仅布局副本，无工程）；插件隔离（进程 + wasmi 限额，但无 OS 文件沙箱、无签名分发） |
| **拟议** | 未来托管协议（`parser.json`/JSONL/任意语言入口）与最小图草案；SKILL/模型代理（新协议/新 ABI）与 `easytopo` CLI；证据层与身份合并；业务反向索引；VPN/VRF 网络服务索引（`org.easytopo.service.network_services`，配置≠在线）与双向查询；业务台账/用户知识（版本、来源、左闭右开生效区间、冲突待决、人工校正审计、仅重算受影响部分）；增强语义层与 `W_EXTENSION_REF`（warning）分层诊断；规则与知识层；SQLite 工程存储/恢复/迁移/重导入合并；统一运行指标；`org.easytopo.*` 语义解释 |
| **待验证** | 01 §10.3 的 S/M/L/XL 真实平台性能（D3/D10/D50）；无加速目标机全流程；解析器/存储/AI 资源预算；v1.0 平台内存监护（Linux `RLIMIT_AS`/macOS 采样/Windows Job Object）与原生进程 OS 沙箱能力；R4/R5 主例（02 §8）与 01 §8.5 反例测试；R4-AC-02 配置≠在线、同名跨域不合并与 `W_EXTENSION_REF` 反例 |

### A.4 02/01 依据对照（便于核对）

| 本册位置 | 02/01 依据 | 对齐内容 |
|---|---|---|
| §2.1、§4.1–§4.5、§9.4 | 02 §5.2（v1.0 已实现）、§5.3（未来选项）；主线 4da4221 `crates/topo-plugin`/`apps/plugin-runner`/`plugin_ui`；`Spec.md`（4da4221）§3 | `.etplugin` 清单 8 字段、无 `permissions`/`skill`，`et_v1` 七宿主函数，登记/版本/回退/锁定、wasmi 隔离与限额、无 OS 沙箱；未来托管协议与草案为独立拟议选项 |
| §4.2、§5.5、§5.8、§9.3 | 02 最短路径、§1.2–§1.6、§4、§5.2.5 | R1 CSV/期望包/端口与链路 ID/证据 `org.easytopo.evidence`/幂等/并行/悬空/失败保留；最小图草案仅受管路径；双表 `.etplugin` 与 LLDP 外部直出“输入不同、共同 2/2/1” |
| §4.3、§4.4、§4.7 | 02 §5.2.2、§5.2.4、§5.3.2、§6.3；01 §9.6 | 当前 v1.0 无权限字段；拟议权限默认与原生/Wasm 隔离；资源、取消/超时、退出码/错误码引用 |
| §5.4、§5.5 | 02 §3.11、§3.12、§9.3 | 证据字段与候选/已证实语义、扩展命名空间、迁移硬规则 |
| §5.9、§6.3–§6.6、§10 | 02 §8.1–§8.6（VPN/VRF 见 §8.7）；01 §8.1–§8.5 | `warehouse-wlan-demo` 5/14/8、8 条链路、`svc-wms`、控制/转发分离、容量上界 10,000 Mbps、证据缺口与反例；`wms-l3` 为 `WMS-SRV-01:eth0 → CORE-01:GE0_0_10` 的 `forward` 单段、候选承载资源集合顺序不参与、跨层同段不重复计跳（§5.9.4）；扩展规则行标明独立示例 |
| §6.8、§9.2–§9.5、§10–§11 | 02 §8.7；01 §7.4–§7.8、§7.9 R4-AC-02/R4-AC-05…07 | VPN/VRF `network_services` 配置证据→按网络/站点/设备/实例作用域归一的索引与双向查询；配置成立无有效活跃证据只输出“已配置，活跃性未验证”+补采项；同名跨域不合并；与应用业务、方向/回程、异常影响的不同证据门槛；台账/用户知识版本与 `[start, end)` 生效区间、缺采集时间不猜最新、冲突待决、人工校正审计与仅重算受影响部分；标准 `E_*` 与拟议 `W_EXTENSION_REF`（warning，含定位与对象 ID）分层，未知扩展原样保留；增强语义/草案/`easytopo` CLI/AI/SKILL 均拟议 |
| §7 | 02 §7.1–§7.9；01 §9 | 默认关闭/外发授权、`api_key_ref`、`candidate_claims/v1`、禁止 `confirmed`、配额/超时/降级、R6 验收；当前 v1.0 无 AI 通道 |
| §8 | 01 §10.1–§10.6；02 §5.3.7；主线 4da4221 `runner.rs`/`input.rs`/`wasm.rs`/`platform.rs` | S/M/L/XL 规模、预算与测量口径、恢复/取消/超限；v1.0 实测常量与 Spec §3.3 队列说明 |

## 附录 B 与专题 04–09 的衔接：知识/台账、路径、故障与资源预算职责

> 本附录只作导航与衔接，不改变本册 §1–§11 的宿主职责、架构决策、资源预算与既有边界；不新增字段、依赖、性能数字或开发阶段。总册见 [04 华为数通知识与解决方案全景设计](./04-huawei-datacom-landscape.md)。

- **知识/台账职责**：仍由本册 §6.1–§6.2、§6.8 与 02 §8.7.2 承担——宿主侧版本化、带来源的声明性输入（`easytopo.ledger.v1`/`easytopo.knowledge.v1`），按 `[start,end)` 与快照采集时间评估，冲突并列待决、人工校正留痕、只重算受影响部分；不写回标准包、不覆盖原值；规则只声明识别/归一/布局/提示口径，不声明状态/在线/可达。04 阅读入口·一笔业务如何从对象读到证据（八步）、§3.3 第 7 步只引用这些规则，不另立格式。
- **路径与交接职责**：本册 §5.4–§5.6（证据/身份/时间/并行边/重复名）与 §6.4（影响分析算法及前条件）是既有核心；04 §3.1–§3.3 的九层建模把跨领域对象映回标准字段、`cn.easytopo.datacom`、拟议 `org.easytopo.*` 与宿主台账/外部分析键，且不改本册“身份 `(network_id, kind, id)`、`supports` 只向下、`bearers` 无序、控制/管理不扩散、方向与回程分开”的硬边界。
- **故障与影响职责**：故障事件→稳定 ID 的解析与影响分析仍由本册 §6.4 承担；04 §3.5 的“冗余下降/带宽风险/服务降级/已证中断”是资源与证据推导四类结论，09 §3.6 的“客户实际受影响/容量风险/失去冗余/证据不足”是业务合同与证据门槛四类，两者各自列侧重点并只在“缺容量/冗余/业务绑定/置信度时按候选/未知/未评估、不把配置存在/控制器视图/仿真当实测或业务影响”上关联，不是同一套四分类；05 §4.4 的 E0–E4 是五级证据等级，与结论分类分开；与 03 §6.4、01 §8.4 的规定一致。`W_EXTENSION_REF` 分层诊断与 `network_services` 配置≠在线门槛（§6.8）不变。
- **资源预算**：性能目标、硬上限、分阶段预算、背压与测量口径仍以 Spec §6/§8.4 与本册 §8.1–§8.3 为准；04 与 05–09 不新增硬编码性能承诺或数值；未测项保持“待验证”。解析器/语义/知识/影响分析仍受既有上限（标准包 256 MiB、2,000,000 实体、深度 64、诊断 1,000 条等）与离线、无 GPU 前提约束。
- **开放接入与状态**：脚本、`.etplugin` v1.0 与拟议受管路径仍走同一 `topo-core` 校验与提交边界（OP-01/OP-02）；`org.easytopo.*` 语义、台账/知识、证据索引与增强语义层仍为拟议（§6.7/§6.8）；既有 60 条 AC、A01–A14 与示例/夹具不变（Spec §8.5、§8.8）。
