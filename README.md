<div align="center">
  <img src="site/assets/icons/icon-192.png" width="92" height="92" alt="EasyTopo 应用图标">
  <h1>EasyTopo</h1>
  <p><strong>离线数通拓扑理解、关系追踪与故障影响分析工作台</strong></p>
  <p>
    严格校验 <code>.topo.json</code>，沿端口、图层与 <code>supports</code> 追踪关系，<br>
    在确定性的纯 CPU 画布上把拓扑事实变成可解释的判断。
  </p>
  <p>
    <img src="https://img.shields.io/badge/Rust-1.88%2B-115ec2?logo=rust&logoColor=white" alt="Rust 1.88+">
    <img src="https://img.shields.io/badge/website-GitHub%20Pages-115ec2?logo=githubpages&logoColor=white" alt="GitHub Pages 网站">
    <img src="https://img.shields.io/badge/status-M0%20prototype-e39618" alt="项目状态：M0 原型">
  </p>
  <p>
    <a href="https://h995466039.github.io/EasyTopo/"><strong>在线站点</strong></a>
    &nbsp;·&nbsp; <a href="https://github.com/h995466039/EasyTopo"><strong>GitHub 仓库</strong></a>
    &nbsp;·&nbsp; <a href="#quick-start"><strong>快速开始</strong></a>
    &nbsp;·&nbsp; <a href="#docs"><strong>文档索引</strong></a>
  </p>
  <p><sub><strong>M0 原型：</strong>当前聚焦标准信息包、CPU 工作台、离线解析插件与假设影响分析；SQLite 工程文件与快照更新合并仍是后续目标。</sub></p>
</div>

<p align="center">
  <a href="artifacts/m0/ui-datacom-v2/main/normal.png" title="查看 2880 × 1630 原始截图">
    <img src="artifacts/m0/ui-datacom-v2/main/normal.png" alt="EasyTopo 北区园区网综合视图：分层园区拓扑、VRRP、异常列表、声明校验与关系侧栏" width="100%">
  </a>
</p>

<p align="center">
  <strong>北区园区网 · 综合视图</strong><br>
  <sub>仓库内已跟踪的真实桌面输出（macOS 2×，2880 × 1630），不是概念稿。点击图片查看原始分辨率。</sub>
</p>

## 为什么是 EasyTopo

EasyTopo 不是把配置文本直接画成图片。它先保留并验证输入中的稳定 ID、端口、链路图层、方向、状态与显式承载关系，再让工程师在同一工作台里追问：**当前是什么结构、上下游依赖是什么、如果这里失效会影响到哪里？**

网络类型识别、关系与事故结果均是对结构证据的解释，不代表实时流量、现网故障或已确认切换。

## 核心能力

| 能力 | 当前 M0 实现 |
| --- | --- |
| **严格信息包校验** | 严格解码 UTF-8 `.topo.json`，拒绝 BOM、重复键、非法数字与未知字段；校验 Schema、引用、层级、端点、组环、支撑关系与资源上限，诊断带路径/行列。 |
| **离线首页与外部样例** | 无参数启动进入全宽离线首页；提供 6 张精选场景卡与 21 份外部样例资料库，可按分类、规模、解决方案与拓扑筛选；样例不嵌入二进制。 |
| **跨层关系与假设事故** | 综合、物理、L2、L3、逻辑业务五种视图；支持按图层与承载平面过滤、搜索、组树、端口/链路检查、上下游与 `supports` 追踪，以及 1–8 跳假设影响分析。 |
| **离线解析插件** | 安装、切换、回退 `.etplugin`；在独立 `plugin-runner` 子进程中运行受限 Core Wasm 解析器，暂存输出再次通过标准信息包校验后进入工作台。 |
| **纯 CPU 画布** | Iced 0.14 + `tiny-skia` 软件路径；4 个 CPU 图块 worker、256 × 256 图块、LRU 缓存、内容键去重、空间拾取、并行边合并与远景聚合。 |
| **布局与平台交付** | 自动/分层/环形/原始坐标布局、节点与整组拖动、左/上对齐与水平/垂直等距、布局撤销/重做、坐标另存；提供 macOS arm64 打包脚本与 Windows x64 打包脚本/工作流配置。 |

## 真实界面

下表均为真实桌面输出；README 使用 `site/assets/screenshots/` 的 1600px 优化副本，图片链接指向仓库原始 PNG。更多场景可在线切换：[Live Gallery](https://h995466039.github.io/EasyTopo/#workspace)。

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="artifacts/m0/ui-datacom-v2/spine-leaf/normal.png"><img src="site/assets/screenshots/spine-leaf.jpg" alt="Spine–Leaf 数据中心工作台" width="100%"></a><br>
      <strong>Spine–Leaf 数据中心</strong><br>
      识别脊/叶角色，展示并行链路、LACP 聚合、异常与声明校验。
    </td>
    <td width="50%" valign="top">
      <a href="artifacts/m0/ui-datacom-v2/branch-ha/normal.png"><img src="site/assets/screenshots/branch-ha.jpg" alt="双出口安全分支工作台" width="100%"></a><br>
      <strong>双出口安全分支</strong><br>
      串联双出口 AR、HRP 主备防火墙、简化核心、接入、CAPWAP 与终端。
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="artifacts/m0/ui-datacom-v2/provider-wan/normal.png"><img src="site/assets/screenshots/provider-wan.jpg" alt="MPLS L3VPN 双归属工作台" width="100%"></a><br>
      <strong>MPLS L3VPN 双归属</strong><br>
      区分 P、PE、CE、VRF 与 Access / Underlay / Overlay 承载平面。
    </td>
    <td width="50%" valign="top">
      <a href="artifacts/m0/ui-datacom-v2/evpn-fabric/normal.png"><img src="site/assets/screenshots/evpn-fabric.jpg" alt="EVPN/VXLAN 双活机房工作台" width="100%"></a><br>
      <strong>EVPN / VXLAN 双活机房</strong><br>
      展示双 Spine、Leaf、边界 Leaf、M-LAG、双归属服务器与 VNI Overlay。
    </td>
  </tr>
</table>

<a id="quick-start"></a>

## 快速开始

### 环境要求

- Rust **1.88 或更高版本**，以及可用的 Cargo 工具链。
- 可用的图形桌面窗口；纯 CPU 软件渲染仍需窗口系统创建桌面窗口。
- 当前无公开的下载发布页，请从源码运行或按仓库脚本本地打包。

### 1. 从源码运行

```bash
# 无参数启动：进入离线首页，不自动加载任何网络
cargo run --locked -p desktop

# 直接打开仓库内外部样例
cargo run --locked -p desktop -- \
  --file samples/provider-mpls-wan.topo.json
```

无参数启动后，可打开任意合法 `.topo.json`、拖入文件、选择 6 张精选场景卡，或从资料库浏览全部 21 份样例。文件会按 Windows 分发目录、macOS `Contents/Resources/samples/`、当前工作区与仓库根 `samples/` 的顺序查找，也可用 `EASYTOPO_SAMPLES_DIR` 显式指定。

### 2. 试用离线解析插件

先构建与桌面端位于同一目标目录的 `plugin-runner`，再启动桌面端：

```bash
cargo build --locked -p plugin-runner
cargo run --locked -p desktop
```

1. 在首页打开“插件管理”，安装 `samples/plugins/campus-dual-table.etplugin`。
2. 导入 `samples/plugin-inputs/campus-dual-table/dual-table`（两张 CSV）或 `samples/plugin-inputs/campus-dual-table/merged/campus.dump`。
3. 查看解析进度、取消与诊断；成功输出会作为标准 v1.0 信息包重新校验并进入工作台。

插件格式、ABI、限额与隔离边界见 [`docs/解析插件指南.md`](docs/解析插件指南.md)。

### 3. 构建发布版与本地打包

```bash
cargo build --locked --release -p desktop -p plugin-runner
./target/release/desktop --file samples/campus-workbench.topo.json
```

| 平台 | 本地入口 | 产物与证据边界 |
| --- | --- | --- |
| macOS arm64 | `./scripts/package-macos.sh` | 生成 ad-hoc 签名的 `dist/EasyTopo.app` 与 `dist/EasyTopo.zip`，随包验证 21 份样例、签名与归档；传入 `--no-build` 可跳过构建。 |
| Windows x64 | `./scripts/package-windows.ps1` | 生成 `target/package/EasyTopo-*-windows-x64.zip`、展开目录与 `.sha256`；`.github/workflows/build-windows-desktop.yml` 定义构建与 `--help` 冒烟，但仓库未附带运行结果，完整交互仍需 Windows 机器验收。 |

### 4. 信息包与数据流

输入契约是 `schema_version: "1.0"` 的 UTF-8 无 BOM JSON。稳定 ID、端口、链路层、方向与可选 `supports` 是核心事实；`position` 可省略，缺失坐标由确定性布局补齐；命名空间 `cn.easytopo.datacom` 携带数通语义声明。完整字段见 [`docs/数通信息包指南.md`](docs/数通信息包指南.md)、[`Spec.md`](Spec.md) 与 [`contracts/information-package-1.0.schema.json`](contracts/information-package-1.0.schema.json)。

```text
.topo.json
  └─ 严格解码 + v1.0 结构/跨记录校验
      └─ 不可变快照 + 稠密索引 + 可选数通语义解析
          └─ 确定性布局（保留源坐标 / 补齐缺位）
              └─ 投影 + CPU 256×256 图块 + 空间拾取
                  └─ 工作台：视图 / 关系 / 假设事故
```

`samples/` 的 21 份样例包括 19 份业务场景与 2 份规模/性能包：园区与分支 8、广域与承载 6、无线与安全 3、数据中心 2、规模与性能 2。逐份计数与走查见 [`samples/README.md`](samples/README.md)。`fixtures/sample/` 仅保留为契约与加载测试夹具，不作为普通界面入口。

## 架构与项目地图

| 路径 | 职责 |
| --- | --- |
| `apps/desktop/` | Iced 软件窗口、离线首页、数通工作台、画布交互、布局管线、自动回放与截图。 |
| `apps/plugin-runner/` | 单次插件任务子进程：执行 Core Wasm，输出进度、诊断与暂存结果。 |
| `apps/topo-bench/` | D3/D10/D50 夹具生成、真实窗口冷暖回放、进程采样与报告聚合。 |
| `crates/topo-core/` | 严格解码、Schema/跨记录校验、诊断、快照、稠密索引与数通语义解析。 |
| `crates/topo-layout/` | 保留源锚点的通用确定性初排。 |
| `crates/topo-plugin/` | 插件清单/包校验、输入规范化、版本登记、Core Wasm 宿主与运行控制。 |
| `crates/topo-render/` | 场景、相机、投影、CPU 图块栅格化、LOD、聚合、缓存与空间拾取。 |
| `crates/topo-fixtures/` | D3/D10/D50 确定性生成、统计与 SHA-256 清单。 |
| `samples/`、`contracts/`、`fixtures/` | 21 份外部样例、Schema、契约夹具与非法反例。 |
| `artifacts/m0/`、`docs/` | 真实截图、冒烟与基准记录、M0 契约和实现说明。 |
| `site/`、`.github/workflows/deploy-pages.yml` | 无构建依赖的 GitHub Pages 静态站点与部署工作流。 |
| `scripts/` | macOS/Windows 打包、示例插件构建与 Windows 验证脚本。 |

## 验证与基准

```bash
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

桌面、核心、渲染与基准专项口径分别见 [`docs/M0_DESKTOP_NOTES.md`](docs/M0_DESKTOP_NOTES.md)、[`docs/M0_CORE_NOTES.md`](docs/M0_CORE_NOTES.md)、[`docs/M0_RENDER_NOTES.md`](docs/M0_RENDER_NOTES.md) 与 [`docs/M0_BENCH_NOTES.md`](docs/M0_BENCH_NOTES.md)。

性能回放入口：

```bash
cargo build --locked --release -p desktop
cargo run --locked --release -p topo-bench -- generate \
  --seed 42 --sets D3,D10,D50 --out /tmp/easytopo-fixtures
cargo run --locked --release -p topo-bench -- replay \
  --sets D3,D10 --runs 20 --modes cold,warm \
  --fixtures /tmp/easytopo-fixtures --out target/topo-bench
```

`presentation_proxy` 是应用侧提交代理，不是平台扫描输出。仓库既有报告用于特定主机与协议下的诊断；例如 [`optimized-4/report.md`](artifacts/m0/performance/optimized-4/report.md) 明确标记 `standard_protocol=false`（每场景 1 轮），不能当作 20 轮正式门槛结论。命令与 JSONL 契约见 [`docs/M0_BENCH_CONTRACT.md`](docs/M0_BENCH_CONTRACT.md)。

## 状态与限制

**当前 M0 已实现：** 标准信息包直导与校验、离线首页/21 份样例、五视图工作台（含图层/承载平面过滤）、关系与 1–8 跳假设事故分析、样本资料库四维筛选、节点与整组拖动、左/上对齐与水平/垂直等距、布局撤销/重做、坐标另存、离线 `.etplugin` 安装与子进程执行、CPU 图块画布，以及 macOS arm64 打包与 Windows x64 打包脚本/工作流配置。

**尚未实现或仅属设计目标：** `.etproj` SQLite 工程、排他写入、恢复与重导入差异合并；固定点约束、命名视图、迷你图与完整快照级编辑；插件签名信任分发、在线市场与操作系统级文件沙箱；实时采集、真实流量与已确认故障诊断；Linux 同等平台交付。

- **平台证据有限：** 真实截图与冒烟记录来自 macOS arm64；Windows 配置不等同于已附带的成功 CI 结果，完整交互仍待 Windows 验收。
- **性能口径有限：** 纯 CPU 全窗合成在部分缩放、拖动和高分辨率场景仍可能低于 60 FPS，提交侧代理不能证明平台扫描达标。
- **分析是结构化估算：** 组网类型可能以低置信度回退为混合；事故范围只计算结构邻接与显式跨层依赖。
- **隔离边界有限：** `plugin-runner` 通过独立子进程与受限 Core Wasm 宿主控制资源，但没有 chroot/namespace 等文件系统级沙箱，不应视未经验证的第三方插件为可信。

<a id="docs"></a>

## 文档索引

| 文档 | 内容 |
| --- | --- |
| [`Spec.md`](Spec.md) | 信息包、诊断、插件、工程存储、验收与性能协议。 |
| [`架构设计方案.md`](架构设计方案.md) / [`产品设计方案.md`](产品设计方案.md) | 技术架构、CPU 画布、插件隔离与产品交互方向。 |
| [`docs/M0_PLAN.md`](docs/M0_PLAN.md) | M0 边界、验收口径与明确不做的范围。 |
| [`docs/数通信息包指南.md`](docs/数通信息包指南.md) | v1.0 字段、语义扩展、样例入口与布局行为。 |
| [`docs/解析插件指南.md`](docs/解析插件指南.md) | `.etplugin` 格式、Core Wasm ABI、输入快照、限额与示例。 |
| [`samples/README.md`](samples/README.md) | 21 份样例的计数、分类与逐场景建议走查。 |
| [`docs/M0_DESKTOP_NOTES.md`](docs/M0_DESKTOP_NOTES.md) | 桌面线程模型、图块管线、交互、CLI 与限界。 |
| [`docs/M0_CORE_NOTES.md`](docs/M0_CORE_NOTES.md) / [`docs/M0_RENDER_NOTES.md`](docs/M0_RENDER_NOTES.md) | 核心 API、索引/布局规则，以及渲染、LOD、聚合、拾取与缓存。 |
| [`docs/M0_BENCH_NOTES.md`](docs/M0_BENCH_NOTES.md) / [`docs/M0_BENCH_CONTRACT.md`](docs/M0_BENCH_CONTRACT.md) | 基准命令、失败策略、回放协议与 JSONL 契约。 |
| [`docs/M0_UI_DIRECTION.md`](docs/M0_UI_DIRECTION.md) / [`docs/M0_ICED_API_NOTES.md`](docs/M0_ICED_API_NOTES.md) | 数通工作台信息架构与 Iced 0.14 软件窗口实录。 |

## 许可证与第三方声明

仓库当前**没有根级 `LICENSE` 文件**，因此不能视为已经授予开源使用许可；对外使用、修改或分发前需向项目维护者确认授权范围。

桌面内嵌的 Lucide Icons 1.96.0 子集（ISC；部分图标源自 Feather，MIT）、插件运行器依赖及 `vendor/iced_tiny_skia` 补丁许可分别在 [`apps/desktop/THIRD_PARTY_NOTICES.md`](apps/desktop/THIRD_PARTY_NOTICES.md) 与 [`vendor/iced_tiny_skia/LICENSE`](vendor/iced_tiny_skia/LICENSE) 中列出；正式分发前仍应审计完整 Cargo 依赖树。
