# EasyTopo 开发规格与验收

方案 v0.2 · 拟议信息包与插件协议 v1.0 · 离线 CPU 软件渲染桌面首版

本文给出实现和测试共同遵守的契约。交互与视觉见[产品设计方案](./产品设计方案.md)，依赖、渲染管线和落盘设计见[架构设计方案](./架构设计方案.md)。开放解析器的产品需求、字段/命令/错误码细节与宿主架构分别见[01 产品需求](./docs/design/open-parser/01-product.md)、[02 解析器详细设计](./docs/design/open-parser/02-parser-design.md)与[03 系统架构设计](./docs/design/open-parser/03-architecture.md)；本文第 8 节只规定开放解析器的分阶段开发任务、首个开发增量与验收映射，不复制第二套协议，字段、命令语法和错误码以 02 为唯一来源。文中的命令、门槛和示例均用于规划开发，现状、拟议与未测口径按第 8 节区分。版本 1.0 采用精确匹配，升级须先发布兼容说明和测试夹具。

## 1. 交付范围

网元表示设备，端口表示设备上的物理或逻辑终结点，链路连接两个端口。一份信息包只描述一个网络在一次采集中的完整事实。工程为这份快照叠加可编辑的编排状态。视图保存该状态下看图的位置和展示条件。

| 需求 | 阶段 | 交付结果 | 验收 |
|---|---|---|---|
| IN-01 | P0 | 直接打开标准快照，查错、自动排布并定位全图 | A01、A02 |
| IN-02 | P0 | 离线安装、选择、运行、升级和停用解析插件，插件自行拆分、匹配采集数据 | A03、A04 |
| MAP-01 | P0 | 缩放、平移、拾取、框选、拖动、对齐、固定、撤销和重做 | A05 |
| MAP-02 | P0 | 分组嵌套、折叠、跨组选择、图层组合、搜索、过滤、跳数聚焦、端口及并行边追溯 | A06、A07 |
| PRJ-01 | P0 | 保存、另存、离线重开、排他写入、恢复和版本保护 | A08、A09 |
| PRJ-02 | P0 | 同一网络重导入、差异预览、解决冲突、原子应用和撤销 | A10 |
| PERF-01 | P0 | 无 GPU 环境完整使用图形工作台，量化大图交互、取消、画质恢复及异常重试 | A11、A12 |
| VIEW-01 | P1 | 多个命名视图各自保存位置、镜头、过滤和折叠，迷你图定位 | A13 |
| MAP-03 | P1 | 选区后台局部精排和局部结果预览 | A14 |

**P0 必须能在无 GPU 的图形桌面上使用完整工作台。** 从启动窗口、工具栏、文字到拓扑绘制、拾取和编辑，应用统一走 CPU 软件渲染，无需 GPU、硬件加速驱动或手动选择模式。窗口要求系统提供可用的图形桌面或虚拟显示，系统合成由操作系统管理。远程编码与传输另计。无窗口的离屏测试只验证绘制正确性。

P0 每个工程只有一个默认视图，使用稳定的视图键为 P1 预留空间。开发参考环境为 macOS arm64，另在关闭 3D 加速且无 GPU 直通的图形桌面验证全流程。实际部署硬件和系统待确认，其他操作系统的窗口、字体、输入、文件锁与打包按平台验证。实时采集、远程协作、设备配置下发、自动推断未声明的业务关系和插件在线市场列入后续评估。

### 文件路由

| 工件 | 打开动作 | 成功结果 |
|---|---|---|
| `*.topo.json` | UTF-8 标准信息包，直接走第 2 节校验 | 新工程或现有工程的替换预览 |
| `*.etplugin` | 安装本地插件，显示身份、版本、匹配条件和来源路径 | 注册可选解析器，不自动运行 |
| `*.etproj` | 打开带 EasyTopo 标识的 SQLite 单文件 | 读取已保存工程，不依赖插件或采集源 |
| 其余普通文件、目录、ZIP | 通过“导入采集包”清点条目并由用户选定插件 | 单份标准信息包进入同一校验器 |

后缀路由忽略 ASCII 大小写。上表专用后缀优先，格式损坏就显示对应错误，不将其转交插件。一次只处理一个入口。打开新文件前遇到未保存编辑，提供“保存后继续 / 放弃更改 / 取消”。“更新当前网络”单独启动，不先清空画布。

## 2. 信息包 v1.0

### 2.1 可直接保存为 campus.topo.json 的样本

北区核心 PE-01 与汇聚 AG-01 有两条物理成员，其中第二条中断。VPN 100 的状态为劣化，快照列出两条支撑成员。判断实际流量走向仍需转发与流量证据。AS-07 缺少坐标，用于验证增量放置。

```json
{
  "schema_version": "1.0",
  "network_id": "campus-north",
  "name": "北区园区网",
  "groups": [
    {"id": "north", "name": "北区"},
    {"id": "room-a", "name": "A 机房", "parent_id": "north"}
  ],
  "nodes": [
    {"id": "pe-01", "name": "PE-01", "tier": "core", "status": "up", "layers": ["physical", "l3"], "group_id": "north", "position": {"x": 0, "y": 0}, "extensions": {"com.example.vendor": {"model": "R8"}}},
    {"id": "ag-01", "name": "AG-01", "tier": "aggregation", "status": "degraded", "layers": ["physical", "l3"], "group_id": "room-a", "position": {"x": 0, "y": 180}},
    {"id": "as-07", "name": "AS-07", "tier": "access", "status": "up", "layers": ["physical"], "group_id": "room-a"}
  ],
  "ports": [
    {"id": "pe-01:p1", "node_id": "pe-01", "name": "GE0/0/1", "status": "up"},
    {"id": "pe-01:p2", "node_id": "pe-01", "name": "GE0/0/2", "status": "down"},
    {"id": "pe-01:v100", "node_id": "pe-01", "name": "Eth-Trunk10.100", "status": "degraded"},
    {"id": "ag-01:p1", "node_id": "ag-01", "name": "GE0/0/1", "status": "up"},
    {"id": "ag-01:p2", "node_id": "ag-01", "name": "GE0/0/2", "status": "down"},
    {"id": "ag-01:v100", "node_id": "ag-01", "name": "Eth-Trunk10.100", "status": "degraded"},
    {"id": "ag-01:p3", "node_id": "ag-01", "name": "GE0/0/3", "status": "up"},
    {"id": "as-07:p1", "node_id": "as-07", "name": "GE0/0/1", "status": "up"}
  ],
  "links": [
    {"id": "phy-1", "name": "成员 1", "layer": "physical", "source_port": "pe-01:p1", "target_port": "ag-01:p1", "direction": "both", "status": "up"},
    {"id": "phy-2", "name": "成员 2", "layer": "physical", "source_port": "pe-01:p2", "target_port": "ag-01:p2", "direction": "both", "status": "down"},
    {"id": "phy-3", "name": "接入上联", "layer": "physical", "source_port": "ag-01:p3", "target_port": "as-07:p1", "direction": "both", "status": "up"},
    {"id": "vpn-100", "name": "VPN 100", "layer": "l3", "source_port": "pe-01:v100", "target_port": "ag-01:v100", "direction": "forward", "status": "degraded", "supports": ["phy-1", "phy-2"]}
  ]
}
```

### 2.2 结构校验

以下整个代码块可独立提取为 JSON Schema Draft 2020-12。解析器须先拒绝重复对象键、BOM、非法 UTF-8、多个根值和非法数字。结构校验通过后执行第 2.3 节，Schema 中的 `default` 由归一化器落实。

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "EasyTopo information package 1.0",
  "type": "object",
  "additionalProperties": false,
  "required": ["schema_version", "network_id", "name", "nodes", "ports", "links"],
  "properties": {
    "schema_version": {"const": "1.0"},
    "network_id": {"$ref": "#/$defs/id"},
    "name": {"$ref": "#/$defs/name"},
    "groups": {"type": "array", "items": {"$ref": "#/$defs/group"}, "default": []},
    "nodes": {"type": "array", "items": {"$ref": "#/$defs/node"}},
    "ports": {"type": "array", "items": {"$ref": "#/$defs/port"}},
    "links": {"type": "array", "items": {"$ref": "#/$defs/link"}},
    "extensions": {"$ref": "#/$defs/extensions"}
  },
  "$defs": {
    "id": {"type": "string", "minLength": 1, "maxLength": 128, "pattern": "^[A-Za-z0-9][A-Za-z0-9._:-]*$", "not": {"pattern": "[^A-Za-z0-9._:-]"}},
    "name": {"type": "string", "minLength": 1, "maxLength": 256},
    "status": {"enum": ["up", "down", "degraded", "unknown"], "default": "unknown"},
    "layer": {"enum": ["physical", "l2", "l3"]},
    "extensions": {
      "type": "object",
      "propertyNames": {"type": "string", "pattern": "^[a-z][a-z0-9-]*([.][a-z][a-z0-9-]*)+$", "not": {"pattern": "[^a-z0-9.-]"}, "maxLength": 128},
      "additionalProperties": {"type": "object"},
      "default": {}
    },
    "position": {
      "type": "object", "additionalProperties": false, "required": ["x", "y"],
      "properties": {
        "x": {"type": "number", "minimum": -10000000, "maximum": 10000000},
        "y": {"type": "number", "minimum": -10000000, "maximum": 10000000}
      }
    },
    "group": {
      "type": "object", "additionalProperties": false, "required": ["id", "name"],
      "properties": {
        "id": {"$ref": "#/$defs/id"}, "name": {"$ref": "#/$defs/name"},
        "parent_id": {"$ref": "#/$defs/id"}, "extensions": {"$ref": "#/$defs/extensions"}
      }
    },
    "node": {
      "type": "object", "additionalProperties": false, "required": ["id", "name", "layers"],
      "properties": {
        "id": {"$ref": "#/$defs/id"}, "name": {"$ref": "#/$defs/name"},
        "tier": {"enum": ["core", "aggregation", "access", "unknown"], "default": "unknown"},
        "layers": {"type": "array", "items": {"$ref": "#/$defs/layer"}, "minItems": 1, "uniqueItems": true},
        "status": {"$ref": "#/$defs/status"}, "group_id": {"$ref": "#/$defs/id"},
        "position": {"$ref": "#/$defs/position"}, "extensions": {"$ref": "#/$defs/extensions"}
      }
    },
    "port": {
      "type": "object", "additionalProperties": false, "required": ["id", "node_id", "name"],
      "properties": {
        "id": {"$ref": "#/$defs/id"}, "node_id": {"$ref": "#/$defs/id"},
        "name": {"$ref": "#/$defs/name"}, "status": {"$ref": "#/$defs/status"},
        "extensions": {"$ref": "#/$defs/extensions"}
      }
    },
    "link": {
      "type": "object", "additionalProperties": false,
      "required": ["id", "layer", "source_port", "target_port", "direction"],
      "properties": {
        "id": {"$ref": "#/$defs/id"}, "name": {"$ref": "#/$defs/name"},
        "layer": {"$ref": "#/$defs/layer"}, "source_port": {"$ref": "#/$defs/id"},
        "target_port": {"$ref": "#/$defs/id"}, "direction": {"enum": ["forward", "both"]},
        "status": {"$ref": "#/$defs/status"},
        "supports": {"type": "array", "items": {"$ref": "#/$defs/id"}, "uniqueItems": true, "default": []},
        "extensions": {"$ref": "#/$defs/extensions"}
      }
    }
  }
}
```

### 2.3 归一化与跨记录校验

| 对象 | 必填语义 | 省略时的行为与约束 |
|---|---|---|
| 根 | `schema_version`、网络稳定键 `network_id`、展示名 `name`、三个实体数组 | `groups` 为空数组。零网元允许打开有效空快照，更新为零须额外确认删除数量 |
| 组 | `id`、`name` | 无 `parent_id` 为根组。父组必须存在，整棵森林无环，最多 32 层，根计 1 |
| 网元 | `id`、`name`、非空业务层集合 `layers` | `tier` 缺失为 unknown。无 `group_id` 为未分组，给定时须存在。无 `position` 自动放置，两坐标须同时提供 |
| 端口 | 网络内唯一 `id`、所属 `node_id`、本机显示名 `name` | 必须指向现有网元。允许无链路端口，端口名可跨设备重名 |
| 链路 | `id`、单一 `layer`、`source_port`、`target_port`、`direction` | 无名称显示 ID。两端口必须存在，双方设备均须包含该层。`forward` 由源到宿，`both` 两向可达且只占一条实体记录 |
| 支撑关系 | `supports` 可列出直接承载本链路的其他链路 ID | 缺省为空。仅可由 l3 指向 l2 或 physical，由 l2 指向 physical。被引用者必须存在，可跨多跳，不猜测连通性 |
| 通用项 | 名称去首尾空白后须有内容，禁止控制字符。稳定 ID 按 ASCII 整串匹配，区分大小写 | 网元、端口、链路的 `status` 缺省 unknown，分别表示正常、中断、劣化或未知。`extensions` 缺省空对象，按反向域名保留厂商 JSON，界面按纯文本查看 |

身份键为 `(network_id, 实体种类, id)`。同种类在全网唯一，端口也按全网分配。采集方应使用设备不可变编号、接口永久编号和电路编号，禁止依赖数组顺序、显示名、当前坐标或进程哈希。相同 ID 只对应同一实体，设备替换应使用新 ID。关系字段使用对应种类的 ID。组装索引前检查所有 ID，允许前向引用。 实体 ID 和扩展命名空间都按 ASCII 全串校验，禁止空白和换行，包括末尾 LF。

坐标为世界单位，100% 时每单位对应 1 逻辑点，向右和向下为正，落点为设备中心。重合坐标保留并告警。允许同一设备的不同端口互联，画回环并标记 `W_LOOP`。同一端口连接自身报错。并行链路按不同 ID 全部保留，即使端口对相同也不合并。孤立网元标记 `W_ISOLATED` 并放入孤岛区域。状态以源快照为准，禁用猜测补全。

标准输入和插件输出共用 256 MiB 字节上限、64 层 JSON 深度上限和总计 2,000,000 条实体上限，根对象计 1 层。计数包含组、设备、端口和链路。超限明确失败，展示触达的限额。禁止截断后以成功状态提交。解析出版本后优先报版本不支持，未知规范字段报错，厂商数据只可置于 `extensions`。所有数值需能表示为有限 f64，扩展内需无损保存的长编号采用字符串。

### 2.4 诊断契约

结构化记录为 `{severity, code, message, pointer?, entry?, line?, column?, entity_id?}`，severity 取 `info/warning/error`。pointer 使用 JSON Pointer，数组从 0 计数，源文件行列从 1 计数。重复 ID 同时报首个位置。按输入次序保留前 1,000 条详细记录和各类总数，错误摘要独立保留。任一 error 阻止替换，warning 允许打开并可从诊断定位对象。

| 代码 | 复现方法 | 必须能看到的信息 |
|---|---|---|
| E_JSON / E_VERSION / E_SCHEMA | 多根值、版本 2.0、非法枚举 | 字节位置或字段路径、支持的协议和预期类型 |
| E_DUP / E_REF | 重复端口 ID，或把样本第二条链路的宿端口改成 missing | 冲突位置，或 `/links/1/target_port` 与 missing |
| E_GROUP / E_LAYER / E_ENDPOINT | 父组循环、支撑层反向、同一端口自连 | 涉及的 ID 与失败关系 |
| E_LIMIT / E_IO / E_CANCEL | 超限、读取失败、主动取消 | 所处阶段、可用的重试动作。取消显示为已取消，丢弃本次草稿 |

## 3. 离线解析器 v1.0

### 3.1 插件包与发现

`.etplugin` 为 ZIP，根目录只允许 `manifest.json` 与 `parser.wasm` 两个普通文件。安装时先检查目录表及实际解压字节，再检查清单和 Wasm 类型，验证通过后原子登记到用户本地插件目录。安装和候选匹配阶段只读取元数据与静态模块声明。

```json
{
  "manifest_version": "1.0",
  "id": "com.example.campus",
  "name": "园区双表解析器",
  "version": "1.2.0",
  "abi_version": "1.0",
  "output_version": "1.0",
  "module": "parser.wasm",
  "match_any": [["inventory.csv", "circuits.csv"], ["campus.dump"]]
}
```

示例字段全部必填且只允许这些字段。三项协议版本固定为 1.0，module 固定为 parser.wasm。插件 id 按扩展命名空间规则作 ASCII 全串校验，禁止末尾换行，name 与信息包名称同规则，version 为三个点分非负十进制整数，各段 0 至 65535，无前导零，按数值元组排序。match_any 有 1 至 16 个候选子表，每表 1 至 16 个不同的 UTF-8 文件基本名，每名至多 255 字节，禁止分隔符、空名、点和双点。表内全部命中即匹配，一表命中即可。按 NFC 规范化后区分大小写，忽略目录前缀。目录内同名条目的消歧由插件处理。

- 插件管理器只发现已登记、启用且兼容的版本。展示本地包来源与内容摘要，摘要用于检测同版内容变化。一个 id 同时只有一个激活版本。相同 id 与版本、相同内容重复安装复用，内容不同则拒绝覆盖。升级成功后可切换回保留的旧版，失败保留原版本。禁用影响后续任务，正在运行的任务锁定所选版本直至退出。
- 只有一个候选时预选并等待“开始解析”，多个候选时按 id 排序要求选定一个。零候选时展示缺少的文件，可手选已启用的兼容插件、安装本地包或返回。仅开始解析后实例化。不同插件间禁止静默重试。
- 普通文件以基本名作为唯一路径，目录以选定根为基准，ZIP 取包内路径。路径须能表示为 UTF-8，统一 NFC 和 `/`，拒绝绝对路径、盘符、反斜线、空段、点段、双点段、NUL、软硬链接、设备、加密项与规范化后重名条目。条目内容可为二进制或任何编码的文本，按原始字节交给插件。清单和标准信息包使用 UTF-8。目录项只用来组织路径，嵌套压缩包按普通字节交付。ZIP 仅接受 stored 或 deflate。读取按实际流量复核尺寸，临时目录按任务私有，终止后清理。

### 3.2 Wasm ABI

宿主启动一次性受限子进程，使用 wasmi 0.46 执行 Core Wasm（ABI 与具体引擎解耦，后续可替换为 Wasmtime）、wasm32、小端、单个模块自有的非共享线性内存。禁用 WASI、线程、memory64、多内存、start 节和未列出的导入。模块只能导出 `memory` 和 `parse`，入口只调用一次。下列完整 WAT 负路径探针声明全部许可导入，真实插件可按需引用子集。探针可验证模块编译、七项宿主签名的链接、实例化及返回码处理。入口返回 1 表示输入不匹配，预期无输出、无工程变动。成功解析与分块读写另由 A03 验证。

```wat
(module
  (import "et_v1" "entry_count" (func $count (result i32)))
  (import "et_v1" "entry_meta" (func $meta (param i32 i32 i32) (result i32)))
  (import "et_v1" "read_at" (func $read (param i32 i64 i32 i32) (result i32)))
  (import "et_v1" "emit" (func $emit (param i32 i32) (result i32)))
  (import "et_v1" "progress" (func $progress (param i32) (result i32)))
  (import "et_v1" "diagnostic" (func $diagnostic (param i32 i32) (result i32)))
  (import "et_v1" "cancelled" (func $cancelled (result i32)))
  (memory (export "memory") 1 4096)
  (func (export "parse") (result i32)
    i32.const 1)
)
```

内存示例的下限可更改，必须声明至多 4,096 页的最大值，每页 64 KiB。指针按无符号 32 位线性内存字节偏移解释，长度、索引及 i64 文件偏移必须非负。宿主每次调用重新取得内存并以检查溢出的加法校验整个区间，同步拷贝，不持有跨调用指针。字符串均为 UTF-8 字节，无尾零。所有输出先写入私有暂存区。

| 宿主调用，参数按顺序 | 成功返回与约束 |
|---|---|
| `entry_count()` | 按规范路径 UTF-8 字节升序编号的条目数，索引 0 起，整个任务稳定 |
| `entry_meta(index, dst, cap)` | 紧凑 JSON 字节，如 `{"path":"raw/inventory.csv","size":314}`，size 为原始字节数。cap=0 查询长度，容量不足同样返回所需长度且不写入，足够时返回已写长度 |
| `read_at(index, offset, dst, cap)` | cap 为 1 B 至 1 MiB，返回实际读取字节数，可短读。offset 等于 size 返回 0，超过 size 报错。宿主提供稳定的只读条目快照 |
| `emit(src, len)` | 每次 1 B 至 1 MiB，顺序追加并返回 0。允许 UTF-8 字符跨块。所有块拼接后须为第 2 节的一份 JSON，禁止附带日志或多份文档 |
| `progress(permille)` | 0 至 1,000 的单调进度，返回 0。UI 合并为每秒至多 10 次，1000 仅表示插件阶段结束 |
| `diagnostic(src, len)` | 一条第 2.4 节的完整 JSON，1 B 至 8 KiB，code 须以 `P_` 起始，entry 为规范路径。返回 0。error 记录即使 parse 返回 0 也阻止导入 |
| `cancelled()` | 0 继续，1 已请求取消。插件在条目和分块之间检查 |

宿主返回负值分别为 `-1` 参数或越界、`-2` 条目或偏移非法、`-3` 读取失败、`-4` 超限、`-5` 取消、`-6` 协议错误。负值使任务终态锁定为失败或取消，插件应立即停止。`parse()` 返回 0 成功、1 输入不匹配、2 内容错误、3 取消、4 内部失败。未知返回值为 `E_ABI`。宿主只在正常退出、返回 0、无 error、未取消、限额内、整份输出校验成功时交付快照。trap、超时、崩溃分别显示 `E_TRAP`、`E_TIMEOUT`、`E_PROCESS`，用户可查看最后一条诊断并改选插件。

**Rust SDK 打包准入**

1. 以 `cdylib` 库编译到 `wasm32-unknown-unknown`，按上述签名从 `et_v1` 导入宿主函数，导出无参数、返回 i32 的 C ABI `parse`。该目标的文件读取须通过宿主接口完成。LLD 默认不设线性内存上限，显式传入 Rust 链接参数 `-C link-arg=--max-memory=268435456`，确保上限为 4,096 页。[Rust 目标说明](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html) · [LLD 链接选项](https://lld.llvm.org/WebAssembly.html)
2. SDK 打包器在编译后解析 Wasm 节，检查工具链可能附带的 `__heap_base` 和 `__data_end`。仅移除白名单中已确认的冗余全局变量导出声明，保留内部定义、索引和引用。遇到其他额外导出则拒绝打包并报告名称。
3. 重新对最终 `parser.wasm` 做模块验证，核对全部导入、导出名称与类型、无 start 节、内存和表限额，再与清单打包。安装端独立复验同一套规则。

### 3.3 初始资源预算

| 边界 | v1.0 默认上限 |
|---|---|
| 插件安装 | 压缩包 32 MiB，清单 64 KiB，Wasm 32 MiB，解压后分别计量 |
| 采集条目 | 至多 10,000 个文件，每个路径 1,024 字节，单文件 512 MiB，合计解压 2 GiB，压缩输入 2 GiB |
| 运行 | 线性内存 256 MiB，一个表至多 16,384 项且最多一个表，初始 fuel 50 亿，子进程预算 1 GiB，启动到退出墙钟 120 秒 |
| 宿主与 IPC | 累计 read_at 至多 4 GiB，合计调用至多 1,000,000 次，诊断至多 1,000 条，输出 256 MiB，队列最多 8 个 1 MiB 数据块 |

资源预算为首轮拟定值，需按原型记录误杀率。宿主限额与 wasmi StoreLimits 并行生效，外部监护进程监督墙钟超时；子进程 1 GiB 预算需由发布封装按平台强制并记录实测峰值。用户取消立即撤销提交资格，写入取消信号，超过 500 ms 未退出则终止子进程。分块读取和宿主调用由父进程墙钟期限监护，超时后终止整个子进程，避免将中断完全交给 fuel。所有失败均丢弃暂存，工程和上一次成功快照保持可用。

### 3.4 插件作者实现示例

采集方可在一个 `campus.dump` 中用独占一行的 `[inventory]`、`[circuits]` 分段，也可直接提供两张 CSV。插件自行决定编码、拆分、列映射和关联。下列为合并格式的输入节选，站点由文件内 `network` 列给出。

```text
[inventory]
network,device_id,display,role,port_key,if_name,state
campus-north,pe-01,PE-01,C,p2,GE0/0/2,D
campus-north,ag-01,AG-01,A,p2,GE0/0/2,D
[circuits]
circuit_id,left_device,left_key,right_device,right_key,type,state
phy-2,pe-01,p2,ag-01,p2,PHY,D
```

```text
按 entry_meta 的路径找到双表或 dump，分块 read_at 并保留跨块残行
用 CSV 解析器处理引号和换行，dump 在记录边界识别分段行
逐行检查 network 唯一，按 device_id 合并设备，C/A/S 映射 core/aggregation/access
用 (device_id, port_key) 建端口索引，样本中两字段限制为小写字母、数字和连字符
端口 id 拼接为 device_id + ":" + port_key，D/U 映射 down/up
逐条电路按两侧复合键查表，任一侧无匹配或多义即 diagnostic(P_UNMATCHED, error) 并返回 2
将 PHY 映射至 physical 和 both，为两端设备加入该层，使用 circuit_id 作链路 ID
将完整根对象按 UTF-8 分块 emit，循环间检查 cancelled 和每次宿主返回码
返回 0
```

这里的 phy-2 应连接 `pe-01:p2` 与 `ag-01:p2`，状态 down。仅有节选时产生 2 台设备、2 个端口和 1 条链路，网络名可用 network 值，设备状态缺省 unknown。完整样本中的逻辑端口、支撑关系和机房来自扩充的采集字段。插件作者应同时准备原始夹具和期望的 `.topo.json`，分别经插件与直接导入，对比补齐默认值后按种类和 ID 排序的实体、无序集合、方向、扩展和诊断。再用缺列、同名口、跨块多字节、乱序、取消和超限夹具做反例。

只采到设备邻接且缺少接口号时，先核实两台设备及关系所属图层。插件可为未知端创建明确标注的逻辑终结点，例如端口 ID `pe-01:unknown:adj-42`、名称“未知接口 · 邻接 adj-42”、状态 unknown，在厂商扩展内保留 `synthetic: true`、稳定邻接编号和来源条目。此处 ID 由稳定设备键和邻接键生成。缺失设备、缺少稳定配对依据或同一记录有多个候选时必须报错，禁止虚构接口号或设备。

## 4. 实现边界与生命周期

### 4.1 建议工作区及接口

| Rust 路径 | 公开职责与输出 |
|---|---|
| `apps/desktop` | Iced 与 winit 事件循环、软件窗口与控件、文件路由、命令分派、当前会话与任务代次 |
| `crates/topo-core` | `validate(reader, limits, cancel) -> Result<Snapshot, Diagnostics>`，稳定键、端口邻接表、差异和命令模型 |
| `crates/topo-layout` | `place(snapshot, anchors, options, cancel) -> Placement`，按 ID 返回坐标和未解决的碰撞 |
| `crates/topo-render` | `prepare(snapshot, view, viewport) -> SceneDelta`，更新保留式场景、可见集与拾取索引。`rasterize(scene, tile_key, cancel) -> TilePixels`，用 tiny-skia 生成 CPU 图块 |
| `crates/topo-store` | `load(path)`、`save(project, expected_revision)`、`save_as(project, target)`、恢复副本与迁移 |
| `crates/topo-plugin` | 清单、条目、IPC 与 `run(job, input, limits, cancel) -> Result<StagedJson, Diagnostics>` |
| `apps/plugin-runner` | 一次一插件进程，载入 Core Wasm 模块（当前为 wasmi）并执行第 3 节 ABI |

表中为接口语义，具体 Rust 签名在实现时确定。核心层不依赖 UI、数据库或插件运行时。快照不可变，画布由相应快照和视图投影产生。端口、方向、原始链路 ID 不能因画面聚合而丢失。

### 软件画布提交规则

- 应用只启用 Iced 软件后端。发布构建核对当前目标和实际功能集的正常、构建依赖树，确认未激活 `wgpu`、`wgpu-bare`、`iced_wgpu` 等硬件后端。记录有效特性与目标三元组。候选配置、像素转换和字节预算见[架构设计方案](./架构设计方案.md)。
- 保留世界坐标场景，空间索引分别覆盖设备与曲线。工作线程按 256 × 256 物理像素栅格化静态几何。图块内容键区分会话、工程快照、视图及各块有效位置、手动折叠、图层、过滤、缩放与 DPI、简化线型、合边、底图分辨率和拖动排除集。局部变化只推进受影响块的代次。平移复用同键块。缩放中可重投影相同内容，结束后按当前 DPI 重绘。窗口或 DPI 变化时重算变换、裁剪与命中。
- 视口内同键任务去重，优先完成仍可见的块，可取消已无需求的排队项。过期整帧禁止上屏，已完成的单块通过最新内容键复核后可入缓存，供最新投影复用。队列有界，持续补齐可见区。
- 标签在独立屏幕文字层绘制。缓存字形与排版，每次投影或优先级改变时重算全视口可见标签避让。一次呈现绑定会话、快照、编辑与视图代次、投影请求序号、视口和 DPI。底图、文字、动态层、拾取索引与变换同版提交。点击按所见几何确定稳定 ID，写入前复核工程身份与代次。
- 拖动时底图排除移动对象及关联边，动态层与覆盖索引同版预览。松手复核基础代次，位置与匹配画面一次提交，取消则恢复原位。绘制失败优先保留与当前工程一致的画面，或重建同版简化画面。禁止用旧事实、旧编排或过期命中执行编辑。

低于 25% 时，先将手动折叠的后代归到最外层可见组代理。其余可见网元包含未分组点和孤立点，按世界坐标的稳定网格表示为可拾取单点或空间聚合，单一巨组也按空间分块。每个网元在同一投影只有一个主表示，代理以稳定 ID 保留成员清单。点击查成员，双击空间聚合放大，双击手动折叠代理展开。自动聚合不改变分组或已存折叠状态。

### 4.2 状态机和提交边界

```text
待命 → 识别 → [清点条目 → 选择插件 → 解析] → 校验 → 索引与初排
                                                        │
                                                        ├─ 新建工程 → 准备可操作首帧 → 进入画布
                                                        │
                                                        └─ 更新工程 → 差异预览 → 确认更新 → 准备可操作首帧 → 同步切换
```

方括号仅用于采集包。加载工程单走“识别 → 校验应用标识与版本 → 获取写锁或只读 → 读取一致快照 → 准备已存视图的可操作首帧 → 同步切换”。首屏成功须满足第 6 节的可交互条件。

| 状态 | 何时推进 | 用途 |
|---|---|---|
| `edit_gen` | 事实快照替换，拖动、分组、对齐、固定、手动折叠等编辑提交，或撤销、重做 | 判断差异与布局结果是否仍基于当前事实和编排。每次完整手势或确认更新为一个可逆命令 |
| `view_gen` | 任一视图的持久镜头、图层集合或过滤条件改变 | 追踪应保存的视图变化，独立于编辑撤销栈。仅视图变化无需重算事实差异 |
| `expected_revision` | 打开时读取磁盘修订，保存成功后更新为已提交的数据库修订 | 写事务中核对工程身份和原磁盘修订，防止覆盖并发写入 |

- 新建、加载工程、确认更新及撤销或重做更新，均在后台暂存候选快照、编排、第一版可操作画面及拾取索引，可按第 6 节规则简化。主线程核对源会话、工程与候选身份、任务编号、基础编辑代次和最新投影版本。通过后在同一提交点切换工程、画面、命中与历史位置。取消、关闭或被新任务替代时，旧任务失去提交资格。
- 候选首帧构建或提交失败时，原工程仍可点击、编辑和保存，撤销与重做栈保留原位置。首次启动无工程时停留在导入页并提供重试。重试复核身份与基础代次，编排改变则重算更新差异并重新确认，仅视图变化则重建投影。保存只读取已提交工程。
- 保存捕获会话、工程 ID、路径、预期磁盘修订、`(edit_gen, view_gen)` 及对应持久数据。写入按工程串行，成功回执只推进匹配身份的已存代次至该次捕获值。任一当前代次与已存代次不同就仍为未保存，即使保存期间只平移或切层。失败保留原基线，迟到的其他会话回执失效。
- 选区、悬停、临时显示、打开的面板和未确认的手势为瞬时状态，不入档、不改变脏标记。临时显示仅覆盖底层持久视图，退出后恢复。重开从空历史开始。

### 4.3 工程与合并

`.etproj` 持久化完整规范快照、扩展、来源摘要、用户分组覆盖、各视图的坐标与来源、固定、镜头、图层集合、折叠、过滤、布局版本及修订号。使用 SQLite 一致事务和单写者锁。异常退出后可预览较新的独立恢复副本并另存。未知较新工程版本拒绝写入，旧版先备份再迁移。详细表键和故障处理见[架构设计方案](./架构设计方案.md)。

另存时保留原会话与已有锁，获取目标写锁，创建同目录临时库时分配新 `project_id`。在同一事务内改写 `project`、`snapshot` 和所有关联工程键，写入捕获的快照及编排并建立新磁盘修订。校验、同步临时库、原子替换和同步目录全部成功后，才切换当前身份、路径、保存基线和恢复记录归属，释放原锁。保存期间的较新改动随会话转入新工程且仍为未保存。失败保留旧身份、路径和锁，释放目标锁并报告失败阶段。若原子替换已完成但目录同步失败，保留原会话并提示目标文件可能已写入，重试前核对目标工程 ID 和磁盘修订。

| 比较或冲突 | 默认策略 |
|---|---|
| `network_id` 不同 | 禁止叠加，提供新建工程 |
| 同种类同 ID | 用新快照替换名称、状态、层级和扩展，保留按键关联的编排。若仅改名，统计为修改 |
| ID 改变 | 计为删除加新增，不按名称猜测。预览明确列出即将失去的人工编排 |
| 端口移属或链路换端 | 列为需确认的结构变更，显示旧端点和新端点。both 仅交换两端顺序视为等价，forward 反转计变更 |
| 新增或删除 | 新增优先用源坐标，否则局部初排。删除清理引用和折叠代理，涉及固定点、手工位置或用户分组的删除须逐类显式确认 |
| 位置 | 既有固定点优先，其次人工位置、新包显式坐标、既有自动位置、缺位初排。旧包坐标在新包省略时作为可调整的既有位置。固定点只能先解锁再移动 |
| 分组 | 源组随快照更新。用户自建组有独立键空间，成员覆盖含显式“未分组”，覆盖优先。覆盖目标源组消失时要求改挂到现存组、未分组或恢复源归属，校验无环再提交 |

预览须列出每种实体的新增、删除、修改、无变化和冲突，支持按 ID 查看。冲突全部解决后，按第 4.2 节准备首帧并一次应用。撤销更新恢复更新前的事实和可撤销编排。应用、撤销和重做时都叠加当下最新的持久镜头、图层和过滤，按稳定键清理失效引用。被删除的跳数起点会使该聚焦退出，失效的对象筛选项移除并提示，筛选项全部失效时显示零匹配。若清理改变持久视图则推进 `view_gen`。用户取消或中途失败时保留当前会话。更新提交成功后标记未保存，显式保存才替换磁盘工程。

## 5. 验收剧本

测试从可独立提取的样本开始，每个用例使用新的临时工程副本。下表给出操作与能直接核对的结果。

| 编号 | 操作 | 验收结果 |
|---|---|---|
| A01 | 无插件打开样本，再打开无坐标和空数组变体 | 样本显示 3 网元、8 端口、4 链路、2 组，PE-01 与 AG-01 位于指定位置，AS-07 自动放置。无坐标时仍能选取，空包显示空态 |
| A02 | 各自注入重复键、重复 ID、缺失端点、非法图层、组环、未知版本、同端口自连和不合法 UTF-8。分别在实体 ID 和扩展命名空间末尾添加 LF | 逐例报第 2 节的代码和可定位路径或字节位置，插件调用次数为零。新增孤点和同机不同口回环仅告警 |
| A03 | 按第 3.2 节编译、检查并打包实际 Rust 双表插件，安装后以双表和 dump 两种形式导入第 3.4 节数据。再测试带末尾 LF 的插件 id、零候选、多候选、升级、回退和禁用 | 最终 Wasm 通过严格 ABI 复验，选定后才运行，输出与直导黄金快照归一结果相同。非法 id 拒绝安装，旧版可恢复，禁用后无新调用 |
| A04 | 测试目录越界、未知导入、非法指针、阻塞读取、死循环、过量输出、截断 JSON、trap、子进程崩溃和取消 | 任务有界退出，给出阶段与诊断，未提交暂存，原工程可继续编辑。非完整输出与 error 诊断均不能成功 |
| A05 | 框选 AG-01 与 AS-07，平移、缩放、对齐、拖动、撤销和重做，再固定 AS-07 后拖机房组 | 放大以指针为锚，整次拖动只需一次撤销。含固定点的整组移动被阻止，普通多选只移动未固定项并显示数量 |
| A06 | 折叠 A 机房再折叠北区，逐级展开，切到仅 L3，搜索 AS-07 再临时显示。另将含孤点的大图分别设为无组和单一巨组，在 25% 以下拾取并放大 | 展开后恢复成员位置。机房代理保留跨组两条物理边与一条逻辑边的 ID。L3 显示两台设备，临时显示可退出。两种远景下所有可见设备均有可拾取表示，成员 ID 并集与过滤结果一致，孤点可定位 |
| A07 | 全层从 PE-01 选 1 跳再选 2 跳。仅 L3 从 AG-01 查出向，再查入向。点 VPN 100 的支撑成员 | 全层邻域依次增加 AG-01 和 AS-07。仅 L3 出向无邻居，入向有 PE-01。可定位 phy-2 两侧 GE0/0/2 和 down 状态 |
| A08 | 编排后保存、移走采集文件并禁用插件，重开、另存、用第二实例同时打开。分别改动两工程并触发恢复写入，另模拟目标写入失败 | 快照、扩展、分组、图层、镜头与坐标一致。两工程 ID 不同，工程表与快照外键相符，恢复记录互相独立。失败保留原会话和已有锁。第二实例只读，可另存新路径 |
| A09 | 在提交前中止进程，模拟磁盘满和迁移失败，再打开较新版本和含较新恢复记录的工程 | 最近一次成功保存可读，失败保留脏状态或恢复副本，迁移有原版备份，较新版本受保护，恢复须用户选择 |
| A10 | 人工移动 AG-01 并固定 AS-07。更新包改名 AG-01、改接 phy-2、删除 AS-07 及关联端口与链路、增加新设备。取消一次，应用后切层再撤销，最后切换 network_id | 预览显示修改与冲突，未确认不可应用。改名保留人工位置，撤销恢复旧事实、位置与固定状态，沿用最新图层。跨网络只能新建 |
| A11 | 在有桌面、禁用 3D 加速且无直通的环境离线启动，直导样本、搜索、缩放、框选多台、拖组、切层、保存重开。调整窗口及 DPI，模拟图块失败并重试。另跑第 6 节的基准、离屏对照、首帧失败和并发回归 | 应用直接出现完整可编辑拓扑，原始端口和链路可追溯。无重影、拼缝或拾取偏差。提交无加速桌面证据与参考机逐轮统计，D3 和 D10 达标，D50 可取消且无静默丢失 |
| A12 | 初排中取消并打开另一网络，注入迟到结果。分别在保存途中只拖动设备、只平移、只切层和只改过滤。保存干净后再试悬停与临时显示 | 旧结果失效，取消反馈可测。前四次完成回执后仍有未保存标记，再保存可重开复现。临时显示和悬停不产生脏标记，保存时只写底层持久视图 |
| A13 | 复制视图，单独改位置和图层，再从迷你图移动镜头并保存重开 | 两套位置、图层和镜头分别恢复，事实与用户分组共享 |
| A14 | 在密集选区启动精排，期间拖动成员、固定锚点，先取消再接受有效预览 | 人工位移、固定点、选区外位置受保护，过期预览失效，接受后可一次撤销 |

## 6. 性能协议与发布门槛

以下均为 CPU 软件渲染待测目标。参考机为 Apple M4、16 GiB、macOS 26.6.2 arm64、Rust/Cargo 1.101.0，release，窗口 1440 × 900 逻辑点，2×、60 Hz。接电，记录系统负载、温度状态、字体、依赖锁、有效特性与构建标识。M4 用于复现实验，实际部署配置待确认。

独立的无加速功能验收使用具备基本图形桌面的目标机或虚拟机，关闭 3D 加速和 GPU 直通。记录 CPU 型号、物理核或 vCPU 数、内存、操作系统、窗口尺寸、DPI、刷新率及加速设置。单列该环境的功能证据和实际耗时，远程编码、传输与客户端显示延迟分别标注。离屏对照或开发机跑分均无法替代 A11 的窗口操作。

| 样本 | 网元 / 链路 | 首个可交互拓扑 p95 | 持续呈现帧间隔 p95 | 输入至呈现 p95 | 手势结束至原 DPI 清晰画布 p95 | 进程树峰值 RSS |
|---|---:|---:|---:|---:|---:|---:|
| D3 | 3,000 / 9,000 | ≤ 2 s | ≤ 34 ms | ≤ 85 ms | ≤ 300 ms | ≤ 1 GiB |
| D10 | 10,000 / 30,000 | ≤ 5 s | ≤ 51 ms | ≤ 120 ms | ≤ 500 ms | ≤ 2 GiB |
| D50 | 50,000 / 150,000 | 探索 | 探索 | 探索 | 探索 | 记录峰值及降级点 |

1. 固定生成器版本、种子 42、稳定 ID 顺序和夹具摘要。设备依次编号 n00001 起，首个百台父组为 g00001。基准包无坐标，按编号每 100 台含 1 核心、9 汇聚、90 接入，中文与英文名各半，每 20 台为一个子组，连续 5 个子组组成一个百台父组，拖动测试取第一个父组。每台产生 3 条边，第一条连下一台并首尾闭环，第二条指向所在百台块的核心，核心自身改连块内下一台，第三条按编号加 17 循环取模。每条边分配两个唯一端口，前两条为双向物理边，第三条为正向 L3，所有节点支持两层。另生成高扇出、同端点 32 路并行、超大组、孤岛和局部密图变体，结果分别列出。
2. 起点为已启动空工作台接收标准文件打开命令、尚未读取首字节。初始画布 904 × 820 逻辑点，全图层、无过滤、无手动折叠，以全部设备的包围盒居中适配，四周至少留 32 点。首次实际呈现后，探针向 n00001 或包含它的可见代理中心发送点击，核对拾取结果的成员 ID。首个同时具备真实节点、可见链路或可追溯聚合、有效拾取索引并完成该探针的时刻为终点。记录目标坐标与命中 ID，禁止以直接调用选中命令替代。含读盘、校验、索引、初排、软件栅格化、窗口合成和首帧，排除选文件时间。插件耗时另报。
3. 冷进程每次重启应用，暖进程同一实例关闭工程后再打开，均禁用工程结果复用，文件系统缓存状态单独记录。每种模式每份基准各跑 20 轮，分别验收。首屏后按下表回放，各轨迹独立从同一初排快照开始，起始目标居中。每段 15 秒、60 Hz，采样时刻为 `t = k / 60` 秒，k 从 0 至 900，令 `s = sin(2πt / 5)`。指针位移使用逻辑点。输入事件按接收顺序编号并记录同一单调时钟下的系统时间戳。只有改变交互状态的事件进入延迟队列，空闲和无变化事件单列。单独记录首次字形加载与过滤切层。

   | 操作 | 起始目标与缩放 | 回放轨迹 |
   |---|---|---|
   | 平移 | n00001，100% | 空格加主键，从画布中心拖至相对起点 `(240s, 120s)` |
   | 缩放 | n00001，100% | 中心为锚，注入相邻采样间的捏合倍率，目标比例 `100% × 2^(2.5s)` |
   | 单点拖动 | n00001 主体，100% | 主键拖动，位移 `(160s, 80s)` |
   | 百台组拖动 | g00001 展开后的标题，100% | 主键拖动，位移 `(160s, 80s)`，核对 100 台成员同步移动 |

4. 取相邻有效交互帧实际呈现时间之差。每个呈现新交互状态的帧记录帧号、实显时间、覆盖的有效输入序号区间及合并数。该帧的输入延迟为实显时间减去其覆盖区间中最早尚未呈现的有效事件时间。每个事件只归属首个覆盖帧。以 60 Hz 输入、30 Hz 呈现为例，0 和 16.7 ms 的两次有效输入合并到 33.3 ms 呈现的帧，记一次延迟 33.3 ms、合并 1 次。重复旧帧、空白、占位和表格不消费待呈现事件，等待时间计入下一有效帧间隔。用平台呈现跟踪核对，只有软件提交时间时标注为代理指标，不能判定达标。
5. 从松开按键、触控板手势结束或回放的最后一个输入事件计时，至当前版本全部可见图块以原 DPI 清晰呈现、恢复该缩放档的正常标签及线型、拾取版本一致为止。每条轨迹逐轮记录此耗时。先前缩放图块的放大预览不得计为清晰帧。
6. 冷暖模式与各交互分别统计，保留每轮原始时间序列，跨轮汇总同一场景，p95 取升序第 `ceil(0.95 × n)` 个。每 50 ms 采样进程树 CPU 占用和 RSS 合计，注明 CPU 百分比的核数口径及峰值内存。记录首屏和各帧可见节点、代理、边、标签数、代理代表的实体数和简化级别。采集脏块占可见块比例、缓存命中率、重栅格耗时、图像格式转换、整窗复制与合成耗时。报告 p50、p95、最大值、样本数、失败和取消次数，另列有效输入总数、合并数、无变化数、超时数及未响应数。每轮预先记录超时阈值和回放结束后的观察时长。超时后才呈现的输入仍按实际耗时统计，观察结束尚无覆盖帧的有效事件计为未响应。超时、未响应或卡死均判该轮失败，禁止剔除后判定达标。
7. 超预算先减少低优先级标签，再简化线条、聚合同层并行边，最后仅在交互期降低底图分辨率。选中高亮、选框、状态提示和文字控件保持清晰。状态栏说明简化原因，可继续在图上选择、追溯和编辑。D50 运行时必须能取消，目标 100 ms 内有界面反馈。核对原始计数、错误提示和上一工程可读性。

### A11 图像与命中回归

在第 2 节样本的变体中加入同机不同口回环、两端都在屏外的长边、跨图块的并行边和中文标签。固定字体与画面状态，在 1×、2× 下对照离屏整幅重绘和分块增量结果。覆盖平移、缩放、拖动、取消、撤销、切层及窗口调整，检查图块边界、旧位置和高亮，定位差异像素。对可见曲线、端口、移动前后位置发送真实点击，核对当前命中 ID，原位不能再命中已移走的对象。另在无加速图形桌面完成 A11 的整条操作路径并保存截图及事件记录。

- **首帧失败。** 按 A10 将 phy-2 宿端从 ag-01:p2 改接 ag-01:p3，并删除 AS-07。确认后注入候选首帧失败。点击 phy-2 仍见 p2，AS-07 仍可选。保存并核对磁盘仍为原图。移动 AG-01 后重试，须重新确认差异。成功后点击应见 p3，AS-07 消失且原位无法再选中它。保存重开，核对新端点和人工位置。对加载、撤销和重做更新重复失败注入，检查工程、画面、命中与历史位置一致。
- **文字避让。** 让两条跨块标签竞争同一屏幕区域，小幅往返平移，依次移入、移出悬停并切换选中项。每次与整幅重绘对照，核对获选标签、位置与可见性，旧标签无残留。
- **慢图块。** 以 60 Hz 连续平移，把单块计算延长至 20 ms。核对仍可见的同键任务只运行一次且能完成，缓存供新投影复用，过期整帧无上屏、队列有界、可见区持续补齐。再切换图层、折叠、拖动和简化级别，恢复后逐块比对正常画面及命中，确认无缺失对象。用同一快照的两份离屏视图夹具验证不同位置的块不会串用。

## 7. 开发顺序与退出条件

| 里程碑 | 本阶段实现 | 通过后进入下一阶段的证据 |
|---|---|---|
| M0 契约与性能原型 | 固化样本、Schema、负例及第 6 节的夹具、探针与轨迹。验证纯 CPU 依赖树、无加速桌面原型启动、小图直读、分块绘制、拾取与初排 | 软件窗口能缩放、拖动并响应尺寸和 DPI 变化。离屏整幅与分块对照通过，取得阶段计时、呈现跟踪、缓存和简化记录。D3/D10 缺口定位到具体阶段 |
| M1 纵向闭环 | 直接打开、检查端口、图层与分组编辑、保存重开、更新差异和撤销 | A01、A02、A05 至 A07、A10 通过。A08 先验证直导后的保存、另存、重开和写锁。能在离线机器完成排障路径 |
| M2 插件通路 | SDK 示例、双表插件、受限 runner、版本登记、诊断与取消 | A03、A04 通过。真实 Rust 插件与直导黄金快照等价，失败不污染工程。按 A08 验证移走采集文件并禁用插件后仍能重开工程 |
| M3 首发门槛 | 故障注入、恢复、迁移、输入回放、打包和无加速桌面全流程 | A01 至 A12 全部通过，含 A08 恢复隔离与写入失败、A11 无加速启动至保存重开和 DPI 回归。附参考机冷暖报告、D50 记录及目标环境独立报告 |
| M4 增强 | 命名视图、迷你图、局部精排 | A13、A14 及全部 P0 回归通过 |

以下命令按 `4da4221` 已存在的 Cargo 工作区分“现有可运行”和“拟议/尚未实现”两类，不得把后者当成现状，也不再把已存在的工具写成未来待建；D0 增量（§8.2 D0.1）新增的 `easytopo package check` 单列为 D0 可用，其余 `easytopo` 子命令仍为拟议。开放解析器新增的阶段、任务与首个增量见第 8 节；M0–M4 的里程碑范围保持不变。

| 口径 | 命令 | 依据/状态 |
|---|---|---|
| 现有 | `cargo tree --locked -p desktop --target aarch64-apple-darwin -e normal,build,features` | workspace 与 `desktop` crate 存在 |
| 现有 | `cargo test --workspace --locked` | workspace 测试；耗时长，按需执行 |
| 现有 | `cargo test -p topo-core --test package_contract --locked --offline` | `crates/topo-core/tests/package_contract.rs` |
| 现有 | `cargo test -p topo-core --test datacom_contract --locked --offline` | `crates/topo-core/tests/datacom_contract.rs` |
| 现有 | `cargo test -p topo-plugin --all-targets --locked --offline` | 现有目标为 `manifest_bundle`、`input_registry`、`wasm_runner` 等；**不存在**名为 `conformance` 的测试目标 |
| 现有 | `cargo test -p plugin-runner --test sample_e2e --locked --offline` | 示例插件双表/dump 真实子进程回归 |
| 现有 | `cargo test -p desktop --test plugin_flow --locked --offline` | 桌面插件闭环进入标准校验/布局 |
| 现有 | `cargo run --locked -p desktop -- --file <path>` | 桌面直开标准包；`--smoke-exit-ms <ms>` 为现有点火选项 |
| 现有 | `cargo run --release -p topo-bench -- generate --seed 42 --sets D3,D10,D50` | `apps/topo-bench` 的 `generate` 支持 D3/D10/D50；仓库仅入库 D3/D10 夹具 |
| 现有 | `cargo run --release -p topo-bench -- replay --sets D3,D10 --runs 20 --modes cold,warm` | `replay` 的 CLI `--sets` 也接受 D50，但默认集合与标准协议为 D3/D10，默认模式 cold,warm、默认 20 轮；仓库 `fixtures/bench/manifest.json` 仅入库 D3/D10，未提供 D50 夹具时指定 D50 在运行期因 manifest 缺项报缺夹具；呈现指标为提交侧代理，不是平台扫描输出 |
| 拟议 | `cargo test -p topo-plugin --test conformance` | `conformance` 测试目标不存在；不得作为现状引用 |
| 拟议 | `cargo test -p topo-store --test recovery` | `crates/topo-store` 尚不存在，属工程持久化/恢复任务（第 8 节 D6.4） |
| 拟议 | `cargo run --release -p topo-bench -- stress --set D50 --cancel` | `stress` 子命令不存在（`cli.rs::parse` 仅接受 `generate`/`replay`）；属 D50 取消/压测拟议（第 8 节 D6.2） |
| D0 可用 | `easytopo package check <path> [--json] [--strict]`；从仓库根可复制运行：`cargo run --locked --offline -p easytopo -- package check samples/open-parser/lldp/expected/campus-lldp.topo.json --json` | `apps/easytopo` 只读校验 CLI（D0.1 已实现）；`--offline` 需本机 Cargo 依赖缓存完整；用法、期望与样例见 [samples/open-parser/lldp/README.md](./samples/open-parser/lldp/README.md) |
| 拟议 | `easytopo package preview`/`diff`/`trace` 与 `easytopo parser install`/`run`/`list`/`activate`/`rollback`/`test` | 仅 `package check` 在 D0 可用，其余子命令尚未实现（D1/D2）；不得作为现状引用 |

> 离线测试的 `--offline` 依赖本机 Cargo 依赖缓存完整；缓存不完整时先准备缓存再在离线环境重跑。不得把未运行的产品构建或基准结果写入验收结论。

## 8. 开放解析器开发规格与分阶段任务

本章规定开放解析器的开发阶段、模块落点、接口边界、失败保护与验收映射。它不复制 02 的字段表、命令语法或错误码：字段、CLI 语法、诊断码与限额的唯一来源是[02 解析器详细设计](./docs/design/open-parser/02-parser-design.md)；产品需求与 Given/When/Then 原文见[01 产品需求](./docs/design/open-parser/01-product.md)；宿主职责、数据流与不变量见[03 系统架构设计](./docs/design/open-parser/03-architecture.md)。本章与 02 冲突时以 02 为准并回写修订，不建立第二套插件清单、草稿协议、错误码或校验器。第 1–7 节既有契约、A01–A14、M0–M4、CPU 渲染、性能门槛、存储兼容与恢复策略保持不变。

### 8.1 基线、现状与范围（4da4221）

本规格以已审提交 `4da42212af6b9724967135de6d57406a948b19ce` 为 Git 基准（相对 `release/windows-m0` 的 `8dadbd767b67e88faf03d7cb9a4b23e8e3ef5723` 多 8 个提交）。以下是该提交已由源码与测试确认的现状，后续阶段只在其上增量演进，不重复规划：

| 能力 | 4da4221 证据 | 本规格处理 |
|---|---|---|
| 标准信息包 v1.0 严格校验、归一与索引 | `crates/topo-core/src/{lib.rs,validate.rs,parser.rs,diagnostics.rs,index.rs}`；公开入口 `validate_file`/`validate_bytes`；`Limits` 256 MiB/2,000,000 实体，`MAX_JSON_DEPTH` 64，`DETAIL_RECORD_LIMIT` 1,000；测试 `crates/topo-core/tests/{package_contract.rs,datacom_contract.rs}` | 首个增量直接复用，不改校验语义；新 CLI 只做参数、I/O 与退出码封装 |
| JSON Schema 与 §2.2 一致 | `contracts/information-package-1.0.schema.json` 与本文 §2.2 代码块逐字节一致 | 保持逐字节一致；任何 Schema 改动须同步契约与测试 |
| `.etplugin` v1.0 包、清单与版本登记 | ZIP 根仅 `manifest.json` + `parser.wasm`；清单固定 8 字段（`manifest_version`/`id`/`name`/`version`/`abi_version`/`output_version`/`module`/`match_any`）；三项协议版本固定 `"1.0"`；`crates/topo-plugin/src/{manifest.rs,bundle.rs,packager.rs,registry.rs}`；测试 `manifest_bundle.rs`、`input_registry.rs` | 不新增权限/SKILL/AI/草案字段；升级、回退、禁用、同版摘要冲突规则保持不变 |
| `.etplugin` v1.0 运行器与 ABI | `et_v1` 七函数 `entry_count`/`entry_meta`/`read_at`/`emit`/`progress`/`diagnostic`/`cancelled`；wasmi 0.46.0（`default-features = false`、`features = ["std"]`）、wasmparser 0.228.0、zip 2.6.1；`crates/topo-plugin/src/{runner.rs,wasm.rs,platform.rs,error.rs}`；九个顶层错误码 `E_MANIFEST`/`E_INPUT`/`E_ABI`/`E_TRAP`/`E_TIMEOUT`/`E_PROCESS`/`E_LIMIT`/`E_CANCEL`/`E_PLUGIN_DIAGNOSTIC`；测试 `wasm_runner.rs`、`apps/plugin-runner/tests/sample_e2e.rs` | 不改 ABI、错误码与限额；新能力不得写入 v1.0 清单或 `et_v1` |
| `.etplugin` 子进程实际边界 | 每任务独立 `plugin-runner` 子进程，stdio 为 null，私有任务目录；Wasm 无 WASI/网络/文件系统导入；线性内存 256 MiB、1 表 ≤16,384 项、fuel 5,000,000,000、宿主调用 ≤1,000,000、累计读取 ≤4 GiB、输出 ≤256 MiB、诊断 ≤1,000×8 KiB、墙钟 120 s、取消宽限 500 ms、子进程内存预算 1 GiB（Linux `RLIMIT_AS`、macOS 采样、Windows Job Object）；运行器仍以当前用户权限与继承环境启动，无 OS 级文件系统沙箱 | 如实保留边界，不宣称 OS 沙箱；新协议若引入权限/模型能力须另立版本并评审 |
| 示例插件与双表/dump | `plugins/examples/campus-dual-table`、`samples/plugins/campus-dual-table.etplugin`（`com.example.campus` v1.2.0）；输入 `samples/plugin-inputs/campus-dual-table/{dual-table,merged/campus.dump}`；`expected.topo.json` 为 2 设备/2 端口/1 链路 `phy-2`（down）；`sample_e2e.rs`、`apps/desktop/tests/plugin_flow.rs` 验证两输入字节一致且进入同一校验 | 作为兼容回归保留；首个增量不重写插件、不混用 LLDP 输入 |
| 桌面直开与插件入口 | `cargo run --locked -p desktop -- --file <path>`（`apps/desktop/src/cli.rs`）；`apps/desktop/src/pipeline.rs` 的 `load_pipeline`/`load_pipeline_cancellable` 调 `topo-core`、`topo-layout`、`topo-render`；插件中心在 `apps/desktop/src/app/plugin_ui.rs` | 首个增量复用直开与失败保留；新增校验 CLI 不改桌面入口 |
| 基准工具现状 | `apps/topo-bench` 只有 `generate`/`replay`；`generate` 支持 D3/D10/D50，仓库只入库 D3/D10；`replay` 默认集合与标准协议为 D3/D10，CLI 也接受 D50，但仓库仅入库 D3/D10 夹具，未提供 D50 时运行期缺夹具；`stress` 仍不存在/拟议；呈现指标为提交侧代理 | `stress`/D50 回放/检索/S 规模与正式 20 轮结果列为拟议任务；不把未测当达标 |
| 离线依赖证据 | 工作区直接依赖无 HTTP/模型客户端；源码无 `std::net`/HTTP 客户端调用；`plugin-runner` 子进程 stdio 为 null；`Cargo.lock` 中 `rfd` 有两条独立传递链：`rfd`→`ashpd`→`async-net`/`url`/`zbus`（Linux 桌面系统门户/本地 IPC 集成）与 `rfd`→`js-sys`→`tokio`（Wasm/JS 目标依赖）；锁文件关系不等同于所有平台的实际运行时路径 | 结论只表述为“离线接入路径不依赖 HTTP/模型客户端、应用无外发行为且可核对证据”，不宣称整个依赖图零网络相关 crate；系统门户等传递依赖单列说明并按目标平台记录 |
| 尚不存在（4da4221 基线） | 独立 `easytopo` 可执行文件、首次导入预览/确认与差异预览、证据追溯 UI/原始行查看、通用证据与信任等级、增强语义层、最小图草案展开器、业务台账/知识/网络服务、AI/SKILL/权限协议、`.etproj`/`topo-store`、正式性能达标报告 | 截至 4da4221 均不存在；D0 增量仅实现 `easytopo package check`（D0 可用，§8.2 D0.1，用法与样例见 [samples/open-parser/lldp/README.md](./samples/open-parser/lldp/README.md)），其余 `easytopo` 子命令与能力按 §8.2/§8.3 及之后任务实施；未实现项不得模拟或宣称已可用 |

**范围红线**：`.topo.json` 直读仍只认标准信息包 v1.0；最小图草案只在未来受管路径由宿主展开，不是新后缀、不能直接当 `.topo.json` 打开、不进入 v1.0 `.etplugin` 输出；现有 `.etplugin` 清单不得增加权限/SKILL/模型字段；所有解析结果（脚本、v1.0 插件、未来协议、AI 辅助）都走同一 `topo-core` 校验与同一提交边界。

### 8.2 首个开发增量 D0：可执行离线路径

**目标**：把用户自己写解析器的最小可执行路径一次收敛为“任意语言写 v1.0 标准包 → 本地校验与定位 → 修复后复查 → 现有桌面 `--file` 打开、布局与投影；失败不覆盖旧图”。本阶段不新增插件协议、不改 ABI、不新建第二套校验器。

**D0.1 `easytopo package check`**
- **模块落点**：新增 workspace 成员 `apps/easytopo`（package/bin 名 `easytopo`；`apps/easytopo/Cargo.toml`、`apps/easytopo/src/main.rs`，可将参数解析与退出码封装为 `src/check.rs` 便于集成测试）；依赖仅 `topo-core` 与 `serde_json`（及 workspace 既有依赖），不引入 HTTP/网络/模型客户端，不改 `crates/topo-core` 的校验与诊断实现；测试在 `apps/easytopo/tests/package_check.rs`，通过 `env!("CARGO_BIN_EXE_easytopo")` 调用实际二进制断言退出码、stdout/stderr、JSON 输出与输入文件不变。根 `Cargo.toml` 只增加该成员并同步 `Cargo.lock`。
- **用法**（严格按 02 §5.6.2，D0 只实现这一个子命令）：
  `easytopo package check <path> [--json] [--strict]`。
  从源码运行可用 `cargo run --locked -p easytopo -- package check <path> [--json] [--strict]`。`--json`、`--strict` 为无值布尔旗标（拒绝 `--strict=true`）；未知参数、缺少路径、多余位置参数写入用法到 stderr 并以退出码 `2` 结束。命令只读输入，不修改、重写或另存标准包。
- **判定与退出码**：
  - 读取文件后统一调用 `topo_core::validate_file`（等价于桌面直开路径的 `topo-core::validate_file`/`validate_bytes` 校验；不重写规则）。
  - `0`：`error_count == 0` 且（未带 `--strict` 或 `warning_count == 0`）（`ok:true`）。
  - `1`：内容不通过，`error_count > 0`（包括 `E_VERSION`、`E_JSON`、`E_SCHEMA`、`E_DUP`、`E_REF`、`E_GROUP`、`E_LAYER`、`E_ENDPOINT`、`E_LIMIT` 等），或带 `--strict` 且 `warning_count > 0`（`ok:false`）。
  - `2`：用法错误，或输入无法读取（不存在、无权限、是目录等）：不进入内容校验，使用 `E_IO`（无 `pointer`，`entry: stage=file-read,path=<路径>`）。`--json` 时仍向 stdout 输出一份 `ok:false` 文档并含该诊断，退出 `2`；stderr 不写结构化内容。
  - `--strict` 只改变 `ok` 与退出码：任何 `warning` 视为不通过（退出 `1`），不新增、删除或升级任何诊断，不改变 v1.0 宿主“只含 warning 的包仍可打开”的规则。
- **输出通道**：
  - 不带 `--json`：每条诊断一行 JSON（02 §6.2 字段，按输入次序，最多前 1,000 条详情）写 stdout；摘要 `errors=<n> warnings=<m>` 写 stderr（与 02 §1.5/§1.6.3 参考脚本一致）。
  - 带 `--json`：stdout 只输出**一份** UTF-8 JSON 文档（单根值、末尾一个 LF），字段固定为 `{"ok": bool, "summary": {...}, "diagnostics": [...]}`；`summary` 含 `total_count`、`omitted_count`、`error_count`、`warning_count`、`info_count`、`counts_by_code`（按码精确计数，覆盖全部诊断，包括被截断项）与 `error_summary`（无 error 为 `null`，否则 `<n> error(s); first <code> at <pointer 或 entry>: <message>`）；`diagnostics` 为按输入次序保留的最多前 1,000 条记录；`ok` 与退出码满足上条规则。stderr 不写结构化内容（仅用法错误写用法文本）。不在 `package check` 输出中新增实体计数等另一套字段，实体验证由期望文件与桌面显示承担（`preview` 属后续命令，02 §5.6.2）。
- **定位与截断**：`pointer` 为 RFC 6901 JSON Pointer（数组从 0 起），根指针合法取空串 `""`（是存在的合法值，不得当作缺失而省略）；`line`/`column` 从 1 起并直接沿用 `topo-core` 解析跨距；`entry`/`entity_id` 原样保留，不重新推断。截断时 `diagnostics.len() <= 1,000`、`omitted_count = total_count - len(diagnostics)`；`total_count`、各严重级计数、`counts_by_code` 与 `error_summary` 对全部诊断精确，`error_summary` 独立保留首条 error（即使其详情已被截断）。
- **确定性**：同一输入字节与参数产生相同 stdout、stderr 与退出码；无时间戳、无随机排序、无输入文件改写、无额外临时/缓存文件；`counts_by_code` 按码稳定序列化。不联网、不自动安装依赖。

**D0.2 LLDP 双向 CSV 参考转换器与期望文件**
- **模块落点**：`samples/open-parser/lldp/`：
  - `README.md`：用法、期望值、错误案例与复制方式；
  - `lldp_neighbors.csv`：02 §1.2 的合成双行 CSV（第 2/3 行互为反向 LLDP 邻居）；
  - `lldp_to_package.py`：**原样复用** 02 §1.3 已验证脚本（仅 Python 3 标准库；`python3 -B` 运行，不写 `__pycache__`；不用 `assert`，`python3 -O` 下行为一致）；不另写第三份实现；
  - `expected/campus-lldp.topo.json`：期望标准包，必须与 02 §1.4 代码块逐字节一致（UTF-8 无 BOM、2 空格缩进、单个末尾 LF；**1,303 字节、65 行、SHA-256 `314a9b3dddc02f4ea4d874e3b29ddb304fc25c1bc2dcdf4ad1a6af0e49afef5a`**）。**1,303 字节只是该示例输出的约束，不是所有解析器的通用要求**；
  - `expected/duplicate-sources.topo.json`：追加重复两行后的期望包（仍 2/2/1，链路 ID 不变，`sources` 4 条，行号 2–5）；
  - `expected/parallel.topo.json`：追加第二组端口对后的期望包（2 设备/4 端口/2 链路，两条链路 ID 不同，第二条为 `lldp-e4eb31764fde6167`）；
  - `expected/port-id-conflict.topo.json`：`GE0/0/1`、`GE0_0_1`、`GE0_0_1.2` 冲突输入按 02 §1.6.5 规则得到的期望包（端口 ID 依次为 `ACC-01:GE0_0_1`、`ACC-01:GE0_0_1.2`、`ACC-01:GE0_0_1.2.2`、`CORE-01:GE1_0_1`，与输入行顺序无关）；
  - `expected/broken-target.topo.json`：诊断夹具（不是转换器输出）：把期望包 `links[0].target_port` 改为 `CORE-01:GE9_9_9`，用于复现 `E_REF`（`/links/0/target_port`、`entry: CORE-01:GE9_9_9`、`entity_id: lldp-556ab3c7ff21893d`）与派生 `W_ISOLATED`（`/nodes/1`、`entry: links=0`、`entity_id: CORE-01`）；具体 `line`/`column` 等定位值以 02 §6.4 为准（`E_REF` 行 38 列 22、`W_ISOLATED` 行 13 列 5）。
- **用法**：
  `python3 -B samples/open-parser/lldp/lldp_to_package.py samples/open-parser/lldp/lldp_neighbors.csv <output.topo.json>`
  随后 `easytopo package check <output.topo.json> --json` 验证。转换器保持 02 §1.2 的归一规则：实际分配端口 ID 后按无序端点对归并双向记录、链路 ID 为 `lldp-`+`sha256(first+"\n"+second)` 前 16 位、按 ID 排序输出、证据写入 `org.easytopo.evidence`、临时文件 + `os.replace` 原子写出、任何失败保留旧输出并清理 `.lldp-*.tmp`、所有错误向 stderr 输出一行 JSON 诊断并以退出码 `2` 结束且无 traceback。
- **错误与边界**（按 02 §1.6.6）：同一行同一端口自连 `P_SELF_ENDPOINT`（`line: 2`、`entry: <输入文件名>`）；同设备不同端口合法，仅由校验器给 `W_LOOP`；`P_EMPTY_INPUT`、`P_MISSING_HEADER`、`P_INVALID_ROW`、`P_CSV`、`P_DECODE`、`P_INPUT_IO`、`P_OUTPUT_IO`、`P_USAGE`、`P_INVALID_ID`（输入行阶段有 `line`+字段名；净化分配超长时无 `line`、`entry` 为 `设备:端口名`，见 02 §6.3.3）。

**D0.3 用户流程、桌面直开与失败保留回归**
- **真实用户流程**：生成 `campus-lldp.topo.json` → `easytopo package check` 给出诊断（`broken-target` 时退出 1 并指向 `/links/0/target_port`）→ 修改输入/包 → 复查退出 0 → `cargo run --locked -p desktop -- --file <绝对路径>`（不依赖网络与 GPU）→ 经现有 `pipeline.rs` 校验、`topo-layout` 布局、`topo-render` 场景与拾取，显示 2 台设备 `ACC-01`/`CORE-01`、2 个端口、1 条物理链路；不新建第二套校验器、不改桌面入口、不改 `.etplugin` ABI。
- **测试落点**：
  - `apps/desktop/tests/open_parser_flow.rs`（新增集成测试，自动断言）：用 `desktop::pipeline::load_pipeline`/`load_pipeline_bytes`/`load_pipeline_cancellable` 加载 `expected/campus-lldp.topo.json`，断言快照 `2/2/1`、布局为两节点产生有效坐标、场景包含两节点与一条链路并可经 `topo-render` 定位/拾取；加载 `broken-target.topo.json` 返回 `LoadFailure::Diagnostics`，含 `E_REF` 与 `/links/0/target_port`，不产生半张图；修复回写后再加载成功。桌面窗口的肉眼检查（画布 2/2/1 与端点标签）作为人工走查单独记录，不与自动断言混同。
  - `apps/desktop/src/app.rs` 单元测试（沿用既有 `failed_or_cancelled_plugin_run_preserves_current_scene` 的夹具方式）：先打开有效包，再走同一直开加载路径注入读取/校验失败，断言当前快照、场景、选择与可编辑状态保留，旧图可继续操作与保存，无迟到结果覆盖；错误遮罩显示期间交互被阻断，先通过 `DismissLoadError` 关闭遮罩后恢复交互（搜索、拖动与保存）。
  - 现有插件回归保持不变：`cargo test -p plugin-runner --test sample_e2e --locked --offline`、`cargo test -p topo-plugin --all-targets --locked --offline`、`cargo test -p desktop --test plugin_flow --locked --offline`，确认双表与 dump 字节一致、2/2/1、`phy-2` `down` 且与 `expected.topo.json` 归一一致。
- **D0 验收用例（均为可自动执行）**：
  1. `cargo test -p easytopo --test package_check --locked --offline` 通过；`easytopo package check samples/open-parser/lldp/expected/campus-lldp.topo.json --json` 退出 0，stdout 可解析为单个 JSON 文档，`ok:true`，`summary.total_count==0`。
  2. `broken-target.topo.json`：退出 1，`ok:false`，诊断同时含 `E_REF`（`pointer=/links/0/target_port`、`entry=CORE-01:GE9_9_9`、`entity_id=lldp-556ab3c7ff21893d`、`line=38`、`column=22`）与 `W_ISOLATED`（`pointer=/nodes/1`、`entry=links=0`、`entity_id=CORE-01`、`line=13`、`column=5`），`error_count=1`、`warning_count=1`；`error_summary` 指向 `E_REF`（定位值按 02 §6.4）。
  3. 15 个负例：循环 `fixtures/invalid/manifest.json` 全部 15 项，每项退出 1，主码/`pointer`/`entry`/`byte_offset` 与清单及 02 §6.4 一致；`--json` 输出单文档；`invalid-utf8.bin`/`bom.bin`/`multiple-roots.json` 等字节定位保持。
  4. 警告与 `--strict`：合法回环包（同设备不同端口）默认退出 0 且 `ok:true`、含 `W_LOOP`；加 `--strict` 退出 1 且 `ok:false`，两次运行诊断记录与计数完全一致；纯 error 包两种模式均退出 1。
  5. 截断与精确计数：构造 >1,000 条诊断的包（如大量孤立节点/警告，或含 error 的合成包），`diagnostics.len()==1000`、`omitted_count==total_count-1000`、各级计数与 `counts_by_code` 精确、`error_summary` 保留首条 error。
  6. E_IO 与用法：不存在路径、目录、无权限路径退出 2；`--json` 时 stdout 为 `ok:false` 单文档且含 `E_IO`（无 `pointer`、`entry` 以 `stage=file-read,path=` 起始），stderr 无结构化内容；未知参数、`--strict=true`、缺路径、多位置参数退出 2 并写用法到 stderr；输入文件哈希前后不变，未产生额外文件。
  7. 转换器：主样例与 `expected/campus-lldp.topo.json` `cmp` 逐字节一致并复核 1,303 字节/SHA-256；重复行、并行边 2/4/2、净化冲突三变体与对应期望文件一致，连续运行两次逐字节相同；同端口自连/空输入/坏行/坏 CSV/非法 UTF-8/缺输入/坏输出目录分别返回 02 §1.6.6 的 `P_*` 与退出 2，失败时既有输出文件字节不变且无 `.lldp-*.tmp`；`python3 -O` 与正常模式一致。
  8. 桌面：`open_parser_flow` 与 app 失败保留测试通过（自动断言）；在有无加速图形桌面的环境运行 `desktop -- --file <期望包绝对路径>` 做人工桌面走查，画布显示 2/2/1 且链路两端为 `ACC-01:GE0_0_48` 与 `CORE-01:GE1_0_1`（证据面板跳转属 D2.2，不在 D0 声称）；失败加载不替换旧图。自动断言与人工桌面走查分开记录，人工走查不得冒充自动断言。
  9. 兼容：现有 `topo-core` 校验/数通测试、插件回归全部通过；`.etplugin` 清单仍恰好 8 字段、`et_v1` 仍 7 函数、九错误码与限额不变；§2.2 Schema 与 `contracts/information-package-1.0.schema.json` 仍逐字节一致。

**D0 范围外（另列后续）**：首次导入预览/确认、差异预览与原子更新（D1.2）；最小图草案展开（D1.1）；证据追溯与原始行跳转（D2.1/D2.2）；其余 CLI 命令 `easytopo package preview|diff|trace` 与 `easytopo parser install|run|list|activate|rollback|test`（D1.3/D1.4/D2.3）；增强语义、业务台账/知识、网络服务、方案视图、业务查询、影响分析（D3/D4）；AI/SKILL/权限（D5）；正式性能与持久化恢复（D6）。D0 不执行这些能力，也不把它们的验收标为通过。

### 8.3 后续阶段任务 D1–D6

各阶段的任务依赖、失败保护与退出条件如下。所有新阶段都必须保持 D0 的校验路径与 v1.0 兼容回归通过；任何阶段失败时保留上一已验证快照/工程，丢弃暂存，不写回源包。

#### D1 草案、导入预览与差异

| 任务 | 范围与可实施接口 | 依赖 | 失败保护/回退 | 验收与退出证据 | 尚未具备的前置 |
|---|---|---|---|---|---|
| D1.1 | 最小图草案编译器与回映：`crates/topo-core/src/draft.rs`（或 `topo_core::draft`）提供 `compile_draft`（草案解码/结构/引用/ID 检查、默认补全、确定性 ID 派生、层推导、`W_DRAFT_DEFAULT_LAYER` 仅孤立设备、按 ID 排序并经既有 `validate_bytes` 复验）与 `map_standard_diagnostic(&OriginIndex, &Diagnostic) -> {draft_pointers, unmapped_reason}`（`OriginIndex` 须能从展开后标准包的下标追溯回对应实体 ID，不得只记位置而丢失 ID）；规则仅按 02 §4.3/§4.3.1/§4.3.2 | 4da4221 `topo-core`；D0.1 校验语义 | 草案层重复 ID（含派生/显式碰撞）一次报 `E_DUP`，不进入标准复验，不重复上报；草案不写入 `.topo.json` 直开路径与 v1.0 插件输出；失败不产生标准包 | `cargo test -p topo-core --test draft_contract --locked --offline`：T17 全部规则（派生 ID 复算、`from=B,to=A` 的 `both` 映射 `source→/to`、`target→/from`、`forward` 原样、多来源逐条、无法定位；标准复验层可达结构错误（如显式 `layers: []` 的 `E_SCHEMA`）回映）；现有 `package_contract` 通过 | 02 §4 已定型；无展开器实现；需先约定 `OriginIndex` 内部结构（不暴露为新协议） |
| D1.2 | 首次导入预览、确认与重导入差异：`crates/topo-core/src/diff.rs`（按 `(kind,id)` 计算新增/删除/修改/冲突，`both` 端点互换等价、`forward` 反转计变更）+ `apps/desktop/src/app/` 预览/确认状态 + `apps/desktop/tests/import_flow.rs`；预览展示实体计数、警告、目标网络与替换摘要；未确认不替换；确认后原子切换并支持撤销 | D0.3；D1.1（仅草案入口需要） | 取消/失败/窗口关闭保留旧图与旧编排；迟到结果按请求序号作废；跨 `network_id` 只允许新建；删除对象清理选中/过滤/折叠引用规则按 §4.3；不覆盖未保存编辑（沿用现有保存/放弃/取消提示） | `import_flow` 测试：预览前无切换、确认后原子切换、取消保留、同包差异 0/0/0、修改/删除/改端点预览与冲突、撤销恢复事实与编辑、失败注入保留旧图；验收对应 R1-AC-01/03/08、R7-AC-05 | 需确定预览/确认的界面状态与“更新当前网络”入口交互；不依赖 `.etproj`（会话内实现），持久化见 D6.4 |
| D1.3 | 只读 CLI 补全：在 `apps/easytopo` 实现 `easytopo package preview <file> [--json] [--network <id>]` 与 `easytopo package diff <old> <new> [--json]`，按 02 §5.6.2 的输出与退出码（预览/差异复用 D1.2 逻辑，不建第二套比较器） | D0.1；D1.2 | 输入不可读 E_IO 退出 2；内容错误退出 1；不修改输入文件；与桌面同一结果 | `apps/easytopo/tests/package_cli.rs`：JSON 单文档、预览计数/警告、diff 计数与冲突、退出码 0/1/2、确定性 | 02 §5.6.2 已定语法；当前无命令实现；需确认预览输出字段与 `package check` 分离 |
| D1.4 | `parser` CLI 封装：`easytopo parser install/run/list/activate/rollback/test` 复用现有 `topo-plugin` 登记与 `plugin-runner`，不另建运行器/协议；`parser run` 按 02 §5.6.2 九码映射（含输出复验底层 `E_CANCEL`>`E_LIMIT`>`E_ABI`）与 `--json` 单文档 | D0.1；4da4221 `.etplugin` 运行器 | 安装不执行；同 id+version 摘要冲突拒绝；失败/取消/超时丢弃暂存；不改变 v1.0 清单/ABI/限额；找不到 `plugin-runner` 报 `E_PROCESS`（退出 4） | `apps/easytopo/tests/parser_cli.rs`：示例插件安装/列表/激活/回退/运行/测试，双表与 dump 等价；退出码映射；现有 `sample_e2e`/`plugin_flow` 回归 | 当前无 `easytopo` 可执行文件；`parser test --fixtures` 夹具目录契约需按 02 定义；不能把内部 `plugin-runner --job-dir` 当用户入口 |

**D1 阻塞与阶段退出**：D1.2 与 D1.4 可并行（均只依赖 D0.1/D0.3）；D1.3 依赖 D1.2；D1.1 独立于界面预览，但草案进入预览须在 D1.2 完成之后。D1 退出证据为上述测试通过 + 现有 A01/A02/A05–A07/A10 回归通过 + `.etplugin` v1.0 回归通过；若界面预览无法在保持旧图不变的前提下原子切换，停止并回到 03 的状态机评审，不得以直接切换降级。

#### D2 证据、信任等级与增强语义诊断

| 任务 | 范围与可实施接口 | 依赖 | 失败保护/回退 | 验收与退出证据 | 尚未具备的前置 |
|---|---|---|---|---|---|
| D2.1 | 证据与增强语义层：在 `crates/topo-core/src/semantic/` 增加只读提取与校验接口（建议 `extract_evidence(&Snapshot)`、`evaluate_extensions(&Snapshot, Option<&InputSnapshotRef>) -> SemanticReport`；不改变 `Snapshot` 与标准校验）：证据索引、四类信任等级（宿主校验证据/解析器声明/宿主默认或派生/缺失）、冲突列表、`W_NO_EVIDENCE`、`W_EXTENSION_REF` 及隔离结果；宿主校验只对 `.etplugin` 现有只读输入快照可验证的条目名/大小/摘要生效，不改变 ABI | 4da4221 `topo-core`/`topo-plugin` 只读快照；D0.1 | 标准校验失败仍按 `E_*` 拒绝整包；扩展引用失效仅 warning 并隔离，基础图保留；未知命名空间/形状不可识别原样保留且不报 `W_EXTENSION_REF`；缺省扩展不产生诊断；`confirmed` 无来源仅标“无来源声明”不升级为事实；冲突不静默选边 | `cargo test -p topo-core --test semantics_contract --locked --offline`：02 §8.7.3 反例、§3.11 证据示例、`W_NO_EVIDENCE` 触发/不触发边界、`W_EXTENSION_REF` pointer/entry/entity_id、冲突保留、未知扩展保留；`cargo test -p topo-plugin --all-targets --locked --offline` 回归 | 02 §3.11/§6.3.3/§8.7 已定型；需确定 `InputSnapshotRef` 只读核对接口（不改变 `et_v1`）；无通用证据 UI |
| D2.2 | 证据追溯交互：`apps/desktop/src/app/workbench/inspector.rs` 扩展 + 新证据/原始行查看组件；图元→证据、证据→原始行、原始行→贡献图元三类跳转；候选/已证实、假设数据、单侧证据、信任等级、宿主默认/派生标签；冲突并列；源路径只解析到本次只读快照或用户显式选择的源根内，禁止按包内字符串读任意路径 | D2.1；D0.2/D1.2 | 源文件不可用/行号越界显示“无法定位/来源未声明”，不伪造证据；候选不进入“仅已证实”；失效引用隔离后不参与查询；UI 失败不改变当前图 | 桌面测试/走查（截图与状态断言）：LLDP 包链路证据指向第 2/3 行并可正反跳转；冲突并列；无来源/缺失标签；信任等级只对宿主核对过的显示“已校验来源”；候选样式与过滤；越界路径不读取 | 无网页/原始文件查看器；需确定只读快照保留与用户源根选择；不能用包内路径直接打开宿主任意文件 |
| D2.3 | 只读 CLI `package trace`：`easytopo package trace <file> --pointer <p>` 或 `--id <entity-id>`，按 02 §5.6.2 输出证据来源与候选声明（无证据退出 0 且 `sources:[]`；无效指针/参数退出 2；`E_IO` 退出 2）；复用 D2.1 索引与 D2.2 定位逻辑 | D0.1；D2.1；D2.2 | 只读，不改输入；无证据不报错；无效参数按 02 退出 | `apps/easytopo/tests/trace_cli.rs`：LLDP 证据、§8.7 服务引用、缺失、无效指针/参数、`--json` 单文档与退出码 | 当前无 `trace` 命令；证据语义未实现；与 D1.3 共用 CLI 参数解析 |

**D2 阻塞与阶段退出**：D2.2 与 D2.3 依赖 D2.1；D2.3 还依赖 D2.2 的定位规则。D2 退出证据为语义契约测试 + 证据 UI/CLI 测试 + 既有 A01/A02 与插件诊断回归；R3-AC-03/05/06/08 与 R1-AC-02 进入可验收状态。宿主校验不得改写既有 `.etplugin` 输入快照或运行器协议；若无法在不改 ABI 的前提下核对，只标“解析器声明，未校验”。

#### D3 知识台账、网络服务与华为数通方案

| 任务 | 范围与可实施接口 | 依赖 | 失败保护/回退 | 验收与退出证据 | 尚未具备的前置 |
|---|---|---|---|---|---|
| D3.1 | 业务台账/用户知识与路径前置：`crates/topo-core/src/knowledge.rs`（解析 `easytopo.ledger.v1`/`easytopo.knowledge.v1`、版本不可变、作用域、`[start,end)` 左闭右开、冲突待决、人工校正保留原值/校正值/作者/时间、规则只可声明识别口径、显式重算只重算受影响部分；文件 ≤16 MiB、深度 ≤32）+ 宿主加载/保存与重算入口（`apps/desktop`）；新增 `fixtures/open-parser/warehouse-wlan-demo.topo.json`（与 02 §8.3 逐字节一致，5/14/8）与独立带 `observed_at` 变体夹具、台账/知识夹具 | D2.1；D0.3 | 格式/版本/重复键/超限加载失败保留上次已加载版本与结论，不改图与标准校验；缺采集时间或生效时间不得猜最新，标“时间未知，需确认”；冲突不静默选边；规则声明事实/在线/可达判无效并忽略；旧台账不覆盖人工校正 | `cargo test -p topo-core --test knowledge_contract --locked --offline` + 宿主测试：R4-AC-05/06/07、§8.7.3 冲突/无效规则/加载失败反例、`T=end` 不生效、站点 A/B 隔离、旧快照重放、显式重算对照、v4 不自动改写旧结论 | 02 §8.7.2 格式已定型；宿主持久化/UI 未实现；是否入 `.etproj` 待 D6.4，但本任务用会话内/文件加载即可验收 |
| D3.2 | 网络服务 `network_services` 与“已配置，活跃性未验证”：`crates/topo-core/src/semantic/service.rs` 作用域键 `(scope.kind,scope.id,kind,name)` + `id`、绑定校验、`activity_evidence` 有效性判定、唯一允许措辞“已配置，活跃性未验证”、补采项、同服务双向索引；与 D2.1 的 `W_EXTENSION_REF` 隔离 | D2.1；D3.1（时间/作用域） | 形状不可识别原样保留不报 `W_EXTENSION_REF`；缺省不解释不产生诊断；无效活跃证据（缺省/空/assumed/非法 kind/缺 source）不得当作活跃；同名跨作用域不合并、不共享证据、不误报冲突；标准校验结果不变 | `crates/topo-core/tests/service_contract.rs` + 宿主测试：§8.7.1 最小包标准校验 0 error；§8.7.3 悬空/归属错误/域名作用域/同名不同作用域/缺活跃证据；措辞断言无“业务在线/在线/活跃”；R4-AC-02 及其 §11.1 降级场景 | 依赖 D3.1 时间/作用域；当前 `topo-core` 只保留扩展外层；网络服务视图/查询 UI 需实现 |
| D3.3 | 华为数通五类方案视图与误判反例：复用 `datacom` 词表/样例（`fixtures/sample/{branch-ha,evpn-fabric,provider-wan,…}` 与 `samples/`），在 `crates/topo-core/src/datacom/` 或宿主投影层输出方案/角色/层证据、缺口与误判反例；界面视图在 `apps/desktop/src/app/workbench/`，只基于显式声明/证据，不把图结构分类写回方案字段，不按名称/SSID/VLAN 猜 | D3.1/D3.2（声明/证据基础）；4da4221 datacom 词表 | 缺证据输出“未知/待补采”，不以成功样式显示；未知值保留原值；不将配置存在提升为在线；不改变现有布局/渲染事实字段 | 方案契约/界面测试：R4-AC-01 五类方案（园区/广域 MPLS VPN/EVPN VXLAN/WLAN/安全边界）从显式声明到视图的追溯；R4-AC-09 五类误判反例（星型无角色、VPN 无路由、EVPN 无 VNI 路由、AP 在线无会话、策略无命中）；现有 `datacom_contract`/样例回归 | 厂商型号/版本/特性验证矩阵未建（不阻塞通用视图）；五类夹具需按 02/01 整理；当前无方案视图 UI |

**D3 阻塞与阶段退出**：D3.1 是 D3.2 与 D4 的时间/作用域前置；D3.3 可与 D3.2 并行，但不得在方案视图中把网络服务配置状态显示为在线。退出证据为上述契约/界面测试 + 标准校验无回归 + 夹具原值未改写（尤其 `warehouse-wlan-demo` 5/14/8 与 `wms-l3` 原值）。若台账/知识格式需变更，必须回到 02 §8.7 修订，不在 Spec 另立字段。

#### D4 业务双向定位与故障影响（R4/R5）

| 任务 | 范围与可实施接口 | 依赖 | 失败保护/回退 | 验收与退出证据 | 尚未具备的前置 |
|---|---|---|---|---|---|
| D4.1 | 业务双向查询：`crates/topo-core/src/service_query.rs`（或 `semantic/query.rs`）+ 桌面查询入口：业务→设备/端口/链路、设备/端口/链路→业务；`svc-wms` 的 `bearers` 仅作为**候选承载资源集合**（数组顺序仅稳定展示，不表示跳序/有向路径/流量方向）；`wms-l3` 仅 `WMS-SRV-01:eth0 → CORE-01:GE0_0_10` 的 `forward`；`supports` 跨层不重复计跳；`forwarding_mode:"unknown"` 时隧道/本地候选集合分列（`ac-agg` 仅隧道候选集合）；`capwap-ctrl` 控制依赖单列；无映射显示“未映射业务未知”不显示“无影响” | D3.1；D3.2；D2.1；`fixtures/open-parser/warehouse-wlan-demo.topo.json` | 不把候选集合/`supports`/数组顺序当有向路径、正向可达或回程；不得翻转 `wms-l3` 端点、改 `both` 或虚构链路；无业务映射显示未知；不改写原包 JSON | `crates/topo-core/tests/service_query_contract.rs` + 桌面查询测试：R4-AC-03/04/08、§8.6 查询路径、`bearers` 顺序不参与、同段去重、隧道/本地候选集合、无映射、控制/数据分离；断言无“正向可达/完整回程/所有流量经 AC”结论 | 业务语义扩展仍为拟议；依赖 D3 时间/作用域/网络服务；WMS 数据全为合成假设；无业务查询 UI |
| D4.2 | 故障影响与边界：扩展现有 `apps/desktop/src/analysis.rs`、`analysis/incident_support.rs` 与 `app/workbench/incident.rs`，接入 D2/D3 语义证据；输出事实/推断/未知分层、容量上界（存活成员标称和，非实测）、冗余语境按 `(group_id,scope)`、控制链路不扩散、反事实注入显式标注、未知状态不推断、边界外标“未评估”、业务候选仅限已声明映射与候选集合 | D4.1；D3.2；既有事故分析 | 不声称实际流量/正向可达/完整回程/现网中断；不把 `bearers` 顺序或 `supports` 当跳数；不按成员序号/名称推流量；不强行配对歧义冗余组；反事实不写成实测；失败保留原分析视图 | 事故分析测试：R5-AC-01/02/03/05/06/08/09（WMS 假设包 + 独立反事实/未知夹具 + 控制链路故障），断言“已证实/包内声明（无来源）/推断/未知/反事实”标签、容量上界 10 Gbps、无“WMS 中断/完全冗余丢失”、控制链路只提示两端与控制面、范围不放大、未评估/缺口列表 | 现有控制面不扩散可复用；业务影响/容量/未知为拟议；`bypass_candidates` 等现有边界不得放宽；缺 LACP/流量/STA/应用证据必须保持未知 |
| D4.3 | 候选原因排序与证据追溯联动：新增 `apps/desktop/src/analysis/incident_candidates.rs`（或工作台候选面板逻辑）：按 01 §8.3 排序（有来源/包内声明且在候选承载关联上的变化优先且注明“可能因素，未证实因果”；待补采项与范围外项其次；未知不得排成已确认根因），列出补采项及其对结论的影响；联动 D2.2 证据跳转 | D4.2；D2.2 | 无来源包内声明不得升级为有来源事实；推断/容量上界/反事实不得写成实测；不自动确认根因；证据不可用标未知 | 候选原因测试：R5-AC-04/07/10；断言排序与标签、`trunk-m2` 来源行可定位、`trunk-m1`/`ac-agg` 标“包内声明（无来源）”、`forwarding_mode_config`/`traffic_counters`/`role_assignment_evidence`/方向回程缺口为待补采且说明影响；证据跳转与 `evidence.sources` 定位 | 依赖 D4.2 与 D2.2；业务映射可能不完整，候选列表不得暗示已确认影响；WMS 案例为合成假设 |

**D4 阻塞与阶段退出**：D4.1 依赖 D3.1/D3.2；D4.2 依赖 D4.1；D4.3 依赖 D4.2 与 D2.2。退出证据为 R4-AC-03/04/08 与 R5 全部 10 条测试/走查通过，且不改写 WMS 包原值（5/14/8、`wms-l3` forward、`bearers` 原顺序）。若证据不足，结论必须停在候选/未知并列出补采，不得为通过验收而翻转端点、改 `both` 或虚构链路。

#### D5 可选 AI/SKILL、默认离线与权限隐私（R6）

> 本阶段全部为【拟议】且**不得**写入 `.etplugin` v1.0 清单、`et_v1` ABI 或标准包必填字段。任何模型/权限能力只在经评审的新协议版本中出现；v1.0 及 D0–D4 的纯代码路径不依赖本阶段。

| 任务 | 范围与可实施接口 | 依赖 | 失败保护/回退 | 验收与退出证据 | 尚未具备的前置 |
|---|---|---|---|---|---|
| D5.1 | 宿主模型配置与代理：新增纯契约 crate `crates/topo-ai`（配置解析/默认值校验、脱敏规则、`candidate_claims/v1` 结构校验、审计记录类型）与宿主适配层 `apps/desktop/src/model_proxy/`（HTTP 客户端只在宿主层且按需引入；`model_proxy` 字段按 02 §7.2：`enabled:false`、`data_policy.allow_external:false`、`api_key_ref`、`base_url`、`model`、`params`）；密钥只存 OS 凭据存储或受保护配置（无钥匙串时明确警告/拒绝保存）；默认关闭、离线不发起请求、超时/鉴权/限流/非法输出有界失败、旧图保留 | D0.3；安全/依赖评审 | 默认无任何网络调用（未启用时测试断言 0 请求）；配置/密钥不写入标准包、日志、导出、插件环境或 job 目录；公网需显式开启并逐任务确认；模型故障不提交半成品；代码路径始终可用 | `cargo test -p topo-ai --locked --offline`（配置/校验/脱敏/候选 schema/审计）+ 宿主 mock 传输测试：R6-AC-01/02/05、§7.9 密钥隔离/离线降级/必需 AI 缺失/调用限额/错误分类；扫描日志/导出/包/环境无明文 Key；`R1-AC-07` 离线代码回退（与 D5.2/D5.3 联动）；现有 D0–D4 测试回归 | 安全/合规评审；是否允许新增 HTTP 依赖需单独评审（不进入 D0 依赖）；平台凭据存储验证；02 §7 已定语义，但宿主实现为拟议 |
| D5.2 | SKILL、外发授权、脱敏、候选与审计：`crates/topo-ai` 增加 SKILL 读取/摘要/注入规则（仅未来协议包；v1.0 两文件 ZIP 不可携带 SKILL）、数据类别授权与预览、`data_policy.allow_external` 策略、外发前脱敏（口令/令牌/私钥/SNMP community 等，值替换 `[REDACTED]` 并显示数量）、`candidate_claims/v1` 校验（禁止 `confirmed`、校验 `evidence_refs` 存在性与范围、拒绝未知 ID）、候选声明只能写 `state:"candidate"`、审计（不含 Key/完整请求正文，可查看/清除，不外传） | D5.1 | 用户拒绝即不发送；仅本次/记住同一解析器版本与授权类别；换模型/扩类别重新授权；模型非法输出/伪造证据丢弃且不写入包；SKILL 不覆盖宿主固定安全约束；不产生密钥泄露；无遥测 | `cargo test -p topo-ai` + 宿主授权/审计测试：R6-AC-03/04/06/08、R1-AC-07 拒绝授权路径；含口令/私钥样例输入预览与脱敏断言；候选 claim 不进入事实统计/“仅已证实”；越权读取未授权条目/密钥请求被拒并记录；审计字段完整且无秘密 | 02 §7.3–§7.7 已定语义；未来协议尚未立项；需安全评审与隐私 UX 确认；无现成 SKILL 加载器/审计存储 |
| D5.3 | 增强型协议权限、升级重确认与撤销：按 02 §5.8/§7 与 01 §9.6 定义**新协议版本**（新清单版本/新导入名或独立清单，非 v1.0）：权限类别（读取条目/模型代理/SKILL/任务私有输出）默认最小、`network` 必须 `false`、安装展示；升级新增权限必须重新同意，拒绝保持旧版；撤销后后续任务失效、运行中任务按既定策略终止或完成；隐私保留/清理/去标识策略；不得获得任意文件/网络/宿主密钥权限 | D5.1；D5.2；独立协议评审 | 不改写 v1.0 八字段清单/七函数 ABI/限额/错误码；v1.0 插件仍可安装运行；未授权能力不生效；权限升级被拒时旧版本继续可用；协议不兼容时关闭式拒绝 | 新协议契约/模拟清单测试：R6-AC-07、R1-AC-07、R2-AC-07 权限部分；伪造新增权限字段的 v1.0 清单仍报 `E_MANIFEST`；升级拒绝/回退/撤销测试；隐私审计清除；现有 v1.0 测试全量回归 | 安全/合规评审、协议版本号与承载形式决策、跨平台隔离与内存监护验证（D6.2 联动）；不得在 v1.0 清单偷加 `permissions`/`skill`/`ai_proxy` |

**D5 阻塞与阶段退出**：D5.1→D5.2→D5.3 严格依赖；D5 任意子任务失败不得影响 D0–D4 的代码路径与 v1.0 插件回归。退出证据为 R6 全部 8 条 + R1-AC-07 用例和 v1.0 兼容回归；若安全评审未通过，保持默认关闭并停止在 D5.1 之前，不以“未实现”冒充通过。

#### D6 低资源门槛、性能与验证环境（R7/工程恢复）

| 任务 | 范围与可实施接口 | 依赖 | 失败保护/回退 | 验收与退出证据 | 尚未具备的前置 |
|---|---|---|---|---|---|
| D6.1 | 小规模 S（100/600/300）夹具与检索基准：扩展 `crates/topo-fixtures` 生成 S（确定性版本/种子/摘要），在 `apps/topo-bench` 增加可评审的 S 生成与 200 条固定查询（名称、稳定 ID、接口号、方案/角色、无结果）回放协议，记录提交到首条结果呈现 p50/p95/max 与样本数；不改现有 D3/D10 协议语义 | D0.3；4da4221 fixtures/bench 协议 | 夹具不可覆盖不同内容（沿用现有生成器行为）；失败/超时轮不剔除；不把提交侧代理当平台呈现；新子命令未评审前不对外宣称 | R7-AC-02：S 夹具 + 200 查询报告、p95 记录、无失败剔除、检索不阻塞画布；`cargo test -p topo-fixtures`/`topo-bench` 新增测试；现有 `fixtures/bench/manifest.json` 字节不变 | 当前 `replay` 默认/标准协议为 D3/D10，CLI 虽接受 D50 但仓库未入库 D50 夹具（运行期缺夹具）、`stress` 不存在、S 夹具未入库；需要基准协议评审（03 §8.3/01 §10.4） |
| D6.2 | D50 取消/资源与平台验证：扩展 `crates/topo-fixtures`/`apps/topo-bench` 支持 D50 生成与回放/取消观测（`stress` 为拟议子命令，未评审前不冒充现有）；在加载/布局/图块过程测取消反馈（目标 ≤100 ms）、峰值 RSS、降级点、旧图保留；按平台实测 `.etplugin` 1 GiB 子进程预算（Linux `RLIMIT_AS`/macOS 采样/Windows Job Object）并记录误杀率；未来增强协议限额单独验证 | D6.1（协议）；4da4221 限额实现；D5.3（若新协议） | 取消后不保留半成品/迟到提交；失败轮保留并报告；不改 v1.0 运行限额与 ABI；D50 失败不得影响小图打开 | R7-AC-03、R7-AC-06：D50 取消计时+峰值/降级记录+可打开另一小图；平台内存预算实测报告；现有 `sample_e2e`/`wasm_runner` 限额/取消回归；`fixtures/invalid`/超限回归 | 缺参考机/目标无 GPU 环境与 D50 回放扩展；`stress` 未实现；跨平台内存监护尚未按目标机实测；新协议预算为拟定 |
| D6.3 | 正式 D3/D10 基准与验证环境：使用现有 `topo-bench generate`/`replay` 按 §6（冷/暖各 20 轮、四条轨迹、每 50 ms 采样、p95 口径）产出正式报告；在关闭 3D 加速且无 GPU 直通的图形桌面/虚拟机完成离线全流程（LLDP 生成/校验/桌面直开、现有 `.etplugin` 双表/dump、以及已实现批次的预览/证据/查询/保存恢复），未实现项明确标待建；记录环境、版本、锁、特性、失败轮；核对参考机与目标机差异 | D0.3；D6.1/D6.2（如纳入 S/D50）；D6.4（保存恢复部分） | 不剔除失败/超时轮；不用离屏/提交代理代替平台呈现证据；不把 D50 探索结果伪装成达标；未完成项在报告标“待建/未测” | R7-AC-01、R7-AC-08：正式 20 轮报告（含失败轮）、D3/D10 门槛判定、无 GPU 环境记录与语义对照、跨机一致性（R1-AC-05 补证）；不改 §6 门槛数值 | 目标硬件/桌面/虚拟机未具备；现有报告不是正式 20 轮结论；`replay` 默认与标准协议仅 D3/D10，D50 缺仓库夹具；部分功能批次未实现时需按实现范围如实标注 |
| D6.4 | 工程持久化与恢复（独立工作流，开放解析器 D0 的非前置）：新增 `crates/topo-store`（SQLite 单文件、一致事务、单写者锁、恢复副本、原子替换/目录同步、迁移前备份、较新版本拒绝、`save`/`save_as` 身份切换与锁规则按 §4.3/§4.2），并接入桌面加载/保存/另存；保留现有“另存布局到 `.topo.json`”行为 | 03 存储设计；独立评审；新增依赖 | 保存失败保留旧基线与锁；冲突/较新版本/迁移失败不破坏原工程；恢复副本互不覆盖；不改变标准包与 v1.0 插件 | `cargo test -p topo-store --test recovery --locked --offline` + 桌面重开/保存/另存/恢复/版本拒绝测试：R7-AC-07 `.etproj` 部分、R7-AC-08 保存恢复部分；现有另存布局回归 | `crates/topo-store` 与 SQLite 依赖当前不存在；锁/恢复/迁移交互需评审；跨平台文件锁待验证；不阻塞 D0–D5 |
| D6.5 | 性能文档与口径同步：把 D6.1–D6.4 实测结果写回 §6/01 §10/03 §8.3 的报告入口，明确已测/未测与代理指标边界；只在有 20 轮原始数据时更新结论 | D6.1–D6.4 | 无数据时只保留“待验证”，不以计划值替代实测；不修改既有强约束 | 报告与原始 JSONL 对照、失败轮保留、引用路径可复现 | 依赖实测；无参考机/目标环境不可宣称达标 |

**D6 阻塞与阶段退出**：D6.1（S/检索）与 D6.4（持久化恢复）可并行；D6.2 依赖 D6.1 的基准协议；D6.3 依赖 D0.3 与已实现批次（D1–D5 中纳入验收的部分），保存恢复部分依赖 D6.4；D6.5 依赖实测。任何未测项保持“未测/待验证”，不得以文档替代报告。R7-AC-01/02/03/08 只能在对应实测报告产出后标为通过；R7-AC-07 的 `.etproj` 部分依赖 D6.4。

### 8.4 接口落点、错误语义、数据生命周期与不变量

**实现落点与接口所有权**（字段/命令/诊断的唯一规范仍是 02；下表只确定代码归属，后续实现评审不得把新接口变成第二协议）：

| 能力 | 计划落点 | 入口/接口（语义） | 依据 |
|---|---|---|---|
| 标准包校验与诊断 | `crates/topo-core`（既有） | `validate_file`/`validate_bytes`、`Limits`、`Diagnostics`、`Diagnostic`、`DETAIL_RECORD_LIMIT` | §2.2、02 §6 |
| D0 校验 CLI | `apps/easytopo`（新增成员，bin `easytopo`） | `easytopo package check <path> [--json] [--strict]`；只封装参数、I/O、输出与退出码 | 02 §5.6.2 |
| D0 LLDP 参考转换器 | `samples/open-parser/lldp/` | `lldp_to_package.py <csv> <out.topo.json>` + `expected/*.topo.json` | 02 §1.2–§1.6 |
| 草案展开与回映 | `crates/topo-core/src/draft.rs` | `compile_draft`、`map_standard_diagnostic`/`OriginIndex`（`draft_pointers`、`unmapped_reason`；可从展开后下标追溯实体 ID） | 02 §4.3/§4.3.2 |
| 差异比较 | `crates/topo-core/src/diff.rs` | 按 `(kind,id)` 的差异记录与冲突分类；`both` 端点互换等价、`forward` 反转计变更 | 01 R1-AC-03、§7，02 §3.9 |
| 证据/语义层 | `crates/topo-core/src/semantic/` | 证据索引、信任等级、冲突、`W_NO_EVIDENCE`、`W_EXTENSION_REF`、网络服务索引与查询、业务候选集合；宿主只传入只读快照引用 | 02 §3.11/§6.3.3/§8.7，03 §5.4/§6.8 |
| 台账与用户知识 | `crates/topo-core/src/knowledge.rs` + 宿主加载/UI | `easytopo.ledger.v1`/`easytopo.knowledge.v1` 解析、版本/作用域/时间/冲突/校正/重算 | 02 §8.7.2，03 §6 |
| 宿主模型代理 | `crates/topo-ai`（纯契约）+ `apps/desktop/src/model_proxy/` | 配置、密钥引用、脱敏、`candidate_claims/v1`、SKILL、审计；默认关闭 | 02 §7，03 §7 |
| 基准扩展 | `crates/topo-fixtures`、`apps/topo-bench` | S 生成、200 条查询回放、D50 取消/资源观测；不改现有 D3/D10 协议语义；新命令/选项须评审 | §6、01 §10，03 §8.3 |
| 工程持久化 | `crates/topo-store` | `.etproj` 事务、锁、另存、恢复、迁移与版本保护（独立工作流） | §4.3，03 §9 |

**错误语义汇总**（不新增第二套码表）：
- 标准包与插件输出：`E_*`/`W_*` 完全按 02 §6.3.1；D0 `package check` 的退出码只取 `0/1/2`，映射见 §8.2，`E_IO` 属输入读取失败（退出 2，不进入内容校验），`E_VERSION` 属内容不通过（退出 1）；`--strict` 不改变诊断集合。
- 解析器脚本诊断（仅 02 §1 参考脚本与未来受管运行）：`P_*` 仅供解析过程/脚本；v1.0 `.etplugin` 运行器顶层仍只有九个错误码（02 §6.3.2），示例插件实际发出的 `P_INVALID`/`P_UNMATCHED` 与其他脚本码不可混用；未知扩展/增强语义层只在 D2 之后以 `W_NO_EVIDENCE`/`W_EXTENSION_REF` 等 warning 出现，且不改变标准 `E_*` 拒绝规则。
- 草案层：`E_DUP`（重复 ID/派生碰撞）、`E_REF`（端点/设备引用缺失）、`W_DRAFT_DEFAULT_LAYER`（仅孤立设备默认层）按 02 §4/§6.3.3 在草案层报告并回映；标准复验层不再重复报告同一碰撞。
- 未来 AI 协议：`P_AI_*` 只在新协议中生效，v1.0 插件不产生、不处理；`P_DEPENDENCY_MISSING`/`P_PROTOCOL` 等仍仅是拟议，不写入 v1.0。

**数据生命周期（不变量与提交边界）**：
1. **校验路径**：字节输入（文件或插件 `emit` 缓冲）→ 大小上限 256 MiB 检查 → 严格解码（无 BOM、合法 UTF-8、单根、无重复键、有限数、深度 ≤64）→ 版本精确 `"1.0"`（版本错误优先）→ 结构与值域（Schema）→ 跨记录引用/组/层/端点/支撑 → 归一化不可变 `Snapshot` 与 `NetworkIndex`/可选 `Datacom` → 全部 error 通过才产生候选快照；任何阶段失败（含 `E_LIMIT`/`E_CANCEL`）返回 `Diagnostics`，不产生半成品。
2. **桌面提交**：候选快照/布局/场景在后台构建；主线程按会话、工程、任务代次与请求序号核验后在同一提交点切换快照、画面、命中与历史；失败/取消/新任务替代时旧工程、旧图、编辑状态保持可用（第 4.2 节）。选中态、预览与未确认手势不持久化。
3. **脚本直出与 D0 CLI**：转换器只读输入、临时文件+原子替换写出；失败保留旧输出、清理临时文件。`package check` 只读输入，打印诊断/汇总后退出，不创建或修改任何工程、缓存或输入文件；E_IO 不进入内容校验。
4. **插件路径**：安装只校验元数据并登记不执行；仅用户确认“开始解析”后由独立 `plugin-runner` 子进程执行；宿主提供只读输入快照与私有任务目录；输出先入暂存，经同一 `topo-core` 再校验与 error/取消检查后才可提交；任务结束清理临时目录，失败/取消/超时/trap/超限丢弃暂存；运行中任务锁定所选版本，禁用/切换只影响后续任务。
5. **草案路径**：仅在未来的受管/宿主展开入口接收；展开前草案层诊断，展开为 v1.0 后走同一校验与同一提交边界；草案不是磁盘直开格式，不进入 `.etplugin` v1.0 输出档，不作为 `.etproj` 之外的持久格式。
6. **证据/语义/知识**：均以只读方式读取标准包与宿主声明性输入；扩展数据不被改写；增强语义层只隔离失效引用并保留基础图，冲突待用户确认；台账/知识与网络服务是宿主侧或扩展声明，不写回采集包、不冒充采集事实；快照间不自动合并/取最新。
7. **持久化**：标准包不承载工程状态；`.etproj` 的保存/另存/恢复/迁移/版本保护按第 4.3 节与 D6.4；恢复副本、锁失败或较新版本拒绝时保留旧工程可读；开放解析器路径从不直接写 `.etproj`。

**硬不变量**：
- **OP-01 单一校验器与单一 Schema**：所有 `.topo.json`、插件输出、草案展开结果均调用 `crates/topo-core` 的统一校验；§2.2 Schema 与 `contracts/information-package-1.0.schema.json` 逐字节一致；新增 CLI 只是封装，不复制规则或诊断码。
- **OP-02 v1.0 契约冻结**：`.etplugin` 包仍只有 `manifest.json`+`parser.wasm` 两文件，清单仍恰好 8 字段，三项协议版本固定 `"1.0"`，`et_v1` 仍 7 函数，运行器仍 9 顶层错误码与既定限额/子进程边界；不得新增权限/SKILL/模型/草案字段；不得改变 `output_version` 或标准字段语义。
- **OP-03 插件生命周期**：安装不执行、匹配只读清单基本名；同 id 只激活一个版本；同 id+version 不同摘要拒绝覆盖；升级失败保留旧版；运行中锁定版本；禁用不删除；隐藏重试或静默切换禁止。
- **OP-04 语言无关与离线**：脚本路径不要求 SDK、ABI 或特定运行时；宿主只把产物当不可信输入校验；离线接入路径不依赖 HTTP/模型客户端、应用无外发请求；证据以依赖清单、源码检索与断网运行核对，系统门户等传递依赖单列说明，不宣称整图零网络相关 crate。
- **OP-05 草案确定性**：省略 `id` 的派生按 02 §4.3.1 的字节级规则可复算、与数组顺序无关；`both` 按无序端点归约、`forward` 保持源宿；回映按 `(kind,id)` 的实际来源字段，不按下标/位置，T17 反例（`from=B,to=A`）必须按 `source→/to`、`target→/from` 映射；派生/显式 ID 碰撞只在草案层报一次 `E_DUP`，不重复上报。
- **OP-06 扩展与语义分层**：未知扩展原样保留；标准未知字段严格 `E_SCHEMA`；扩展缺省不产生诊断；增强语义层只解释已识别扩展，`W_NO_EVIDENCE` 仅在显式 `state:"confirmed"` 且缺/空 `sources` 时触发，`W_EXTENSION_REF` 仅对已识别扩展中悬空/归属错误业务引用触发且不改变标准校验结果；失效引用隔离、基础图保留。
- **OP-07 信任等级不可混淆**：宿主校验证据、解析器声明证据、宿主默认/派生、缺失四类必须可区分；`.etplugin` 现有只读快照可核对的证据才可标“已校验来源”，其余标“解析器声明，未校验”；`candidate` 永不进入已证实事实/默认统计；源路径只在本次只读快照或用户明确选择的源根内解析，不按包内字符串读取任意外部路径。
- **OP-08 配置不等于在线**：`network_services` 仅表达 VPN/VRF 配置声明与绑定；无有效 `activity_evidence` 时唯一允许措辞是“已配置，活跃性未验证”并列出补采项；不得显示“业务在线/在线/活跃”；网络/站点/设备/实例同名不同作用域不合并、不共享证据、不误报跨域冲突；网络服务、应用业务、可达性三类结论不可互推。
- **OP-09 候选关联不等于路径/可达**：`bearers` 是候选承载资源关联集合，JSON 数组顺序仅稳定展示，不代表跳序/有向路径/流量方向；`supports` 不是邻接或跳数；`wms-l3` 等 `forward` 仅表示 `source→target`；缺数据时禁止暗示正向可达、完整回程或在线；不得通过翻转端点、改 `both` 或虚构链路补齐证据；控制链路只提示控制面风险，不扩散为数据面业务影响。
- **OP-10 失败不覆盖**：任何校验/解析/布局/场景/预览/保存失败、取消、超时、trap、超限、迟到结果或关闭窗口，都不得替换旧工程、旧快照、旧画面与命中；暂存丢弃；转换器旧输出保持且无临时残留；可重试后再确认差异。旧图仍可点击、编辑、保存，保存只读已提交工程。
- **OP-11 确定性与幂等**：相同输入重复运行转换器逐字节一致；同一 CSV 追加重复行不产生新实体/链路而保留全部来源；同一输入重复校验/归一得到相同结果；1,303 字节仅为 `campus-lldp.topo.json` 示例约束，不外推为所有解析器字节预算。
- **OP-12 隐私、密钥与网络**：AI 默认关闭、`data_policy.allow_external:false`、无用户显式授权不发送；Key 只在宿主凭据存储，不进解析器/包/日志/审计/导出/崩溃报告/插件环境；脱敏后仍需用户预览；审计不记录密钥与默认完整请求正文；不发送遥测；权限新增需重新确认、可撤销；这些能力只在新协议中，不进入 v1.0 清单/ABI。
- **OP-13 性能诚实**：§6 门槛与测试前提不变；失败/超时/未响应轮不剔除；提交侧代理不能冒充平台呈现达标；解析器阶段与宿主首屏分开报告；未测/未具备环境保持“待验证”，不得写入“已达标签”。
- **OP-14 存储兼容与恢复**：第 4.3 节 `.etproj` 策略有效；旧版迁移前备份，较新版本关闭式拒绝，保存/另存/恢复失败保留旧身份、旧路径、旧锁或原工程；恢复副本独立；标准包/扩展保存往返不丢未知扩展；开放解析器不改变工程存储格式。
- **OP-15 限额与有界失败**：标准包 256 MiB、深度 64、实体总额 2,000,000、详情 1,000 条（总数精确）、插件输出 256 MiB、诊断 1,000 条×8 KiB 等限额保持；超限明确失败并展示触达限额，禁止截断后以成功提交；`--json` 计数/`error_summary` 与截断规则按 02 §5.6.2。
- **OP-16 兼容回归**：既有 `fixtures/sample/*`、`fixtures/invalid/*`、`fixtures/bench/*`、`fixtures/sample/campus.topo.json`、`campus-dual-table` 双表/dump 与 §8 合成包原值不变；A01–A14、M0–M4、v1.0 `.etplugin` 测试、`package_contract`/`datacom_contract`/`sample_e2e`/`plugin_flow` 持续通过；任何新阶段失败不能回退 v1.0 契约。

### 8.5 R1–R7 全部 60 条 AC 的显式映射

下表覆盖 01 §4.5/§5.5/§6.6/§7.9/§8.5/§9.8/§10.6 的 **R1–R7 共 60 个唯一 AC 编号**（R1 8、R2 9、R3 8、R4 9、R5 10、R6 8、R7 8），每条映射到任务/阶段、依赖、验证方式与退出证据，并标明首个增量 D0 能否闭环。验收原文以 01 各节为准；`D5`/`D6` 的“后续”项不得在实现前标为通过。

| 编号 | 验收要点（原文见 01） | 任务（阶段） | 依赖 | 验证方式 | 退出证据 | D0 状态 |
|---|---|---|---|---|---|---|
| R1-AC-01 | LLDP 2/2/1；确认前不替换 | D0.1/D0.2/D0.3；D1.2 | D0 链；D1.2→D0.3 | CLI/data/desktop 管道断言；D1.2 预览确认/取消测试 | `campus-lldp.topo.json` + 日志 + 预览确认状态测试/截图 | 部分（校验+直开 2/2/1；预览确认待 D1.2） |
| R1-AC-02 | 双向证据行 2/3 可定位点击 | D0.2；D2.1/D2.2 | D0.2→D2.1→D2.2 | 期望包 evidence 字段核对；D2.2 证据面板/原始行跳转测试 | 期望包 + 证据面板/行跳转测试或截图 | 部分（包内证据可核对；UI 跳转待 D2.2） |
| R1-AC-03 | 重导入幂等 0/0/0 | D0.2；D1.2 | D0.2；D1.2→D0.3 | 重复行 2/2/1、同输入字节一致；D1.2 同包 diff 0/0/0 | 转换器输出/期望文件 + diff 报告 | 部分（转换器幂等；宿主差异预览待 D1.2） |
| R1-AC-04 | 悬空端点 E_REF 指向 /links/0/target_port，旧图保留 | D0.1/D0.3 | D0.1→D0.3 | broken-target CLI 诊断（含 E_REF+W_ISOLATED）；app 直开失败保留旧场景测试 | 诊断 JSON + 旧图保留测试日志 | 闭环（直开路径） |
| R1-AC-05 | 普通程序离线产合法 v1.0 包，跨环境校验一致 | D0.2/D0.3；D6.3 | D0.2→D0.3；跨机证据 D6.3 | Python 标准库转换器 + 标准包直开/desktop 管道（现有标准包直开路径可验收；独立离线 CLI 不属于本项）；重复确定性；D6.3 另一环境记录 | 转换器/期望包、跨环境记录（D6.3）；独立 CLI 输出/日志仅可选辅助 | 部分（单机闭环；跨机证据 D6.3） |
| R1-AC-06 | 现有 `.etplugin` 安装/匹配/子进程/锁定，双表与 dump 同包 2/2/1 | D0.3（4da4221 基线回归）；D1.4 | 4da4221 插件基线；D1.4 CLI 封装 | 运行 `sample_e2e`/`plugin_flow`/`topo-plugin` 测试并核对 expected.topo.json | 测试通过日志 + 2/2/1 `phy-2` down 快照核对 | 闭环（基线回归；CLI 封装后续） |
| R1-AC-07 | AI 关闭/拒绝授权仍可回退，不静默外发 | D0.3；D5.1/D5.2/D5.3 | D5.1→D5.2→D5.3；D0.3 离线基线 | 未来增强解析器代码路径测试 + 拒绝授权记录；依赖/源码/断网核对；v1.0 无 SKILL/模型字段回归 | 合法包 + 不可用原因/拒绝授权记录 + 零外发核对（系统门户传递依赖单列） | 后续（D5；D0 仅离线基线回归） |
| R1-AC-08 | 取消/失败/超时不替换预览前状态，迟到结果无效 | D0.3；D1.2 | D0.3 现有插件/直开回归；D1.2→D0.3 | app 失败保留测试（直开/插件）；D1.2 预览取消与迟到结果失效测试 | 旧图可操作/暂存丢弃测试日志 | 部分（直开+插件部分闭环；预览取消/迟到待 D1.2） |
| R2-AC-01 | 全部负例被拒绝并定位；无候选快照/旧图不变 | D0.1/D0.3；D1.1 | D0.1 15 负例；D0.3 插件负例回归；D1.1 草案负例 | 循环 `fixtures/invalid/manifest.json`；现有插件测试；草案契约测试 | 逐例诊断记录 + 测试日志 | 部分（标准包 15 项+插件现有闭环；草案负例待 D1.1） |
| R2-AC-02 | 版本过新/清单 ABI 不符关闭式拒绝并保持原图 | D0.1/D0.3 | D0.1；D0.3 插件回归 | `unknown-version.json` 退出 1 `E_VERSION`；`manifest_bundle`/插件回归 | 诊断与清单版本拒绝日志 | 闭环 |
| R2-AC-03 | 未知命名空间扩展保留，不被阻断/改写 | D0.3（兼容回归） | 4da4221 校验；D0.1 只读 | `package_contract`/`datacom_contract` 扩展保留往返断言；CLI 前后文件哈希一致 | 测试日志 + 输入哈希 | 闭环（现有回归） |
| R2-AC-04 | 标准未知字段拒绝并定位 | D0.1 | D0.1 | `unknown-field.json`：`E_SCHEMA`、`/vendor`、退出 1 | 诊断 JSON | 闭环 |
| R2-AC-05 | 半成品/截断/插件失败不提交任何实体 | D0.1/D0.3；D1.2；D5.1 | D0.1 截断；D0.3 插件异常；D1.2 预览；D5.1 模型失败 | 截断 JSON 诊断退出 1；现有取消/超时/trap 测试；预览/模型失败注入 | 诊断与旧图保留测试日志 | 部分（外部/插件闭环；预览/模型后续） |
| R2-AC-06 | 最小图草案展开、默认补全、指针回映 | D1.1 | D1.1（02 §4） | `draft_contract` T17：派生 ID、`from=B,to=A` 回映、`forward`、多来源、草案层 E_DUP、仅孤立设备 W_DRAFT_DEFAULT_LAYER；草案直开仍 `E_SCHEMA` | `draft_contract` 测试日志 | 后续（D1.1） |
| R2-AC-07 | 升级失败保持旧版、可回退、同版摘要冲突拒绝 | D0.3；D5.3 | 4da4221 插件基线；D5.3 | `input_registry` 升级/回退/禁用测试；D5.3 权限升级重确认测试 | 测试日志 | 闭环（v1.0 基线；权限重确认后续 D5.3） |
| R2-AC-08 | 双表/dump 黄金一致；LLDP 期望包一致 | D0.2/D0.3 | D0.2；D0.3 插件回归 | `cmp` 期望包；`sample_e2e` 双表与 dump 字节一致、`plugin_flow`、规范化差异为空 | 期望文件 + 测试日志 | 闭环 |
| R2-AC-09 | 多错误不猜测、不修正后猜着出图，修正重试通过 | D0.1/D0.3 | D0.1；D0.3 desktop | CLI 多错误测试与修正后通过；桌面拒绝无效包；`package_contract` 多错回归 | 诊断/修复后日志 | 闭环 |
| R3-AC-01 | 别名归一、未知值保留、原值不覆盖 | D0.3（兼容回归）；D3.1（知识仅影响识别） | 4da4221 datacom；D3.1 | `datacom_contract` 回归；知识规则不改原值断言 | 测试日志 | 闭环（现有回归） |
| R3-AC-02 | 多角色保留、不按名称猜层级 | D0.3（兼容回归）；D3.3 | 4da4221 datacom；D3.3 | `datacom_contract`/方案视图测试 | 测试日志 | 闭环（现有回归；方案视图 D3.3） |
| R3-AC-03 | 双向证据 2 条定位 CSV 2/3 行，端点反查 | D0.2；D2.1/D2.2 | D0.2→D2.1→D2.2 | 证据面板测试：2/3 行、点击证据定位原文、端点反查 | 测试/截图 + 期望包 | 部分（包内证据 D0.2；追溯 UI D2.2） |
| R3-AC-04 | 宿主默认不冒充事实（unknown/自动布局/来源标注） | D0.3；D1.1；D2.1 | 既有缺省字段测试；D1.1 草案默认；D2.1 来源标签 | 缺省可选字段与草案展开测试；检查器标签截图 | 测试日志 + 截图 | 部分（直开用例现有；草案/来源标签 D1.1/D2.1） |
| R3-AC-05 | 证据冲突并列、不静默合并/选边 | D2.1/D2.2 | D2.1→D2.2 | 冲突夹具语义测试 + UI 列表断言 | 测试日志/截图 | 后续（D2） |
| R3-AC-06 | 信任等级：解析器声明 vs 宿主校验 | D2.1/D2.2 | D2.1→D2.2 | 默认标“解析器声明，未校验”；仅只读快照可核对后标“已校验来源” | 测试/截图 | 后续（D2） |
| R3-AC-07 | 不猜承载，仅显式 supports 可追溯 | D0.3（兼容回归） | 4da4221 事故/校验基线 | 既有支持关系/事故回归；无 supports 不自动建承接 | 测试日志 | 闭环（现有回归） |
| R3-AC-08 | 连续归一/展开一致、重复导入不改变补全值 | D0.2；D1.1；D2.1 | D0.2→D1.1→D2.1 | 两次运行字节一致；草案展开/证据标签稳定对比 | 对比日志 | 部分（转换器幂等闭环；草案/证据 D1/D2） |
| R4-AC-01 | 五类方案视图可追溯，仅显式声明/证据，不写回方案 | D3.3（+D2.1） | D3.1/D3.2/D2.1→D3.3 | 方案视图契约/界面测试；现有 `branch-ha`/`evpn-fabric`/`provider-wan` 与园区样例 | 测试日志 + 视图截图 | 后续（D3.3） |
| R4-AC-02 | 有配置无活跃证据只输出“已配置，活跃性未验证”，不显示在线，列补采项 | D3.2（+D3.1、D2.1） | D2.1/D3.1→D3.2 | §8.7 语义/界面测试：措辞断言、同名作用域、时间失配、悬空引用 `W_EXTENSION_REF`、配置合法无活跃证据 | 测试日志 + 措辞/作用域/降级断言 + 截图 | 后续（D3.2） |
| R4-AC-03 | 业务正向查询（业务→设备）：`svc-wms` 端点、`bearers` 候选集合、无正向可达结论 | D4.1 | D3.1/D3.2/D2.1→D4.1 | WMS 5/14/8 夹具查询测试：端点/集合/顺序仅展示/同段去重/`wms-l3` forward/补采；断言无“可达/路径” | 测试日志 + 查询截图 | 后续（D4.1） |
| R4-AC-04 | 设备→业务反查，区分直接映射/候选关联/无映射 | D4.1 | D4.1 | WMS 反查测试（`CORE-01`/`AC-01` 等）与无映射“暂无业务映射” | 测试日志/截图 | 后续（D4.1） |
| R4-AC-05 | 台账冲突并列、不静默选边；人工校正保留原值/作者/时间且不被重导覆盖 | D3.1 | D3.1 | `knowledge_contract` 冲突台账/校正测试 | 测试日志 | 后续（D3.1） |
| R4-AC-06 | 时间快照：缺采集时间不猜最新；`T1<T2` 标非当时生效；原包缺失行为不变 | D3.1 | D3.1 | 默认包无 `observed_at` + 独立带时间变体、`[start,end)` 边界测试 | 测试日志 + 双时间夹具 | 后续（D3.1） |
| R4-AC-07 | 自定义知识范围/版本：站点 A v3 生效、B 不受影响；v4 不自动改写旧结论，显式重算对照 | D3.1 | D3.1 | 作用域/版本/重算测试 | 测试日志 | 后续（D3.1） |
| R4-AC-08 | 无线控制/转发分离：控制关系与候选模式，转发模式未知不宣称经 AC/可达 | D4.1（+D3.3） | D4.1 | WMS WLAN 查询/视图测试：候选集合分列、控制依赖单列、无“所有流量经 AC” | 测试日志/截图 | 后续（D4.1） |
| R4-AC-09 | 五类方案误判反例不补成成功结论，给补采项 | D3.3 | D3.3 | 五类误判夹具测试 | 测试日志 | 后续（D3.3） |
| R5-AC-01 | 单成员失效：事实/推断/未知分层、容量上界非实测、无“已中断/完全冗余丢失” | D4.2 | D4.1→D4.2 | WMS 事故测试：`trunk-m2`/`trunk-m1`/`ac-agg` 标签、10 Gbps 上界、LACP/流量未知 | 测试日志/截图 | 后续（D4.2） |
| R5-AC-02 | 双成员失效反事实：显式注入前提，不写成实测/已影响 | D4.2 | D4.2 | 反事实夹具测试 | 测试日志 | 后续（D4.2） |
| R5-AC-03 | 状态 unknown 时冗余/容量无法判定，不输出“仍有冗余/双失效” | D4.2 | D4.2 | 未知夹具测试 | 测试日志 | 后续（D4.2） |
| R5-AC-04 | 候选原因排序：有来源/包内声明在前并标未证实因果；补采/范围外随后；无“根因已确认” | D4.3 | D4.2→D4.3 | 候选原因面板逻辑测试 + 标签/排序断言 | 测试日志/截图 | 后续（D4.3） |
| R5-AC-05 | 控制链路故障只提示控制面，不扩散业务；转发模式 unknown 候选集合分列；无正向/回程结论 | D0.3（控制面回归）；D4.1/D4.2 | 现有控制面规则；D4.1/D4.2 | 现有事故测试 + WMS 控制故障测试；候选集合/方向断言 | 测试日志 | 部分（现有控制面回归 D0.3；业务层 D4） |
| R5-AC-06 | 业务范围不放大：仅已声明业务与候选集合，列未评估范围 | D4.2 | D4.2 | 范围/边界测试 | 测试日志 | 后续（D4.2） |
| R5-AC-07 | 缺口即未知：列转发模式/流量/LACP/角色/正向回程缺口并说明影响 | D4.3 | D4.3 | 缺口清单测试 | 测试日志 | 后续（D4.3） |
| R5-AC-08 | 冗余语境按 `(group_id,scope)`，歧义组不强配 | D4.2 | D4.2 | 多 VRID/M-LAG 歧义夹具测试 | 测试日志 | 后续（D4.2） |
| R5-AC-09 | 越界反例：心跳/Keepalive、单 supports、无业务证据不报 WMS 中断；不翻端/不改 both/不虚构 | D4.2 | D4.2 | 越界反例测试 | 测试日志 | 后续（D4.2） |
| R5-AC-10 | 有来源声明可定位；无来源/推断/反事实分别标注，不造来源 | D2.1/D2.2；D4.3 | D2.1→D2.2；D4.2→D4.3 | 证据跳转/来源定位测试；无来源标签断言 | 测试日志/截图 | 后续（D2/D4.3） |
| R6-AC-01 | Key 只在宿主，包/日志/导出/环境/审计无明文，只有宿主发模型请求 | D5.1/D5.2 | D5.1→D5.2 | 配置/密钥扫描、mock 传输、导出/环境/日志检查 | 测试日志 + 扫描报告 | 后续（D5） |
| R6-AC-02 | 未配置/离线不请求；代码路径仍产合法包并显示原因 | D5.1/D5.2/D5.3 | D5.1→D5.2→D5.3 | 禁用/离线 mock 零请求测试；未来增强解析器回退 | 测试日志 | 后续（D5） |
| R6-AC-03 | 首次外发展示端点/模型/数据范围与预览，拒绝不发，记住仅同版本/类别 | D5.2 | D5.2 | 授权/拒绝/仅本次/记住测试 | 测试日志 + 截图 | 后续（D5.2） |
| R6-AC-04 | 敏感样例脱敏/阻断，显示数量，审计无明文 | D5.2 | D5.2 | 脱敏测试与审计断言 | 测试日志 | 后续（D5.2） |
| R6-AC-05 | 超时/鉴权/限流/非法输出失败不破坏图，暂存丢弃、无无限重试 | D5.1/D5.2 | D5.1→D5.2 | 故障注入与旧图保留测试 | 测试日志 | 后续（D5） |
| R6-AC-06 | AI 建议标“AI 建议/未确认”，含模型/SKILL/解析器版本/时间，确认前不入图 | D5.2 | D5.2 | 候选/审计字段测试 | 测试日志 | 后续（D5.2） |
| R6-AC-07 | 权限升级需重新同意、拒绝保持旧版、可撤销 | D5.3（+D5.1/D5.2） | D5.1/D5.2→D5.3 | 新协议模拟清单升级/拒绝/撤销测试；v1.0 清单无字段回归 | 测试日志 | 后续（D5.3） |
| R6-AC-08 | SKILL 隔离：不能读未授权条目/密钥；仅授权范围模型结果 | D5.2/D5.3 | D5.2→D5.3 | 越权请求拒绝与记录测试；v1.0 无 SKILL 回归 | 测试日志 | 后续（D5） |
| R7-AC-01 | D3/D10 冷暖 20 轮与四条轨迹 p95 达 §6，失败轮保留 | D6.3（+D6.1/D6.2） | D6.1/D6.2→D6.3 | 现有 `topo-bench generate/replay` 正式报告，记录全部轮次与环境 | 基准报告（原始 JSONL+汇总） | 后续（D6.3，未测） |
| R7-AC-02 | S 规模与 200 条检索 p95 达标、不阻塞交互 | D6.1 | D6.1 | S 夹具生成 + 固定 200 查询回放报告 | 报告 | 后续（D6.1） |
| R7-AC-03 | D50 取消反馈 ≤100 ms、有界退出、峰值/降级记录、可打开小图 | D6.2 | D6.2 | D50 生成/回放/取消场景记录 | 报告 + 取消记录 | 后续（D6.2） |
| R7-AC-04 | 截断/超限/校验失败/崩溃/取消保留旧图、暂存丢弃、可重试 | D0.3；D1.2；D6.2 | D0.3 直开+插件；D1.2 预览；D6.2 新协议 | D0 失败保留测试；D1.2 预览取消；插件回归；未来协议限额测试 | 测试日志 | 部分（直开/插件 D0.3 闭环；预览/新协议后续） |
| R7-AC-05 | 重导入先差异预览、未确认不切换、确认原子切换、失败/取消保留、可撤销 | D1.2 | D1.2 | `import_flow` 差异/原子/取消/撤销测试 | 测试日志 + 截图 | 后续（D1.2） |
| R7-AC-06 | 超限在预算内终止并报阶段/上限，宿主响应、不留暂存 | D0.3；D5.3；D6.2 | D0.3 现有标准包/插件限额；D5.3 新协议；D6.2 平台实测 | `package_contract` 限额、插件 `sample_e2e`/`wasm_runner` 限额、平台预算报告 | 测试/报告日志 | 部分（标准包+插件限额现有回归；新协议/平台 D6.2） |
| R7-AC-07 | 插件升级失败保留旧版；高版本文件/工程关闭式拒绝；回滚可复现 | D0.3；D5.3；D6.4 | D0.3 插件基线；D5.3 权限；D6.4 工程 | `input_registry`/插件回归；D5.3 权限升级；D6.4 `.etproj` 版本/恢复测试 | 测试日志 | 部分（插件基线回归；`.etproj` 待 D6.4） |
| R7-AC-08 | 无 GPU 离线图形桌面全流程（按已实现批次），无网络请求，记录耗时 | D6.3（+D6.4） | D6.3；D6.4 保存恢复 | 目标无加速桌面/虚拟机走查：LLDP 生成/校验/直开、`.etplugin` 双表/dump、已实现批次；未实现项标待建 | 环境记录 + 走查报告 + 实际耗时 | 后续（D6.3/D6.4，未测） |

**D0 闭环小结**：D0 可闭环或作为现有基线回归闭环的条目为 R1-AC-04、R1-AC-06、R2-AC-02、R2-AC-03、R2-AC-04、R2-AC-07（v1.0 部分）、R2-AC-08、R2-AC-09、R3-AC-01、R3-AC-02、R3-AC-07；部分闭环、剩余依赖后续任务的为 R1-AC-01/02/03/05/08、R2-AC-01/05、R3-AC-03/04/08、R5-AC-05（控制面部分）、R7-AC-04/06/07；其余条目（R1-AC-07、R2-AC-06、R3-AC-05/06、R4 全部、R5 其余、R6 全部、R7 其余）按上表后续任务验收。未闭环项不得在 D0 报告写成通过。

### 8.6 从 M0–M4 与 A01–A14 的演进

**M0–M4 演进表**（原表范围与门槛不变，只追加开放解析器增量与回归约束）：

| 原有里程碑 | 既有证据/范围 | 开放解析器如何演进 | 必须保持 |
|---|---|---|---|
| M0 契约与性能原型 | 样本、Schema、负例、基准夹具/探针；CPU 软件渲染原型；`package_contract`/`datacom_contract`/`fixtures/bench` | D0 复用其校验/夹具与桌面直开，不另起原型；D6.1–D6.3 在其协议上补 S/检索/D50/正式报告（`stress` 仍拟议） | §2.2 Schema、`fixtures/invalid` 15 项、D3/D10 夹具、性能协议与代理指标说明 |
| M1 纵向闭环 | 直开、检查器、图层/分组编辑、保存重开、更新差异与撤销（A01/A02/A05–A07/A10） | D0.3 先用“校验→直开→失败保留”打通最小用户流程；D1.2 把现有更新/撤销扩展为首次预览确认、差异预览与原子应用；D6.4 补 `.etproj` 持久化 | A01/A02/A05–A07/A10 与现有编辑/撤销行为；新增预览不得绕过统一校验 |
| M2 插件通路 | `.etplugin` v1.0 示例、运行器、登记/回退、诊断/取消（A03/A04） | D0.3 作为不可破坏的回归基线；D1.4 提供 CLI 封装但不改 ABI；D2.1 利用只读输入快照做宿主证据核对；D5 的 AI/权限只在新协议 | 8 字段清单、2 文件 ZIP、7 函数 `et_v1`、9 错误码、限额、`sample_e2e`/`plugin_flow`、双表与 dump 字节一致 |
| M3 首发门槛 | A01–A12、故障注入/恢复/迁移、无 GPU 全流程与参考报告 | D0 收窄首增量的验收范围并保留 M3 全部基线；D6.3 产出正式 D3/D10 与无 GPU 环境报告；未测项保持未测 | A01–A12 全部继续通过；D3/D10 门槛数值与不剔除失败轮规则；v1.0 不回归 |
| M4 增强 | 命名视图、迷你图、局部精排（A13/A14） | 新能力（草案、证据、知识、查询、影响、AI）只读快照并在既有视图/投影上叠加，不改事实字段与查看状态机；D6.4 后可持久化 | A13/A14 与视图/布局/渲染契约；导航/标签/图块不因新语义层改变 |

**A01–A14 保持与扩展表**（全部继续作为回归门槛；A 编号不重排）：

| 验收 | 本规格新增/相关任务 | 回归要求 |
|---|---|---|
| A01 | D0.2/D0.3（LLDP 2/2/1 直开） | 原样本仍 3 网元/8 端口/4 链路/2 组，无坐标时仍可选取，空包空态 |
| A02 | D0.1/D0.3（15 负例 + 破损目标 + 直开错误保留） | 逐例诊断码/定位；注入错误时插件调用为零；孤点/回环仅告警 |
| A03 | D0.3（示例插件回归）、D1.4（CLI 封装） | 严格 ABI 复验、安装在执行前、双表与 dump 同包、非法 id 拒绝、旧版可恢复、禁用无新调用 |
| A04 | D0.3（插件限额/取消/trap 回归）、D6.2（平台预算实测） | 越界/超时/取消/过量输出/截断 JSON 均有界退出，未提交暂存，旧工程可编辑 |
| A05 | D1.2 不得改变既有编辑语义 | 框选/平移/缩放/拖动/撤销/重做、固定与整组移动行为不变 |
| A06 | D1.2/D3/D4 只读叠加，不改折叠/聚合 | 折叠展开位置、跨组边 ID、L3 过滤、搜索/临时显示、远景可拾取与成员并集不变 |
| A07 | D4.2/D4.3 扩展关系展示 | 全层 1/2 跳、L3 方向、VPN 支撑成员定位保持 |
| A08 | D0.3 插件重开回归、D6.4 工程保存/另存/锁/恢复 | 现有快照/扩展/分组/镜头/坐标一致、两工程 ID 不同、失败保留旧会话与锁 |
| A09 | D6.4（恢复副本/迁移/较新版本） | 成功快照可读、失败保留脏状态或恢复副本、迁移有备份、较新版本受保护 |
| A10 | D1.2 差异预览/原子应用/撤销；D0.1 同一校验 | 预览列新增/删除/修改/冲突、未确认不可应用、改名保留人工位置、撤销恢复旧事实、跨网络只新建 |
| A11 | D6.3 无 GPU 环境与正式基准；D0.3 直开冒烟 | 无加速桌面完整工作台、真实呈现达标证据、离屏对照与失败注入；D3/D10 目标不变 |
| A12 | D0.3/D1.2 迟到结果/取消/保存期间变更 | 旧结果失效、取消反馈可测、保存回执语义与临时显示不脏标记保持 |
| A13 | 新能力不得改写视图模型 | 命名视图位置/图层/镜头恢复，事实与用户分组共享 |
| A14 | 新能力不得改写局部精排保护 | 人工位移/固定点/选区外位置保护，过期预览失效，接受后一次撤销 |

### 8.7 性能测量方法与未测边界

1. **既有强约束不变**：§6 的参考机与 Rust/Cargo 版本（以 §6 原文为准）、D3/D10 的 p95 门槛、D50 探索、冷/暖各 20 轮、四条 15 秒轨迹、每 50 ms 进程树采样、p95 取 `ceil(0.95×n)`、失败/超时/未响应轮不可剔除、真实呈现与提交侧代理区分、解析器耗时单列、插件 1 GiB 子进程预算与 120 s 墙钟/500 ms 取消宽限等全部保持；“已完成”只依据实测报告，不依据设计目标。
2. **现状工具边界**：`apps/topo-bench` 当前只有 `generate`（D3/D10/D50 夹具生成；仓库仅入库 D3/D10）与 `replay`（默认集合与标准协议为 D3/D10；CLI 也接受 D50，但仓库 `fixtures/bench/manifest.json` 仅入库 D3/D10，未提供 D50 夹具时运行期因 manifest 缺项报缺夹具）；`stress` 子命令仍不存在/拟议。`replay` 记录的是 Iced 重绘/提交侧代理，不是平台扫描输出；README/现有笔记中的早期结果不是正式 20 轮达标结论。`fixtures/bench/manifest.json` 记录生成器版本/种子/摘要；任何新生成器版本必须更新夹具摘要与报告。
3. **拟议补充指标**：01 §10.3 的 S 规模（100/600/300）与“检索 p95”为拟议目标；固定 200 条查询（名称、稳定 ID、接口号、方案/角色、无结果）、测量提交到结果列表首次呈现、报告 p50/p95/max 与样本数，需按 D6.1 扩展基准协议并评审后才能纳入 `topo-bench` 命令。D50 取消反馈目标 ≤100 ms、允许降级但不得静默丢对象；这些数值同样待测。
4. **方法摘要**：首屏计时从空工作台收到打开命令到具备真实节点、可见链路/可追溯聚合、有效拾取索引并完成点击探针；不含选文件时间，插件耗时另报。持续帧间隔/输入至呈现/清晰恢复按 §6 第 4、5 条；冷暖进程分开；文件系统缓存单独记录；汇总保留每轮原始序列、失败/取消/未响应数、资源峰值与降级级别。导入/检索/解析器/证据语义/模型代理等新增阶段各自单列，不混入既有首屏门槛。
5. **未测与禁止宣称**：本规格编写过程未执行产品构建、测试或基准；D3/D10 正式 20 轮、D50 取消与峰值、S/检索、无 GPU 目标机全流程、跨平台 `.etplugin` 内存预算、AI 代理延迟/误杀率均未测。不得把本规格中的目标值、计划命令或代理指标写成已达标；未具备参考机/无 GPU 图形桌面环境时，报告标“未测/待验证”和缺口。1,303 字节仅约束 LLDP 示例期望文件，不是性能或输入规模指标。

### 8.8 风险、阻塞关系与尚不具备的前置

| 风险/前置缺口 | 影响阶段 | 当前处理/阻塞关系 | 需要后续决策 |
|---|---|---|---|
| 无独立 `easytopo` 可执行文件与 CLI 测试基础 | D0.1 起 | D0.1 建立；D1.3/D1.4/D2.3 复用参数解析；不阻塞 D0.2/D0.3 | CLI 发布方式（是否随桌面分发）与退出码一致性评审 |
| 参考转换器仅 Python 3 示例，跨语言/跨机对照未做 | D0.2、R1-AC-05、R2-AC-08 | D0.2 交付标准库脚本与期望文件；跨机证据留 D6.3；其他语言不要求 SDK | 是否需要第二语言样例与跨平台记录 |
| 首次导入预览/差异/原子切换尚未实现，桌面状态机改造风险 | D1.2、R1-AC-01/03/08、R7-AC-05 | D1.2 单独任务；失败回退到当前图；不与 D0 混合 | 预览/确认/撤销与现有未保存布局确认合并方式（01 待确认项 8） |
| 草案展开器与 `OriginIndex` 未实现，回映/ID 派生需严格测试 | D1.1、R2-AC-06、T17 | 规则已定稿；草案层 `E_DUP` 不重复上报；T17 覆盖 `from=B,to=A` | 是否立项草案受管路径；错误 pointer 与 UI 跳转 |
| 通用证据链与信任等级尚无存储/索引/UI；只读输入快照保留策略未定 | D2.1/D2.2、R1-AC-02、R3-AC-03/05/06、R5-AC-10 | 现有插件只读快照可演进；不核对的证据只能标“解析器声明”；源路径限定只读快照/用户源根 | 证据核对范围（名/大小/摘要/行）、只读快照保留与清理、原始行查看器可用源 |
| `warehouse-wlan-demo`、台账/知识、`network_services` 全为拟议语义且数据合成 | D3/D4、R4/R5 | 02 §8.7 唯一格式来源；不改标准校验；WMS 5/14/8 原值冻结；缺数据只标未知 | 同作用域多来源冲突裁决顺序与 UI、台账/知识版本冻结、证据扩展字段冻结时点（01 待确认项 4） |
| 业务/影响分析容易被误读为实测路径/根因 | D4、R4/R5 | 强制“候选集合/控制依赖/证据缺口”表述；不翻端、不改 `both`、不虚构；断言禁止词 | 业务查询/候选原因面板交互与排序可解释性评审 |
| AI/SKILL/权限全部未立项，安全与依赖风险高 | D5、R6、R1-AC-07 | 默认关闭、v1.0 无字段/无通道；若新增 HTTP 客户端/凭据/审计须单独评审；未通过保持不启用 | 新协议版本号与清单形式、模型适配/凭据存储降级、脱敏与授权 UX、隐私/撤销策略 |
| `.etproj`/`topo-store` 未实现，SQLite 与跨平台锁/恢复未验证 | D6.4、R7-AC-07/08 | 独立工作流，不阻塞 D0–D5；`.etproj` 恢复能力在报告中按已实现批次标注 | 存储依赖引入、锁/恢复/迁移评审与平台实测 |
| 参考机/无 GPU 图形桌面环境与正式基准数据缺失 | D6、R7-AC-01/02/03/08 | 只保留目标与未测；`stress` 未实现；代理指标不当达标；不剔除失败轮 | 参考机与目标环境清单、S/检索/D50 基准协议纳入 `topo-bench` 的范围（01 待确认项 6） |
| 平台子进程内存预算与跨平台 Wasm 行为未按目标机实测 | D0.3/D6.2、R7-AC-06 | 现有常量/实现保留；仅报告已实测平台；不宣称 OS 沙箱 | Linux `RLIMIT_AS`/macOS 采样/Windows Job Object 实测与误杀率 |
| 三册与根 Spec 口径漂移 | 全部阶段 | 02 为字段/CLI/错误码唯一来源，03 为宿主职责，01 为验收原文；本规格不复制第二份协议；修改时同步核对 | 每次协议变更走 02 §5.8 版本协商与文档同步清单 |

**交付前自检（本规格与后续实现共用）**：核对 60 个 AC 编号集合与 01/本章一致、§2.2 Schema 与 `contracts/information-package-1.0.schema.json` 逐字节一致、协议常量（wasmi 0.46、8 字段、7 函数、9 错误码、两文件 ZIP、限额/墙钟/取消宽限）未变、README/文档相对链接有效、代码/响应围栏与 JSON 样例可解析、`git diff --check` 通过；D0 报告只写已运行命令与结果，未运行的产品构建/基准不写成功。

---

## 附录 A 专题 04–09 导航、设计适用范围与既有验收映射

> 本附录只作导航与衔接，不改变第 1–8 节任何条款、编号、Schema/ABI v1.0、能力边界、样例、验收或阶段；不新增字段、协议或开发阶段。

### A.1 文档导航

| 文档 | 定位 |
|---|---|
| [04 华为数通知识与解决方案全景设计](./docs/design/open-parser/04-huawei-datacom-landscape.md) | 总册：领域地图与覆盖矩阵、命名消歧与来源索引、跨层建模、三笔合成业务、联合验收与缺口 |
| [05 新城、城域网、BNC 与固网业务](./docs/design/open-parser/05-metro-and-bnc.md) | 新城/城域/BNC 与固网业务设计 |
| [06 IP RAN、移动承载与 IP Core 骨干](./docs/design/open-parser/06-ipran-and-ipcore.md) | 移动承载与 IP 骨干 |
| [07 电信云、数据中心互联与智算网络](./docs/design/open-parser/07-telco-cloud-and-ai.md) | 电信云、DCI、智算网络 |
| [08 园区、广域互联、行业专网与跨域运维](./docs/design/open-parser/08-enterprise-and-industry.md) | 企业/行业专网与跨域运维 |
| [09 华为数通基础、IP 与光承载及业务质量保障](./docs/design/open-parser/09-datacom-and-assurance.md) | 通用数通、双栈、光层交接、质量与控制器 |

### A.2 设计适用范围

- 04–09 为设计研究文档（【设计已分析】/通用原理/厂商页面/运营商公开材料等分级），不表示软件已实现或现网已验证；不新增标准包字段、`.etplugin` 清单/ABI、错误码、限额或任何开发阶段，也不改变 D0–D6、A01–A14 与 M0–M4。
- 05–09 只引用本规格 §2、§8 与 01/02/03 的既有契约；04 不复制第二套协议。字段、命令语法、错误码仍以 [02 解析器详细设计](./docs/design/open-parser/02-parser-design.md) 为唯一来源（拟议业务语义唯一来源为 02 §8.7，不是本规格 §8.7 性能测量方法与未测边界）；宿主职责与资源预算仍以 [03 系统架构设计](./docs/design/open-parser/03-architecture.md) 与本规格第 6/8 节为准。
- 04 §4 三例与各专题合成示例均为设计演算（虚构；若落入真实包或夹具须按 02 §3.11 标 `assumed:true`），不写成现网结论；04 §5.3 的新增设计验收 `X4-AC-xx` 仅属总册设计验收，不是本规格 60 条 AC 的一部分。

### A.3 原验收映射与差距

- 既有 60 条 AC（R1–R7，§8.5）、A01–A14、OP-01–OP-16、M0–M4 与 D0–D6 全部保持不变；04 §5.2 仅作真实编号的交叉引用（涉及 R1-AC-03/04；R2-AC-01/05/09；R3-AC-01/03/04/05/06/07/08；R4-AC-01–09；R5-AC-01/02/03/05/06/07/08/09/10；R6-AC-01/02/05/06；R7-AC-04/06/07），不增删、不改写任何 AC 原文与完成状态；D0 闭环判定仍以 §8.5/§8.8 为准。
- 差距：04–09 未新增实现任务或开发阶段；专题识别出的型号/版本/特性支持矩阵、现网采集字段、部分标准/厂商正文与现场绑定仍属未核/待补证；04 §4 的跨专题三例与联合验收仅为设计层，实现与夹具须另按既有评审流程立项，不改变本规格范围红线（§8.1）。
