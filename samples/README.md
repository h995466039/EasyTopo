# EasyTopo 试用信息包

本目录包含 6 份独立的 EasyTopo 信息包 v1.0，均由 `topo-core` 严格校验，
使用 UTF-8 无 BOM JSON，且不依赖程序内置数据。桌面端从可执行文件同级
`samples/`、macOS 应用包 `Contents/Resources/samples/` 或开发工作区
`samples/` 目录读取这些文件。

| 文件 | 大小 | 节点 / 端口 / 链路 | 声明摘要 |
| --- | ---: | ---: | --- |
| [campus-workbench.topo.json](campus-workbench.topo.json) | 31,354 B | 14 / 46 / 23 | 园区网 · 分层拓扑 · 根域园区网 |
| [branch-security.topo.json](branch-security.topo.json) | 33,966 B | 11 / 39 / 34 | 分支网 · 分层拓扑 · 根域分支网 |
| [evpn-datacenter.topo.json](evpn-datacenter.topo.json) | 24,284 B | 8 / 34 / 18 | EVPN/VXLAN · Clos · 根域数据中心 |
| [provider-mpls-wan.topo.json](provider-mpls-wan.topo.json) | 16,053 B | 6 / 24 / 12 | MPLS L3VPN · 双归属 · 根域广域网 |
| [spine-leaf-datacenter.topo.json](spine-leaf-datacenter.topo.json) | 13,713 B | 6 / 22 / 11 | 数据中心 · Spine-Leaf · 根域数据中心 |
| [core-access-composites.topo.json](core-access-composites.topo.json) | 34,789 B | 14 / 52 / 26 | 园区网 · 分层拓扑 · 核心网/接入网复合设备类型 |

## 各文件说明与建议走查

### `campus-workbench.topo.json`

- **语义声明**：方案为园区网，拓扑为分层拓扑，根域为园区网；设备类型为路由器
  2 台、交换机 12 台；角色为核心 2 台、汇聚 4 台、接入 8 台。
- **关系语义**：包含 VRRP 冗余组 `vrrp-campus-10`，链路声明覆盖
  `overlay` 与 `underlay` 承载平面，并保留劣化状态和跨层 `supports`。
- **建议走查**：先在全网概览核对设备类型、角色和承载平面，再选择核心或接入
  网元，查看“关系”中的直接关系、承载链与上下游影响范围。

### `branch-security.topo.json`

- **语义声明**：方案为分支网，拓扑为分层拓扑，根域为分支网；包含 AR 2 台、
  防火墙 2 台、交换机 3 台、WLAN 系统 1 台（角色 AC）、AP 2 台与服务器 1 台；
  显式声明广域出口、安全边界、园区核心、接入交换、终端与无线 5 个层级。
- **关系语义**：HRP 冗余组 `hrp-branch-fw` 区分主备状态，链路覆盖
  `control` 与 `underlay` 平面，并包含跨层业务承载。
- **建议走查**：从“网元导航 → 双机”定位 HRP 主备防火墙，再切到“事故”验证
  双出口、双核心到无线终端的传播路径与影响边界。

### `evpn-datacenter.topo.json`

- **语义声明**：方案为 EVPN/VXLAN，拓扑为 Clos，根域为数据中心；设备类型为
  CE 数据中心交换机 6 台、服务器 2 台；角色为 Spine 2 台、Leaf 2 台、
  边界 Leaf 2 台、服务器 2 台。
- **关系语义**：M-LAG 冗余组 `mlag-leaf-pair` 组成双活叶节点，链路覆盖
  `management`、`overlay` 与 `underlay` 平面。
- **建议走查**：在物理视图中查看 Spine–Leaf 并行链路，切到逻辑业务或综合视图
  后追踪 `supports` 承载，并比较 M-LAG 双成员及其上游依赖。

### `provider-mpls-wan.topo.json`

- **语义声明**：方案为 MPLS L3VPN，拓扑为双归属，根域为广域网；设备类型为
  路由器 6 台，角色为 P 2 台、PE 2 台、CE 2 台。
- **关系语义**：链路覆盖 `control`、`overlay` 与 `underlay` 平面，保留
  PE/CE 边界、VRF 与跨层业务承载声明。
- **建议走查**：先查看全网概览中的方案、根域、角色与三层承载平面，再选中
  CE 或 PE，沿关系页核对 Access、Underlay 与 Overlay 的依赖顺序。

### `spine-leaf-datacenter.topo.json`

- **语义声明**：方案为数据中心，拓扑为 Spine-Leaf，根域为数据中心；设备类型
  为 CE 数据中心交换机 6 台，角色为 Spine 2 台、Leaf 4 台。
- **关系语义**：链路以 `underlay` 平面为主，包含并行物理链路、L2/L3 关系与
  跨层 `supports` 声明。
- **建议走查**：在综合视图中选择任一 Leaf，使用“关系”确认其至两台 Spine
  的上行依赖，再打开“事故”查看故障影响沿并行链路的分布。

### `core-access-composites.topo.json`

- **语义声明**：方案为园区网，拓扑为分层拓扑，根域为园区网；节点显式使用
  `core_network_router`、`access_network_switch` 与
  `access_network_router` 三种复合设备类型，规范化后形成路由器 4 台、
  交换机 10 台（其中 `access_network_switch` 6 台、`s_switch` 4 台），
  并从复合类型推导出核心网与接入网域提示。
- **关系语义**：角色为核心 2 台、汇聚 4 台、接入 8 台；包含 VRRP 冗余组
  `vrrp-campus-10` 以及 `overlay`/`underlay` 平面。汇聚交换机 `ag-04` 与接入网
  路由器 `as-07`、`as-08` 同时具备 L2/L3 层，并提供 3 条 OSPF `underlay` 上行链路，
  其中 `as-07` 双归属 `ag-03`、`ag-04`，`as-08` 上联 `ag-04`。
- **建议走查**：查看全网概览中的设备类型、角色和根节点域；选择两台核心路由器
  或接入层路由器，切到 L3 视图核对 3 条 OSPF 上行链路，确认复合类型不会改变角色
  解析、关系追踪与影响分析结果。

## 运行时位置

桌面端按以下顺序查找外部信息包：

1. Windows 分发目录中与 `EasyTopo.exe` 同级的 `samples/`。
2. macOS `EasyTopo.app/Contents/Resources/samples/`。
3. 当前工作目录及其上游目录中的 `samples/`。
4. 开发构建下仓库根的 `samples/`。

也可以通过环境变量 `EASYTOPO_SAMPLES_DIR` 显式指定目录。若场景文件缺失，界面会
显示加载错误，不会回退到程序内置网络。
