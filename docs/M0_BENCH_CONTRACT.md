# M0 窗口回放与基准契约

`apps/desktop` 与 `apps/topo-bench` 通过命令行和 JSONL 解耦。默认路径打开真实 Iced 软件窗口；基准模式仍经过同一 Canvas、图块、拾取和缩放/拖动路径。

## 桌面命令行

```sh
# 普通交互
desktop [--file <path>] [--bench-capture-dir <dir>]

# 冷启动一轮：由 topo-bench 为每轮启动一个新进程
desktop --file <path> --bench-mode cold --bench-runs 1 \
  --bench-round-index 0 --bench-set D3 \
  --bench-output <round.jsonl> [--bench-capture-dir <dir>] \
  [--bench-tracks pan,zoom,node_drag,group_drag] [--bench-seconds 15]

# 暖启动多轮：同一进程逐轮清空工程和全部缓存，再重新读盘打开
desktop --file <path> --bench-mode warm --bench-runs 20 \
  --bench-round-index 0 --bench-set D3 \
  --bench-output <rounds.jsonl> [--bench-capture-dir <dir>] \
  [--bench-tracks pan,zoom,node_drag,group_drag] [--bench-seconds 15]
```

`cold` 只接受 `--bench-runs 1`。每条完成记录追加为一行 JSON 并刷新文件。显示诊断写 stderr，不混入 JSONL。基准窗口内容区目标为 1440×900 逻辑点、macOS 2×；实际值写入记录。普通窗口保持系统标题栏。

默认轨迹集合为 `pan,zoom,node_drag,group_drag`，默认每条 15 秒，`t=k/60` 且 `k=0..900`。缩短轨迹只允许显式开发诊断参数，Runner 必须在报告中标记 `standard_protocol=false`，正式数据只用默认值。

## 单轮 JSONL 记录

字段名固定；允许附加字段。数值时间均为毫秒（除带 `_unix_ms` 字段外）。

```json
{
  "schema_version": "m0-bench-1",
  "mode": "cold",
  "set": "D3",
  "round_index": 0,
  "round_started_unix_ms": 0,
  "round_finished_unix_ms": 0,
  "fixture_path": "fixtures/bench/D3.topo.json",
  "fixture_sha256": "...",
  "window": {
    "content_logical_px": [1440.0, 900.0],
    "content_physical_px": [2880, 1800],
    "scale_factor": 2.0,
    "canvas_logical_px": [904.0, 820.0]
  },
  "presentation_proxy": "iced_frame_observed_after_draw_and_present_call; not platform scanout",
  "startup": {
    "open_command_to_first_interactive_ms": 0.0,
    "phases_ms": {
      "read": 0.0,
      "validate": 0.0,
      "layout": 0.0,
      "scene_build": 0.0,
      "first_projection": 0.0,
      "first_tiles": 0.0,
      "first_draw_and_submit_proxy": 0.0,
      "probe_click_to_frame_proxy": 0.0
    },
    "probe": {
      "pointer_logical": [452.0, 410.0],
      "expected_node_id": "n00001",
      "hit_kind": "aggregate",
      "hit_sample_ids": ["n00001"],
      "member_count": 1,
      "contains_expected": true,
      "hit_ok": true
    },
    "projection": {
      "detail_level": "spatial_aggregate",
      "true_nodes": 3000,
      "true_links": 9000,
      "visible_nodes": 0,
      "visible_aggregates": 0,
      "aggregate_members": 3000,
      "visible_links": 0,
      "aggregate_links": 0,
      "visible_tiles": 0,
      "cache_bytes": 0
    }
  },
  "tracks": [
    {
      "name": "pan",
      "duration_ms": 15000.0,
      "samples_expected": 901,
      "inputs_total": 901,
      "inputs_valid": 0,
      "inputs_no_change": 0,
      "inputs_merged": 0,
      "inputs_unresponsive": 0,
      "timeout_limit_ms": 5000.0,
      "input_timeout_count": 0,
      "frame_timeout_count": 0,
      "frame_observed_ms": [],
      "frame_intervals_ms": [],
      "input_latencies_ms": [],
      "effective_frame_count": 0,
      "clear_recovery_ms": 0.0,
      "clear_timed_out": false,
      "hit_ok": true,
      "moved_members": 1,
      "final_zoom": 1.0,
      "cache_hits_delta": 0,
      "cache_misses_delta": 0,
      "tile_rasters": 0,
      "tile_raster_ms_total": 0.0,
      "tile_raster_ms_p95": 0.0,
      "dirty_tile_ratio_peak": 0.0,
      "simplification": "none",
      "initial_projection": {},
      "final_projection": {}
    }
  ],
  "diagnostics": []
}
```

`frame_observed_ms` 是 `window::frames()` 的 `Instant` 消息在应用 `update` 中处理时、相对该轨迹起点的时刻。Iced 在 `RedrawRequested` 时间戳之后绘制，并在广播帧消息后调用软件 `present`；下一轮消息处理时上一轮 `present` 调用已经返回，但该指标不是 WindowServer 扫描输出确认。Runner 与报告必须原样保留此限制，不能标成平台呈现达标。

每个有效输入先记入待呈现区间。Canvas 在 `draw` 时写入当前状态代次；只有 `window::frames()` 消息处理时读到的已绘制代次覆盖该区间，才计算一次 `frame_observed - 区间最早输入时刻`，重复旧帧不消费事件。首屏探针必须通过当前 Canvas 命中几何走鼠标按下路径，核对成员包含 `n00001`，等待下一次有效帧后再结束计时。

## Runner 输出

`topo-bench replay` 为每份集合与模式保存：

- `raw/<set>-<mode>.jsonl`：每个完成轮次一行桌面记录，另附加 Runner 的 `process` 采样字段。
- `report.json`：环境、协议、每轮摘要、失败轮次和按场景统计。
- `report.md`：相同数据的阅读版表格与口径说明。

统计值至少包含 `count`、`p50`、`p95`、`max`、`min`。百分位取升序第 `ceil(0.95*n)` 个。失败、超时、未响应均保留并计为失败轮次，禁止从分母剔除。Runner 每 50 ms 采样子进程树 RSS 与 CPU，给出峰值；暖进程按单轮起止时间窗口关联采样。
