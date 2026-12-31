# EasyTopo

**离线数通拓扑理解、关系追踪与故障影响分析工作台**

> **项目状态：M0 / 原型。** EasyTopo 目前聚焦标准信息包校验、CPU 软件画布、
> 数通工作台原型与离线解析插件；SQLite 工程文件与快照更新合并仍属于设计目标。

EasyTopo 是一款基于 Rust 的离线桌面工具。它直接读取 `.topo.json` 信息包，完成
严格校验、确定性布局与软件渲染，并在同一工作台中提供分层视图、组网识别、
数通语义声明校验、搜索、上下游关系与假设故障范围分析。界面、文字、拓扑和拾取
均走纯 CPU 软件路径，不依赖 GPU 后端。

## 界面预览

以下图片均为仓库内已跟踪的真实桌面输出，不是概念稿或示意图。截图来自
macOS 2× 显示环境，保留仓库内原始桌面截图的窗口分辨率。

<p align="center">
  <img src="artifacts/m0/ui-datacom-v2/main/normal.png" alt="北区园区网分层综合视图" width="100%">
</p>
<p align="center">
  <strong>北区园区网 · 综合视图</strong> — 分层园区拓扑、L2/L3 与 VRRP 语义、
  异常列表及声明校验集中在同一工作台。
</p>

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="artifacts/m0/ui-datacom-v2/spine-leaf/normal.png" alt="Spine–Leaf 数据中心拓扑" width="100%">
      <br>
      <strong>Spine–Leaf 数据中心拓扑</strong><br>
      识别为 Spine-Leaf，展示脊层与叶层分组、并行链路、异常状态和声明校验。
    </td>
    <td width="50%" valign="top">
      <img src="artifacts/m0/ui-datacom-v2/branch-ha/normal.png" alt="双出口安全分支分层拓扑" width="100%">
      <br>
      <strong>双出口安全分支分层拓扑</strong><br>
      呈现双出口 AR、HRP 主备防火墙、双核心、接入交换与无线终端的跨层关系。
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center" valign="top">
      <img src="artifacts/m0/ui-datacom-v2/provider-wan/normal.png" alt="MPLS L3VPN 双归属拓扑" width="100%">
      <br>
      <strong>MPLS L3VPN 双归属拓扑</strong><br>
      展示双核心 P、双边缘 PE、双站点 CE 及 MPLS L3VPN 业务承载关系。
    </td>
  </tr>
</table>

## 项目概览

EasyTopo 的标准数据流为：

```text
.topo.json
  └─ 严格 JSON 解码与 v1.0 结构/跨记录校验
      └─ 归一化快照、稠密索引与可选数通语义解析
          └─ 确定性布局与场景构建
              └─ 投影、CPU 图块栅格化、拾取与工作台分析
```

目标不是把设备配置或采集数据直接做成图片，而是保留稳定 ID、端口、链路图层、
方向、状态和显式 `supports` 承载关系，让工程师能够在静态事实之上查看层级、
依赖和结构化影响范围。网络类型识别、关系与事故结果是对结构证据的解释，不代表
实时流量、现网故障或已确认切换。

## 当前已实现能力

| 能力域 | 当前 M0 实现 |
| --- | --- |
| 信息包与校验 | 严格解码 UTF-8 `.topo.json`，拒绝重复键、BOM、非法数字与未知字段；执行 Schema、引用、层级、图层、端点、组环、支撑关系和资源上限校验；输出带路径/行列和稳定错误码的诊断。 |
| 数据模型与布局 | 生成不可变快照、稠密索引和 CSR 邻接；保留源坐标并自动补齐缺失位置；提供自动、分层、环形、原始坐标四种布局及布局级撤销/重做。 |
| 数通工作台 | 提供综合、物理、L2、L3、逻辑业务五种视图；支持分组树、端口/链路/分组检查器、搜索与跨层定位、上下游及 `supports` 关系、1–4 跳假设事故范围估算（跨层依赖另计深度）。 |
| 数通语义 | 识别分层园区、Spine-Leaf、环网、Hub-Spoke、Mesh、链型与混合拓扑，并给出置信度和依据；解析可选 `cn.easytopo.datacom` 声明，汇总设备类型、角色、层级、冗余组、平面与声明问题。 |
| 画布交互 | 支持缩放、平移、适应全图/选区、单击与框选、Shift 追加、⌘/Ctrl 切换、全选可见网元、节点/整组拖动、实时动态覆盖层和分档简化。 |
| 保存与打开 | 可从离线首页场景卡、文件选择器或拖放打开信息包；加载后侧栏显示当前信息包与打开/另存操作。“另存布局”将当前坐标写入选定 `.topo.json` 布局副本，保留端口、链路、分组及扩展元数据并原子落盘。 |
| 离线解析插件 | 支持安装、启用/禁用、多版本切换与回退 `.etplugin`；规范化文件、目录和 ZIP 采集输入，按清单匹配或手动选择插件；在独立子进程中运行 Core Wasm 解析器，显示进度、取消与诊断，并将输出再次经过标准信息包严格校验后进入工作台。 |
| CPU 渲染 | 使用 Iced 0.14 与 `tiny-skia`/软件后端；4 个 CPU 图块 worker、256 × 256 图块、LRU 缓存、内容键去重、空间拾取、并行边合并和远景空间聚合。 |
| 基准工具 | 确定生成 D3/D10/D50 夹具；驱动真实桌面窗口运行 pan、zoom、node_drag、group_drag 冷暖回放，输出 JSONL、原始数据、过程采样和 Markdown/JSON 报告。 |

## 快速开始

### 环境要求

- Rust 1.88 或更高版本，以及可用的 Cargo 工具链。
- 可用的图形桌面；纯 CPU 软件渲染仍需要窗口系统来创建桌面窗口。
- 现有真实界面截图与 macOS 打包脚本面向 macOS arm64。仓库另有 Windows
  x64 打包脚本与工作流配置，但不据此推断其他平台的完整运行验证结论。

### 从源码运行

```bash
# 无参数启动：显示离线首页，不自动加载任何网络
cargo run --locked -p desktop

# 直接打开仓库内外部试用信息包
cargo run --locked -p desktop -- \
  --file samples/provider-mpls-wan.topo.json
```

无参数启动时，首页不会显示拓扑工具栏、左右面板或缩放状态；可点击“打开信息包”、
选择 6 张精选场景卡、从资料库浏览全部 21 份试用信息包，或将 `.topo.json` 拖入
窗口。场景卡与资料库条目打开的是仓库根目录 `samples/` 下的真实外部文件，
不把信息包字节嵌入可执行文件。目录内容与逐场景走查见
[`samples/README.md`](samples/README.md)。`fixtures/sample/` 继续作为契约与内置
加载测试夹具保留，但不再作为普通界面入口。

`samples/` 覆盖分层园区、双出口安全分支、EVPN/Clos 机房、MPLS L3VPN 承载网、
Spine-Leaf 机房，以及显式使用核心网路由器、接入网交换机与路由器复合类型的场景。
也可以在界面中通过“打开信息包”选择任意合法的 `.topo.json`。

离线解析插件入口位于首页“插件管理”和工作台顶栏。可先安装随包示例
`samples/plugins/campus-dual-table.etplugin`，再导入
`samples/plugin-inputs/campus-dual-table/dual-table` 或
`samples/plugin-inputs/campus-dual-table/merged/campus.dump`，查看解析进度、诊断与
生成的拓扑结果。插件包格式、ABI、限额、示例构建和当前隔离边界见
[`docs/解析插件指南.md`](docs/解析插件指南.md)。从源码直接运行插件解析时，需先执行
`cargo build --locked -p plugin-runner`，使运行器与桌面程序位于同一目录；发布包会
随附运行器。

发布构建：

```bash
cargo build --locked --release -p desktop -p plugin-runner
./target/release/desktop --file samples/campus-workbench.topo.json
```

### 桌面打包

| 平台 | 使用方式 | 产物 |
| --- | --- | --- |
| macOS arm64 | `./scripts/package-macos.sh` | 经 ad-hoc 签名的 `dist/EasyTopo.app` 与 `dist/EasyTopo.zip`；脚本把 `samples/` 放入 `Contents/Resources/samples/`，验证样本清单、签名和归档解压结果。传入 `--no-build` 可跳过离线构建。 |
| Windows x64 | 在 Windows PowerShell 中运行 `./scripts/package-windows.ps1` | `target/package/EasyTopo-0.1.0-windows-x64.zip`、展开目录与 `.sha256` 校验文件。脚本使用 `x86_64-pc-windows-msvc` 与静态 CRT，在压缩前验证及暂存 `samples/`，并在写入校验文件前重新打开归档核对可执行文件、许可证与 21 份样本。 |

`.github/workflows/build-windows-desktop.yml` 在 push 或手动触发时调用 Windows
打包脚本、检查暂存 `samples/README.md` 与 21 份 `.topo.json`、运行打包后可执行
文件的 `--help` 检查，并分别上传 `target/package/EasyTopo-Windows-x64/` 展开目录
以及 `EasyTopo-*-windows-x64.zip`/`.sha256` 归档工件。工作流配置不等同于已经
成功运行的 CI 证据；当前仓库未附带其运行结果。

## 输入格式

EasyTopo 当前读取的信息包格式为 `schema_version: "1.0"`。完整契约见
[`Spec.md`](Spec.md) 与
[`contracts/information-package-1.0.schema.json`](contracts/information-package-1.0.schema.json)。

一个可打开的信息包片段如下；根级 `groups`、实体的 `tier`/`status`/`position`、
链路 `name` 及各类 `extensions` 等可选字段按契约可省略，根与实体的必填字段见
Schema。ID 在同一实体类型内必须稳定且唯一。

```json
{
  "schema_version": "1.0",
  "network_id": "campus-export",
  "name": "园区接入导出",
  "groups": [
    {"id": "core", "name": "核心区"}
  ],
  "nodes": [
    {"id": "sw-01", "name": "SW-01", "tier": "core", "layers": ["physical"], "group_id": "core"},
    {"id": "sw-02", "name": "SW-02", "tier": "access", "layers": ["physical"], "group_id": "core"}
  ],
  "ports": [
    {"id": "sw-01:p1", "node_id": "sw-01", "name": "GE0/0/1"},
    {"id": "sw-02:p1", "node_id": "sw-02", "name": "GE0/0/1"}
  ],
  "links": [
    {
      "id": "uplink-1",
      "name": "上联",
      "layer": "physical",
      "source_port": "sw-01:p1",
      "target_port": "sw-02:p1",
      "direction": "both"
    }
  ]
}
```

关键约束：

- 节点声明其所属图层；链路连接两个端口且只能属于 `physical`、`l2` 或 `l3`
  之一，端点设备必须包含该层。
- `direction` 为 `forward` 或 `both`；`supports` 用于声明逻辑链路依赖的下层
  链路，必须遵循层间支撑方向且不伪造隐含关系。
- 设备坐标可选。给定坐标会保留，缺失坐标由确定性布局补齐；重合坐标和孤点以
  告警呈现。
- 任意对象可通过 `extensions` 保存厂商数据。内置数通语义使用命名空间
  `cn.easytopo.datacom`，可在根扩展声明 `solution`、`topology`、`domain` 与
  `levels`，并在节点、端口、链路中声明设备类型、角色、层级、冗余组、平面和
  保护属性。完整实例见
  [`samples/branch-security.topo.json`](samples/branch-security.topo.json)。
- [`fixtures/invalid/`](fixtures/invalid/) 保存稳定反例，供契约测试和诊断展示。

## 工作区地图

| 路径 | 职责 |
| --- | --- |
| `apps/desktop/` | Iced 软件窗口、工作台、画布、输入交互、布局管线、数通分析、自动回放与截图。 |
| `apps/plugin-runner/` | 单次插件解析子进程入口，执行 Core Wasm 并输出进度、诊断与暂存结果。 |
| `apps/topo-bench/` | 基准夹具生成、桌面冷暖回放编排、进程采样、严格 JSONL 校验与报告聚合。 |
| `crates/topo-core/` | 严格解码、结构/语义校验、诊断、快照、稠密索引与 `cn.easytopo.datacom` 解析。 |
| `crates/topo-layout/` | 保留源锚点的通用确定性初排。 |
| `crates/topo-plugin/` | 插件清单与包校验、输入规范化、版本登记、Core Wasm 宿主函数与运行控制。 |
| `crates/topo-render/` | 场景、相机、投影、CPU 图块栅格化、LOD、聚合、缓存失效与空间拾取。 |
| `crates/topo-fixtures/` | D3/D10/D50 确定性夹具生成、统计与 SHA-256 清单。 |
| `contracts/`、`fixtures/` | 信息包 Schema、合法样本、非法反例和 D3/D10 基准夹具。 |
| `samples/` | 随桌面分发包交付的 21 份试用信息包、说明与逐场景建议走查。 |
| `artifacts/m0/` | 真实 UI 截图、桌面冒烟记录、渲染一致性产物与性能报告。 |
| `docs/`、根目录设计文档 | M0 契约、实现说明、产品/架构/开发规格。 |
| `scripts/`、`.github/workflows/` | macOS/Windows 打包脚本与 Windows x64 构建工作流。 |
| `dist/`、`vendor/` | 已跟踪的 macOS 打包快照与 Iced 软件后端补丁副本。 |

## 验证与基准

### 验证命令

以下为常用验证入口；请以本地实际运行结果为准：

```bash
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

桌面与核心专项验证、诊断路径和平台记录分别见
[`docs/M0_DESKTOP_NOTES.md`](docs/M0_DESKTOP_NOTES.md)、
[`docs/M0_CORE_NOTES.md`](docs/M0_CORE_NOTES.md) 与
[`docs/M0_RENDER_NOTES.md`](docs/M0_RENDER_NOTES.md)。

### 性能基准

```bash
cargo build --locked --release -p desktop

cargo run --locked --release -p topo-bench -- generate \
  --seed 42 --sets D3,D10,D50 --out /tmp/easytopo-fixtures

cargo run --locked --release -p topo-bench -- replay \
  --sets D3,D10 --runs 20 --modes cold,warm \
  --fixtures /tmp/easytopo-fixtures --out target/topo-bench
```

回放的 `presentation_proxy` 固定为
`iced_frame_observed_after_draw_and_present_call; not platform scanout`，即
Iced 软件绘制与 `present` 调用返回后的应用侧提交代理，不是平台扫描输出，也不能
替代无 GPU 参考机上的完整呈现验收。参数、超时与报告口径见
[`docs/M0_BENCH_NOTES.md`](docs/M0_BENCH_NOTES.md) 和
[`docs/M0_BENCH_CONTRACT.md`](docs/M0_BENCH_CONTRACT.md)。

仓库中的既有报告属于特定主机与运行协议下的实验快照，例如：

- [`artifacts/m0/performance/optimized-4/report.md`](artifacts/m0/performance/optimized-4/report.md)
- [`artifacts/m0/performance/baseline-software/report.md`](artifacts/m0/performance/baseline-software/report.md)
- [`artifacts/m0/desktop_smoke/sample-tracks.jsonl`](artifacts/m0/desktop_smoke/sample-tracks.jsonl)

其中现有 `optimized-4` 报告明确标记 `standard_protocol=false`（每场景仅 1 轮，
未满足标准协议要求的 20 轮；轨迹为 15 秒），不应解读为默认 20 轮、15 秒轨迹的
正式发布门槛结论。

## 实现状态与边界

### M0 已实现与设计要求

| 当前 M0 版本 | Spec / 产品设计中的后续能力 |
| --- | --- |
| 直接打开、校验 `.topo.json`；安装并运行离线 `.etplugin` Core Wasm 解析插件；保存坐标至选定的布局副本。 | 插件市场、签名/信任分发与操作系统级沙箱；`.etproj` SQLite 工程、排他写入、恢复与重导入差异合并。 |
| 布局调整级撤销/重做；节点与整组拖动；条件性结构关系与假设影响范围。 | 完整工程编辑闭环，包括改组/固定点/对齐、完整快照更新与撤销、过滤、命名视图、迷你图及更完整的跨层追溯交互。 |
| 基于图结构、声明证据和既有启发式规则的解释与风险提示。 | 真实流量、转发状态、现网故障或已确认切换结论不在当前实现范围内。 |
| 单一快照的离线工作台。 | 实时采集、远程协作、配置下发、在线插件市场等长期方向。 |

### 已知限制

- **性能口径有限。** 既有的大图结果用于开发诊断；纯 CPU 全窗软件合成在部分
  缩放、拖动和高分辨率场景仍可能低于 60 FPS，且当前提交代理不能证明平台扫描
  达标。
- **平台证据有限。** 当前真实截图、冒烟记录与 macOS 打包脚本针对 macOS arm64；
  Windows x64 打包与 `--help` 冒烟由 GitHub Actions 在 push 时构建并验证，完整
  交互验收仍需 Windows 机器；Linux 等其他平台尚无同等打包证据。
- **持久化范围有限。** 当前可以另存包含坐标的 `.topo.json`，但不能打开或保存
  `.etproj`，也没有工程恢复、多视图或更新合并。
- **插件运行边界有限。** 当前通过独立子进程与受限 Core Wasm 宿主执行解析器；
  Windows 上使用 Job Object 约束子进程生命周期，但尚无文件系统级隔离（例如
  chroot/namespace）、签名信任分发与在线插件市场；详细边界见插件指南。
- **分析是结构化估算。** 组网类型可能给出“低”置信度并回退为混合；事故范围只
  计算结构邻接和显式跨层依赖，不能替代真实故障诊断。

## 文档索引

| 文档 | 内容 |
| --- | --- |
| [`Spec.md`](Spec.md) | 信息包、诊断、插件、工程存储、验收与性能协议的开发规格。 |
| [`架构设计方案.md`](架构设计方案.md) | 技术选型、数据流、CPU 画布、插件隔离与工程存储设计。 |
| [`产品设计方案.md`](产品设计方案.md) | 用户场景、工作台布局、交互与更新恢复体验。 |
| [`docs/M0_PLAN.md`](docs/M0_PLAN.md) | M0 实施边界、验收口径与明确不做的范围。 |
| [`docs/M0_DESKTOP_NOTES.md`](docs/M0_DESKTOP_NOTES.md) | 桌面线程模型、图块管线、交互、CLI 与限界。 |
| [`docs/M0_CORE_NOTES.md`](docs/M0_CORE_NOTES.md) | 核心 API、快照/索引、布局与夹具生成规则。 |
| [`docs/M0_RENDER_NOTES.md`](docs/M0_RENDER_NOTES.md) | 渲染 API、LOD、聚合、拾取、缓存和离屏计时。 |
| [`docs/M0_BENCH_NOTES.md`](docs/M0_BENCH_NOTES.md) | 基准命令、回放协议、失败策略与验证记录。 |
| [`docs/M0_BENCH_CONTRACT.md`](docs/M0_BENCH_CONTRACT.md) | 桌面命令行与 `m0-bench-1` JSONL 契约。 |
| [`docs/解析插件指南.md`](docs/解析插件指南.md) | 插件包格式、Core Wasm ABI、输入规范化、运行限额、版本登记与示例构建。 |
| [`docs/M0_UI_DIRECTION.md`](docs/M0_UI_DIRECTION.md) | 数通工作台的 UI 与能力方向。 |
| [`docs/M0_ICED_API_NOTES.md`](docs/M0_ICED_API_NOTES.md) | Iced 0.14 软件窗口接口与启动实测验。 |
| [`apps/desktop/THIRD_PARTY_NOTICES.md`](apps/desktop/THIRD_PARTY_NOTICES.md) | 桌面内嵌图标与字体子集的第三方许可。 |

## 许可证与第三方声明

仓库当前未包含项目根级 `LICENSE` 文件，因此不能据此视为已经授予开源使用许可；
对外使用、修改或分发前需要向项目维护者确认授权范围。

桌面应用嵌入的 Lucide Icons 1.96.0 子集（ISC，部分图标派生自 Feather，MIT）在
[`apps/desktop/THIRD_PARTY_NOTICES.md`](apps/desktop/THIRD_PARTY_NOTICES.md) 中
附有许可原文；Iced 软件后端补丁的许可见
[`vendor/iced_tiny_skia/LICENSE`](vendor/iced_tiny_skia/LICENSE)。打包脚本会随包
复制上述声明文件。其他 Cargo 传递依赖的许可仍应在正式分发前单独审计。
