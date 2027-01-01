# EasyTopo LLDP 参考转换器（开放解析器 D0.2）

本目录是“任意语言写 v1.0 标准包 → 本地校验定位 → 修复复查 → 桌面直开”的最小离线样例。参考转换器只用 Python 3 标准库，不需要安装 EasyTopo、不需要联网、不需要第三方包或私有 SDK。`lldp_to_package.py` 与 `02-parser-design.md` §1.3 逐字一致；`expected/campus-lldp.topo.json` 与 §1.4 逐字节一致（1,303 字节、65 行、SHA-256 `314a9b3dddc02f4ea4d874e3b29ddb304fc25c1bc2dcdf4ad1a6af0e49afef5a`）。

## 目录内容

- `lldp_neighbors.csv`：合成双行 CSV（第 2/3 行互为反向 LLDP 邻居）。
- `lldp_to_package.py`：参考转换器（Python 3 标准库；`python3 -B` 运行，不生成 `__pycache__`）。
- `inputs/duplicate-sources.csv`、`inputs/parallel.csv`、`inputs/port-id-conflict.csv`：变体输入。
- `expected/campus-lldp.topo.json`：主样例期望包（2 设备、2 端口、1 链路）。
- `expected/duplicate-sources.topo.json`：重复来源期望包（仍 2/2/1，`sources` 4 条，行号 2–5）。
- `expected/parallel.topo.json`：并行链路期望包（2 设备、4 端口、2 链路，含 `lldp-e4eb31764fde6167`）。
- `expected/port-id-conflict.topo.json`：端口 ID 冲突期望包（确定性全局分配）。
- `expected/broken-target.topo.json`：诊断夹具（不是转换器输出）；把主包 `links[0].target_port` 改为不存在的 `CORE-01:GE9_9_9`。

## 前提

- 在仓库根目录执行下列命令。
- `python3 --version` 可正常输出版本；不需要 `pip install`。
- 校验/桌面命令需要本机 Cargo 离线依赖缓存完整；`--offline` 用于只读本机缓存。
- 临时输出统一放在 `target/open-parser-demo/`（已被 `.gitignore` 忽略），不要改写仓库内夹具。
- `mkdir`、`cmp`、`printf`、`wc`、`shasum` 为 macOS/Linux 命令；Windows 可用 PowerShell 等价命令（`fc /b`、`certutil -hashfile` 等），Python 与 Cargo 命令保持相同。

## 1. 生成主样例并核对封存快照

```sh
mkdir -p target/open-parser-demo
python3 -B samples/open-parser/lldp/lldp_to_package.py samples/open-parser/lldp/lldp_neighbors.csv target/open-parser-demo/campus-lldp.topo.json
cmp target/open-parser-demo/campus-lldp.topo.json samples/open-parser/lldp/expected/campus-lldp.topo.json
wc -c -l samples/open-parser/lldp/expected/campus-lldp.topo.json
shasum -a 256 samples/open-parser/lldp/expected/campus-lldp.topo.json
```

预期：

- 转换器退出 0，`cmp` 无输出且退出 0（逐字节一致）。
- `wc` 显示 `65` 行、`1303` 字节。
- `shasum` 输出 `314a9b3dddc02f4ea4d874e3b29ddb304fc25c1bc2dcdf4ad1a6af0e49afef5a`。
- 包内容为 2 台设备 `ACC-01`/`CORE-01`、2 个端口 `ACC-01:GE0_0_48`/`CORE-01:GE1_0_1`、1 条链路 `lldp-556ab3c7ff21893d`（`layer: physical`、`direction: both`）。
- 证据位于 `links[0].extensions["org.easytopo.evidence"]`：`state: "confirmed"`、`sides: ["a","b"]`、`sources` 两条分别指向 `lldp_neighbors.csv` 第 2、3 行。
- LLDP 邻居不证明接口 `up`；省略的状态由宿主按 `unknown` 处理。

## 2. 用 `easytopo package check` 校验

带 `--json`（stdout 仅一份 UTF-8 JSON 文档，末尾一个 LF；stderr 不写结构化内容）：

```sh
cargo run --quiet --locked --offline -p easytopo -- package check "$PWD/target/open-parser-demo/campus-lldp.topo.json" --json
```

预期退出 0：`ok:true`，`summary.total_count:0`，`summary.error_summary:null`，`diagnostics:[]`。

不带 `--json`（每条诊断一行 JSON 写 stdout；摘要写 stderr）：

```sh
cargo run --quiet --locked --offline -p easytopo -- package check "$PWD/target/open-parser-demo/campus-lldp.topo.json"
```

预期退出 0：stdout 为空，stderr 为 `errors=0 warnings=0`。

> 若不用 `--quiet`，Cargo 自身的构建/运行日志也会出现在 stderr；判断包诊断摘要时请用 `--quiet` 或直接运行构建产物 `target/debug/easytopo`。

## 3. 找错：悬空端点

对破损夹具运行（只读，不改仓库夹具）：

```sh
cargo run --quiet --locked --offline -p easytopo -- package check "$PWD/samples/open-parser/lldp/expected/broken-target.topo.json" --json
```

预期退出 1：`ok:false`，`summary.total_count:2`、`error_count:1`、`warning_count:1`、`counts_by_code` 为 `{"E_REF":1,"W_ISOLATED":1}`，`error_summary` 指向 `E_REF`。关键诊断（定位值按 02 §6.4）：

- `E_REF`（error）：`pointer` 为 `/links/0/target_port`，`entry` 为 `CORE-01:GE9_9_9`，`entity_id` 为 `lldp-556ab3c7ff21893d`，`line: 38`、`column: 22`。表示 `links[0].target_port` 引用了不存在的端口。
- `W_ISOLATED`（warning）：`pointer` 为 `/nodes/1`，`entry` 为 `links=0`，`entity_id` 为 `CORE-01`，`line: 13`、`column: 5`。这是修好端点后消失的派生警告。

不带 `--json` 时：退出 1，stdout 为两行独立 JSON 对象（`E_REF` 与 `W_ISOLATED`，按行解析而不是整块解析），stderr 为 `errors=1 warnings=1`。

修复建议：把目标端点改回已存在的 `CORE-01:GE1_0_1`；若采集确实发现新端口，需在 `/ports` 增加对应端口并让 `CORE-01.layers` 含 `physical`（不能只改链路引用）；长期方案是修正源 CSV/解析器后重新生成包。

## 4. 修复副本并复查（不改仓库夹具）

若手头是破损包副本，先把 `links[0].target_port` 从 `CORE-01:GE9_9_9` 改回已存在的 `CORE-01:GE1_0_1` 再复查；持久修复应修正源采集/解析器后重新生成，而不是长期手改最终包。下面从正确源 CSV 重新生成修复副本并复查：

```sh
python3 -B samples/open-parser/lldp/lldp_to_package.py samples/open-parser/lldp/lldp_neighbors.csv target/open-parser-demo/fixed-campus-lldp.topo.json
cargo run --quiet --locked --offline -p easytopo -- package check "$PWD/target/open-parser-demo/fixed-campus-lldp.topo.json" --json
```

预期退出 0：`ok:true`，`summary.total_count:0`，`diagnostics:[]`。

## 5. 变体：重复来源、并行链路、端口 ID 冲突

```sh
python3 -B samples/open-parser/lldp/lldp_to_package.py samples/open-parser/lldp/inputs/duplicate-sources.csv target/open-parser-demo/duplicate-sources.topo.json
cmp target/open-parser-demo/duplicate-sources.topo.json samples/open-parser/lldp/expected/duplicate-sources.topo.json
python3 -B samples/open-parser/lldp/lldp_to_package.py samples/open-parser/lldp/inputs/parallel.csv target/open-parser-demo/parallel.topo.json
cmp target/open-parser-demo/parallel.topo.json samples/open-parser/lldp/expected/parallel.topo.json
python3 -B samples/open-parser/lldp/lldp_to_package.py samples/open-parser/lldp/inputs/port-id-conflict.csv target/open-parser-demo/port-id-conflict.topo.json
cmp target/open-parser-demo/port-id-conflict.topo.json samples/open-parser/lldp/expected/port-id-conflict.topo.json
```

预期：

- 重复来源：仍 2 设备/2 端口/1 链路，链路 ID 仍为 `lldp-556ab3c7ff21893d`，`sources` 4 条（行号 2、3、4、5）。
- 并行链路：2 设备/4 端口/2 链路，两个链路 ID 不同且包含 `lldp-e4eb31764fde6167` 与 `lldp-556ab3c7ff21893d`，不因同一对设备而合并。
- 端口冲突：`GE0/0/1` → `ACC-01:GE0_0_1`、`GE0_0_1` → `ACC-01:GE0_0_1.2`、原有 `GE0_0_1.2` → `ACC-01:GE0_0_1.2.2`、`GE1/0/1` → `CORE-01:GE1_0_1`；端口与链路对输入行顺序不敏感。

## 6. 警告与 `--strict`（合法回环）

同设备不同端口是合法连接，只产生 `W_LOOP` 警告；`--strict` 只把 warning 视为不通过，不改变诊断记录或计数：

```sh
printf 'local_device,local_port,remote_device,remote_port\nACC-01,GE0/0/48,ACC-01,GE0/0/47\n' > target/open-parser-demo/same-device-loop.csv
python3 -B samples/open-parser/lldp/lldp_to_package.py target/open-parser-demo/same-device-loop.csv target/open-parser-demo/same-device-loop.topo.json
cargo run --quiet --locked --offline -p easytopo -- package check "$PWD/target/open-parser-demo/same-device-loop.topo.json" --json
cargo run --quiet --locked --offline -p easytopo -- package check "$PWD/target/open-parser-demo/same-device-loop.topo.json" --json --strict
```

预期：第一次退出 0、`ok:true`、`warning_count:1`、`counts_by_code` 含 `W_LOOP:1`；加 `--strict` 后退出 1、`ok:false`，两次的 `summary` 与 `diagnostics` 完全一致。

## 7. 转换器错误与原子保留（02 §1.6.6）

同一行两端为同一设备的同一端口：

```sh
printf 'local_device,local_port,remote_device,remote_port\nACC-01,GE0/0/1,ACC-01,GE0/0/1\n' > target/open-parser-demo/self-endpoint.csv
python3 -B samples/open-parser/lldp/lldp_to_package.py target/open-parser-demo/self-endpoint.csv target/open-parser-demo/self-endpoint.topo.json
```

预期退出 2，stdout 为空，stderr 为一行 JSON 诊断 `P_SELF_ENDPOINT`（`line: 2`、`entry: "self-endpoint.csv"`），无 traceback、不创建输出文件、无 `.lldp-*.tmp` 残留；`python3 -O -B` 行为相同。转换器先写同目录临时文件再 `os.replace`，任何失败保留旧输出并清理临时文件。

| 场景 | 期望诊断（stderr 一行 JSON） | 退出码 |
|---|---|---|
| 同一行同一端口自连 | `P_SELF_ENDPOINT`，带 `line`、`entry: <输入文件名>` | 2 |
| 严格 CSV 解析成功后：空文件（0 字节）或无表头（如仅空行/空白行）或首行去首尾空白后的列名/顺序不符（如缺 `remote_port`、列名拼错/换序） | `P_MISSING_HEADER`，`line: 1`、`entry: <输入文件名>`，消息 `表头必须为 local_device,local_port,remote_device,remote_port` | 2 |
| 首行是正确表头，后续无任何非空数据行：表头后直接到 EOF（有无末尾换行均同）或余下仅空行/所有字段为空或仅空白（含 `,,,`、仅空格字段行；这些行被跳过） | `P_EMPTY_INPUT`，无 `line`、`entry: <输入文件名>` | 2 |
| 依次检查每条非全空/非全空白数据行；遇到列数不为 4（过多或不足）或任一字段为空/仅空白的记录即报本码（全空/全空白行跳过，失败即止） | `P_INVALID_ROW`，带 `line`（该记录的 CSV 行号，含表头从第 1 行计）、`entry: <输入文件名>` | 2 |
| 解码成功后显式 NUL 检查命中或严格 CSV 解析失败（均先于空文件/表头检查；语法错与坏表头同时出现也报本码）：输入含任何实际 NUL 字符（显式报消息 `CSV 语法错误: line contains NUL`，不依赖 `csv.reader` 版本行为）；未闭合引号、`"x"y` 等畸形 CSV | `P_CSV`，`entry: <输入文件名>`（无 `line`） | 2 |
| 设备名非法（如含空格） | `P_INVALID_ID`，带 `line`、`entry: local_device`/`remote_device` | 2 |
| 净化分配后的端口 ID 超过 128 字节 | `P_INVALID_ID`，无 `line`、`entry: 设备:端口名` | 2 |
| 输入缺失/目录/不可读 | `P_INPUT_IO`，`entry: <输入文件名>` | 2 |
| 输入不是合法 UTF-8 | `P_DECODE`，消息含字节偏移 | 2 |
| 输出目录不存在/目标为目录/替换失败 | `P_OUTPUT_IO`，`entry: <输出路径>`；旧输出保留、无临时残留 | 2 |
| 参数个数错误 | `P_USAGE` | 2 |

复现与修正（`P_CSV` / `P_MISSING_HEADER` / `P_EMPTY_INPUT` / `P_INVALID_ROW`）：

- **显式 NUL 检查、严格 CSV 解析与表头（`P_CSV` / `P_MISSING_HEADER`）**：脚本先按现有流程做 UTF-8 解码（非法字节仍报 `P_DECODE`）；解码成功后显式检查文本中的任何实际 NUL 字符（不依赖 `csv.reader` 版本行为），命中即报 `P_CSV`（`message: "CSV 语法错误: line contains NUL"`、`entry: <输入文件名>`、无 `line`，不写或替换输出）；随后对整个输入执行严格 CSV 解析（`csv.reader(text.splitlines(), strict=True)`）；语法错误（未闭合引号、`"x"y` 等）优先报 `P_CSV`（`entry: <输入文件名>`、无 `line`），即使表头同时缺失/错误也一样。解析成功后，逐列去除首尾空白把首行与 `local_device,local_port,remote_device,remote_port` 按名称和顺序精确比较；空文件（0 字节/无任何行）、仅空行/空白行无表头或首行缺列、错名、换序都会以退出码 2、stdout 为空、stderr 单行 JSON（`severity: error`、`code: P_MISSING_HEADER`、`message: "表头必须为 local_device,local_port,remote_device,remote_port"`、`line: 1`、`entry: <输入文件名>`）失败，不创建输出、保留旧输出且无临时残留（`python3 -O -B` 同样）。修正：把首行改为该四列表头（不删列、不改名、不换序）；空文件还需至少补一条包含 4 个非空字段的数据行。
- **表头正确但无有效记录（`P_EMPTY_INPUT`）**：首行已是 `local_device,local_port,remote_device,remote_port`，但表头后直接到 EOF（有无末尾换行均同），或余下仅空行/所有字段为空或仅空白（含 `,,,`、仅空格字段行；这些行会被跳过）时，报告 `P_EMPTY_INPUT`（无 `line`，`entry: <输入文件名>`），输出同样不创建；修正：补至少一条包含 4 个非空字段的数据行或改选含记录的输入文件，不要误改表头。
- **非空数据行错误（`P_INVALID_ROW`）**：跳过全空/全空白行后，依次检查每条非空数据行；遇到列数不为 4（过多或不足）或任一字段为空/仅空白的记录即报 `P_INVALID_ROW`（带 `line`（该记录的 CSV 行号，含表头从第 1 行计）与 `entry: <输入文件名>`；失败即止）；修正该记录后重跑。

## 8. 桌面 `--file` 直开

```sh
cargo run --locked --offline -p desktop -- --file "$PWD/target/open-parser-demo/campus-lldp.topo.json"
```

预期：不依赖网络与 GPU，桌面经现有校验/布局/场景管线直接打开该包；画布显示 2 台设备 `ACC-01`/`CORE-01`、2 个端口、1 条物理链路，链路两端为 `ACC-01:GE0_0_48` 与 `CORE-01:GE1_0_1`（证据面板跳转属 D2.2，不在 D0 范围）。失败加载（如 `broken-target.topo.json`）只显示诊断并保留旧图。桌面窗口的肉眼检查作为人工走查单独记录；自动断言由 `apps/desktop/tests/open_parser_flow.rs` 与 `apps/desktop/src/app.rs` 的失败保留测试承担。

## 9. 复用到自己的解析器

1. 复制 `lldp_to_package.py` 或按自己的采集格式重写解析器；只需输出 UTF-8、无 BOM、单根值的 v1.0 标准信息包 JSON。
2. 保持稳定 ID（`^[A-Za-z0-9][A-Za-z0-9._:-]*$`，最长 128 字节）、引用完整、层一致、并行链路不合并；链路证据可放入 `links[].extensions["org.easytopo.evidence"]`（含 `sources[].file/line/record`）。
3. 写出采用临时文件 + `os.replace`（或等价原子替换），失败时保留旧输出并清理临时文件；不使用 `assert`，保证 `python3 -O` 行为一致。
4. 产物先跑 `easytopo package check <path> --json` 定位错误，修正源输入后重新生成再复查，最后用 `desktop --file` 打开验证 2/2/1 与端点。
5. 不要改写仓库内夹具；把新输入/输出放到自己的目录或 `target/open-parser-demo/` 等忽略位置。

## 10. 自动化回归

```sh
cargo test --locked --offline -p easytopo --test package_check
```

测试通过 `env!("CARGO_BIN_EXE_easytopo")` 调用实际二进制并覆盖主样例、破损/修复、15 个负例、`--strict`、截断计数、`E_IO`/用法错误，以及本目录转换器的期望快照与错误矩阵（需要本机有 `python3`；测试会优先查找 `python3`，其次 `python`）。
