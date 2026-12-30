# EasyTopo M0 基准报告

生成时间：`2026-12-29T15:39:06.570Z`（Unix ms: `1798558746570`）

> **口径：** 提交侧代理、非平台扫描输出。本报告只使用 desktop 记录的 Iced 提交侧代理指标，不能替代平台扫描输出确认，也不代表平台呈现达标。

> 失败策略：Rounds are never retried or dropped. Expected rounds are the denominator, and completed plus failed rounds equals expected rounds.

> 聚合口径：Metrics aggregate every validated raw record, including rounds failed for process or track reasons. Missing or null fields are omitted and never imputed. The count field is the number of actual values.

## 环境

- CPU：Apple M4，10 逻辑核，总内存 16384.0 MiB
- 系统：macOS 26.6.2，架构 arm64
- 系统负载 1m：2.517，热状态：Note: No thermal warning level has been recorded Note: No performance warning level has been recorded Note: No CPU power status has been recorded
- 字体候选：`/Library/Fonts/NotoSansCJK-Regular.ttc`=missing, `/System/Library/Fonts/NotoNastaliq.ttc`=present, `/System/Library/Fonts/NotoSansArmenian.ttc`=present, `/System/Library/Fonts/NotoSansKannada.ttc`=present, `/System/Library/Fonts/NotoSansMyanmar.ttc`=present, `/System/Library/Fonts/NotoSansOriya.ttc`=present, `/System/Library/Fonts/NotoSerifMyanmar.ttc`=present, `/System/Library/Fonts/PingFang.ttc`=missing, `/System/Library/Fonts/Supplemental/NotoSansAdlam-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansAvestan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBamum-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBassaVah-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBatak-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBhaiksuki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBrahmi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBuginese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBuhid-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCJK-Regular.ttc`=missing, `/System/Library/Fonts/Supplemental/NotoSansCanadianAboriginal-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansCarian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCaucasianAlbanian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansChakma-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCham-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCoptic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCuneiform-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCypriot-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansDuployan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansEgyptianHieroglyphs-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansElbasan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGlagolitic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGothic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGunjalaGondi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansHanifiRohingya-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansHanunoo-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansHatran-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansImperialAramaic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansInscriptionalPahlavi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansInscriptionalParthian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansJavanese-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansKaithi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKayahLi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKharoshthi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKhojki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKhudawadi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLepcha-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLimbu-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLinearA-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLinearB-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLisu-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLycian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLydian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMahajani-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMandaic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansManichaean-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMarchen-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMasaramGondi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansMeeteiMayek-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMendeKikakui-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMeroitic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMiao-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansModi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMongolian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMro-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMultani-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNKo-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNabataean-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNagMundari-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNewTaiLue-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNewa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOlChiki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldHungarian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldItalic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldNorthArabian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldPermic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldPersian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldSouthArabian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldTurkic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOsage-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOsmanya-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPahawhHmong-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPalmyrene-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPauCinHau-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPhagsPa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPhoenician-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPsalterPahlavi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansRejang-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSamaritan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSaurashtra-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSharada-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSiddham-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansSoraSompeng-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSundanese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSylotiNagri-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSyriac-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTagalog-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTagbanwa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiLe-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiTham-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiViet-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTakri-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansThaana-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTifinagh-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansTirhuta-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansUgaritic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansVai-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansWancho-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansWarangCiti-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansYi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifAhom-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifBalinese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifNyiakengPuachueHmong-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifYezidi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/PingFang.ttc`=missing, `/Users/w3s/Library/Fonts/NotoSansCJK-Regular.ttc`=missing
- Desktop 二进制：`/Users/w3s/Documents/EasyTopo/target/release/desktop`，7854848 bytes，SHA-256 `231a1d40e10a5e33d9480010c77213c31f473ddfdac9e7f674d33aa574e834fd`
- Fixture manifest：`/Users/w3s/Documents/EasyTopo/fixtures/bench/manifest.json`，SHA-256 `66f96b2f3425495f1e06461a58cff7e1adfb98cf7556d6fac6d7bcdd4d14fabb`，generator `1.0.0`，seed `42`，standard `true`
- Fixture D10：`/Users/w3s/Documents/EasyTopo/fixtures/bench/D10.topo.json`，9457735 bytes，SHA-256 `6e507647bfeb00a8aa5b84ebb1de1ca9368b61a3594f0d67f3b1169e1a63f35f`
- Fixture D3：`/Users/w3s/Documents/EasyTopo/fixtures/bench/D3.topo.json`，2837413 bytes，SHA-256 `e85400b49964f240f8feacde5f028fc788fe7656a99a774d689332ed450c8eba`
- Rust：`rustc 1.101.0 (4fe83d837 2026-12-22)`，Cargo：`cargo 1.101.0 (6b5fa4792 2026-12-16)`，Cargo.lock SHA-256：`d2fcbb94418b1fc87baf6093ffbffbd0d54c258976118dc3358e80651230e553`

## 协议

- sets：D3,D10，modes：cold,warm，runs：1，tracks：pan,zoom,node_drag,group_drag，seconds：3
- standard_protocol：`false`，round timeout：57000 ms（default: seconds * tracks + 45s），采样间隔：50 ms
- 非标准原因：runs must be 20；seconds must be 15
- CPU 口径：percent_of_all_logical_cores (process-tree CPU-time delta / wall-time delta / logical CPU count)；进程累计 CPU 时间按每 50 ms 刷新重算
- bench capture dir：`artifacts/m0/performance/pilot-workbench/captures`
- presentation_proxy：`iced_frame_observed_after_draw_and_present_call; not platform scanout`

## 场景总览

| Set | Mode | Expected | Raw | Completed | Failed | First interactive ms p50/p95/max | Peak RSS MiB (max) | Peak CPU % all cores p50/p95/max | All OK |
|---|---|---:|---:|---:|---:|---|---:|---:|---|
| D3 | cold | 1 | 1 | 0 | 1 | 441.78 / 441.78 / 441.78 | 370.97 | 23.04 / 23.04 / 23.04 | false |
| D3 | warm | 1 | 1 | 0 | 1 | 378.80 / 378.80 / 378.80 | 375.95 | 22.05 / 22.05 / 22.05 | false |
| D10 | cold | 1 | 1 | 0 | 1 | 2161.36 / 2161.36 / 2161.36 | 514.02 | 23.02 / 23.02 / 23.02 | false |
| D10 | warm | 1 | 1 | 0 | 1 | 1861.59 / 1861.59 / 1861.59 | 519.28 | 24.06 / 24.06 / 24.06 | false |

## 轨迹延迟

| Set | Mode | Track | Records | Frame observed ms p50/p95/max | Frame intervals ms p50/p95/max | Input latency ms p50/p95/max | Clear recovery ms p50/p95/max | Effective frames p50/p95/max |
|---|---|---|---:|---|---|---|---|---|
| D3 | cold | group_drag | 1 | 1543.64 / 2928.46 / 3059.88 | 62.21 / 72.09 / 74.65 | 62.28 / 72.16 / 74.49 | 103.75 / 103.75 / 103.75 | 47.00 / 47.00 / 47.00 |
| D3 | cold | node_drag | 1 | 1577.17 / 2979.93 / 3095.79 | 58.94 / 65.15 / 65.48 | 58.86 / 65.00 / 65.26 | 98.67 / 98.67 / 98.67 | 51.00 / 51.00 / 51.00 |
| D3 | cold | pan | 1 | 1557.59 / 2929.60 / 3060.79 | 40.84 / 46.06 / 60.02 | 40.70 / 45.88 / 59.91 | 46.66 / 46.66 / 46.66 | 73.00 / 73.00 / 73.00 |
| D3 | cold | zoom | 1 | 1642.17 / 2939.93 / 3038.03 | 42.37 / 45.20 / 45.42 | 42.19 / 45.00 / 45.26 | 86.54 / 86.54 / 86.54 | 73.00 / 73.00 / 73.00 |
| D3 | warm | group_drag | 1 | 1551.63 / 2930.64 / 3061.17 | 63.17 / 74.69 / 106.97 | 63.03 / 74.54 / 106.82 | 102.66 / 102.66 / 102.66 | 46.00 / 46.00 / 46.00 |
| D3 | warm | node_drag | 1 | 1538.78 / 2945.55 / 3066.14 | 60.15 / 64.54 / 66.02 | 59.94 / 65.05 / 66.56 | 102.25 / 102.25 / 102.25 | 50.00 / 50.00 / 50.00 |
| D3 | warm | pan | 1 | 1549.65 / 2923.08 / 3056.43 | 41.32 / 45.83 / 49.79 | 41.16 / 46.13 / 49.61 | 46.13 / 46.13 / 46.13 | 72.00 / 72.00 / 72.00 |
| D3 | warm | zoom | 1 | 1653.18 / 2951.81 / 3049.64 | 42.47 / 45.48 / 46.24 | 42.30 / 45.31 / 46.02 | 87.55 / 87.55 / 87.55 | 73.00 / 73.00 / 73.00 |
| D10 | cold | group_drag | 1 | 1587.17 / 2976.15 / 3141.94 | 72.19 / 87.51 / 87.67 | 72.20 / 87.35 / 87.50 | 78.13 / 78.13 / 78.13 | 41.00 / 41.00 / 41.00 |
| D10 | cold | node_drag | 1 | 1593.29 / 2971.58 / 3118.28 | 66.77 / 72.46 / 74.24 | 67.14 / 72.85 / 76.26 | 72.24 / 72.24 / 72.24 | 45.00 / 45.00 / 45.00 |
| D10 | cold | pan | 1 | 1545.23 / 2935.73 / 3089.27 | 48.57 / 51.48 / 60.30 | 48.39 / 51.27 / 61.88 | 53.27 / 53.27 / 53.27 | 62.00 / 62.00 / 62.00 |
| D10 | cold | zoom | 1 | 1660.45 / 2926.12 / 3047.13 | 50.03 / 55.01 / 57.07 | 49.95 / 54.77 / 56.85 | 103.43 / 103.43 / 103.43 | 61.00 / 61.00 / 61.00 |
| D10 | warm | group_drag | 1 | 1537.61 / 2923.43 / 3076.44 | 73.79 / 87.36 / 87.96 | 73.88 / 87.15 / 87.81 | 65.55 / 65.55 / 65.55 | 40.00 / 40.00 / 40.00 |
| D10 | warm | node_drag | 1 | 1597.39 / 2977.43 / 3110.52 | 66.77 / 72.62 / 79.70 | 66.84 / 72.44 / 79.49 | 60.29 / 60.29 / 60.29 | 45.00 / 45.00 / 45.00 |
| D10 | warm | pan | 1 | 1567.36 / 2937.32 / 3091.59 | 48.96 / 50.42 / 54.09 | 48.87 / 51.19 / 53.88 | 53.88 / 53.88 / 53.88 | 62.00 / 62.00 / 62.00 |
| D10 | warm | zoom | 1 | 1639.33 / 2946.52 / 3087.55 | 50.14 / 56.28 / 68.45 | 49.95 / 56.11 / 68.24 | 121.42 / 121.42 / 121.42 | 61.00 / 61.00 / 61.00 |

## 输入、缓存与简化

| Set | Mode | Track | Valid inputs p50/p95/max | Merged p50/p95/max | No change p50/p95/max | Unresponsive p50/p95/max | Cache hits p50/p95/max | Cache misses p50/p95/max | Cache bytes end p50/p95/max | Tile rasters p50/p95/max | Tile raster ms p50/p95/max | Dirty ratio peak p50/p95/max | Labels p50/p95/max | Simplification |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| D3 | cold | group_drag | 179 / 179 / 179 | 132 / 132 / 132 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 105 / 105 / 105 | 24117248 / 24117248 / 24117248 | 105 / 105 / 105 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | cold | node_drag | 179 / 179 / 179 | 128 / 128 / 128 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 124 / 124 / 124 | 27000832 / 27000832 / 27000832 | 124 / 124 / 124 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | cold | pan | 180 / 180 / 180 | 107 / 107 / 107 | 1 / 1 / 1 | 0 / 0 / 0 | 10749 / 10749 / 10749 | 55 / 55 / 55 | 24379392 / 24379392 / 24379392 | 55 / 55 / 55 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D3 | cold | zoom | 180 / 180 / 180 | 107 / 107 / 107 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 68 / 68 / 68 | 33554432 / 33554432 / 33554432 | 68 / 68 / 68 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | reduced_node_outline+reduced_straight_links+reduced_parallel_merge=1 |
| D3 | warm | group_drag | 179 / 179 / 179 | 133 / 133 / 133 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 103 / 103 / 103 | 24117248 / 24117248 / 24117248 | 103 / 103 / 103 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | node_drag | 179 / 179 / 179 | 129 / 129 / 129 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 127 / 127 / 127 | 27000832 / 27000832 / 27000832 | 127 / 127 / 127 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | pan | 180 / 180 / 180 | 108 / 108 / 108 | 1 / 1 / 1 | 0 / 0 / 0 | 10751 / 10751 / 10751 | 39 / 39 / 39 | 24379392 / 24379392 / 24379392 | 39 / 39 / 39 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D3 | warm | zoom | 180 / 180 / 180 | 107 / 107 / 107 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 67 / 67 / 67 | 33554432 / 33554432 / 33554432 | 67 / 67 / 67 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | reduced_node_outline+reduced_straight_links+reduced_parallel_merge=1 |
| D10 | cold | group_drag | 179 / 179 / 179 | 138 / 138 / 138 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 89 / 89 / 89 | 24117248 / 24117248 / 24117248 | 89 / 89 / 89 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | node_drag | 179 / 179 / 179 | 134 / 134 / 134 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 100 / 100 / 100 | 27000832 / 27000832 / 27000832 | 100 / 100 / 100 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | pan | 180 / 180 / 180 | 118 / 118 / 118 | 1 / 1 / 1 | 0 / 0 / 0 | 10747 / 10747 / 10747 | 54 / 54 / 54 | 24379392 / 24379392 / 24379392 | 54 / 54 / 54 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D10 | cold | zoom | 180 / 180 / 180 | 119 / 119 / 119 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 69 / 69 / 69 | 33554432 / 33554432 / 33554432 | 69 / 69 / 69 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | reduced_node_outline+reduced_straight_links+reduced_parallel_merge=1 |
| D10 | warm | group_drag | 179 / 179 / 179 | 139 / 139 / 139 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 87 / 87 / 87 | 24117248 / 24117248 / 24117248 | 86 / 86 / 86 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | node_drag | 179 / 179 / 179 | 134 / 134 / 134 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 109 / 109 / 109 | 27000832 / 27000832 / 27000832 | 103 / 103 / 103 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | pan | 180 / 180 / 180 | 118 / 118 / 118 | 1 / 1 / 1 | 0 / 0 / 0 | 10743 / 10743 / 10743 | 57 / 57 / 57 | 24379392 / 24379392 / 24379392 | 57 / 57 / 57 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D10 | warm | zoom | 180 / 180 / 180 | 119 / 119 / 119 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 92 / 92 / 92 | 33554432 / 33554432 / 33554432 | 92 / 92 / 92 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | reduced_node_outline+reduced_straight_links+reduced_parallel_merge=1 |

## 启动阶段

| Set | Mode | Phase | Count | p50 ms | p95 ms | max ms |
|---|---|---|---:|---:|---:|---:|
| D3 | cold | open_command_to_first_interactive_ms | 1 | 441.78 | 441.78 | 441.78 |
| D3 | cold | first_draw_and_submit_proxy | 1 | 72.39 | 72.39 | 72.39 |
| D3 | cold | first_projection | 1 | 3.66 | 3.66 | 3.66 |
| D3 | cold | first_tiles | 1 | 15.38 | 15.38 | 15.38 |
| D3 | cold | layout | 1 | 2.06 | 2.06 | 2.06 |
| D3 | cold | probe_click_to_frame_proxy | 1 | 57.49 | 57.49 | 57.49 |
| D3 | cold | read | 1 | 0.57 | 0.57 | 0.57 |
| D3 | cold | scene_build | 1 | 26.88 | 26.88 | 26.88 |
| D3 | cold | validate | 1 | 39.05 | 39.05 | 39.05 |
| D3 | warm | open_command_to_first_interactive_ms | 1 | 378.80 | 378.80 | 378.80 |
| D3 | warm | first_draw_and_submit_proxy | 1 | 72.52 | 72.52 | 72.52 |
| D3 | warm | first_projection | 1 | 3.74 | 3.74 | 3.74 |
| D3 | warm | first_tiles | 1 | 20.72 | 20.72 | 20.72 |
| D3 | warm | layout | 1 | 1.63 | 1.63 | 1.63 |
| D3 | warm | probe_click_to_frame_proxy | 1 | 54.16 | 54.16 | 54.16 |
| D3 | warm | read | 1 | 0.46 | 0.46 | 0.46 |
| D3 | warm | scene_build | 1 | 27.73 | 27.73 | 27.73 |
| D3 | warm | validate | 1 | 38.66 | 38.66 | 38.66 |
| D10 | cold | open_command_to_first_interactive_ms | 1 | 2161.36 | 2161.36 | 2161.36 |
| D10 | cold | first_draw_and_submit_proxy | 1 | 632.25 | 632.25 | 632.25 |
| D10 | cold | first_projection | 1 | 13.78 | 13.78 | 13.78 |
| D10 | cold | first_tiles | 1 | 111.82 | 111.82 | 111.82 |
| D10 | cold | layout | 1 | 5.52 | 5.52 | 5.52 |
| D10 | cold | probe_click_to_frame_proxy | 1 | 391.48 | 391.48 | 391.48 |
| D10 | cold | read | 1 | 1.58 | 1.58 | 1.58 |
| D10 | cold | scene_build | 1 | 96.23 | 96.23 | 96.23 |
| D10 | cold | validate | 1 | 139.69 | 139.69 | 139.69 |
| D10 | warm | open_command_to_first_interactive_ms | 1 | 1861.59 | 1861.59 | 1861.59 |
| D10 | warm | first_draw_and_submit_proxy | 1 | 50.38 | 50.38 | 50.38 |
| D10 | warm | first_projection | 1 | 13.78 | 13.78 | 13.78 |
| D10 | warm | first_tiles | 1 | 38.09 | 38.09 | 38.09 |
| D10 | warm | layout | 1 | 26.39 | 26.39 | 26.39 |
| D10 | warm | probe_click_to_frame_proxy | 1 | 665.15 | 665.15 | 665.15 |
| D10 | warm | read | 1 | 1.20 | 1.20 | 1.20 |
| D10 | warm | scene_build | 1 | 121.18 | 121.18 | 121.18 |
| D10 | warm | validate | 1 | 167.91 | 167.91 | 167.91 |

## 投影观测

| Set | Mode | Scope | Visible nodes p50/p95/max | Aggregates p50/p95/max | Aggregate members p50/p95/max | Visible links p50/p95/max | Labels p50/p95/max | Detail levels | Simplification |
|---|---|---|---|---|---|---|---|---|---|
| D3 | cold | startup | 3000 / 3000 / 3000 | 26 / 26 / 26 | 3000 / 3000 / 3000 | 9000 / 9000 / 9000 | null / null / null | spatial_aggregate=1 | null |
| D3 | cold | group_drag/initial | 9 / 9 / 9 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | group_drag/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 136 / 136 / 136 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | node_drag/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | node_drag/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | pan/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | pan/final | 13 / 13 / 13 | 0 / 0 / 0 | 0 / 0 / 0 | 143 / 143 / 143 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | zoom/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | zoom/final | 60 / 60 / 60 | 0 / 0 / 0 | 0 / 0 / 0 | 252 / 252 / 252 | null / null / null | Reduced=1 | reduced_node_outline+reduced_straight_links+reduced_parallel_merge=1 |
| D3 | warm | startup | 3000 / 3000 / 3000 | 26 / 26 / 26 | 3000 / 3000 / 3000 | 9000 / 9000 / 9000 | null / null / null | spatial_aggregate=1 | null |
| D3 | warm | group_drag/initial | 9 / 9 / 9 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | group_drag/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 136 / 136 / 136 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | node_drag/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | node_drag/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | pan/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | pan/final | 13 / 13 / 13 | 0 / 0 / 0 | 0 / 0 / 0 | 143 / 143 / 143 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | zoom/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | zoom/final | 60 / 60 / 60 | 0 / 0 / 0 | 0 / 0 / 0 | 252 / 252 / 252 | null / null / null | Reduced=1 | reduced_node_outline+reduced_straight_links+reduced_parallel_merge=1 |
| D10 | cold | startup | 10000 / 10000 / 10000 | 21 / 21 / 21 | 10000 / 10000 / 10000 | 30000 / 30000 / 30000 | null / null / null | spatial_aggregate=1 | null |
| D10 | cold | group_drag/initial | 9 / 9 / 9 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | group_drag/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 136 / 136 / 136 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | node_drag/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | node_drag/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | pan/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | pan/final | 13 / 13 / 13 | 0 / 0 / 0 | 0 / 0 / 0 | 143 / 143 / 143 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | zoom/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | zoom/final | 60 / 60 / 60 | 0 / 0 / 0 | 0 / 0 / 0 | 252 / 252 / 252 | null / null / null | Reduced=1 | reduced_node_outline+reduced_straight_links+reduced_parallel_merge=1 |
| D10 | warm | startup | 10000 / 10000 / 10000 | 21 / 21 / 21 | 10000 / 10000 / 10000 | 30000 / 30000 / 30000 | null / null / null | spatial_aggregate=1 | null |
| D10 | warm | group_drag/initial | 9 / 9 / 9 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | group_drag/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 136 / 136 / 136 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | node_drag/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | node_drag/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | pan/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | pan/final | 13 / 13 / 13 | 0 / 0 / 0 | 0 / 0 / 0 | 143 / 143 / 143 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | zoom/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | zoom/final | 60 / 60 / 60 | 0 / 0 / 0 | 0 / 0 / 0 | 252 / 252 / 252 | null / null / null | Reduced=1 | reduced_node_outline+reduced_straight_links+reduced_parallel_merge=1 |

## 渲染计时

desktop 未提供 `render_timing`，对应聚合为 null。

## 失败轮次

- D3 cold round 0：timeout，exit_code=null，timed_out=true，raw_line=1，desktop_output=`desktop/D3-cold/round-00000.jsonl`，stderr=`logs/D3-cold-round-00000.stderr.log`
- D3 warm round 0：timeout，exit_code=null，timed_out=true，raw_line=1，desktop_output=`desktop/D3-warm/rounds.jsonl`，stderr=`logs/D3-warm.stderr.log`
- D10 cold round 0：timeout, duration_mismatch:group_drag，exit_code=null，timed_out=true，raw_line=1，desktop_output=`desktop/D10-cold/round-00000.jsonl`，stderr=`logs/D10-cold-round-00000.stderr.log`
- D10 warm round 0：duration_mismatch:node_drag, timeout，exit_code=null，timed_out=true，raw_line=1，desktop_output=`desktop/D10-warm/rounds.jsonl`，stderr=`logs/D10-warm.stderr.log`

## 总计

- scenarios：4，expected rounds：4，raw records：4，completed：0，failed：4，failure_rate：1.0000
- 缺失或失败字段在 JSON 中为 `null`，不填零，不重跑补齐。
