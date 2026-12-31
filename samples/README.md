# EasyTopo 信息包目录

本目录包含 21 份随桌面端交付的 EasyTopo 信息包 v1.0，其中 19 份为业务场景，
2 份为规模与性能信息包。全部文件采用 UTF-8 无 BOM JSON，按当前信息包规范校验，
不依赖程序内置数据。桌面端从可执行文件同级 `samples/`、macOS 应用包
`Contents/Resources/samples/` 或开发工作区 `samples/` 目录读取这些文件。

首页精选卡展示 6 个核心场景，完整资料库可按分类与规模筛选其余信息包。分类覆盖
园区与分支、数据中心、广域与承载、无线与安全、规模与性能；规模覆盖精简、标准、
大型与压力四档。

| 文件 | 大小 | 节点 / 端口 / 链路 | 分类 | 规模 | 方案 / 拓扑 | 建议走查 |
| --- | ---: | ---: | --- | --- | --- | --- |
| [access-chain.topo.json](access-chain.topo.json) | 4,990 B | 7 / 14 / 7 | 园区与分支 | 标准 | 园区网 / 链式 | 沿链式路径检查汇聚主备与末端接入保护 |
| [branch-security.topo.json](branch-security.topo.json) | 33,282 B | 11 / 37 / 34 | 无线与安全 | 标准 | 分支网 / 分层拓扑 | 核对双出口、HRP 主备、无线终端与事故传播边界 |
| [campus-10000.topo.json](campus-10000.topo.json) | 9,457,965 B | 10000 / 60000 / 30000 | 规模与性能 | 压力 | 园区网 / 分层拓扑 | 在 10,000 网元下检查导航、筛选与画布性能 |
| [campus-3000.topo.json](campus-3000.topo.json) | 2,837,639 B | 3000 / 18000 / 9000 | 规模与性能 | 大型 | 园区网 / 分层拓扑 | 在 3,000 网元下检查大型园区浏览与定位性能 |
| [campus-fabric.topo.json](campus-fabric.topo.json) | 9,592 B | 8 / 30 / 15 | 园区与分支 | 标准 | 园区 Fabric / Spine-Leaf | 追踪 Spine、Leaf、边界 Leaf 的 EVPN/VXLAN 承载 |
| [campus-workbench.topo.json](campus-workbench.topo.json) | 31,354 B | 14 / 46 / 23 | 园区与分支 | 标准 | 园区网 / 分层拓扑 | 从核心到接入观察跨层依赖、VRRP 与聚合故障范围 |
| [collapsed-core-campus.topo.json](collapsed-core-campus.topo.json) | 8,273 B | 8 / 26 / 13 | 园区与分支 | 标准 | 园区网 / 核心汇聚简化 | 查看简化核心同时承担汇聚职责时的双机与接入上行 |
| [core-access-composites.topo.json](core-access-composites.topo.json) | 34,789 B | 14 / 52 / 26 | 园区与分支 | 标准 | 园区网 / 分层拓扑 | 检查复合设备类型、核心网/接入网域与 3 条 OSPF L3 上行 |
| [dual-hub-campus.topo.json](dual-hub-campus.topo.json) | 9,908 B | 10 / 30 / 15 | 园区与分支 | 标准 | 园区网 / 双 Hub | 比较东西中心、M-LAG 汇聚与接入双归属 |
| [enterprise-mesh.topo.json](enterprise-mesh.topo.json) | 8,405 B | 8 / 30 / 15 | 广域与承载 | 标准 | 广域网 / 全网状 | 查看四台 P 的全网状邻接、PE/CE 双归属与 MPLS VPN |
| [evpn-datacenter.topo.json](evpn-datacenter.topo.json) | 24,284 B | 8 / 34 / 18 | 数据中心 | 标准 | EVPN/VXLAN / Clos | 查看双 Spine、业务 Leaf、边界 Leaf 与 M-LAG 双活 |
| [ip-bearer-dual-homing.topo.json](ip-bearer-dual-homing.topo.json) | 9,599 B | 8 / 35 / 18 | 广域与承载 | 标准 | IP 承载网 / 双归属 | 核对 IS-IS、LDP、RSVP-TE 与 BFD 的双归属路径 |
| [ip-bearer-mesh.topo.json](ip-bearer-mesh.topo.json) | 8,828 B | 8 / 32 / 16 | 广域与承载 | 标准 | IP 承载网 / 部分网状 | 在 ASBR、P、PE、RR 之间追踪 BGP、MPLS、LDP 与 BFD |
| [metro-ring.topo.json](metro-ring.topo.json) | 7,517 B | 8 / 24 / 13 | 广域与承载 | 标准 | 城域网 / 环网 | 沿 P 环网与 PE/CE 双归属查看环保护和 MPLS LSP |
| [minimal-campus.topo.json](minimal-campus.topo.json) | 1,860 B | 3 / 4 / 2 | 园区与分支 | 精简 | 园区网 / 分层拓扑 | 用三台网元快速体验层级、关系与影响追踪 |
| [mixed-enterprise.topo.json](mixed-enterprise.topo.json) | 10,192 B | 10 / 34 / 17 | 园区与分支 | 标准 | 园区网 / 混合拓扑 | 在园区层级、广域 Hub 与机房边界 Leaf 间核对混合承载 |
| [provider-mpls-wan.topo.json](provider-mpls-wan.topo.json) | 16,053 B | 6 / 24 / 12 | 广域与承载 | 标准 | MPLS L3VPN / 双归属 | 查看 P、PE、CE、VRF、Overlay 与控制平面 |
| [sd-wan-hub-spoke.topo.json](sd-wan-hub-spoke.topo.json) | 7,856 B | 7 / 28 / 14 | 广域与承载 | 标准 | SD-WAN / Hub-Spoke | 从双 Hub 与分支 AR 核对 IPsec Overlay 和主备出口 |
| [security-edge-ha.topo.json](security-edge-ha.topo.json) | 8,990 B | 8 / 30 / 15 | 无线与安全 | 标准 | 安全边界 / 双归属 | 从云出口到 HRP 防火墙、出口路由、站点 AR 与服务器走查 |
| [spine-leaf-datacenter.topo.json](spine-leaf-datacenter.topo.json) | 13,713 B | 6 / 22 / 11 | 数据中心 | 标准 | 数据中心 / Spine-Leaf | 观察 Spine-Leaf 并行链路、LACP 聚合与 Underlay 语义 |
| [wlan-campus.topo.json](wlan-campus.topo.json) | 7,592 B | 9 / 22 / 12 | 无线与安全 | 标准 | 无线局域网 / 分层拓扑 | 核对 WLAN 系统、AC、AP 与 CAPWAP 控制隧道 |

## 各信息包走查

### `campus-workbench.topo.json`

- **语义声明**：园区网、分层拓扑、园区网根域；路由器 2 台、交换机 12 台；
  角色为核心 2 台、汇聚 4 台、接入 8 台。
- **关系语义**：包含 VRRP 冗余组 `vrrp-campus-10`，链路覆盖 `overlay` 与
  `underlay` 平面，并保留劣化状态与跨层 `supports`。
- **建议走查**：先核对全网概览中的设备类型、角色和承载平面，再选择核心或接入
  网元，查看关系页中的直接关系、承载链与上下游影响范围。

### `branch-security.topo.json`

- **语义声明**：分支网、分层拓扑、分支网根域；包含 AR 2 台、防火墙 2 台、
  交换机 3 台、WLAN 系统 1 台（角色 AC）、AP 2 台与服务器 1 台，并显式声明
  广域出口、安全边界、园区核心、接入交换、终端与无线 5 个层级。
- **关系语义**：HRP 冗余组 `hrp-branch-fw` 区分主备状态，链路覆盖 `control` 与
  `underlay` 平面，CAPWAP 控制隧道指向管理和物理承载。
- **建议走查**：从“网元导航 → 双机”定位 HRP 主备防火墙，再切到“事故”验证
  双出口、双核心到无线终端的传播路径与影响边界。

### `evpn-datacenter.topo.json`

- **语义声明**：EVPN/VXLAN、Clos、数据中心根域；设备类型为 CE 数据中心交换机
  6 台、服务器 2 台；角色为 Spine 2 台、Leaf 2 台、边界 Leaf 2 台、服务器 2 台。
- **关系语义**：M-LAG 冗余组 `mlag-leaf-pair` 组成双活叶节点，链路覆盖
  `management`、`overlay` 与 `underlay` 平面。
- **建议走查**：在物理视图查看 Spine–Leaf 并行链路，切到逻辑业务或综合视图追踪
  `supports` 承载，并比较 M-LAG 双成员及其上游依赖。

### `provider-mpls-wan.topo.json`

- **语义声明**：MPLS L3VPN、双归属、广域网根域；路由器 6 台，角色为 P 2 台、
  PE 2 台、CE 2 台。
- **关系语义**：链路覆盖 `control`、`overlay` 与 `underlay` 平面，保留 PE/CE
  边界、VRF、MPLS LSP 与跨层业务承载声明。
- **建议走查**：先查看全网概览中的方案、根域、角色与三层承载平面，再选中 CE
  或 PE，沿关系页核对 Access、Underlay 与 Overlay 的依赖顺序。

### `spine-leaf-datacenter.topo.json`

- **语义声明**：数据中心、Spine-Leaf、数据中心根域；CE 数据中心交换机 6 台，
  角色为 Spine 2 台、Leaf 4 台。
- **关系语义**：链路以 `underlay` 平面为主，包含并行物理链路、LACP 聚合、
  L2/L3 关系与跨层 `supports` 声明。
- **建议走查**：在综合视图中选择任一 Leaf，使用关系页确认其至两台 Spine 的上行
  依赖，再打开“事故”查看故障影响沿并行链路的分布。

### `core-access-composites.topo.json`

- **语义声明**：园区网、分层拓扑、园区网根域；节点显式使用
  `core_network_router`、`access_network_switch` 与 `access_network_router`
  三种复合设备类型，规范化后形成路由器 4 台、交换机 10 台（其中
  `access_network_switch` 6 台、`s_switch` 4 台），并从复合类型推导出核心网与
  接入网域提示。
- **关系语义**：角色为核心 2 台、汇聚 4 台、接入 8 台；包含 VRRP 冗余组
  `vrrp-campus-10` 以及 `overlay`/`underlay` 平面。汇聚交换机 `ag-04` 与接入网
  路由器 `as-07`、`as-08` 同时具备 L2/L3 层，并提供 3 条 OSPF `underlay` 上行，
  其中 `as-07` 双归属 `ag-03`、`ag-04`，`as-08` 上联 `ag-04`。
- **建议走查**：查看全网概览中的设备类型、角色和根节点域；选择两台核心路由器
  或接入层路由器，切到 L3 视图核对 3 条 OSPF 上行，确认复合类型不会改变角色
  解析、关系追踪与影响分析结果。

### `metro-ring.topo.json`

- **语义声明**：城域网、环网、广域网根域；P 路由器 4 台、PE 2 台、CE 1 台、
  服务器 1 台。
- **关系语义**：四台 P 组成闭环，PE 与 CE 均采用双归属；链路覆盖 IS-IS、
  OSPF、BGP、MPLS LSP、LDP 与 BFD，并保留主备和 ECMP 保护。
- **建议走查**：在物理视图确认 P 环与 PE 双上行，再切到 L3 视图检查 MPLS LSP
  和 BFD 会话的 `supports` 承载链，选择一台 P 观察环上故障影响范围。

### `sd-wan-hub-spoke.topo.json`

- **语义声明**：SD-WAN、Hub-Spoke、广域网根域；双 Hub 路由器 2 台、分支 AR
  4 台、云出口 1 台，分支同时声明 `spoke`、`branch` 与 `cpe` 角色。
- **关系语义**：分支以两条 Underlay 上联连接双 Hub，并通过 4 条 IPsec Overlay
  隧道连接主 Hub；链路区分主用、备用和降级状态。
- **建议走查**：在逻辑业务视图查看 4 条 IPsec 隧道及其 Underlay 依赖，选择降级
  分支 AR，核对主备 Hub 路径和共享业务影响。

### `dual-hub-campus.topo.json`

- **语义声明**：园区网、双 Hub、园区网根域；Hub/核心路由器 2 台、汇聚交换机
  4 台、接入交换机 4 台。
- **关系语义**：东西中心通过 OSPF 互联，各中心汇聚采用 M-LAG Peer-Link，
  接入交换机双归属两台汇聚，网关采用 VRRP 主备。
- **建议走查**：比较东西中心的双机、汇聚 Peer-Link 与接入双归属，再选择单台
  汇聚或接入，确认故障是否只影响所在中心。

### `ip-bearer-mesh.topo.json`

- **语义声明**：IP 承载网、部分网状、骨干网根域；ASBR 2 台、P 3 台、PE 2 台、
  RR 1 台。
- **关系语义**：骨干与 ASBR 形成部分网状邻接，PE 采用主备双归属，RR 双上联
  P；协议覆盖 BGP、IS-IS、OSPF、MPLS、LDP 与 BFD。
- **建议走查**：先查看 P 与 ASBR 的部分网状邻接，再切到控制面核对 MP-BGP、
  RR 与 BFD 会话，最后沿 PE 的 MPLS LSP 检查承载依赖。

### `access-chain.topo.json`

- **语义声明**：园区网、链式、园区网根域；云出口 1 台、线路网关 AR 1 台、
  汇聚交换机 2 台、通用交换机 2 台、服务器 1 台。
- **关系语义**：链路从云出口依次经过网关、汇聚、接入到达服务器；两台汇聚之间
  提供主备并行保护，末端链路保留降级状态与 VLAN 200 声明。
- **建议走查**：在物理视图确认整条链式路径，选择中段汇聚或降级接入交换机，
  检查主备并行链路是否能切断故障向云端传播。

### `wlan-campus.topo.json`

- **语义声明**：无线局域网、分层拓扑、无线网根域；WLAN 系统 1 台、AC 1 台、
  AP 4 台、交换机 2 台、服务器 1 台。
- **关系语义**：AP 通过有线回传接入交换机，并通过 4 条 L3 CAPWAP 控制隧道
  分别归属 WLAN 系统或 AC；控制隧道通过 `supports` 指向管理链路和物理回传。
- **建议走查**：在逻辑业务视图比较 WLAN 系统与 AC 的 AP 归属，选择降级 AP
  或 CAPWAP 隧道，确认其管理、物理回传和无线业务影响边界。

### `collapsed-core-campus.topo.json`

- **语义声明**：园区网、核心汇聚简化、园区网根域；出口网关 AR 1 台、简化核心
  2 台、接入交换机 4 台、服务器 1 台。
- **关系语义**：简化核心同时承担网关与汇聚职责，包含 VRRP 主备、M-LAG 双活、
  Peer-Link、网关双上行以及接入和服务器双归属。
- **建议走查**：查看全网概览中的简化核心角色，再分别选择网关、核心与接入，
  核对 VRRP 和 M-LAG 两个冗余语境及其影响范围。

### `security-edge-ha.topo.json`

- **语义声明**：安全边界、双归属、广域网根域；防火墙 2 台、出口路由器 2 台、
  站点 AR 2 台、云出口 1 台、服务器 1 台。
- **关系语义**：防火墙组成 HRP 主备并分别双归属出口路由与站点 AR；两条 IPsec
  Overlay 隧道连接站点与云出口，服务器双归属两台防火墙。
- **建议走查**：先定位 HRP 主备防火墙，再查看两条 IPsec 隧道的物理承载，选择
  主防火墙确认站点、云出口与服务器之间的双归属边界。

### `campus-fabric.topo.json`

- **语义声明**：园区 Fabric、Spine-Leaf、园区网根域；Spine 2 台、业务 Leaf
  2 台、边界 Leaf 2 台、服务器 2 台。
- **关系语义**：业务 Leaf 采用 M-LAG 双活并双归属 Spine，服务器双归属业务
  Leaf；两条 EVPN/VXLAN Overlay 分别携带 VNI 10110 与 10120。
- **建议走查**：在综合视图确认 Spine 到业务 Leaf、边界 Leaf 的 Underlay，
  再切到逻辑业务视图追踪两条 VXLAN Overlay 的 `supports` 与服务器双归属。

### `ip-bearer-dual-homing.topo.json`

- **语义声明**：IP 承载网、双归属、骨干网根域；ASBR 2 台、P 2 台、PE 2 台、
  CE 2 台。
- **关系语义**：ASBR、P、PE 与 CE 逐层双归属，协议覆盖 IS-IS、OSPF、BGP、
  MPLS、LDP、RSVP-TE 与 BFD。
- **建议走查**：从 ASBR 逐层查看双归属链路，再切到 L3 与控制面核对 IS-IS、
  LDP、RSVP-TE 和 BFD，比较主备 LSP 的保护方式。

### `minimal-campus.topo.json`

- **语义声明**：园区网、分层拓扑、园区网根域；核心路由器 1 台、通用接入交换机
  1 台、服务器 1 台。
- **关系语义**：核心路由器承担简化核心与网关角色，通过 OSPF Underlay 连接
  接入交换机，接入交换机再连接服务器。
- **建议走查**：用于快速确认全网概览、节点详情、关系追踪和事故传播在最小可读
  场景中的表现。

### `mixed-enterprise.topo.json`

- **语义声明**：园区网、混合拓扑、园区网根域；广域 Hub 1 台、园区核心 2 台、
  汇聚 2 台、接入 2 台、机房边界 Leaf 2 台、服务器 1 台。
- **关系语义**：广域 Hub 同时连接园区双核心与机房双边界 Leaf；园区采用双核心
  和双汇聚，机房采用 MLAG Peer-Link 与跨中心 VPN Overlay。
- **建议走查**：在综合视图比较园区分层、广域双归属与机房 Fabric 三种结构，
  再沿机房 VPN Overlay 核对跨域承载与服务器双归属。

### `enterprise-mesh.topo.json`

- **语义声明**：广域网、全网状、广域网根域；P 路由器 4 台、PE 2 台、CE 2 台。
- **关系语义**：四台 P 两两互联形成全网状 IS-IS Underlay，PE 双归属 P，CE
  双归属 PE；MPLS VPN Overlay 通过 `supports` 指向多段骨干与接入链路。
- **建议走查**：在物理视图确认 P 的全网状邻接，再选择降级 P 观察其他 P 与
  PE 是否仍保持可达，最后切到 Overlay 核对 MPLS VPN 承载链。

### `campus-3000.topo.json`

- **语义声明**：大型园区规模包，网络标识为 `campus-3000`，包含 3,000 台网元、
  18,000 个端口、9,000 条链路和 180 个组。
- **来源与元数据**：由 `fixtures/bench/D3.topo.json` 的确定性 3,000 网元生成源
  复制而来，更新展示名、网络标识与 `cn.easytopo.scale` 元数据；规模档位为
  `large`。
- **建议走查**：用于检查大型园区的加载、导航、筛选、定位和画布缩放性能。

### `campus-10000.topo.json`

- **语义声明**：压力园区规模包，网络标识为 `campus-10000`，包含 10,000 台网元、
  60,000 个端口、30,000 条链路和 600 个组。
- **来源与元数据**：由 `fixtures/bench/D10.topo.json` 的确定性 10,000 网元生成源
  复制而来，更新展示名、网络标识与 `cn.easytopo.scale` 元数据；规模档位为
  `stress`。
- **建议走查**：用于检查压力规模下的加载、导航、筛选、定位和画布性能，不建议
  与常规场景走查同时执行。

## 运行时位置

桌面端按以下顺序查找外部信息包：

1. Windows 分发目录中与 `EasyTopo.exe` 同级的 `samples/`。
2. macOS `EasyTopo.app/Contents/Resources/samples/`。
3. 当前工作目录及其上游目录中的 `samples/`。
4. 开发构建下仓库根的 `samples/`。

也可以通过环境变量 `EASYTOPO_SAMPLES_DIR` 显式指定目录。若场景文件缺失，界面会
显示加载错误，不会回退到程序内置网络。
