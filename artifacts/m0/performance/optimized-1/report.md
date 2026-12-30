# EasyTopo M0 基准报告

生成时间：`2026-12-29T16:24:02.096Z`（Unix ms: `1798561442096`）

> **口径：** 提交侧代理、非平台扫描输出。本报告只使用 desktop 记录的 Iced 提交侧代理指标，不能替代平台扫描输出确认，也不代表平台呈现达标。

> 失败策略：Rounds are never retried or dropped. Expected rounds are the denominator, and completed plus failed rounds equals expected rounds.

> 聚合口径：Metrics aggregate every validated raw record, including rounds failed for process or track reasons. Missing or null fields are omitted and never imputed. The count field is the number of actual values.

## 环境

- CPU：Apple M4，10 逻辑核，总内存 16384.0 MiB
- 系统：macOS 26.6.2，架构 arm64
- 系统负载 1m：5.095，热状态：Note: No thermal warning level has been recorded Note: No performance warning level has been recorded Note: No CPU power status has been recorded
- 字体候选：`/Library/Fonts/NotoSansCJK-Regular.ttc`=missing, `/System/Library/Fonts/NotoNastaliq.ttc`=present, `/System/Library/Fonts/NotoSansArmenian.ttc`=present, `/System/Library/Fonts/NotoSansKannada.ttc`=present, `/System/Library/Fonts/NotoSansMyanmar.ttc`=present, `/System/Library/Fonts/NotoSansOriya.ttc`=present, `/System/Library/Fonts/NotoSerifMyanmar.ttc`=present, `/System/Library/Fonts/PingFang.ttc`=missing, `/System/Library/Fonts/Supplemental/NotoSansAdlam-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansAvestan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBamum-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBassaVah-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBatak-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBhaiksuki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBrahmi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBuginese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBuhid-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCJK-Regular.ttc`=missing, `/System/Library/Fonts/Supplemental/NotoSansCanadianAboriginal-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansCarian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCaucasianAlbanian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansChakma-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCham-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCoptic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCuneiform-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCypriot-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansDuployan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansEgyptianHieroglyphs-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansElbasan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGlagolitic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGothic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGunjalaGondi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansHanifiRohingya-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansHanunoo-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansHatran-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansImperialAramaic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansInscriptionalPahlavi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansInscriptionalParthian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansJavanese-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansKaithi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKayahLi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKharoshthi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKhojki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKhudawadi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLepcha-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLimbu-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLinearA-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLinearB-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLisu-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLycian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLydian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMahajani-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMandaic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansManichaean-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMarchen-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMasaramGondi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansMeeteiMayek-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMendeKikakui-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMeroitic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMiao-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansModi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMongolian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMro-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMultani-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNKo-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNabataean-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNagMundari-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNewTaiLue-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNewa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOlChiki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldHungarian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldItalic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldNorthArabian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldPermic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldPersian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldSouthArabian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldTurkic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOsage-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOsmanya-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPahawhHmong-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPalmyrene-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPauCinHau-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPhagsPa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPhoenician-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPsalterPahlavi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansRejang-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSamaritan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSaurashtra-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSharada-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSiddham-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansSoraSompeng-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSundanese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSylotiNagri-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSyriac-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTagalog-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTagbanwa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiLe-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiTham-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiViet-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTakri-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansThaana-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTifinagh-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansTirhuta-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansUgaritic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansVai-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansWancho-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansWarangCiti-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansYi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifAhom-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifBalinese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifNyiakengPuachueHmong-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifYezidi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/PingFang.ttc`=missing, `/Users/w3s/Library/Fonts/NotoSansCJK-Regular.ttc`=missing
- Desktop 二进制：`/Users/w3s/Documents/EasyTopo/target/release/desktop`，7931312 bytes，SHA-256 `84dc13572c03e67b92dec01039f3459b9efd1471725b1a0c3dba383bc26487eb`
- Fixture manifest：`/Users/w3s/Documents/EasyTopo/fixtures/bench/manifest.json`，SHA-256 `66f96b2f3425495f1e06461a58cff7e1adfb98cf7556d6fac6d7bcdd4d14fabb`，generator `1.0.0`，seed `42`，standard `true`
- Fixture D10：`/Users/w3s/Documents/EasyTopo/fixtures/bench/D10.topo.json`，9457735 bytes，SHA-256 `6e507647bfeb00a8aa5b84ebb1de1ca9368b61a3594f0d67f3b1169e1a63f35f`
- Fixture D3：`/Users/w3s/Documents/EasyTopo/fixtures/bench/D3.topo.json`，2837413 bytes，SHA-256 `e85400b49964f240f8feacde5f028fc788fe7656a99a774d689332ed450c8eba`
- Rust：`rustc 1.101.0 (4fe83d837 2026-12-22)`，Cargo：`cargo 1.101.0 (6b5fa4792 2026-12-16)`，Cargo.lock SHA-256：`358d88222ac67f14bdb2dc54b7519795682f6ed3f75a7a2ab249e9af4b750f56`

## 协议

- sets：D3,D10，modes：cold,warm，runs：1，tracks：pan,zoom,node_drag,group_drag，seconds：15
- standard_protocol：`false`，round timeout：105000 ms（default: seconds * tracks + 45s），采样间隔：50 ms
- 非标准原因：runs must be 20
- CPU 口径：percent_of_all_logical_cores (process-tree CPU-time delta / wall-time delta / logical CPU count)；进程累计 CPU 时间按每 50 ms 刷新重算
- presentation_proxy：`iced_frame_observed_after_draw_and_present_call; not platform scanout`

## 场景总览

| Set | Mode | Expected | Raw | Completed | Failed | First interactive ms p50/p95/max | Peak RSS MiB (max) | Peak CPU % all cores p50/p95/max | All OK |
|---|---|---:|---:|---:|---:|---|---:|---:|---|
| D3 | cold | 1 | 1 | 1 | 0 | 457.87 / 457.87 / 457.87 | 343.36 | 19.66 / 19.66 / 19.66 | true |
| D3 | warm | 1 | 1 | 1 | 0 | 358.99 / 358.99 / 358.99 | 337.14 | 19.51 / 19.51 / 19.51 | true |
| D10 | cold | 1 | 1 | 1 | 0 | 2054.13 / 2054.13 / 2054.13 | 486.98 | 20.24 / 20.24 / 20.24 | true |
| D10 | warm | 1 | 1 | 1 | 0 | 1898.47 / 1898.47 / 1898.47 | 467.08 | 28.48 / 28.48 / 28.48 | true |

## 轨迹延迟

| Set | Mode | Track | Records | Frame observed ms p50/p95/max | Frame intervals ms p50/p95/max | Input latency ms p50/p95/max | Clear recovery ms p50/p95/max | Effective frames p50/p95/max |
|---|---|---|---:|---|---|---|---|---|
| D3 | cold | group_drag | 1 | 7353.54 / 14289.25 / 15050.74 | 40.18 / 46.01 / 48.05 | 40.03 / 45.87 / 47.91 | 58.01 / 58.01 / 58.01 | 372.00 / 372.00 / 372.00 |
| D3 | cold | node_drag | 1 | 7394.97 / 14277.20 / 15047.96 | 40.20 / 46.33 / 74.48 | 40.05 / 46.24 / 74.30 | 56.74 / 56.74 / 56.74 | 367.00 / 367.00 / 367.00 |
| D3 | cold | pan | 1 | 7477.30 / 14281.46 / 15023.30 | 20.82 / 23.28 / 43.18 | 20.71 / 23.06 / 42.97 | 23.03 / 23.03 / 23.03 | 707.00 / 707.00 / 707.00 |
| D3 | cold | zoom | 1 | 8034.33 / 14394.39 / 15042.12 | 26.57 / 41.30 / 59.77 | 26.40 / 41.15 / 59.59 | 54.41 / 54.41 / 54.41 | 490.00 / 490.00 / 490.00 |
| D3 | warm | group_drag | 1 | 7362.91 / 14270.76 / 15056.63 | 40.15 / 46.14 / 58.27 | 40.05 / 46.05 / 58.12 | 58.71 / 58.71 / 58.71 | 371.00 / 371.00 / 371.00 |
| D3 | warm | node_drag | 1 | 7346.75 / 14275.51 / 15042.49 | 40.15 / 46.55 / 57.73 | 40.03 / 46.33 / 57.55 | 56.87 / 56.87 / 56.87 | 367.00 / 367.00 / 367.00 |
| D3 | warm | pan | 1 | 7411.57 / 14276.91 / 15024.57 | 21.07 / 23.37 / 42.61 | 20.89 / 23.17 / 42.37 | 23.78 / 23.78 / 23.78 | 704.00 / 704.00 / 704.00 |
| D3 | warm | zoom | 1 | 8046.15 / 14397.40 / 15043.03 | 26.40 / 41.66 / 47.91 | 26.30 / 41.49 / 47.74 | 54.73 / 54.73 / 54.73 | 489.00 / 489.00 / 489.00 |
| D10 | cold | group_drag | 1 | 7360.47 / 14272.43 / 15042.36 | 40.77 / 46.28 / 62.99 | 40.63 / 46.33 / 62.80 | 62.95 / 62.95 / 62.95 | 366.00 / 366.00 / 366.00 |
| D10 | cold | node_drag | 1 | 7357.88 / 14272.49 / 15037.14 | 40.24 / 46.03 / 64.38 | 40.09 / 45.85 / 64.15 | 60.21 / 60.21 / 60.21 | 368.00 / 368.00 / 368.00 |
| D10 | cold | pan | 1 | 7492.48 / 14306.20 / 15041.24 | 21.46 / 23.84 / 43.54 | 21.29 / 23.61 / 39.41 | 24.27 / 24.27 / 24.27 | 691.00 / 691.00 / 691.00 |
| D10 | cold | zoom | 1 | 8017.72 / 14398.06 / 15042.88 | 26.57 / 41.40 / 56.00 | 26.39 / 41.29 / 55.83 | 49.28 / 49.28 / 49.28 | 490.00 / 490.00 / 490.00 |
| D10 | warm | group_drag | 1 | 7367.95 / 14301.86 / 15068.81 | 40.38 / 46.41 / 54.23 | 40.30 / 46.28 / 54.07 | 63.43 / 63.43 / 63.43 | 367.00 / 367.00 / 367.00 |
| D10 | warm | node_drag | 1 | 7397.63 / 14291.28 / 15078.39 | 40.83 / 46.56 / 51.06 | 40.69 / 46.43 / 50.83 | 67.01 / 67.01 / 67.01 | 365.00 / 365.00 / 365.00 |
| D10 | warm | pan | 1 | 7437.61 / 14287.27 / 15031.61 | 21.53 / 24.13 / 40.46 | 21.41 / 23.94 / 40.35 | 23.26 / 23.26 / 23.26 | 687.00 / 687.00 / 687.00 |
| D10 | warm | zoom | 1 | 8008.88 / 14397.39 / 15047.69 | 26.34 / 42.22 / 60.45 | 26.15 / 42.05 / 60.21 | 54.52 / 54.52 / 54.52 | 486.00 / 486.00 / 486.00 |

## 输入、缓存与简化

| Set | Mode | Track | Valid inputs p50/p95/max | Merged p50/p95/max | No change p50/p95/max | Unresponsive p50/p95/max | Cache hits p50/p95/max | Cache misses p50/p95/max | Cache bytes end p50/p95/max | Tile rasters p50/p95/max | Tile raster ms p50/p95/max | Dirty ratio peak p50/p95/max | Labels p50/p95/max | Simplification |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| D3 | cold | group_drag | 899 / 899 / 899 | 527 / 527 / 527 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 111 / 111 / 111 | 24117248 / 24117248 / 24117248 | 111 / 111 / 111 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | cold | node_drag | 899 / 899 / 899 | 532 / 532 / 532 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 120 / 120 / 120 | 27000832 / 27000832 / 27000832 | 120 / 120 / 120 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | cold | pan | 900 / 900 / 900 | 193 / 193 / 193 | 1 / 1 / 1 | 0 / 0 / 0 | 54138 / 54138 / 54138 | 66 / 66 / 66 | 28311552 / 28311552 / 28311552 | 66 / 66 / 66 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D3 | cold | zoom | 900 / 900 / 900 | 410 / 410 / 410 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 68 / 68 / 68 | 33554432 / 33554432 / 33554432 | 68 / 68 / 68 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | group_drag | 899 / 899 / 899 | 528 / 528 / 528 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 107 / 107 / 107 | 24117248 / 24117248 / 24117248 | 107 / 107 / 107 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | node_drag | 899 / 899 / 899 | 532 / 532 / 532 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 110 / 110 / 110 | 27000832 / 27000832 / 27000832 | 110 / 110 / 110 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | pan | 900 / 900 / 900 | 196 / 196 / 196 | 1 / 1 / 1 | 0 / 0 / 0 | 54160 / 54160 / 54160 | 48 / 48 / 48 | 28311552 / 28311552 / 28311552 | 48 / 48 / 48 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D3 | warm | zoom | 900 / 900 / 900 | 411 / 411 / 411 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 78 / 78 / 78 | 33554432 / 33554432 / 33554432 | 78 / 78 / 78 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | group_drag | 899 / 899 / 899 | 533 / 533 / 533 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 76 / 76 / 76 | 24117248 / 24117248 / 24117248 | 76 / 76 / 76 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | node_drag | 899 / 899 / 899 | 531 / 531 / 531 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 108 / 108 / 108 | 27000832 / 27000832 / 27000832 | 108 / 108 / 108 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | pan | 900 / 900 / 900 | 209 / 209 / 209 | 1 / 1 / 1 | 0 / 0 / 0 | 54146 / 54146 / 54146 | 63 / 63 / 63 | 28311552 / 28311552 / 28311552 | 63 / 63 / 63 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D10 | cold | zoom | 900 / 900 / 900 | 410 / 410 / 410 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 69 / 69 / 69 | 33554432 / 33554432 / 33554432 | 69 / 69 / 69 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | group_drag | 899 / 899 / 899 | 532 / 532 / 532 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 109 / 109 / 109 | 24117248 / 24117248 / 24117248 | 109 / 109 / 109 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | node_drag | 899 / 899 / 899 | 534 / 534 / 534 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 104 / 104 / 104 | 27000832 / 27000832 / 27000832 | 104 / 104 / 104 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | pan | 900 / 900 / 900 | 213 / 213 / 213 | 1 / 1 / 1 | 0 / 0 / 0 | 54146 / 54146 / 54146 | 58 / 58 / 58 | 28311552 / 28311552 / 28311552 | 58 / 58 / 58 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D10 | warm | zoom | 900 / 900 / 900 | 414 / 414 / 414 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 66 / 66 / 66 | 33554432 / 33554432 / 33554432 | 66 / 66 / 66 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |

## 启动阶段

| Set | Mode | Phase | Count | p50 ms | p95 ms | max ms |
|---|---|---|---:|---:|---:|---:|
| D3 | cold | open_command_to_first_interactive_ms | 1 | 457.87 | 457.87 | 457.87 |
| D3 | cold | first_draw_and_submit_proxy | 1 | 57.80 | 57.80 | 57.80 |
| D3 | cold | first_projection | 1 | 3.68 | 3.68 | 3.68 |
| D3 | cold | first_tiles | 1 | 70.91 | 70.91 | 70.91 |
| D3 | cold | layout | 1 | 1.78 | 1.78 | 1.78 |
| D3 | cold | probe_click_to_frame_proxy | 1 | 64.30 | 64.30 | 64.30 |
| D3 | cold | read | 1 | 0.44 | 0.44 | 0.44 |
| D3 | cold | scene_build | 1 | 26.37 | 26.37 | 26.37 |
| D3 | cold | validate | 1 | 39.02 | 39.02 | 39.02 |
| D3 | warm | open_command_to_first_interactive_ms | 1 | 358.99 | 358.99 | 358.99 |
| D3 | warm | first_draw_and_submit_proxy | 1 | 51.29 | 51.29 | 51.29 |
| D3 | warm | first_projection | 1 | 3.88 | 3.88 | 3.88 |
| D3 | warm | first_tiles | 1 | 49.61 | 49.61 | 49.61 |
| D3 | warm | layout | 1 | 1.64 | 1.64 | 1.64 |
| D3 | warm | probe_click_to_frame_proxy | 1 | 39.35 | 39.35 | 39.35 |
| D3 | warm | read | 1 | 0.69 | 0.69 | 0.69 |
| D3 | warm | scene_build | 1 | 28.17 | 28.17 | 28.17 |
| D3 | warm | validate | 1 | 38.71 | 38.71 | 38.71 |
| D10 | cold | open_command_to_first_interactive_ms | 1 | 2054.13 | 2054.13 | 2054.13 |
| D10 | cold | first_draw_and_submit_proxy | 1 | 594.21 | 594.21 | 594.21 |
| D10 | cold | first_projection | 1 | 13.52 | 13.52 | 13.52 |
| D10 | cold | first_tiles | 1 | 64.90 | 64.90 | 64.90 |
| D10 | cold | layout | 1 | 5.84 | 5.84 | 5.84 |
| D10 | cold | probe_click_to_frame_proxy | 1 | 365.18 | 365.18 | 365.18 |
| D10 | cold | read | 1 | 1.26 | 1.26 | 1.26 |
| D10 | cold | scene_build | 1 | 92.09 | 92.09 | 92.09 |
| D10 | cold | validate | 1 | 139.31 | 139.31 | 139.31 |
| D10 | warm | open_command_to_first_interactive_ms | 1 | 1898.47 | 1898.47 | 1898.47 |
| D10 | warm | first_draw_and_submit_proxy | 1 | 501.97 | 501.97 | 501.97 |
| D10 | warm | first_projection | 1 | 12.91 | 12.91 | 12.91 |
| D10 | warm | first_tiles | 1 | 68.79 | 68.79 | 68.79 |
| D10 | warm | layout | 1 | 5.40 | 5.40 | 5.40 |
| D10 | warm | probe_click_to_frame_proxy | 1 | 316.70 | 316.70 | 316.70 |
| D10 | warm | read | 1 | 1.75 | 1.75 | 1.75 |
| D10 | warm | scene_build | 1 | 93.68 | 93.68 | 93.68 |
| D10 | warm | validate | 1 | 138.94 | 138.94 | 138.94 |

## 投影观测

| Set | Mode | Scope | Visible nodes p50/p95/max | Aggregates p50/p95/max | Aggregate members p50/p95/max | Visible links p50/p95/max | Labels p50/p95/max | Detail levels | Simplification |
|---|---|---|---|---|---|---|---|---|---|
| D3 | cold | startup | 3000 / 3000 / 3000 | 26 / 26 / 26 | 3000 / 3000 / 3000 | 9000 / 9000 / 9000 | null / null / null | spatial_aggregate=1 | null |
| D3 | cold | group_drag/initial | 9 / 9 / 9 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | group_drag/final | 9 / 9 / 9 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | node_drag/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | node_drag/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | pan/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | pan/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | zoom/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | cold | zoom/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | startup | 3000 / 3000 / 3000 | 26 / 26 / 26 | 3000 / 3000 / 3000 | 9000 / 9000 / 9000 | null / null / null | spatial_aggregate=1 | null |
| D3 | warm | group_drag/initial | 9 / 9 / 9 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | group_drag/final | 9 / 9 / 9 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | node_drag/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | node_drag/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | pan/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | pan/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | zoom/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D3 | warm | zoom/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | startup | 10000 / 10000 / 10000 | 21 / 21 / 21 | 10000 / 10000 / 10000 | 30000 / 30000 / 30000 | null / null / null | spatial_aggregate=1 | null |
| D10 | cold | group_drag/initial | 9 / 9 / 9 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | group_drag/final | 9 / 9 / 9 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | node_drag/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | node_drag/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | pan/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | pan/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | zoom/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | cold | zoom/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | startup | 10000 / 10000 / 10000 | 21 / 21 / 21 | 10000 / 10000 / 10000 | 30000 / 30000 / 30000 | null / null / null | spatial_aggregate=1 | null |
| D10 | warm | group_drag/initial | 9 / 9 / 9 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | group_drag/final | 9 / 9 / 9 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | node_drag/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | node_drag/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | pan/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | pan/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | zoom/initial | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |
| D10 | warm | zoom/final | 11 / 11 / 11 | 0 / 0 / 0 | 0 / 0 / 0 | 130 / 130 / 130 | null / null / null | Detailed=1 | none=1 |

## 渲染计时

- D3 cold group_drag buffer_acquire_count：p50=375.000 ms，p95=375.000 ms，max=375.000 ms，count=1
- D3 cold group_drag buffer_acquire_ms_per_call：p50=0.214 ms，p95=0.214 ms，max=0.214 ms，count=1
- D3 cold group_drag buffer_acquire_ms_total：p50=80.132 ms，p95=80.132 ms，max=80.132 ms，count=1
- D3 cold group_drag composite_count：p50=375.000 ms，p95=375.000 ms，max=375.000 ms，count=1
- D3 cold group_drag composite_ms_per_call：p50=27.996 ms，p95=27.996 ms，max=27.996 ms，count=1
- D3 cold group_drag composite_ms_total：p50=10498.555 ms，p95=10498.555 ms，max=10498.555 ms，count=1
- D3 cold group_drag format_conversion_count：p50=112.000 ms，p95=112.000 ms，max=112.000 ms，count=1
- D3 cold group_drag format_conversion_ms_per_call：p50=0.036 ms，p95=0.036 ms，max=0.036 ms，count=1
- D3 cold group_drag format_conversion_ms_total：p50=4.033 ms，p95=4.033 ms，max=4.033 ms，count=1
- D3 cold group_drag present_count：p50=375.000 ms，p95=375.000 ms，max=375.000 ms，count=1
- D3 cold group_drag present_ms_per_call：p50=10.128 ms，p95=10.128 ms，max=10.128 ms，count=1
- D3 cold group_drag present_ms_total：p50=3798.103 ms，p95=3798.103 ms，max=3798.103 ms，count=1
- D3 cold node_drag buffer_acquire_count：p50=370.000 ms，p95=370.000 ms，max=370.000 ms，count=1
- D3 cold node_drag buffer_acquire_ms_per_call：p50=0.217 ms，p95=0.217 ms，max=0.217 ms，count=1
- D3 cold node_drag buffer_acquire_ms_total：p50=80.133 ms，p95=80.133 ms，max=80.133 ms，count=1
- D3 cold node_drag composite_count：p50=370.000 ms，p95=370.000 ms，max=370.000 ms，count=1
- D3 cold node_drag composite_ms_per_call：p50=28.010 ms，p95=28.010 ms，max=28.010 ms，count=1
- D3 cold node_drag composite_ms_total：p50=10363.793 ms，p95=10363.793 ms，max=10363.793 ms，count=1
- D3 cold node_drag format_conversion_count：p50=128.000 ms，p95=128.000 ms，max=128.000 ms，count=1
- D3 cold node_drag format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D3 cold node_drag format_conversion_ms_total：p50=4.960 ms，p95=4.960 ms，max=4.960 ms，count=1
- D3 cold node_drag present_count：p50=370.000 ms，p95=370.000 ms，max=370.000 ms，count=1
- D3 cold node_drag present_ms_per_call：p50=10.233 ms，p95=10.233 ms，max=10.233 ms，count=1
- D3 cold node_drag present_ms_total：p50=3786.147 ms，p95=3786.147 ms，max=3786.147 ms，count=1
- D3 cold pan buffer_acquire_count：p50=709.000 ms，p95=709.000 ms，max=709.000 ms，count=1
- D3 cold pan buffer_acquire_ms_per_call：p50=0.217 ms，p95=0.217 ms，max=0.217 ms，count=1
- D3 cold pan buffer_acquire_ms_total：p50=153.939 ms，p95=153.939 ms，max=153.939 ms，count=1
- D3 cold pan composite_count：p50=709.000 ms，p95=709.000 ms，max=709.000 ms，count=1
- D3 cold pan composite_ms_per_call：p50=9.216 ms，p95=9.216 ms，max=9.216 ms，count=1
- D3 cold pan composite_ms_total：p50=6534.391 ms，p95=6534.391 ms，max=6534.391 ms，count=1
- D3 cold pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D3 cold pan format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D3 cold pan format_conversion_ms_total：p50=10.407 ms，p95=10.407 ms，max=10.407 ms，count=1
- D3 cold pan present_count：p50=709.000 ms，p95=709.000 ms，max=709.000 ms，count=1
- D3 cold pan present_ms_per_call：p50=10.170 ms，p95=10.170 ms，max=10.170 ms，count=1
- D3 cold pan present_ms_total：p50=7210.627 ms，p95=7210.627 ms，max=7210.627 ms，count=1
- D3 cold zoom buffer_acquire_count：p50=492.000 ms，p95=492.000 ms，max=492.000 ms，count=1
- D3 cold zoom buffer_acquire_ms_per_call：p50=0.212 ms，p95=0.212 ms，max=0.212 ms，count=1
- D3 cold zoom buffer_acquire_ms_total：p50=104.209 ms，p95=104.209 ms，max=104.209 ms，count=1
- D3 cold zoom composite_count：p50=492.000 ms，p95=492.000 ms，max=492.000 ms，count=1
- D3 cold zoom composite_ms_per_call：p50=18.398 ms，p95=18.398 ms，max=18.398 ms，count=1
- D3 cold zoom composite_ms_total：p50=9051.669 ms，p95=9051.669 ms，max=9051.669 ms，count=1
- D3 cold zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D3 cold zoom format_conversion_ms_per_call：p50=0.037 ms，p95=0.037 ms，max=0.037 ms，count=1
- D3 cold zoom format_conversion_ms_total：p50=9.093 ms，p95=9.093 ms，max=9.093 ms，count=1
- D3 cold zoom present_count：p50=492.000 ms，p95=492.000 ms，max=492.000 ms，count=1
- D3 cold zoom present_ms_per_call：p50=10.253 ms，p95=10.253 ms，max=10.253 ms，count=1
- D3 cold zoom present_ms_total：p50=5044.255 ms，p95=5044.255 ms，max=5044.255 ms，count=1
- D3 warm group_drag buffer_acquire_count：p50=374.000 ms，p95=374.000 ms，max=374.000 ms，count=1
- D3 warm group_drag buffer_acquire_ms_per_call：p50=0.212 ms，p95=0.212 ms，max=0.212 ms，count=1
- D3 warm group_drag buffer_acquire_ms_total：p50=79.235 ms，p95=79.235 ms，max=79.235 ms，count=1
- D3 warm group_drag composite_count：p50=374.000 ms，p95=374.000 ms，max=374.000 ms，count=1
- D3 warm group_drag composite_ms_per_call：p50=28.101 ms，p95=28.101 ms，max=28.101 ms，count=1
- D3 warm group_drag composite_ms_total：p50=10509.634 ms，p95=10509.634 ms，max=10509.634 ms，count=1
- D3 warm group_drag format_conversion_count：p50=112.000 ms，p95=112.000 ms，max=112.000 ms，count=1
- D3 warm group_drag format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D3 warm group_drag format_conversion_ms_total：p50=4.226 ms，p95=4.226 ms，max=4.226 ms，count=1
- D3 warm group_drag present_count：p50=374.000 ms，p95=374.000 ms，max=374.000 ms，count=1
- D3 warm group_drag present_ms_per_call：p50=10.137 ms，p95=10.137 ms，max=10.137 ms，count=1
- D3 warm group_drag present_ms_total：p50=3791.363 ms，p95=3791.363 ms，max=3791.363 ms，count=1
- D3 warm node_drag buffer_acquire_count：p50=370.000 ms，p95=370.000 ms，max=370.000 ms，count=1
- D3 warm node_drag buffer_acquire_ms_per_call：p50=0.213 ms，p95=0.213 ms，max=0.213 ms，count=1
- D3 warm node_drag buffer_acquire_ms_total：p50=78.893 ms，p95=78.893 ms，max=78.893 ms，count=1
- D3 warm node_drag composite_count：p50=370.000 ms，p95=370.000 ms，max=370.000 ms，count=1
- D3 warm node_drag composite_ms_per_call：p50=28.046 ms，p95=28.046 ms，max=28.046 ms，count=1
- D3 warm node_drag composite_ms_total：p50=10376.971 ms，p95=10376.971 ms，max=10376.971 ms，count=1
- D3 warm node_drag format_conversion_count：p50=128.000 ms，p95=128.000 ms，max=128.000 ms，count=1
- D3 warm node_drag format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D3 warm node_drag format_conversion_ms_total：p50=4.915 ms，p95=4.915 ms，max=4.915 ms，count=1
- D3 warm node_drag present_count：p50=370.000 ms，p95=370.000 ms，max=370.000 ms，count=1
- D3 warm node_drag present_ms_per_call：p50=10.180 ms，p95=10.180 ms，max=10.180 ms，count=1
- D3 warm node_drag present_ms_total：p50=3766.680 ms，p95=3766.680 ms，max=3766.680 ms，count=1
- D3 warm pan buffer_acquire_count：p50=706.000 ms，p95=706.000 ms，max=706.000 ms，count=1
- D3 warm pan buffer_acquire_ms_per_call：p50=0.220 ms，p95=0.220 ms，max=0.220 ms，count=1
- D3 warm pan buffer_acquire_ms_total：p50=155.464 ms，p95=155.464 ms，max=155.464 ms，count=1
- D3 warm pan composite_count：p50=706.000 ms，p95=706.000 ms，max=706.000 ms，count=1
- D3 warm pan composite_ms_per_call：p50=9.272 ms，p95=9.272 ms，max=9.272 ms，count=1
- D3 warm pan composite_ms_total：p50=6545.847 ms，p95=6545.847 ms，max=6545.847 ms，count=1
- D3 warm pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D3 warm pan format_conversion_ms_per_call：p50=0.040 ms，p95=0.040 ms，max=0.040 ms，count=1
- D3 warm pan format_conversion_ms_total：p50=10.613 ms，p95=10.613 ms，max=10.613 ms，count=1
- D3 warm pan present_count：p50=706.000 ms，p95=706.000 ms，max=706.000 ms，count=1
- D3 warm pan present_ms_per_call：p50=10.177 ms，p95=10.177 ms，max=10.177 ms，count=1
- D3 warm pan present_ms_total：p50=7184.744 ms，p95=7184.744 ms，max=7184.744 ms，count=1
- D3 warm zoom buffer_acquire_count：p50=491.000 ms，p95=491.000 ms，max=491.000 ms，count=1
- D3 warm zoom buffer_acquire_ms_per_call：p50=0.216 ms，p95=0.216 ms，max=0.216 ms，count=1
- D3 warm zoom buffer_acquire_ms_total：p50=106.014 ms，p95=106.014 ms，max=106.014 ms，count=1
- D3 warm zoom composite_count：p50=491.000 ms，p95=491.000 ms，max=491.000 ms，count=1
- D3 warm zoom composite_ms_per_call：p50=18.395 ms，p95=18.395 ms，max=18.395 ms，count=1
- D3 warm zoom composite_ms_total：p50=9032.016 ms，p95=9032.016 ms，max=9032.016 ms，count=1
- D3 warm zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D3 warm zoom format_conversion_ms_per_call：p50=0.037 ms，p95=0.037 ms，max=0.037 ms，count=1
- D3 warm zoom format_conversion_ms_total：p50=9.015 ms，p95=9.015 ms，max=9.015 ms，count=1
- D3 warm zoom present_count：p50=491.000 ms，p95=491.000 ms，max=491.000 ms，count=1
- D3 warm zoom present_ms_per_call：p50=10.287 ms，p95=10.287 ms，max=10.287 ms，count=1
- D3 warm zoom present_ms_total：p50=5050.833 ms，p95=5050.833 ms，max=5050.833 ms，count=1
- D10 cold group_drag buffer_acquire_count：p50=369.000 ms，p95=369.000 ms，max=369.000 ms，count=1
- D10 cold group_drag buffer_acquire_ms_per_call：p50=0.216 ms，p95=0.216 ms，max=0.216 ms，count=1
- D10 cold group_drag buffer_acquire_ms_total：p50=79.589 ms，p95=79.589 ms，max=79.589 ms，count=1
- D10 cold group_drag composite_count：p50=369.000 ms，p95=369.000 ms，max=369.000 ms，count=1
- D10 cold group_drag composite_ms_per_call：p50=28.432 ms，p95=28.432 ms，max=28.432 ms，count=1
- D10 cold group_drag composite_ms_total：p50=10491.435 ms，p95=10491.435 ms，max=10491.435 ms，count=1
- D10 cold group_drag format_conversion_count：p50=112.000 ms，p95=112.000 ms，max=112.000 ms，count=1
- D10 cold group_drag format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 cold group_drag format_conversion_ms_total：p50=4.204 ms，p95=4.204 ms，max=4.204 ms，count=1
- D10 cold group_drag present_count：p50=369.000 ms，p95=369.000 ms，max=369.000 ms，count=1
- D10 cold group_drag present_ms_per_call：p50=10.271 ms，p95=10.271 ms，max=10.271 ms，count=1
- D10 cold group_drag present_ms_total：p50=3789.987 ms，p95=3789.987 ms，max=3789.987 ms，count=1
- D10 cold node_drag buffer_acquire_count：p50=371.000 ms，p95=371.000 ms，max=371.000 ms，count=1
- D10 cold node_drag buffer_acquire_ms_per_call：p50=0.210 ms，p95=0.210 ms，max=0.210 ms，count=1
- D10 cold node_drag buffer_acquire_ms_total：p50=78.021 ms，p95=78.021 ms，max=78.021 ms，count=1
- D10 cold node_drag composite_count：p50=371.000 ms，p95=371.000 ms，max=371.000 ms，count=1
- D10 cold node_drag composite_ms_per_call：p50=27.906 ms，p95=27.906 ms，max=27.906 ms，count=1
- D10 cold node_drag composite_ms_total：p50=10352.949 ms，p95=10352.949 ms，max=10352.949 ms，count=1
- D10 cold node_drag format_conversion_count：p50=128.000 ms，p95=128.000 ms，max=128.000 ms，count=1
- D10 cold node_drag format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 cold node_drag format_conversion_ms_total：p50=4.860 ms，p95=4.860 ms，max=4.860 ms，count=1
- D10 cold node_drag present_count：p50=371.000 ms，p95=371.000 ms，max=371.000 ms，count=1
- D10 cold node_drag present_ms_per_call：p50=10.159 ms，p95=10.159 ms，max=10.159 ms，count=1
- D10 cold node_drag present_ms_total：p50=3769.078 ms，p95=3769.078 ms，max=3769.078 ms，count=1
- D10 cold pan buffer_acquire_count：p50=693.000 ms，p95=693.000 ms，max=693.000 ms，count=1
- D10 cold pan buffer_acquire_ms_per_call：p50=0.216 ms，p95=0.216 ms，max=0.216 ms，count=1
- D10 cold pan buffer_acquire_ms_total：p50=149.578 ms，p95=149.578 ms，max=149.578 ms，count=1
- D10 cold pan composite_count：p50=693.000 ms，p95=693.000 ms，max=693.000 ms，count=1
- D10 cold pan composite_ms_per_call：p50=9.310 ms，p95=9.310 ms，max=9.310 ms，count=1
- D10 cold pan composite_ms_total：p50=6452.164 ms，p95=6452.164 ms，max=6452.164 ms，count=1
- D10 cold pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D10 cold pan format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 cold pan format_conversion_ms_total：p50=9.958 ms，p95=9.958 ms，max=9.958 ms，count=1
- D10 cold pan present_count：p50=693.000 ms，p95=693.000 ms，max=693.000 ms，count=1
- D10 cold pan present_ms_per_call：p50=10.223 ms，p95=10.223 ms，max=10.223 ms，count=1
- D10 cold pan present_ms_total：p50=7084.221 ms，p95=7084.221 ms，max=7084.221 ms，count=1
- D10 cold zoom buffer_acquire_count：p50=492.000 ms，p95=492.000 ms，max=492.000 ms，count=1
- D10 cold zoom buffer_acquire_ms_per_call：p50=0.214 ms，p95=0.214 ms，max=0.214 ms，count=1
- D10 cold zoom buffer_acquire_ms_total：p50=105.387 ms，p95=105.387 ms，max=105.387 ms，count=1
- D10 cold zoom composite_count：p50=492.000 ms，p95=492.000 ms，max=492.000 ms，count=1
- D10 cold zoom composite_ms_per_call：p50=18.367 ms，p95=18.367 ms，max=18.367 ms，count=1
- D10 cold zoom composite_ms_total：p50=9036.561 ms，p95=9036.561 ms，max=9036.561 ms，count=1
- D10 cold zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D10 cold zoom format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 cold zoom format_conversion_ms_total：p50=9.347 ms，p95=9.347 ms，max=9.347 ms，count=1
- D10 cold zoom present_count：p50=492.000 ms，p95=492.000 ms，max=492.000 ms，count=1
- D10 cold zoom present_ms_per_call：p50=10.274 ms，p95=10.274 ms，max=10.274 ms，count=1
- D10 cold zoom present_ms_total：p50=5054.852 ms，p95=5054.852 ms，max=5054.852 ms，count=1
- D10 warm group_drag buffer_acquire_count：p50=370.000 ms，p95=370.000 ms，max=370.000 ms，count=1
- D10 warm group_drag buffer_acquire_ms_per_call：p50=0.217 ms，p95=0.217 ms，max=0.217 ms，count=1
- D10 warm group_drag buffer_acquire_ms_total：p50=80.136 ms，p95=80.136 ms，max=80.136 ms，count=1
- D10 warm group_drag composite_count：p50=370.000 ms，p95=370.000 ms，max=370.000 ms，count=1
- D10 warm group_drag composite_ms_per_call：p50=28.369 ms，p95=28.369 ms，max=28.369 ms，count=1
- D10 warm group_drag composite_ms_total：p50=10496.384 ms，p95=10496.384 ms，max=10496.384 ms，count=1
- D10 warm group_drag format_conversion_count：p50=112.000 ms，p95=112.000 ms，max=112.000 ms，count=1
- D10 warm group_drag format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 warm group_drag format_conversion_ms_total：p50=4.262 ms，p95=4.262 ms，max=4.262 ms，count=1
- D10 warm group_drag present_count：p50=370.000 ms，p95=370.000 ms，max=370.000 ms，count=1
- D10 warm group_drag present_ms_per_call：p50=10.305 ms，p95=10.305 ms，max=10.305 ms，count=1
- D10 warm group_drag present_ms_total：p50=3812.937 ms，p95=3812.937 ms，max=3812.937 ms，count=1
- D10 warm node_drag buffer_acquire_count：p50=368.000 ms，p95=368.000 ms，max=368.000 ms，count=1
- D10 warm node_drag buffer_acquire_ms_per_call：p50=0.214 ms，p95=0.214 ms，max=0.214 ms，count=1
- D10 warm node_drag buffer_acquire_ms_total：p50=78.852 ms，p95=78.852 ms，max=78.852 ms，count=1
- D10 warm node_drag composite_count：p50=368.000 ms，p95=368.000 ms，max=368.000 ms，count=1
- D10 warm node_drag composite_ms_per_call：p50=28.256 ms，p95=28.256 ms，max=28.256 ms，count=1
- D10 warm node_drag composite_ms_total：p50=10398.323 ms，p95=10398.323 ms，max=10398.323 ms，count=1
- D10 warm node_drag format_conversion_count：p50=128.000 ms，p95=128.000 ms，max=128.000 ms，count=1
- D10 warm node_drag format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D10 warm node_drag format_conversion_ms_total：p50=4.949 ms，p95=4.949 ms，max=4.949 ms，count=1
- D10 warm node_drag present_count：p50=368.000 ms，p95=368.000 ms，max=368.000 ms，count=1
- D10 warm node_drag present_ms_per_call：p50=10.204 ms，p95=10.204 ms，max=10.204 ms，count=1
- D10 warm node_drag present_ms_total：p50=3755.137 ms，p95=3755.137 ms，max=3755.137 ms，count=1
- D10 warm pan buffer_acquire_count：p50=688.000 ms，p95=688.000 ms，max=688.000 ms，count=1
- D10 warm pan buffer_acquire_ms_per_call：p50=0.221 ms，p95=0.221 ms，max=0.221 ms，count=1
- D10 warm pan buffer_acquire_ms_total：p50=152.263 ms，p95=152.263 ms，max=152.263 ms，count=1
- D10 warm pan composite_count：p50=688.000 ms，p95=688.000 ms，max=688.000 ms，count=1
- D10 warm pan composite_ms_per_call：p50=9.415 ms，p95=9.415 ms，max=9.415 ms，count=1
- D10 warm pan composite_ms_total：p50=6477.831 ms，p95=6477.831 ms，max=6477.831 ms，count=1
- D10 warm pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D10 warm pan format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 warm pan format_conversion_ms_total：p50=10.007 ms，p95=10.007 ms，max=10.007 ms，count=1
- D10 warm pan present_count：p50=688.000 ms，p95=688.000 ms，max=688.000 ms，count=1
- D10 warm pan present_ms_per_call：p50=10.302 ms，p95=10.302 ms，max=10.302 ms，count=1
- D10 warm pan present_ms_total：p50=7087.607 ms，p95=7087.607 ms，max=7087.607 ms，count=1
- D10 warm zoom buffer_acquire_count：p50=488.000 ms，p95=488.000 ms，max=488.000 ms，count=1
- D10 warm zoom buffer_acquire_ms_per_call：p50=0.219 ms，p95=0.219 ms，max=0.219 ms，count=1
- D10 warm zoom buffer_acquire_ms_total：p50=106.970 ms，p95=106.970 ms，max=106.970 ms，count=1
- D10 warm zoom composite_count：p50=488.000 ms，p95=488.000 ms，max=488.000 ms，count=1
- D10 warm zoom composite_ms_per_call：p50=18.503 ms，p95=18.503 ms，max=18.503 ms，count=1
- D10 warm zoom composite_ms_total：p50=9029.518 ms，p95=9029.518 ms，max=9029.518 ms，count=1
- D10 warm zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D10 warm zoom format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 warm zoom format_conversion_ms_total：p50=9.217 ms，p95=9.217 ms，max=9.217 ms，count=1
- D10 warm zoom present_count：p50=488.000 ms，p95=488.000 ms，max=488.000 ms，count=1
- D10 warm zoom present_ms_per_call：p50=10.346 ms，p95=10.346 ms，max=10.346 ms，count=1
- D10 warm zoom present_ms_total：p50=5048.659 ms，p95=5048.659 ms，max=5048.659 ms，count=1

## 失败轮次

无失败轮次。

## 总计

- scenarios：4，expected rounds：4，raw records：4，completed：4，failed：0，failure_rate：0.0000
- 缺失或失败字段在 JSON 中为 `null`，不填零，不重跑补齐。
