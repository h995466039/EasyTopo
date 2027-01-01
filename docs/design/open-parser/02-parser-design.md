# EasyTopo 开放解析器详细设计与开发者接入手册

> 文档编号 02 · 版本 v0.2（设计稿，2027-01-01）· 中文 Markdown
>
> 定位：面向解析器作者的**可执行规范**。本册是解析器对外契约、接入协议、交互流程、字段、命令、样例与错误码的**唯一规范来源**；产品目标见 [01-product.md](./01-product.md)，宿主、数据、知识与运算架构见 [03-architecture.md](./03-architecture.md)。三册使用同一术语与状态标记；字段、命令与错误码以本册为准。
>
> 核对基线：本册用两个**固定提交**限定版本——提交 `4da42212af6b9724967135de6d57406a948b19ce`（写作时的 `origin/main`，产品设计与开发目标；离线 `.etplugin` 插件在该提交已实现）与提交 `8dadbd767b67e88faf03d7cb9a4b23e8e3ef5723`（写作时的 `release/windows-m0` HEAD；其目录树尚未包含 `4da4221` 新增的插件源码、示例与 `samples/`）。下文只按提交标识描述差异，不把任一静态快照写成读者当前检出的状态；详见 §0.2 与 §9.1。

## 最短路径：60 秒先跑通

> **先做这个。** 只复制下面一个 Python 3 标准库脚本，运行一条命令：它真正解析两行双向 LLDP CSV（不传参数时用内置的同一份合成样例），按端口端点归并成 1 条链路、保留来源，写出符合当前 v1.0 的 `campus-lldp.topo.json`，并当场自检 **2 台设备、2 个端口、1 条链路和引用**。**不需要先复制附录校验器，也不需要 EasyTopo、网络、私有 SDK 或任何第三方包。**

**假设与快速自检范围**

- 输入是与 [§1.2](#12-合成-lldp-邻居-csv) 完全相同的两行对向 LLDP 记录（合成假设数据，非真实设备）：表头 `local_device,local_port,remote_device,remote_port`；`ACC-01,GE0/0/48,CORE-01,GE1/0/1` 与对向记录。程序支持 `python3 -B lldp_min.py [输入.csv] [输出.topo.json]`；不带参数时使用内置默认样本，输出名固定为 `campus-lldp.topo.json`。
- 归并规则复用 [§1.2](#12-合成-lldp-邻居-csv)：按无序端点对归并；端口 ID 为 `<设备ID>:<净化接口名>`，并在按原始 `(设备, 端口名)` 排序后**全局分配**——基名冲突时依次取 `.2`、`.3`…（如 `GE0/0/1` → `ACC-01:GE0_0_1`、`GE0_0_1` → `ACC-01:GE0_0_1.2`，原有 `.2` 名字再冲突时取 `.2.2`），引用、归并键、来源与链路 ID 全部使用实际分配的 ID；链路 ID 由有序端点对哈希得到 `lldp-<16位十六进制>`；方向 `both`；状态省略即 `unknown`（不猜 `up`）；证据放 `org.easytopo.evidence`，记录文件、行号、方向侧与原始记录。**默认输出与 [§1.4](#14-执行命令与完整期望-json) 的完整期望 JSON 逐字节一致**。
- **输入校验与失败行为**：同设备同端口的自连、空文件/表头缺失或不符、仅正确表头且无有效数据记录、非空数据行列数不为 4 或字段为空/仅空白、畸形 CSV 或显式 NUL 检查（解码后、表头/无记录检查前报 `P_CSV`）、非法设备 ID、缺文件、非法 UTF-8、输出目录不可写或替换失败，都在**写包之前**向 stderr 输出一行 JSON 诊断（`severity`/`code`/`message`，带定位时附 `line`/`entry`）并以退出码 `2` 结束；不打印 traceback、不产生假成功，**不是 assert**（`python3 -O` 下同样生效）；写文件用临时文件 + 原子替换，失败保留旧输出并清理自己的临时文件。同设备**不同**端口的连接合法并保留（只会得到标准校验的 `W_LOOP` 警告）。
- **快速自检只覆盖**：默认样例的数量 2/2/1、ID 唯一且合法、端口归属存在、链路两端引用存在、无自连、链路层属于两端设备、每条链路有来源、默认样例的双向证据行号 2/3；自检失败同样走 `P_SELF_CHECK` 诊断与退出码 `2`（不用 assert）。它**不覆盖**完整 v1.0 的字节/深度/实体限额、重复对象键、BOM、名称控制字符、组森林/环、`supports` 方向、`forward`/`both` 之外的全部语义等；这些交给 [§1.5](#15-离线校验与最小断言) 与[附录 A](#附录-a-参考校验器完整源码verify_packagepy) 的参考校验器，或仓库的 `topo-core` 校验与契约测试。

**第 1 步：保存为 `lldp_min.py`**

```python
#!/usr/bin/env python3
"""最短路径：读 LLDP CSV，按端口端点归并成标准信息包 v1.0，并做最小自检。"""
import csv, hashlib, json, os, re, sys, tempfile

SAMPLE = """local_device,local_port,remote_device,remote_port
ACC-01,GE0/0/48,CORE-01,GE1/0/1
CORE-01,GE1/0/1,ACC-01,GE0/0/48
"""
HEADER = ["local_device", "local_port", "remote_device", "remote_port"]
ID_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._:-]*$")


def fail(code, message, line=None, entry=None):
    record = {"severity": "error", "code": code, "message": message}
    if line is not None:
        record["line"] = line
    if entry is not None:
        record["entry"] = entry
    print(json.dumps(record, ensure_ascii=False), file=sys.stderr)
    raise SystemExit(2)


def read_rows(text, source):
    # ← 替换这里：解析你自己的采集文件；返回 (行号, 本端设备, 本端端口, 对端设备, 对端端口, 原始记录)
    if "\x00" in text:
        fail("P_CSV", "CSV 语法错误: line contains NUL", None, source)
    try:
        rows = list(csv.reader(text.splitlines(), strict=True))
    except csv.Error as exc:
        fail("P_CSV", f"CSV 语法错误: {exc}", None, source)
    if not rows or [c.strip() for c in rows[0]] != HEADER:
        fail("P_MISSING_HEADER", "CSV 表头应为: " + ",".join(HEADER), 1, source)
    out = []
    for line, raw in enumerate(rows[1:], 2):
        if not raw or all(not c.strip() for c in raw):
            continue
        if len(raw) != 4 or any(not c.strip() for c in raw):
            fail("P_INVALID_ROW", f"第 {line} 行应有 4 个非空字段", line, source)
        ld, lp, rd, rp = (c.strip() for c in raw)
        for value, field in ((ld, "local_device"), (rd, "remote_device")):
            if not value or len(value) > 128 or not ID_RE.fullmatch(value):
                fail("P_INVALID_ID", f"{field} 不是合法稳定 ID: {value!r}", line, field)
        if (ld, lp) == (rd, rp):
            fail("P_SELF_ENDPOINT", "链路两端是同一设备的同一端口", line, source)
        out.append((line, ld, lp, rd, rp, ",".join(raw)))
    if not out:
        fail("P_EMPTY_INPUT", "没有可解析的 LLDP 邻居记录", None, source)
    return out


def port_id(device, port):
    # ← 可替换：有接口永久编号时优先用它；示例把 / 等非法字符换成 _（冲突在 allocate_port_ids 消解）
    return f"{device}:" + ("".join(c if re.match(r"[A-Za-z0-9._:-]", c) else "_" for c in port) or "port")


def allocate_port_ids(pairs):
    """按 (设备, 端口名) 排序后全局分配唯一端口 ID：第一个用基名，其后依次 .2、.3…"""
    used, mapping = set(), {}
    for device, port in sorted(set(pairs)):
        base = port_id(device, port)
        candidate, n = base, 2
        while candidate in used:
            candidate, n = f"{base}.{n}", n + 1
        if len(candidate) > 128:
            fail("P_INVALID_ID", f"端口 ID 超过 128 字节: {candidate}", None, f"{device}:{port}")
        used.add(candidate)
        mapping[(device, port)] = candidate
    return mapping


def build(rows, source):
    pairs = {(d, p) for _, ld, lp, rd, rp, _ in rows for d, p in ((ld, lp), (rd, rp))}
    ids = allocate_port_ids(pairs)
    nodes = [{"id": d, "name": d, "layers": ["physical"]} for d in sorted({d for d, _ in pairs})]
    ports = [{"id": ids[(d, p)], "node_id": d, "name": p} for d, p in sorted(pairs)]
    links = {}
    for line, ld, lp, rd, rp, record in rows:
        a, b = ids[(ld, lp)], ids[(rd, rp)]
        first, second = sorted((a, b))
        side = "a" if a == first else "b"
        digest = hashlib.sha256(f"{first}\n{second}".encode("utf-8")).hexdigest()[:16]
        link = links.setdefault((first, second), {
            "id": f"lldp-{digest}", "layer": "physical", "source_port": first,
            "target_port": second, "direction": "both",
            "extensions": {"org.easytopo.evidence": {"state": "confirmed", "sides": [], "sources": []}}})
        ev = link["extensions"]["org.easytopo.evidence"]
        ev["sides"] = sorted(set(ev["sides"]) | {side})
        ev["sources"].append({"file": source, "line": line, "side": side, "record": record})
    return {"schema_version": "1.0", "network_id": "campus-lldp", "name": "LLDP 邻居快照",
            "nodes": nodes, "ports": ports, "links": [links[k] for k in sorted(links)]}


def self_check(pkg, is_sample):
    nodes, ports, links = pkg["nodes"], pkg["ports"], pkg["links"]
    node_ids, port_ids = {n["id"] for n in nodes}, {p["id"] for p in ports}
    owner = {p["id"]: p["node_id"] for p in ports}
    layers = {n["id"]: n["layers"] for n in nodes}
    bad = []
    if any(len(i) > 128 or not ID_RE.fullmatch(i) for i in node_ids | port_ids | {l["id"] for l in links}):
        bad.append("稳定 ID 不合法")
    if len(node_ids) != len(nodes) or len(port_ids) != len(ports) or len({l["id"] for l in links}) != len(links):
        bad.append("ID 重复")
    if any(owner[p] not in node_ids for p in port_ids):
        bad.append("端口引用了不存在的设备")
    for link in links:
        src, dst = link["source_port"], link["target_port"]
        ev = link["extensions"]["org.easytopo.evidence"]
        if src not in port_ids or dst not in port_ids:
            bad.append(f"链路 {link['id']} 引用缺失")
        elif src == dst:
            bad.append(f"链路 {link['id']} 自连")
        elif any(link["layer"] not in layers.get(owner.get(p), ()) for p in (src, dst)):
            bad.append(f"链路 {link['id']} 的设备缺少链路层")
        if not ev["sources"]:
            bad.append(f"链路 {link['id']} 缺少来源")
    if is_sample and ((len(nodes), len(ports), len(links)) != (2, 2, 1) or
                      links[0]["extensions"]["org.easytopo.evidence"]["sides"] != ["a", "b"] or
                      [s["line"] for s in links[0]["extensions"]["org.easytopo.evidence"]["sources"]] != [2, 3]):
        bad.append("默认样例应为 2 设备/2 端口/1 链路，证据 sides a/b、行号 2/3")
    if bad:
        fail("P_SELF_CHECK", "自检失败: " + "; ".join(bad), None, pkg["network_id"])
    print(f"自检通过: {len(nodes)} 设备, {len(ports)} 端口, {len(links)} 链路")


def write_package(pkg, dst):
    directory = os.path.dirname(os.path.abspath(dst)) or "."
    temp_path = None
    try:
        fd, temp_path = tempfile.mkstemp(prefix=".lldp-", suffix=".tmp", dir=directory)
        with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as handle:
            json.dump(pkg, handle, ensure_ascii=False, indent=2)
            handle.write("\n")
        os.replace(temp_path, dst)
        temp_path = None
    except OSError as exc:
        fail("P_OUTPUT_IO", f"无法写出 {dst}: {exc.strerror or exc}；原输出保持不变", None, dst)
    finally:
        if temp_path is not None and os.path.exists(temp_path):
            try:
                os.unlink(temp_path)
            except OSError:
                pass


def main():
    if len(sys.argv) > 3:
        fail("P_USAGE", "用法: python3 -B lldp_min.py [输入.csv] [输出.topo.json]", None, "lldp_min.py")
    src = sys.argv[1] if len(sys.argv) > 1 else None
    dst = sys.argv[2] if len(sys.argv) > 2 else "campus-lldp.topo.json"
    text, source = SAMPLE, "lldp_neighbors.csv"
    if src:
        source = os.path.basename(src)
        try:
            with open(src, "rb") as handle:
                data = handle.read()
        except OSError as exc:
            fail("P_INPUT_IO", f"无法读取输入 {src}: {exc.strerror or exc}", None, source)
        try:
            text = data.decode("utf-8-sig")
        except UnicodeDecodeError as exc:
            fail("P_DECODE", f"输入不是合法 UTF-8（字节偏移 {exc.start}）", None, source)
    pkg = build(read_rows(text, source), source)  # 默认样例是假设数据
    self_check(pkg, is_sample=src is None)
    write_package(pkg, dst)
    print(f"已写出 {dst}")


if __name__ == "__main__":
    main()
```

**第 2 步：运行一条命令**

```sh
python3 -B lldp_min.py
```

期望输出（同一目录生成 `campus-lldp.topo.json`，内容与 [§1.4](#14-执行命令与完整期望-json) 一致）：

```text
自检通过: 2 设备, 2 端口, 1 链路
已写出 campus-lldp.topo.json
```

读取自己的同格式 CSV：`python3 -B lldp_min.py lldp_neighbors.csv my.topo.json`（此时自检仍检查 ID、引用、层和来源，但不强制 2/2/1；`my.topo.json` 可继续用进阶校验器检查）。输入不合法时 stderr 只有一行 JSON 诊断（例如 `{"severity": "error", "code": "P_SELF_ENDPOINT", ..., "line": 2, "entry": "selfloop.csv"}`）、退出码 `2`、不写输出文件。

**第 3 步：换成你的采集逻辑**

| 位置 | 作用 | 怎么替换 |
|---|---|---|
| `read_rows()` | 把输入变成统一行记录 | 换成你的文本/二进制/多表解析；只需返回 `(行号, 本端设备, 本端端口, 对端设备, 对端端口, 原始记录)`；原始记录用于证据追溯；保留 `fail(...)` 诊断与退出码 2 的约定 |
| `port_id()` / `allocate_port_ids()` | 端口稳定 ID 的基名与全局消解 | 有接口永久编号/电路编号时优先用永久键；避免用行号、随机数、当前时间；`allocate_port_ids()` 按原始 `(设备, 端口名)` 排序后依次分配 `.2`、`.3`…，保证结果与输入行顺序无关、引用与链路 ID 用实际分配值 |
| `build()` | 归一与包结构 | 改网络名、链路层（`physical/l2/l3`）、方向、状态、扩展命名空间；示例只演示 `physical`/`both` |
| `self_check()` | 快速自检 | 保留引用/唯一性/自连检查；不用 `assert`（`-O` 下仍生效），失败走 `fail("P_SELF_CHECK", ...)`；完整 v1.0 校验请用 §1.5 / 附录 A 或 `topo-core` |
| `write_package()` | 原子写出 | 临时文件 + `os.replace`；失败输出 `P_OUTPUT_IO`、保留旧输出并回收临时文件 |

**第 4 步：从现有入口打开或预览**

- **当前可用的桌面入口**（【已实现】，提交 `8dadbd7` 与 `4da4221` 都有）：在工作区构建后运行 `cargo run -p desktop -- --file "$PWD/campus-lldp.topo.json"`，或直接用桌面应用打开生成的 `.topo.json`（文件路由与直接导入见 [Spec.md](../../../Spec.md) §1 文件路由）。桌面会调用 `topo-core` 校验并显示计数/拓扑。提交 `4da4221` 的桌面另有“插件管理 / 解析插件与采集导入”入口（§5.2）；本文档核对仅做只读取证，未在本机构建或启动桌面。
- **本地校验入口**（D0 可用，见 [§5.6](#56-命令与工具契约) §5.6.2 与 [samples/open-parser/lldp/README.md](../../../samples/open-parser/lldp/README.md)）：`easytopo package check <path> [--json] [--strict]`；从仓库根可直接运行 `cargo run --locked --offline -p easytopo -- package check samples/open-parser/lldp/expected/campus-lldp.topo.json --json`（`--offline` 依赖本机 Cargo 依赖缓存完整，缓存不完整时先准备缓存再在离线环境重跑）。`easytopo package preview` 与其余 `easytopo` 子命令仍为【拟议】，今天不要假定其可运行。

**进阶验证入口**：完整工程脚本与冲突消解/原子写见 [§1.3](#13-文件转包示例lldp_to_packagepy)；完整期望 JSON 见 [§1.4](#14-执行命令与完整期望-json)；参考校验器与最小断言见 [§1.5](#15-离线校验与最小断言) 和[附录 A](#附录-a-参考校验器完整源码verify_packagepy)；负例清单见 [§6.4](#64-可复现负例与修复)；仓库现有契约测试为 `cargo test -p topo-core --test package_contract`（未在本文档任务中运行）。

---

**三句话读懂本册**

1. 解析器只做一件事：把用户自己的采集文件，变成一份 UTF-8、离线可验、语言无关的 **标准信息包 v1.0**；或者（拟议）由宿主把更小的“最小图草案”补全成标准信息包。
2. 校验只有一条路径：外部程序直出的包、`.etplugin` 插件产出的包、未来带 AI 的混合解析结果，最后都必须通过同一个结构/引用/语义校验，失败不替换上次有效图。
3. AI 与 SKILL 只是未来的受限扩展能力（【拟议】，§7）：模型由宿主代理调用，Base URL、Key、模型名和参数留在宿主，解析器只提交有界的输入片段和结构化请求，输出先作为“候选关系”经过同一校验，再决定是否成为已证实拓扑。**v1.0 `.etplugin` 没有这些字段，也不能请求宿主模型代理**（§5.2.4）。

## 阅读状态图例

本文用四个标签区分“现在就能做”和“设计提案”：

| 标签 | 含义 | 读者应如何对待 |
|---|---|---|
| 【已实现】 | 提交 `4da4221` 的仓库代码或测试中确实存在并可运行；标注“提交 `4da4221`”的条目只在该基线存在 | 可直接依赖；本文给出文件与符号依据 |
| 【已有设计】 | [Spec.md](../../../Spec.md)、[数通信息包指南](../../数通信息包指南.md) 等文档已定义，但当前尚未实现或只部分实现 | 可作为契约预期；不要声称今天已经可用 |
| 【拟议】 | 本册新定型的对外契约或交互，尚无实现 | 第三方可按本册独立实现；不得当作现有 CLI/界面能力 |
| 【待验证】 | 方向已定，但缺原型数据或平台实证 | 在设计中保留开关；验收时给出实测证据 |

> **两个静态版本的差别**：本册以提交 `4da42212af6b9724967135de6d57406a948b19ce` 为功能基线；提交 `8dadbd767b67e88faf03d7cb9a4b23e8e3ef5723` 的目录树尚未包含 `4da4221` 新增的离线解析插件、示例包与 `samples/`。文中凡引用只在提交 `4da4221` 存在的路径，都注明“提交 `4da4221` + 相对路径 + 符号”，不写成在提交 `8dadbd7` 中不存在的相对链接；两个提交的逐文件差异见 §9.1。

**需求对照**

| 需求 | 主题 | 本册主要落点 |
|---|---|---|
| R1 | 首次接入与预览 | [最短路径：60 秒先跑通](#最短路径60-秒先跑通)、[§1 快速入门](#1-快速入门r1)、[§1.7 校验/预览/安装步骤](#17-修复后的校验预览与安装验证)、[§5.5 用户交互](#55-用户交互设计) |
| R2 | 包校验、扩展与兼容 | [§3 标准信息包契约](#3-标准信息包-v10-对外契约)、[§3.11 证据与时间](#311-证据与时间扩展约定)、[§3.12 扩展与演进](#312-扩展命名空间与演进兼容)、[§6 错误码](#6-校验诊断与错误码) |
| R3 | 数据归一与可追溯拓扑 | [§1 样例](#1-快速入门r1)、[§3.9 稳定 ID 与去重](#39-稳定-id幂等与跨包去重)、[§3.13 拓扑投影](#313-标准字段到拓扑投影与不完整数据展示) |
| R4 | 方案与业务双向查询 | [§8 进阶案例](#8-进阶案例仓储-pda-经-wlan-访问-wmsr4r5假设)、[§3.14 渐进扩展](#314-渐进扩展包示例) |
| R5 | 异常影响范围 | [§8.4 影响分析](#84-ac-控制转发承载业务与-eth-trunk-影响分析)、[§6 诊断](#6-校验诊断与错误码) |
| R6 | AI 与权限 | [§7 AI、SKILL、权限与隐私](#7-aiskill权限与隐私r6) |
| R7 | 性能与恢复 | [§5.2.4 插件运行与限额](#524-执行协议core-wasm-abi-v10-与权限边界提交-4da4221-已实现)、[§5.3 后续选项](#53-后续设计选项进程型解析器调用协议拟议非-v10-插件)、[§5.5 状态与性能](#55-用户交互设计)、[§10 测试矩阵](#10-测试矩阵交付检查与验收) |

## 目录

- [最短路径：60 秒先跑通](#最短路径60-秒先跑通)
- [0. 路线图与状态声明](#0-路线图与状态声明)
- [1. 快速入门（R1）](#1-快速入门r1)
- [2. 术语、契约分层与状态](#2-术语契约分层与状态)
- [3. 标准信息包 v1.0 对外契约](#3-标准信息包-v10-对外契约)
- [4. 最小图草案（拟议）](#4-最小图草案拟议)
- [5. 接入路径与离线插件](#5-接入路径与离线插件)
- [6. 校验、诊断与错误码](#6-校验诊断与错误码)
- [7. AI、SKILL、权限与隐私（R6）](#7-aiskill权限与隐私r6)
- [8. 进阶案例：仓储 PDA 经 WLAN 访问 WMS（R4/R5，假设）](#8-进阶案例仓储-pda-经-wlan-访问-wmsr4r5假设)
- [9. 现有实现、差距与迁移边界](#9-现有实现差距与迁移边界)
- [10. 测试矩阵、交付检查与验收](#10-测试矩阵交付检查与验收)
- [11. 关键决策、未决问题与待验证](#11-关键决策未决问题与待验证)
- [附录 A 参考校验器完整源码](#附录-a-参考校验器完整源码verify_packagepy)

---

## 0. 路线图与状态声明

### 0.1 读者路线

| 你是谁 | 先读 | 再读 | 交付物 |
|---|---|---|---|
| 第一次写解析器 | [最短路径：60 秒先跑通](#最短路径60-秒先跑通) | [§1.1–§1.6](#11-目录与前置条件)、[§5.1 直出路径](#51-路径-a外部程序直接产包)、[§5.2.5 插件示例验证](#525-从已有示例到离线插件实际运行验证的最短受支持步骤) | 一份可校验 `.topo.json` + 回归脚本（或一个 `.etplugin`） |
| 设计离线解析插件 | [§5.2.1–§5.2.4](#521-插件包格式) | [§6 错误码](#6-校验诊断与错误码)、[§5.2.5 最短步骤](#525-从已有示例到离线插件实际运行验证的最短受支持步骤) | `.etplugin`（`manifest.json` + `parser.wasm`）+ 输入与期望夹具 |
| 接入 AI 能力（未来选项） | [§7.1–§7.6](#71-边界与不变量) | [§7.7 降级](#77-离线与失败降级)、[§5.8 协商路径](#58-能力扩展与版本协商路径拟议) | 候选声明 + 证据引用 + 降级路径（须先立项新协议） |
| 实现宿主/工具 | [§3 契约](#3-标准信息包-v10-对外契约)、[§5.2.4 ABI](#524-执行协议core-wasm-abi-v10-与权限边界提交-4da4221-已实现)、[§6 校验](#6-校验诊断与错误码) | [§9 差距表](#92-与现有实现的差距表) | 校验器、插件管理器、预览/追溯交互 |
| 评估后续进程型选项 | [§5.3 后续选项](#53-后续设计选项进程型解析器调用协议拟议非-v10-插件) | [§5.8 协商路径](#58-能力扩展与版本协商路径拟议) | 立项或否决的评审结论（不是 v1.0 插件） |

### 0.2 现在能做与拟议能力

| 能力 | 状态 | 证据/出处 |
|---|---|---|
| 直接打开并严格校验 `.topo.json`（标准信息包 v1.0） | 【已实现】 | [topo-core lib.rs](../../../crates/topo-core/src/lib.rs)、[validate.rs](../../../crates/topo-core/src/validate.rs)、[package_contract.rs](../../../crates/topo-core/tests/package_contract.rs) |
| 结构/引用/资源/取消诊断与稳定错误码 | 【已实现】 | [diagnostics.rs](../../../crates/topo-core/src/diagnostics.rs)、[fixtures/invalid/manifest.json](../../../fixtures/invalid/manifest.json) |
| 数通语义扩展 `cn.easytopo.datacom` | 【已实现】 | [数通信息包指南](../../数通信息包指南.md)、[datacom.rs](../../../crates/topo-core/src/datacom.rs) |
| 桌面以 `--file` 打开标准包 | 【已实现】 | [apps/desktop/src/cli.rs](../../../apps/desktop/src/cli.rs)、[pipeline.rs](../../../apps/desktop/src/pipeline.rs) |
| `.etplugin`（ZIP + `manifest.json` + `parser.wasm`）清单校验、Core Wasm ABI `et_v1`、输入快照、`PluginRunner`/`plugin-runner` 执行、本机登记与多版本、资源预算与取消 | 【已实现】（提交 `4da4221`；提交 `8dadbd7` 不含这些路径） | [Spec.md](../../../Spec.md) §3、本册 §5.2、§9.1（路径与符号） |
| 桌面“插件管理 / 解析插件与采集导入”：安装本地 `.etplugin`、启用/禁用/切换/回退、采集输入规范化、候选匹配、进度/取消/诊断 | 【已实现】（提交 `4da4221`） | `apps/desktop/src/app/plugin_ui.rs`、`apps/desktop/tests/plugin_flow.rs` |
| 示例插件 `campus-dual-table`（双表与 `campus.dump` → 2/2/1）与随包夹具、已打包 `.etplugin` | 【已实现】（提交 `4da4221`） | `plugins/examples/campus-dual-table`、`samples/plugin-inputs/campus-dual-table`、`samples/plugins/campus-dual-table.etplugin`（§5.2.5） |
| 最小图草案与宿主展开 | 【拟议】 | 本册 §4 |
| 进程型解析器协议、AI/SKILL/宿主机模型代理与插件权限声明 | 【拟议】（后续选项，须走 §5.8 协商） | 本册 §5.3、§5.8、§7；**不在 v1.0 `.etplugin` 中** |
| `easytopo package check` | 【D0 可用】（§5.6.2；源码示例见 [samples/open-parser/lldp/README.md](../../../samples/open-parser/lldp/README.md)） | 本册 §5.6.2、Spec §8.2 D0.1 |
| `easytopo parser ...` / `easytopo package ...` 其余工具命令 | 【拟议】 | 本册 §5.6 |
| 证据追溯、候选关系、业务/容量扩展、网络服务（`network_services`）、业务台账/用户知识、增强语义层（`W_EXTENSION_REF`） | 【拟议】 | 本册 §3.11、§3.14、§8、§8.7 |

> **硬边界**：提交 `8dadbd7` 与 `4da4221` 都没有可独立安装的 `easytopo` 命令，也没有 AI 模型代理、证据追溯界面、进程型插件协议或草案展开器。`.etplugin` 的离线安装、匹配、子进程执行与桌面界面只在提交 `4da4221` 存在（提交 `8dadbd7` 没有对应路径）；本册按 `4da4221` 的规范描述，并在 §5.2.5 给出验证步骤。第 1 节能直接运行的是**文档自带、仅用 Python 标准库的示例脚本**与桌面 `--file`；D0 增量（§8.2 D0.1）起仓库工作区另提供 `easytopo package check`（D0 可用，见 §5.6.2），其余 `easytopo` 命令仍为【拟议】。凡标【拟议】的命令与界面不得在演示中冒充现有功能。

### 0.3 关键决策一览

| 编号 | 决策 | 理由 | 状态 |
|---|---|---|---|
| D1 | 语言无关、离线可验的 UTF-8 JSON 文件入口优先 | 任意语言程序写文件即可接入，无需 SDK、网络或私有运行时 | 【已实现】标准包入口 |
| D2 | 最小图只需稳定设备身份、端点与版本；宿主补全名称/层/状态/坐标并做投影 | 降低解析器作者负担；把规范化与展示策略收回宿主 | 【拟议】§4 草案 |
| D3 | 字段、命令、错误码在本册定型，其他册只引用语义 | 避免三种口径；Schema、样例、错误表集中维护 | 本册规则 |
| D4 | 两条接入路径并存：外部程序直出标准包；离线解析插件 `.etplugin`（v1.0）做安装/匹配/隔离运行/多版本管理；进程型协议只作后续选项 | 简单脚本零安装；复杂解析器可获得匹配、隔离与生命周期管理；避免维护两套并行插件规范 | 直出【已实现】；`.etplugin`【已实现（提交 `4da4221`）】；进程型【拟议】 |
| D5 | 所有解析结果（代码/AI/混合）走同一校验与同一提交边界 | 防止 AI 输出绕过结构、引用和证据约束 | 代码解析与 `.etplugin` 输出【已实现（提交 `4da4221`）】；AI 部分【拟议】 |
| D6 | 模型调用只在宿主代理发生，Key 不下发给解析器 | 最小权限、可审计、离线默认；换模型不改解析器 | 【拟议】§7（v1.0 `.etplugin` 无模型代理） |
| D7 | 关系区分“已证实”与“候选”，候选不得冒充拓扑事实 | 采集缺失时保留推断但不误导影响判断 | 【拟议】§7.5 |
| D8 | 失败不覆盖上次有效图；暂存输出通过校验后才提交 | 解析器崩溃、超时、超限、无效输出都不能污染工程 | 标准包入口【已实现】；`.etplugin` 输出先校验【已实现（提交 `4da4221`）】；工程提交边界【已有设计】 |
| D9 | 复用 v1.0 标准包与 `cn.easytopo.datacom`，新能力只放扩展命名空间 | 保护既有样本、校验器与数通语义 | 【已实现】 |

---

## 1. 快速入门（R1）

本节是**完整工程示例**（进阶）。目标：**写几十行、当场知道对错、能修复**。只想先跑通最短路径，见文首[最短路径：60 秒先跑通](#最短路径60-秒先跑通)；本节保留完整工程示例（单独 CSV 文件、完整转包脚本、期望 JSON、参考校验器与断言、§1.6 的必测变体、预览与安装步骤），用于进阶验证和回归。你只需要 Python 3（本文在 macOS 上用 Python 3.9.6 实测）、一个文本编辑器和本册。无需 EasyTopo、无需联网、无需任何第三方包或私有 SDK。

### 1.1 目录与前置条件

在完整工程示例中，在一个空目录中放入以下四个文件（名称可自定，但命令与代码按此名称书写；最短路径只需其中一个 `lldp_min.py`，无需校验器）：

```text
lldp-demo/
├── lldp_neighbors.csv        # §1.2 合成采集文件
├── lldp_to_package.py        # §1.3 文件转包示例
├── verify_package.py         # 附录 A 离线参考校验器
└── test_lldp.py              # §1.5 最小断言
```

前置：`python3 --version` 能输出版本；不需要 `pip install`。所有脚本都以 `python3 -B` 运行，避免在目录里生成 `__pycache__`。

### 1.2 合成 LLDP 邻居 CSV

`lldp_neighbors.csv`（两份记录互为对向；这是 R1 的合成输入，不对应任何真实设备）：

```csv
local_device,local_port,remote_device,remote_port
ACC-01,GE0/0/48,CORE-01,GE1/0/1
CORE-01,GE1/0/1,ACC-01,GE0/0/48
```

**已知与目标**：已知只有两张邻居表，每行是“本端设备/端口 → 对端设备/端口”。目标是 **2 台设备、2 个端口、1 条物理链路**；两个方向都作为证据记录在同一链路上，且可以追溯到 CSV 行号。LLDP 邻居本身不证明接口处于 `up`，所以状态不写成 `up`，缺省即 `unknown`。

**归一规则（本样例；文首 `lldp_min.py` 与 §1.3 `lldp_to_package.py` 用完全相同的规则）**

1. 一条无向物理链路以两个端点标识的**无序对**为键；对向两行归并为一条链路。端点标识使用**实际分配后的端口 ID**，不是原始接口名。
2. 端点 ID：设备 ID 直接使用设备名（必须满足稳定 ID 语法，否则报 `P_INVALID_ID`）；端口 ID 基名为 `<设备ID>:<接口名净化>`（接口名中的 `/`、空格等非 `[A-Za-z0-9._:-]` 字符逐个替换为 `_`，空结果退化为 `port`）。冲突消解是**确定性、全局、与输入行顺序无关**的：把所有出现的原始端点 `(设备, 端口名)` 按 Unicode 码点排序，逐个分配——基名未被占用就用基名，否则依次尝试 `<基名>.2`、`<基名>.3`…直至未占用；分配后超过 128 字节报 `P_INVALID_ID`。
   - `GE0/0/1` 与 `GE0_0_1` 在同一设备上：排序后 `GE0/0/1` 取 `ACC-01:GE0_0_1`，`GE0_0_1` 取 `ACC-01:GE0_0_1.2`。
   - 若采集里本来就有接口名 `GE0_0_1.2`：它的基名 `ACC-01:GE0_0_1.2` 已被上一步占用，再冲突时取 `ACC-01:GE0_0_1.2.2`（不是复用或覆盖已有 ID）。
   - 多条冲突时后缀按分配顺序连续递增（`.2`、`.3`…）；所有引用（`ports[].id`、`links[].source_port`/`target_port`）、归并键、来源与链路 ID 都使用**实际分配值**。
3. 链路方向写 `both`（LLDP 观测到的是双向可达的一对端口）；链路 ID 由有序端点对哈希得到 `lldp-<16位十六进制>`（`sha256(first + "\n" + second)` 前 16 位，`first`/`second` 是分配后端口 ID 的升序排列），对输入行顺序不敏感。
4. 输出前按 ID 排序节点、端口和链路；同一输入重复执行产生逐字节相同的结果（幂等）。
5. 证据放在链路扩展 `org.easytopo.evidence` 中，记录文件、行号、方向侧与原始记录；这是扩展，不是标准必填字段。
6. **输入校验先于产包**：同一行两端是同一设备的**同一端口**（`(local_device, local_port) == (remote_device, remote_port)`）报 `P_SELF_ENDPOINT`（带行号与文件），在写包之前以退出码 `2` 结束；同设备**不同**端口是合法连接并保留（标准校验只给 `W_LOOP` 警告）。先按现有流程完成 UTF-8 解码（非法字节仍报 `P_DECODE`）；解码成功后显式检查文本中的任何 NUL 字符（命中报 `P_CSV`，消息 `CSV 语法错误: line contains NUL`，不依赖 `csv.reader` 版本行为），再对整个输入做严格 CSV 解析，畸形 CSV（未闭合引号、`"x"y` 等，`csv.reader(..., strict=True)`）优先报 `P_CSV`；解析成功后，空文件或表头缺失/不符报 `P_MISSING_HEADER`，只有正确表头且直接到 EOF 或余下仅空行/所有字段为空或仅空白（含 `,,,`、仅空格字段行）时报 `P_EMPTY_INPUT`，依次检查各条非空数据行，遇到列数不为 4 或部分字段为空/仅空白的记录即报 `P_INVALID_ROW`（失败即止），读写失败分别报 `P_INPUT_IO`/`P_OUTPUT_IO`，参数个数错误报 `P_USAGE`。所有这些都在 stderr 输出一行 JSON 诊断并以退出码 `2` 结束；实现**不使用 assert**，`python3 -O` 下行为相同。
7. **原子写出与失败保留**：先在同目录 `tempfile.mkstemp(prefix=".lldp-", suffix=".tmp")` 写入 JSON（UTF-8 无 BOM、2 空格缩进、单个末尾 LF），再 `os.replace` 到目标；任何失败都不覆盖旧输出、清理自己的临时文件（`.lldp-*.tmp`）并退出 `2`。不要用 `open(dst, "w")` 直接写最终文件。

### 1.3 文件转包示例：`lldp_to_package.py`

完整、可复制、仅用标准库。读取 CSV（严格解码、解码后显式拒绝输入中的任何 NUL 字符、再严格 CSV 解析）、校验稳定 ID 与同端口自连、按原始端点排序后全局分配端口 ID、归并双向记录、按固定顺序写出 UTF-8 JSON；写文件采用临时文件加原子替换，任何失败都输出一行 JSON 诊断并以退出码 `2` 结束（旧文件保留、自己的临时文件回收、无 traceback）。

```python
#!/usr/bin/env python3
"""把合成 LLDP 邻居 CSV 转成 EasyTopo 标准信息包 v1.0（仅用 Python 3 标准库）。"""
import csv
import hashlib
import json
import os
import re
import sys
import tempfile

ID_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._:-]*$")
HEADER = ["local_device", "local_port", "remote_device", "remote_port"]
EVIDENCE_NS = "org.easytopo.evidence"
NETWORK_ID = "campus-lldp"
NETWORK_NAME = "LLDP 邻居快照"
USAGE = "用法: python3 -B lldp_to_package.py <lldp_neighbors.csv> <out.topo.json>"


def fail(code, message, line=None, entry=None):
    record = {"severity": "error", "code": code, "message": message}
    if line is not None:
        record["line"] = line
    if entry is not None:
        record["entry"] = entry
    print(json.dumps(record, ensure_ascii=False), file=sys.stderr)
    raise SystemExit(2)


def check_id(value, line, field):
    if not value or len(value) > 128 or not ID_RE.fullmatch(value):
        fail("P_INVALID_ID", f"{field} 不是合法稳定 ID: {value!r}", line, field)


def slug(text):
    return "".join(ch if re.match(r"[A-Za-z0-9._:-]", ch) else "_" for ch in text) or "port"


def build_port_ids(endpoints):
    """按 (device, port_name) 排序后全局分配唯一端口 ID：第一个用基名，其后依次 .2、.3…"""
    used, mapping = set(), {}
    for device, port in sorted(set(endpoints)):
        base = f"{device}:{slug(port)}"
        candidate, n = base, 2
        while candidate in used:
            candidate, n = f"{base}.{n}", n + 1
        if len(candidate) > 128:
            fail("P_INVALID_ID", f"端口 ID 超过 128 字节: {candidate}", None, f"{device}:{port}")
        used.add(candidate)
        mapping[(device, port)] = candidate
    return mapping


def read_observations(text, source):
    if "\x00" in text:
        fail("P_CSV", "CSV 语法错误: line contains NUL", None, source)
    try:
        rows = list(csv.reader(text.splitlines(), strict=True))
    except csv.Error as exc:
        fail("P_CSV", f"CSV 语法错误: {exc}", None, source)
    if not rows or [cell.strip() for cell in rows[0]] != HEADER:
        fail("P_MISSING_HEADER", f"表头必须为 {','.join(HEADER)}", 1, source)
    observations = []
    for line_no, raw in enumerate(rows[1:], start=2):
        if not raw or all(not cell.strip() for cell in raw):
            continue
        if len(raw) != 4 or any(not cell.strip() for cell in raw):
            fail("P_INVALID_ROW", "每行必须有四个非空字段", line_no, source)
        local_device, local_port, remote_device, remote_port = (
            cell.strip() for cell in raw
        )
        check_id(local_device, line_no, "local_device")
        check_id(remote_device, line_no, "remote_device")
        if (local_device, local_port) == (remote_device, remote_port):
            fail("P_SELF_ENDPOINT", "链路端点不能是同一个端口", line_no, source)
        observations.append({
            "line": line_no,
            "local_device": local_device,
            "local_port": local_port,
            "remote_device": remote_device,
            "remote_port": remote_port,
            "record": ",".join(raw),
        })
    if not observations:
        fail("P_EMPTY_INPUT", "没有可解析的 LLDP 邻居记录", None, source)
    return observations


def write_package(package, dst):
    """临时文件 + 原子替换；任何失败都保留旧输出并清理自己的临时文件。"""
    directory = os.path.dirname(os.path.abspath(dst)) or "."
    temp_path = None
    try:
        fd, temp_path = tempfile.mkstemp(prefix=".lldp-", suffix=".tmp", dir=directory)
        with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as handle:
            json.dump(package, handle, ensure_ascii=False, indent=2)
            handle.write("\n")
        os.replace(temp_path, dst)
        temp_path = None
    except OSError as exc:
        fail("P_OUTPUT_IO", f"无法写出 {dst}: {exc.strerror or exc}；原输出保持不变", None, dst)
    finally:
        if temp_path is not None and os.path.exists(temp_path):
            try:
                os.unlink(temp_path)
            except OSError:
                pass


def main(argv):
    if len(argv) != 3:
        fail("P_USAGE", USAGE, None, "lldp_to_package.py")
    src, dst = argv[1], argv[2]
    source = os.path.basename(src)
    try:
        with open(src, "rb") as handle:
            data = handle.read()
    except OSError as exc:
        fail("P_INPUT_IO", f"无法读取输入 {src}: {exc.strerror or exc}", None, source)
    try:
        text = data.decode("utf-8-sig")
    except UnicodeDecodeError as exc:
        fail("P_DECODE", f"输入不是合法 UTF-8（字节偏移 {exc.start}）", None, source)

    observations = read_observations(text, source)

    pairs = set()
    for obs in observations:
        pairs.add((obs["local_device"], obs["local_port"]))
        pairs.add((obs["remote_device"], obs["remote_port"]))
    port_ids = build_port_ids(pairs)

    devices = sorted({device for device, _ in pairs})
    ports = [
        {"id": port_ids[(device, port)], "node_id": device, "name": port}
        for device, port in sorted(pairs)
    ]

    links = {}
    for obs in observations:
        id_a = port_ids[(obs["local_device"], obs["local_port"])]
        id_b = port_ids[(obs["remote_device"], obs["remote_port"])]
        if id_a <= id_b:
            a, b, side = id_a, id_b, "a"
        else:
            a, b, side = id_b, id_a, "b"
        digest = hashlib.sha256(f"{a}\n{b}".encode("utf-8")).hexdigest()[:16]
        entry = links.setdefault((a, b), {
            "id": f"lldp-{digest}",
            "source_port": a,
            "target_port": b,
            "sources": [],
        })
        entry["sources"].append({
            "file": source,
            "line": obs["line"],
            "side": side,
            "record": obs["record"],
        })

    link_array = []
    for (a, b), entry in sorted(links.items()):
        sides = sorted({item["side"] for item in entry["sources"]})
        link_array.append({
            "id": entry["id"],
            "layer": "physical",
            "source_port": a,
            "target_port": b,
            "direction": "both",
            "extensions": {
                EVIDENCE_NS: {
                    "state": "confirmed",
                    "sides": sides,
                    "sources": entry["sources"],
                }
            },
        })

    package = {
        "schema_version": "1.0",
        "network_id": NETWORK_ID,
        "name": NETWORK_NAME,
        "nodes": [
            {"id": device, "name": device, "layers": ["physical"]} for device in devices
        ],
        "ports": ports,
        "links": link_array,
    }
    write_package(package, dst)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
```

说明：脚本里的 `P_INVALID_ID`、`P_MISSING_HEADER`、`P_INVALID_ROW`、`P_SELF_ENDPOINT`、`P_EMPTY_INPUT`、`P_CSV`、`P_DECODE`、`P_INPUT_IO`、`P_OUTPUT_IO`、`P_USAGE` 是示例脚本的运行时诊断码（以 `P_` 起始，见 [§6.3.3](#633-拟议上游文档脚本代码不是-v10-插件-abi-的一部分)）。它们描述“输入/输出不合法”，不是标准包的结构错误；所有失败路径都只向 stderr 写一行 JSON 诊断并以退出码 `2` 结束，不写输出文件、保留旧输出、不打印 traceback。`verify_package.py`（附录 A）保持另一约定：包有 `error` 诊断时退出码 `1`（用法错误 `2`）。

### 1.4 执行命令与完整期望 JSON

```sh
cd lldp-demo
python3 -B lldp_to_package.py lldp_neighbors.csv campus-lldp.topo.json
```

生成 `campus-lldp.topo.json`，完整内容应与下面逐字一致（缩进 2 空格、UTF-8 无 BOM、以单个换行结束）：

```json
{
  "schema_version": "1.0",
  "network_id": "campus-lldp",
  "name": "LLDP 邻居快照",
  "nodes": [
    {
      "id": "ACC-01",
      "name": "ACC-01",
      "layers": [
        "physical"
      ]
    },
    {
      "id": "CORE-01",
      "name": "CORE-01",
      "layers": [
        "physical"
      ]
    }
  ],
  "ports": [
    {
      "id": "ACC-01:GE0_0_48",
      "node_id": "ACC-01",
      "name": "GE0/0/48"
    },
    {
      "id": "CORE-01:GE1_0_1",
      "node_id": "CORE-01",
      "name": "GE1/0/1"
    }
  ],
  "links": [
    {
      "id": "lldp-556ab3c7ff21893d",
      "layer": "physical",
      "source_port": "ACC-01:GE0_0_48",
      "target_port": "CORE-01:GE1_0_1",
      "direction": "both",
      "extensions": {
        "org.easytopo.evidence": {
          "state": "confirmed",
          "sides": [
            "a",
            "b"
          ],
          "sources": [
            {
              "file": "lldp_neighbors.csv",
              "line": 2,
              "side": "a",
              "record": "ACC-01,GE0/0/48,CORE-01,GE1/0/1"
            },
            {
              "file": "lldp_neighbors.csv",
              "line": 3,
              "side": "b",
              "record": "CORE-01,GE1/0/1,ACC-01,GE0/0/48"
            }
          ]
        }
      }
    }
  ]
}
```

核对点：`nodes` 2 项、`ports` 2 项、`links` 1 项；链路两端恰为 `ACC-01:GE0_0_48` 与 `CORE-01:GE1_0_1`；`direction` 为 `both`；`sides` 为 `["a","b"]`，`sources` 行号为 2、3。除名称外的可选项（`tier`、`status`、`groups`、`position` 等）均省略，由宿主归一化（见 [§3.7](#37-共享类型默认值与归一化)）。

实测核对（2027-01-01，Python 3.9.6）：`lldp_min.py` 默认输出与 `lldp_to_package.py lldp_neighbors.csv campus-lldp.topo.json` 的输出均与上面的代码块逐字节一致（1,303 字节、65 行、以单个 LF 结束，SHA256 `314a9b3dddc02f4ea4d874e3b29ddb304fc25c1bc2dcdf4ad1a6af0e49afef5a`）。

### 1.5 离线校验与最小断言

先把[附录 A](#附录-a-参考校验器完整源码verify_packagepy) 的 `verify_package.py` 原样保存到同一目录，然后运行：

```sh
python3 -B verify_package.py campus-lldp.topo.json
```

期望输出：stdout 为空，stderr 为 `errors=0 warnings=0`，退出码 `0`。

`test_lldp.py` 把 R1 的期望与 §1.6 的必测变体写成最小断言（173 行，只调用同目录脚本，不联网）：

```python
#!/usr/bin/env python3
"""R1 最小断言：不联网、不依赖 EasyTopo，只调用同目录示例脚本。"""
import copy
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CONVERT = os.path.join(HERE, "lldp_to_package.py")
MINIMAL = os.path.join(HERE, "lldp_min.py")
VERIFY = os.path.join(HERE, "verify_package.py")
CSV_HEADER = "local_device,local_port,remote_device,remote_port\n"
SAMPLE_ROWS = (
    "ACC-01,GE0/0/48,CORE-01,GE1/0/1\n"
    "CORE-01,GE1/0/1,ACC-01,GE0/0/48\n"
)


def run(args, optimize=False):
    flags = [sys.executable, "-B"] + (["-O"] if optimize else [])
    return subprocess.run(flags + args, capture_output=True, text=True)


def write(path, text):
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(text)
    return path


def convert(work, name, rows):
    csv_path = write(os.path.join(work, f"{name}.csv"), CSV_HEADER + rows)
    out_path = os.path.join(work, f"{name}.topo.json")
    result = run([CONVERT, csv_path, out_path])
    assert result.returncode == 0, result.stderr
    return out_path


def diagnose(result):
    assert "Traceback" not in result.stderr, result.stderr
    return [json.loads(line) for line in result.stderr.splitlines() if line.strip()]


def verify(path):
    result = run([VERIFY, path])
    records = [json.loads(line) for line in result.stdout.splitlines() if line.strip()]
    return result.returncode, records


def diagnostics_for(records, code):
    return [r for r in records if r["code"] == code]


def main():
    with tempfile.TemporaryDirectory(prefix="r1-", dir=HERE) as work:
        # 1) R1 期望计数与双向归一
        out = convert(work, "lldp", SAMPLE_ROWS)
        first_bytes = open(out, "rb").read()
        pkg = json.loads(first_bytes)
        assert (len(pkg["nodes"]), len(pkg["ports"]), len(pkg["links"])) == (2, 2, 1), pkg
        link = pkg["links"][0]
        assert {link["source_port"], link["target_port"]} == {
            "ACC-01:GE0_0_48", "CORE-01:GE1_0_1"}
        assert link["layer"] == "physical" and link["direction"] == "both"
        evidence = link["extensions"]["org.easytopo.evidence"]
        assert evidence["state"] == "confirmed" and evidence["sides"] == ["a", "b"]
        assert [s["line"] for s in evidence["sources"]] == [2, 3]
        rc, records = verify(out)
        assert rc == 0 and not [r for r in records if r["severity"] == "error"], records

        # 2) 重复运行幂等、字节一致
        rerun = convert(work, "lldp", SAMPLE_ROWS)
        assert open(rerun, "rb").read() == first_bytes

        # 3) 重复行不产生第二条链路
        duplicated = convert(work, "duplicate", SAMPLE_ROWS + SAMPLE_ROWS)
        dup_pkg = json.loads(open(duplicated, "rb").read())
        assert (len(dup_pkg["nodes"]), len(dup_pkg["ports"]), len(dup_pkg["links"])) == (2, 2, 1)
        assert dup_pkg["links"][0]["id"] == link["id"]
        assert len(dup_pkg["links"][0]["extensions"]["org.easytopo.evidence"]["sources"]) == 4

        # 4) 并行物理链路按不同端口区分，不合并
        parallel = convert(work, "parallel", SAMPLE_ROWS +
                           "ACC-01,GE0/0/47,CORE-01,GE1/0/2\n"
                           "CORE-01,GE1/0/2,ACC-01,GE0/0/47\n")
        parallel_pkg = json.loads(open(parallel, "rb").read())
        assert (len(parallel_pkg["nodes"]), len(parallel_pkg["ports"]), len(parallel_pkg["links"])) == (2, 4, 2)
        assert len({item["id"] for item in parallel_pkg["links"]}) == 2

        # 5) 悬空端点：字段路径、修正、重验
        broken = copy.deepcopy(pkg)
        broken["links"][0]["target_port"] = "CORE-01:GE9_9_9"
        broken_path = os.path.join(work, "dangling.topo.json")
        with open(broken_path, "w", encoding="utf-8", newline="\n") as handle:
            json.dump(broken, handle, ensure_ascii=False, indent=2)
        rc, records = verify(broken_path)
        assert rc == 1
        errors = diagnostics_for(records, "E_REF")
        assert any(r["pointer"] == "/links/0/target_port" and r["entry"] == "CORE-01:GE9_9_9" for r in errors), records
        corrected = copy.deepcopy(broken)
        corrected["links"][0]["target_port"] = link["target_port"]
        fixed_path = os.path.join(work, "fixed.topo.json")
        with open(fixed_path, "w", encoding="utf-8", newline="\n") as handle:
            json.dump(corrected, handle, ensure_ascii=False, indent=2)
        rc, records = verify(fixed_path)
        assert rc == 0 and not [r for r in records if r["severity"] == "error"], records

        # 6) 端口 ID 冲突：GE0/0/1 与 GE0_0_1 按原始端点排序后分配不同 ID，两脚本一致
        conflict_csv = write(os.path.join(work, "conflict.csv"), CSV_HEADER +
                             "ACC-01,GE0/0/1,CORE-01,GE1/0/1\n"
                             "ACC-01,GE0_0_1,CORE-01,GE1/0/1\n")
        out_a, out_b = os.path.join(work, "conflict-a.topo.json"), os.path.join(work, "conflict-b.topo.json")
        assert run([CONVERT, conflict_csv, out_a]).returncode == 0
        assert run([MINIMAL, conflict_csv, out_b]).returncode == 0
        assert open(out_a, "rb").read() == open(out_b, "rb").read()
        conflict_pkg = json.loads(open(out_a, "rb").read())
        assert {p["name"]: p["id"] for p in conflict_pkg["ports"]} == {
            "GE0/0/1": "ACC-01:GE0_0_1", "GE0_0_1": "ACC-01:GE0_0_1.2", "GE1/0/1": "CORE-01:GE1_0_1"}
        assert {(item["source_port"], item["target_port"]) for item in conflict_pkg["links"]} == {
            ("ACC-01:GE0_0_1", "CORE-01:GE1_0_1"), ("ACC-01:GE0_0_1.2", "CORE-01:GE1_0_1")}
        rc, records = verify(out_a)
        assert rc == 0 and not records, records

        # 7) 输入错误：定位诊断、退出码 2、不产包；python -O 同样有效
        cases = (
            ("self-loop", "ACC-01,GE0/0/1,ACC-01,GE0/0/1\n", "P_SELF_ENDPOINT"),
            ("empty", "", "P_EMPTY_INPUT"),
            ("bad-row", "ACC-01,GE0/0/1,CORE-01\n", "P_INVALID_ROW"),
            ("bad-quote", 'ACC-01,"GE0/0/1,CORE-01,GE1/0/1\n', "P_CSV"),
        )
        for name, rows, code in cases:
            csv_path = write(os.path.join(work, f"{name}.csv"), CSV_HEADER + rows)
            for script in (CONVERT, MINIMAL):
                out_path = os.path.join(work, f"{name}.out.json")
                for optimized in (False, True):
                    result = run([script, csv_path, out_path], optimize=optimized)
                    records = diagnose(result)
                    assert result.returncode == 2 and [r["code"] for r in records] == [code], (name, result.stderr)
                    assert not os.path.exists(out_path)
                if code == "P_SELF_ENDPOINT":
                    assert records[0]["line"] == 2 and records[0]["entry"] == f"{name}.csv", records

        # 8) 输入/输出 I/O 失败：退出码 2、旧输出保留、无临时文件残留
        csv_ok = write(os.path.join(work, "ok.csv"), CSV_HEADER + SAMPLE_ROWS)
        bad_utf8 = os.path.join(work, "bad.bin")
        with open(bad_utf8, "wb") as handle:
            handle.write(b"\xff\xfe\x00bad")
        keep = write(os.path.join(work, "keep.topo.json"), '{"old": true}\n')
        for script in (CONVERT, MINIMAL):
            missing = run([script, os.path.join(work, "nope.csv"), os.path.join(work, "m.json")])
            assert missing.returncode == 2 and diagnose(missing)[0]["code"] == "P_INPUT_IO", missing.stderr
            undecodable = run([script, bad_utf8, os.path.join(work, "u.json")])
            assert undecodable.returncode == 2 and diagnose(undecodable)[0]["code"] == "P_DECODE", undecodable.stderr
            failed = run([script, os.path.join(work, "self-loop.csv"), keep])
            assert failed.returncode == 2 and open(keep, encoding="utf-8").read() == '{"old": true}\n'
            baddir = run([script, csv_ok, os.path.join(work, "missing-dir", "x.json")])
            assert baddir.returncode == 2 and diagnose(baddir)[0]["code"] == "P_OUTPUT_IO", baddir.stderr
        assert not [n for n in os.listdir(work) if n.startswith(".lldp-")], os.listdir(work)
        assert run([CONVERT]).returncode == 2 and diagnose(run([CONVERT]))[0]["code"] == "P_USAGE"

        # 9) 同设备不同端口是合法连接（仅 W_LOOP 警告），不被拒绝
        loop_csv = write(os.path.join(work, "loop.csv"), CSV_HEADER + "ACC-01,GE0/0/1,ACC-01,GE0/0/2\n")
        loop_out = os.path.join(work, "loop.topo.json")
        assert run([CONVERT, loop_csv, loop_out]).returncode == 0
        rc, records = verify(loop_out)
        assert rc == 0 and [r["code"] for r in records] == ["W_LOOP"], records

        print("R1_OK nodes=2 ports=2 links=1 parallel_links=2 duplicate_links=1 dangling_pointer=/links/0/target_port")


if __name__ == "__main__":
    main()
```

运行：

```sh
python3 -B test_lldp.py
```

期望最后一行：

```text
R1_OK nodes=2 ports=2 links=1 parallel_links=2 duplicate_links=1 dangling_pointer=/links/0/target_port
```

### 1.6 必测变体（§1.6.1–§1.6.6）：对错当场可见

#### 1.6.1 重复输入：幂等

- 在 CSV 末尾再追加一遍两行对向记录，重新运行转换器。期望节点/端口/链路仍为 2/2/1，链路 ID 不变；`sources` 变成 4 条（行号 2、3、4、5 均保留）。重复行不会生成第二条链路。
- 同一输入连续执行两次，`cmp -s` 比较两份输出应一致（`test_lldp.py` 已断言字节相等）。宿主再次导入同一包也应按 [§3.9](#39-稳定-id幂等与跨包去重) 视为无变化或合并证据，而不是新增第二张图。

#### 1.6.2 并行物理链路：不能合并

追加另一组端口对（不要与第一组共用端口）：

```csv
ACC-01,GE0/0/47,CORE-01,GE1/0/2
CORE-01,GE1/0/2,ACC-01,GE0/0/47
```

重新生成后，期望 **2 台设备、4 个端口、2 条链路**，两条链路 ID 不同（第二条为 `lldp-e4eb31764fde6167`）。它们都保留在包中，宿主不得因为“同一对设备”而合并；画布可按 [03-architecture.md](./03-architecture.md) 的并行边分槽展示，但原始链路 ID 不能丢。

#### 1.6.3 悬空端点：字段路径与修正

把已生成的 `campus-lldp.topo.json` 中 `links[0].target_port` 手工改为不存在的 `CORE-01:GE9_9_9`（或让采集端写错接口号），运行：

```sh
python3 -B verify_package.py campus-lldp.topo.json
```

参考校验器返回退出码 `1`，stdout 为两行诊断（JSON Lines：每行一个独立 JSON 对象；字段顺序可能与实现有关，内容一致），stderr 为 `errors=1 warnings=1`：

```jsonl
{"severity": "error", "code": "E_REF", "message": "link 'lldp-556ab3c7ff21893d' references missing target_port port 'CORE-01:GE9_9_9'", "pointer": "/links/0/target_port", "entry": "CORE-01:GE9_9_9", "entity_id": "lldp-556ab3c7ff21893d"}
{"severity": "warning", "code": "W_ISOLATED", "message": "node 'CORE-01' has no links and will be placed in the isolated region", "pointer": "/nodes/1", "entry": "links=0", "entity_id": "CORE-01"}
```

> 这两行是逐行独立的 JSON 对象（JSON Lines），不是同一个 JSON 文档：按整块 `json.loads` 解析会在第二行得到 `Extra data`；应按行解析（例如 `[json.loads(line) for line in out.splitlines() if line.strip()]`，§1.5 的脚本即如此读取）。

第一条 `E_REF` 是根因：`CORE-01` 的唯一端口 `CORE-01:GE1_0_1` 原本通过这条链路连接 `ACC-01`；把 `target_port` 改错后 `CORE-01` 不再有任何有效链路端点，因此同一次校验还会得到第二条 `W_ISOLATED` 警告（修好 `target_port` 后消失）。`topo-core` 对同一输入同样给出这两条诊断，差异是：`message` 用 Rust `{:?}` 的双引号；`E_REF` 带 `"line": 38, "column": 22`（第 38 行 `      "target_port": "CORE-01:GE9_9_9",` 中 `target_port` 值开引号位于第 22 列）；`W_ISOLATED` 带节点对象起始位置的 `"line": 13, "column": 5`；`E_REF` 字段顺序为 `severity, code, message, pointer, entry, line, column, entity_id`。参考脚本不输出 `line`/`column`，模型见 §6.2、逐夹具差异见 §6.4。

| 你要找的 | 值 |
|---|---|
| 错误码 | `E_REF`（引用缺失，`severity` 为 `error`） |
| 附带警告 | `W_ISOLATED`（`severity` 为 `warning`）：`pointer` 为 `/nodes/1`，`entry` 为 `links=0`，`entity_id` 为 `CORE-01`；修好端点后消失 |
| 字段路径 | `/links/0/target_port`（JSON Pointer，数组从 0 开始） |
| 缺失的 ID | `CORE-01:GE9_9_9`（`entry`） |
| 相关实体 | 链路 `lldp-556ab3c7ff21893d`（`entity_id`） |
| 修正 A | 把字段改回已存在的 `CORE-01:GE1_0_1` |
| 修正 B | 如果采集确实发现了新端口，先在 `/ports` 增加 `{"id":"CORE-01:GE9_9_9","node_id":"CORE-01","name":"GE9/9/9"}`，并让 `CORE-01.layers` 含 `physical`；不能只改链路引用 |
| 修正 C | 在源 CSV 修正接口名（例如 `GE1/0/1`），删除旧输出后重新生成 |

修正后重新运行校验（退出码 `0`、无诊断），再运行 `test_lldp.py` 确认全部断言仍通过。这就是“错误定位 → 修复 → 重验”的最小闭环。另一个常见错误是把 `/ports/1/node_id` 改成不存在的 `CORE-99`，此时报 `E_REF`，`pointer` 为 `/ports/1/node_id`，`entry` 为 `CORE-99`。

#### 1.6.4 失败不覆盖上次有效输出

转换器使用临时文件 `tempfile.mkstemp(prefix=".lldp-", suffix=".tmp", dir=<输出目录>)` + `os.replace`；新建临时文件失败、写入失败或替换失败都输出 `P_OUTPUT_IO` 诊断、退出码 `2`、**保留已有输出文件**、并在 `finally` 中删除自己的临时文件（绝不留 `.lldp-*.tmp`）。可复现：先用正确输入写出 `out.topo.json`，再让同一目标路径的输出失败（例如输出目录只读、目标路径是一个目录、或先让输入失败）——旧文件的字节保持不变。宿主侧同等要求：解析或校验失败时只丢弃本次暂存，工程与上一次有效图保持可用（[Spec.md](../../../Spec.md) §4.2 的提交边界，宿主行为【已有设计】；桌面直接打开路径失败时停留在旧画面/导入页，提交 `4da4221` 的 `.etplugin` 运行失败时同样不替换当前网络，§5.2.4）。不要用 `open(out,"w")` 直接写最终文件——写到一半崩溃会留下无效 JSON。

#### 1.6.5 端口 ID 冲突：确定性全局分配

同一设备上同时出现会净化成同一基名的接口名（`GE0/0/1` 与 `GE0_0_1`），或采集里本来就有 `GE0_0_1.2` 这样的名字时，两个脚本按 §1.2 规则 2 先按原始 `(设备, 端口名)` 排序、再分配 `.2`/`.3`…；输出对输入行顺序不敏感，`ports[].id`、`links[].source_port`/`target_port`、`lldp-<hash>` 与证据 `record` 都引用实际分配结果：

```csv
local_device,local_port,remote_device,remote_port
ACC-01,GE0/0/1,CORE-01,GE1/0/1
ACC-01,GE0_0_1,CORE-01,GE1/0/1
ACC-01,GE0_0_1.2,CORE-01,GE1/0/1
```

按此输入生成的端口 ID 依次为 `ACC-01:GE0_0_1`（`GE0/0/1`）、`ACC-01:GE0_0_1.2`（`GE0_0_1`）、`ACC-01:GE0_0_1.2.2`（原有的 `GE0_0_1.2`，其基名已被占用）、`CORE-01:GE1_0_1`；三条链路各自引用对应端口，`verify_package.py` 给 `errors=0 warnings=0`。把三行顺序任意打乱，得到的端口 ID 与链路 ID 集合相同（确定性、与行顺序无关）。`lldp_min.py` 与 `lldp_to_package.py` 对同一 CSV 输出逐字节一致（`test_lldp.py` 第 6 组断言）。

#### 1.6.6 输入/输出错误与退出码（含 `python3 -O`）

两个脚本的所有失败路径都只向 stderr 写**一行 JSON 诊断**（`severity` + `code` + `message`，需要时带 `line`/`entry`）、退出码 `2`、不打印 Python traceback、不写（或保留旧的）输出文件，且不使用 `assert`——因此 `python3 -O` 与 `python3 -B` 行为一致。可复现输入与期望 `code`：

| 输入/场景 | 期望诊断（stderr 一行 JSON） | 退出码 | 输出文件 |
|---|---|---|---|
| 同一行两端是同一设备的同一端口（`ACC-01,GE0/0/1,ACC-01,GE0/0/1`） | `P_SELF_ENDPOINT`，`line: 2`，`entry: <csv 文件名>` | `2`（`-O` 同样） | 不创建；已有文件保留 |
| 严格 CSV 解析成功后：空文件（0 字节/无任何行）、无表头（如仅空行/空白行）或首行去首尾空白后的列名/顺序不等于 `local_device,local_port,remote_device,remote_port`（如缺 `remote_port`、列名拼错/换序） | `P_MISSING_HEADER`，`line: 1`，`entry: <csv 文件名>`；消息为表头要求（`lldp_to_package.py`：`表头必须为 local_device,local_port,remote_device,remote_port`；`lldp_min.py`：`CSV 表头应为: local_device,local_port,remote_device,remote_port`） | `2` | 不创建；已有文件保留 |
| 首行是正确表头，后续无任何非空数据行：表头后直接到 EOF（有无末尾换行均同），或余下仅空行/所有字段为空或仅空白（含 `,,,`、仅空格/全空白字段行；这些行被跳过） | `P_EMPTY_INPUT`，无 `line`，`entry: <csv 文件名>` | `2` | 不创建 |
| 依次检查每条非全空/非全空白数据行；遇到列数不为 4（过多或不足）或任一字段为空/仅空白的记录即报本码（全空/全空白行跳过，失败即止） | `P_INVALID_ROW`，`line`（该记录的 CSV 行号，含表头从 1 计），`entry: <csv 文件名>` | `2` | 不创建 |
| 解码成功后显式 NUL 检查命中，或严格 CSV 解析失败（均先于空文件/表头检查；语法错与坏表头同时出现仍报本码）：输入文本含任何实际 NUL 字符（显式报消息 `CSV 语法错误: line contains NUL`，不依赖 `csv.reader` 版本行为）；未闭合引号、`"x"y` 等（`csv.reader(..., strict=True)` 抛出 `csv.Error`） | `P_CSV`，`entry: <csv 文件名>`（无 `line`） | `2` | 不创建 |
| 设备名不是合法稳定 ID（如含空格） | `P_INVALID_ID`，`line`，`entry: local_device` | `2` | 不创建 |
| 缺输入文件、输入是目录 | `P_INPUT_IO`，`entry: <csv 文件名>` | `2` | 不创建 |
| 非法 UTF-8 字节 | `P_DECODE`（含字节偏移） | `2` | 不创建 |
| 输出目录不存在/不可写、目标是目录、替换失败 | `P_OUTPUT_IO`，`entry: <输出路径>` | `2` | 旧文件保留、无 `.lldp-*.tmp` 残留 |
| 参数个数错误（`lldp_to_package.py` 非 2 个参数、`lldp_min.py` 超过 2 个参数） | `P_USAGE` | `2` | 不创建 |

> 校验顺序与边界（按 `samples/open-parser/lldp/lldp_to_package.py::read_observations` 与文档内 `lldp_min.py` 同名逻辑核对；`P_MISSING_HEADER` 两脚本消息差异见上表）：1）解码成功后先显式检查文本中的任何 NUL 字符（不依赖 `csv.reader` 版本行为）；命中即报 `P_CSV`（消息 `CSV 语法错误: line contains NUL`，无 `line`、`entry` 为输入文件名），不写或替换输出。随后对整个输入做严格 CSV 解析 `list(csv.reader(text.splitlines(), strict=True))`；任何 `csv.Error`（未闭合引号、`"x"y` 等）先报 `P_CSV`（无 `line`、`entry` 为输入文件名），即使表头同时缺失/错误也优先 `P_CSV`。2）解析成功后才取第一行，逐列去除首尾空白后与 `local_device,local_port,remote_device,remote_port` 按名称与顺序精确比较；空文件（0 字节/无任何行）、仅空行/空白行等无正确表头或首行表头不符，报 `P_MISSING_HEADER`（`line: 1`、`entry` 为输入文件名）。3）首行表头正确后遍历后续行：空行（`raw` 为空）或所有字段去除首尾空白后均为空的行一律跳过（含 `,,,`、各字段仅空白的行、仅空格的行），不报 `P_INVALID_ROW`；若遍历结束没有任何非空记录（表头后直接到 EOF，有无末尾换行均同，或余下全是上述空/全空白行），报 `P_EMPTY_INPUT`（无 `line`、`entry` 为输入文件名）。4）依次检查每条非全空/非全空白数据行：遇到列数不为 4（过多或不足）或任一字段为空/仅空白的记录即报 `P_INVALID_ROW`（`line` 为该记录的 CSV 行号，含表头从 1 计、`entry` 为输入文件名；失败即止）；某条记录列数与非空校验通过后继续检查其设备 ID 与同端口自连（`P_INVALID_ID`/`P_SELF_ENDPOINT`），再继续下一条记录。修正：空文件/坏表头把首行改为该四列表头并至少补一条 4 字段数据行；`P_EMPTY_INPUT` 补至少一条 4 个非空字段的数据行；`P_INVALID_ROW` 修该行列数或空/仅空白字段；`P_CSV` 修引号或 CSV 语法。

同设备**不同**端口（`ACC-01,GE0/0/1,ACC-01,GE0/0/2`）不是错误：脚本正常产包，只有标准校验给出 `W_LOOP` 警告（`verify_package.py` 退出码 `0`）。`test_lldp.py` 第 7–9 组实际覆盖（并未覆盖上表全部输入）：第 7 组是同端口自连（断言 `line: 2`、`entry`）、仅正确表头无记录（`empty` 样例写入 `CSV_HEADER + ""`，实为 `P_EMPTY_INPUT`）、坏行 `P_INVALID_ROW` 与坏引号 `P_CSV`（两脚本在正常与 `-O` 模式均断言退出 2、不产出输出）；第 8 组是缺输入 `P_INPUT_IO`、非法 UTF-8 `P_DECODE`、坏输出目录 `P_OUTPUT_IO`、失败保留旧输出且无 `.lldp-*.tmp` 残留，以及 `lldp_to_package.py` 无参数 `P_USAGE`；第 9 组是 `lldp_to_package.py` 同设备不同端口合法回环（仅 `W_LOOP`）。`P_MISSING_HEADER` 错误表头（三列表头、`line: 1`、`entry: missing-header.csv`、`-O` 同值）、真实 NUL 字节输入（`P_CSV`、消息 `CSV 语法错误: line contains NUL`、无 `line`、保留旧输出）与前置正常记录后跳过全空行再定位第 4 行部分空字段（`P_INVALID_ROW`、`line: 4`）由 `apps/easytopo/tests/package_check.rs::lldp_converter_errors_are_atomic_and_match_diagnostics` 实测覆盖；`P_INVALID_ID` 不在第 7–9 组内（由该 Rust 测试单独覆盖），0 字节空文件及其他未列输入也不在这些现有断言内。`package_check.rs` 的 `run_converter` 只执行仓库的 `samples/open-parser/lldp/lldp_to_package.py`，不执行文档中的 `lldp_min.py`；因此该 Rust 测试对 `P_MISSING_HEADER`、`P_INVALID_ID`、NUL 与新增断言及相关覆盖仅针对 `lldp_to_package.py`，不能写成同时覆盖文档内 `lldp_min.py`。参考校验器 `verify_package.py` 保持自己的约定（有 `error` 诊断退出 `1`，用法错误 `2`，见 §1.5、§6.4），不因本节改变。

### 1.7 修复后的校验、预览与安装验证

下表中“现在（真实可执行）”列在提交 `8dadbd7` 与 `4da4221` 都可用；提交 `4da4221` 另有离线解析插件入口（表格第 5、6 行和 §5.2.5）。“拟议”列写的是将来工具应具备的等价入口，**今天运行会得到命令不存在**，用于第三方实现对齐。D0 增量（§8.2 D0.1）起，表中 `easytopo package check` 已作为本地校验 CLI 可用（D0 可用；源码运行需本机 Cargo 依赖缓存完整，见 §5.6.2 与 [samples/open-parser/lldp/README.md](../../../samples/open-parser/lldp/README.md)）；表中其余“拟议”入口仍不存在。

| 步骤 | 现在（真实可执行） | 目标入口（D0 可用项标注；其余【拟议】） | 成功判据 |
|---|---|---|
| 1. 工具校验 | `python3 -B verify_package.py campus-lldp.topo.json`；仓库侧另有 `topo-core::validate_file`（桌面与插件运行器内调用，无独立 CLI） | `easytopo package check campus-lldp.topo.json --json`（D0 可用） | 退出码 0；`errors=0`；无 `E_*`；`--json` 时 stdout 只输出一个 JSON 文档（§5.6.2） |
| 2. 查看诊断 | 校验器 stdout 的 JSON 行；桌面诊断列表读取 `topo-core` 的 `Diagnostics` | `easytopo package check campus-lldp.topo.json`（D0 可用；不带 `--json`：诊断 JSON 行写 stdout、`errors=<n> warnings=<m>` 写 stderr）失败时退出 1；输入缺失或不可读退出 2（`E_IO`）；`--strict` 下 warning 也退出 1 | `pointer`/`entry` 可定位到字段与缺失 ID；截断与计数见 §5.6.2 |
| 3. 预览 | 在当前工作区构建后：`cargo run -p desktop -- --file "$PWD/campus-lldp.topo.json"`（桌面支持 `--file`）；或用已打包的 `dist/EasyTopo.app` 打开 `.topo.json` | 导入后先进入差异/预览面板，再“应用为新工程”或“更新当前网络” | 看到 2 网元、2 端口、1 链路；链路两端与状态可点 |
| 4. 追溯原文 | 目前无内建证据追溯 UI；可直接看包内 `org.easytopo.evidence.sources` 的 `file/line/record` | `easytopo package trace campus-lldp.topo.json --pointer /links/0`（或 `--id lldp-556ab3c7ff21893d`） | 定位到 `lldp_neighbors.csv:2`、`:3` 两条原始记录 |
| 5. 安装解析器 | 提交 `4da4221`：桌面首页“插件管理”或工作台顶栏“解析插件与采集导入” → 安装 `samples/plugins/campus-dual-table.etplugin` → 选择示例输入 → “开始解析”（§5.2.5）。提交 `8dadbd7` 无该入口，直接导入标准包即可 | `easytopo parser install samples/plugins/campus-dual-table.etplugin` 后 `easytopo parser run --plugin com.example.campus --input <dir> --output <file>` | 安装只登记元数据；选定版本运行；输出过校验后提交（退出码与运行器错误映射见 §5.6.2） |
| 6. 回归 | `python3 -B test_lldp.py`；提交 `4da4221` 另有 `cargo test -p plugin-runner --test sample_e2e --locked --offline` | `easytopo parser test --fixtures ./fixtures`（可选 `--plugin <id[@version]>`） | 退出 0；黄金包与负例全部符合 |

> 桌面在提交 `8dadbd7` 与 `4da4221` 都支持 `desktop --file <path>` 直接读取 `.topo.json` 并进入校验/布局/画布（依据 [apps/desktop/src/cli.rs](../../../apps/desktop/src/cli.rs) 的 `help_text`）；提交 `4da4221` 另有“插件管理/解析插件与采集导入”界面（`apps/desktop/src/app/plugin_ui.rs`），提交 `8dadbd7` 没有。两个提交都不存在可独立安装的 `easytopo` 命令；D0 增量起仓库工作区提供 `easytopo package check`（D0 可用，见 §5.6.2）；本文档核对未构建或启动桌面程序。

### 1.8 R1 验收对照

| R1 要求 | 证据 |
|---|---|
| 合成 CSV（给定表头以及那两条对向记录） | §1.2 的 `lldp_neighbors.csv` |
| 任意语言、离线、标准库即可产包 | §1.3 仅用 Python 标准库；换语言只需写出同一 JSON |
| 2 台设备、2 个端口、1 条物理链路 | §1.4 期望 JSON；`test_lldp.py` 断言 |
| 双向证据可追溯 | 链路扩展 `org.easytopo.evidence`：`sides=["a","b"]`、`sources[].file/line/record` |
| 重复导入幂等 | §1.6.1 与 `test_lldp.py` 第 2、3 组断言 |
| 并行链路有别 | §1.6.2：2 条链路、4 个端口、不同链路 ID |
| 端口 ID 冲突可预测 | §1.6.5：`GE0/0/1`→`ACC-01:GE0_0_1`、`GE0_0_1`→`ACC-01:GE0_0_1.2`、原有 `.2`→`.2.2`；两脚本输出一致、行顺序无关；`test_lldp.py` 第 6 组断言 |
| 输入错误可定位、不假成功 | §1.6.6：同端口自连/空文件/表头缺失或不符/仅正确表头无记录/坏 CSV/非法 UTF-8/缺文件/坏输出目录均为一行 JSON 诊断 + 退出码 2（`python3 -O` 同样有效）；`test_lldp.py` 第 7–9 组与 `apps/easytopo/tests/package_check.rs` 的部分覆盖见 §1.6.6 |
| 悬空端点定位与纠错 | §1.6.3：`E_REF`（error）+ `/links/0/target_port` + `entry`，并附派生 `W_ISOLATED`（warning） |
| 失败保留上次有效图 | §1.6.4 原子替换（失败保留旧输出、回收临时文件）；`.etplugin` 输出失败不替换当前网络（§5.2.4）；宿主提交边界见 [§5.3](#53-后续设计选项进程型解析器调用协议拟议非-v10-插件)（拟议） |
| 无需 EasyTopo/网络/私有 SDK | 全程 Python 3 标准库；`test_lldp.py` 只调用本地脚本 |

---

## 2. 术语、契约分层与状态

### 2.1 术语

| 术语 | 定义 |
|---|---|
| 解析器 | 用户编写并拥有的组件，负责把自己的采集文件解释成标准信息包（或未来拟议的最小图草案）。可以用任意语言实现；v1.0 仅支持 `.etplugin`（Core Wasm）或外部程序直出标准包。 |
| 标准信息包 | 本文档 §3 定义的 UTF-8 JSON 文档（`.topo.json`，`schema_version: "1.0"`），是宿主校验、布局、渲染、保存的唯一事实输入。简称“标准包”。 |
| 宿主 | EasyTopo 桌面/工具进程：校验、归一化、索引、投影、渲染、保存，以及离线解析插件的安装登记、匹配、隔离调度；模型代理属于未来的拟议能力（§7）。 |
| 离线解析插件（`.etplugin`） | **v1.0 唯一插件形态**（【已实现】，提交 `4da4221`）：ZIP 包，根目录恰有 `manifest.json` 与 `parser.wasm`；清单 8 个字段（§5.2.2），模块走 Core Wasm ABI `et_v1`（§5.2.4）。由宿主登记、匹配、在一次性子进程中执行。不再使用“托管包”一词指代 v1.0 插件。 |
| 进程型解析器（后续选项） | 仅作为**未来独立设计选项**存在的“任意语言可执行进程 + 清单 + 控制通道”（§5.3，【拟议】）；尚无已定清单名、字段或协议，**不是** v1.0 插件，不得当作 `.etplugin` 的安装/执行步骤（§5.8）。 |
| 最小图草案 | 只含网络 ID、稳定设备 ID、端点与连接的较小 JSON（§4，拟议）；只能由宿主在草案展开路径上补全为标准包，不能直接当 `.topo.json` 打开。 |
| 证据 | 把包内事实或候选关系关联到采集来源（文件、行号/指针、原始记录、摘要、时间）的说明。标准包无预留标准字段，使用扩展命名空间承载（§3.11）。 |
| 已证实关系 | 直接来自结构化采集记录或确定性规则、且有来源证据支撑的关系。 |
| 候选关系 | 由推断、命名规则、模型或缺失补全产生，尚未被证据证实的关系；必须显式标记，不得冒充已证实事实（§7.5）。 |
| SKILL | 未来 AI 能力（§7，【拟议】）中给模型使用的说明与约束文件（如 `skill/SKILL.md`），由宿主注入模型调用，解析器代码不能直接读取宿主密钥。v1.0 `.etplugin` 清单**没有** `skill` 字段，包内也只允许两个根文件。 |
| 规范用语 | “必须”=必须遵守才能兼容；“应该”=推荐，例外需说明；“可以”=可选；“不得”=禁止。 |

### 2.2 四个契约面

| 契约面 | 规范位置 | 状态 | 谁实现 |
|---|---|---|---|
| ① 标准信息包 v1.0 | 本册 §3 + `contracts/information-package-1.0.schema.json` | 【已实现】校验器；【已有设计】宿主其余消费 | 解析器输出 / 宿主校验与投影 |
| ② 最小图草案 v1.0 | 本册 §4 | 【拟议】 | 插件/宿主展开器（尚未实现） |
| ③ 离线解析插件 `.etplugin` 清单与 Core Wasm ABI v1.0 | 本册 §5.2 + [Spec.md](../../../Spec.md) §3 + 提交 `4da4221` 的 `docs/解析插件指南.md` | 【已实现】（提交 `4da4221`；提交 `8dadbd7` 尚无该路径） | 宿主（`crates/topo-plugin`、`apps/plugin-runner`、桌面插件界面）、插件作者、第三方实现 |
| ④ 诊断与错误码 | 本册 §6 | 标准包 `E_*`/`W_*`【已实现】；v1.0 插件运行时 `E_*`【已实现（提交 `4da4221`）】；通用 `P_*` 与未来协议码【拟议】 | 解析器、宿主、工具 |

**单一事实来源**：字段、约束、错误码、命令名只在本册（02）定型。01 册引用需求与验收，03 册解释宿主如何消费这些字段与状态，不得另行定义同名字段或不同错误码。`contracts/information-package-1.0.schema.json` 是 §3.10 的机读镜像，修改两者必须同步并通过结构测试。v1.0 插件的字段/ABI/匹配/验收契约与 [Spec.md](../../../Spec.md) §3、§5 一致（两个提交共享清单字段、七项签名与验收契约；仅 §3.2/§3.3/§4.1 的执行引擎表述在提交 `8dadbd7` 写 Wasmtime、在提交 `4da4221` 改为 wasmi 0.46，本册按 `4da4221` 与实现，差异清单见 §9.1），操作步骤见提交 `4da4221` 的 `docs/解析插件指南.md`；**本册不定义第二套插件清单或进程协议**，§5.3 与 §7 的全部字段均为未来选项（§5.8）。

### 2.3 版本节奏

| 版本对象 | 当前值 | 规则 |
|---|---|---|
| `schema_version` | `"1.0"` | 标准信息包版本；精确匹配；未知值先报 `E_VERSION` 并停止后续字段校验。1.x 阶段只允许**可选字段或扩展**的兼容增加；不兼容变更必须升大版本。 |
| `manifest_version` | `"1.0"` | `.etplugin` 清单格式版本（§5.2.2）；精确匹配，不匹配在安装/加载/运行前拒绝并报 `E_MANIFEST`。**v1.0 不存在** `P_MANIFEST_VERSION` 码。 |
| `abi_version` | `"1.0"` | `.etplugin` 的 Core Wasm ABI 版本（导入命名空间 `et_v1`，§5.2.4）；精确匹配，不匹配报 `E_MANIFEST`。 |
| `output_version` | `"1.0"` | 插件声明的输出兼容标准包版本；必须是 `"1.0"`（不匹配报 `E_MANIFEST`）。插件实际输出仍由 `topo-core` 按 `schema_version` 校验，错误用 `E_VERSION`/`E_SCHEMA` 等标准码。 |
| `protocol_version` | `"1.0"` | 仅两处使用，均**不是** `.etplugin` 清单字段：① 运行器内部任务请求 `request.json`（宿主私有实现，§5.2.4）；② §5.3 拟议进程型协议（未实现，码 `P_PROTOCOL` 亦为拟议）。 |
| `draft_version` | `"1.0"` | 最小图草案格式（§4，拟议）；只由未来宿主展开器接受，与插件清单无关。 |

---

## 3. 标准信息包 v1.0 对外契约

本节是标准包的**唯一规范来源**。所有字段名、类型、约束、默认值、引用语义、错误码以本节与 §6.3 为准。

### 3.1 设计原则与最小字段集

**原则**

1. **身份先于外观**：设备和端点的稳定 ID 是合并、去重、更新、证据关联的唯一锚点；名称、坐标、状态、层级都是可省略/可重算的展示上下文。
2. **最小字段集小**：根只需版本、网络身份和三类实体数组；每个实体只强制“我是谁、我在哪、连到哪”。默认值由归一化器落实，不要求解析器重复抄写。
3. **未知标准字段失败、未知扩展保留**：拼错标准字段必须报错（`E_SCHEMA`），不能静默丢弃；厂商或解析器私有数据只能放 `extensions`，宿主保留原样。
4. **无效不提交**：任何 `error` 阻止替换；`warning` 允许打开并从诊断定位。
5. **向图投影可逆**：端口、方向、并行链路、支撑关系在投影后仍能追回原始 ID。

**现行最小字段集（v1.0 校验器强制）**

| 对象 | 必填字段 | 可省略字段（默认） |
|---|---|---|
| 根 | `schema_version`、`network_id`、`name`、`nodes`、`ports`、`links` | `groups`（`[]`）、`extensions`（`{}`） |
| 组 | `id`、`name` | `parent_id`（无，根组）、`extensions` |
| 网元 | `id`、`name`、`layers` | `tier`（`unknown`）、`status`（`unknown`）、`group_id`、`position`、`extensions` |
| 端口 | `id`、`node_id`、`name` | `status`（`unknown`）、`extensions` |
| 链路 | `id`、`layer`、`source_port`、`target_port`、`direction` | `name`、`status`（`unknown`）、`supports`（`[]`）、`extensions` |

> 想写得更小？见 [§4 最小图草案](#4-最小图草案拟议)：设备 ID、端点与连接交给宿主展开成上表必填字段。直接导入 `.topo.json` 时仍必须满足上表；草案不能直接当标准包打开。

最小合法骨架（只有一个孤立设备，会得到 `W_ISOLATED` 警告但可打开）：

```json
{
  "schema_version": "1.0",
  "network_id": "minimal-demo",
  "name": "最小样例",
  "nodes": [{"id": "N1", "name": "N1", "layers": ["physical"]}],
  "ports": [],
  "links": []
}
```

### 3.2 根对象

| JSON Pointer | 字段 | 必填 | 类型 | 约束 | 默认 | 语义与示例 |
|---|---|---|---|---|---|---|
| `/` | 整个文档 | 是 | object | 不允许未知标准字段 | — | 单份 UTF-8 JSON，不接受 BOM、重复键、多根值 |
| `/schema_version` | `schema_version` | 是 | string | 精确 `"1.0"` | — | 不匹配先报 `E_VERSION`（即使其他字段有错） |
| `/network_id` | `network_id` | 是 | string | 稳定 ID 语法（§3.7），1–128 ASCII 字节 | — | 同一个逻辑网络的稳定键；跨包合并不一致时不得叠加 |
| `/name` | `name` | 是 | string | 1–256 字符，去空白非空，无控制字符 | — | 展示名，可随采集变化，不参与身份 |
| `/groups` | `groups` | 否 | array | 元素为组对象 | `[]` | 源管理组森林；可省略 |
| `/nodes` | `nodes` | 是 | array | 元素为网元对象；允许空数组 | — | 零网元是合法空快照 |
| `/ports` | `ports` | 是 | array | 元素为端口对象 | — | 全网唯一端口 ID（含跨设备） |
| `/links` | `links` | 是 | array | 元素为链路对象 | — | 同一端口对可有并行链路，不合并 |
| `/extensions` | `extensions` | 否 | object | 键为反向域名命名空间、值为 object | `{}` | 根级厂商/解析器/业务扩展（§3.12） |

### 3.3 组（`/groups/<i>`）

| 字段 | 必填 | 类型 | 约束 | 默认 | 语义 |
|---|---|---|---|---|---|
| `id` | 是 | string | 稳定 ID；组种类内唯一 | — | 组稳定键 |
| `name` | 是 | string | 名称规则 | — | 展示名 |
| `parent_id` | 否 | string | 稳定 ID；必须指向存在的组 | 无（根组） | 父组；父链无环，最多 32 层（根计 1），否则 `E_GROUP` |
| `extensions` | 否 | object | 命名空间规则 | `{}` | 组扩展；当前数通解析器不读取组扩展 |

示例：`{"id":"room-a","name":"A 机房","parent_id":"north"}`。

### 3.4 网元（`/nodes/<i>`）

| 字段 | 必填 | 类型 | 约束 | 默认 | 语义 |
|---|---|---|---|---|---|
| `id` | 是 | string | 稳定 ID；网元种类内唯一 | — | 设备稳定键；应使用不可变设备编号，不依赖显示名、数组位置 |
| `name` | 是 | string | 名称规则 | — | 展示名；改名不产生新实体 |
| `layers` | 是 | array | 非空、不重复；元素取 `physical`、`l2`、`l3` | — | 该设备参与的业务层集合；链路所用层必须包含在两端网元中 |
| `tier` | 否 | string | `core`、`aggregation`、`access`、`unknown` | `unknown` | 层级提示，仅影响初排/过滤，不改变事实 |
| `status` | 否 | string | `up`、`down`、`degraded`、`unknown` | `unknown` | 设备状态；不得猜测补全 |
| `group_id` | 否 | string | 稳定 ID；必须指向存在的组 | 无（未分组） | 源采集归属；一个设备只有一个直接源归属 |
| `position` | 否 | object | `x`、`y` 同时给出；有限数，范围 `-10000000`–`10000000`；不得有额外字段 | 无（自动放置） | 世界坐标，向右/向下为正；单位与 100% 缩放为 1 逻辑点 |
| `extensions` | 否 | object | 命名空间规则 | `{}` | 厂商/语义扩展（数通见指南） |

示例：`{"id":"pe-01","name":"PE-01","tier":"core","status":"up","layers":["physical","l3"],"group_id":"north","position":{"x":0,"y":0}}`。

### 3.5 端口（`/ports/<i>`）

| 字段 | 必填 | 类型 | 约束 | 默认 | 语义 |
|---|---|---|---|---|---|
| `id` | 是 | string | 稳定 ID；**全网**唯一（不是仅本设备） | — | 端点稳定键；建议 `<设备ID>:<接口键>`；链路引用它，不直接引用设备 |
| `node_id` | 是 | string | 稳定 ID；必须指向存在的网元 | — | 所属设备；不存在报 `E_REF` |
| `name` | 是 | string | 名称规则；可跨设备重名 | — | 本机接口名（如 `GE0/0/48`、`Eth-Trunk1`、`WLAN0`）；逻辑接口也可作为端口 |
| `status` | 否 | string | `up`、`down`、`degraded`、`unknown` | `unknown` | 端口状态；与链路状态独立 |
| `extensions` | 否 | object | 命名空间规则 | `{}` | 端口扩展；数通可放 `kind`、`mode`、`speed_mbps` 等 |

允许没有链路的端口。示例：`{"id":"acc-01:GE0_0_48","node_id":"acc-01","name":"GE0/0/48","status":"up"}`。

### 3.6 链路（`/links/<i>`）

| 字段 | 必填 | 类型 | 约束 | 默认 | 语义 |
|---|---|---|---|---|---|
| `id` | 是 | string | 稳定 ID；链路种类内唯一 | — | 链路稳定键；并行链路必须有不同 ID |
| `name` | 否 | string | 名称规则 | 无（界面显示 ID） | 展示名 |
| `layer` | 是 | string | `physical`、`l2`、`l3` | — | 单一业务层；两端设备 `layers` 必须包含该层，否则 `E_LAYER` |
| `source_port` | 是 | string | 稳定 ID；必须指向存在的端口 | — | 源端点；`forward` 时表示由源到宿 |
| `target_port` | 是 | string | 稳定 ID；必须指向存在的端口 | — | 宿端点；与源相同报 `E_ENDPOINT`（自连） |
| `direction` | 是 | string | `forward`、`both` | — | `forward` 由源到宿；`both` 两向可达但**只占一条实体记录**；界面画无向线，检查器写明双向 |
| `status` | 否 | string | `up`、`down`、`degraded`、`unknown` | `unknown` | 链路状态 |
| `supports` | 否 | array | 元素为链路 ID；不可重复；被引用链路必须存在 | `[]` | 直接承载关系：仅允许 `l3 → l2/physical`、`l2 → physical`；其他组合报 `E_LAYER`；不猜测连通性 |
| `extensions` | 否 | object | 命名空间规则 | `{}` | 证据、容量、协议等扩展 |

示例（含支撑关系）：

```json
{"id":"vpn-100","name":"VPN 100","layer":"l3","source_port":"pe-01:v100","target_port":"ag-01:v100","direction":"forward","status":"degraded","supports":["phy-1","phy-2"]}
```

**方向换算**：`both` 在内部邻接表里同时建两向邻接项，但实体计数仍为 1；`forward` 只建源到宿有向边。若转换为 RFC 8345 等“单向链路”模型，`both` 需拆成两条相反单向链路并保留同一源 ID（该转换本身【拟议】，当前无内置导入器）。

### 3.7 共享类型、默认值与归一化

| 类型 | 规则 | 错误 |
|---|---|---|
| 稳定 ID | 1–128 个 **ASCII 字节**；正则 `^[A-Za-z0-9][A-Za-z0-9._:-]*$`；区分大小写；禁止空白与末尾换行（`\n`） | `E_SCHEMA`；重复 ID 为 `E_DUP` |
| 名称 | Unicode 字符串；长度按字符计 1–256；去首尾空白后不得为空；不得含控制字符（Unicode `Cc`） | `E_SCHEMA` |
| `status` | `up` / `down` / `degraded` / `unknown`，缺省 `unknown` | `E_SCHEMA` |
| `tier` | `core` / `aggregation` / `access` / `unknown`，缺省 `unknown` | `E_SCHEMA` |
| `layer` | `physical` / `l2` / `l3`；`layers` 数组非空且不重复 | `E_SCHEMA` / `E_LAYER` |
| `direction` | `forward` / `both` | `E_SCHEMA` |
| `position` | `{"x":number,"y":number}`；两坐标同时给出；有限 f64；绝对值 ≤ 10,000,000；额外字段报错 | `E_SCHEMA` |
| 扩展命名空间 | 1–128 ASCII 字节；`^[a-z][a-z0-9-]*(\.[a-z][a-z0-9-]*)+$`（至少两段、全小写、反向域名）；值必须为 JSON object | `E_SCHEMA` |
| 数值 | 所有标准字段数值必须是有限 f64（`1e400` 等溢出在解码阶段报 `E_JSON`）；扩展里需要无损保存的长编号用字符串 | `E_JSON` |

**归一化行为**（宿主在结构校验通过后落实）：

| 缺失项 | 归一结果 |
|---|---|
| 根 `groups` | 空数组 |
| 根/实体 `extensions` | 空对象 `{}` |
| 实体 `status` | `unknown` |
| 网元 `tier` | `unknown` |
| 链路 `supports` | 空数组 |
| 链路 `name` | 省略，界面显示 ID |
| 网元无 `position` | 自动布局补齐；源快照不伪造坐标 |
| 端口无链路 | 保留端口，不报错 |
| 零网元 | 合法空快照；更新为零需额外确认（宿主交互） |

归一化**不得**：把缺失状态补成 `up`；按设备名猜层级；合并并行链路；按名称推断 ID 或合并实体；截断超限输入后仍按成功提交。

### 3.8 编码、空值、顺序、重复与限额

| 主题 | 规则 | 失败时 |
|---|---|---|
| 编码 | 严格 UTF-8，无 BOM（UTF-8/UTF-16/UTF-32 BOM 均拒绝） | `E_JSON`，常带 `stage=decode,byte_offset=` |
| 多根值 | 只允许一个 JSON 根值，尾随非空白内容拒绝 | `E_JSON` |
| 重复对象键 | 拒绝；记录重复键名与首现位置 | `E_DUP` |
| 空值 | `null` **不是**“省略”。所有字段若出现 `null` 一律按类型错误处理（`E_SCHEMA`）；要省略就删掉该键，要未知就用枚举 `unknown` | `E_SCHEMA` |
| 未知字段 | 标准对象出现未定义字段（如根级 `vendor`）报错；厂商数据必须放 `extensions` | `E_SCHEMA`，pointer 指向该字段 |
| 未知扩展命名空间 | 宿主不报错、不解释，但保留原始 JSON；已知扩展由对应语义层解析 | 扩展内非法值见指南的语义问题（非致命） |
| 数组顺序 | 不参与身份；但**输出应稳定排序**以便字节级 diff 与回归。解析器按 ID 排序是最省事的确定性策略 | — |
| 乱序/前向引用 | 引用（`node_id`、`group_id`、`parent_id`、`source_port`、`target_port`、`supports`）可在定义之前出现；索引前统一检查 | 缺失为 `E_REF` / `E_GROUP` |
| 重复实体 ID | 同一种类内重复 ID 报 `E_DUP`，`pointer` 重复处、`entry` 首现处 | `E_DUP` |
| 同端口自连 | 链路 `source_port == target_port` | `E_ENDPOINT`，pointer `/links/i/target_port` |
| 同设备不同端口回环 | 允许；画回环并告警 | `W_LOOP`，不阻止 |
| 并行链路 | 即使端口对相同也按不同 ID 全部保留 | 不报错；重复 ID 才 `E_DUP` |
| 孤立网元 | 无任何链路端点的节点告警，放入孤岛区域 | `W_ISOLATED`，可打开 |
| 重合坐标 | 多个节点同坐标告警，保留 | `W_COINCIDENT`，可打开 |
| 资源上限 | 输入 ≤ 256 MiB；JSON 深度 ≤ 64（根计 1）；组+网元+端口+链路 ≤ 2,000,000；超限整包拒绝，不截断 | `E_LIMIT` |

**输入顺序不影响语义**：两份只有数组顺序不同的包，归一化后的快照实体集合与拓扑等价；但字节级回归比较前应排序。宿主差异/合并按 `(network_id, kind, id)` 匹配，不按数组下标。

### 3.9 稳定 ID、幂等与跨包去重

**身份键**：`(network_id, 实体种类, id)`，种类为 `group | node | port | link`。`name`、顺序、坐标、状态都不参与身份。同一 ID 必须永远指向同一实体；设备替换要换新 ID。

**稳定 ID 生成建议**（供解析器作者）：

- 设备：设备资产号/序列号/采集系统里的不可变键；不要用行号、IP 地址（会变）或当前显示名。
- 端口：`<设备ID>:<接口键的净化形式>`；净化后若冲突，用确定性序号或原始键哈希消解（§1.3 示例）。
- 链路：由规范化端点对（以及层/类型，如需要）派生确定性 ID，例如 `lldp-<sha256(a+"\n"+b)[:16]>`；不要用时间戳、随机数、进程哈希。
- 并行链路：如果两条链路端口对不同，派生 ID 自然不同；如果同端口对表示聚合成员/多条逻辑电路，必须由采集中的唯一键（如电路编号）派生不同 ID，或使用 `link:<circuit-id>`。
- 组：站点/机房稳定编号，不要用展示名。

**重复导入与幂等**

| 场景 | 期望行为 |
|---|---|
| 同一文件再次解析 | 相同 `network_id`、相同实体键、相同字段 → 无变化；证据条目可按 `(file, line, record)` 去重或保留多来源 |
| 同一 `network_id`、同种类同 ID 字段变化 | 更新该实体；按宿主重导入策略（[Spec.md](../../../Spec.md) §4.3）预览差异 |
| `both` 链路两端交换顺序 | 等价，不算修改；`forward` 反转算结构变更 |
| ID 改变但名称相同 | 删除 + 新增，绝不按名称猜测合并 |
| 同一 `network_id` 出现重复实体 ID | `E_DUP`，整包不提交 |
| 两个不同 `network_id` | 两个网络，禁止叠加进同一工程；需另建工程或用户显式选择 |

**跨包去重规则**（例如多个采集器各自产包后合并；合并执行者【拟议】）：

1. 先按 `network_id` 分组；不同 `network_id` 永不自动合并。
2. 同组内按 `(kind, id)` 求并集：同键同字段合并（证据来源取并集）；同键不同字段标记为**字段冲突**，列出双方来源，等待用户选择或确定性策略（如明确标注的优先级扩展），不得静默覆盖。
3. 链路去重**只能按链路 ID**；不得按“同一对端口/同一对设备”去重，否则会吞掉并行链路。
4. 两个生产者对同一物理链路使用了不同链路 ID：默认保留为两条并行链路并告警（`W_POSSIBLE_DUPLICATE`，拟议），除非一方提供显式别名扩展（`org.easytopo.alias`：`{"link":{"<their-id>":"<canonical-id>"}}`，拟议）且用户确认。
5. 证据按 `(file, line, side, record)` 或 `source_sha256 + locator` 去重；冲突证据保留双方并在 UI 标注。
6. 跨包合并后的结果必须重新通过 §3 校验，再按一次可撤销更新提交。

### 3.10 JSON Schema 核心（完整）

以下 Draft 2020-12 Schema 与仓库 [contracts/information-package-1.0.schema.json](../../../contracts/information-package-1.0.schema.json) 一致，是结构校验的机读核心。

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

**Schema 不覆盖的约束**（必须由语义校验层补齐，见 §6.1）：

- BOM、非法 UTF-8、重复对象键、多个根值、非有限数值（解码阶段）。
- ID 的 ASCII 字节语义与末尾换行（`$` 在部分引擎会匹配结尾换行，实现须按整串匹配）。
- 名称去空白后非空与控制字符（`minLength` 不够）。
- ID 全局唯一、引用存在、层成员关系、支撑层方向、组无环与深度、自连端点、坐标同时给出与有限值。
- 限额（字节、深度、实体数）与诊断截断/汇总。

### 3.11 证据与时间（扩展约定）

标准包不定义证据与时间字段；它们放在扩展命名空间，推荐使用 `org.easytopo.evidence`（【拟议】约定，不强制解析器采用私有命名空间）。同一命名空间在实体上承载“该实体的证据”，在根上承载“跨实体声明/缺失说明”。

**实体级证据（示例见 §1.4 链路扩展）**

```json
{
  "org.easytopo.evidence": {
    "state": "confirmed",
    "sides": ["a", "b"],
    "observed_at": "2027-01-01T08:00:00Z",
    "sources": [
      {"file": "lldp_neighbors.csv", "line": 2, "side": "a", "record": "ACC-01,GE0/0/48,CORE-01,GE1/0/1"},
      {"file": "lldp_neighbors.csv", "line": 3, "side": "b", "record": "CORE-01,GE1/0/1,ACC-01,GE0/0/48"}
    ]
  }
}
```

| 字段 | 类型 | 约束/默认 | 语义 |
|---|---|---|---|
| `state` | string | `confirmed`、`candidate`、`conflicted`、`missing`；默认 `confirmed`（有来源时） | 关系/事实的证据等级；缺失时不得写 `confirmed` |
| `sides` | array | 元素 `a`、`b`；可省略 | 链路两端观测方向；双向证据为 `["a","b"]`，单侧为 `["a"]` 或 `["b"]` |
| `observed_at` | string | RFC 3339 UTC 时间，可省略 | 采集/观测时间；时间未知时不写，不要伪造当前时间 |
| `sources[]` | array | 可省略；每项至少 `file` 或 `uri`/`pointer` 之一 | 来源定位；`line` 从 1 开始；`record` 为原始行/片段（截断需标 `truncated:true`）；`sha256` 可放源文件内容摘要 |
| `sources[].side` | string | `a`/`b`，可省略 | 该条记录支持的链路方向侧 |
| `sources[].assumed` | boolean | 默认 `false` | 合成/假设数据必须显式 `true`（§8 案例全部如此） |
| `parser` | object | `{id, version}` 可省略 | 产生该证据的解析器身份与版本（便于审计） |

**根级证据/声明（`org.easytopo.evidence.claims[]`）**

```json
{
  "claims": [
    {
      "id": "claim:svc-wms-forwarding",
      "subject": {"kind": "link", "id": "capwap-ctrl"},
      "state": "candidate",
      "statement": "PDA 的 WMS 流量经 AC 隧道转发（未证实）",
      "sources": [],
      "rationale": "缺少转发模式配置证据",
      "assumed": true
    }
  ]
}
```

`subject.kind` 可取 `node|port|link|group|service`；`state` 同上；`sources` 为空且 `state=candidate` 合法；若 `state=confirmed` 却没有来源，宿主应在 UI 标为“无来源声明”，不当作已证实事实。

> **可选证据缺失不改变现行 v1.0 校验结果**：`extensions` 整体省略、或省略 `org.easytopo.evidence`、或某实体没有 `sources`/`sides`/`observed_at`，都不产生任何标准诊断——现行 `topo-core` 只校验扩展外层（命名空间语法 + 值为对象）并原样保留，故 §1.4 包、§8.3 包与所有既有样例的 `errors`/`warnings` 计数保持不变。只有**增强语义层**（【拟议】，§8.7）在解释已识别的 `org.easytopo.evidence` 时，才对显式写了 `state:"confirmed"` 却缺少/空 `sources` 的实体或 `claims[]` 条目给出 `W_NO_EVIDENCE`（warning，【拟议】，§6.3.3）；该码不会由现行 v1.0 校验器产生，也不会改变包的可打开性。

**时间与时钟**：`observed_at` 由采集方提供时保留，不要求解析器生成；宿主记录自己的导入时间与包摘要，不由解析器写入标准字段。跨包合并时不同采集时间不得用来覆盖新事实；以显式差异预览决定。

### 3.12 扩展命名空间与演进兼容

1. **命名空间归属**：反向域名小写，至少两段（如 `com.example.campus`、`org.easytopo.evidence`、`cn.easytopo.datacom`）。命名空间所有者负责值结构；宿主对未知命名空间只保存、不解释。
2. **标准对象内不允许任意扩展字段**：任何厂商字段必须包在 `extensions.<namespace>` 对象内。把 `vendor` 写在根上会 `E_SCHEMA`。
3. **已注册的共享命名空间**：`cn.easytopo.datacom`（【已实现】，字段见[数通信息包指南](../../数通信息包指南.md)）；本册拟议 `org.easytopo.evidence`、`org.easytopo.service`（含可选 `network_services`，字段只在 §8.7 定型）、`org.easytopo.capacity`、`org.easytopo.wlan`、`org.easytopo.alias`。第三方应使用自己的反向域名，不要占用这些共享命名空间。
4. **值必须是 JSON 对象**：扩展命名空间映射到非对象（数组/标量）报 `E_SCHEMA`。需要数组时放在对象内某个字段。
5. **扩展内未知字段**：由命名空间所有者/语义层决定，标准校验器不拒绝（保留原样）；已注册语义层（如数通）按指南产生非致命语义问题并忽略非法字段。
6. **兼容演进**：
   - 给 `schema_version: "1.0"` 增加**可选标准字段**属于兼容变更，但需同步本册、Schema 与测试；旧解析器省略仍合法。
   - 新增语义只通过扩展命名空间，不改标准字段含义。
   - 不兼容变更升 `schema_version` 大版本；旧宿主遇到未知版本必须 `E_VERSION` 拒绝，不得猜测解析。
   - 解析器升级须提升清单 `version`；`.etplugin` 的 `output_version` 固定 `"1.0"`（与本文 `schema_version` 对齐），宿主按精确匹配决定可运行性（§5.2.2）。
   - `.etplugin`（Core Wasm，[Spec.md](../../../Spec.md) §3.1）是 v1.0 唯一插件规范；其 `match_any` 是唯一匹配规则，**不存在**被“另一套托管清单”沿用或映射的关系。

### 3.13 标准字段到拓扑投影与不完整数据展示

宿主把标准包投影到节点/边，但投影不得改变事实：

| 标准字段 | 拓扑/界面投影 | 不完整或异常时 |
|---|---|---|
| 网元 `id/name` | 设备顶点，稳定键；标签显示 `name` | 只有 ID 时显示 ID |
| 网元 `tier` | 行/形状/过滤提示（核心/汇聚/接入/未知） | 缺失=`unknown`，按图结构布局，不按名字猜层级 |
| 网元 `status` | 状态图标与过滤（正常勾/中断叉/劣化叹号/未知问号） | 缺失=`unknown`，不得显示为正常 |
| 网元 `position` | 固定初始位置 | 缺失=自动布局；`W_COINCIDENT` 时给清单定位 |
| 网元 `group_id` / 组 | 组框/树/折叠；一个设备一个直接源组 | 组缺失/环拒绝；未分组进入未分组区域 |
| 端口 | 设备端点标记与检查器行；链路可追溯的具体接口 | 无链路端口仍可查；端口所属节点缺失拒绝 |
| 链路 `layer` | 只在所选业务层显示；层并集设备去重 | 两端设备缺层拒绝（`E_LAYER`） |
| 链路 `direction` | `forward` 画方向箭头；`both` 画无向线、检查器写“双向” | — |
| 链路（同端口对多条） | 并行曲线/同层并行边计数；每条保留真实 ID | 不得因聚合丢 ID |
| `supports` | 依赖/承载层：从业务到承载逐跳追溯，不当作邻接连通性 | 未提供时显示“采集未提供支撑关系”，不猜测 |
| 链路 `status` | 线型/状态样式与过滤 | 缺失=`unknown` |
| 证据扩展 | 检查器“证据/来源”，可跳转原文行；候选关系虚线/徽标 | 单侧证据标“单侧证据”；缺失证据列出缺口 |
| 业务/容量扩展 | 业务叠加层与依赖图、容量标注 | 容量缺失不做利用率结论；候选影响只作提示 |
| 孤立网元 / 回环 | 孤岛区域 / 自环曲线 | `W_ISOLATED`、`W_LOOP` 告警不阻塞打开 |

### 3.14 渐进扩展包示例

同一份网络事实可以逐层增加信息，**每一层都是合法的标准包**，标准字段不因扩展而改变：

| 层 | 增加内容 | 用到的标准字段/扩展 | 状态 |
|---|---|---|---|
| L0 物理最小图 | 设备、端口、物理链路、双向证据 | 标准字段 + `org.easytopo.evidence` | 示例见 §1.4，可运行 |
| L1 端口/状态/链路支撑 | 端口状态、链路状态、`l2`/`l3` 链路、`supports` 承载 | 标准字段 + 可选 `status`/`supports` | 参见 [campus.topo.json](../../../fixtures/sample/campus.topo.json) 与 [Spec.md](../../../Spec.md) §2.1 |
| L2 方案/设备角色/双机语义 | 方案、组网、层级、角色、冗余、协议 | `cn.easytopo.datacom`（已实现） | 见[数通信息包指南](../../数通信息包指南.md)（branch-ha、evpn-fabric、provider-wan 样例） |
| L3 业务/容量/证据/候选 | 业务映射、WLAN 转发模式、容量、缺失证据、候选声明、网络服务（VPN/VRF 配置实例与绑定） | `org.easytopo.service`（含可选 `network_services`）/`capacity`/`wlan`/`evidence`（拟议） | 完整示例与验证见 §8；字段与作用域/活跃判定见 §8.7 |

L1/L2 的合法样例都在仓库中，可直接用当前桌面打开（【已实现】）；L3 的扩展字段当前校验器只检查扩展外层（命名空间、对象值），不解释其语义，因此包本身能通过结构校验，但业务叠加层/候选样式属于【拟议】宿主能力。

### 3.15 与现有格式、导入路径的迁移适配表

| 来源/格式 | 现状 | 到标准包的映射 | 损失/注意 | 状态 |
|---|---|---|---|---|
| `.topo.json` v1.0 | 桌面直接读取并校验 | 原样进入 `validate_file`/`validate_bytes` | 无；唯一权威输入 | 【已实现】 |
| `cn.easytopo.datacom` 数通扩展 | 校验后语义解析 | 保留在 `extensions`；语义层供布局/查询 | 非法已知字段产生非致命语义问题，不阻断打开 | 【已实现】（指南） |
| `.etplugin`（`manifest.json` + `parser.wasm`） | 提交 `4da4221` 已实现：`crates/topo-plugin`（清单/ZIP/ABI/登记/运行）、`apps/plugin-runner`、桌面插件界面、示例与夹具（§5.2）；提交 `8dadbd7` 尚无 | 清单 8 字段即键；`emit()` 分块拼接后是一份标准包 v1.0 JSON，再经 `topo-core` 校验（§5.2.4） | 仅 Core Wasm（wasmi 0.46 解释）；清单不接受额外字段；无 CLI；无签名/市场 | 【已实现】（提交 `4da4221`） |
| 进程型解析器目录（后续选项） | 无 | 尚无已定协议；§5.3 只是候选设计，输出标准包或草案（拟议） | 原生进程隔离弱于 Core Wasm，需用户信任与独立的权限/沙箱评审 | 【拟议】（非 v1.0 插件，§5.8） |
| LLDP/邻接 CSV | 无内置导入 | §1 示例脚本映射为 `physical`/`both` + 证据 | 只覆盖示例列；真实厂商格式需各自解析器 | 示例【已实现】可运行；通用导入【拟议】 |
| 其他文本/二进制采集文件 | 无内置导入 | 外部程序或 `.etplugin` 拆文件、按需取字节（`read_at`）、自行映射 | 编码/分隔符/配对由解析器负责；插件输入快照已实现（提交 `4da4221`） | 插件输入通道【已实现，提交 `4da4221`】；通用映射【拟议】 |
| `.etproj` 工程文件 | 可打开（宿主存储） | **不是**解析器输入；快照已内嵌 | 开放解析器不产 `.etproj` | 设计见 [Spec.md](../../../Spec.md) §4.3 |
| RFC 8345 / 通用图格式（GraphML、DOT 等） | 无内置导入 | 需适配器：`both` 拆两条有向边并保留源 ID；终结结点映射端口；支撑关系保留 | 双向实体/多层/并行边需显式规则，不能无损直译 | 【拟议】 |
| 数通样例（branch-ha 等） | 可直接打开 | 已用标准字段 + 数通扩展 | 无 | 【已实现】 |

**迁移边界**：`.etplugin` 是 v1.0 唯一插件规范，**没有**“迁移到第二套托管清单”这一步：已有插件作者继续使用 8 字段清单与 `et_v1` ABI；v1.0 清单拒绝任何额外字段（`E_MANIFEST`），因此未来的 `entry`/`permissions`/`skill` 之类能力只能通过 §5.8 的新协议版本协商引入，不能夹带到 v1.0 清单。不要要求用户改写既有 `.topo.json` 样例；任何新字段都不得使旧样例失效。

### 3.16 标准包常见反模式

| 反模式 | 后果 | 正确做法 |
|---|---|---|
| 用数组下标或显示名当设备身份 | 重导入全量删增，丢失人工编排 | 稳定 ID（资产号/序列号）+ 名称分离 |
| 用随机 UUID/时间戳生成链路 ID | 同一采集重复运行产生重复链路 | 由规范端点/业务键派生确定性 ID |
| 为了“好看”把状态缺失写成 `up` | 误报正常 | 省略或写 `unknown`；界面显示问号 |
| 把并行链路合并成一条“带宽”边 | 丢失成员、证据和故障定位 | 每条成员独立 ID；用 `supports` 表达聚合/承载 |
| 把厂商字段直接加到节点上 | `E_SCHEMA` 拒绝整包 | 放入 `extensions.<反向域名>` |
| 把未证实推断直接写成链路事实 | 影响范围被夸大 | 写标准链路前须有规则/证据；推断放 `candidate` 声明（§7.5） |
| 输出带 BOM 或 `NaN` | `E_JSON` 拒绝 | 严格 UTF-8 无 BOM，有限数字 |
| 在标准字段里塞业务/容量字段 | 旧宿主拒绝 | 使用扩展命名空间，保持标准字段稳定 |

---

## 4. 最小图草案（拟议）

### 4.1 为什么需要草案

共同设计基线要求“**最小图只需稳定身份的设备和连接端点及必要版本信息，宿主补足上下文、做规范化及投影**”。标准包 v1.0 已把必填字段压得较小，但仍要求解析器为每个设备写 `name`/`layers`、为每个端点写端口对象、为每条链路写 `layer`/`direction`。草案把这层样板工作移给宿主：

- 解析器只说明：版本、网络身份、设备稳定 ID、端点（稳定 ID + 所属设备 + 显示标签）、连接（从端点到端点）。
- 宿主补：网络展示名、设备展示名、设备层集合、端口名称/状态、链路层与方向、默认状态、ID 排序、诊断与投影。
- 草案**只在宿主展开路径**被接受（当前不存在该展开器），用于降低编写成本；外部程序直接写文件时仍输出完整标准包，保证任何旧工具可直接使用。

> 状态：【拟议】。当前 `topo-core` 与桌面只接受标准信息包 v1.0；本文档的示例脚本输出标准包，不输出草案。

### 4.2 草案字段与约束

草案是单个 UTF-8 JSON（无 BOM、无重复键、有限数、深度 ≤ 64、大小 ≤ 256 MiB），根对象字段：

| 字段 | 必填 | 类型 | 约束/默认 | 语义 |
|---|---|---|---|---|
| `draft_version` | 是 | string | 固定 `"1.0"` | 草案版本；不匹配 `P_OUTPUT_VERSION` |
| `network_id` | 是 | string | 标准稳定 ID 语法 | 网络稳定键；与标准包同义 |
| `name` | 否 | string | 名称规则；默认 `network_id` | 网络展示名 |
| `devices` | 是 | array | 元素 `{id, name?, layers?}`；`id` 必填且唯一 | 设备稳定身份；`name` 默认 `id`；`layers` 省略时由连接推导 |
| `endpoints` | 是 | array | 元素 `{id, device, label?, status?}`；`id` 唯一，`device` 必须命中 `devices` | 连接端点；`label` 默认 `id`；`status` 省略 `unknown` |
| `links` | 是 | array | 元素 `{id?, from, to, layer?, direction?, status?, supports?, extensions?}`；`from`/`to` 必须命中 `endpoints`，不得相同；`id` 唯一（省略时按 §4.3.1 确定性派生，碰撞报 `E_DUP`） | 连接关系；`layer` 默认 `physical`；`direction` 默认 `both`；`status` 默认 `unknown` |
| `extensions` | 否 | object | 命名空间规则 | 根扩展，原样带入标准包 |
| `evidence` | 否 | object | 结构同 `org.easytopo.evidence` 根对象（§3.11） | 可选的声明/缺口；展开时写入标准包根 `extensions["org.easytopo.evidence"]` |

**最小草案**（R1 数据）：

```json
{
  "draft_version": "1.0",
  "network_id": "campus-lldp",
  "devices": [{"id": "ACC-01"}, {"id": "CORE-01"}],
  "endpoints": [
    {"id": "ACC-01:GE0_0_48", "device": "ACC-01", "label": "GE0/0/48"},
    {"id": "CORE-01:GE1_0_1", "device": "CORE-01", "label": "GE1/0/1"}
  ],
  "links": [
    {"id": "lldp-556ab3c7ff21893d", "from": "ACC-01:GE0_0_48", "to": "CORE-01:GE1_0_1", "layer": "physical"}
  ],
  "evidence": {
    "claims": [
      {
        "id": "claim:lldp-1",
        "subject": {"kind": "link", "id": "lldp-556ab3c7ff21893d"},
        "state": "confirmed",
        "sources": [
          {"file": "lldp_neighbors.csv", "line": 2, "side": "a", "record": "ACC-01,GE0/0/48,CORE-01,GE1/0/1"},
          {"file": "lldp_neighbors.csv", "line": 3, "side": "b", "record": "CORE-01,GE1/0/1,ACC-01,GE0/0/48"}
        ]
      }
    ]
  }
}
```

### 4.3 宿主编译规则（draft → 标准包 v1.0）

宿主必须按以下确定性规则展开，再进入标准校验：

| 步骤 | 规则 |
|---|---|
| 1. 根 | `schema_version="1.0"`；`network_id` 原样；`name` = 草案 `name` 或 `network_id`；`groups=[]`；根 `extensions` 合并草案根扩展与 `evidence`（写入 `org.easytopo.evidence`） |
| 2. 设备 | 每台设备 → 节点：`id`、`name`（默认 `id`）、`layers`（见步骤 3）、`tier="unknown"`、`status="unknown"`；不生成 `position` |
| 3. 层推导 | 每条连接的 `layer`（缺省补 `physical`）加入其两端端点所属设备的层集合；设备显式 `layers` 时取并集（显式 `layers` 必须为非空数组，否则展开后按 `E_SCHEMA` 报在 `/nodes/<k>/layers`）。**仅当**某设备既没有显式 `layers`、也没有任何连接为它贡献层（即孤立设备）时，宿主默认 `["physical"]` 并产生**一条 `warning`** `W_DRAFT_DEFAULT_LAYER`（【拟议】，§6.3.3；pointer 为草案 `/devices/<i>`，`entry: layers=default`，`entity_id` 为该设备 ID）。写了 `layers` 或至少一条连接贡献层的设备不触发；现行 v1.0 校验器不产生该码 |
| 4. 端点 | 每个端点 → 端口：`id` 原样、`node_id=device`、`name=label` 或 `id`、`status` 或 `unknown` |
| 5. 连接 | 每条连接 → 链路：`direction` 默认 `both`；`layer` 默认 `physical`；`supports` 默认 `[]`；`status` 默认 `unknown`；`extensions` 原样。`id` 原样；省略时按 §4.3.1 确定性派生。端点序恒定：`direction="forward"` 时 `source_port=from`、`target_port=to`（保持源宿，绝不排序）；`direction="both"` 时按端口 ID 的 UTF-8 字节序取 `source_port=min(from,to)`、`target_port=max(from,to)`（端点互换的 `both` 连接归一到同一链路身份） |
| 6. 排序与校验 | 按 ID 排序各数组，执行 §3 全部结构/引用/语义校验；任何错误不提交；诊断按 §4.3.2 映射回草案 pointer |
| 7. 冲突 | 草案内重复设备/端点/连接 ID（含派生 ID 与显式 ID 相撞）**在草案层（展开前）一次性**报 `E_DUP`，直接使用草案 pointer：pointer 为后出现者的草案路径（如 `/links/<i>/id`），`entry` 为先出现者的草案路径 `/links/<j>/id`；该错误不再进入标准包复验，也不在复验层重复上报。端点引用不存在设备、连接引用不存在端点分别报 `E_REF`，pointer 为草案路径（如 `/endpoints/2/device`、`/links/1/to`） |

**不可省略的事实**：草案不能表达“端口状态为 up”“设备层级为 core”“链路为 `both` 但仅单侧证据”等除默认值以外的信息——需要这些时使用完整标准包，或在 `extensions` 中由解析器自带语义（宿主不解释）。

#### 4.3.1 省略 `id` 的确定性生成

草案连接的 `id` 可省略；此时宿主必须按下面的字节级规则派生，使任何实现都能复算出同一个 ID，且结果与数组顺序无关：

1. **先补默认再归约**：`layer = 连接.layer ?? "physical"`，`direction = 连接.direction ?? "both"`。省略 `layer`/`direction` 与显式写成默认值得到相同输入，因此得到相同 ID。
2. **端点归约**：`direction == "both"` 时按端口 ID 的 UTF-8 字节序（等价于 ASCII 码点序）排序，记 `u = min(from, to)`、`v = max(from, to)`；`direction == "forward"` 时 `u = from`、`v = to`，保持源宿，不排序。
3. **字段编码与边界**：对每个字段串 `s` 定义 `enc(s) = f"{len(s.encode('utf-8'))}:{s}"`（十进制 UTF-8 字节长度 + 冒号 + 原串）。长度前缀就是字段边界，因此**不需要**任何转义或分隔符——即使字段内含 `:`、`.`、`-`、`\n` 也不会歧义；ID 与枚举按 §3.7 只含 ASCII，编码结果仍是合法 UTF-8。
4. **序列化与哈希**：`payload = "easytopo.draft-link.v1\n" + enc(u) + enc(v) + enc(layer) + enc(direction)`；`id = "draft-" + sha256(payload.encode("utf-8")).hexdigest()[:16]`。版本标签 `easytopo.draft-link.v1` 固定、不得改写；哈希输入不含 `status`、`supports`、`extensions`、`name`。
5. **碰撞**：两条草案连接派生同一 ID（两者都省略 `id`，或与某条显式 `id` 相同）→ **在草案层（展开前）一次性**报 `E_DUP`（pointer 后出现者 `/links/<i>/id`，`entry` 先出现者 `/links/<j>/id`），提示显式提供不同 `id`；宿主**不得**自动加后缀、改名或静默合并。该碰撞不进入标准包复验层，复验层也不重复上报（§4.3 步骤 7、§4.3.2）。
6. **归并边界**：只有 `both` 可按无序端点归并——端点互换、其余相同的两条 `both` 连接是同一链路身份（派生同一 ID；同时声明两条按碰撞报 `E_DUP`，不静默合并）。`forward` 保持源宿：`A→B` 与 `B→A` 是两条不同链路（派生不同 ID，不归并）。`both` 与 `forward` 的 `direction` 不同，永不归并。

可复算示例（记 `A="ACC-01:GE0_0_48"`、`B="CORE-01:GE1_0_1"`）：

| 草案连接（`from`, `to`, `layer`, `direction`） | 归约后 `(u, v, layer, direction)` | 派生 `id` |
|---|---|---|
| `A`, `B`（省略 layer/direction） | `(A, B, physical, both)` | `draft-6df35055b85b850b` |
| `A`, `B`, `physical`, `both`（显式写出默认值） | `(A, B, physical, both)` | `draft-6df35055b85b850b`（与上一行相同） |
| `B`, `A`（省略 layer/direction；端点互换的 `both`） | `(A, B, physical, both)` | `draft-6df35055b85b850b`（同一链路） |
| `A`, `B`, `physical`, `forward` | `(A, B, physical, forward)` | `draft-ebcbe8f9b368a8ae` |
| `B`, `A`, `physical`, `forward`（反向 forward） | `(B, A, physical, forward)` | `draft-00334b103d1bb702`（不是同一条） |
| `A`, `B`, `l2`（省略 direction） | `(A, B, l2, both)` | `draft-2e1c47eaf9ba7edf` |

第一行的哈希输入字节串是 `easytopo.draft-link.v1\n15:ACC-01:GE0_0_4815:CORE-01:GE1_0_18:physical4:both`（`ACC-01:GE0_0_48` 紧接下一字段的长度前缀 `15:`，无分隔符）；把任一行归约后的字段代入同一公式都能复算出右列 `id`（取 `sha256` 十六进制前 16 位）。

#### 4.3.2 标准包 pointer 回映草案（可执行规则）

展开步骤 6 会按 ID 重排数组，所以标准包里的数组下标与草案下标**一般不同**。回映必须按实体键 `(kind, id)` 查“展开来源索引”，不得按下标猜测。宿主在展开时建立 `origin` 索引：每个标准实体记录来源草案对象 pointer（`node → /devices/<i>`、`port → /endpoints/<i>`、`link → /links/<j>`），以及多来源字段的贡献 pointer 列表。给定一条标准包诊断（`code`、`pointer`、`entry`、`entity_id`、`message`）：

1. **定位实体**：从 `pointer` 的 `/<kind>/<n>` 段取实体种类与下标，读 `<base>/id` 得实体 ID；`pointer` 为空或只到根时改用诊断的 `entity_id`；两者都没有 → `draft_pointers: []`，`unmapped_reason: "no-pointer"`。
2. **查来源**：按 `(kind, id)` 查 `origin`；查不到（ID 不在本次展开结果中，或草案在展开后被改动）→ `draft_pointers: []`，`unmapped_reason: "unknown-entity"`。
3. **字段映射**（`i`/`j` 是来源索引给出的草案下标；末尾数组下标如 `/supports/<m>` 原样保留）。**链路端点字段按展开时记录的实际来源字段回映，不按 `source`/`target` 位置猜测**：`both` 在步骤 5 按端口 ID 字节序归约时可能交换两端（T17 反例：原草案 `from=B,to=A` 且 `A<B` 归约后，标准 `source_port=A` 来自原 `to`，`target_port=B` 来自原 `from`）；`forward` 保持源宿，`/source_port` 来自 `/from`、`/target_port` 来自 `/to`。多来源字段逐条按各自归约后的贡献 pointer 映射，不批量交换：

   | 标准包 pointer | 草案 pointer | 说明 |
   |---|---|---|
   | `/network_id`、`/name` | `/network_id`、`/name` | `name` 缺省取 `network_id`，仍指向 `/name` 供显式补写 |
   | `/schema_version`、`/groups...` | —（`host-default`） | 宿主常量/固定 `groups=[]`，草案无从表达 |
   | `/nodes/<k>/id`、`/name` | `/devices/<i>/id`、`/devices/<i>/name` | `name` 缺省为 `id`，仍指向 `/devices/<i>/name` |
   | `/nodes/<k>/layers`（及 `/layers/<m>`） | 多来源：`/devices/<i>/layers` 与所有贡献该层的 `/links/<j>/layer` | 去重后按 pointer 字符串 UTF-8 字节序排序；`/layers/<m>` 按该元素值匹配：`/devices/<i>/layers/<p>` 中等于该值的下标 + `layer == 该值` 的所有 `/links/<j>/layer`，无匹配则 `host-default` |
   | `/nodes/<k>/tier`、`/nodes/<k>/status`、`/nodes/<k>/position` | —（`host-default`） | 草案不表达，宿主默认 |
   | `/ports/<k>/id`、`/node_id`、`/name`、`/status` | `/endpoints/<i>/id`、`/device`、`/label`、`/status` | `label` 缺省为 `id`、`status` 缺省 `unknown`，仍指向对应草案字段 |
   | `/links/<k>/id` | `/links/<j>/id` | 显式或省略=生成；派生/显式碰撞属草案层 `E_DUP`，不进入标准复验（见下方层次边界）；回映函数若收到该字段仍按 `(kind,id)` 返回来源草案 `id` |
   | `/links/<k>/layer`、`/direction`、`/status`、`/supports`（及 `/supports/<m>`）、`/extensions/<ns>`（及子路径） | `/links/<j>/layer`、`/direction`、`/status`、`/supports`（及 `/supports/<m>`）、`/extensions/<ns>`（及子路径） | 缺省值同样指向草案字段，供显式补写 |
   | `/links/<k>/source_port` | 按实际来源：`forward` → `/links/<j>/from`；`both` → 归约后取较小端点的一端：若原 `from` 是较小端则 `/links/<j>/from`，若原 `to` 是较小端则 `/links/<j>/to` | 不按下标或位置猜测；T17 反例：`from=B,to=A`、`A<B` 时标准 `source_port=A` 指向原 `to`（`/links/<j>/to`） |
   | `/links/<k>/target_port` | 按实际来源：`forward` → `/links/<j>/to`；`both` → 取另一端的实际来源（`from=B,to=A`、`A<B` 时为 `/links/<j>/from`） | 与 `source_port` 来源相反；`forward` 原样保留 `source_port=from`、`target_port=to`；多来源逐条映射，不批量交换 |
   | `/links/<k>/name`、`/nodes/<k>/extensions/<ns>`、`/ports/<k>/extensions/<ns>` | —（`host-default`） | 草案不表达这些字段 |
   | `/extensions/<ns>`（`ns != org.easytopo.evidence`） | `/extensions/<ns>` | 原样带入 |
   | `/extensions/org.easytopo.evidence`（及子路径） | 多来源：`/evidence` 与 `/extensions/org.easytopo.evidence`（末尾子路径原样追加） | 两处合并写入同一命名空间 |

4. **多来源输出**：`draft_pointers` 始终是数组——去重后按 pointer 字符串 UTF-8 字节序排序；单来源即单元素数组（不设“单值字段”，避免歧义）。
5. **无法定位**：映射不到草案位置的标准诊断必须输出 `draft_pointers: []` 并在 `unmapped_reason` 写明 `host-default`（宿主常量/默认值，草案无从表达）、`unknown-entity`（来源索引查不到）或 `no-pointer`（诊断无 pointer/entity_id）；同时**原样保留**标准 `code`/`pointer`/`entry`/`message`。`draft_pointers` 只是辅助定位，绝不把标准 pointer 改写为猜测的草案 pointer。
6. **与 §4.4 的关系**：回映只把展开后校验的诊断指向草案编辑位置；“是否与 §1.4 语义一致”仍按 §4.4 的 `(kind, id)` 规范化比较，两者互不改变。

| 示例 | 标准包诊断输入 | 回映输出 |
|---|---|---|
| 显式 ID，forward 且下标不同 | 草案 `/links/1` 显式 `id:"phy-b"`、`from=A,to=B,direction:"forward"`，排序后成标准 `/links/0`；pointer `/links/0/target_port` | `draft_pointers: ["/links/1/to"]`（按 ID 找到 `/links/1`，不按下标） |
| `both` 端点互换（T17 反例） | 草案 `/links/1` 显式 `id:"phy-b"`、`from=B,to=A,direction:"both"` 且 `A<B`；展开排序后标准 `/links/0` 的 `source_port=A`、`target_port=B`；pointer `/links/0/target_port` | `draft_pointers: ["/links/1/from"]`（target 来自原 `from`）；同例 pointer `/links/0/source_port` 得 `["/links/1/to"]`（source 来自原 `to`）。若 `direction:"forward"`，则 `/source_port` → `/links/1/from`、`/target_port` → `/links/1/to`，原样保留 |
| 派生 ID 碰撞（草案层诊断，不是标准复验层回映） | 草案 `/links/1` 省略 `id` 与 `/links/0` 的显式/派生 ID 相同 | 由草案层在展开前报 `E_DUP`：pointer `/links/1/id`、entry `/links/0/id`；不进入标准包复验，回映函数不会重复收到该诊断。若直接用构造输入测试回映函数，只能标为函数级单元测试（正常端到端流程不可达），不得承诺标准复验再次上报 |
| 标准复验层可达结构示例（显式空层） | 草案 `/devices/1` 显式 `layers: []`；按 §4.3 步骤 3 展开后，标准复验在对应 `/nodes/<k>/layers` 报 `E_SCHEMA`（非空约束） | `draft_pointers: ["/devices/1/layers"]`（按 `(kind,id)` 找到 `/devices/1`，不按下标）；说明标准复验层可达的诊断正常回映，不涉及重复上报 |
| 省略默认值 | pointer `/links/2/layer`（来自被省略的 `layer` 默认 `physical`） | `draft_pointers: ["/links/1/layer"]`（供显式补写） |
| 合并多来源（层） | pointer `/nodes/0/layers/0`，值为 `physical`；草案 `/devices/0` 无 `layers`，贡献者为 `/links/0/layer` 与 `/links/1/layer` | `draft_pointers: ["/links/0/layer", "/links/1/layer"]` |
| 合并多来源（证据） | pointer `/extensions/org.easytopo.evidence/claims/0/state` | `draft_pointers: ["/evidence/claims/0/state", "/extensions/org.easytopo.evidence/claims/0/state"]`（字节序 `/evidence...` < `/extensions...`） |
| 缺省可补写 | 草案 `/endpoints/1` 未写 `status`；pointer `/ports/1/status` | `draft_pointers: ["/endpoints/1/status"]` |
| 无法定位（宿主默认） | pointer `/links/0/name`（草案无连接名称） | `draft_pointers: []`，`unmapped_reason: "host-default"` |
| 无法定位（无对应实体） | pointer `/groups/0/parent_id`（草案无组） | `draft_pointers: []`，`unmapped_reason: "unknown-entity"` |
| 无法定位（无 pointer） | `E_IO` 等根级/IO 失败，无 pointer 且无 entity_id | `draft_pointers: []`，`unmapped_reason: "no-pointer"` |

> **E_DUP 的层次边界**：草案内重复 ID（含省略 `id` 的派生碰撞、派生与显式相撞）属于**草案层**错误，由展开器在展开前以草案 pointer 一次性诊断（pointer 后出现 `/links/<i>/id`、entry 先出现 `/links/<j>/id`，见 §4.3 步骤 7 与 §4.3.1 第 5 条），不进入标准包复验，也不存在“标准层再次报告同一碰撞”的流程；§4.3.2 的标准诊断回映只处理真正到达标准复验层的诊断（如非法层/空 `layers` 的 `E_SCHEMA`、`E_REF`、`E_LAYER` 等）。回映函数单元测试可以构造任意标准诊断输入，但不得据此宣称端到端流程会重复上报。

### 4.4 草案展开的期望结果

§4.3 的默认补全（`name` 缺省取 `network_id`、`groups=[]`、根 `extensions`、节点/端口/链路默认值、链路 `supports=[]` 等）会写出与 §1.4 不同的字段集合、字段顺序与字节，因此**“与 §1.4 逐字一致”不是草案展开的目标，也不可能仅靠在草案连接上补链路 `extensions`、根省略 `evidence` 达成**。对 §4.2 草案按 §4.3 展开后，与 §1.4 期望包的一致性是**规范化图语义一致**，比较范围与差异如下：

| 比较维度 | §4.2 草案按 §4.3 展开 | §1.4 期望标准包 | 是否一致 |
|---|---|---|---|
| 网络身份 | `network_id="campus-lldp"`；草案未给 `name`，按 §4.3 缺省为 `network_id` | `network_id="campus-lldp"`；`name="LLDP 邻居快照"` | `network_id` 一致；`name` 不同（缺省值 vs 显式展示名） |
| 实体集合 | 2 节点 `ACC-01`/`CORE-01`（`layers` 由连接推导为 `["physical"]`）、2 端口（`label`→`name`）、1 链路 `lldp-556ab3c7ff21893d`（`from`/`to`→`source_port`/`target_port`、`layer:"physical"`、`direction` 默认 `both`） | 同 2 节点 / 2 端口 / 1 链路，ID、端点、层、方向、状态相同 | 按 `(kind,id)` 归一化后一致 |
| 默认字段与包装 | 根含 `groups=[]` 与根 `extensions`（合并草案根扩展与 `evidence`）；按 §4.3 补齐节点 `tier`/`status`、端口/链路 `status`、链路 `supports=[]` 等默认值 | 根省略 `groups`/`extensions`；节点省略 `tier`/`status`；端口/链路省略 `status`/`supports` | 经 §3.7 归一化后一致；原始字段集合与字节不同 |
| 证据 | 草案 `evidence.claims[]` 写入根 `extensions["org.easytopo.evidence"]`；claim `subject` 指向链路 ID，`sources` 两条（line 2/3、side a/b） | 链路级 `extensions["org.easytopo.evidence"]`：`state:"confirmed"`、`sides:["a","b"]`、`sources` 两条（line 2/3、side a/b） | 证据归属的链路与两条来源（文件/行/方向侧/原始记录）语义一致；存放位置与包装字段不同（根 `claims[]` vs 链路扩展；`sides` 汇总字段仅链路扩展有） |
| 字节序列化 | 字段顺序、是否写出默认值、缩进由宿主确定性序列化决定 | §1.4 的固定字节（UTF-8、2 空格缩进、单个末尾 LF） | **不一致** |

- 若需要与 §1.4 **逐字一致**，应直接使用 §1.4 标准包（或 §1.4 的 `lldp_min.py`/`lldp_to_package.py` 输出；二者已分别验证与 §1.4 期望 JSON 逐字节一致）。草案路径只保证上述规范化图语义等价：`id`、类型集合、拓扑连接、层/方向、默认归一后的状态，以及证据到实体与来源记录的关联。
- 即使在草案中补 `name:"LLDP 邻居快照"`、链路 `extensions` 并省略根 `evidence`，仍会因 `groups=[]`、显式默认字段与序列化字段顺序等与 §1.4 字节不同；**不要把它写成“保持逐字一致”的途径**。
- **R1 验收以 §1.4 的标准包为准**；草案是未来宿主展开路径的可选简化（拟议，当前不存在展开器）。

### 4.5 不要混淆的边界

- 草案**不是**新文件后缀，也不能保存为 `.topo.json` 直接打开；当前校验器会以 `E_SCHEMA` 报未知字段 `draft_version`。
- 草案**不是**标准包的精简校验：展开后仍执行同一套校验，AI/代码/混合没有豁免。
- 草案不接受位置、层级、业务等复杂字段的“隐含猜测”；需要就写完整标准包或扩展，由宿主语义层决定是否投影。

---

## 5. 接入路径与离线插件

### 5.1 路径 A：外部程序直接产包

**流程【已实现标准包入口；宿主交互部分已有设计】**

```text
任意语言程序 / 脚本
   │ 写单个 UTF-8 JSON 文件（临时文件 + 原子替换）
   ▼
*.topo.json（标准信息包 v1.0）
   │ 用户打开 / 更新当前网络
   ▼
宿主：严格解码 → 版本 → 结构 → 引用/语义 → 归一化索引 → 布局/渲染/诊断
   │ 全部 error 通过才可提交
   ▼
新工程 / 差异预览 → 应用 → 可操作拓扑
```

**解析器义务**

1. 产出符合 §3 的标准包；建议按 ID 排序以稳定字节输出。
2. 只使用稳定 ID 与显式事实；缺失用省略或 `unknown`，不得编造。
3. 写文件使用临时文件 + 原子替换；失败保留上一份输出。
4. 需要逐条证据/业务语义时用扩展命名空间，不修改标准字段语义。
5. 如果程序自己要联网或调用模型，那不属于宿主能力：宿主不掌握其密钥、不审计其外呼。路径 B 的 v1.0 `.etplugin`（§5.2）同样没有宿主模型代理或 `permissions` 字段；受控模型访问只在 §7（【拟议】、须走 §5.8 新协议协商）中出现，今天没有任何插件路径提供它。

**宿主义务**

1. 对所有 `.topo.json` 走同一严格校验；不因“是本机程序生成的”跳过校验。
2. 失败时显示阶段、错误码、JSON Pointer、缺失 ID/行号与修复提示；保留旧工程/旧图（[Spec.md](../../../Spec.md) §4.2）。
3. 同 `network_id` 的重导入先做差异预览，不自动覆盖人工编排。
4. 不把无效标准包送给任何解析器或语义层；版本错误优先于字段错误。

**适用场景**：已有 Python/Go/Shell/Java 等任意语言的采集转换脚本；一次性导入；批量离线产包；不希望安装插件运行时；解析器只是确定性代码，不需要宿主模型代理。

**现状**：`crates/topo-core` 已实现严格解码与校验，桌面通过 `--file` 打开标准包；数通扩展已按指南消费。提交 `8dadbd7` 与 `4da4221` 没有独立校验 CLI；D0 增量（§8.2 D0.1）起仓库工作区提供 `easytopo package check`（D0 可用，见 §5.6.2 与 [samples/open-parser/lldp/README.md](../../../samples/open-parser/lldp/README.md)），其余 CLI 子命令仍为【拟议】。外部程序直出标准包在提交 `8dadbd7` 与 `4da4221` 都可端到端运行；提交 `4da4221` 另有 `.etplugin` 插件路径（§5.2），提交 `8dadbd7` 尚未包含。

### 5.2 路径 B：离线解析插件 `.etplugin` v1.0

> **唯一插件规范**：v1.0 插件只有一种——`.etplugin`（ZIP 内 `manifest.json` + `parser.wasm`，Core Wasm ABI `et_v1`）。本册不定义第二套插件清单或进程插件协议；§5.3 的“进程型解析器”只是未来独立选项（§5.8），**不是** v1.0 插件，也不是安装步骤。第三方实现以本节 + [Spec.md](../../../Spec.md) §3 为准。
>
> **基线说明**：以下实现与行为已在本机 `origin/main` 提交 `4da42212af6b9724967135de6d57406a948b19ce` 核对（`git show` / `git ls-tree` / `git grep`，只读取证）。关键路径与符号：`crates/topo-plugin/src/manifest.rs`（`Manifest`、`PluginVersion`、`MANIFEST_VERSION`、`ABI_VERSION`、`OUTPUT_VERSION`、`MODULE_FILE`）、`bundle.rs`（`verify_bundle_bytes`、`MAX_PACKAGE_BYTES`）、`packager.rs`（`package_bundle`、`prepare_sdk_module`）、`registry.rs`（`PluginRegistry`、`InstallOutcome`、`match_candidates`、`default_registry_root`）、`input.rs`（`InputSnapshot`、`InputLimits`）、`error.rs`（`ErrorCode`、`PluginDiagnostic`）、`runner.rs`（`PluginRunner`、`execute_job_directory`、`RunLimits`）、`wasm.rs`（`validate_wasm_module`、`HostFunction`、`MAX_MEMORY_PAGES`）、`platform.rs`（内存预算）；`apps/plugin-runner/src/main.rs`；`apps/desktop/src/app/plugin_ui.rs`；`plugins/examples/campus-dual-table`；`samples/plugin-inputs/campus-dual-table`；`samples/plugins/campus-dual-table.etplugin`；`4da4221` 的文档 `README.md` 与 `docs/解析插件指南.md`（后者是同一 v1.0 协议的操作指南，不另立字段）。**提交 `8dadbd7` 的目录树尚未包含这些源码、示例与文档路径**，因此正文以“提交 `4da4221` 相对路径 + 符号”标注，不建立指向提交 `8dadbd7` 中不存在文件的 Markdown 链接。

#### 5.2.1 插件包格式

`.etplugin` 是标准 ZIP，根目录**只能**有两个普通文件：

| 根条目 | 约束 | 符号/常量 |
|---|---|---|
| `manifest.json` | 严格 UTF-8 JSON；≤ 64 KiB；拒绝重复对象键与未知字段；允许标准 JSON 尾随空白（含末尾 LF），打包器会重写为规范化无尾随换行文本 | `MANIFEST_FILE`、`MAX_MANIFEST_BYTES` |
| `parser.wasm` | Core Wasm 模块（wasm32、小端、单内存）；≤ 32 MiB | `MODULE_FILE`、`MAX_WASM_BYTES` |

- ZIP 包 ≤ 32 MiB；仅接受 stored / deflate；拒绝目录项、重复项、加密项、符号链接、特殊文件、路径穿越和额外根条目（`bundle.rs`、`zip_support.rs`）。
- 安装只校验并登记，**不执行**模块；候选匹配只读清单里的文件基本名，也不实例化 Wasm（`registry.rs`）。

#### 5.2.2 清单 `manifest.json`（v1.0 唯一字段集）

清单必须**且只能**包含以下 8 个字段；没有 `permissions`、`entry`、`skill`、`protocol_version`、`limits` 等额外字段（出现即 `E_MANIFEST`）。这是提交 `4da4221` 的示例插件 `plugins/examples/campus-dual-table/manifest.json` 原文：

```json
{
  "manifest_version": "1.0",
  "id": "com.example.campus",
  "name": "园区双表解析器",
  "version": "1.2.0",
  "abi_version": "1.0",
  "output_version": "1.0",
  "module": "parser.wasm",
  "match_any": [
    ["inventory.csv", "circuits.csv"],
    ["campus.dump"]
  ]
}
```

| 字段 | 必填 | 约束（提交 `4da4221` 实现） | 语义 |
|---|---|---|---|
| `manifest_version` | 是 | 固定 `"1.0"` | 清单格式版本；不匹配 `E_MANIFEST` |
| `id` | 是 | 1–128 字节 ASCII 反向域名，至少两段，`^[a-z][a-z0-9-]*(\.[a-z][a-z0-9-]*)+$`；拒绝末尾换行 | 插件稳定身份；同 id 可保留多版本，只激活一个 |
| `name` | 是 | 非空白，≤256 Unicode 字符，禁止控制字符 | 展示名 |
| `version` | 是 | 三段点分十进制，每段 0–65535，无前导零，按数值元组排序 | 发行版本；同 id+version 内容不同拒绝覆盖 |
| `abi_version` | 是 | 固定 `"1.0"` | Core Wasm ABI 版本（`et_v1`） |
| `output_version` | 是 | 固定 `"1.0"` | 输出标准信息包版本；与 `schema_version` 对齐 |
| `module` | 是 | 固定 `"parser.wasm"` | 模块根文件名 |
| `match_any` | 是 | 1–16 个候选组；每组 1–16 个不同 UTF-8 文件基本名；每名 ≤255 字节；禁止路径分隔符、空名、`.`、`..`；按 NFC 规范化后区分大小写，组内规范化重名拒绝 | 任一组内**全部**文件基本名命中即匹配；多组任一命中即候选 |

- 匹配只看基本名（忽略目录前缀）；同名条目的消歧由插件读取规范路径后自行处理（`manifest.rs::matches_names`）。
- `PluginVersion` 为 `(u16, u16, u16)`，比较按数值元组，不按字符串排序（`1.10.0 > 1.9.0`）。

#### 5.2.3 打包器、构建与版本登记

- 打包器 `etplugin-pack`（`crates/topo-plugin/src/bin/etplugin-pack.rs`、`packager.rs`）接收清单与编译后的 Wasm：只移除白名单全局导出 `__heap_base`、`__data_end`；其他额外导出或同名非全局导出拒绝打包；随后重新执行完整 ABI 校验并生成**确定性 ZIP**（固定时间戳、权限、稳定条目顺序）。相同输入得到相同摘要。
- 示例构建脚本 `scripts/build-sample-plugin.sh` / `.ps1` 封装 `RUSTFLAGS="-C link-arg=--max-memory=268435456"`、`cargo build --manifest-path plugins/examples/campus-dual-table/Cargo.toml --target wasm32-unknown-unknown --release --locked` 与 `etplugin-pack`，输出 `samples/plugins/campus-dual-table.etplugin`。首次构建需要已安装 `wasm32-unknown-unknown` 目标（`rustup target add wasm32-unknown-unknown`）。
- 本地登记 `PluginRegistry`（`registry.rs`）：
  - 根目录由 `EASYTOPO_PLUGIN_DIR` 指定；未设置时使用平台默认目录（macOS `~/Library/Application Support/EasyTopo/plugins`；Windows `%LOCALAPPDATA%\EasyTopo\plugins`；Linux `$XDG_DATA_HOME/easytopo/plugins` 或 `~/.local/share/easytopo/plugins`）。
  - 相同 `id`+`version`+相同包摘要 → 幂等复用；相同 `id`+`version` 但摘要不同 → 拒绝覆盖（`E_MANIFEST`）。
  - 安装更高版本成功后自动激活；`activate` 显式切换任意已安装版本；`rollback` 切回低于当前激活版本的最高已安装版本；`disable`/`enable` 只影响后续候选匹配；运行中任务锁定启动时版本直至退出。
  - `registry.json` 原子写入；每次加载已安装版本重新校验清单、Wasm ABI 与模块摘要（`registry.rs::load`）。
- 多候选（多个插件匹配同一输入）：按 `id` 排序展示，用户选择；只有一个候选时可预选但仍须确认“开始解析”；零候选时界面提示“没有匹配的已启用插件”，可手选已启用且兼容的插件、安装本地包或返回（Spec A03 还要求列出缺少的文件名）；**禁止静默重试或自动切换插件**。
- 输入快照 `InputSnapshot` 支持单个普通文件、目录、ZIP：路径 UTF-8、NFC、`/` 分隔，拒绝绝对路径/盘符/反斜线/空段/`.`/`..`/NUL/软硬链接/重解析点/特殊文件/加密项/非 stored-deflate/规范化重名；条目按规范路径 UTF-8 字节升序编号，索引从 0 开始；原始字节交给插件（编码由插件负责）；上限为 10,000 文件、路径 1,024 字节、单文件 512 MiB、合计 2 GiB、压缩输入 2 GiB（`input.rs` 常量）。

#### 5.2.4 执行协议、Core Wasm ABI v1.0 与权限边界（提交 4da4221 已实现）

- **执行引擎**：提交 `4da4221` 的 `apps/plugin-runner` 是单次任务子进程入口；`crates/topo-plugin/src/runner.rs` 的 `PluginRunner` 为每次调用建立私有任务目录，写入 `parser.wasm`、`request.json` 与输入快照，然后启动 `plugin-runner` 子进程。当前引擎为 **wasmi 0.46**（`crates/topo-plugin/Cargo.toml`、`runner.rs`），ABI 与具体引擎解耦，后续可替换执行引擎而保持包格式与导入签名稳定；**不是 Wasmtime**。`Spec.md` 两提交在此处表述不同：提交 `8dadbd7` 的 `Spec.md` §3.2/§3.3/§4.1 仍写 Wasmtime，提交 `4da4221` 已改为 wasmi 0.46 / wasmi StoreLimits / Core Wasm（`git diff 8dadbd7 4da4221 -- Spec.md`，见 §9.1）；本册以提交 `4da4221` 与实现为准。运行器路径按 `RunnerConfig::executable` → 环境变量 `EASYTOPO_PLUGIN_RUNNER` → 当前可执行文件同目录的 `plugin-runner`（Windows 为 `plugin-runner.exe`）顺序解析（`runner.rs::resolve_runner_executable`）；从源码运行桌面插件解析前需先构建 `plugin-runner`。
- **模块形态**：Core Wasm、wasm32、小端、单个模块自有的非共享线性内存；禁用 WASI、线程、memory64、多内存、tail call、扩展常量、`start` 节和未列出的导入；只能导出 `memory` 与 `parse`（`() -> i32`）；内存必须声明最大值且 ≤ 4,096 页（256 MiB）；最多 1 个表、每表 ≤ 16,384 项（`wasm.rs`：`validate_wasm_module`、`MAX_MEMORY_PAGES`、`MAX_TABLES`、`MAX_TABLE_ELEMENTS`）。
- **宿主函数**（导入模块 `et_v1`，七项；签名在两个提交的 `Spec.md §3.2` 中相同，且与实现一致）：

| 导入 | 签名 | 语义 |
|---|---|---|
| `entry_count` | `() -> i32` | 按规范路径 UTF-8 字节升序编号的输入条目数 |
| `entry_meta` | `(index: i32, dst: i32, cap: i32) -> i32` | 写入紧凑 JSON `{"path":"...","size":N}`；`cap=0` 查询长度 |
| `read_at` | `(index: i32, offset: i64, dst: i32, cap: i32) -> i32` | 从稳定只读快照读取 1 B–1 MiB，允许短读 |
| `emit` | `(src: i32, len: i32) -> i32` | 顺序追加 1 B–1 MiB 输出块，成功返回 0；拼接后必须是**一份** v1.0 标准信息包 |
| `progress` | `(permille: i32) -> i32` | 报告 0–1,000 单调进度，成功返回 0 |
| `diagnostic` | `(src: i32, len: i32) -> i32` | 提交 1 B–8 KiB 完整诊断 JSON，成功返回 0 |
| `cancelled` | `() -> i32` | 0 继续，1 宿主已请求取消 |

- **宿主负返回**：`-1` 参数/线性内存越界；`-2` 条目索引或文件偏移非法；`-3` 输入读取失败；`-4` 调用/读取/输出/诊断/燃料限额超限；`-5` 已取消；`-6` 诊断或协议格式错误。首次宿主错误锁定任务终态，插件看到负值应立即停止。
- **`parse()` 返回**：`0` 成功（要求输出非空、完整 UTF-8、单个 JSON 值且无 `error` 诊断）；`1` 输入不匹配（→ `E_PLUGIN_DIAGNOSTIC`）；`2` 内容错误（→ `E_PLUGIN_DIAGNOSTIC`）；`3` 插件报告取消（→ `E_CANCEL`）；`4` 内部失败（→ `E_PLUGIN_DIAGNOSTIC`）；其他未知状态 → `E_ABI`。
- **诊断**：`PluginDiagnostic` 字段 `severity`（`info/warning/error`）、`code`（必须以 `P_` 起始，只含大写 ASCII/数字/下划线，最长 128 字节）、`message`（非空白）、可选 `pointer`（空串或合法 JSON Pointer）、`entry`（输入快照规范路径）、`line`/`column`（从 1 计数）、`entity_id`；诊断对象拒绝未知字段（`deny_unknown_fields`）；单条 ≤ 8 KiB，最多保留 1,000 条；即使 `parse()` 返回 0，任一 `error` 诊断也阻止提交（`error.rs`、`runner.rs`）。示例插件实际发射的 `P_` 码是 `P_INVALID` 与 `P_UNMATCHED`。
- **任务目录（内部运行格式，不是用户安装格式）**：`request.json`（协议版本、插件身份、模块摘要、超时与限额）、`parser.wasm`、`input/snapshot.json`、`input/data/*.bin`、`events.ndjson`（进度）、`cancel.flag`、`output.json`（通过校验前的暂存输出）、`result.json`（子进程结果、诊断、统计）。`plugin-runner --job-dir <DIR>` 是该内部协议的执行入口；**普通用户不直接调用它**，也不存在 `EASYTOPO_JOB`/`stdout JSONL` 的 v1.0 插件接口。
- **限额（提交 `4da4221` 默认，清单不能放宽）**：安装包 32 MiB、清单 64 KiB、Wasm 32 MiB；输入 10,000 文件 / 1,024 B 路径 / 512 MiB 单文件 / 2 GiB 合计；线性内存 256 MiB（4,096 页）、1 个表 ≤16,384 项、初始 fuel 5,000,000,000、宿主调用 ≤1,000,000 次、累计 `read_at` ≤4 GiB、输出 ≤256 MiB、诊断 ≤1,000 条且单条 ≤8 KiB、墙钟超时 120 s（`RunnerConfig.timeout` 夹紧 1 ms–120 s）、取消宽限 500 ms、子进程内存预算 1 GiB（`runner.rs` 常量、`RunLimits::clamped`）。
- **现有权限/隔离边界（必须如实理解）**：子进程没有 WASI、网络、文件系统和任意路径导入；模块只能调用七个 `et_v1` 宿主函数；任务目录与输入快照使用私有权限；父进程按平台强制 1 GiB 子进程预算（Linux 在 `exec` 前设 `RLIMIT_AS`；macOS 每 10 ms 用 `proc_pid_rusage` 采样物理内存，超限终止并回收；Windows 使用带内存限制与 `KILL_ON_JOB_CLOSE` 的 Job Object，均在 `platform.rs`）。**但运行器仍以当前用户权限启动，当前没有 chroot/namespace/文件系统访问沙箱，也没有签名信任分发或在线插件市场**；发布封装仍需按目标平台验证上述内存监护路径与 Linux 1 GiB 上限。清单里**没有** `permissions`、`skill`、`ai_proxy`、`network` 等字段；插件当前不能请求宿主机模型代理，也不能声明 SKILL。插件需要模型能力时，v1.0 下只能由用户自己在外部程序中处理（不属于插件协议），或等待后续独立协议（§5.8、§7）。
- **提交 `4da4221` 的错误码**（`error.rs::ErrorCode`）：`E_MANIFEST`、`E_INPUT`、`E_ABI`、`E_TRAP`、`E_TIMEOUT`、`E_PROCESS`、`E_LIMIT`、`E_CANCEL`、`E_PLUGIN_DIAGNOSTIC`。输出还要通过 `topo-core` 的标准包校验（§6.3.1 的 `E_JSON`/`E_VERSION`/`E_SCHEMA`/`E_DUP`/`E_REF`/`E_GROUP`/`E_LAYER`/`E_ENDPOINT` 等）；任何失败丢弃暂存，已有工程与上一次成功快照保持可用。
- **示例插件**：`plugins/examples/campus-dual-table`（`no_std` Rust、固定 bump allocator）同时接受 `dual-table` 两张 CSV 或 `merged/campus.dump`（`[inventory]`/`[circuits]` 分段）；支持 CSV 引号、跨行字段、UTF-8 BOM、取消检查、分块读取/输出、结构化诊断；两输入产生同一规范快照：2 台设备、2 个端口、1 条 `phy-2` 物理链路（`down`，设备状态缺省 `unknown`）。`samples/plugin-inputs/campus-dual-table/expected.topo.json` 是直导黄金包，插件输出经 `topo-core::validate_bytes` 后与其快照比较。

#### 5.2.5 从已有示例到离线插件实际运行验证的最短受支持步骤

前提：检出提交 `4da42212af6b9724967135de6d57406a948b19ce`（`origin/main` 所指；提交 `8dadbd7` 的目录树没有这些路径与示例）。以下命令均在仓库根目录运行、全部离线；命令与预期来自提交 `4da4221` 的 `README.md`、`docs/解析插件指南.md` 与测试源码，本文档核对未执行这些构建/测试命令（只读核对）。

**最短受支持路径一览**

| 目标 | 最短步骤 | 实际执行的组件 |
|---|---|---|
| 1. 只验证插件真实运行（不重新构建插件） | 最短 A | 仓库内既有 `samples/plugins/campus-dual-table.etplugin` → `plugin-runner` 子进程 → `topo-core` 校验 |
| 2. 从已有示例目录重建插件再验证 | 最短 B | `plugins/examples/campus-dual-table` → `etplugin-pack` → 最短 A |
| 3. 在桌面离线安装并运行 | 最短 C | 桌面“插件管理 / 解析插件与采集导入” → 同一运行器与校验管线 |

> 三条路径都不需要联网、不需要 EasyTopo 网络服务，也不涉及任何“进程型插件协议”或 `parser.json`：最短步骤只使用 v1.0 `.etplugin`（§5.2）。

**最短 A（一条命令，验证真实插件执行）**

```sh
cargo test -p plugin-runner --test sample_e2e --locked --offline
```

该测试（`apps/plugin-runner/tests/sample_e2e.rs`）加载已在仓库中的 `samples/plugins/campus-dual-table.etplugin`，通过真实子进程 `plugin-runner` 分别解析 `samples/plugin-inputs/campus-dual-table/dual-table`（目录）与 `merged/campus.dump`，断言两份输出字节一致、进度到 1000、无诊断、`calls >= 10`，把输出交给 `topo-core::validate_bytes` 并与 `expected.topo.json` 比较快照：**2 网元 / 2 端口 / 1 链路 `phy-2`（`down`）**。同文件还覆盖带 UTF-8 BOM 的 dump、运行中取消、超时、trap、诊断错误，以及示例插件对非法 `device_id` 产出 `P_INVALID` 的负例。若本机 Cargo 依赖缓存不完整，`--offline` 会失败；需要先在可联网环境预取依赖，再回到离线环境重跑。

**最短 B（从示例目录重建插件后再验证）**

```sh
rustup target add wasm32-unknown-unknown        # 仅首次，需已安装该 target 或允许离线获取
scripts/build-sample-plugin.sh                  # 构建 plugins/examples/campus-dual-table 并打包到 samples/plugins/
cargo test -p plugin-runner --test sample_e2e --locked --offline
```

`scripts/build-sample-plugin.sh` 执行 `RUSTFLAGS="-C link-arg=--max-memory=268435456" cargo build --manifest-path plugins/examples/campus-dual-table/Cargo.toml --target wasm32-unknown-unknown --release --locked`，再调用 `etplugin-pack` 生成确定性 `samples/plugins/campus-dual-table.etplugin`。Windows 使用 `powershell -ExecutionPolicy Bypass -File scripts/build-sample-plugin.ps1`。

**最短 C（桌面 UI 实际安装并运行）**

```sh
cargo build --locked -p plugin-runner            # 让运行器与桌面程序位于同一目录；发布构建为 -p desktop -p plugin-runner
cargo run --locked -p desktop                    # 或 ./target/release/desktop
```

然后在桌面中：

1. 首页“插件管理”或工作台顶栏打开“解析插件与采集导入”窗口，安装 `samples/plugins/campus-dual-table.etplugin`（也可直接点“安装随包示例插件”）；界面展示 id `com.example.campus`、版本 `1.2.0`、来源与摘要，安装不执行模块。
2. 导入 `samples/plugin-inputs/campus-dual-table/dual-table`（目录，含 `inventory.csv`+`circuits.csv`）或 `samples/plugin-inputs/campus-dual-table/merged/campus.dump`；窗口内也有“使用随包示例采集包（双表）”“使用随包示例 dump”按钮（`EASYTOPO_PLUGIN_ASSETS_DIR` 可指向 `samples` 目录）。
3. 候选匹配到 `com.example.campus` v`1.2.0`（单候选预选，仍需确认），点击“开始解析”；观察进度、诊断与“取消解析”。
4. 成功后输出经标准包严格校验进入工作台：**2 设备（`ag-01`、`pe-01`）/ 2 端口 / 1 链路 `phy-2`（`down`）**。从源码直接运行时若未先构建 `plugin-runner`，桌面会找不到运行器；发布包会随附运行器（提交 `4da4221` 的 `README.md`）。

**示例目录与验收**

| 路径 | 内容 |
|---|---|
| `plugins/examples/campus-dual-table/{Cargo.toml,src/lib.rs,manifest.json}` | 示例插件源码与清单；示例 `Cargo.toml` 为独立 `cdylib`（workspace `exclude`） |
| `samples/plugin-inputs/campus-dual-table/dual-table/{inventory.csv,circuits.csv}` | 双表输入（2 行设备清单 + 1 行电路） |
| `samples/plugin-inputs/campus-dual-table/merged/campus.dump` | 同一数据的合并 dump（`[inventory]`/`[circuits]`） |
| `samples/plugin-inputs/campus-dual-table/expected.topo.json` | 直导期望标准包（2/2/1，`phy-2` down） |
| `samples/plugins/campus-dual-table.etplugin` | 已打包示例插件（20,176 字节，提交 `4da4221` 内） |

**自动化回归命令（提交 `4da4221` 的指南）**

```sh
cargo test -p plugin-runner --test sample_e2e --locked --offline
cargo test -p topo-plugin --all-targets --locked --offline
cargo test -p desktop --test plugin_flow --locked --offline
cargo clippy -p topo-plugin -p plugin-runner --all-targets --locked --offline -- -D warnings
```

**与外部语言 LLDP 快速入门的区别与共同验收**

| | 外部语言单文件 LLDP（文首/§1） | `.etplugin` 示例（本节） |
|---|---|---|
| 输入 | 两行双向 LLDP CSV（`local_device,local_port,remote_device,remote_port`） | `inventory.csv`+`circuits.csv` 或 `campus.dump` |
| 产出 | `campus-lldp.topo.json`：`ACC-01`/`CORE-01`、链路 `lldp-556ab3c7ff21893d`、证据扩展 | 插件输出：`pe-01`/`ag-01`、端口 `pe-01:p2`/`ag-01:p2`、链路 `phy-2`（`down`），与 `expected.topo.json` 归一后一致 |
| 共同验收 | **2 设备 / 2 端口 / 1 物理链路**，均通过同一 v1.0 校验并进入同一布局/画布 | 同左 |
| 接入方式 | 任何语言程序写 `.topo.json`，桌面直接打开 | `.etplugin` 安装、匹配、子进程执行、输出再校验 |

两者输入与 ID 不同，**不能互相替代或混用输入**；共同点是输出契约与验收结果一致（2/2/1）。示例插件不解析 LLDP CSV，外部脚本也不走插件 ABI。

### 5.3 后续设计选项：进程型解析器调用协议（拟议，非 v1.0 插件）

> **重要边界**：以下内容仅是**未来独立设计选项**（任意语言进程 + JSONL/控制通道 + 可选宿主模型代理），**不是** v1.0 `.etplugin` 插件协议的一部分，**不是**当前 `.etplugin` 的安装/执行步骤，也不得作为新默认执行方式。v1.0 插件唯一规范见 §5.2；进程型选项如要采用，必须发布新的协议版本/清单命名空间并经过安全与兼容评审（§5.8、§7）。本节描述的 `parser.json`、`protocol_version`、`permissions`、`skill`、`ai_proxy` 等字段在提交 `4da4221` 中**均不存在**。

#### 5.3.1 任务目录与输入

宿主在任务开始时创建私有目录（实例化之前不执行任何包代码）：

```text
<job>/
├── request.json         # 宿主写入，UTF-8
├── input/               # 本次选定的只读输入快照（原始字节，保留编码）
│   ├── lldp_neighbors.csv
│   └── ...
├── output.topo.json     # 解析器写出的最终标准包（output_profile=standard）
├── output.draft.json    # 或 output_profile=draft 时写出的草案
├── stderr.log           # 宿主捕获的文本日志（≤ 1 MiB，超出截断并标注）
└── job.json             # 可选：宿主诊断/结果摘要（解析器不得写）
```

`input/` 的条目集是用户选定输入根下所有普通文件（目录递归；ZIP 按包内路径展开到临时目录；嵌套压缩包按普通字节交付）。路径规则、条目上限、ZIP 支持与 [Spec.md](../../../Spec.md) §3.1 一致。

**`request.json` 示例**

```json
{
  "protocol_version": "1.0",
  "job_id": "job-20270101-0001",
  "output_profile": "standard",
  "output_path": "output.topo.json",
  "network_hint": {"network_id": "warehouse-wlan-demo", "name": "仓储 WLAN 访问 WMS（假设案例）"},
  "entries": [
    {"index": 0, "path": "lldp_neighbors.csv", "size": 123, "sha256": "…"},
    {"index": 1, "path": "inventory.csv", "size": 456, "sha256": "…"}
  ],
  "limits": {"timeout_seconds": 120, "max_output_bytes": 268435456, "max_diagnostics": 1000},
  "ai": {"enabled": true, "skill_injected": true, "max_calls": 20, "max_input_bytes_per_call": 65536},
  "options": {}
}
```

- `entries[].index` 与 `path` 稳定；解析器不得读取 `input/` 之外的路径，不得写 `input/` 或包目录（包目录按需只读挂载/权限控制；原生进程的强制程度见 §5.3.7）。
- `output_path` 固定为 `output_path` 指定名（默认 `output.topo.json`；草案为 `output.draft.json`），必须使用临时文件 + 原子重命名写入；宿主在进程正常退出后才读取。
- `options` 为宿主传入的可选对象（例如 `strict`、`guess_missing`）；解析器忽略未知键，不得依赖未声明选项。

#### 5.3.2 进程启动与控制通道【拟议】

宿主直接 `exec` `entry.command`（不经 shell），工作目录 = 包根（`working_dir`），环境只含：系统最小环境 + 白名单 `permissions.env` + `EASYTOPO_JOB=<job绝对路径>` + `EASYTOPO_JOB_ID=<job_id>`。stdin/stdout/stderr 均为管道：

| 通道 | 方向 | 内容 | 约束 |
|---|---|---|---|
| stdin | 宿主 → 解析器 | JSON Lines 控制消息：`{"type":"cancel"}`、`{"type":"ai_response",...}` | 每行 ≤ 1 MiB；解析器必须在读取循环/等待中处理；忽略未知 `type` 仅限前向兼容字段 |
| stdout | 解析器 → 宿主 | JSON Lines 事件：`log`/`progress`/`diagnostic`/`ai_request` | **禁止输出非 JSON 文本**；每行 ≤ 1 MiB；总量 ≤ 64 MiB；超限/非法行 → `P_PROTOCOL` |
| stderr | 解析器 → 宿主 | 人读日志（可任意文本，UTF-8 优先） | 宿主捕获为 `stderr.log`，≤ 1 MiB，超出截断；仅调试展示，不参与解析 |

**事件类型**

```jsonl
{"type":"log","level":"info","message":"读取 2 行 LLDP 记录"}
{"type":"progress","done":2,"total":5,"permille":400}
{"type":"diagnostic","severity":"error","code":"P_UNMATCHED","message":"记录中的对端设备在清单中不存在","entry":"lldp_neighbors.csv","line":4,"pointer":"/links/0/target_port"}
{"type":"ai_request","id":"ai-1","purpose":"infer-wlan-forwarding-mode","input":"<有界摘录>","evidence_refs":["lldp_neighbors.csv:2-5"],"output_schema":"candidate_claims/v1"}
```

| 事件 | 字段 | 规则 |
|---|---|---|
| `log` | `level`（`debug/info/warn/error`）、`message`（≤ 1 KiB） | 只写 stderr 也可；`log` 供结构化查看 |
| `progress` | `done`、`total`（可省略）、`permille`（0–1000） | `permille` 单调不减；`1000` 表示解析器阶段结束；宿主合并到 ≤10 Hz |
| `diagnostic` | 与 §6.2 诊断记录同形，`code` 必须以 `P_` 起始 | 即使进程退出 0，`error` 也阻止提交；`entry` 为规范输入路径或输出路径 |
| `ai_request` | `id`（任务内唯一）、`purpose`、`input`、`evidence_refs[]`、`output_schema` | 仅当 `permissions.ai_proxy` 非 `none` 且宿主启用模型时允许；否则宿主回 `P_AI_DENIED`；详见 §7.3 |

#### 5.3.3 调用时序

```text
1 安装/发现：读 parser.json + 文件字节，校验清单/版本/摘要；不执行入口
2 匹配：宿主按 match_any 计算候选；用户选定包与版本；0/多候选按 §5.2.3
3 建任务：私有 job 目录；复制/展开输入快照；写 request.json
4 启动：exec entry.command；cwd=包根；设置最小环境 + EASYTOPO_JOB
5 交互：解析器读 request.json/input；stdout 事件；按需 ai_request；宿主回 ai_response 或 cancel
6 产出：解析器原子写 output_path；正常退出
7 宿主复核：退出码、输出大小、UTF-8/JSON 解析、output_version、结构/引用/语义校验、是否被取消/超时
8 提交：全部通过且无 error 才把标准包交差异预览/快照提交；否则丢弃暂存并展示诊断
9 清理：保留有界诊断与可选 job 快照（调试）；任务结束清理临时输入副本
```

**输出收尾规则**：退出码 0 但缺少输出文件 → `P_PROTOCOL`/`E_PROCESS`；退出码非 0 但写了输出文件 → 丢弃输出；输出带 BOM/非法 UTF-8/多根值 → `E_JSON`；`output_version` 与清单不一致 → `P_OUTPUT_VERSION`；`output_profile=draft` 先按 §4.3 展开再校验；任何 error 不提交。

#### 5.3.4 退出码

| 退出码 | 含义 | 宿主行为 |
|---|---|---|
| `0` | 成功，输出文件应存在且通过校验 | 校验通过后提交；校验失败按输出诊断处理 |
| `1` | 输入不匹配（不是本解析器能处理的格式/内容） | 不提交；可改选其他包；**不自动重试其他包** |
| `2` | 内容错误（输入格式错误、无法配对、必填缺失等） | 展示解析器 `P_*` 诊断；不提交；原图保持 |
| `3` | 用户取消（已响应 cancel） | 标记已取消；丢弃暂存；不显示为内部错误 |
| `4` | 内部/依赖失败（未捕获异常、缺依赖、编码崩溃等） | 展示 stderr 尾部与 `E_PROCESS`/`P_DEPENDENCY_MISSING`；不提交 |
| 其他/信号终止/trap | 非约定失败 | `E_PROCESS`（受保护运行器可区分 `E_TRAP`）；不提交 |
| 超时（宿主终止） | 超过 `timeout_seconds` | `E_TIMEOUT`；撤销提交资格；终止进程树 |

与 v1.0 `.etplugin` 对齐：`parse()` 返回 `0/1/2/3/4` 与上表同义（v1.0 还把它们映射为 `E_PLUGIN_DIAGNOSTIC`/`E_CANCEL`/`E_ABI`，§5.2.4）；Wasm 负返回值 `-1…-6` 与 `E_ABI` 见 [Spec.md](../../../Spec.md) §3.2。

#### 5.3.5 分批、取消与超时

- **一批 = 一个任务 = 一个输出包**：`request.entries` 可以含多个文件（最多 10,000 个条目，单文件 ≤ 512 MiB，合计 ≤ 2 GiB），但一次调用只产出一份标准包或草案。输入若包含多个独立网络，解析器应选一个 `network_id` 或在诊断中报 `P_MULTI_NETWORK`（退出 2），由宿主对每个网络分别建任务；宿主不解析多包输出。
- **解析器内部批处理**：逐条目处理并周期性发 `progress`；每处理一个条目或每读取 1 MiB 检查一次 `cancelled`（读取 stdin 的非阻塞检查或 `EASYTOPO_JOB/cancel` 标记；协议推荐 stdin `cancel` 事件 + 宿主写入 `<job>/cancel` 标记作为双保险）。
- **取消时序**：用户取消 → 宿主立即撤销本次提交资格 → 向 stdin 写 `{"type":"cancel"}` 并关闭输入管道 → 解析器应在条目/分块边界尽快以退出码 3 退出 → 宿主宽限 **500 ms** 后仍未退出则终止进程树（先 TERM 后 KILL，具体信号随平台） → 丢弃暂存与输出 → 原工程仍可操作。取消不显示为成功，不保留半成品。
- **超时**：默认 `120 s`（不超过宿主上限 600 s），覆盖启动、读取、AI 等待、写出全过程；到时与取消同样终止并报 `E_TIMEOUT`；输出无效/半截一律丢弃。
- **AI 等待**：`ai_request` 的等待计入任务墙钟与单次模型超时（§7.3）；模型不可用时按 §7.7 降级，不得无限等待。

#### 5.3.6 日志与进度

- stdout 事件严格 JSONL；任何调试文本写 stderr。不要把日志混进输出文件。
- `progress.permille` 单调递增，宿主按每秒最多 10 次合并刷新；`1000` 只表示解析器阶段结束，不代表宿主校验/布局完成；宿主可追加“校验中/准备首帧”阶段。
- 诊断记录总量上限 1,000 条详情（可配置到 10,000），超出只保留精确计数与 `error_summary`（§6.2）；事件行数/总量上限 100,000 行 / 64 MiB，超限 `P_PROTOCOL`/`E_LIMIT`。
- 日志中的密钥、口令、Token 必须由解析器自身避免输出；宿主对 `stderr.log` 与事件保留有界，并在调试面板提示可能含敏感数据（§7.8 脱敏规则）。

#### 5.3.7 资源边界与依赖

| 边界 | 默认上限 | 说明 |
|---|---|---|
| 包安装 | ZIP/目录 32 MiB；清单 64 KiB；`skill/SKILL.md` 64 KiB | 超限拒绝安装 |
| 输入快照 | ≤ 10,000 文件；路径 ≤ 1,024 字节；单文件 ≤ 512 MiB；合计 ≤ 2 GiB；压缩输入 ≤ 2 GiB | 与 [Spec.md](../../../Spec.md) §3.3 对齐 |
| 输出 | ≤ 256 MiB（可由清单收紧，不能放宽） | 超限 `E_LIMIT`/`P_OUTPUT_TOO_LARGE` |
| 事件/诊断 | 事件 ≤ 64 MiB 或 100,000 行；诊断详情 ≤ 1,000 条 | 详情截断保留精确计数 |
| 内存 | 进程树 ≤ 1 GiB（清单可收紧到 64–4096 MiB；宿主上限优先） | 原生进程的强制依赖平台能力（`待验证`）；v1.0 `.etplugin` 由 Store 限额与子进程预算强约束（§5.2.4） |
| CPU 时间/墙钟 | 墙钟 120 s（默认，可配置到 600 s） | 墙钟超时终止；不承诺跨平台 CPU 配额 |
| 模型代理 | 每任务默认 ≤ 20 次调用，单次输入 ≤ 64 KiB 文本，单次超时 30 s | 超出报 `P_AI_DENIED`/`P_AI_UNAVAILABLE` |

**依赖与可移植性**：宿主不安装、不下载依赖，也不允许入口运行期联网；入口必须在目标系统已具备的运行时/动态库下工作。清单的 `runtime` 仅用于安装前提示与缺失时诊断。跨平台差异（路径分隔符、大小写敏感、可执行位、`python3` 名称）由包作者负责；建议提供明确启动命令与最小版本检查。

**资源强制程度必须诚实声明**：v1.0 `.etplugin`（Core Wasm）由 wasmi 0.46 的模块校验、Store 限额、fuel、宿主调用限额与子进程 1 GiB 预算实现强隔离（无 WASI、无网络、无文件系统导入，提交 `4da4221` 的 [Spec.md](../../../Spec.md) §3.2，§5.2.4；提交 `8dadbd7` 的 §3.2 仍写 Wasmtime，见 §9.1）；任意语言的原生进程（本节只是未来选项）**无法仅靠清单获得强沙箱**——宿主可做工作目录、环境、输入快照、输出大小、超时、取消与进程树终止约束，文件系统/网络隔离取决于操作系统沙箱能力，当前【待验证】。若将来立项原生包，安装前必须向用户展示入口命令、权限与来源摘要，并要求显式信任确认。

> **不要把本节当现有接口**：v1.0 运行的内部任务目录是 `request.json` / `output.json` / `result.json`（§5.2.4），由宿主与 `plugin-runner` 使用，不是插件作者接口；本节的 `EASYTOPO_JOB`、stdin/stdout JSONL、`parser.json`、`permissions`、`skill`、`ai_proxy` 在任何分支都**尚未实现**，也不得写进 v1.0 `.etplugin`（清单未知字段即 `E_MANIFEST`）。

### 5.4 接入路径对比与可移植性

| 维度 | 路径 A：外部程序直出标准包 | 路径 B：`.etplugin` v1.0（提交 `4da4221` 已实现） | 未来选项：进程型解析器（拟议，§5.3） |
|---|---|---|---|
| 今天可用性 | 【已实现】标准包直导 | 【已实现】提交 `4da4221`（提交 `8dadbd7` 尚无） | 仅设计草案，未实现、未定型，须走 §5.8 |
| 语言/入口 | 任意语言写 `.topo.json` | 编译到 wasm32 的 Core Wasm 模块（Rust `cdylib` 示例） | 任意语言可执行进程（尚未定型） |
| 安装与发现 | 无安装；打开文件 | `.etplugin` ZIP 安装/登记、多版本激活/回滚/禁用 | 无（未来需独立协议与评审） |
| 匹配 | 用户选文件 | 清单 `match_any` 基本名匹配；多候选由用户选，不静默切换 | 草案中的 `match_any`（未实现） |
| 进度/取消/超时 | 程序自己决定；宿主只做校验 | 宿主 ABI：`progress`/`cancelled`/fuel/墙钟/取消宽限 | 草案中的 JSONL/控制通道（未实现） |
| 隔离与权限 | 无代码在宿主内执行 | 无 WASI/网络/文件系统导入，仅 7 个宿主函数；子进程 1 GiB 预算；无 OS 文件沙箱 | 原生进程，隔离弱，需独立权限设计 |
| 模型/SKILL | 无宿主代理；程序自行处理 | v1.0 **不支持** 插件声明 SKILL 或调用宿主模型代理 | 草案中的 `ai_proxy`/SKILL（未实现） |
| 多文件/目录/ZIP | 程序自己读 | 宿主统一输入快照（文件/目录/ZIP） | 草案中的 job 目录（未实现） |
| 可移植性 | 最高：任意语言写文件 | 需 wasm32 工具链；包与 ABI 跨平台，宿主引擎可替换 | 需目标运行时可执行；跨平台差异由进程自担 |
| 失败恢复 | 程序自行原子写；宿主校验失败保留旧图 | 宿主丢弃暂存；输出再过 `topo-core`；旧图保留 | 草案目标，未实现 |
| 推荐场景 | 简单转换、已有脚本、离线批处理、需要宿主外模型 | 需要宿主安装/匹配/隔离/进度/多版本管理的确定性解析 | 需要任意语言 + 宿主管理/AI 的后续能力，待立项 |

**不强绑示例语言**：外部路径可用任意语言写标准包（文首 Python 仅为最小演示）；`.etplugin` 路径要求可编译为 Core Wasm 的实现（提交 `4da4221` 的示例为 Rust `no_std` `cdylib`），其他能产出合规 wasm32 模块的语言同样适用，但必须通过 `validate_wasm_module` 与打包器检查。不要假设用户已安装 Python 或 Rust；分发时说明所需构建工具与目标。

### 5.5 用户交互设计

#### 5.5.1 开发与交付链路

| 阶段 | 用户动作 | 宿主/工具反馈 | 状态 |
|---|---|---|---|
| 自测 | 外部程序：§1 脚本或自己的断言；插件：`scripts/build-sample-plugin.sh` 后用 `cargo test -p plugin-runner --test sample_e2e --locked --offline`；或拟议 `easytopo parser test --fixtures <dir>` | 插件测试跑真实子进程并比较黄金快照；外部脚本输出校验结果 | 插件/脚本【已实现】；CLI【拟议】 |
| 校验包 | 打开 `.topo.json` 或 `easytopo package check <path> [--json] [--strict]`（D0 可用；从仓库源码见 §5.6.2）；插件输出由宿主自动校验 | 诊断列表按严重级、文件、行列/JSON Pointer、错误码；无错显示计数；`--json` 输出通道与退出码见 §5.6.2 | 桌面/插件校验【已实现】；`package check` CLI【D0 可用】；其余 CLI【拟议】 |
| 预览 | 打开包或插件运行完成后进入工作台 | 网元/端口/链路/组计数、图层分布、孤立点、诊断；可取消 | 桌面直读/插件运行【已实现】；更新差异预览【已有设计】 |
| 追溯原文 | 选中链路/端口或诊断跳转到证据 | 显示来源文件、行号、原始记录、方向侧、候选/已证实 | 【拟议】（插件输出可带诊断 entry/line，但证据跳转 UI 未实现） |
| 调试 | 失败时查看诊断与阶段；插件任务目录为临时目录，运行结束清理；无 `--keep-job` | 展示错误码、诊断、最后一条信息；内部 `plugin-runner --job-dir` 仅用于运行器调试 | 诊断展示【已实现】；保留 job/CLI【拟议】 |
| 回归 | 插件：`sample_e2e` / `topo-plugin` 测试 / `desktop --test plugin_flow`；外部：§1 断言 | 差异按 `(kind,id)` 排序；忽略数组顺序 | 提交 `4da4221` 的插件测试【已实现】；通用 CLI【拟议】 |
| 分发 | 插件：`etplugin-pack` 生成 `.etplugin`（确定性 ZIP）；外部：直接分发程序/包 | 展示 id、版本、摘要、来源路径、匹配条件 | `.etplugin`【已实现】；目录型进程包【拟议】 |
| 升级 | 插件管理安装新版本；更高版本自动激活 | 同 id+version 同摘要复用；不同摘要拒绝；旧版保留 | 提交 `4da4221`【已实现】 |
| 回滚/停用 | 插件管理 `activate`/`rollback`/`disable`/`enable` | 运行中任务锁定旧版本；后续任务用新激活版；禁用不删除数据 | 提交 `4da4221`【已实现】 |

#### 5.5.2 状态、空态与冲突

| 状态 | 何时出现 | 界面/提示 | 允许动作 |
|---|---|---|---|
| 空态-无包 | 首次启动/无工程 | 导入页 + 最近工程；示例/文档入口 | 打开包、导入采集包、安装本地包 |
| 空态-零网元 | 合法空包（`nodes:[]`） | 显示 0 网元空态，不报错 | 重新导入；更新需确认删除数量 |
| 空态-零候选 | 采集包无解析器匹配 | 提示没有匹配的已启用插件（Spec.md 设计要求还列出缺少的文件名） | 启用/安装插件、手选已启用且兼容的插件、返回 |
| 多候选择一 | 两个以上包匹配 | 按 `id` 排序展示 id/版本/匹配文件/来源；单候选预选但需确认 | 选择并开始；取消；查看详情 |
| 同 id 内容冲突 | 同 `id`+`version` 但摘要不同 | 拒绝覆盖并显示摘要差异 | 改版本号或删除旧包后重装 |
| 运行中 | 解析器执行 | 当前阶段、已处理条目/字节、进度、取消按钮；禁用“开始下一个导入” | 取消；查看日志 |
| 已取消 | 用户取消 | 显示“已取消”，丢弃暂存，原图保持 | 重新开始；改选包 |
| 超时/崩溃 | 120 s 或进程失败 | 阶段 + `E_TIMEOUT`/`E_PROCESS` + 最后一条诊断/stderr 尾部 | 增加预算（若允许）、改选包、重试 |
| 校验失败 | 输出不合法/内容错误 | 诊断抽屉：code、pointer、entry、file:line；定位到字段/记录；原图仍可操作 | 修复源文件/解析器后重试；改选包；返回 |
| 结构冲突-更新 | 同 `network_id` 更新 | 差异预览：新增/删除/修改/冲突；待确认项 | 逐项解决后一次应用；取消；撤销 |
| 只读/版本较新 | 工程被占用/版本高于支持 | 只读提示、版本号 | 另存新文件；退出只读 |
| 大图性能 | D50 等大规模 | 状态栏显示简化项、可见/真实数量、取消可用、进度不卡死 | 取消；继续操作；降低细节（宿主策略） |
| 证据缺口 | 扩展 `missing_evidence` 或单侧证据 | 检查器“采集未提供…/单侧证据/候选关系”徽标，不显示为已证实 | 查看缺口；补充采集后重导 |

#### 5.5.3 性能问题的用户原则

1. **先反馈再计算**：解析开始立即显示阶段；无总量时显示已读字节；进度更新合并到 ≤10 Hz。
2. **随时可取消**：取消先撤销提交资格，再终止；500 ms 宽限；界面在 100 ms 级给出“正在取消”反馈（具体时延【待验证】）。
3. **不静默降级**：包过大/超时/内存不足必须明确失败并保留旧图；预览简化要显示“简化项/真实数量”，不能把聚合后的边当原始边。
4. **错误可读**：列表先展示首条错误摘要与总数，详情最多 1,000 条；点击定位；长列表虚拟化。
5. **大图不阻塞**：宿主在后台准备候选首帧与索引，校验/布局可取消；旧工程在新快照提交前保持可操作（[Spec.md](../../../Spec.md) §4.2）。

### 5.6 命令与工具契约

#### 5.6.1 现有可运行命令（提交 4da4221）

> 下表所有路径、命令与文档（`README.md`、`docs/解析插件指南.md`）只在提交 `4da4221` 存在；提交 `8dadbd7` 只有 `cargo run --locked -p desktop [-- --file <path>]` 与 `topo-core` 测试。`--offline` 依赖本机 Cargo 缓存完整后才可用。

| 命令 | 作用 | 说明/依据（提交 `4da4221`） |
|---|---|---|
| `scripts/build-sample-plugin.sh`（Windows `.ps1`） | 构建示例插件并打包到 `samples/plugins/campus-dual-table.etplugin` | 需 `wasm32-unknown-unknown` 目标；内部调用 `etplugin-pack` |
| `cargo run --locked -p topo-plugin --bin etplugin-pack -- --manifest <manifest.json> --wasm <parser.wasm> --output <plugin.etplugin>` | 校验清单/Wasm 并生成确定性 `.etplugin` | `crates/topo-plugin/src/bin/etplugin-pack.rs`、`packager.rs`、`docs/解析插件指南.md §1.2` |
| `cargo build --locked -p plugin-runner` | 构建插件运行器（与桌面程序同目录） | 从源码运行桌面插件解析前需要（`README.md`） |
| `cargo build --locked --release -p desktop -p plugin-runner` | 发布构建桌面与运行器 | `README.md` |
| `cargo run --locked -p desktop [-- --file <path>]` | 启动桌面；`--file` 直开标准包；无参数显示离线首页 | `apps/desktop/src/cli.rs`；提交 `8dadbd7` 与 `4da4221` 都有 |
| `plugin-runner --help` / `plugin-runner --job-dir <DIR>` | 内部运行器帮助 / 执行已验证的私有任务目录 | `apps/plugin-runner/src/main.rs`；**不是用户安装或日常解析入口** |
| `cargo test -p plugin-runner --test sample_e2e --locked --offline` | 真实子进程执行示例插件，覆盖双表/dump/BOM/超时/trap/取消/诊断 | `apps/plugin-runner/tests/sample_e2e.rs` |
| `cargo test -p topo-plugin --all-targets --locked --offline` | 清单、ZIP、ABI、宿主函数、输入快照、登记、打包器测试 | `crates/topo-plugin/tests/{manifest_bundle,input_registry,wasm_runner}.rs` |
| `cargo test -p desktop --test plugin_flow --locked --offline` | 安装示例插件、匹配、运行并进入严格校验/布局管线 | `apps/desktop/tests/plugin_flow.rs` |
| `cargo clippy -p topo-plugin -p plugin-runner --all-targets --locked --offline -- -D warnings` | 插件与运行器静态检查 | `docs/解析插件指南.md §7` |

> 提交 `4da4221` 的桌面插件操作通过 **UI** 完成（首页“插件管理”/工作台顶栏“解析插件与采集导入”：安装本地或随包 `.etplugin`、启用/禁用/切换/回退、导入采集文件/目录/ZIP、候选确认、进度/取消/诊断），**没有**独立的 `easytopo` 可执行文件。上面的 `plugin-runner --job-dir` 是内部任务协议，不是 `.etplugin` 的安装步骤。

#### 5.6.2 CLI 契约（D0 仅 `package check` 可用，其余拟议）

> **状态声明**：提交 `4da4221` 与提交 `8dadbd7` 都没有独立 `easytopo` 可执行文件；本节除 D0 增量已实现的 `easytopo package check`（D0 可用，§8.2 D0.1）外，其余 `easytopo ...` 命令均为【拟议】。列出它们是为了让未来宿主/第三方 CLI 共享语法与退出码；未实现命令不得对外宣称。`parser install` 的未来对象只应是 `.etplugin`；进程型适配器（§5.3）不在 v1.0 范围内。

**通用规则**

- 命令名与子命令固定小写；参数使用 `--long`；`--strict`、`--json`、`--enable` 是**无值布尔旗标**（不接受 `--strict=true`）；未知参数、多余位置参数或缺少必需参数属用法错误：写用法说明到 stderr，退出 `2`。
- 路径参数为本地文件系统路径；不联网、不自动安装依赖、不修改输入标准包（除显式输出路径）。
- **`--json` 输出通道**：带 `--json` 时，命令的全部结构化输出是写到 **stdout** 的**一份** UTF-8 JSON 文档（单根值、末尾一个 LF），诊断字段同 §6.2；stderr 不写结构化内容。不带 `--json` 时按各命令约定输出人读文本或 JSON Lines。
- **输入与 I/O 的非零状态**：读取输入失败（不存在、无权限、是目录等）不进入内容校验，使用 §6.3.1 的 `E_IO`（无 `pointer`，`entry: stage=file-read,path=<路径>`）；`--json` 时仍向 stdout 输出一份 `ok:false` 文档并含该诊断，退出 **2**（与“包内容不通过”的退出 1 区分）。`parser run` 写输出文件失败属运行时失败（退出 4，`E_IO`，`entry: stage=file-write,path=<路径>`，拟议扩展）。
- 命令名固定为 `easytopo package trace` 与 `easytopo parser test --fixtures`（不使用其他别名；`trace` 属 `package`，`test` 属 `parser`）。
- **D0 可用校验入口**：`easytopo package check <path> [--json] [--strict]` 已在 D0 工作区实现；从仓库根可直接运行 `cargo run --locked --offline -p easytopo -- package check samples/open-parser/lldp/expected/campus-lldp.topo.json --json`（在仓库根执行；`--offline` 依赖本机 Cargo 依赖缓存完整，缓存不完整时先准备缓存再在离线环境重跑）。用法、期望与样例见 [samples/open-parser/lldp/README.md](../../../samples/open-parser/lldp/README.md)。

| 命令 | 作用 | 关键参数 | 成功输出 | 失败 |
|---|---|---|---|---|
| `easytopo package check <path>`（D0 可用） | 校验标准包（结构/引用/语义/限额） | `--json`、`--strict`（见下） | 退出 0；`--json` 输出 `{ok, summary, diagnostics}`（§5.6.2 下文） | 退出 1（内容不通过，含 `E_VERSION`）；退出 2（用法/`E_IO`） |
| `easytopo package preview <file>` | 无头预览摘要（计数、层分布、孤立点、诊断） | `--json`、`--network <id>` | 退出 0；摘要 JSON | 退出 1（内容不通过）；退出 2（用法/`E_IO`） |
| `easytopo package diff <old> <new>` | 按 `(kind,id)` 比较两份标准包 | `--json` | 退出 0；新增/删除/修改/冲突计数 | 任一包无效退出 1；用法/`E_IO` 退出 2 |
| `easytopo package trace <file> --pointer <p>` 或 `--id <entity-id>` | 取某指针或实体 ID 的证据来源（含根级候选声明） | `--json` | 退出 0；来源条目与候选声明 | 无证据退出 0 且 `sources:[]`；无效指针/参数退出 2；`E_IO` 退出 2 |
| `easytopo parser install <plugin.etplugin>` | 校验并登记 `.etplugin`（可多版本） | `--enable`、`--json` | 退出 0；显示 id/version/摘要 | 退出 2（清单/ZIP/ABI/输入格式错误、参数错误）；退出 1（同 `id`+`version` 但内容摘要不同，拒绝覆盖） |
| `easytopo parser run --plugin <id[@version]> --input <path> --output <file>` | 以宿主 `.etplugin` 协议执行插件，输出经校验的标准包 | `--json` | 退出 0；输出文件经校验 | 见下方九码映射表（1/2/3/4） |
| `easytopo parser list` | 列出已安装版本与激活状态 | `--json` | 退出 0 | 用法错误退出 2 |
| `easytopo parser activate <id@version>` | 切换激活版本 | `--json` | 退出 0 | 退出 2（不存在/不兼容） |
| `easytopo parser rollback <id>` | 切回上一个保留版本 | `--json` | 退出 0 | 退出 2（无可回滚版本） |
| `easytopo parser test --fixtures <dir>` | 跑示例/夹具并比对黄金包（`--plugin <id[@version]>` 可限定插件） | `--fixtures`（必需）、`--plugin`、`--json` | 退出 0；每条 PASS/FAIL 与诊断 | 退出 1（测试失败）；退出 2（用法/`E_IO`） |

**`easytopo package check` 的 `--json` 输出、统计与截断**

| 退出码 | 条件 |
|---|---|
| `0` | `error_count == 0`（未带 `--strict` 时允许只含 warning：`ok:true`） |
| `1` | 内容不通过：`error_count > 0`（`E_VERSION`、`E_JSON`、`E_SCHEMA`、`E_REF`、`E_LIMIT` 等），或带 `--strict` 且 `warning_count > 0`（`ok:false`） |
| `2` | 用法/参数错误，或输入无法读取（`E_IO`）；不做内容校验 |

- **默认（不带 `--json`）**：每条诊断一行 JSON 写 **stdout**（§6.2 字段、与 §1.6.3 同形，按输入顺序、最多 1,000 条详情）；摘要 `errors=<n> warnings=<m>` 写 **stderr**（与 §1.5/§1.6.3 的参考脚本一致）。
- **`--json`**：stdout 只输出一个文档 `{"ok": …, "summary": {…}, "diagnostics": […]}`，字段与 `topo-core` 的 `Diagnostics` 一致：
  - `summary`：`total_count`、`omitted_count`、`error_count`、`warning_count`、`info_count`、`counts_by_code`（按码精确计数，覆盖全部诊断）、`error_summary`（有 error 时为 `<n> error(s); first <code> at <pointer 或 entry>: <message>`，否则 `null`）。
  - `diagnostics`：**最多前 1,000 条**详情（`DETAIL_RECORD_LIMIT = 1_000`，§6.2），按输入顺序；`omitted_count = total_count - len(diagnostics)`。
  - **截断不损失计数**：`total_count`、各 `*_count`、`counts_by_code` 对全部诊断精确；`error_summary` 独立保留首条 error（即使其详情已被截断）。
  - `ok`：`error_count == 0`，且未带 `--strict` 或 `warning_count == 0`。
  - 最小有效示例（§1.4 包、无诊断）：

    ```json
    {"ok": true, "summary": {"total_count": 0, "omitted_count": 0, "error_count": 0, "warning_count": 0, "info_count": 0, "counts_by_code": {}, "error_summary": null}, "diagnostics": []}
    ```

- **`--strict`**：无值布尔旗标；只改变 `ok` 与退出码——任何 `warning` 视为不通过（退出 1）。它**不**新增、删除或升级任何诊断，不改变 §3 的校验语义，也不改变 v1.0 宿主对包的接受规则（只含 warning 的包仍可打开，§3.1 原则 4）。
- 版本错误 `E_VERSION` 属内容不通过（退出 1）；输入读取失败才是退出 2。

**`easytopo parser run`：运行器顶层错误到退出码**

`parser run` 复用 §5.2.4 的 v1.0 运行器（提交 `4da4221` 的 `crates/topo-plugin/src/runner.rs`）。`error.rs::ErrorCode` 的九个顶层码映射到命令行退出码如下：

| 运行器顶层码 | 触发（提交 `4da4221` 事实） | `parser run` 退出码 |
|---|---|---|
| `E_MANIFEST` | 清单/ZIP/版本/摘要非法；`--plugin <id[@version]>` 未安装或未激活 | `2` |
| `E_INPUT` | 输入快照无法规范化（绝对路径、盘符、反斜线、链接、特殊文件、超限等） | `2` |
| `E_ABI` | 模块违反 ABI、`parse()` 未知返回码、返回 0 但无输出、诊断格式/`P_` 码非法；或输出未通过标准包校验且底层无 `E_CANCEL`/`E_LIMIT`（见下） | `1` |
| `E_TRAP` | Wasm trap（非 `OutOfFuel`） | `4` |
| `E_TIMEOUT` | 超过墙钟（默认 120 s）或运行器进程以状态码 124 退出 | `4` |
| `E_PROCESS` | 运行器子进程异常、缺 `result.json`、无法定位/解析运行器等 | `4` |
| `E_LIMIT` | fuel 耗尽（`OutOfFuel`）、宿主调用/读取/输出/诊断/内存超限，或输出包校验底层含 `E_LIMIT` | `4` |
| `E_CANCEL` | 用户取消、取消宽限后终止、`parse()` 返回 3，或输出包校验期间取消（底层 `E_CANCEL`） | `4` |
| `E_PLUGIN_DIAGNOSTIC` | `parse()` 返回 1/2/4，或插件发出 `error` 诊断、返回 0 但带 error 诊断 | `3`（`parse()` 返回 1，不匹配）／`1`（返回 2 内容错误或 error 诊断）／`4`（返回 4，内部失败） |

`E_PLUGIN_DIAGNOSTIC` 的三分依赖运行器消息文本（`PluginError` 未单独保留 `parse()` 返回码）：`plugin reported that the input does not match` → `3`；`plugin reported an internal failure` → `4`；`plugin reported a content error` 或 `plugin emitted an error diagnostic while returning success` → `1`。若未来协议把该状态结构化暴露，仍按同一映射。

**标准输出校验失败的顶层码与底层 `E_*` 明细**（`runner.rs::validate_standard_output_with_limits`，提交 `4da4221`）：

1. 插件输出（`emit` 拼接结果）交由 `topo_core::validate_bytes` 复验（`parse()` 返回 0、无 error 诊断且输出非空时才进入这一步）。
2. 失败时按 `standard_diagnostics.counts_by_code` 选顶层码，**优先级固定**：`counts_by_code["E_CANCEL"] > 0` → 顶层 `E_CANCEL`；否则 `counts_by_code["E_LIMIT"] > 0` → 顶层 `E_LIMIT`；否则 → 顶层 `E_ABI`。
3. `PluginError.message` 为 `plugin output failed standard information-package validation: <error_summary>`，其中 `<error_summary>` 是 `Diagnostics` 的 `Display`：`<n> error(s); first <code> at <pointer 或 entry>: <message>`（§6.2）。例如 `plugin output failed standard information-package validation: 1 error(s); first E_REF at /links/0/target_port: link "lldp-556ab3c7ff21893d" references missing target_port port "CORE-01:GE9_9_9"`。
4. **底层 `E_*` 明细的保存范围**：`PluginError.diagnostics` 只携带插件自己的 `PluginDiagnostic`，**不保留**标准包的逐条诊断记录；底层 `E_*` 只以 `error_summary` 字符串形式进入 `message`（首条 error 的码、`pointer` 或 `entry`、消息，加错误总数）。需要逐条记录（`pointer`/`entry`/`line`/`column`）时，只能对同一份输出字节再调 `topo-core::validate_bytes`（运行器的失败返回不附带输出字节）；因此 `parser run` 失败时能呈现的定位信息以该汇总为限。
5. 对应退出码：顶层 `E_CANCEL`/`E_LIMIT` → `4`；顶层 `E_ABI` → `1`。

**工具退出码**

| 码 | 含义 |
|---|---|
| `0` | 命令成功（校验通过 / 测试通过 / 已安装或复用） |
| `1` | 被检查对象不通过：诊断 error、`--strict` 下的 warning、测试失败、输出标准包校验失败、安装内容冲突 |
| `2` | 用法错误、清单/格式/ABI 错误、参数非法、对象不存在、输入或输出参数非法、输入 `E_IO` |
| `3` | 输入不匹配（`parser run`；`parse()` 返回 1） |
| `4` | 运行时失败：trap、超时、进程、限额、取消、内部失败（`parser run`） |

### 5.7 开发、分发、升级与回滚流程

1. **选路径**：只产确定性标准包、任意语言 → 外部程序直出（§5.1 与 §1 的 LLDP 示例）；需要宿主安装/匹配/隔离/多版本 → `.etplugin` v1.0（§5.2，提交 `4da4221` 已实现）。这两条是今天可用的全部接入方式；“进程型解析器”（§5.3）只是未来选项。
2. **开发插件**：实现 `et_v1` 所需导入与 `memory`/`parse` 导出；只通过宿主函数读输入、写输出；分块 `emit`；用 `P_` 诊断定位错误；参考提交 `4da4221` 的 `plugins/examples/campus-dual-table/src/lib.rs`（`no_std` 示例）与 `docs/解析插件指南.md §8` 检查清单。
3. **构建**：`RUSTFLAGS="-C link-arg=--max-memory=268435456" cargo build --manifest-path plugins/examples/campus-dual-table/Cargo.toml --target wasm32-unknown-unknown --release --locked`（或 `scripts/build-sample-plugin.sh`；首次需 `rustup target add wasm32-unknown-unknown`）。
4. **打包**：`etplugin-pack --manifest ... --wasm ... --output ...`；核对清单 8 个字段、确定性 ZIP、ABI/导出/内存上限；示例产物 `samples/plugins/campus-dual-table.etplugin`。
5. **自测/回归**：夹具同时覆盖双表与 dump（及 BOM、缺列、同名、跨块 UTF-8、取消、超限等反例）；输出用 `topo-core::validate_bytes` 校验并与 `expected.topo.json` 比较；运行 `cargo test -p plugin-runner --test sample_e2e --locked --offline`、`cargo test -p topo-plugin --all-targets --locked --offline`、`cargo test -p desktop --test plugin_flow --locked --offline`。
6. **分发**：分发 `.etplugin`（32 MiB 内、恰好两个根文件、摘要可核对）；发布包需随附 `plugin-runner` 或保证其与桌面程序同目录/通过 `EASYTOPO_PLUGIN_RUNNER` 配置（`RunnerConfig::executable` 优先）。
7. **升级/回滚/停用**：改 `version` 重新打包安装；更高版本自动激活，`activate`/`rollback` 切换，`disable`/`enable` 控制后续匹配；运行中任务锁定启动时版本。同 `id`+`version` 不同内容拒绝覆盖。
8. **兼容**：`manifest_version`/`abi_version`/`output_version` 任一不匹配均在安装/加载/运行前拒绝（`E_MANIFEST`）；协议升级必须新版本协商（§5.8），不能向 v1.0 清单私增字段（未知字段即 `E_MANIFEST`）。证据/业务/容量扩展只能作为标准包 `extensions`（§3.11、§3.14、§8），不改变 `.etplugin` 清单或 ABI。

### 5.8 能力扩展与版本协商路径（拟议）

v1.0 插件协议是**封闭的精确匹配**协议：`manifest_version`、`abi_version`、`output_version` 都只接受 `"1.0"`，清单只接受 8 个字段，模块只能导入 `et_v1` 的 7 个函数并只导出 `memory` 与 `parse`（§5.2）。因此任何超出上述能力的需求都不能“顺手加一个字段就生效”。协商路径如下：

| 需求类别 | 走哪条路 | 不允许的做法 |
|---|---|---|
| 新的包内事实或业务语义（证据、容量、WLAN、别名等） | 标准包 `extensions.<反向域名>` 命名空间（§3.11、§3.12、§3.14）或经评审的可选标准字段 | 改 `.etplugin` 清单、ABI 或标准字段含义 |
| 新的解析器能力（例如请求宿主模型代理、声明 SKILL、声明权限、输出最小图草案） | 立项新的协议版本：新 `abi_version` + 新导入命名空间（Wasm 侧），或新的清单版本文档/独立清单文件名（进程侧）；旧 v1.0 模块与清单保持可运行 | 在 v1.0 清单偷加 `skill`/`permissions`/`ai_proxy`/`entry` 等字段（`E_MANIFEST`），或让宿主猜测未知版本 |
| 任意语言进程型解析器（§5.3） | 作为独立设计选项评审，采用独立的协议/清单命名，与 `.etplugin` 互斥安装、互不冒充 | 把 `parser.json`/JSONL 控制通道写成 `.etplugin` 安装步骤或新默认执行方式 |

**协商规则（拟议）**

1. **精确匹配、显式拒绝**：v1.0 宿主遇到不认识的清单/ABI/输出/草案版本必须报错拒绝（`E_MANIFEST` / `E_ABI` / `E_VERSION`），不得降级猜测；新宿主可同时实现 v1.0 与更高版本，并行登记但同一 `id` 只激活一个版本。
2. **能力显式声明且默认关闭**：任何新增能力（模型、外部进程、额外权限）必须由插件在新协议里声明、由宿主与用户分别授权；未授权时回退到纯代码路径或明确失败（§7.7）。v1.0 插件的“能力”就是七个宿主函数，没有例外。
3. **版本只升不改**：已发布的 v1.0 语义（清单字段、ABI 签名、错误码、限额默认值）不得在原版本内变更；兼容新增（如标准包可选字段）遵循 §3.12。
4. **变更清单**：任何新协议版本必须同步更新 [Spec.md](../../../Spec.md) §3、本册、提交 `4da4221` 的 `docs/解析插件指南.md`（或后续新路径）、`contracts/`、正负夹具与测试；缺任一项不得发布。
5. **评审门槛**：涉及模型调用须先通过数据外发/脱敏/审计评审（§7.6、§7.8）；涉及进程执行须先完成跨平台隔离与内存监护实测（§5.3.7、§11.2）；未立项前本册只保留设计草案，不提供安装入口。

---

## 6. 校验、诊断与错误码

### 6.1 四层校验管线

| 层 | 名称 | 检查内容 | 失败码 | 是否阻断 |
|---|---|---|---|---|
| 1 | 解码 | 字节上限、BOM、UTF-8、单根值、重复对象键、非法/非有限数字、嵌套深度 | `E_LIMIT`、`E_JSON`、`E_DUP` | 是 |
| 2 | 版本 | `schema_version` 精确 `"1.0"`；`.etplugin` 的 `manifest_version`/`abi_version`/`output_version` 精确 `"1.0"`（安装、加载、运行前均检查） | `E_VERSION`、`E_MANIFEST` | 是（版本错误优先返回） |
| 3 | 结构（Schema） | 根/实体必填、类型、枚举、ID/名称语法、坐标、扩展命名空间与对象值、未知标准字段 | `E_SCHEMA` | 是 |
| 4 | 引用/语义/限额 | ID 唯一、端口归属、组森林无环与深度、链路端点存在、层成员、支撑层方向、自连、实体总数、孤立/回环/重合告警 | `E_DUP`、`E_REF`、`E_GROUP`、`E_LAYER`、`E_ENDPOINT`、`E_LIMIT`、`W_*` | error 阻断；warning 可提交 |
| 运行时（v1.0 `.etplugin`，提交 `4da4221` 已实现） | 插件包、输入、ABI 与资源 | 清单与 ZIP 校验、输入路径规范化、模块 ABI 校验、七项宿主函数、燃料/墙钟/内存/调用/读取/输出/诊断限额、取消、trap、`parse()` 返回码、输出再过 §3 校验 | `E_MANIFEST`、`E_INPUT`、`E_ABI`、`E_TRAP`、`E_TIMEOUT`、`E_PROCESS`、`E_LIMIT`、`E_CANCEL`、`E_PLUGIN_DIAGNOSTIC`（输出包本身仍用 `E_*`） | 是，丢弃暂存 |
| 运行时（后续选项，拟议） | 进程型协议、AI/SKILL | 见 §5.3、§7 | 通用 `P_*`（除示例插件已用的 `P_INVALID`/`P_UNMATCHED`） | 是，丢弃暂存 |

**收集策略**：解码/版本错误通常单条返回；结构/语义错误尽量收集（按输入顺序），最多保留 1,000 条详情并维护每码精确计数与 `error_summary`；任一 error 不进入提交。警告不阻止提交。取消在阶段边界与循环中轮询，返回 `E_CANCEL`（或进程退出 3）。

### 6.2 诊断记录模型

下面是 `topo-core` 对 §1.6.3 悬空端点包输出的 `E_REF` 记录（字段顺序即 `Diagnostic` 结构体顺序，`None` 字段省略）：

```json
{
  "severity": "error",
  "code": "E_REF",
  "message": "link \"lldp-556ab3c7ff21893d\" references missing target_port port \"CORE-01:GE9_9_9\"",
  "pointer": "/links/0/target_port",
  "entry": "CORE-01:GE9_9_9",
  "line": 38,
  "column": 22,
  "entity_id": "lldp-556ab3c7ff21893d"
}
```

`line`/`column` 来自 `topo-core` 解析器 span：第 38 行 `      "target_port": "CORE-01:GE9_9_9",` 的字符串值开引号位于第 22 列。同一输入在参考校验器 `verify_package.py` 中是单行 JSON（单引号 `message`，无 `line`/`column`）：

```json
{"severity": "error", "code": "E_REF", "message": "link 'lldp-556ab3c7ff21893d' references missing target_port port 'CORE-01:GE9_9_9'", "pointer": "/links/0/target_port", "entry": "CORE-01:GE9_9_9", "entity_id": "lldp-556ab3c7ff21893d"}
```

| 字段 | 必填 | 类型 | 规则 |
|---|---|---|---|
| `severity` | 是 | string | `info`/`warning`/`error` |
| `code` | 是 | string | 稳定错误码（§6.3）；标准包 `E_*`/`W_*`；插件诊断 `P_*`（v1.0 ABI 限定 `P_[A-Z0-9_]+`，最长 128 字节） |
| `message` | 是 | string | 人读说明；应包含对象 ID 与修复方向；避免泄露敏感值 |
| `pointer` | 否 | string | RFC 6901 JSON Pointer；根为 `""`；数组从 0 开始；指向出错的字段/元素/实体 |
| `entry` | 否 | string | 辅助定位：缺失的 ID、首现位置、来源路径、或解析器诊断的输入路径（按码定义）；各码取值以 §6.3.1 的 `topo-core` 为准，参考脚本差异见 §6.4 |
| `line` / `column` | 否 | integer | 源文件行/列，从 1 开始；`topo-core` 对能给出 span 的诊断填充（含 `E_REF`、`W_ISOLATED`、`E_SCHEMA`、`E_DUP` 等语义诊断）；参考脚本只在 JSON 解码失败时写 `line`，不输出 `column` |
| `entity_id` | 否 | string | 相关实体稳定 ID，便于 UI 定位 |

**汇总对象**（与 topo-core 一致）：`records`（前 1,000 条详情，按输入顺序；`DETAIL_RECORD_LIMIT = 1_000`）、`total_count`、`omitted_count`、`error_count`、`warning_count`、`info_count`、`counts_by_code`、`error_summary`（独立保留首条 error 的码/位置/消息，格式为 `<n> error(s); first <code> at <pointer 或 entry>: <message>`）。参考脚本不构造该汇总对象，只在 stderr 打印 `errors=<n> warnings=<m>`，并以退出码 `1`（有 error）/`0`（无 error）表示结果。D0 校验 CLI `easytopo package check --json` 把同一汇总对象作为 `summary`、把 `records` 作为 `diagnostics` 写进单个 JSON 文档（§5.6.2），`--strict`、退出码与 I/O 行为也在那里定型。

### 6.3 错误码总表

#### 6.3.1 标准包错误码【已实现】

| 码 | 级别 | 触发（可复现） | 典型 pointer / entry（`topo-core`） | 修复 |
|---|---|---|---|---|
| `E_JSON` | error | BOM、非法 UTF-8、多个根值、非法数字（如 `1e9999`/`1e400`）、解码阶段语法错误 | BOM：`pointer:""`，`entry: stage=decode,byte_offset=0`；非法 UTF-8：`pointer:""`，`entry: stage=decode,byte_offset=N`；多个根值：`pointer:""`，`entry` 为余下文本前 32 字符；数字/语法错误：`pointer` 为出错值路径（如 `/extensions/com.example.number/value`）且无 `entry`；均带 `line`/`column` | 重新编码为无 BOM UTF-8；修正 JSON 语法/数字 |
| `E_VERSION` | error | `schema_version` 非 `"1.0"`（如 `"2.0"`） | `/schema_version`；`entry: encountered=2.0,supported=1.0`；带 `line`/`column` | 使用受支持版本或升级宿主 |
| `E_SCHEMA` | error | 缺少必填字段、类型错误、枚举非法、ID/名称非法、坐标越界/不成对、未知标准字段、扩展命名空间/值非法 | 出错字段 pointer；`entry` 为期望类型/模式/未知字段名（如 `enum=physical,l2,l3`、`unknown=vendor`、`pattern=^[A-Za-z0-9][A-Za-z0-9._:-]*$,maxLength=128`）；带 `line`/`column` | 按 §3 修正字段；厂商数据移入 `extensions` |
| `E_DUP` | error | 重复对象键；同种类重复实体 ID；重复 `supports` 项 | 重复对象键：`pointer` 与 `entry` 均为 `/<key>`（message 附首现行列）；ID 重复处 `/ports/1/id`，`entry` 首现 `/ports/0/id`；重复 supports `.../supports/1`，`entry: uniqueItems=true`；带 `line`/`column` | 删除重复；使用唯一稳定 ID |
| `E_REF` | error | 引用不存在：`node_id`、`group_id`、`parent_id`、`source_port`、`target_port`、`supports[]` | 字段 pointer；`entry` 缺失 ID；带 `line`/`column`（端点/声明值位置） | 修正 ID 或补齐被引用实体 |
| `E_GROUP` | error | 组父链成环；组嵌套深度 > 32 | `/groups/<i>/parent_id`；成环 `entry: cycle=<g1> -> <g2> -> <g1>`（每环一条记录，`entity_id` 为锚点组）；深度 `entry: depth=33,limit=32` | 去掉环/拆层 |
| `E_LAYER` | error | 链路所用层不在两端网元 `layers`；`supports` 层方向不允许（如 physical 支撑 l3） | `/links/<i>/<endpoint>` 或 `/links/<i>/supports/<j>`；`entry: <port>:missing_layer=<layer>` / `<host>(<layer>)-><support>(<layer>)`（如 `l2(physical)->l1(physical)`） | 补层或修正 `layer`/`supports` |
| `E_ENDPOINT` | error | 链路同一端口自连（`source_port == target_port`） | `/links/<i>/target_port`；`entry` 端口 ID；带 `line`/`column` | 改用两个不同端口；同设备不同口允许 |
| `E_LIMIT` | error | 输入 >256 MiB、深度 >64、实体总数 >2,000,000、输出/事件超限 | 输入字节：无 `pointer`（字段省略，不是根指针空串 `""`），`entry: stage=read,bytes=<实际>,limit=<上限>`（文件读取路径为 `file-read`）；JSON 深度：当前 pointer，`entry: stage=json,json_depth=<n>,limit=64`；实体数：触达元素 pointer（如 `/ports/0`），`entry: stage=json,entities=<n>,limit=<上限>`；输出/事件超限由运行时 `E_LIMIT` 报告（§6.3.2） | 拆分输入/缩小范围；不得截断后提交 |
| `E_IO` | error | 读取文件失败、权限、磁盘错误 | 无 `pointer`；`entry: stage=file-read,path=<路径>`，`message` 含失败原因 | 修复路径/权限/空间后重试 |
| `E_CANCEL` | error | 用户取消或任务代次取消 | 校验/索引阶段：`entry: stage=<stage>,retry=after-cancel-cleared`（`<stage>` 如 `start`、`file-open`、`file-read`、`validation`、`index`、`datacom`、`commit`）；JSON 解析中取消：`entry: stage=json`，`pointer` 为当前路径；可给出的带 `line`/`column` | 显示已取消；丢弃本次草稿 |
| `W_LOOP` | warning | 同一设备不同端口互联（回环） | `/links/<i>/target_port`；`entry: <src>-><dst>`；`entity_id` 链路 ID | 允许打开；画回环并标记 |
| `W_ISOLATED` | warning | 网元没有任何链路端点 | `/nodes/<i>`；`entry: links=0`；`entity_id` 节点 ID | 允许；放入孤岛区域 |
| `W_COINCIDENT` | warning | 两节点坐标相同 | `/nodes/<i>/position`；`entry` 首节点 `/nodes/<j>/position` | 允许；保留并提示 |

> 本表 `pointer`/`entry` 以 `topo-core`（`crates/topo-core/src/validate.rs`、`parser.rs`）为准。参考脚本 `verify_package.py` 的 `message` 用单引号、不输出 `line`/`column`，且部分码的 `entry` 与 `pointer` 不同：`E_JSON` 解码类只写 `stage=decode`（多根为 `stage=decode,byte_offset=<第二个根值起始字节>` 并带 `line`；`multiple-roots.json` 实测为 `byte_offset=25`、`line: 1`）、`E_DUP` 重复对象键 `entry: duplicateKey=true`、`E_GROUP` 成环为 `entry: cycle=true` 且每个组各一条、`E_LIMIT` 为 `depth=<n>`/`maxBytes=<上限>`/`maxEntities=<上限>`、`E_SCHEMA` 未知字段 `entry: unknown=field`、非法层 `entry: expected=physical,l2,l3`。逐夹具对照见 §6.4。

#### 6.3.2 v1.0 插件运行时代码（提交 `4da4221` 已实现）

`error.rs::ErrorCode` 的九个值即 v1.0 全部运行时顶层错误码：

| 码 | 级别 | 触发 | 定位/修复 |
|---|---|---|---|
| `E_MANIFEST` | error | 清单非法（缺字段/未知字段/版本非 `"1.0"`/`id`、`name`、`version`、`module`、`match_any` 违规）、ZIP 结构不符（多余条目、目录项、加密、重复、路径穿越）、超包/清单/Wasm 尺寸、同 `id`+`version` 内容摘要不同、已安装文件被改动 | 按 §5.2.1–§5.2.3 修正 `.etplugin`；**v1.0 不存在** `P_MANIFEST_VERSION` 或 `P_INSTALL_CONFLICT`，清单类错误统一用它 |
| `E_INPUT` | error | 输入无法规范化为快照：绝对路径、盘符、反斜线、空段/`.`/`..`、NUL、软硬链接、重解析点、特殊文件、加密项、非 stored/deflate、规范化重名、超大/超多文件 | 修正输入路径或拆包（§5.2.3） |
| `E_ABI` | error | 模块非合法 Core Wasm 或违反 ABI：未知导入/导出、导入签名不符、缺最大内存或超 4,096 页、shared/memory64、start 节、超 1 个表或表项超 16,384、`parse` 未知返回码、`parse` 返回 0 但无输出、诊断格式/`P_` 码非法；以及**输出未通过标准包校验且底层诊断既无 `E_CANCEL` 也无 `E_LIMIT`**（见下） | 修正模块或输出；见 [Spec.md](../../../Spec.md) §3.2 与 §5.2.4 |
| `E_TRAP` | error | Wasm 陷入异常（如 `unreachable`、越界访问；`OutOfFuel` 归 `E_LIMIT`） | 查看最后诊断；修模块或改选插件 |
| `E_TIMEOUT` | error | 任务超过墙钟（默认 120 s，宿主终止子进程）或运行器以状态码 124 退出 | 在宿主上限内调整超时预算或优化解析器，使单次运行落在 120 s 内 |
| `E_PROCESS` | error | 运行器子进程异常/内部失败、无法解析运行器路径、预检失败 | 检查 `plugin-runner` 是否与桌面同目录或设置 `EASYTOPO_PLUGIN_RUNNER` |
| `E_LIMIT` | error | 燃料耗尽（`OutOfFuel`）、宿主调用 >1,000,000 次、累计 `read_at` >4 GiB、`emit` 总输出 >256 MiB、诊断 >1,000 条或单条 >8 KiB、`read_at`/`emit`/`diagnostic` 分块超限、子进程内存超 1 GiB、**输出包校验底层含 `E_LIMIT`**（输入 >256 MiB、深度 >64、实体 >2,000,000） | 缩小输入/输出，分块与提前检查取消；不得截断后提交 |
| `E_CANCEL` | error | 用户取消、取消信号在运行中到达、`parse()` 返回 3、**输出校验期间取消（底层 `E_CANCEL`，优先于 `E_LIMIT`/`E_ABI`）** | 显示“已取消”，丢弃暂存，当前网络不变 |
| `E_PLUGIN_DIAGNOSTIC` | error | 插件通过 `diagnostic` 报告了 `error`，或 `parse()` 返回 1（不匹配）/2（内容错误）/4（内部失败）；`1`/`2`/`4` 无诊断时同样归此码并附说明文本 | 读取随附的 `PluginDiagnostic`（`code`/`entry`/`line`/`pointer`）修正输入或插件 |

**输出校验失败的顶层码选择**（`runner.rs::validate_standard_output_with_limits`，提交 `4da4221`）：插件输出（`emit` 拼接结果）交给 `topo_core::validate_bytes` 复验；失败时按 `standard_diagnostics.counts_by_code` 选顶层码，优先级固定：含 `E_CANCEL` → `E_CANCEL`；否则含 `E_LIMIT` → `E_LIMIT`；否则 `E_ABI`。`PluginError.message` 写成 `plugin output failed standard information-package validation: <error_summary>`（`<error_summary>` 是 §6.2 的 `<n> error(s); first <code> at <pointer 或 entry>: <message>`）；`PluginError.diagnostics` 只带插件自己的 `PluginDiagnostic`，不保留标准包逐条诊断记录——底层 `E_*` 只以该汇总字符串出现。`parser run` 的命令行退出码映射见 §5.6.2。

示例插件在提交 `4da4221` 实现中实际发射的两个插件诊断码（ABI 允许任意 `P_[A-Z0-9_]+`）：

| 码 | 状态 | 级别 | 触发 | 定位/修复 |
|---|---|---|---|---|
| `P_INVALID` | 【已实现】（示例插件，提交 `4da4221`） | error | 缺列、空表、列数不符、非法 `network`/`device_id`/`port_key`/`role`/`state`/`circuit_id`/`type`、重复端口/电路、端口自连、重复 `[inventory]`/`[circuits]` 分段等 | `entry` 为规范输入路径、`line` 为 CSV 行（§5.2.4） |
| `P_UNMATCHED` | 【已实现】（示例插件，提交 `4da4221`） | error | 电路左侧或右侧 `(device, port)` 在设备/端口索引中不存在 | `entry`/`line`；检查两张表是否配套或键是否拼错 |

#### 6.3.3 拟议/上游文档脚本代码（不是 v1.0 插件 ABI 的一部分）

下列 `P_*` 与 `W_*` 只出现在本册 §1 的 Python 示例脚本、§4 的草案规则、§8.7 的增强语义层（【拟议】）或 §5.3/§7 的未来选项中；v1.0 `.etplugin` 运行时不产生这些码，编写 v1.0 插件时也不应假设宿主认识它们（`P_` 前缀格式仍受 ABI 校验）：

| 码 | 状态 | 级别 | 触发 | 定位/修复 |
|---|---|---|---|---|
| `P_MISSING_HEADER` | 仅 §1 LLDP 示例脚本 | error | 严格 CSV 解析成功后，空文件（0 字节/无任何行）、仅空行/空白行无表头或首行表头缺失/不符 | `line: 1`、`entry` 输入文件；修正首行为正确四列表头（空文件另补数据行） |
| `P_INVALID_ROW` | 仅 §1 LLDP 示例脚本 | error | 依次检查每条非全空/非全空白数据行；遇到列数不为 4（过多或不足）或任一字段为空/仅空白的记录即报本码（全空/全空白行跳过，失败即止） | `entry` 输入文件、`line`（该记录的 CSV 行号）；修该记录列数或空/仅空白字段 |
| `P_INVALID_ID` | §1 示例脚本（区别于提交 `4da4221` 插件的 `P_INVALID`） | error | **输入行阶段**：`local_device`/`remote_device` 设备键不满足稳定 ID 语法或 >128 字节；**净化/分配阶段**：`build_port_ids` 按 `(device, port_name)` 排序全局分配后的端口 ID（基名或 `.2`、`.3`… 后缀）超过 128 字节 | 输入行阶段有 `line`（CSV 行，含表头从第 1 行计数）且 `entry` 为字段名（`local_device`/`remote_device`）；分配阶段**缺 `line`**、`entry` 为 `设备:端口名`（原始设备 ID 与原始接口名，如 `ACC-01:GE0/0/48`），消息给出超长候选 ID；分配与行顺序无关。修复：缩短接口名/设备键或改用稳定短 ID |
| `P_SELF_ENDPOINT` | 仅 §1 LLDP 示例脚本 | error | 输入记录本地设备/端口 = 对端设备/端口（同一端口自连） | `line`、`entry` 输入文件；在产包前拒绝；改为两个不同端口 |
| `P_EMPTY_INPUT` | 仅 §1 LLDP 示例脚本 | error | 只有正确表头、无任何非空可解析记录（表头后直接 EOF 或余下仅空行/全空或仅空白字段行，含 `,,,`） | `entry` 输入文件；检查输入是否选错包/文件或补数据行 |
| `P_CSV` | 仅 §1 LLDP 示例脚本 | error | 解码成功后先显式拒绝输入中的任何 NUL 字符（消息 `CSV 语法错误: line contains NUL`，不依赖 `csv.reader` 版本行为），或严格 CSV 解析失败（未闭合引号、`"x"y` 等，`csv.reader(..., strict=True)` 抛出 `csv.Error`）；均先于空文件/表头检查，语法错与坏表头同时出现仍报本码 | `entry` 输入文件；修 CSV 引号/编码，或移除输入中的 NUL 字节 |
| `P_DECODE` | 仅 §1 LLDP 示例脚本 | error | 输入字节不是合法 UTF-8（含非法起首字节） | `entry` 输入文件、消息含字节偏移；重新编码为 UTF-8（可带 BOM，按 `utf-8-sig` 解码） |
| `P_INPUT_IO` | 仅 §1 LLDP 示例脚本 | error | 输入文件无法打开/读取（不存在、无权限、是目录） | `entry` 输入文件；修路径/权限 |
| `P_OUTPUT_IO` | 仅 §1 LLDP 示例脚本 | error | 输出目录不存在/不可写、目标是目录、临时文件创建/写入/替换失败 | `entry` 输出路径；旧输出保留、临时文件已回收；修输出路径/权限后重试 |
| `P_USAGE` | 仅 §1 LLDP 示例脚本 | error | 参数个数错误 | 按脚本用法行修正参数；退出码 2 |
| `P_SELF_CHECK` | 仅文首 `lldp_min.py` | error | 自检发现 ID 非法/重复、引用缺失、自连、缺层、缺来源或默认样例计数不符（不用 assert，`-O` 下仍生效） | 报告违规项；修输入/采集逻辑；属示例脚本内部兜底 |
| `P_MULTI_NETWORK` | 【拟议】 | error | 一次任务输入包含多个网络而协议只允许一份输出 | 按网络拆任务/输出 |
| `P_OUTPUT_TOO_LARGE` | 【拟议】 | error | 输出标准包超过 256 MiB 或清单 `output_bytes` | 拆分或流式裁剪无关数据 |
| `P_DEPENDENCY_MISSING` | 【拟议】（仅进程型选项） | error | 声明的运行时/依赖不可用 | 安装声明运行时或改用可移植入口 |
| `P_OUTPUT_VERSION` | 【拟议】 | error | 拟议草案/进程型输出的版本与声明不兼容 | 更新声明或输出；宿主拒绝（v1.0 `.etplugin` 无此码） |
| `P_PROTOCOL` | 【拟议】（仅进程型选项） | error | stdout 非 JSONL/未知事件/超行、缺输出文件、退出码未约定 | 修正进程协议实现/升级协议版本 |
| `P_PERMISSION` | 【拟议】（仅 §7） | error | 入口尝试越界访问/未声明能力（可检测时） | 严格按权限声明；原生沙箱待验证 |
| `P_AI_DENIED` | 【拟议】（仅 §7） | error | 解析器发 `ai_request` 但权限为 `none`、宿主禁用或超出调用/输入限额 | 宿主回绝；解析器按降级策略处理 |
| `P_AI_UNAVAILABLE` | 【拟议】（仅 §7） | error | AI 必需但离线/端点不可达/超时/鉴权失败 | 离线降级或明确失败；不得伪造结果 |
| `P_AI_INVALID` | 【拟议】（仅 §7） | error | 模型返回非 JSON/不符合 schema/引用不存在的证据 | 宿主丢弃该次结果并计入重试；解析器不得写入包 |
| `P_AI_REFUSED` | 【拟议】（仅 §7） | error | 模型拒答/内容策略拒绝 | 作为不可用处理；保留规则结果 |
| `W_DRAFT_DEFAULT_LAYER` | 【拟议】（仅 §4 草案展开器） | **warning** | **仅当**草案设备既没有显式 `layers`、也没有任何连接为它贡献层（孤立设备）时，宿主默认 `["physical"]` 而触发；写了 `layers` 或有连接贡献层则不触发（§4.3 步骤 3） | pointer 为草案 `/devices/<i>`、`entry: layers=default`、`entity_id` 为设备 ID；草案补 `layers` 或明确忽略；现行 v1.0 校验器不产生该码 |
| `W_POSSIBLE_DUPLICATE` | 【拟议】（仅 §3.9 跨包合并） | warning | 跨包合并时同一对端口出现不同链路 ID | 提供别名或确认保留并行 |
| `W_NO_EVIDENCE` | 【拟议】（仅增强语义层，§3.11/§7.5/§8.7） | **warning** | **仅当**已识别的 `org.easytopo.evidence` 中某实体或 `claims[]` 条目显式声明 `state:"confirmed"` 且 `sources` 缺失或为空数组时触发；缺省 `extensions`、缺省 `org.easytopo.evidence`、`state:"candidate"` 且 `sources:[]`、或只省略 `sides`/`observed_at` 都**不**触发；现行 v1.0 校验器不产生该码，可选证据缺失不改变其 `errors`/`warnings` 结果 | pointer 为该实体或 claim 的 `state`/对象；`entity_id` 为对象 ID；补来源或降为 `candidate` |
| `W_EXTENSION_REF` | 【拟议】（仅增强语义层，§8.7） | **warning** | 已识别扩展（如 `org.easytopo.service` 的业务声明、`network_services`、`org.easytopo.evidence.claims[].subject`）内的**业务引用悬空或归属错误**：指向不存在的设备/端口/链路/业务/实例 ID，或绑定对象不属于该作用域/业务；未知扩展或形状不可识别不触发（原样保留） | pointer 为出错的引用字段（RFC 6901，指向包内）；`entry` 为缺失/错误的目标 ID；`entity_id` 为拥有该引用的对象 ID（如 `svc-wms`、`ns:vrf-mgmt`）；隔离该引用、保留基础图、冲突待确认；修引用或补实体/作用域后重导 |

> 插件诊断必须使用 `P_` 前缀（[Spec.md](../../../Spec.md) §3.2；ABI 规则 `P_[A-Z0-9_]+`、≤128 字节）。宿主不得把 `P_*` 冒充标准包 `E_*`：一个是“解析过程/协议”诊断（随 `E_PLUGIN_DIAGNOSTIC` 等运行结果返回），一个是“输出包”诊断（来自 `topo-core`）；两者可同时出现在结果中。任何 `error` 都阻止提交，`warning` 随包保留。

### 6.4 可复现负例与修复

仓库 [fixtures/invalid/manifest.json](../../../fixtures/invalid/manifest.json) 已包含标准包负例（【已实现】，由 `package_contract.rs` 断言）。下表按该清单复现，并分别列出 `topo-core` 与参考脚本 `verify_package.py` 的定位结果（`topo-core` 的 `line`/`column` 取自源码中的 span 规则，参考脚本实测不输出 `column`）：

| 夹具 | 码/级别 | `topo-core` 定位（pointer；entry；line:column 等） | 参考脚本 `verify_package.py` 定位 | 修复 |
|---|---|---|---|---|
| `duplicate-key.json` | `E_DUP` / error | pointer `/network_id`；entry `/network_id`；`line: 1, column: 42`（message 附首现 `line: 1, column: 25`） | pointer `/network_id`；entry `duplicateKey=true`；无 line/column；message `duplicate object key 'network_id'` | 删除重复键，保留一个 |
| `duplicate-id.json` | `E_DUP` / error | pointer `/ports/1/id`；entry `/ports/0/id`；`entity_id: p1`；`line: 11, column: 12`；无 warning（ID 映射保留首次声明，链路两端分属 `n1`/`n2`） | 同一 `E_DUP`（无 line/column）；另加 `W_LOOP`（node `n2`）与 `W_ISOLATED`（node `n1`） | 改为唯一端口 ID |
| `missing-endpoint.json` | `E_REF` / error | pointer `/links/1/target_port`；entry `missing`；`entity_id: l2`；`line: 15, column: 75` | 同 pointer/entry/entity_id；无 line/column | 修正引用或补端口 |
| `invalid-layer.json` | `E_SCHEMA` / error | pointer `/nodes/0/layers/1`；entry `enum=physical,l2,l3`；`line: 6, column: 59` | 同 pointer；entry `expected=physical,l2,l3`；无 line/column | 改用 `physical/l2/l3` |
| `group-cycle.json` | `E_GROUP` / error | 一条：pointer `/groups/0/parent_id`；entry `cycle=g1 -> g2 -> g1`；`entity_id: g1`；`line: 6, column: 50` | 两条：`/groups/0/parent_id` 与 `/groups/1/parent_id`，entry 均 `cycle=true`，分别 `entity_id: g1`/`g2`；无 line/column | 断环 |
| `unknown-version.json` | `E_VERSION` / error | pointer `/schema_version`；entry `encountered=2.0,supported=1.0`；`line: 1, column: 19` | 同 pointer/entry；无 line/column | 使用 `"1.0"` 或升级宿主 |
| `same-port-self-loop.json` | `E_ENDPOINT` / error | pointer `/links/0/target_port`；entry `p1`；`entity_id: l1`；`line: 12, column: 75` | 同 pointer/entry/entity_id；无 line/column | 换不同端口 |
| `invalid-utf8.bin` | `E_JSON` / error | pointer `""`；entry `stage=decode,byte_offset=52`；`line: 1, column: 53` | pointer `""`；entry `stage=decode,byte_offset=52`；无 line/column | 重新以 UTF-8 编码 |
| `bom.bin` | `E_JSON` / error | pointer `""`；entry `stage=decode,byte_offset=0`；`line: 1, column: 1` | pointer `""`；entry `stage=decode`；无 line/column | 去掉 BOM |
| `entity-id-trailing-lf.json` | `E_SCHEMA` / error | pointer `/groups/0/id`；entry `pattern=^[A-Za-z0-9][A-Za-z0-9._:-]*$,maxLength=128`；`line: 6, column: 12` | 同 pointer/entry；无 line/column | 去掉末尾 LF/空白 |
| `extension-namespace-trailing-lf.json` | `E_SCHEMA` / error | pointer `/extensions/com.example\n`（含字面 LF）；entry `maxLength=128,pattern=reverse-domain`；`line: 9, column: 5` | 同 pointer/entry；无 line/column | 去掉末尾 LF |
| `multiple-roots.json` | `E_JSON` / error | pointer `""`；entry 为余下文本前 32 字符（`{"schema_version":"1.0"}` 加末尾 LF）；`line: 1, column: 26` | pointer `""`；entry `stage=decode,byte_offset=25`；`line: 1`（message `Extra data`） | 只保留一个根值 |
| `number-overflow.json` | `E_JSON` / error | pointer `/extensions/com.example.number/value`；无 entry；`line: 1, column: 158` | pointer `""`；entry `stage=decode`；无 line/column（无 `byte_offset`）；message `number '1e9999' is not a finite f64` | 改为有限数或字符串 |
| `unknown-field.json` | `E_SCHEMA` / error | pointer `/vendor`；entry `unknown=vendor`；`line: 1, column: 110` | pointer `/vendor`；entry `unknown=field`；无 line/column | 移入 `extensions` |
| `reverse-support.json` | `E_LAYER` / error | pointer `/links/1/supports/0`；entry `l2(physical)->l1(physical)`；`entity_id: l2`；`line: 14, column: 115`；另 2 条 `W_LOOP`（`/links/0/target_port` `line: 13, column: 75`、`/links/1/target_port` `line: 14, column: 75`） | 同 pointer/entry/entity_id；另 2 条 `W_LOOP`；无 line/column | 修正支撑方向（只允许 l3→l2/physical、l2→physical） |
| §1.6.3 悬空端点 | `E_REF` + `W_ISOLATED` | `E_REF`：pointer `/links/0/target_port`、entry `CORE-01:GE9_9_9`、`entity_id: lldp-556ab3c7ff21893d`、`line: 38, column: 22`；`W_ISOLATED`：pointer `/nodes/1`、entry `links=0`、`entity_id: CORE-01`、`line: 13, column: 5` | 同样两条（`E_REF` + `W_ISOLATED`），pointer/entry/entity_id 相同；无 line/column | 修正端点或补端口 |
| 有效变体（非负例） | `W_LOOP`/`W_ISOLATED`/`W_COINCIDENT` | 见 §6.3.1；`topo-core` 记录带 span 的 `line`/`column` | 输出相同 warning 记录但无 line/column | 可打开；仅提示 |

两个实现的可见差异集中在：`duplicate-id.json`（`topo-core` 的端口 ID 映射保留首次声明，链路两端分属 `n1`/`n2`，因此没有 `W_LOOP`/`W_ISOLATED`；参考脚本的映射取最后一次声明，额外产生 `W_LOOP`（`n2`）和 `W_ISOLATED`（`n1`））与 `group-cycle.json`（`topo-core` 每环只报一条，参考脚本对环内每个组各报一条）；`bom.bin`、`number-overflow.json`、`multiple-roots.json`、`duplicate-key.json`、`unknown-field.json`、`invalid-layer.json` 的 `pointer`/`entry`/`line` 定位也按上表不同。其余夹具的 `pointer`/`entry` 语义一致，仅 `message` 引号风格与 `line`/`column` 存在差异。

> 参考校验器 `verify_package.py` 对这些码做了对应实现：`message` 用单引号且不输出 `line`/`column`（仅 JSON 解码失败写 `line`），`E_DUP` 重复对象键 `entry` 为 `duplicateKey=true`、`E_GROUP` 成环为 `cycle=true` 且逐组各报一条。精确 `pointer`/`entry` 以 `topo-core` 与 `fixtures/invalid` 的断言为准（[package_contract.rs](../../../crates/topo-core/tests/package_contract.rs)）。`topo-core` 列来自对提交 `4da4221`/`8dadbd7` 的 `crates/topo-core/src/validate.rs`、`parser.rs`、`diagnostics.rs` 源码核对（含 `package_contract.rs` 断言），未在本机运行 Rust 校验器；参考脚本列为 2027-01-01（Python 3.9.6）对 `fixtures/invalid/*` 逐夹具实测。不要把 `topo-core` 的 `pointer`/`byte_offset`/`line`/`column` 当成参考脚本的输出。`contracts/information-package-1.0.schema.json` 与 `fixtures/invalid/manifest.json` 在提交 `4da4221` 与 `8dadbd7` 内容相同，上表在两个提交都适用；插件运行时的负例（非法 `device_id` → `P_INVALID`、超时、trap、取消）见提交 `4da4221` 的 `apps/plugin-runner/tests/sample_e2e.rs` 与 `crates/topo-plugin/tests/wasm_runner.rs`（仅提交 `4da4221`）。

### 6.5 定位与修复循环

```text
看到诊断（code + pointer + entry + line/column + entity_id）
   │
   ├─ 能定位到 JSON 字段？→ 按 pointer 打开包，核对类型/值/引用目标
   ├─ 是引用缺失？→ 用 entry 搜包内是否存在该 ID；不存在则补实体或改引用
   ├─ 是源码采集行？→ 用 entry/line（或 evidence.sources）回到原始行
   └─ 是运行时/协议？→ 看 phase、退出码、stderr 尾部、最后一条 P_* 诊断
   │
修正源文件或解析器 → 重新生成包（不要手改最终文件作为长期方案）
   → verify/topo-core 校验 → 预览计数/端点/状态 → 回归夹具固化该负例
```

---

## 7. AI、SKILL、权限与隐私（R6）

> **状态声明（先读）**：本节整节为【拟议】的未来能力，**不属于 v1.0 `.etplugin`**。提交 `4da4221` 的 v1.0 插件清单只有 8 个字段（§5.2.2），没有 `permissions`、`skill`、`ai_proxy`、`ai_required` 等字段，没有 stdout JSONL 事件，也没有宿主机模型代理；插件不能申请模型访问，宿主也没有相应实现。这里的事件、字段与文件布局描述的是**若将来立项**时的目标契约，必须按 §5.8 以新协议版本协商引入（新清单/ABI 版本或独立协议），不得写进 v1.0 清单或 `.etplugin` 包（包内只允许两个根文件）。当前可用的权限边界就是 §5.2.4 的 Core Wasm 隔离边界。

### 7.1 边界与不变量

1. **模型调用只发生在宿主代理**：解析器不持有 API Key、不直接访问 Base URL、不读取宿主模型配置；宿主按任务决定是否启用、用哪个模型、发多少内容。
2. **SKILL 由宿主注入（拟议）**：未来协议若提供 SKILL 声明字段（v1.0 清单**没有** `skill.path`，不得添加），宿主把 SKILL 文本作为模型系统约束的一部分，与解析器的有界输入及固定输出 schema 一起发送。
3. **模型不直接写包**：模型只返回结构化候选声明；解析器把候选项写入扩展并标记 `state:"candidate"`；最终仍由解析器输出标准包，宿主执行同一校验。
4. **离线默认**：没有可用模型时，解析器必须要么继续纯规则/代码路径，要么明确失败（`P_AI_UNAVAILABLE`），不得编造模型结果或静默降低证据等级。
5. **权限与数据最小化**：只发送完成当前推理所需的有界片段与证据引用；密钥、口令、Token 与不相关配置不发送。

### 7.2 宿主模型配置

宿主设置（不在解析器包内、不写进标准包）保存模型端点配置，界面字段与配置文件一一对应：

```json
{
  "model_proxy": {
    "enabled": false,
    "base_url": "https://models.example.invalid/v1",
    "api_key_ref": "keychain:easytopo/model-proxy/default",
    "model": "example-chat-model",
    "params": {
      "temperature": 0.0,
      "top_p": 1.0,
      "max_tokens": 2048,
      "timeout_seconds": 30,
      "max_retries": 2
    },
    "data_policy": {
      "allow_external": false,
      "max_input_bytes_per_call": 65536,
      "max_calls_per_job": 20,
      "redact": ["password", "secret", "token", "community", "snmp", "api_key"]
    }
  }
}
```

**默认关闭与用户主动授权**：上面的示例即默认状态——`enabled:false`、`allow_external:false`，不会发出任何模型请求。只有用户在宿主设置中**主动**打开模型代理，并在首次外发前确认目标端点与将发送的数据范围后，宿主才把对应开关改为允许；该授权按端点/范围记录并可在设置中随时关闭，解析器不能自行开启，也不能替用户确认：

```json
{
  "model_proxy": {
    "enabled": true,
    "data_policy": {"allow_external": true}
  }
}
```

（上面只是“用户主动授权后”的最小差异示例，**不是默认值**；未获用户授权时 `allow_external` 保持 `false`，外部公网端点请求一律拒绝。）

| 字段 | 必填 | 约束/默认 | 说明 |
|---|---|---|---|
| `enabled` | 是 | 默认 `false` | 宿主级总开关；关闭时所有任务视为 AI 不可用 |
| `base_url` | 是（启用时） | `https://` URL；允许 `http://localhost` 仅开发显式例外；禁止重定向到其他主机 | 兼容 OpenAI 风格 `/chat/completions` 的端点；宿主适配器可替换，对解析器契约不变 |
| `api_key_ref` | 是（启用时） | 密钥引用（OS Keychain/秘密存储），**不是密钥明文**；配置文件权限 0600 或等价 | 宿主调用时取出并仅在 HTTP Authorization 头使用；不写日志、不传解析器、不放进 job 目录 |
| `model` | 是（启用时） | 非空字符串 | 模型名 |
| `params.temperature` / `params.top_p` | 否 | 默认 `0.0` / `1.0`；范围 0–2 / 0–1 | 需要稳定性时用低温度 |
| `params.max_tokens` | 否 | 默认 2048，范围 1–32768 | 限制输出体积 |
| `params.timeout_seconds` | 否 | 默认 30，范围 1–120 | 单次调用超时（计入任务墙钟） |
| `params.max_retries` | 否 | 默认 2，范围 0–5 | 仅对可重试错误（超时/429/5xx） |
| `data_policy.allow_external` | 否 | 默认 `false` | 为 `false` 时只允许回环/内网端点；外部公网端点需用户显式开启并逐任务确认 |
| `data_policy.max_input_bytes_per_call` | 否 | 默认 65,536 | 超限宿主拒绝并回 `P_AI_DENIED` |
| `data_policy.max_calls_per_job` | 否 | 默认 20 | 超限拒绝 |
| `data_policy.redact` | 否 | 默认内置词表 | 发送前按词表/正则脱敏（值替换为 `[REDACTED]`） |

**状态**：提交 `8dadbd7` 与 `4da4221` 都无模型代理实现、无该配置文件读取；以上全部为【拟议】，且不是 `.etplugin` 清单字段。密钥不进入本仓库或任何 `.topo.json`。不要把示例中的 `base_url` 域名当作真实服务。

### 7.3 代理调用协议与最小结构化输出

> 本节假设未来进程型协议（§5.3）已经立项；其中的 stdout `ai_request` / stdin `ai_response` 通道在 v1.0 `.etplugin` 中不存在。若未来以 Core Wasm 新 ABI 提供同类能力，应改用新的导入函数与新 `abi_version`（§5.8），而不是复用本节通道。

**调用序列**

```text
解析器 stdout: {"type":"ai_request","id":"ai-1","purpose":"...","input":"...","evidence_refs":[...],"output_schema":"candidate_claims/v1"}
宿主：
  1 权限/开关/限额检查（permissions.ai_proxy、enabled、max_calls、输入字节）
  2 读取该包 skill/SKILL.md（清单声明时）并加固定系统约束
  3 脱敏 → 构建模型请求 → 调 Base URL（超时/重试/主机限制）
  4 校验模型响应：必须为 JSON，且符合 candidate_claims/v1
  5 stdin 回：{"type":"ai_response","id":"ai-1","ok":true,"content":{...}}
     或 {"type":"ai_response","id":"ai-1","ok":false,"code":"P_AI_UNAVAILABLE","message":"..."}
解析器：将 content.claims 转为扩展里的候选声明（state=candidate），继续自己的确定性逻辑并输出标准包
```

**解析器侧最小请求**（`ai_request` 的 `input` 是有界文本，不是文件路径；`evidence_refs` 用 `entry:line` 或 `entry:line-range`）：

```json
{
  "type": "ai_request",
  "id": "ai-1",
  "purpose": "infer-wlan-forwarding-mode",
  "input": "设备: AP-01, AC-01; 采集片段: 未发现 forwarding-mode 配置行; 可见 AP 上联 GE0/0/24 与 AC 聚合 Eth-Trunk1",
  "evidence_refs": ["lldp_neighbors.csv:2-5", "inventory.csv:10"],
  "output_schema": "candidate_claims/v1"
}
```

**宿主侧模型响应内容**（模型必须只输出该 JSON；宿主校验后才回传）：

```json
{
  "claims": [
    {
      "kind": "forwarding_mode",
      "subject": "svc-wms",
      "value": "tunnel",
      "state": "candidate",
      "evidence_refs": ["lldp_neighbors.csv:2-5"],
      "confidence": 0.55,
      "rationale": "仅凭拓扑无法确定；默认隧道转发假设"
    }
  ],
  "missing_evidence": ["forwarding_mode_config", "traffic_counters"]
}
```

**结构化输出约束（`candidate_claims/v1`）**

| 字段 | 必填 | 约束 |
|---|---|---|
| `claims[]` | 是（可为空） | 最多 100 条 |
| `claims[].kind` | 是 | 枚举 `link_candidate`、`forwarding_mode`、`role`、`service_binding`、`impact_hypothesis` 或 `other` |
| `claims[].subject` | 是 | 字符串；对象 ID 或服务 ID |
| `claims[].value` | 是 | 结构化值；`link_candidate` 时为 `{from,to,layer}` |
| `claims[].state` | 是 | 模型**只能**输出 `candidate`；输出 `confirmed` 视为 `P_AI_INVALID` |
| `claims[].evidence_refs[]` | 是 | 必须逐项命中本次 `evidence_refs` 或其子范围；引用不存在 → `P_AI_INVALID` |
| `claims[].confidence` | 否 | 0–1 有限数；仅展示，不作为事实强度 |
| `claims[].rationale` | 否 | ≤ 500 字符；说明依据与不确定性 |
| `missing_evidence[]` | 否 | 字符串数组；列出无法判定所需的数据 |

宿主对模型输出做：JSON 解析、schema 校验、证据引用存在性、禁止 `confirmed`、禁止引入未出现的设备/端口 ID（引用设备 ID 必须在本次输入快照或 `evidence_refs` 可证范围内）；失败回 `P_AI_INVALID` 并计入重试，不把错误内容交给解析器当事实。

> **注意区分两层结构**：上面的 `candidate_claims/v1` 是**模型输出 schema**；包内根扩展 `org.easytopo.evidence.claims[]`（§3.11、§8.3）是**落盘结构**，字段为 `id`、`subject:{kind,id}`、`state`、`statement`、`sources[]`、`rationale`、`assumed`。解析器负责把模型 claim 映射为包内 claim（只允许 `state:"candidate"`），不得把模型 JSON 原样塞进包内或提升为 `confirmed`。

### 7.4 SKILL 目录与内容示例

> 以下目录布局只适用于**未来**的进程型/新协议包（拟议）。v1.0 `.etplugin` 是恰好两个根文件的 ZIP，不能携带 `skill/` 目录（§5.2.1）。

```text
warehouse-wlan-parser/skill/
├── SKILL.md          # 主说明，≤ 64 KiB，宿主注入
└── schema.json       # 可选：与 host 的 candidate_claims/v1 对齐说明
```

`skill/SKILL.md` 示例（应写清“何时用 AI、能看什么、输出什么、不能做什么”）：

```markdown
# 仓储 WLAN 解析 SKILL

## 目标
只在代码规则无法判定的字段上提供候选解释，例如 WLAN 转发模式、缺失的业务绑定。
不生成设备、端口或链路 ID；不决定最终拓扑事实。

## 允许的输入范围
- 宿主提供的当前 job 输入快照摘录、结构化清单、已有代码解析结果。
- 仅使用 ai_request.input 与 evidence_refs 指向的内容；不得臆测未提供的数据。

## 输出约束
- 只输出 candidate_claims/v1 JSON：claims[] 与 missing_evidence[]。
- 每条 claim 必须给出 evidence_refs（来自同一请求的引用）与 rationale。
- state 只能是 "candidate"；confidence 仅表示不确定性，不改变事实等级。
- 无依据时返回空 claims 并列出 missing_evidence，不要猜测设备名或接口号。

## 安全与隐私
- 不索取密钥、口令、SNMP 团体字或完整配置。
- 不提出联网、执行命令或修改文件的要求。
- 发现疑似敏感信息时在 rationale 中提示脱敏，不复述原值。

## 失败与降级
- 信息不足：返回空 claims + missing_evidence。
- 不确定是否适用：降低 confidence，在 rationale 写明。
```

**注入规则**：仅在**未来协议**的清单声明了对应字段且文件存在时注入（v1.0 `.etplugin` 无此字段）；宿主记录 SKILL 文件摘要；SKILL 不覆盖宿主的固定安全约束（固定约束优先，例如“只输出 JSON”“禁止 confirmed”“不暴露密钥”）。解析器**不得**在运行时直接读 SKILL 去绕过宿主；SKILL 仅用于模型。

### 7.5 候选与已证实关系

| 维度 | 已证实关系 `confirmed` | 候选关系 `candidate` |
|---|---|---|
| 产生方式 | 直接结构化记录/确定性代码规则；模型永远不能直接产生 | AI 推断、命名启发式、缺失补全、受猜测影响的关联 |
| 证据要求 | 必须有来源（`sources[]` 非空，指向可复验的记录/行） | 允许 `sources:[]`，但必须写 `rationale` 与 `missing_evidence` |
| 标准字段 | 可映射为标准链路/端口/状态 | **不得**伪装成已证实标准字段；写入扩展声明；如展示为边，必须用独立样式并标“候选” |
| 拓扑/问答 | 参与事实统计、连通性/支撑/影响计算 | 不参与默认事实统计；只在“含候选”视图/问答中出现，明确标注“未证实” |
| 冲突处理 | 与已有 confirmed 冲突时不静默覆盖；列冲突 | 可被 confirmed 推翻/降级；保留历史候选用于审计 |
| 用户操作 | 可追溯来源、过滤、导出 | 可查看依据、接受/拒绝（接受应转为带来源的 confirmed 或明确记录用户裁决）、不默认生效 |
| 错误码 | 显式写了 `state:"confirmed"` 却缺 `sources`/`sources:[]` → 增强语义层给拟议 `W_NO_EVIDENCE`（warning，§6.3.3）；**缺省证据扩展、省略 `sources`、或 `candidate` 且 `sources:[]` 都不触发**，现行 v1.0 校验结果也不因可选证据缺失改变（§3.11） | 不适用（`candidate` 允许无来源）；若误写 `state:"confirmed"` 而无来源，按左列处理：标红/标“无来源声明”，不提升为事实 |

> **与 §5.6.2 的关系**：目前没有任何 CLI 命令读取 AI 候选或证据（`easytopo` 中除 D0 可用的 `package check` 外均【拟议】）；将来若提供，证据/候选查询走 `easytopo package trace`（§5.6.2），不新增命令名。AI/SKILL、增强语义层、最小图草案与 `easytopo` 其余 CLI 一律为【拟议】。

**同一条链路既有代码解析又有 AI 候选**：代码解析结果优先；AI 只补充代码无法判定的属性（如转发模式），并作为候选；不得因为模型自信度高就改写代码解析出的链路 ID、端点或状态。

**投影规则**：候选边/候选属性在画布/检查器使用虚线或“候选”徽标，不进入“仅已证实”过滤；问答回答必须说明“基于候选/缺少证据”，不得把候选表述为既成事实（R5 影响范围尤其重要，见 §8.4）。

### 7.6 输入范围、证据绑定与脱敏

- **范围**：每次 `ai_request.input` ≤ 64 KiB（宿主可配置更小）；只发与 `purpose` 相关的片段/摘要；不要把整份采集包或整份配置发送。
- **证据绑定**：`evidence_refs` 必须指向当前 job 的快照条目与行范围（或已解析事实的对象 ID）；模型输出里的每条 claim 回引这些引用；宿主校验引用存在；解析器写入扩展 `sources` 时保留同一引用。
- **脱敏**：宿主在发送前按 `data_policy.redact` 替换密码、Token、团体字、API Key 等；解析器在构造 input 时也不得包含这些值；日志/stderr 同样不得输出。
- **数据留存**：默认不把模型请求/响应写入工程或标准包；仅保留有界调试记录（若用户开启调试，明确提示可能含敏感数据并提供清理）；不发送遥测。
- **外发同意**：`allow_external` 默认 `false`、模型代理默认关闭；只有用户在宿主设置中主动打开并确认端点与数据范围后，才允许向公网端点发送，且每个任务首次外发前仍需确认将发送的数据范围。解析器与清单不得默认开启或替用户授权。

### 7.7 离线与失败降级

> 本表仅适用于未来协议（拟议）；v1.0 `.etplugin` 没有模型请求，因此不存在这些回包。

| 情形 | 宿主回给解析器 | 解析器应做 | 最终包 |
|---|---|---|---|
| AI 总开关关闭 / `permissions.ai_proxy="none"` | `ai_request` → `P_AI_DENIED` | 不发起或立即回退到规则路径；若 `ai_required=true` 则以退出 2 + `P_AI_UNAVAILABLE` 失败 | 规则结果可提交；否则无输出 |
| 离线/端点不可达/超时 | `P_AI_UNAVAILABLE`（重试后有界） | 回退代码规则；把依赖模型的字段标为 `missing`/`unknown`；不编造 | 无模型结果的包仍过校验；`missing_evidence` 标明 |
| 401/403 鉴权失败 | `P_AI_UNAVAILABLE`/`P_AI_DENIED` | 不重试凭据；提示用户检查宿主配置 | 同上 |
| 429/5xx | 宿主有界重试（默认 2 次，退避）；仍失败回 `P_AI_UNAVAILABLE` | 同上；不得无限重试 | 同上 |
| 模型输出非 JSON/不符合 schema/引用伪造 | `P_AI_INVALID` | 丢弃该次结果；可减少输入重试一次；否则回退 | 不写入任何未校验 claim |
| 模型拒答 | `P_AI_REFUSED` | 按不可用处理 | 同上 |
| 任务取消 | `{"type":"cancel"}` | 尽快退出 3；不等待模型 | 丢弃 |
| 结果部分可用 | 正常 `ai_response` | 只采纳有证据引用且为 `candidate` 的 claim；其余进 `missing_evidence` | 候选声明扩展 + 代码事实 |

**降级不是静默**：最终结果必须能让用户看到“哪些字段依赖 AI、本次是否可用、哪些是候选、缺什么证据”。这就是 R5 不夸大影响范围的基础。

### 7.8 权限、信任与隐私

| 角色/对象 | 信任级别 | 允许 | 禁止 | 强制手段 |
|---|---|---|---|---|
| 标准信息包（`.topo.json`） | 不可信数据 | 解析为事实前必须校验；扩展仅展示/按命名空间解释 | 执行代码、访问文件、触发网络 | 严格解码/校验、大小/深度/实体上限【已实现】 |
| 离线解析插件 `.etplugin`（Core Wasm） | 受限代码 | 通过七个 `et_v1` 宿主函数读本次输入快照、写暂存输出与诊断；有界内存/输出 | WASI、线程、网络、任意文件系统/路径、`start` 节、调用宿主模型代理、声明 SKILL/权限 | 模块与清单校验 + wasmi 0.46 Store 限额/fuel + 宿主调用限额 + 一次性子进程 + 1 GiB 子进程内存预算（提交 `4da4221` 的 [Spec.md](../../../Spec.md) §3.2，§5.2.4；§9.1 两个提交的引擎表述差异）【已实现，提交 `4da4221`】。仍以当前用户权限启动，**无** chroot/namespace 文件系统沙箱、无签名信任分发、无在线市场 |
| 未来进程型解析器（拟议，§5.3） | 不可信本地代码 | 读取本次输入快照、写任务目录、（若立项）请求宿主 AI 代理 | 直接联网、读宿主密钥/配置、跨任务读写、越界路径 | 清单权限 + 任务隔离 + 超时/取消/资源上限 + 用户显式信任；OS 沙箱能力【待验证】 |
| 模型（经代理，拟议） | 不可信文本源 | 返回 candidate_claims JSON | 写包、改标准字段、决定事实等级、读密钥 | 宿主机端校验、证据引用检查、输出 schema、调用限额 |
| 解析器 SKILL（拟议） | 未来协议包内说明 | 作为模型系统约束的一部分 | 绕过宿主固定安全约束；读取密钥 | 宿主注入顺序与大小限制、摘要记录 |
| 宿主密钥/base_url 配置（拟议） | 高敏感 | 宿主模型代理内部使用 | 下发解析器、写入 job、写日志、进标准包 | 引用式密钥存储、脱敏、最小日志 |

**现有权限边界一句话**：v1.0 `.etplugin` 的权限就是“七个 `et_v1` 函数 + 受限资源 + 无下述 OS 级隔离保证”；它不能申请额外权限，也没有权限声明字段；需要更强隔离或额外能力只能等新协议版本（§5.8）。

**第三方独立实现要求**：只要遵守 §3（包字段/校验）、§5.2（v1.0 `.etplugin` 清单/ABI/匹配）、§6（诊断/错误码），任何语言或宿主都可兼容；不需要共享代码或私有 SDK。§5.3、§7.3 仅在相应能力按 §5.8 立项后适用，不能作为当前兼容性要求。不同宿主可以在“OS 沙箱强度”“UI 表现”上不同，但不得改变字段语义、错误码或证据等级规则。

### 7.9 R6 验收用例

> 下列用例全部针对未来协议（【拟议】）；v1.0 `.etplugin` 只覆盖“密钥隔离/无模型访问”这一半（无任何外发通道），其余用例在协议立项后生效。

| 用例 | 操作 | 期望 |
|---|---|---|
| 密钥隔离 | 启用模型代理并运行进程型包 | job 目录、标准包、stdout/stderr、调试记录中均无 API Key；配置文件只含 `api_key_ref` |
| 权限拒绝 | 包 `permissions.ai_proxy="none"` 却发 `ai_request` | 宿主回 `P_AI_DENIED`；不产生模型请求；包按降级策略输出或失败 |
| 候选等级 | 模型返回 `state:"confirmed"` | 宿主判 `P_AI_INVALID`；不写入包 |
| 证据伪造 | 模型引用的 `evidence_refs` 不在本次请求范围 | `P_AI_INVALID`；该 claim 丢弃，计入降级 |
| 离线降级 | 关闭 `enabled` 离线运行（`ai_required=false`） | 包仍由规则路径生成、通过校验、列出 `missing_evidence`；不伪造候选 |
| 必需 AI 缺失 | 包 `ai_required=true` 且离线 | 任务失败 `P_AI_UNAVAILABLE`；旧图保留 |
| 脱敏 | 输入含 `password=...` | 宿主代理请求中值被替换为 `[REDACTED]`；标准包/日志不含原值 |
| SKILL 注入 | 清单声明 `skill.path` | 仅该任务模型调用包含 SKILL 内容；未声明时不注入；摘要可查 |
| 调用限额 | 循环发 100 次 `ai_request` | 第 21 次起回 `P_AI_DENIED`；解析器有界退出 |

---

## 8. 进阶案例：仓储 PDA 经 WLAN 访问 WMS（R4/R5，假设）

### 8.1 假设与数据边界

> **全部数据、设备名、地址、容量、业务关系均为合成假设**，仅用于演示“方案知识 + 业务双向查询 + 异常影响范围 + 证据缺口”的表达方式，不对应任何真实客户网络或华为设备型号/配置。包内每个证据来源都带 `"assumed": true`；业务与 WLAN 扩展全部是【拟议】约定。

场景假设：仓库 PDA（`PDA-01`）通过 WLAN（SSID `WH-WMS`）访问 WMS 服务器（`WMS-SRV-01`）；无线控制器 `AC-01` 与核心 `CORE-01` 之间是两条 10GE 物理成员组成的 Eth-Trunk1，其中成员 2（`trunk-m2`）中断；`AP-01` 通过物理上联接入 `CORE-01`。目标是回答：

- **R4**：从业务“仓储 WMS 访问”找到客户端/服务器/承载链路/依赖；从设备/异常反查受影响业务。
- **R5**：`trunk-m2` 中断后，哪些是已证实影响、哪些只是候选影响；区分 AC 控制面与转发面、网络承载与应用映射；缺少哪些证据。

> **方向/完整性边界（裁定）**：`warehouse-wlan-demo` 保留 5 台设备、14 个端口、8 条链路与现有证据不变；`wms-l3` 固定为 `WMS-SRV-01:eth0 → CORE-01:GE0_0_10` 的 `forward`，只说明“服务端→核心”方向的一个三层段；`PDA-01 → WMS-SRV-01` 的正向可达性与完整回程均缺少充分证据。本案例据此作为**证据不足的反例**：不得通过颠倒端点、改成 `both` 或虚构链路抹掉问题；正向验证所需补证见 §8.4.2。

### 8.2 实体、承载与业务映射

| 设备 | 角色（假设） | 层 | 说明 |
|---|---|---|---|
| `PDA-01` | 仓储手持终端（客户端） | `l2` | 仅无线关联，无物理端口 |
| `AP-01` | 无线接入点 | `physical`、`l2`、`l3` | 提供 WLAN 接入与 CAPWAP 控制端点 |
| `CORE-01` | 核心交换机 | `physical`、`l2`、`l3` | 连接 AP、AC Eth-Trunk 与 WMS 服务器 |
| `AC-01` | 无线控制器 | `physical`、`l2`、`l3` | CAPWAP 控制端点；是否承载数据取决于转发模式 |
| `WMS-SRV-01` | WMS 服务器 | `physical`、`l2`、`l3` | 应用服务端 |

| 链路 ID | 层/方向 | 两端 | 状态 | 作用与假设 |
|---|---|---|---|---|
| `wlan-assoc` | `l2` / `both` | `PDA-01:WLAN0` ↔ `AP-01:Radio0` | `up` | 无线关联（逻辑 L2 链路，非物理线缆）；单侧证据 |
| `ap-uplink` | `physical` / `both` | `AP-01:GE0_0_24` ↔ `CORE-01:GE0_0_24` | `up` | AP 物理上联；双向证据 |
| `trunk-m1` | `physical` / `both` | `CORE-01:10GE1_0_1` ↔ `AC-01:10GE1_0_1` | `up` | Eth-Trunk1 成员 1，标称 10 Gbps（假设） |
| `trunk-m2` | `physical` / `both` | `CORE-01:10GE1_0_2` ↔ `AC-01:10GE1_0_2` | `down` | Eth-Trunk1 成员 2，标称 10 Gbps（假设）；故障对象 |
| `ac-agg` | `l2` / `both` | `CORE-01:Eth-Trunk1` ↔ `AC-01:Eth-Trunk1` | `degraded` | 聚合逻辑链路；`supports: ["trunk-m1","trunk-m2"]`；标称 20 Gbps、存活成员标称合计 10 Gbps（假设，无利用率/哈希证据） |
| `capwap-ctrl` | `l3` / `both` | `AP-01:capwap0` ↔ `AC-01:capwap0` | `up` | CAPWAP **控制**隧道；`supports: ["ap-uplink","ac-agg"]`；`org.easytopo.wlan.plane="control"` |
| `wms-access` | `physical` / `both` | `CORE-01:GE0_0_10` ↔ `WMS-SRV-01:eth0` | `up` | 服务器接入 |
| `wms-l3` | `l3` / `forward` | `WMS-SRV-01:eth0` → `CORE-01:GE0_0_10` | `up` | WMS 三层访问；仅表示**服务端→核心**方向的一个 L3 段（不含反向/回程）；`supports: ["wms-access"]` 是跨层支撑（同一服务器接入段），不另计一跳 |

**业务映射（`org.easytopo.service`，假设）**：`svc-wms` 的客户端是 `PDA-01:WLAN0`，服务端是 `WMS-SRV-01:eth0`，应用协议 `https/443`。

- `bearers` 是**候选承载资源关联集合**：`["wlan-assoc", "ap-uplink", "ac-agg", "wms-access", "wms-l3"]`。**JSON 数组顺序仅用于稳定展示**（便于逐字节复现与对比），不表示拓扑顺序、路径方向或跳数，也不是已验证的实际路径。
- 按转发模式的候选集合（均只是候选资源集合，不是已验证路径）：**隧道转发候选** = `{wlan-assoc, ap-uplink, ac-agg, wms-access, wms-l3}`；**本地转发候选** = `{wlan-assoc, ap-uplink, wms-access, wms-l3}`（不含 `ac-agg`）。在 `forwarding_mode:"unknown"` 下两组并存，不能互相替代或当成已证实。
- `dependencies` 列出 `capwap-ctrl` 与 `ac-agg`：前者是控制面依赖（不是数据承载），后者是条件性的候选承载/依赖（仅与隧道候选集合相关，同时也是 `capwap-ctrl` 的支撑之一）。
- **跨层支撑与跳数去重**：`wms-access` 与 `wms-l3` 描述**同一服务器接入段**的物理层与跨层 L3 关系（`wms-l3.supports=["wms-access"]`）；二者同在 `bearers` 集合中时，不得按数组顺序把同一段重复计为两跳，`supports` 只表达层间承载关系。
- **方向与完整性边界（证据不足反例）**：`wms-l3` 是 `WMS-SRV-01:eth0 → CORE-01:GE0_0_10` 的 `forward`，只证明服务端到核心方向的一个 L3 段；包内没有 `CORE-01 → WMS-SRV-01` 的反向 L3/回程记录，也没有 `PDA-01 → WMS-SRV-01` 的正向三层可达性证据（路由、会话、策略、流量）。因此 `svc-wms` 当前只能给出“候选承载资源集合 + 依赖 + 证据缺口”，**不能**推导出端到端正向可达或完整回程；不得通过颠倒 `wms-l3` 端点、把 `direction` 改为 `both` 或虚构链路来抹掉该缺口（正向验证补证清单见 §8.4.2）。
- WLAN 段声明 `forwarding_mode:"unknown"` 与候选 `["tunnel","local"]`；`missing_evidence` 列出 `forwarding_mode_config`、`traffic_counters`、`role_assignment_evidence`（包内已有三项缺口；方向/回程等补证项见 §8.4.2，不在 JSON 中虚构新增字段）。

**业务/容量/WLAN 扩展字段（§8.3 示例用到的拟议约定速查；字段、类型与唯一键的唯一规范来源是 §8.7）**

| 命名空间与路径 | 字段 | 类型/约束 | 语义 |
|---|---|---|---|
| `org.easytopo.service` | `assumed` | boolean，默认 `false` | 整个业务声明是否为假设数据 |
| `org.easytopo.service.services[]` | `id`、`name` | 稳定 ID / 名称规则 | 业务稳定身份与展示名；`id` 在服务内唯一 |
| 同上 | `application.protocol`、`application.port` | string / 1–65535 | 应用协议与端口（如 `https`/443） |
| 同上 | `client`、`server` | `{device_id, port_id?}`；**引用校验**：标准校验不检查扩展内引用（包仅按 §3 校验结构/引用），增强语义层（拟议）发现设备/端口不存在或 `port_id` 不属于 `device_id` 时报 `W_EXTENSION_REF`（warning，§8.7） | 业务两端；用于“由业务找设备” |
| 同上 | `bearers[]` | 链路 ID 数组；**引用校验**同上（悬空链路 ID → `W_EXTENSION_REF`）；**候选承载资源关联集合** | 与 `client`/`server` 相关的候选承载资源集合，不是有序路径，也不表示已验证的实际路径；数组顺序仅用于稳定展示，不得据此推导拓扑顺序、方向或跳数；跨层支撑对（如 `wms-l3`↔`wms-access`）同列时不重复计跳；按 `forwarding_mode` 分别投影隧道/本地候选集合（§8.2、§8.4.2） |
| 同上 | `dependencies[]` | 链路 ID 数组；**引用校验**同上（悬空链路 ID → `W_EXTENSION_REF`） | 业务依赖（控制面依赖与条件性候选承载）；区分控制依赖（如 `capwap-ctrl`）与条件候选承载（如 `ac-agg`，仅隧道候选集合相关）；不表示数据路径或可达性 |
| 同上 | `wlan` | 对象：`ssid`、`ac_device_id`、`ap_device_id`、`control_link_id`、`forwarding_mode`（`tunnel`/`local`/`unknown`）、`forwarding_mode_candidates[]`、`assumed`；`ac_device_id`/`ap_device_id`/`control_link_id` 的悬空引用 → `W_EXTENSION_REF` | WLAN 业务语境；`forwarding_mode` 未知时保留 `tunnel`/`local` 两组候选集合；不把控制链路当数据路径 |
| 同上 | `network_services[]` | 可选数组；字段、类型、作用域与唯一键见 §8.7 | 关联 VPN/VRF 配置实例及其绑定网元端口；配置成立而无有效活跃证据只输出“已配置，活跃性未验证”（§8.7） |
| 同上 | `missing_evidence[]` | 字符串数组（如 `forwarding_mode_config`、`traffic_counters`） | 明确列出无法判定所需的证据 |
| `org.easytopo.capacity` | `nominal_mbps`、`active_mbps` | 非负有限数，可省略 | 标称/存活成员标称合计（Mbps）；不等于实测吞吐 |
| 同上 | `basis`、`assumed` | string / boolean | 计算依据文字说明与假设标记；缺失依据时不得推导利用率 |
| `org.easytopo.wlan` | `plane` | `control` / `data` | 区分控制面与数据面链路；控制链路不能自动当业务承载 |
| 同上 | `protocol`、`assumed` | string / boolean | 如 `CAPWAP`；假设标记 |

> 这些扩展字段目前只做结构保留（外层命名空间/对象值由标准校验检查），上表是给业务层/第三方实现的**语义约定（【拟议】）**，字段结构唯一规范来源为 §8.7；业务查询、容量计算与影响范围展示由宿主按此解释，不在标准包校验中强制执行。**“必须存在”的落地方式**：业务引用（`client`、`server`、`bearers`、`dependencies`、`wlan.*`、`network_services[].bindings` 等）的引用完整性由拟议**增强语义层**校验，悬空或归属错误的引用报 `W_EXTENSION_REF`（warning，含 pointer 与 `entity_id`），隔离该失效关联并保留基础图，冲突待确认；它**不**产生标准包的 `E_REF`，也不会让标准校验失败（§8.7 有对照表与恢复路径）。

**跨层支撑、跳数去重与方向解释（本节约定）**

1. `supports` 是层间承载声明：`wms-l3.supports=["wms-access"]` 表示 L3 关系承载在 `wms-access` 物理接入段上，不是额外一跳。`wms-access` 与 `wms-l3` 同列于 `bearers` 时对应**同一段**服务器接入，不得按数组先后计为两跳。
2. `bearers` 集合不做顺序推理：`wlan-assoc`、`ap-uplink`、`ac-agg`、`wms-access` 的 `direction` 为 `both`（`ac-agg` 仅隧道候选集合），`wms-l3` 为 `forward` 且端点固定为 `WMS-SRV-01:eth0 → CORE-01:GE0_0_10`；从 `CORE-01` 沿 `forward` 不能穿过 `wms-l3` 到达 `WMS-SRV-01`（核心→服务端只是逆着该 `forward` 方向，并非包内的正向记录），包内也没有 `CORE-01 → WMS-SRV-01` 的反向记录。
3. 因此“PDA→WMS 正向可达”与“完整回程”都未被证明；本包是保留的**证据不足反例**，正向验证所需补证清单见 §8.4.2。参考 [03-architecture.md](./03-architecture.md) §5.9.4、§5.9.7（只读参考，本册不改其内容；其方向核对以本册裁定为准）。

### 8.3 完整扩展包

以下包通过 §3 结构与引用校验（`verify_package.py` 实测 `errors=0 warnings=0`，5 网元 / 14 端口 / 8 链路；全部为假设数据）：

```json
{
  "schema_version": "1.0",
  "network_id": "warehouse-wlan-demo",
  "name": "仓储 WLAN 访问 WMS（假设案例）",
  "nodes": [
    {"id": "PDA-01", "name": "PDA-01", "tier": "access", "status": "up", "layers": ["l2"]},
    {"id": "AP-01", "name": "AP-01", "tier": "access", "status": "up", "layers": ["physical", "l2", "l3"]},
    {"id": "CORE-01", "name": "CORE-01", "tier": "core", "status": "degraded", "layers": ["physical", "l2", "l3"]},
    {"id": "AC-01", "name": "AC-01", "tier": "aggregation", "status": "degraded", "layers": ["physical", "l2", "l3"]},
    {"id": "WMS-SRV-01", "name": "WMS-SRV-01", "tier": "unknown", "status": "up", "layers": ["physical", "l2", "l3"]}
  ],
  "ports": [
    {"id": "PDA-01:WLAN0", "node_id": "PDA-01", "name": "WLAN0", "status": "up"},
    {"id": "AP-01:Radio0", "node_id": "AP-01", "name": "Radio0", "status": "up"},
    {"id": "AP-01:GE0_0_24", "node_id": "AP-01", "name": "GE0/0/24", "status": "up"},
    {"id": "AP-01:capwap0", "node_id": "AP-01", "name": "CAPWAP0", "status": "unknown"},
    {"id": "CORE-01:GE0_0_24", "node_id": "CORE-01", "name": "GE0/0/24", "status": "up"},
    {"id": "CORE-01:10GE1_0_1", "node_id": "CORE-01", "name": "10GE1/0/1", "status": "up"},
    {"id": "CORE-01:10GE1_0_2", "node_id": "CORE-01", "name": "10GE1/0/2", "status": "down"},
    {"id": "CORE-01:Eth-Trunk1", "node_id": "CORE-01", "name": "Eth-Trunk1", "status": "degraded"},
    {"id": "CORE-01:GE0_0_10", "node_id": "CORE-01", "name": "GE0/0/10", "status": "up"},
    {"id": "AC-01:10GE1_0_1", "node_id": "AC-01", "name": "10GE1/0/1", "status": "up"},
    {"id": "AC-01:10GE1_0_2", "node_id": "AC-01", "name": "10GE1/0/2", "status": "down"},
    {"id": "AC-01:Eth-Trunk1", "node_id": "AC-01", "name": "Eth-Trunk1", "status": "degraded"},
    {"id": "AC-01:capwap0", "node_id": "AC-01", "name": "CAPWAP0", "status": "unknown"},
    {"id": "WMS-SRV-01:eth0", "node_id": "WMS-SRV-01", "name": "eth0", "status": "up"}
  ],
  "links": [
    {"id": "wlan-assoc", "name": "PDA WLAN 关联", "layer": "l2", "source_port": "PDA-01:WLAN0", "target_port": "AP-01:Radio0", "direction": "both", "status": "up",
     "extensions": {"org.easytopo.evidence": {"state": "confirmed", "sides": ["a"], "sources": [{"file": "wlan_assoc_assumed.csv", "line": 2, "side": "a", "record": "PDA-01,WLAN0,AP-01,Radio0,WH-WMS,up", "assumed": true}]}}},
    {"id": "ap-uplink", "name": "AP 上联", "layer": "physical", "source_port": "AP-01:GE0_0_24", "target_port": "CORE-01:GE0_0_24", "direction": "both", "status": "up",
     "extensions": {"org.easytopo.evidence": {"state": "confirmed", "sides": ["a", "b"], "sources": [{"file": "lldp_assumed.csv", "line": 2, "side": "a", "record": "AP-01,GE0/0/24,CORE-01,GE0/0/24", "assumed": true}, {"file": "lldp_assumed.csv", "line": 3, "side": "b", "record": "CORE-01,GE0/0/24,AP-01,GE0/0/24", "assumed": true}]}}},
    {"id": "trunk-m1", "name": "Eth-Trunk1 成员 1", "layer": "physical", "source_port": "CORE-01:10GE1_0_1", "target_port": "AC-01:10GE1_0_1", "direction": "both", "status": "up",
     "extensions": {"org.easytopo.capacity": {"nominal_mbps": 10000, "assumed": true}}},
    {"id": "trunk-m2", "name": "Eth-Trunk1 成员 2", "layer": "physical", "source_port": "CORE-01:10GE1_0_2", "target_port": "AC-01:10GE1_0_2", "direction": "both", "status": "down",
     "extensions": {"org.easytopo.capacity": {"nominal_mbps": 10000, "assumed": true}, "org.easytopo.evidence": {"state": "confirmed", "sides": ["a", "b"], "sources": [{"file": "interface_status_assumed.csv", "line": 3, "side": "a", "record": "CORE-01,10GE1/0/2,down", "assumed": true}, {"file": "interface_status_assumed.csv", "line": 4, "side": "b", "record": "AC-01,10GE1/0/2,down", "assumed": true}]}}},
    {"id": "ac-agg", "name": "AC 聚合链路", "layer": "l2", "source_port": "CORE-01:Eth-Trunk1", "target_port": "AC-01:Eth-Trunk1", "direction": "both", "status": "degraded", "supports": ["trunk-m1", "trunk-m2"],
     "extensions": {"org.easytopo.capacity": {"nominal_mbps": 20000, "active_mbps": 10000, "basis": "按存活成员标称带宽求和；未采集利用率与哈希结果", "assumed": true}}},
    {"id": "capwap-ctrl", "name": "CAPWAP 控制隧道", "layer": "l3", "source_port": "AP-01:capwap0", "target_port": "AC-01:capwap0", "direction": "both", "status": "up", "supports": ["ap-uplink", "ac-agg"],
     "extensions": {"org.easytopo.wlan": {"plane": "control", "protocol": "CAPWAP", "assumed": true}}},
    {"id": "wms-access", "name": "WMS 服务器接入", "layer": "physical", "source_port": "CORE-01:GE0_0_10", "target_port": "WMS-SRV-01:eth0", "direction": "both", "status": "up"},
    {"id": "wms-l3", "name": "WMS 三层访问", "layer": "l3", "source_port": "WMS-SRV-01:eth0", "target_port": "CORE-01:GE0_0_10", "direction": "forward", "status": "up", "supports": ["wms-access"]}
  ],
  "extensions": {
    "cn.easytopo.datacom": {
      "solution": "wlan",
      "topology": "hierarchical",
      "levels": [
        {"id": "access", "name": "接入层", "order": 0, "roles": ["ap", "access"]},
        {"id": "aggregation", "name": "汇聚层", "order": 1, "roles": ["ac", "aggregation"]},
        {"id": "core", "name": "核心层", "order": 2, "roles": ["core"]}
      ]
    },
    "org.easytopo.service": {
      "assumed": true,
      "services": [
        {
          "id": "svc-wms",
          "name": "仓储 PDA 访问 WMS",
          "application": {"protocol": "https", "port": 443},
          "client": {"device_id": "PDA-01", "port_id": "PDA-01:WLAN0"},
          "server": {"device_id": "WMS-SRV-01", "port_id": "WMS-SRV-01:eth0"},
          "bearers": ["wlan-assoc", "ap-uplink", "ac-agg", "wms-access", "wms-l3"],
          "dependencies": ["capwap-ctrl", "ac-agg"],
          "wlan": {
            "ssid": "WH-WMS",
            "ac_device_id": "AC-01",
            "ap_device_id": "AP-01",
            "control_link_id": "capwap-ctrl",
            "forwarding_mode": "unknown",
            "forwarding_mode_candidates": ["tunnel", "local"],
            "assumed": true
          },
          "missing_evidence": ["forwarding_mode_config", "traffic_counters", "role_assignment_evidence"]
        }
      ]
    },
    "org.easytopo.evidence": {
      "claims": [
        {
          "id": "claim:svc-wms-forwarding",
          "subject": {"kind": "service", "id": "svc-wms"},
          "state": "candidate",
          "statement": "PDA 的 WMS 流量经 AC 隧道转发（未证实）",
          "sources": [],
          "rationale": "未采集 AC/AP 转发模式配置，不能仅凭 WLAN 关联推断；隧道转发与本地转发都可能",
          "assumed": true
        },
        {
          "id": "claim:svc-wms-impact",
          "subject": {"kind": "service", "id": "svc-wms"},
          "state": "candidate",
          "statement": "trunk-m2 中断使 ac-agg 容量从标称 20 Gbps 降为至多 10 Gbps；是否影响 WMS 业务取决于转发模式与流量",
          "sources": [],
          "rationale": "缺少流量计数器、哈希结果与转发模式证据；不能由成员中断直接断言业务中断",
          "assumed": true
        }
      ]
    }
  }
}
```

> 说明：`org.easytopo.capacity`、`org.easytopo.wlan`、`org.easytopo.service`（含可选 `network_services`）与根级 `org.easytopo.evidence.claims` 的字段结构由本册定型（【拟议】），唯一规范来源是 §8.7 与 §8.2 的字段表；当前校验器只检查命名空间与对象值，不解释其语义，因此本包实测仍是 `errors=0 warnings=0`。扩展内 `assumed:true` 是数据假设标记，不是标准字段。**业务引用“必须存在”由增强语义层（拟议）按 §8.7 校验并报 `W_EXTENSION_REF`（warning）**，不改变本包的标准校验结果；本包所有引用均存在，增强语义层对它是 0 条该警告。

> **数据包不变声明（裁定）**：本节 JSON 保持原样：`network_id="warehouse-wlan-demo"`、5 台设备 / 14 个端口 / 8 条链路；`wms-l3` 仍为 `source_port="WMS-SRV-01:eth0"`、`target_port="CORE-01:GE0_0_10"`、`direction="forward"`、`supports:["wms-access"]`；`wms-access` 仍为 `both`；未新增/删除链路、端口或证据，`svc-wms.bearers` 原数组及顺序保持。方向、候选集合与证据不足反例的解释见 §8.2、§8.4.2、§8.5、§8.6；不要用修改 JSON（反转端点、改 `both`、加虚构链路）来“修复”方向问题。

### 8.4 AC 控制/转发、承载/业务与 Eth-Trunk 影响分析

#### 8.4.1 AC 控制与转发必须分开

- `capwap-ctrl` 是 **CAPWAP 控制隧道**（`l3`，`plane:"control"`），用于 AP 与 AC 之间的控制/管理；它 `supports` `ap-uplink` 与 `ac-agg`。控制隧道存在不等于业务数据经过 AC。
- WLAN 数据转发有两种假设模式：**隧道转发**（数据经 CAPWAP 数据隧道集中到 AC，再转发到核心）或**本地转发**（AP 本地将用户流量转发到上行网络）。包中 `forwarding_mode:"unknown"`，`forwarding_mode_candidates:["tunnel","local"]`；这是候选字段，不能当作事实。
- 因此 `svc-wms.bearers` 是**候选承载资源集合**（数组顺序仅稳定展示，§8.2），不是路径：按模式投影为隧道候选集合 `{wlan-assoc, ap-uplink, ac-agg, wms-access, wms-l3}` 与本地候选集合 `{wlan-assoc, ap-uplink, wms-access, wms-l3}`；`ac-agg` 只在隧道候选集合中，`capwap-ctrl` 是控制依赖，不等于数据路径。画布/问答必须分开显示“控制面依赖”和“数据承载（候选集合）”，不得按 `bearers` 数组顺序画单向链或计跳。

#### 8.4.2 网络承载 vs 应用映射、方向语义与正向验证补证

- **“网络承载”不等于已证明路径**：标准字段可确认的只是各链路/关系自身存在与状态——`wlan-assoc`（L2，`PDA-01:WLAN0` ↔ `AP-01:Radio0`，`both`，单侧证据）、`ap-uplink`（物理，`AP-01:GE0_0_24` ↔ `CORE-01:GE0_0_24`，`both`）、`ac-agg`（L2，`CORE-01:Eth-Trunk1` ↔ `AC-01:Eth-Trunk1`，`both`，`degraded`，`supports:["trunk-m1","trunk-m2"]`）、`wms-access`（物理，`CORE-01:GE0_0_10` ↔ `WMS-SRV-01:eth0`，`both`）、`wms-l3`（L3，`WMS-SRV-01:eth0 → CORE-01:GE0_0_10`，`forward`，`supports:["wms-access"]`）。这些关系**不能**按 `bearers` 数组顺序直接拼成一条已证实的端到端路径。
- **跨层支撑与跳数去重**：`wms-l3.supports=["wms-access"]` 是同一服务器接入段上的跨层支撑，不是额外一跳；`wms-access`/`wms-l3` 同在 `bearers` 集合时不得计为两跳。`ac-agg` 仅出现在隧道候选集合中，本地候选集合不含它。
- **方向与完整性缺口（证据不足反例）**：`wms-l3` 只有 `forward`（服务端→核心）一个方向；包内没有 `CORE-01 → WMS-SRV-01` 的反向 L3/回程记录，也没有 `PDA-01 → WMS-SRV-01` 的正向三层可达性证据（路由/会话/策略/流量）。因此当前只能给出候选资源集合、依赖与缺口，**不能**得出“PDA 正向可达 WMS”或“完整回程已成立”。**禁止**通过颠倒 `wms-l3` 的 `source_port`/`target_port`、把 `direction` 改为 `both`、或新增虚构链路/邻接来消除该缺口——本包保留为证据不足反例；如要演示可正向验证的路径，必须另采证据（或另建数据包），不能改写本包。
- **正向验证需补充的证据**（补齐后再判定，不以推断代替）：
  1. `forwarding_mode_config`：确认 WLAN 数据转发是 `tunnel` 还是 `local`（决定 `ac-agg` 是否为数据承载、是否经过 AC）；
  2. 服务端侧回程方向证据：`CORE-01 → WMS-SRV-01` 的 L3 路由/VRF/子网与 ARP/ND/转发表条目，或方向明确的反向 L3 链路/记录（可证明回程的独立证据）；
  3. 客户端到服务端的正向可达性与反向回程的会话/流量证据：带方向的双向流表/会话表/抓包，覆盖 `PDA-01 ↔ AP-01 ↔ CORE-01 ↔ WMS-SRV-01` 两个方向；若隧道转发还须覆盖 `CORE-01 ↔ AC-01` 段；
  4. 策略放行证据：ACL/NAT/防火墙策略与服务端口（TCP 443）放行记录；
  5. `traffic_counters` 与 `role_assignment_evidence`：流量计数、客户端/服务端/接口角色绑定，以及采集时间与拓扑变化关联证据。
  只有上述证据齐备并经复核后，才可把相应关系升为 `confirmed` 或给出端到端方向/回程结论；缺失时结论必须停在“候选集合 + 缺口”。
- **应用映射**是 `org.easytopo.service` 里的业务声明：`svc-wms` 的客户端/服务端端点与 `https/443`，以及业务与候选承载/依赖的关联。它属于【拟议】扩展，不是标准拓扑字段；宿主可把它投影为业务叠加层或问答索引，但不能把应用映射当成链路连通性事实或端到端可达性证明。
- **R4 双向查询**：
  - 业务 → 设备：`svc-wms` → 客户端 `PDA-01:WLAN0`、服务端 `WMS-SRV-01:eth0`；候选承载资源集合的端点设备为 `PDA-01`、`AP-01`、`CORE-01`、`WMS-SRV-01`，`AC-01` 仅属隧道候选集合（条件性）；`dependencies` 区分 `capwap-ctrl`（控制依赖）与 `ac-agg`（条件候选承载）。返回的是集合与条件，不是按数组顺序的有向路径；端到端正向可达/回程结论因证据不足不输出。
  - 设备 → 业务：`AC-01` 参与 `capwap-ctrl`（控制依赖）且是 `ac-agg`（仅隧道候选）端点；`AP-01` 是 `wlan-assoc`、`ap-uplink`、`capwap-ctrl` 端点；`CORE-01` 是 `ap-uplink`、`ac-agg`、`wms-access`、`wms-l3` 端点；`WMS-SRV-01` 是服务端，涉及 `wms-access`/`wms-l3`；`PDA-01` 是客户端。

#### 8.4.3 Eth-Trunk 双 10G 成员失效：冗余、容量与业务影响

| 问题 | 已证实（来自快照） | 推断/候选（需证据） | 不得声称 |
|---|---|---|---|
| 冗余 | `trunk-m2` 状态 `down`；`ac-agg` 状态 `degraded`；`trunk-m1` 仍 `up`，聚合仍有 1 条存活成员 | 若 m1 也故障则聚合完全中断（当前未发生）；设备侧 LACP 会话状态未采集 | “Eth-Trunk 已完全中断” |
| 容量 | 成员各标称 10 Gbps（假设）；`ac-agg` 标称 20 Gbps、存活成员标称合计 10 Gbps；按“存活成员标称带宽求和”的扩展规则计算 | 实际可用吞吐取决于哈希、流量、拥塞、双工/协商；没有流量计数器与接口利用率 | “业务带宽一定只剩 10 Gbps”或“已拥塞” |
| 控制面 | `capwap-ctrl` 仍 `up`；其承载包含 `ac-agg` 与 `ap-uplink` | 控制隧道是否受瞬时丢包/切换影响未知；无 CAPWAP 统计 | “AC 脱管”或“AP 掉线” |
| 数据面（隧道转发假设） | 无转发模式证据；无流量证据；`wms-l3` 仅 `WMS-SRV-01 → CORE-01` 一个 L3 段 | 若隧道转发，隧道候选资源集合含 `ac-agg`，容量上界下降可能影响性能/新会话；正向可达性与回程仍缺证据（§8.4.2） | “WMS 业务中断”“PDA 无法访问 WMS”或“端到端路径已证实” |
| 数据面（本地转发假设） | 同上 | 若本地转发，本地候选集合为 `{wlan-assoc, ap-uplink, wms-access, wms-l3}`（不含 `ac-agg`）；`ac-agg` 故障主要影响控制/管理与其他依赖 AC 的业务；实际路径仍缺正向/回程证据 | “PDA 业务一定不受影响”或“已确认不经过 AC” |
| 影响范围 | 直接涉及链路：`trunk-m2`、`ac-agg`；关联依赖：`capwap-ctrl`；业务：`svc-wms`（候选） | 其他未声明的业务/流量未知；`AC-01` 上其他 AP 的业务未采集 | 把候选范围当确定范围 |

**结论表达（R5）**：在缺少 `forwarding_mode_config`、`traffic_counters`、`role_assignment_evidence` 时，系统只能给出“已证实：成员 2 中断、聚合劣化、存活成员 1 条、标称容量上限下降，`wms-l3` 仅为 `WMS-SRV-01 → CORE-01` 的 `forward` 段；候选：`svc-wms.bearers` 是候选承载资源集合，隧道候选集合含 `ac-agg`、本地候选集合不含 `ac-agg`，若隧道转发则可能受容量/冗余影响；未证实：PDA 到 WMS 的正向可达性、完整回程及实际业务是否受影响”。用户点击候选声明应看到 `rationale` 与 `missing_evidence`，而不是红色“中断”结论；也不得把 `bearers` 数组顺序渲染成已证实路径或跳数。

#### 8.4.4 业务引用校验：错误码、责任方、处理与恢复（拟议）

§8.2/§8.3 里写“必须存在”的业务引用，由**拟议增强语义层**按 §8.7 校验；标准校验（`topo-core`）不解释扩展内引用，标准失败仍按既有 `E_*` 拒绝整包。两层边界如下：

| 业务引用（包内 pointer 模式） | 标准校验（现行） | 增强语义层（拟议，§8.7） | `W_EXTENSION_REF` 定位 | 责任方 | 处理 | 恢复 |
|---|---|---|---|---|---|---|
| `services[].client.device_id`、`services[].server.device_id` | 仅检查扩展外层；不产生 `E_REF` | 目标网元不存在 → `W_EXTENSION_REF`（warning） | pointer `/extensions/org.easytopo.service/services/<i>/<client\|server>/device_id`；`entry` 缺失 ID；`entity_id` 为服务 ID | 扩展作者（解析器/业务声明提供者） | 隔离该端点映射，保留基础图与其它有效声明；冲突待确认 | 修正 ID 或补网元后重导/重算 |
| `services[].client.port_id`、`services[].server.port_id` | 同上 | 端口不存在，或存在但 `node_id != device_id`（归属错误）→ `W_EXTENSION_REF` | pointer `.../<client\|server>/port_id`；`entry` 端口 ID；`entity_id` 服务 ID | 扩展作者 | 隔离该端点映射；保留基础图 | 修正端口 ID 或改为该设备下的端口 |
| `services[].bearers[]`、`services[].dependencies[]` | 同上 | 链路 ID 不存在 → `W_EXTENSION_REF` | pointer `.../bearers/<m>` 或 `.../dependencies/<m>`；`entry` 链路 ID；`entity_id` 服务 ID | 扩展作者 | 从候选集合/依赖中隔离该条目（不改变“候选集合、非路径”语义）；保留基础图 | 修正链路 ID 或补链路后重导 |
| `services[].wlan.ac_device_id`、`ap_device_id`、`control_link_id` | 同上 | 设备/链路不存在或链路层/端点归属不符 → `W_EXTENSION_REF` | pointer `.../wlan/<field>`；`entry` 目标 ID；`entity_id` 服务 ID | 扩展作者 | 保留 WLAN 语境其余字段，隔离失效引用；不加“在线”结论 | 修正 ID 或补采集后重导 |
| `network_services[].bindings[].device_id`、`port_id` | 同上 | 设备/端口不存在，端口不属于 `device_id`，或绑定对象不在该服务 `scope` 内（归属错误）→ `W_EXTENSION_REF` | pointer `.../network_services/<i>/bindings/<m>/<device_id\|port_id>`；`entry` 目标 ID；`entity_id` 为 `network_services[].id` | 扩展作者 | 隔离该绑定；其余绑定保留；基础图可用；冲突待确认 | 修正绑定/作用域或补实体后重导 |
| `network_services[].id`、语义键重复 | 同上 | 不报 `W_EXTENSION_REF`（不是悬空引用）：重复 `id` 或同一语义键多条声明 → **冲突待确认**（并列展示，不选边、不合并） | — | 扩展作者 + 用户裁决 | 两条都保留并列入待确认清单 | 用户确认或改为不同 `id`/作用域 |
| 未知命名空间或形状不可识别的 `network_services` | 原样保留（外层命名空间/对象值仍受标准校验） | 不解释、不报 `W_EXTENSION_REF` | — | — | 基础图与既有校验结果不变 | 修成 §8.7 形状或改用自有命名空间 |
| 已识别扩展的引用**合法**但缺活跃证据 | 无诊断 | 不报 `W_EXTENSION_REF`；网络服务只输出“已配置，活跃性未验证”并列补采项（§8.7） | — | 采集/台账维护者 | 保留配置结论，标活跃性未验证 | 补活跃路由/接口状态/流量会话/转发模式证据 |

- **硬边界**：`W_EXTENSION_REF` 是 `warning`，**不改变**标准校验语义（不把扩展引用错误升级为 `E_REF` 或整包拒绝），也不阻止基础图打开；被隔离的关联不进入服务索引、业务查询与影响结论（03 §6.8）。
- **责任方与恢复**：扩展作者负责修包内引用；采集/台账维护者负责补缺失证据或修正台账版本/作用域（§8.7）；用户负责在待确认清单中做出冲突裁决。恢复后重新导入或显式重算，仅重算受影响部分（§8.7.4）。

### 8.5 证据缺口与界面呈现

| 数据缺口 | 包内表达 | 界面呈现（拟议） |
|---|---|---|
| 转发模式未采集 | `svc-wms.wlan.forwarding_mode:"unknown"` + `missing_evidence` + 候选 claim | 业务详情显示“转发模式：未知（隧道/本地均可能）”；数据路径按“隧道候选集合 / 本地候选集合”分别标注，不画成有序路径 |
| 方向/回程证据不足（证据不足反例） | `wms-l3` `direction:"forward"`（`WMS-SRV-01:eth0 → CORE-01:GE0_0_10`）；无 `CORE-01 → WMS-SRV-01` 反向 L3/回程记录；`missing_evidence` 仅列三项 | 链路检查器显示“仅服务端→核心 forward”；业务详情显示“PDA→WMS 正向可达性与完整回程未证实”，不显示端到端可达路径；提示 §8.4.2 补证清单 |
| 候选资源集合 vs 路径 | `svc-wms.bearers`（数组顺序仅稳定展示）与 `wms-l3.supports:["wms-access"]` | 显示“候选承载资源（集合）”；不按数组顺序画箭头/计跳；`wms-access` 与 `wms-l3` 为同一接入段的跨层支撑，合并为同一段不重复计 |
| 单侧证据 | `wlan-assoc` 的 `sides:["a"]` | 链路检查器显示“单侧证据（仅本端记录）” |
| 无流量/利用率 | `ac-agg` 容量 `basis` 写明无利用率；无 `traffic_counters` | 容量只显示“标称/存活成员合计（假设）”；不显示利用率或“拥塞” |
| 角色证据缺失 | `missing_evidence` 列 `role_assignment_evidence` | 角色/层级标“假设/未证实”，不作为结论依据 |
| 候选声明 | 根 `org.easytopo.evidence.claims[]` `state:"candidate"` | 独立“候选”列表/徽标；可展开 `rationale`；不参与“仅已证实”过滤 |
| 已证实证据 | 链路扩展 `state:"confirmed"` + `sources[]` | 可跳转原始文件行；假设来源带 `assumed` 标记 |
| 数据包保留反例 | §8.3 JSON 原值不变（5/14/8、`wms-l3` forward、`wms-access` both、`bearers` 原顺序） | 不提供“反转 `wms-l3` 方向/改 `both`/加虚构链路”的修正入口；只能提示补采证据后重导 |
| 网络服务配置≠在线（R4-AC-02，§8.7） | `org.easytopo.service.network_services[]`（VPN/VRF 实例 + 绑定网元/端口 + 来源，无有效活跃证据） | 只显示“已配置，活跃性未验证”+ 补采项（活跃路由、接口状态、流量/会话、转发模式）；不显示“业务在线/在线/活跃”；同名跨作用域分别显示、不合并 |
| 扩展业务引用失效（`W_EXTENSION_REF`） | 已识别扩展中悬空/归属错误的业务引用 | 诊断抽屉列 `code`/`pointer`/`entry`/`entity_id`（warning）；失效关联隔离并列入待确认；基础图照常可操作；`E_*` 标准校验结果不受影响 |
| 证据缺少来源却写 `confirmed` | 已识别 `org.easytopo.evidence` 中 `state:"confirmed"` 且 `sources` 缺失/为空 | `W_NO_EVIDENCE`（拟议 warning，§6.3.3）＋“无来源声明”标记；不当作已证实；**缺省证据扩展不产生任何诊断** |

### 8.6 R4/R5 验收查询路径（假设案例）

| 查询 | 入口 | 期望结果 |
|---|---|---|
| 由业务找设备 | 选 `svc-wms` | 客户端 `PDA-01:WLAN0`、服务端 `WMS-SRV-01:eth0`；候选承载资源集合（按隧道/本地分列，顺序仅稳定展示）；端点设备 `PDA-01`、`AP-01`、`CORE-01`、`WMS-SRV-01`，`AC-01` 仅隧道候选集合；依赖区分 `capwap-ctrl`（控制）与 `ac-agg`（条件候选承载）；不输出端到端有向路径 |
| 由设备找业务 | 选 `AC-01` | 关联 `capwap-ctrl`（控制依赖）与 `ac-agg`（条件候选承载，仅隧道候选集合）；不直接断言承载所有 WMS 流量 |
| 由设备找业务（其他端点） | 选 `PDA-01` / `AP-01` / `CORE-01` / `WMS-SRV-01` | `PDA-01`：客户端，`wlan-assoc` 端点；`AP-01`：`wlan-assoc`、`ap-uplink`、`capwap-ctrl` 端点；`CORE-01`：`ap-uplink`、`ac-agg`、`wms-access`、`wms-l3` 端点；`WMS-SRV-01`：服务端，`wms-access`/`wms-l3` 端点 |
| 正向可达性与回程（证据不足反例） | 请求 `PDA-01 → WMS-SRV-01` 的正向路径/完整回程 | 返回候选资源集合、`wms-l3` 仅 `WMS-SRV-01:eth0 → CORE-01:GE0_0_10` 的 `forward`、证据缺口（`missing_evidence` 三项 + 反向/回程、路由、会话、策略证据）与 §8.4.2 补证清单；明确标“未证实”，不得断言可达/回程成立，不得建议反转端点或改 `both` |
| 承载顺序/跳数 | 查看 `bearers` 或按数组顺序展开 | 不把数组顺序当路径顺序；`wms-access` 与 `wms-l3` 为同一接入段的跨层支撑，不计为两跳；`ac-agg` 仅在隧道候选集合出现 |
| 由异常找影响 | 选 `trunk-m2`（`down`） | 上层 `ac-agg`（`degraded`）、`capwap-ctrl` 依赖、`svc-wms` 候选影响；显示证据缺口与“不影响/影响未知”的条件 |
| 只看已证实 | 启用“仅已证实” | 只显示标准字段事实（成员中断、聚合劣化、存活成员、`wms-l3` 仅为 `forward` 端点事实）；候选集合与候选声明隐藏；不把候选集合显示为已证实路径 |
| 查看原文 | 点击 `wlan-assoc` 证据 | 定位 `wlan_assoc_assumed.csv:2`，显示 `assumed:true` |
| 数据缺口 | 打开业务详情 | 列出 3 项 `missing_evidence` 与方向/回程证据缺口；提示补充采集后重导，不提供改方向/改 `both`/虚构链路的“修复” |
| 网络服务（VPN/VRF，R4-AC-02，§8.7） | 查看 `network_services`（配置声明 + 绑定，无有效活跃证据） | 按作用域（网络/站点/设备/实例）归一显示；只能输出“已配置，活跃性未验证”+ 补采项；服务→设备/端口与设备/端口→服务双向可查；不得显示“业务在线” |
| 扩展引用失效 | 扩展里存在悬空/归属错误的业务引用 | 报 `W_EXTENSION_REF`（warning，含 pointer 与对象 ID），隔离失效关联、基础图可载入，列入待确认；标准校验结果不变 |

### 8.7 拟议业务语义数据契约

> **状态与唯一来源**：整节【拟议】。本节是 `org.easytopo.service`（含可选 `network_services`）、业务台账与用户知识这些**拟议业务语义格式的唯一规范来源**；字段类型、必选性、唯一键、版本范围、作用域、时间区间、冲突/失效/重算与诊断码以本节为准，01/03 只引用、不复述。现有标准信息包 v1.0、八字段 `.etplugin` 清单、wasmi 0.46 与七函数 `et_v1` ABI **原样兼容**：不新增标准必填字段、不改扩展外层校验；缺省 `network_services` 时基础图与既有校验行为不变。增强语义层、最小图草案、`easytopo` CLI 与 AI/SKILL 均为【拟议】；当前 `topo-core` 只检查扩展外层（命名空间 + 对象值）并原样保留，不解释任何 `org.easytopo.*` 语义。

**三类结论严格分开（不可互推）**

| 类别 | 事实来源 | 可以得出 | 不得声称 |
|---|---|---|---|
| 网络服务（VPN/VRF 等） | 配置声明 + 绑定 + 来源（`network_services[]`） | 已配置、绑定设备/端口、按作用域归一 | 业务在线、流量经过、端到端可达 |
| 应用业务 | 台账/人工/解析器声明与映射（`services[]`、台账 `service_mapping`） | 业务声明的端点与映射、候选承载资源集合 | 仅凭同名/同网段/配置存在断言承载该业务 |
| 可达性 | 带方向与完整回程的证据（§8.4.2） | 有方向证据的段与证据缺口 | 由配置或候选 `bearers` 推出正向可达/回程 |

#### 8.7.1 扩展字段与网络服务（`network_services`）

`org.easytopo.service` 是根级（或实体级）扩展对象；`services[]` 的字段见 §8.2 速查表，本节新增**可选** `network_services[]`：

| 字段 | 必填 | 类型/约束 | 语义 |
|---|---|---|---|
| `network_services` | 否 | 数组；元素为对象；缺省不解释（不产生任何诊断） | 仅当数组与每个元素都满足本表形状时才视为“已识别”；形状不可识别时**原样保留**、不解释、不报 `W_EXTENSION_REF` |
| `network_services[].id` | 是 | 稳定 ID（§3.7）；`network_services[]` 内**唯一**（唯一键之一） | 实例稳定键；`W_EXTENSION_REF` 的 `entity_id` 与冲突定位锚点 |
| `network_services[].kind` | 是 | `"vpn"` \| `"vrf"` | 配置实例类型 |
| `network_services[].name` | 是 | 名称规则（§3.7） | 实例名（如 `vrf-mgmt`、`vpn-corp`）；**语义键** = `(scope.kind, scope.id, kind, name)` |
| `network_services[].scope` | 是 | `{"kind": "network"\|"site"\|"device"\|"instance", "id": <稳定 ID>}` | 作用域：`network` 的 `id` 必须等于包 `network_id`；`device` 的 `id` 必须是 `/nodes` 中的网元 ID；`site` 的 `id` 是宿主台账/知识声明的站点 ID；`instance` 的 `id` 必须等于本实例 `id`。**同名不同作用域是不同对象**：不合并、不互相补足证据、不误报跨域冲突（R4-AC-02） |
| `network_services[].bindings[]` | 是 | 数组（≥1 项）；元素 `{"device_id": <网元 ID>, "port_id"?: <端口 ID>}` | 绑定的网元与可选端口：`device_id` 必须存在且落在 `scope` 内（`scope.kind=device` 时等于 `scope.id`；`site` 时属于该站点）；`port_id` 存在时必须属于 `device_id`。违反 → `W_EXTENSION_REF`（§8.7.3） |
| `network_services[].sources[]` | 否 | 数组；元素结构同 §3.11 `sources[]`（至少 `file`/`uri`/`pointer` 之一；可带 `line`/`record`/`assumed`/`sha256`） | 配置声明的来源；缺失时仍按配置声明处理，但标“来源未提供”（不伪造） |
| `network_services[].activity_evidence[]` | 否 | 数组；元素 `{"kind": "route"\|"interface_up"\|"traffic"\|"session"\|"forwarding_mode", "source": <§3.11 来源对象>, "observed_at"?: RFC 3339 UTC}` | **可核对的活跃证据**；元素须结构完整、`source` 至少含 `file`/`uri`/`pointer` 之一、且 `assumed != true` 才算**有效** |
| `network_services[].missing_evidence[]` | 否 | 字符串数组（如 `active_routes`、`interface_up`、`traffic_counters`、`forwarding_mode`） | 需补采项；缺省时宿主按“活跃路由、接口状态、流量/会话、转发模式”生成补采清单 |
| `network_services[].assumed` | 否 | boolean，默认 `false` | 假设数据标记（与 §8.2 同约定） |

**“已配置，活跃性未验证”判定（R4-AC-02，唯一允许措辞）**：配置成立 = 形状合法 + `bindings` 引用完整（无 `W_EXTENSION_REF`）+ `scope` 合法。此时若**没有一条有效的 `activity_evidence`**（字段缺省、空数组、仅 `assumed:true`、`kind` 不在枚举、或缺 `source`），宿主只能输出**“已配置，活跃性未验证”**并列出补采项；不得输出“业务在线/在线/活跃/运行中/已承载业务”。有有效活跃证据时可标“活跃性已验证（附证据来源）”，但仍不等于应用业务在线或端到端可达。配置声明只证明“已配置”，不证明活跃。

**最小有效 JSON**（完整标准包；`verify_package.py` 实测 `errors=0 warnings=0`，2 网元 / 2 端口 / 1 链路；假设数据）：

```json
{
  "schema_version": "1.0",
  "network_id": "wan-demo",
  "name": "VPN/VRF 网络服务最小样例（假设）",
  "nodes": [
    {"id": "PE-01", "name": "PE-01", "layers": ["physical", "l3"]},
    {"id": "CE-01", "name": "CE-01", "layers": ["physical", "l3"]}
  ],
  "ports": [
    {"id": "PE-01:GE0_0_1", "node_id": "PE-01", "name": "GE0/0/1", "status": "unknown"},
    {"id": "CE-01:GE0_0_1", "node_id": "CE-01", "name": "GE0/0/1", "status": "unknown"}
  ],
  "links": [
    {"id": "wan-1", "layer": "l3", "source_port": "PE-01:GE0_0_1", "target_port": "CE-01:GE0_0_1", "direction": "both"}
  ],
  "extensions": {
    "org.easytopo.service": {
      "assumed": true,
      "network_services": [
        {
          "id": "ns:vrf-mgmt",
          "kind": "vrf",
          "name": "vrf-mgmt",
          "scope": {"kind": "device", "id": "PE-01"},
          "bindings": [{"device_id": "PE-01", "port_id": "PE-01:GE0_0_1"}],
          "sources": [{"file": "pe01_config_assumed.txt", "line": 3, "record": "ip vpn-instance vrf-mgmt", "assumed": true}],
          "missing_evidence": ["active_routes", "interface_up", "traffic_counters", "forwarding_mode"]
        }
      ]
    }
  }
}
```

#### 8.7.2 业务台账与用户知识输入（宿主侧声明性输入）

业务台账与用户知识是**宿主侧**版本化、带来源的**声明性输入**：不是标准包事实、不改写采集、不写回标准包扩展。未加载时行为与现行一致（无业务映射 → 未知）。示例使用 §8.3 的 `warehouse-wlan-demo` 语境（`WMS-SRV-01` 存在于该包；冲突示例里的 `WMS-SRV-02` 仅为演示而假设存在）。

| 字段 | 必填 | 类型/约束 | 语义 |
|---|---|---|---|
| `format` | 是 | 固定 `"easytopo.ledger.v1"`（业务台账）或 `"easytopo.knowledge.v1"`（用户知识） | 版本范围：只接受这两个精确字符串；其他值拒绝加载、不猜测 |
| `version` | 是 | 非空字符串（如 `"3"`、`"4"`） | 文档版本；同一 `format` 的已发布版本内容不可变，改内容必须升版本（R4-AC-07）；旧版本保留用于重放/对照 |
| `scope` | 是 | `{"kind": "network"\|"site"\|"device"\|"instance", "id": <稳定 ID>}` | 文档级作用域；条目可写自己的 `scope`，但不得比文档作用域更宽 |
| `entries` | 是 | 数组；元素见下 | 声明条目；`entries[].id` 在文档内唯一 |
| `entries[].id` | 是 | 稳定 ID；文档内唯一 | 条目稳定键 |
| `entries[].kind` | 是 | `"service_mapping"` \| `"network_service"` \| `"rule"` | 应用业务映射 / 网络服务声明 / 自定义知识规则 |
| `entries[].scope` | 否 | 同文档 `scope` | 缺省取文档作用域；比文档更宽 → 条目无效 |
| `entries[].effective` | 否 | `{"start"?: RFC 3339 UTC, "end"?: RFC 3339 UTC}`；`end <= start` 无效 | **显式生效区间 `[start, end)` 左闭右开**（`start` 含、`end` 不含；无 `end` = 尚未失效）；缺 `start` 或整段缺失 = 生效起点未知，不得自动套用，只能在用户**显式选择**该版本时参与，并标“时间未知，需确认”（R4-AC-06） |
| `entries[].source` | 是 | `{"kind": "ledger"\|"manual"\|"knowledge"\|"parser", "author": <非空字符串>, "ledger_version"?: string, "imported_at"?: RFC 3339 UTC, "reason"?: string}` | 来源与版本；界面必须显示本次结论所用版本 |
| `entries[].service` | 是（`service_mapping`、`network_service`） | `{"id"?: 稳定 ID, "name": 名称规则}` | 业务/服务身份 |
| `entries[].endpoint` | 是（`service_mapping`） | `{"address": <非空字符串：IP/域名/URL>, "protocol"?: string, "port"?: 1–65535, "role": "client"\|"server"}` | 应用端点；冲突判定键 = `(address, protocol, port)` |
| `entries[].target` | 是（`service_mapping`） | `{"device_id": 稳定 ID, "port_id"?: 稳定 ID}` | 端点映射到的设备/端口；当前快照中不存在 → 标“未解析/未知”（**不是** `W_EXTENSION_REF`，后者只针对包内已识别扩展） |
| `entries[].network_service` | 是（`network_service`） | 对象 `{"kind": "vpn"\|"vrf", "name", "bindings[]", "sources[]"?, "activity_evidence[]"?, "missing_evidence[]"?}`（字段同 §8.7.1，作用域取条目 `scope`、`id` 取条目 `id`） | 台账声明的网络服务；与包内声明同样按作用域归一 |
| `entries[].rule` | 是（`rule`） | `{"applies_to": "role"\|"tier"\|"layout"\|"naming"\|"hint", "declares": <对象>}` | **规则只可声明识别/归一/布局/提示口径**（如角色别名、层级映射）；不得声明设备/链路状态、活跃性、可达性或“业务在线”——含此类断言的规则判为无效并被忽略，不改变任何事实 |
| `entries[].override_of`、`entries[].correction` | 否（两者同时给出） | `override_of`: 被校正条目 ID；`correction`: `{"original": <原值快照>, "value": <校正值>, "author": 非空字符串, "at": RFC 3339 UTC, "reason"?: string}` | 人工校正：**保留原值与校正值、作者、时间、原因**；`source.kind` 应为 `"manual"`；覆盖优先级（同作用域内）`manual` > `ledger` > `parser`；旧台账重新导入不覆盖同一 `override_of` 的人工校正（R4-AC-05） |

**生效、冲突、失效与重算规则**

1. **时间评估**：按快照采集时间（§3.11 `observed_at`）过滤条目：`start <= T < end` 才生效，`T` 恰等于 `end` 判为不生效；区间外标“非当时生效”并显示生效区间与所用版本；快照无采集时间 → 标“采集时间未提供/时间未知，需确认”，要求**用户显式选择**映射版本，**不得**默认当前时间或最新台账（R4-AC-06）。
2. **冲突待决**：同一端点 `(address, protocol, port)` 映射到不同 `target`（R4-AC-05）、`ledger` 与 `manual` 不一致且无校正、同一作用域内同一语义键多来源相争 → 并列展示各来源与区间，**不静默选边、不按导入顺序覆盖、不自动取最新**；不同作用域/不同域的同名对象是不同对象，既**不合并**也**不误报**为冲突。
3. **台账覆盖与原值审计**：人工校正覆盖台账映射，但保留 `correction.original`/`correction.value`/`author`/`at`/`reason` 可审计；新台账版本生效后旧版本仍可用于重放旧快照结论（R4-AC-07）；人工校正不被旧台账重导覆盖。
4. **范围隔离**：作用域越具体优先级越高（`instance`/`device` > `site` > `network`）；站点 A 的规则（v3）只作用于 A，站点 B 不受影响（R4-AC-07）。
5. **版本与重算**：修改台账/知识或人工校正后**不自动追溯改写**已保存结论；用户显式“按新版本重算”时展示新旧版本对照，并**只重算受影响部分**（按作用域、服务键、受影响业务使相关索引与结果失效；基础快照、归一索引与未受影响业务不重算）。
6. **声明 ≠ 证据、规则只可声明**：台账/知识/规则是声明性输入，不是可核对证据；只有带来源、可复验的采集/状态/流量证据（`activity_evidence[]`、§3.11 `sources[]`）才能支撑活跃性或可达性结论；规则只能声明识别与提示口径（上表 `rule` 行）。
7. **加载失败**：格式/版本不合法、重复键、超限（≤ 16 MiB、深度 ≤ 32）等加载失败保留上次已加载版本与现有结论，显示错误，不改变图与标准校验结果。

**最小有效 JSON（业务台账）**：

```json
{
  "format": "easytopo.ledger.v1",
  "version": "3",
  "scope": {"kind": "site", "id": "site-a"},
  "entries": [
    {
      "id": "map:wms:1",
      "kind": "service_mapping",
      "service": {"id": "svc-wms", "name": "仓储 PDA 访问 WMS"},
      "endpoint": {"address": "10.0.0.10", "protocol": "https", "port": 443, "role": "server"},
      "target": {"device_id": "WMS-SRV-01", "port_id": "WMS-SRV-01:eth0"},
      "effective": {"start": "2027-01-01T00:00:00Z", "end": "2027-02-01T00:00:00Z"},
      "source": {"kind": "ledger", "ledger_version": "3", "author": "netops", "imported_at": "2027-01-01T00:00:00Z"}
    }
  ]
}
```

**人工校正条目**（同一台账或知识文档中的一条 `entry`；保留原值、校正值、作者与时间）：

```json
{
  "id": "map:wms:1:manual",
  "kind": "service_mapping",
  "scope": {"kind": "site", "id": "site-a"},
  "service": {"id": "svc-wms", "name": "仓储 PDA 访问 WMS"},
  "endpoint": {"address": "10.0.0.10", "protocol": "https", "port": 443, "role": "server"},
  "target": {"device_id": "WMS-SRV-02", "port_id": "WMS-SRV-02:eth0"},
  "override_of": "map:wms:1",
  "correction": {
    "original": {"device_id": "WMS-SRV-01", "port_id": "WMS-SRV-01:eth0"},
    "value": {"device_id": "WMS-SRV-02", "port_id": "WMS-SRV-02:eth0"},
    "author": "alice",
    "at": "2027-01-02T03:00:00Z",
    "reason": "同一端点被台账映射到两台设备，人工确认为 WMS-SRV-02"
  },
  "effective": {"start": "2027-01-01T00:00:00Z"},
  "source": {"kind": "manual", "author": "alice"}
}
```

**最小有效 JSON（用户知识；站点 A 的 v3 规则只作用于站点 A）**：

```json
{
  "format": "easytopo.knowledge.v1",
  "version": "3",
  "scope": {"kind": "site", "id": "site-a"},
  "entries": [
    {
      "id": "rule:role-alias:1",
      "kind": "rule",
      "rule": {"applies_to": "role", "declares": {"核心交换机": "core"}},
      "effective": {"start": "2027-01-01T00:00:00Z"},
      "source": {"kind": "knowledge", "author": "alice", "reason": "站点 A 自定义角色别名"}
    }
  ]
}
```

#### 8.7.3 失效反例与预期结果

| 反例 | 期望结果 |
|---|---|
| `network_services[0].bindings[0].port_id` 指向不存在的 `PE-01:GE9_9_9`（下方元素示例） | 增强语义层报 `W_EXTENSION_REF`（warning）：pointer `/extensions/org.easytopo.service/network_services/0/bindings/0/port_id`、`entry: PE-01:GE9_9_9`、`entity_id: ns:vrf-bad`；隔离该绑定；基础图照常载入；标准校验仍 `errors=0`（`verify_package.py` 不解释扩展） |
| `bindings[0] = {"device_id": "PE-01", "port_id": "CE-01:GE0_0_1"}`（端口不属于该设备） | `W_EXTENSION_REF`（归属错误），同一 pointer 与 `entity_id` |
| `scope = {"kind": "device", "id": "PE-01"}` 而 `bindings` 写 `CE-01` | `W_EXTENSION_REF`（绑定不在作用域内），pointer `.../bindings/0/device_id` |
| `services[0].client.port_id`、`bearers[m]`、`wlan.control_link_id` 指向不存在的对象 | 各自字段 pointer 的 `W_EXTENSION_REF`，`entity_id` 为服务 ID（§8.4.4） |
| `network_services` 元素缺 `kind` 或类型不对（形状不可识别） | 原样保留、不解释、**不报** `W_EXTENSION_REF`；标准校验结果不变 |
| 缺省 `network_services` / 缺省 `extensions` / 只有 `services[]` | 不产生任何新诊断；`errors`/`warnings` 与未加扩展时相同 |
| 台账把同一端点映射到 `WMS-SRV-01` 与 `WMS-SRV-02`（下方冲突台账示例） | 冲突待决：并列显示两条及来源/版本；不选边；**不**产生 `W_EXTENSION_REF` |
| 规则声明 `{"link_status": "up", "service_online": true}`（下方无效规则示例） | 无效规则被忽略；不产生事实或“业务在线”结论；无诊断码 |

失效元素示例（`network_services` 的一个元素，含悬空端口引用）：

```json
{
  "id": "ns:vrf-bad",
  "kind": "vrf",
  "name": "vrf-mgmt",
  "scope": {"kind": "device", "id": "PE-01"},
  "bindings": [{"device_id": "PE-01", "port_id": "PE-01:GE9_9_9"}],
  "sources": [{"file": "pe01_config_assumed.txt", "line": 7, "record": "ip binding vpn-instance vrf-mgmt", "assumed": true}]
}
```

冲突台账示例（同一端点、两个目标设备，无人工校正）：

```json
{
  "format": "easytopo.ledger.v1",
  "version": "4",
  "scope": {"kind": "site", "id": "site-a"},
  "entries": [
    {
      "id": "map:wms:1",
      "kind": "service_mapping",
      "service": {"id": "svc-wms", "name": "仓储 PDA 访问 WMS"},
      "endpoint": {"address": "10.0.0.10", "protocol": "https", "port": 443, "role": "server"},
      "target": {"device_id": "WMS-SRV-01", "port_id": "WMS-SRV-01:eth0"},
      "effective": {"start": "2027-01-01T00:00:00Z"},
      "source": {"kind": "ledger", "ledger_version": "4", "author": "netops"}
    },
    {
      "id": "map:wms:2",
      "kind": "service_mapping",
      "service": {"id": "svc-wms", "name": "仓储 PDA 访问 WMS"},
      "endpoint": {"address": "10.0.0.10", "protocol": "https", "port": 443, "role": "server"},
      "target": {"device_id": "WMS-SRV-02", "port_id": "WMS-SRV-02:eth0"},
      "effective": {"start": "2027-01-01T00:00:00Z"},
      "source": {"kind": "ledger", "ledger_version": "4", "author": "netops"}
    }
  ]
}
```

无效规则示例（规则试图声明事实/在线状态）：

```json
{
  "id": "rule:bad:1",
  "kind": "rule",
  "rule": {"applies_to": "hint", "declares": {"link_status": "up", "service_online": true}},
  "effective": {"start": "2027-01-01T00:00:00Z"},
  "source": {"kind": "knowledge", "author": "alice"}
}
```

#### 8.7.4 验收映射与责任

| 验收 | 本节落点 | 拟议宿主行为 |
|---|---|---|
| R4-AC-02（配置不等于在线） | `network_services[]`、`scope`、`bindings`、`activity_evidence`、“已配置，活跃性未验证”判定 | 按作用域归一的服务索引；无有效活跃证据只输出“已配置，活跃性未验证”+ 补采项；同名跨作用域不合并；双向查询（服务→设备/端口，设备/端口→服务） |
| R4-AC-05（台账冲突与人工校正） | `service_mapping`、`override_of`/`correction`、规则 2–3 | 冲突并列、不静默选择；人工校正保留原值/校正值/作者/时间；旧台账重导不覆盖人工校正 |
| R4-AC-06（时间快照） | `effective` 左闭右开、缺 `start`/缺采集时间规则 1 | `[start,end)` 过滤；`T=end` 不生效；缺采集时间不猜最新、要求显式选版本；原包时间缺失行为不变 |
| R4-AC-07（自定义知识范围与版本） | `easytopo.knowledge.v1`、`version`、`scope`、规则 4–5 | 站点 A 的 v3 生效且显示版本、站点 B 不受影响；改 v4 不自动改写旧结论；显式重算显示新旧对照且只重算受影响部分 |

**责任方**：包内扩展引用错误 → 扩展作者（解析器/业务声明提供者），宿主隔离并待确认；台账/知识数据错误 → 台账维护者（升版本、修正条目）；冲突裁决与显式重算 → 用户。错误码、级别、pointer、责任方、处理与恢复的逐项对照见 §8.4.4；`W_EXTENSION_REF` 与 `W_NO_EVIDENCE` 均为【拟议】warning，增强语义、最小图草案、`easytopo` CLI 与 AI/SKILL 全部为【拟议】。

---

## 9. 现有实现、差距与迁移边界

### 9.1 项目现状证据

基线：本册以两个固定提交限定版本——提交 `4da42212af6b9724967135de6d57406a948b19ce`（写作时的 `origin/main`，产品设计与开发目标）与提交 `8dadbd767b67e88faf03d7cb9a4b23e8e3ef5723`（写作时的 `release/windows-m0` HEAD，严格落后 8 个提交）；下文出现“提交 `4da4221`”“提交 `8dadbd7`”均指这两个静态快照，不表示读者当前检出的状态。
两提交的逐文件差异经 `git diff 8dadbd7 4da4221 -- <path>` 与 `git ls-tree` 核对：① `crates/topo-plugin/`、`apps/plugin-runner/`、`plugins/`、`samples/`、`README.md`、`docs/解析插件指南.md`、`scripts/build-sample-plugin.sh` 与 `.ps1` 只在提交 `4da4221` 存在；② `contracts/information-package-1.0.schema.json`、`fixtures/invalid/manifest.json`、`fixtures/sample/campus.topo.json` 在两个提交中逐字节相同，即信息包 Schema、负例清单与 `Spec.md` §2.2 的结构校验契约一致；③ `crates/topo-core` 的校验/诊断代码一致，差异仅在 `crates/topo-core/src/datacom/vocab.rs` 与 `crates/topo-core/tests/datacom_contract.rs`（`4da4221` 扩展数通词表）；④ **`Spec.md` 并非整份一致**：`git diff 8dadbd7 4da4221 -- Spec.md` 显示仅 3 行替换，位于 §3.2（第 213 行）、§3.3（第 259 行）、§4.1（第 303 行），把执行引擎表述由 Wasmtime 改为 wasmi 0.46 / Core Wasm，其余章节（含 §2.2 结构校验）相同；⑤ 两个提交都存在但内容不同的其他被引用文件：`apps/desktop/src/pipeline.rs`（+86/−29 行，1337 → 1394 行）与 `docs/数通信息包指南.md`（+75/−11 行），故引用统一改用稳定文件路径 + 符号/章节号，不用行号锚点。因此兼容边界是“§2.2 Schema、§3.1 清单/匹配、§5 验收契约一致；§3.2/§3.3/§4.1 的引擎表述以提交 `4da4221`（wasmi 0.46）与本册 §5.2.4 为准”，不能把 `Spec.md` 整体列入一致范围。

| 事实 | 依据（可查） | 结论 |
|---|---|---|
| 标准包 v1.0 机读 Schema 已固化 | [contracts/information-package-1.0.schema.json](../../../contracts/information-package-1.0.schema.json)（1–73 行，提交 `8dadbd7` 与 `4da4221` 相同） | 本册 §3.10 与其一致；改字段需同步 |
| 严格 JSON 解码与结构/语义校验已实现 | [topo-core/src/lib.rs](../../../crates/topo-core/src/lib.rs)、[parser.rs](../../../crates/topo-core/src/parser.rs)、[validate.rs](../../../crates/topo-core/src/validate.rs) | 直接导入路径可用；`validate_bytes`/`validate_file` 为公开入口 |
| 诊断码与截断/汇总模型已实现 | [diagnostics.rs](../../../crates/topo-core/src/diagnostics.rs) | `E_*`/`W_*` 与 1,000 条详情上限、`counts_by_code`、`error_summary` 存在 |
| 负例夹具与契约测试已存在 | [fixtures/invalid/manifest.json](../../../fixtures/invalid/manifest.json)、[package_contract.rs](../../../crates/topo-core/tests/package_contract.rs) | §6.4 的负例可复现 |
| 数通语义扩展与指南已存在 | [docs/数通信息包指南.md](../../数通信息包指南.md)、[datacom.rs](../../../crates/topo-core/src/datacom.rs) | `cn.easytopo.datacom` 可用；提交 `4da4221` 的词表较 `8dadbd7` 更全（该指南文件自身两提交不同，见 §9.1 基线说明） |
| 桌面直接打开标准包并调用校验 | [apps/desktop/src/pipeline.rs](../../../apps/desktop/src/pipeline.rs)（`load_pipeline`、`load_pipeline_cancellable`；`4da4221` 另导出 `load_pipeline_bytes`）、[apps/desktop/src/cli.rs](../../../apps/desktop/src/cli.rs)（`help_text`） | `desktop --file <path>` 在两个提交都有；`pipeline.rs` 两个提交行数不同（`8dadbd7` 1337 行、`4da4221` 1394 行），故按文件+符号引用；无 `easytopo` CLI |
| 离线解析插件 `.etplugin` 已实现 | 提交 `4da4221`：`crates/topo-plugin`（`manifest.rs`、`bundle.rs`、`packager.rs`、`registry.rs`、`input.rs`、`runner.rs`、`wasm.rs`、`platform.rs`、`error.rs`、`src/bin/etplugin-pack.rs`）、`apps/plugin-runner/src/main.rs`、`apps/desktop/src/app/plugin_ui.rs`、`plugins/examples/campus-dual-table`、`samples/plugins/campus-dual-table.etplugin`、`samples/plugin-inputs/campus-dual-table`、`scripts/build-sample-plugin.sh`/`.ps1`、`docs/解析插件指南.md`、`README.md` | `4da4221` 可安装/匹配/执行/诊断/多版本；提交 `8dadbd7` 不含这些路径。[docs/M0_PLAN.md](../../M0_PLAN.md) 的“M0 明确不做”一节（Wasm 插件 ABI 等）是历史范围说明，已被提交 `4da4221` 的实现取代 |
| 提交 `4da4221` 的插件测试已存在 | `apps/plugin-runner/tests/sample_e2e.rs`、`crates/topo-plugin/tests/{manifest_bundle,input_registry,wasm_runner}.rs`、`apps/desktop/tests/plugin_flow.rs`；提交 `4da4221` 的 `docs/解析插件指南.md §7` 列出离线命令 | 插件路径有真实子进程与严格校验回归（仅提交 `4da4221`） |
| 最小图草案、进程型协议、AI 模型代理、权限/SKILL 字段、证据追溯 UI、增强语义层（服务索引/`network_services`/`W_EXTENSION_REF`）、业务台账与用户知识、`easytopo` CLI 不存在 | 提交 `8dadbd7` 与 `4da4221` 都无对应模块/字段/命令；`4da4221` 的 `apps/desktop` 只有标准包直读与插件解析界面；`topo-core` 只校验扩展外层并原样保留 `org.easytopo.*` | 全部按本册【拟议】处理，见 §4、§5.3、§5.6.2、§5.8、§7、§8.7 |
| `.etproj` 工程、差异预览/撤销更新是设计目标 | [Spec.md](../../../Spec.md) §4.3、[产品设计方案](../../../产品设计方案.md)、提交 `4da4221` 的 `README.md`“项目状态”明确 SQLite 工程文件与快照更新合并仍属设计目标 | 【已有设计】，当前未全实现 |

### 9.2 与现有实现的差距表

| 能力 | 当前 | 本册目标 | 差距/迁移动作 | 状态 |
|---|---|---|---|---|
| `.topo.json` 直读校验 | 有（topo-core + 桌面，提交 `8dadbd7` 与 `4da4221` 都有） | 保持 | 不改标准字段；继续作为唯一事实输入 | 【已实现】 |
| 数通扩展 | 有（指南 + datacom.rs，提交 `8dadbd7` 与 `4da4221` 都有） | 保持 | 新扩展不要覆盖/改写数通字段 | 【已实现】 |
| 标准包诊断 | 有 `E_*`/`W_*` 与汇总模型 | 保持 | 修正时同步 Schema 与契约测试 | 【已实现】 |
| 插件运行时错误码 | 提交 `4da4221` 有 `E_MANIFEST`/`E_INPUT`/`E_ABI`/`E_TRAP`/`E_TIMEOUT`/`E_PROCESS`/`E_LIMIT`/`E_CANCEL`/`E_PLUGIN_DIAGNOSTIC`（§6.3.2） | 保持；未来协议用通用 `P_*` 表 | 插件作者用 `P_[A-Z0-9_]+` 诊断码；不要把拟议码当现有 ABI | 插件运行时【已实现，提交 `4da4221`】；通用 `P_*`【拟议】 |
| 离线解析插件 `.etplugin` | 提交 `4da4221` 已实现（§5.2）；提交 `8dadbd7` 无 | 在 `8dadbd7` 快照上合入 `4da4221` 的实现后即可使用；保持 v1.0 兼容 | 合并 `crates/topo-plugin`、`apps/plugin-runner`、插件界面、`samples/`、`scripts/`；不新增第二套清单 | 【已实现（提交 `4da4221`）】 |
| 插件多版本/回滚/禁用 | 提交 `4da4221` 的 `registry.rs` 已实现；提交 `8dadbd7` 无 | 保持 | 合入后按 §5.2.3 行为回归 | 【已实现（提交 `4da4221`）】 |
| 插件输出严格校验 | 提交 `4da4221` 的 `sample_e2e.rs`/`plugin_flow.rs` 已覆盖 | 保持（同一 `topo-core`） | 新插件必须过 `validate_bytes` 与黄金包比较 | 【已实现（提交 `4da4221`）】 |
| 独立校验/预览/追溯 CLI | 独立校验 CLI `easytopo package check`（D0 可用，§5.6.2）；预览/追溯 CLI 无 | §5.6 命令 | 第三方/宿主按表实现其余命令；预览/追溯前先以文档脚本替代 | 校验 CLI【D0 可用】；预览/追溯 CLI【拟议】 |
| 证据扩展与追溯 UI | 无（扩展数据可存，UI 无） | `org.easytopo.evidence` + 检查器跳转 | 先约定字段；检查器跳转待实现 | 【拟议】 |
| 最小图草案 + 宿主展开 | 无（直接打开会 `E_SCHEMA`） | §4 规则 | 只在未来宿主展开路径接受；不改变 `.topo.json` 校验 | 【拟议】 |
| 进程型解析器（任意语言） | 无 | §5.3 候选设计 | 需先按 §5.8 立项、定协议、做隔离评审 | 【拟议】（不是 v1.0 插件） |
| 模型代理 + SKILL + 权限声明 | 无 | §7 | 宿主实现配置、代理、schema 校验、脱敏；须新协议版本承载 | 【拟议】（不在 v1.0 `.etplugin`） |
| 业务/容量/WLAN 扩展 | 无（校验器只保留扩展外层） | §8 示例字段（格式唯一来源 §8.7） | 语义由宿主/业务层实现 | 【拟议】 |
| 网络服务 `network_services`（VPN/VRF）与“已配置，活跃性未验证” | 无（`org.easytopo.service` 仅原样保留） | §8.7.1 字段、作用域、活跃证据判定；R4-AC-02 | 增强语义层实现服务索引；缺省不改变基础图与既有校验 | 【拟议】 |
| 业务台账/用户知识（版本、`[start,end)`、冲突、人工校正、重算） | 无 | §8.7.2 宿主侧声明性输入格式；R4-AC-05/06/07 | 宿主实现加载、时间/作用域评估、冲突待决与受影响重算（03 §6） | 【拟议】 |
| 增强语义层 `W_EXTENSION_REF`/`W_NO_EVIDENCE` | 无（`topo-core` 不解释扩展） | §8.4.4、§8.7、§6.3.3 | 只隔离失效业务引用、保留基础图；标准失败仍 `E_*`；未知扩展原样保留 | 【拟议】 |
| 跨包合并/别名 | 无 | §3.9 规则 | 需宿主合并器与 UI；不得按端口对去重 | 【拟议】 |
| 性能与取消 | 提交 `8dadbd7` 与 `4da4221` 都有 `topo-bench` 与 `E_CANCEL`；`4da4221` 的插件运行器另有 fuel/墙钟/取消 500 ms/1 GiB 预算（§5.2.4） | 插件运行继续沿用同一预算；大输入流式处理 | 进程型/大输入性能待实测；D50 取消反馈实测 | 插件运行时预算【已实现，提交 `4da4221`】；进程型【待验证】 |

### 9.3 迁移与兼容边界（硬规则）

1. **既有样本不变**：`fixtures/sample/*.topo.json`、`fixtures/bench/*.topo.json` 与 `Spec.md §2.1` 样本必须继续通过校验；本册不得引入使其失效的必填字段。
2. **直接路径只认标准包**：`.topo.json` 必须满足 §3；草案只经未来宿主展开器处理（当前不存在）。不要把 `draft_version` 写进 `.topo.json`。
3. **扩展只增不改**：新语义放扩展命名空间；已注册 `cn.easytopo.datacom` 字段含义不因本册改变。
4. **唯一插件规范**：v1.0 只有 `.etplugin`（8 字段清单 + `et_v1` ABI）。不要要求作者迁移到第二套清单，也不要把 §5.3/§7 的字段（`parser.json`、`entry`、`permissions`、`skill`、`ai_proxy` 等）写进 v1.0 清单——未知字段立即 `E_MANIFEST`。未来能力按 §5.8 以新协议版本协商。
5. **不要求解析器实现 AI**：v1.0 `.etplugin` 没有 AI 或权限字段，纯代码插件是完整的一等公民；未来若提供受限模型能力，也必须保持离线默认与降级（§7.7）。
6. **未实现不冒充**：`easytopo ...` 命令、草案展开、进程型协议、证据追溯/候选 UI、模型配置界面在实现前一律标【拟议】；对外演示只能使用 §1 的文档脚本、提交 `4da4221` 已有的 `.etplugin` 入口（§5.2.5）与桌面直读。
7. **跨包合并不自动猜测**：不同 `network_id` 不合并；同 ID 冲突需显式解决；不同链路 ID 不按端口对去重。
8. **两个提交之间的引用规则**：凡引用只在提交 `4da4221` 存在的源码/文档，必须同时写明基线 SHA、相对路径与符号，不写成提交 `8dadbd7` 中不存在文件的 Markdown 链接；把 `4da4221` 合入 `8dadbd7` 的树后，这些引用才可转为普通链接。

---

## 10. 测试矩阵、交付检查与验收

### 10.1 解析器测试矩阵

| 编号 | 层/主题 | 输入或操作 | 期望 | 现有/建议夹具 | 状态 |
|---|---|---|---|---|---|
| T01 | 结构-正向 | R1 合成 LLDP CSV | 2 网元/2 端口/1 链路、双向证据、幂等 | §1 脚本 + `test_lldp.py` | 【已实现】可运行 |
| T02 | 结构-重复 | 同一 CSV 追加重复对向行 | 仍 1 链路；证据 4 条 | `test_lldp.py` | 【已实现】可运行 |
| T03 | 结构-并行 | 追加另一组端口对 | 2 条链路、4 端口、ID 不同 | `test_lldp.py` | 【已实现】可运行 |
| T04 | 引用-悬空 | 改 `target_port` 为不存在 ID | `E_REF`，`/links/0/target_port`，`entry` 缺失 ID | `test_lldp.py` + 仓库 `missing-endpoint.json` | 【已实现】 |
| T05 | 编码 | BOM / 非法 UTF-8 / 多根 / 重复键 / `1e400` | `E_JSON` 或 `E_DUP`，定位字节/字段 | 仓库 `bom.bin`、`invalid-utf8.bin`、`multiple-roots.json`、`duplicate-key.json`、`number-overflow.json` | 【已实现】 |
| T06 | 版本 | `schema_version:"2.0"` | `E_VERSION` 优先，`/schema_version` | 仓库 `unknown-version.json` | 【已实现】 |
| T07 | 字段 | 未知根字段 `vendor`；非法枚举；ID 末尾 LF；扩展命名空间末尾 LF | `E_SCHEMA` 对应 pointer | 仓库 `unknown-field.json`、`invalid-layer.json`、`entity-id-trailing-lf.json`、`extension-namespace-trailing-lf.json` | 【已实现】 |
| T08 | 引用/组/层 | 组环、组深 >32、支撑反向、同端口自连、节点缺层 | `E_GROUP`/`E_LAYER`/`E_ENDPOINT` 对应 pointer | 仓库 `group-cycle.json`、`reverse-support.json`、`same-port-self-loop.json` | 【已实现】 |
| T09 | 告警 | 同设备不同口回环、孤点、重合坐标 | `W_LOOP`/`W_ISOLATED`/`W_COINCIDENT`，仍可打开 | 仓库契约测试（`loops_isolated_nodes_and_coincident_positions_warn_without_errors`） | 【已实现】 |
| T10 | 限额/取消 | 超 256 MiB、深度 65、实体超限；中途取消 | `E_LIMIT`/`E_CANCEL`；不截断提交 | 仓库 `package_contract.rs`（limits/cancellation） | 【已实现】 |
| T11 | 空包 | `nodes/ports/links` 为空数组 | 合法空快照 | 仓库 `zero_node_package_and_defaults_are_valid` | 【已实现】 |
| T12 | 数通扩展 | 三份样例（branch-ha/evpn-fabric/provider-wan） | 校验通过；语义归一；非法字段只产生语义问题 | 仓库 `fixtures/sample/*.topo.json`、[指南](../../数通信息包指南.md) | 【已实现】 |
| T13 | 业务/容量扩展 | §8 假设包（`warehouse-wlan-demo`，5/14/8） | 结构校验通过；语义由业务层按 §8.2/§8.4/§8.5/§8.6/§8.7 解释：`bearers` 为候选资源集合（顺序仅稳定展示）、`wms-l3` 仅服务端→核心 `forward`、正向可达/回程为证据不足反例（当前不解释） | 本册 §8.3 | 结构可校验；语义【拟议】 |
| T14 | 插件匹配与登记 | 多候选、零候选、同 `id`+版本不同内容、升级/回退/禁用、清单 8 字段与非法匹配名 | 按 §5.2.2–§5.2.3 选择/拒绝；不自动切换；`E_MANIFEST` | 提交 `4da4221`：`crates/topo-plugin/tests/manifest_bundle.rs`、`input_registry.rs`；界面逻辑 `plugin_ui.rs` | 【已实现】（提交 `4da4221`；提交 `8dadbd7` 无） |
| T15 | 插件执行与 ABI | 双表/dump、BOM、trap、未知返回码、诊断、`P_INVALID` 负例、非法导入/导出/内存上限 | 1/2/4 → `E_PLUGIN_DIAGNOSTIC`；trap → `E_TRAP`；输出过 `topo-core`；丢弃暂存 | 提交 `4da4221`：`apps/plugin-runner/tests/sample_e2e.rs`、`crates/topo-plugin/tests/wasm_runner.rs`、`apps/desktop/tests/plugin_flow.rs` | 【已实现】（提交 `4da4221`；提交 `8dadbd7` 无） |
| T16 | 插件资源/取消 | 死循环、超时、超输出、运行中取消 500 ms 宽限、子进程 1 GiB 预算 | 有界终止；`E_TIMEOUT`/`E_CANCEL`/`E_LIMIT`；旧图保留 | 提交 `4da4221`：`sample_e2e.rs`（超时/取消）、`wasm_runner.rs`（限额）；对齐 Spec A04 | 【已实现】（提交 `4da4221`）；跨平台内存监护实测【待验证】 |
| T17 | 草案展开（拟议） | §4.2 草案；重复 ID/缺设备/缺端点/孤立设备；省略 `id` 的派生与碰撞；`forward` 反向；`both` 的 `from=B,to=A` 端点互换反例 | 展开后通过校验；`W_DRAFT_DEFAULT_LAYER` 仅孤立设备触发；派生 ID 复算与 §4.3.1 示例一致；诊断按 §4.3.2 回映：端点按实际来源映射（`both` 的 `from=B,to=A`、`A<B` 时 `source_port→/to`、`target_port→/from`；`forward` 原样保留 `source→/from`、`target→/to`）、多来源逐条映射、无法定位给 `unmapped_reason`；派生 ID 碰撞仅在草案层报一次 `E_DUP`，标准复验不重复上报；标准复验层可达结构错误（如显式 `layers: []` 的 `E_SCHEMA`）可正常回映 | 无（当前直接打开会 `E_SCHEMA`）；示例以 §4.3.1/§4.3.2 表为准 | 【拟议】 |
| T18 | AI-候选（拟议） | 模型输出 `confirmed`/伪造证据/非 JSON/超时/离线 | `P_AI_INVALID`/`P_AI_UNAVAILABLE`；只落 candidate；可降级 | §7.9 用例 | 【拟议】（v1.0 `.etplugin` 无 AI 能力） |
| T19 | 隐私（拟议） | job/包/日志/配置扫描 Key、口令 | 不出现密钥明文 | §7.9 | 【拟议】 |
| T20 | 性能 | 大输入流式、进度单调、取消反馈、输出上限 | 预算内完成或明确失败；不静默丢数据 | 建议按 D50 规模另建；插件运行器预算见 §5.2.4 | 【待验证】 |
| T21 | 兼容回归 | 把提交 `4da4221` 的插件路径合入 `8dadbd7` 的树后重跑 T14–T16；§1 LLDP 示例与 §8 假设包仍过校验 | 旧样本、旧插件清单语义不变；缺省 `network_services`/证据扩展时 `errors`/`warnings` 不变 | 提交 `4da4221` 既有测试 + §1/§8 脚本 | 兼容目标【拟议】 |
| T22 | 网络服务与业务语义（拟议） | §8.7.1 最小包、§8.7.3 悬空/归属错误/冲突/无效规则反例 | 标准校验 `errors=0`；无有效活跃证据只输出“已配置，活跃性未验证”；悬空/归属错误引用报 `W_EXTENSION_REF`（含 pointer/`entity_id`）并隔离；同名跨作用域不合并；形状不可识别原样保留不报该码 | §8.7 的 JSON 示例（标准包可用 `verify_package.py` 校验） | 标准包可校验；增强语义【拟议】 |
| T23 | 台账/用户知识时间与版本（拟议） | §8.7.2 台账/校正/知识示例；`T1<T2`、`T1=end`、快照无 `observed_at`、站点 A/B | `[start,end)` 左闭右开；区间外“非当时生效”；无采集时间不猜最新、要求显式选版本；冲突待决；人工校正保留原值/校正值/作者/时间；v4 不自动改写旧结论、显式重算只重算受影响部分 | §8.7.2 示例（拟议夹具待建） | 【拟议】 |
| T24 | CLI 契约（D0 仅 `package check` 可用，其余拟议） | `easytopo package check --json/--strict`、`package trace`、`parser test --fixtures`、`parser run` 九码 | `--json` 单文档、截断 1,000 条且计数精确；`--strict` 只改 `ok`/退出码；输入 `E_IO` 退出 2；`parser run` 按 §5.6.2 映射（含输出校验 `E_CANCEL`>`E_LIMIT`>`E_ABI`） | `apps/easytopo/tests/package_check.rs`（D0 `package check`）；其余无夹具 | `package check`【D0 可用】；`package trace`/`parser test --fixtures`/`parser run` 九码【拟议】 |

### 10.2 宿主交互测试

| 用例 | 操作 | 期望 |
|---|---|---|
| 空态 | 无工程启动；零候选导入；零网元包 | 导入页；列出缺失文件；空快照可打开且更新需确认 |
| 多候选 | 两个包匹配同一输入 | 按 id 排序展示；选择后才运行；取消不运行 |
| 同 id 版本 | 安装同版本同摘要 / 不同摘要 / 新版本 | 复用 / 拒绝 / 保留旧版可回滚 |
| 失败保留 | 解析器崩溃、超时、输出无效、校验失败 | 旧工程可操作；诊断可读；暂存丢弃 |
| 取消 | 运行中取消、取消后立刻打开另一任务 | 旧结果不提交；迟到结果失效 |
| 更新差异 | 同 `network_id` 改端点/删设备/改 network_id | 预览新增/删除/修改/冲突；跨网络只能新建；应用可撤销 |
| 证据追溯 | 点击诊断/链路证据 | 定位到 `file:line` 与原始记录；候选/已证实样式不同 |
| 大图性能 | 大输入/大图解析与预览 | 进度与取消可用；简化项有说明；真实数量可查 |
| AI 降级 | 关闭模型/断网/超时/返回非法 | 规则结果可提交或明确失败；不伪造；缺口可见 |

### 10.3 交付检查清单

**解析器作者**

- [ ] 输出是标准包 v1.0，UTF-8 无 BOM、单根值、无重复键、有限数；草案（§4，拟议）不属于 v1.0 `.etplugin` 输出。
- [ ] 设备/端口/链路 ID 稳定、合法、唯一；重复运行字节一致或语义幂等；并行链路不合并。
- [ ] 方向、层、支撑方向、组森林、状态/缺省符合 §3；缺失用省略或 `unknown`，不猜。
- [ ] 失败时保留上一份有效输出；宿主任务失败不提交暂存。
- [ ] 提供正向夹具 + 负向夹具（至少覆盖 T01–T08 中与你的解析器相关的项）与期望诊断码/pointer。
- [ ] 扩展使用反向域名命名空间；不把厂商字段写进标准对象。
- [ ] `.etplugin`：清单恰好 8 个字段（§5.2.2）、`match_any` 准确、模块只导出 `memory` 与 `() -> i32` 的 `parse`、只导入 `et_v1` 七项、声明 ≤4,096 页的内存最大值；`parse()` 返回 0–4；`emit` 分块拼接为单份标准包；进度单调；在条目/分块边界检查 `cancelled()` 与宿主负返回。
- [ ] 不依赖 v1.0 不存在的字段：不得在清单写 `permissions`/`skill`/`ai_proxy`/`runtime`/`entry`（`E_MANIFEST`）；不得尝试网络、WASI 或宿主文件系统；不要打印或保存宿主密钥。
- [ ] 提供 README：输入格式、匹配文件名、限制、构建方式、示例、已知缺口。
- [ ] 回归可离线运行；不依赖网络、私有 SDK、未声明依赖。

**宿主/工具实现者**

- [ ] 标准包校验复用 topo-core 语义与错误码；版本优先；错误收集/截断/汇总符合 §6.2。
- [ ] 提交边界：校验/差异/首帧准备成功后才切换；失败保留旧工程与旧图。
- [ ] `.etplugin`：安装只校验登记不执行；同 id+version 摘要冲突拒绝（`E_MANIFEST`）；多候选不静默切换；运行锁定启动时版本；Wasm 校验按 §5.2.4 重做（不信任打包器）。
- [ ] 插件运行器：私有任务目录、`request.json`/`output.json`/`result.json` 内部协议、取消宽限 500 ms、120 s 超时、fuel/调用/读取/输出/诊断限额、子进程 1 GiB 预算、输出再过 `topo-core`；进程型协议（§5.3）只在立项后单列。
- [ ] 模型代理（拟议，§7）：密钥只在宿主；权限/限额/脱敏/输出 schema/证据引用校验；离线默认与降级；不得提前写入 v1.0 清单或 ABI。
- [ ] 诊断可定位到 pointer/entry/行号；证据可追溯到原文；候选与已证实 UI 区分（证据/候选 UI 为拟议）。
- [x] `package check`（D0 可用）按 §5.6.2 实现并验证：`--json` 单文档输出、1,000 条截断与精确计数、`--strict` 只改 `ok`/退出码、输入 `E_IO` 退出 2（`apps/easytopo/tests/package_check.rs`）。
- [ ] 其余拟议命令按 §5.6.2 实现并保持退出码一致：`parser run` 按九码映射（输出校验失败顶层 `E_CANCEL` > `E_LIMIT` > `E_ABI`）；命令名只用 `easytopo package trace` 与 `easytopo parser test --fixtures`；未实现前不得对外宣称。
- [ ] 增强语义层（拟议）只解释已识别扩展：悬空/归属错误业务引用报 `W_EXTENSION_REF`（warning，带 pointer 与 `entity_id`）并隔离失效关联、保留基础图、冲突待确认；标准失败仍 `E_*`；未知扩展与形状不可识别原样保留；`W_NO_EVIDENCE` 仅在显式 `state:"confirmed"` 且无 `sources` 时触发；`network_services` 配置成立而无有效活跃证据只输出“已配置，活跃性未验证”（§8.7）。
- [ ] 台账/用户知识（拟议，宿主侧）按 §8.7.2 实现：版本不可变、生效区间左闭右开、缺时间不猜最新、冲突待决、人工校正保留原值与校正值并可审计、显式重算只重算受影响部分；规则只可声明识别口径。
- [ ] 未来能力按 §5.8 走新协议版本协商：不改 v1.0 清单/ABI 语义，不引入第二套并行插件规范。

### 10.4 需求 R1–R7 对照

| 需求 | 验收证据 | 状态 |
|---|---|---|
| R1 首次接入与预览 | §1 合成 CSV + 完整脚本 + 期望 JSON + 离线校验/断言；§1.6 必测变体（§1.6.1–§1.6.6）；§1.7 预览/安装步骤；§1.8 对照；§5.2.5 `.etplugin` 最短步骤 | 示例可运行；提交 `4da4221` 插件入口可运行（§5.2.5）；CLI【拟议】 |
| R2 包校验/扩展/兼容 | §3 完整字段表与 Schema；§3.8 编码/空值/重复/限额；§3.11 证据；§3.12 扩展演进；§5.2 插件清单/ABI；§6 错误码与负例；§3.15 迁移表 | 标准包【已实现】；`.etplugin` 运行时【已实现，提交 `4da4221`】；新扩展【拟议】 |
| R3 数据归一与可追溯拓扑 | §1.2–§1.6 归一与证据；§3.9 稳定 ID/幂等/去重；§3.13 投影与不完整展示 | 标准包部分【已实现】；跨包/证据 UI【拟议】 |
| R4 方案及业务双向查询 | §8 假设案例：`svc-wms` 与设备/候选承载资源集合/依赖双向（集合顺序仅稳定展示；正向/回程证据不足见 §8.4.2、§8.6）；§3.14 渐进扩展；§8.7 网络服务（`network_services`，配置≠在线）、台账/用户知识（版本/时间/冲突/校正/重算）与 `W_EXTENSION_REF` | 扩展语义【拟议】；标准包校验【已实现】 |
| R5 异常影响 | §8.4 Eth-Trunk 成员失效的冗余/容量/业务影响；候选与已证实分离；方向/回程为证据不足反例；§8.5 缺口呈现 | 【拟议】示例可校验 |
| R6 AI 与权限 | §7 配置/代理/SKILL/结构化输出/降级/权限/隐私；§7.9 验收用例；§5.2.4 现有插件隔离边界 | 现有插件隔离【已实现，提交 `4da4221`】；AI/权限声明【拟议】 |
| R7 性能与恢复 | §5.2.4 插件燃料/墙钟/取消/1 GiB 预算；§5.3 后续选项；§5.5 状态与性能；§10 测试矩阵；既有 M0 性能/取消基础 | 标准包/插件运行时【已实现，提交 `4da4221`】；进程型/大输入【待验证】 |

---

## 11. 关键决策、未决问题与待验证

### 11.1 关键决策（补充 §0.3）

| 编号 | 决策 | 取舍 |
|---|---|---|
| D10 | 标准包与草案分离：草案只在未来宿主展开路径展开 | 降低编写成本，但不污染直接文件入口；代价是两套输入形状，需要宿主映射错误 pointer |
| D11 | 插件诊断用 `P_`，输出包诊断用 `E_*`/`W_*` | 能区分“解析过程/协议错”和“输出事实错”；代价是两套表与映射规则 |
| D12 | （后续选项）进程型解析器若立项，使用 argv + JSONL 控制通道 + 文件输出，而非 HTTP/自定义 RPC | 语言无关、离线、易测试；代价是需处理管道阻塞/取消/退出码细节；**不是** v1.0 插件协议 |
| D13 | 模型只回候选声明，证据引用由宿主校验 | 防伪造/越权；代价是模型能力受限，需解析器把候选映射进扩展 |
| D14 | 证据/业务/容量/别名使用共享扩展命名空间约定 | 互通且不破坏标准字段；代价是扩展 schema 需要版本管理，当前仅本册约定 |
| D15 | v1.0 插件用 Core Wasm（wasmi 0.46）强隔离；未来原生进程选项不做“强沙箱”承诺 | 诚实面对平台差异；代价是进程型选项需要用户信任与后续 OS 沙箱验证 |
| D16 | v1.0 只保留 `.etplugin` 一套插件规范；未来能力（AI/SKILL、权限、进程型、草案）一律走 §5.8 新协议版本协商 | 避免两套互相冲突的插件清单；代价是能力扩展更慢、需评审 |
| D17 | 业务语义格式（`org.easytopo.service` 含 `network_services`、台账/用户知识、`W_EXTENSION_REF`）只在 §8.7 定型；标准校验不动，增强语义层只隔离失效业务引用、保留基础图；“已配置”与“在线/可达”严格分开 | 既有 v1.0 标准包、8 字段清单、wasmi 0.46 与七函数 ABI 原样兼容；代价是两层诊断与宿主侧版本/时间评估仍需实现（03 §6） |
| D18 | 草案省略 `id` 的派生用长度前缀 + 版本标签的确定性哈希（§4.3.1），`both` 按无序端点归约、`forward` 保持源宿；标准 pointer 按 `(kind,id)` 回映草案（§4.3.2） | 可复算、顺序无关、不靠下标；代价是碰撞只能报 `E_DUP` 要求显式 `id`，且回映多来源字段需来源索引 |

### 11.2 未决问题与待验证

| 事项 | 当前处理 | 需要验证/决定 |
|---|---|---|
| 未来能力协商与协议版本号 | 仅 §5.8 路径，尚无立项 | 是否立项 AI/SKILL、权限声明或进程型解析器；新协议版本号与清单承载形式；安全与兼容评审 |
| 进程型解析器隔离强度（若立项） | 候选约束：任务目录/环境/超时/资源 + 用户信任；强隔离已有 v1.0 Wasm 路径 | macOS/Windows/Linux 沙箱可用性、越界检测与误杀率；是否默认拒绝原生包 |
| v1.0 插件隔离边界的目标平台验证 | 已实现 wasmi + 子进程 1 GiB 预算（§5.2.4）；发布封装按平台强制 | Windows Job Object、macOS 采样监护、Linux `RLIMIT_AS` 的实机结果与误杀率；是否需要 OS 级文件沙箱、签名分发或在线市场 |
| 草案展开的指针映射 | 规则已在 §4.3.2 定型（显式/省略生成/多来源/无法定位；按 `(kind,id)` 回映，不按下标） | 是否立项草案展开器；实现需按 §4.3.1 的复算示例与 §4.3.2 的回映表做一致性测试；当前无展开器 |
| AI 代理协议与适配器 | 全部拟议（§7），不在 v1.0 `.etplugin` | 是否立项；不同供应商结构化输出差异、429/超时重试策略、离线模型（本地端点）支持 |
| 业务语义格式与增强语义层 | 格式已在 §8.7 定型（`org.easytopo.service` 含 `network_services`、台账/知识、生效区间、`W_EXTENSION_REF`/`W_NO_EVIDENCE` 为拟议 warning）；标准校验不动，未知扩展原样保留 | 是否立项增强语义层与服务索引；同一作用域内多来源同名冲突的裁决顺序与界面交互；独立 schema 文件与版本号冻结时点；与 03 §6 的宿主评估实现对齐 |
| 网络服务“活跃性”证据门槛 | §8.7.1 的 `activity_evidence` 有效性与“已配置，活跃性未验证”措辞已定 | 不同设备可采集的活跃证据类型（路由/接口/流量/会话/转发模式）与采集时间关联；证据缺口的补采项文案 |
| CLI（`easytopo`） | §5.6.2 定型命令名、`--json` 通道、`--strict`、退出码与 `parser run` 九码映射；D0 仅 `package check` 可用（源码运行，见 §5.6.2），其余拟议且无独立发布包 | 是否实现/分发其余独立 CLI；`E_PLUGIN_DIAGNOSTIC` 的 `parse()` 返回码目前只能靠消息文本区分，若实现需评估结构化暴露 |
| 跨包合并/别名 | §3.9 规则 | 多采集器合并的 UI 流程、冲突优先级、别名信任与审计 |
| 证据时间与时钟 | `observed_at` 可选 | 时区/时钟偏差、采集器时间不可信时的展示；是否加 `ingested_at`（宿主侧） |
| 大输入性能 | 流式与限额（v1.0 运行器上限见 §5.2.4） | D50 级输入下插件内存/时间、进度粒度、取消 100 ms 反馈实测 |
| 解析器/SDK | 无官方 SDK；示例插件即最佳参考（提交 `4da4221` 的 `docs/解析插件指南.md §8`） | 是否需要最小验证库（非必须）；避免“SDK 即唯一入口” |
| Schema 与校验器双维护 | 本册 + contracts 文件（提交 `8dadbd7` 与 `4da4221` 相同） | 如何自动校验两者一致、生成测试；参考校验器与 topo-core 的差异清单 |
| 隐私/外发同意 UX（拟议） | 配置 `allow_external`，默认关闭 | 首次外发提示文案、数据分类、审计日志留存与清理 |
| 证据/候选 UI | 规则已定，尚无实现 | 候选边样式、过滤、接受/拒绝操作与撤销；候选是否参与搜索排序 |

---

## 附录 A 参考校验器完整源码（`verify_package.py`）

> 仅用 Python 3 标准库；这是文档参考实现，不是 EasyTopo 官方运行时。官方校验以 [topo-core](../../../crates/topo-core/src/lib.rs) 为准。保存为 `verify_package.py` 后按 §1.5 使用。

```python
#!/usr/bin/env python3
"""EasyTopo 标准信息包 v1.0 的离线参考校验器（仅用 Python 3 标准库）。

这是文档自带的参考实现，不是 EasyTopo 官方运行时；官方校验以 topo-core 的
validate_bytes / validate_file 为准。每个诊断输出一行 JSON 到 stdout，
摘要输出到 stderr；存在 error 时退出码为 1。
"""
import json
import math
import re
import sys
import unicodedata

MAX_BYTES = 256 * 1024 * 1024
MAX_ENTITIES = 2_000_000
MAX_DEPTH = 64
ID_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._:-]*$")
EXT_RE = re.compile(r"^[a-z][a-z0-9-]*(\.[a-z][a-z0-9-]*)+$")
LAYERS = ("physical", "l2", "l3")
STATUS = ("up", "down", "degraded", "unknown")
TIER = ("core", "aggregation", "access", "unknown")
DIRECTION = ("forward", "both")
ROOT_KEYS = {"schema_version", "network_id", "name", "groups", "nodes", "ports", "links", "extensions"}
GROUP_KEYS = {"id", "name", "parent_id", "extensions"}
NODE_KEYS = {"id", "name", "tier", "layers", "status", "group_id", "position", "extensions"}
PORT_KEYS = {"id", "node_id", "name", "status", "extensions"}
LINK_KEYS = {"id", "name", "layer", "source_port", "target_port", "direction", "status", "supports", "extensions"}


class Bad(Exception):
    pass


class DuplicateKey(Bad):
    def __init__(self, key):
        super().__init__(key)
        self.key = key


def pairs_hook(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise DuplicateKey(key)
        obj[key] = value
    return obj


def finite_float(text):
    value = float(text)
    if not math.isfinite(value):
        raise Bad(f"number {text!r} is not a finite f64")
    return value


def esc(token):
    return str(token).replace("~", "~0").replace("/", "~1")


def name_ok(text):
    return (isinstance(text, str) and text.strip() != "" and len(text) <= 256
            and not any(unicodedata.category(ch) == "Cc" for ch in text))


class Checker:
    def __init__(self):
        self.records, self.errors, self.warnings = [], 0, 0

    def add(self, severity, code, message, pointer=None, entry=None, line=None, entity_id=None):
        record = {"severity": severity, "code": code, "message": message}
        for key, value in (("pointer", pointer), ("entry", entry), ("line", line), ("entity_id", entity_id)):
            if value is not None:
                record[key] = value
        self.records.append(record)
        self.errors += severity == "error"
        self.warnings += severity == "warning"

    def err(self, code, message, pointer=None, entry=None, line=None, entity_id=None):
        self.add("error", code, message, pointer, entry, line, entity_id)

    def warn(self, code, message, pointer=None, entry=None, line=None, entity_id=None):
        self.add("warning", code, message, pointer, entry, line, entity_id)


class Validator:
    def __init__(self, ck):
        self.ck = ck
        self.groups, self.nodes, self.ports, self.links = [], [], [], []

    def unknown(self, raw, allowed, base):
        for key in raw:
            if key not in allowed:
                self.ck.err("E_SCHEMA", f"unknown field {key!r}", f"{base}/{esc(key)}", "unknown=field")

    def read_id(self, raw, key, pointer, required=True, entity_id=None):
        if key not in raw:
            if required:
                self.ck.err("E_SCHEMA", f"missing required field {key!r}", pointer, "required=field")
            return None
        value = raw[key]
        if not isinstance(value, str):
            self.ck.err("E_SCHEMA", f"field {key!r} must be a string", pointer, "expected=string")
            return None
        if not (1 <= len(value) <= 128 and ID_RE.fullmatch(value)):
            self.ck.err("E_SCHEMA", f"invalid identifier {value!r}", pointer,
                        "pattern=^[A-Za-z0-9][A-Za-z0-9._:-]*$,maxLength=128", entity_id=entity_id)
            return None
        return value

    def read_name(self, raw, key, pointer, required=True, entity_id=None):
        if key not in raw:
            if required:
                self.ck.err("E_SCHEMA", f"missing required field {key!r}", pointer, "required=field")
            return None
        if not name_ok(raw[key]):
            self.ck.err("E_SCHEMA", "name must have 1..256 characters, non-whitespace content and no control characters",
                        pointer, "maxLength=256", entity_id=entity_id)
        return None if not name_ok(raw[key]) else raw[key]

    def read_enum(self, raw, key, values, pointer):
        if key not in raw:
            return None
        value = raw[key]
        if not isinstance(value, str) or value not in values:
            self.ck.err("E_SCHEMA", f"field {key!r} must be one of {list(values)}", pointer, f"expected={','.join(values)}")
            return None
        return value

    def read_extensions(self, raw, pointer):
        if "extensions" not in raw:
            return
        value = raw["extensions"]
        if not isinstance(value, dict):
            self.ck.err("E_SCHEMA", "extensions must be an object", pointer, "expected=object")
            return
        for namespace, body in value.items():
            ns_pointer = f"{pointer}/{esc(namespace)}"
            if not (len(namespace) <= 128 and EXT_RE.fullmatch(namespace)):
                self.ck.err("E_SCHEMA", f"invalid extension namespace {namespace!r}", ns_pointer,
                            "maxLength=128,pattern=reverse-domain")
            if not isinstance(body, dict):
                self.ck.err("E_SCHEMA", f"extension namespace {namespace!r} must map to an object", ns_pointer,
                            "expected=object")

    def read_position(self, raw, pointer):
        if "position" not in raw:
            return None
        value = raw["position"]
        if not isinstance(value, dict):
            self.ck.err("E_SCHEMA", "position must be an object", pointer, "expected=object")
            return None
        self.unknown(value, {"x", "y"}, pointer)
        result = {}
        for axis in ("x", "y"):
            number = value.get(axis)
            axis_pointer = f"{pointer}/{axis}"
            if axis not in value:
                self.ck.err("E_SCHEMA", f"position is missing {axis!r}", axis_pointer, "required=field")
            elif isinstance(number, bool) or not isinstance(number, (int, float)) or not math.isfinite(number):
                self.ck.err("E_SCHEMA", f"position.{axis} must be a finite number", axis_pointer, "expected=number")
            elif not (-10_000_000 <= number <= 10_000_000):
                self.ck.err("E_SCHEMA", f"position.{axis} is out of range", axis_pointer,
                            "minimum=-10000000,maximum=10000000")
            else:
                result[axis] = float(number)
        return result if len(result) == 2 else None

    def schema(self, root):
        if not isinstance(root, dict):
            self.ck.err("E_SCHEMA", "root value must be an object containing an information package 1.0", "",
                        "expected=object")
            return
        version = root.get("schema_version")
        if isinstance(version, str) and version != "1.0":
            self.ck.err("E_VERSION", f"unsupported schema_version {version!r}; supported version is '1.0'",
                        "/schema_version", f"encountered={version},supported=1.0")
            return
        self.unknown(root, ROOT_KEYS, "")
        if "schema_version" not in root:
            self.ck.err("E_SCHEMA", "missing required field 'schema_version'", "/schema_version", "required=field")
        elif version != "1.0":
            self.ck.err("E_SCHEMA", "field 'schema_version' must be the string '1.0'", "/schema_version", "const=1.0")
        self.read_id(root, "network_id", "/network_id")
        self.read_name(root, "name", "/name")
        self.read_extensions(root, "/extensions")
        for key, required, sink in (("groups", False, self.groups), ("nodes", True, self.nodes),
                                    ("ports", True, self.ports), ("links", True, self.links)):
            if key not in root:
                if required:
                    self.ck.err("E_SCHEMA", f"missing required field {key!r}", f"/{key}", "required=field")
                continue
            if not isinstance(root[key], list):
                self.ck.err("E_SCHEMA", f"field {key!r} must be an array", f"/{key}", "expected=array")
                continue
            for index, raw in enumerate(root[key]):
                base = f"/{key}/{index}"
                if not isinstance(raw, dict):
                    self.ck.err("E_SCHEMA", "expected an object", base, "expected=object")
                    sink.append(None)
                    continue
                if key == "groups":
                    self.unknown(raw, GROUP_KEYS, base)
                    gid = self.read_id(raw, "id", f"{base}/id")
                    self.read_name(raw, "name", f"{base}/name", entity_id=gid)
                    self.read_id(raw, "parent_id", f"{base}/parent_id", required=False)
                    self.read_extensions(raw, f"{base}/extensions")
                    sink.append({"index": index, "id": gid,
                                 "parent_id": raw.get("parent_id") if isinstance(raw.get("parent_id"), str) else None})
                elif key == "nodes":
                    self.unknown(raw, NODE_KEYS, base)
                    nid = self.read_id(raw, "id", f"{base}/id")
                    self.read_name(raw, "name", f"{base}/name", entity_id=nid)
                    layers = set()
                    if "layers" not in raw:
                        self.ck.err("E_SCHEMA", "missing required field 'layers'", f"{base}/layers", "required=field")
                    elif not isinstance(raw["layers"], list) or not raw["layers"]:
                        self.ck.err("E_SCHEMA", "layers must be a non-empty array", f"{base}/layers", "minItems=1")
                    else:
                        for j, layer in enumerate(raw["layers"]):
                            pointer = f"{base}/layers/{j}"
                            if not isinstance(layer, str) or layer not in LAYERS:
                                self.ck.err("E_SCHEMA", f"layer must be one of {list(LAYERS)}", pointer,
                                            f"expected={','.join(LAYERS)}")
                            elif layer in layers:
                                self.ck.err("E_SCHEMA", f"duplicate layer {layer!r}", pointer, "uniqueItems=true")
                            else:
                                layers.add(layer)
                    self.read_enum(raw, "tier", TIER, f"{base}/tier")
                    self.read_enum(raw, "status", STATUS, f"{base}/status")
                    self.read_id(raw, "group_id", f"{base}/group_id", required=False)
                    position = self.read_position(raw, f"{base}/position")
                    self.read_extensions(raw, f"{base}/extensions")
                    sink.append({"index": index, "id": nid, "layers": layers, "position": position,
                                 "group_id": raw.get("group_id") if isinstance(raw.get("group_id"), str) else None})
                elif key == "ports":
                    self.unknown(raw, PORT_KEYS, base)
                    pid = self.read_id(raw, "id", f"{base}/id")
                    node_id = self.read_id(raw, "node_id", f"{base}/node_id", entity_id=pid)
                    self.read_name(raw, "name", f"{base}/name", entity_id=pid)
                    self.read_enum(raw, "status", STATUS, f"{base}/status")
                    self.read_extensions(raw, f"{base}/extensions")
                    sink.append({"index": index, "id": pid, "node_id": node_id})
                else:
                    self.unknown(raw, LINK_KEYS, base)
                    lid = self.read_id(raw, "id", f"{base}/id")
                    self.read_name(raw, "name", f"{base}/name", required=False, entity_id=lid)
                    layer = self.read_enum(raw, "layer", LAYERS, f"{base}/layer")
                    source = self.read_id(raw, "source_port", f"{base}/source_port", entity_id=lid)
                    target = self.read_id(raw, "target_port", f"{base}/target_port", entity_id=lid)
                    self.read_enum(raw, "direction", DIRECTION, f"{base}/direction")
                    self.read_enum(raw, "status", STATUS, f"{base}/status")
                    supports = []
                    raw_supports = raw.get("supports", [])
                    if not isinstance(raw_supports, list):
                        self.ck.err("E_SCHEMA", "supports must be an array", f"{base}/supports", "expected=array")
                    else:
                        for j, item in enumerate(raw_supports):
                            pointer = f"{base}/supports/{j}"
                            if not isinstance(item, str) or not (1 <= len(item) <= 128 and ID_RE.fullmatch(item)):
                                self.ck.err("E_SCHEMA", "supports entry must be a valid link ID", pointer, "expected=id")
                            elif item in supports:
                                self.ck.err("E_SCHEMA", f"duplicate supports entry {item!r}", pointer, "uniqueItems=true")
                            else:
                                supports.append(item)
                    self.read_extensions(raw, f"{base}/extensions")
                    sink.append({"index": index, "id": lid, "layer": layer, "source_port": source,
                                 "target_port": target, "supports": supports})

    def cross(self):
        ck = self.ck
        total = sum(map(len, (self.groups, self.nodes, self.ports, self.links)))
        if total > MAX_ENTITIES:
            ck.err("E_LIMIT", f"entity count {total} exceeds {MAX_ENTITIES}", "", f"maxEntities={MAX_ENTITIES}")
        maps = {}
        for kind, items in (("groups", self.groups), ("nodes", self.nodes), ("ports", self.ports), ("links", self.links)):
            seen = {}
            for item in items:
                if item is None or item.get("id") is None:
                    continue
                if item["id"] in seen:
                    ck.err("E_DUP", f"duplicate {kind[:-1]} id {item['id']!r}", f"/{kind}/{item['index']}/id",
                           f"/{kind}/{seen[item['id']]}/id", entity_id=item["id"])
                else:
                    seen[item["id"]] = item["index"]
            maps[kind] = seen
        gids, nids, pids, lids = maps["groups"], maps["nodes"], maps["ports"], maps["links"]
        nodes = {n["id"]: n for n in self.nodes if n and n.get("id")}
        ports = {p["id"]: p for p in self.ports if p and p.get("id")}
        links = {l["id"]: l for l in self.links if l and l.get("id")}

        for group in self.groups:
            if group and group.get("parent_id") is not None and group["parent_id"] not in gids:
                ck.err("E_REF", f"group {group['id']!r} references missing parent {group['parent_id']!r}",
                       f"/groups/{group['index']}/parent_id", group["parent_id"], entity_id=group["id"])
        for group in self.groups:
            if not group or group.get("id") is None:
                continue
            chain, seen, current = 0, set(), group
            while current is not None and current.get("id") is not None:
                if current["id"] in seen:
                    ck.err("E_GROUP", f"group parent cycle involving {current['id']!r}",
                           f"/groups/{group['index']}/parent_id", "cycle=true", entity_id=group["id"])
                    break
                seen.add(current["id"])
                chain += 1
                parent = current.get("parent_id")
                current = next((g for g in self.groups if g and g.get("id") == parent), None)
            if chain > 32:
                ck.err("E_GROUP", "group nesting exceeds 32 levels", f"/groups/{group['index']}/parent_id",
                       f"depth={chain}", entity_id=group["id"])

        for node in self.nodes:
            if node and node.get("group_id") is not None and node["group_id"] not in gids:
                ck.err("E_REF", f"node {node['id']!r} references missing group {node['group_id']!r}",
                       f"/nodes/{node['index']}/group_id", node["group_id"], entity_id=node["id"])
        for port in self.ports:
            if port and port.get("node_id") is not None and port["node_id"] not in nids:
                ck.err("E_REF", f"port {port['id']!r} references missing node {port['node_id']!r}",
                       f"/ports/{port['index']}/node_id", port["node_id"], entity_id=port["id"])

        incident = set()
        allowed_support = {("l3", "l2"), ("l3", "physical"), ("l2", "physical")}
        for link in self.links:
            if not link:
                continue
            lid, source, target = link["id"], link.get("source_port"), link.get("target_port")
            for endpoint in ("source_port", "target_port"):
                value = link.get(endpoint)
                if value is not None and value not in pids:
                    ck.err("E_REF", f"link {lid!r} references missing {endpoint} port {value!r}",
                           f"/links/{link['index']}/{endpoint}", value, entity_id=lid)
                elif value in ports and ports[value].get("node_id") in nids:
                    incident.add(ports[value]["node_id"])
            if source in pids and target in pids:
                if source == target:
                    ck.err("E_ENDPOINT", f"link {lid!r} connects port {source!r} to itself; use two distinct ports",
                           f"/links/{link['index']}/target_port", source, entity_id=lid)
                else:
                    snode, tnode = ports[source].get("node_id"), ports[target].get("node_id")
                    if snode is not None and snode == tnode:
                        ck.warn("W_LOOP", f"link {lid!r} loops between ports {source!r} and {target!r} on node {snode!r}",
                                f"/links/{link['index']}/target_port", f"{source}->{target}", entity_id=lid)
            layer = link.get("layer")
            if layer in LAYERS:
                for endpoint in ("source_port", "target_port"):
                    pid = link.get(endpoint)
                    if pid in ports:
                        node = nodes.get(ports[pid].get("node_id"))
                        if node and node.get("layers") and layer not in node["layers"]:
                            ck.err("E_LAYER", f"link {lid!r} uses layer {layer} on port {pid!r}, but its node "
                                   f"{node['id']!r} does not contain that layer", f"/links/{link['index']}/{endpoint}",
                                   f"{pid}:missing_layer={layer}", entity_id=lid)
            for j, support in enumerate(link.get("supports", [])):
                pointer = f"/links/{link['index']}/supports/{j}"
                if support not in lids:
                    ck.err("E_REF", f"link {lid!r} references missing support link {support!r}", pointer, support,
                           entity_id=lid)
                else:
                    supported_layer = links[support].get("layer")
                    if layer in LAYERS and supported_layer in LAYERS and (layer, supported_layer) not in allowed_support:
                        ck.err("E_LAYER", f"link {lid!r} ({layer}) cannot be supported by link {support!r} "
                               f"({supported_layer}); supports must descend l3->l2/physical or l2->physical", pointer,
                               f"{lid}({layer})->{support}({supported_layer})", entity_id=lid)

        for node in self.nodes:
            if node and node.get("id") is not None and node["id"] not in incident:
                ck.warn("W_ISOLATED", f"node {node['id']!r} has no links and will be placed in the isolated region",
                        f"/nodes/{node['index']}", "links=0", entity_id=node["id"])
        positions = {}
        for node in self.nodes:
            if not node or node.get("position") is None:
                continue
            key = (node["position"]["x"], node["position"]["y"])
            if key in positions:
                first = positions[key]
                ck.warn("W_COINCIDENT", f"node {node['id']!r} shares position ({key[0]}, {key[1]}) with node {first['id']!r}",
                        f"/nodes/{node['index']}/position", f"/nodes/{first['index']}/position", entity_id=node["id"])
            else:
                positions[key] = node


def depth_ok(value, depth, ck, pointer=""):
    if depth > MAX_DEPTH:
        ck.err("E_LIMIT", f"JSON nesting depth exceeds {MAX_DEPTH}", pointer, f"depth={depth}")
        return False
    if isinstance(value, dict):
        return all(depth_ok(v, depth + 1, ck, f"{pointer}/{esc(k)}") for k, v in value.items())
    if isinstance(value, list):
        return all(depth_ok(v, depth + 1, ck, f"{pointer}/{i}") for i, v in enumerate(value))
    return True


def main(argv):
    if len(argv) != 2:
        print("用法: python3 -B verify_package.py <package.topo.json>", file=sys.stderr)
        return 2
    try:
        with open(argv[1], "rb") as handle:
            data = handle.read()
    except OSError as exc:
        print(json.dumps({"severity": "error", "code": "E_IO", "message": str(exc)}, ensure_ascii=False))
        return 1
    ck = Checker()
    if len(data) > MAX_BYTES:
        ck.err("E_LIMIT", f"input is {len(data)} bytes; maximum is {MAX_BYTES}", "", f"maxBytes={MAX_BYTES}")
    elif data.startswith((b"\xef\xbb\xbf", b"\xff\xfe", b"\xfe\xff")):
        ck.err("E_JSON", "byte-order mark is forbidden; re-encode as UTF-8 without BOM", "", "stage=decode")
    else:
        try:
            text = data.decode("utf-8")
        except UnicodeDecodeError as exc:
            ck.err("E_JSON", f"input is not valid UTF-8 at byte {exc.start}", "", f"stage=decode,byte_offset={exc.start}")
            text = None
        if text is not None:
            try:
                root = json.loads(text, object_pairs_hook=pairs_hook,
                                  parse_constant=lambda name: (_ for _ in ()).throw(Bad(name)),
                                  parse_float=finite_float)
            except DuplicateKey as exc:
                ck.err("E_DUP", f"duplicate object key {exc.key!r}", f"/{esc(exc.key)}", "duplicateKey=true")
                root = None
            except Bad as exc:
                ck.err("E_JSON", str(exc), "", "stage=decode")
                root = None
            except json.JSONDecodeError as exc:
                ck.err("E_JSON", exc.msg, "", f"stage=decode,byte_offset={exc.pos}", line=exc.lineno)
                root = None
            if root is not None and depth_ok(root, 1, ck):
                validator = Validator(ck)
                validator.schema(root)
                validator.cross()
    for record in ck.records:
        print(json.dumps(record, ensure_ascii=False))
    print(f"errors={ck.errors} warnings={ck.warnings}", file=sys.stderr)
    return 1 if ck.errors else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
```

## 附录 B 作者自检命令（文档与示例）

```sh
# 行数与标题结构
wc -l docs/design/open-parser/02-parser-design.md
rg -n '^#' docs/design/open-parser/02-parser-design.md

# 最短路径（文首 lldp_min.py，单文件即可）
python3 -B lldp_min.py
# 期望输出：自检通过: 2 设备, 2 端口, 1 链路 / 已写出 campus-lldp.topo.json

# 完整工程示例（§1 三个脚本 + CSV，在临时目录执行，不修改仓库文件）
python3 -B lldp_to_package.py lldp_neighbors.csv campus-lldp.topo.json
python3 -B verify_package.py campus-lldp.topo.json
python3 -B test_lldp.py

# 错误与边界（§1.6.5/§1.6.6；两个脚本失败均为退出码 2、stderr 一行 JSON 诊断、无 traceback）
python3 -B lldp_min.py conflict.csv conflict.topo.json          # GE0/0/1 与 GE0_0_1 冲突 → .2
python3 -B lldp_min.py selfloop.csv out.topo.json              # P_SELF_ENDPOINT
python3 -B -O lldp_min.py selfloop.csv out.topo.json           # python -O：同样退出 2
python3 -B lldp_to_package.py nope.csv out.topo.json           # P_INPUT_IO
python3 -B lldp_to_package.py empty.csv out.topo.json          # empty.csv 仅含正确表头→P_EMPTY_INPUT；0 字节空文件→P_MISSING_HEADER
printf 'local_device,local_port,remote_device,remote_port\nACC-01,"GE0/0/1,CORE-01,GE1/0/1\n' > badquote.csv
python3 -B lldp_to_package.py badquote.csv out.topo.json       # P_CSV
python3 -B lldp_to_package.py lldp_neighbors.csv /nonexistent-dir/out.topo.json  # P_OUTPUT_IO，旧输出保留

# 参考校验器（有 error 诊断退出 1；悬空端点见 §1.6.3）
python3 -B verify_package.py dangling.topo.json
# 期望：退出 1，stdout 两行 JSONL（E_REF + W_ISOLATED），stderr errors=1 warnings=1

# 提交 4da4221 的离线插件最短验证（§5.2.5；提交 8dadbd7 没有这些路径）
# cargo test -p plugin-runner --test sample_e2e --locked --offline
# cargo test -p topo-plugin --all-targets --locked --offline
# cargo test -p desktop --test plugin_flow --locked --offline

# 文档编码、代码围栏闭合、内嵌 JSON 与相对链接（由只读检查脚本完成）
# 新文件空白/冲突检查
git diff --check
# 已跟踪改动：无空白/冲突问题时无输出、退出码 0。
git diff --no-index --check /dev/null docs/design/open-parser/02-parser-design.md
# 未跟踪的新文件：退出码 1 仅表示与 /dev/null 存在差异（新文件必然如此），
# 无输出 = 没有行尾空白/冲突标记问题；不能把退出码 1 当成失败。
# 若发现行尾空白或冲突标记，会输出 "<路径>:<行号>: trailing whitespace." 并退出码 3。
# CI 判定：退出码 0 或 1 视为通过；退出码 3 或其他值视为失败（并检查输出）。
```

> 自检记录（2027-01-01，macOS，Python 3.9.6，从修订后原文抽取四个 Python 块后以 `python3 -B` 运行）：`lldp_min.py` 默认输出 `自检通过: 2 设备, 2 端口, 1 链路` 与 `已写出 campus-lldp.topo.json`，生成 JSON 与 §1.4 期望逐字节一致（1,303 字节、65 行、SHA256 `314a9b3dddc02f4ea4d874e3b29ddb304fc25c1bc2dcdf4ad1a6af0e49afef5a`），`lldp_to_package.py` 输出与之逐字节相同且无 stdout/stderr；`verify_package.py` 对二者 `errors=0 warnings=0`、退出码 0，悬空端点包退出码 1 且 stdout 两行 JSONL（`E_REF` + `W_ISOLATED`）、stderr `errors=1 warnings=1`；`test_lldp.py` 退出码 0 并打印 `R1_OK nodes=2 ports=2 links=1 parallel_links=2 duplicate_links=1 dangling_pointer=/links/0/target_port`（173 行）。错误与边界实测（两脚本）：冲突包 `GE0/0/1`→`ACC-01:GE0_0_1`、`GE0_0_1`→`ACC-01:GE0_0_1.2`、原有 `GE0_0_1.2`→`.2.2` 且两脚本输出逐字节一致、行顺序无关、`verify_package.py` 得 `errors=0 warnings=0`；同端口自连/仅正确表头无记录（`empty` 样例）/坏行/坏引号/非法 ID/缺文件/非法 UTF-8/坏输出目录均为 stderr 一行 JSON 诊断 + 退出码 2（`python3 -O` 下同样），失败保留旧输出且无 `.lldp-*.tmp` 残留；同设备不同端口连接保留（仅 `W_LOOP`）；重复行合并为 1 链路（4 条来源）、并行链路 ID 为 `lldp-556ab3c7ff21893d` 与 `lldp-e4eb31764fde6167`。§8.3 假设包校验 `errors=0 warnings=0`（5 网元 / 14 端口 / 8 链路）；§8.7 `network_services` 最小包校验 `errors=0 warnings=0`（2 网元 / 2 端口 / 1 链路）；§4.3.1 的四个派生 ID 与哈希输入字节串按公式复算一致。结构与编码检查：文件严格 UTF-8（无 BOM）、52 个代码围栏全部闭合（23 个 `json`、2 个 `jsonl` 逐块解析通过）、Markdown 表格列数一致、相对链接与页内锚点全部可解析，`rg -n` 确认拟议命令名只出现 `easytopo package trace` 与 `easytopo parser test --fixtures`。空白检查实测：`git diff --check` 无输出、退出码 0；`git diff --no-index --check /dev/null docs/design/open-parser/02-parser-design.md` 无输出、退出码 1（仅表示新文件与 `/dev/null` 有差异）；对带行尾空白的临时文件执行同一命令会输出 `<路径>:1: trailing whitespace.` 并退出码 3。

## 附录 C 与专题 04–09 的衔接：自研解析器的最小采集、归一、缺项与扩展边界

> 本附录只作导航与衔接，不改变本册字段/命令/错误码/限额的唯一来源地位与 §3.11、§8.7 的既有语义；不新增字段或协议。总册见 [04 华为数通知识与解决方案全景设计](./04-huawei-datacom-landscape.md)。

- **解析器步骤与边界**：04 §3.3 把自研解析器从原始记录到标准包、扩展、知识与台账的步骤归纳为 9 步（清点与最小采集→稳定 ID 与作用域→标准字段→证据扩展→语义扩展→归一与冲突→知识/台账→分析/投影→版本演进）；当前契约仍是本册 §3（标准包 v1.0、`cn.easytopo.datacom`、扩展机制与既有校验 `E_*`；§3.11 为拟议 `org.easytopo.evidence` 扩展约定），拟议 `org.easytopo.capacity`/`wlan` 字段见 §8.2，拟议 `org.easytopo.service`（含 `network_services`）/台账/知识见 §8.7（含 §8.7.1/§8.7.2），宿主职责见 03 §6。
- **最小采集与归一**：各领域的最小采集/增强材料与归一要点分别在 05 §4.1–§4.4、§4.7；06 §5.1–§5.3、§1.5；07 §2.2–§2.3、§3.3、§5.1–§5.2、§4.2；08 §5.4、§6.1–§6.3；09 §1.2–§1.3、§6。仍遵守：名称只作展示、稳定 ID 为身份；未知值原值保留；不按名称/结构猜角色/方案/VNI/业务；并行链路按 ID 保留。
- **缺项与设备导出**：缺 `observed_at`、缺 `sources[]`、缺 `bindings` 证据等一律按本册 §3.11/§8.7 处理，未提供即未知、不伪造。设备配置/运行配置导出是**原料**：只有已归一成满足本册 §8.7.1 的合法 `network_services` VPN/VRF 声明及绑定（形状合法、`scope` 合法、`bindings` 引用完整；`sources[]` 可选、按实标注，无则标“来源未提供”），且无有效 `activity_evidence` 时，才输出“已配置，活跃性未验证”；原始导出本身不等于合法声明。
- **扩展边界**：标准对象只允许标准字段；厂商/新增语义只能进 `extensions.<反向域名>`；未知扩展原样保留、不解释；失效业务引用由拟议增强语义层报 `W_EXTENSION_REF`（warning）并隔离、保留基础图；不新增 `.etplugin` v1.0 清单/ABI 字段。
- **合成记录**：04 §4 三例与各专题合成示例为设计演算；若实际写入标准包/夹具，须按本册 §3.11 对合成数据标 `assumed:true`，不进入“仅已证实”；不得把合成结果写成现网已验证。
- 既有 60 条 AC、示例字节（`campus-lldp.topo.json` 1,303 字节）与 02 自检记录不变（Spec §8.5、§8.8）。
