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
