# EasyTopo M0 基准报告

生成时间：`2026-12-29T18:43:36.236Z`（Unix ms: `1798569816236`）

> **口径：** 提交侧代理、非平台扫描输出。本报告只使用 desktop 记录的 Iced 提交侧代理指标，不能替代平台扫描输出确认，也不代表平台呈现达标。

> 失败策略：Rounds are never retried or dropped. Expected rounds are the denominator, and completed plus failed rounds equals expected rounds.

> 聚合口径：Metrics aggregate every validated raw record, including rounds failed for process or track reasons. Missing or null fields are omitted and never imputed. The count field is the number of actual values.

## 环境

- CPU：Apple M4，10 逻辑核，总内存 16384.0 MiB
- 系统：macOS 26.6.2，架构 arm64
- 系统负载 1m：4.265，热状态：Note: No thermal warning level has been recorded Note: No performance warning level has been recorded Note: No CPU power status has been recorded
- 字体候选：`/Library/Fonts/NotoSansCJK-Regular.ttc`=missing, `/System/Library/Fonts/NotoNastaliq.ttc`=present, `/System/Library/Fonts/NotoSansArmenian.ttc`=present, `/System/Library/Fonts/NotoSansKannada.ttc`=present, `/System/Library/Fonts/NotoSansMyanmar.ttc`=present, `/System/Library/Fonts/NotoSansOriya.ttc`=present, `/System/Library/Fonts/NotoSerifMyanmar.ttc`=present, `/System/Library/Fonts/PingFang.ttc`=missing, `/System/Library/Fonts/Supplemental/NotoSansAdlam-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansAvestan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBamum-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBassaVah-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBatak-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBhaiksuki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBrahmi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBuginese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBuhid-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCJK-Regular.ttc`=missing, `/System/Library/Fonts/Supplemental/NotoSansCanadianAboriginal-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansCarian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCaucasianAlbanian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansChakma-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCham-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCoptic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCuneiform-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCypriot-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansDuployan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansEgyptianHieroglyphs-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansElbasan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGlagolitic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGothic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGunjalaGondi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansHanifiRohingya-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansHanunoo-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansHatran-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansImperialAramaic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansInscriptionalPahlavi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansInscriptionalParthian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansJavanese-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansKaithi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKayahLi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKharoshthi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKhojki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKhudawadi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLepcha-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLimbu-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLinearA-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLinearB-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLisu-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLycian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLydian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMahajani-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMandaic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansManichaean-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMarchen-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMasaramGondi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansMeeteiMayek-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMendeKikakui-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMeroitic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMiao-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansModi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMongolian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMro-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMultani-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNKo-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNabataean-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNagMundari-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNewTaiLue-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNewa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOlChiki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldHungarian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldItalic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldNorthArabian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldPermic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldPersian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldSouthArabian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldTurkic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOsage-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOsmanya-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPahawhHmong-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPalmyrene-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPauCinHau-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPhagsPa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPhoenician-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPsalterPahlavi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansRejang-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSamaritan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSaurashtra-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSharada-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSiddham-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansSoraSompeng-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSundanese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSylotiNagri-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSyriac-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTagalog-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTagbanwa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiLe-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiTham-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiViet-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTakri-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansThaana-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTifinagh-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansTirhuta-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansUgaritic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansVai-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansWancho-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansWarangCiti-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansYi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifAhom-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifBalinese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifNyiakengPuachueHmong-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifYezidi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/PingFang.ttc`=missing, `/Users/w3s/Library/Fonts/NotoSansCJK-Regular.ttc`=missing
- Desktop 二进制：`/Users/w3s/Documents/EasyTopo/target/release/desktop`，8119120 bytes，SHA-256 `ae735b105c7a328e29f96298d39c4a214084015089b618b4efd29812e211ef4a`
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
| D3 | cold | 1 | 1 | 1 | 0 | 266.21 / 266.21 / 266.21 | 321.72 | 18.43 / 18.43 / 18.43 | true |
| D3 | warm | 1 | 1 | 1 | 0 | 308.30 / 308.30 / 308.30 | 343.03 | 18.61 / 18.61 / 18.61 | true |
| D10 | cold | 1 | 1 | 1 | 0 | 537.46 / 537.46 / 537.46 | 430.80 | 19.92 / 19.92 / 19.92 | true |
| D10 | warm | 1 | 1 | 1 | 0 | 594.99 / 594.99 / 594.99 | 454.77 | 20.28 / 20.28 / 20.28 | true |

## 轨迹延迟

| Set | Mode | Track | Records | Frame observed ms p50/p95/max | Frame intervals ms p50/p95/max | Input latency ms p50/p95/max | Clear recovery ms p50/p95/max | Effective frames p50/p95/max |
|---|---|---|---:|---|---|---|---|---|
| D3 | cold | group_drag | 1 | 7445.76 / 14283.88 / 15033.73 | 24.54 / 26.73 / 41.48 | 24.53 / 26.73 / 41.47 | 51.24 / 51.24 / 51.24 | 608.00 / 608.00 / 608.00 |
| D3 | cold | node_drag | 1 | 7526.73 / 14291.28 / 15035.46 | 23.71 / 25.10 / 57.74 | 23.70 / 25.10 / 57.74 | 48.21 / 48.21 / 48.21 | 629.00 / 629.00 / 629.00 |
| D3 | cold | pan | 1 | 7482.94 / 14302.22 / 15037.12 | 20.76 / 23.32 / 54.86 | 20.78 / 23.31 / 42.49 | 21.50 / 21.50 / 21.50 | 715.00 / 715.00 / 715.00 |
| D3 | cold | zoom | 1 | 7415.86 / 14277.86 / 15023.99 | 19.92 / 22.04 / 38.34 | 19.92 / 22.04 / 38.33 | 45.20 / 45.20 / 45.20 | 743.00 / 743.00 / 743.00 |
| D3 | warm | group_drag | 1 | 7441.95 / 14280.44 / 15039.26 | 24.44 / 26.70 / 30.81 | 24.44 / 26.74 / 30.80 | 51.04 / 51.04 / 51.04 | 612.00 / 612.00 / 612.00 |
| D3 | warm | node_drag | 1 | 7491.53 / 14290.73 / 15043.32 | 23.77 / 24.96 / 41.37 | 23.77 / 24.95 / 41.36 | 49.20 / 49.20 / 49.20 | 629.00 / 629.00 / 629.00 |
| D3 | warm | pan | 1 | 7460.78 / 14244.40 / 15024.92 | 20.35 / 22.55 / 44.21 | 20.35 / 22.55 / 44.21 | 21.47 / 21.47 / 21.47 | 725.00 / 725.00 / 725.00 |
| D3 | warm | zoom | 1 | 7453.59 / 14285.70 / 15026.12 | 19.81 / 22.01 / 41.18 | 19.80 / 22.01 / 41.17 | 45.25 / 45.25 / 45.25 | 748.00 / 748.00 / 748.00 |
| D10 | cold | group_drag | 1 | 7431.94 / 14292.14 / 15051.29 | 24.66 / 26.19 / 46.89 | 24.67 / 26.20 / 46.89 | 56.11 / 56.11 / 56.11 | 609.00 / 609.00 / 609.00 |
| D10 | cold | node_drag | 1 | 7515.64 / 14297.92 / 15052.39 | 23.97 / 25.03 / 43.56 | 23.97 / 25.05 / 43.55 | 52.53 / 52.53 / 52.53 | 624.00 / 624.00 / 624.00 |
| D10 | cold | pan | 1 | 7416.69 / 14289.54 / 15023.21 | 20.73 / 23.42 / 47.04 | 20.76 / 23.42 / 47.03 | 22.13 / 22.13 / 22.13 | 711.00 / 711.00 / 711.00 |
| D10 | cold | zoom | 1 | 7426.00 / 14283.86 / 15034.26 | 19.95 / 22.48 / 39.54 | 19.94 / 22.43 / 39.53 | 45.71 / 45.71 / 45.71 | 740.00 / 740.00 / 740.00 |
| D10 | warm | group_drag | 1 | 7373.26 / 14263.80 / 15042.72 | 25.17 / 27.27 / 45.81 | 25.17 / 27.29 / 45.80 | 62.81 / 62.81 / 62.81 | 593.00 / 593.00 / 593.00 |
| D10 | warm | node_drag | 1 | 7473.19 / 14205.75 / 15034.87 | 24.15 / 26.36 / 44.00 | 24.14 / 26.37 / 43.99 | 52.06 / 52.06 / 52.06 | 615.00 / 615.00 / 615.00 |
| D10 | warm | pan | 1 | 7497.10 / 14306.66 / 15036.05 | 20.92 / 22.87 / 29.92 | 20.94 / 22.88 / 33.02 | 21.92 / 21.92 / 21.92 | 711.00 / 711.00 / 711.00 |
| D10 | warm | zoom | 1 | 7399.97 / 14290.63 / 15026.49 | 20.06 / 22.56 / 38.67 | 20.05 / 22.57 / 38.67 | 44.98 / 44.98 / 44.98 | 734.00 / 734.00 / 734.00 |

## 输入、缓存与简化

| Set | Mode | Track | Valid inputs p50/p95/max | Merged p50/p95/max | No change p50/p95/max | Unresponsive p50/p95/max | Cache hits p50/p95/max | Cache misses p50/p95/max | Cache bytes end p50/p95/max | Tile rasters p50/p95/max | Tile raster ms p50/p95/max | Dirty ratio peak p50/p95/max | Labels p50/p95/max | Simplification |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| D3 | cold | group_drag | 899 / 899 / 899 | 291 / 291 / 291 | 2 / 2 / 2 | 0 / 0 / 0 | 75 / 75 / 75 | 42 / 42 / 42 | 14680064 / 14680064 / 14680064 | 42 / 42 / 42 | null / null / null | 0.357 / 0.357 / 0.357 | null / null / null | none=1 |
| D3 | cold | node_drag | 899 / 899 / 899 | 270 / 270 / 270 | 2 / 2 / 2 | 0 / 0 / 0 | 81 / 81 / 81 | 47 / 47 / 47 | 16777216 / 16777216 / 16777216 | 47 / 47 / 47 | null / null / null | 0.391 / 0.391 / 0.391 | null / null / null | none=1 |
| D3 | cold | pan | 900 / 900 / 900 | 185 / 185 / 185 | 1 / 1 / 1 | 0 / 0 / 0 | 54160 / 54160 / 54160 | 50 / 50 / 50 | 28311552 / 28311552 / 28311552 | 50 / 50 / 50 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D3 | cold | zoom | 900 / 900 / 900 | 157 / 157 / 157 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 64 / 64 / 64 | 33554432 / 33554432 / 33554432 | 64 / 64 / 64 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | group_drag | 899 / 899 / 899 | 287 / 287 / 287 | 2 / 2 / 2 | 0 / 0 / 0 | 75 / 75 / 75 | 39 / 39 / 39 | 14680064 / 14680064 / 14680064 | 39 / 39 / 39 | null / null / null | 0.357 / 0.357 / 0.357 | null / null / null | none=1 |
| D3 | warm | node_drag | 899 / 899 / 899 | 270 / 270 / 270 | 2 / 2 / 2 | 0 / 0 / 0 | 81 / 81 / 81 | 47 / 47 / 47 | 16777216 / 16777216 / 16777216 | 47 / 47 / 47 | null / null / null | 0.391 / 0.391 / 0.391 | null / null / null | none=1 |
| D3 | warm | pan | 900 / 900 / 900 | 175 / 175 / 175 | 1 / 1 / 1 | 0 / 0 / 0 | 54160 / 54160 / 54160 | 59 / 59 / 59 | 28311552 / 28311552 / 28311552 | 59 / 59 / 59 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D3 | warm | zoom | 900 / 900 / 900 | 152 / 152 / 152 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 64 / 64 / 64 | 33554432 / 33554432 / 33554432 | 64 / 64 / 64 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | group_drag | 899 / 899 / 899 | 290 / 290 / 290 | 2 / 2 / 2 | 0 / 0 / 0 | 75 / 75 / 75 | 37 / 37 / 37 | 14680064 / 14680064 / 14680064 | 37 / 37 / 37 | null / null / null | 0.357 / 0.357 / 0.357 | null / null / null | none=1 |
| D10 | cold | node_drag | 899 / 899 / 899 | 275 / 275 / 275 | 2 / 2 / 2 | 0 / 0 / 0 | 81 / 81 / 81 | 48 / 48 / 48 | 16777216 / 16777216 / 16777216 | 48 / 48 / 48 | null / null / null | 0.391 / 0.391 / 0.391 | null / null / null | none=1 |
| D10 | cold | pan | 900 / 900 / 900 | 189 / 189 / 189 | 1 / 1 / 1 | 0 / 0 / 0 | 54146 / 54146 / 54146 | 60 / 60 / 60 | 28311552 / 28311552 / 28311552 | 60 / 60 / 60 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D10 | cold | zoom | 900 / 900 / 900 | 160 / 160 / 160 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 64 / 64 / 64 | 33554432 / 33554432 / 33554432 | 64 / 64 / 64 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | group_drag | 899 / 899 / 899 | 306 / 306 / 306 | 2 / 2 / 2 | 0 / 0 / 0 | 75 / 75 / 75 | 37 / 37 / 37 | 14680064 / 14680064 / 14680064 | 37 / 37 / 37 | null / null / null | 0.357 / 0.357 / 0.357 | null / null / null | none=1 |
| D10 | warm | node_drag | 899 / 899 / 899 | 284 / 284 / 284 | 2 / 2 / 2 | 0 / 0 / 0 | 81 / 81 / 81 | 49 / 49 / 49 | 16777216 / 16777216 / 16777216 | 49 / 49 / 49 | null / null / null | 0.391 / 0.391 / 0.391 | null / null / null | none=1 |
| D10 | warm | pan | 900 / 900 / 900 | 189 / 189 / 189 | 1 / 1 / 1 | 0 / 0 / 0 | 54146 / 54146 / 54146 | 60 / 60 / 60 | 28311552 / 28311552 / 28311552 | 60 / 60 / 60 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D10 | warm | zoom | 900 / 900 / 900 | 166 / 166 / 166 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 64 / 64 / 64 | 33554432 / 33554432 / 33554432 | 64 / 64 / 64 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |

## 启动阶段

| Set | Mode | Phase | Count | p50 ms | p95 ms | max ms |
|---|---|---|---:|---:|---:|---:|
| D3 | cold | open_command_to_first_interactive_ms | 1 | 266.21 | 266.21 | 266.21 |
| D3 | cold | first_draw_and_submit_proxy | 1 | 16.98 | 16.98 | 16.98 |
| D3 | cold | first_projection | 1 | 4.00 | 4.00 | 4.00 |
| D3 | cold | first_tiles | 1 | 33.82 | 33.82 | 33.82 |
| D3 | cold | layout | 1 | 1.73 | 1.73 | 1.73 |
| D3 | cold | probe_click_to_frame_proxy | 1 | 38.69 | 38.69 | 38.69 |
| D3 | cold | read | 1 | 0.50 | 0.50 | 0.50 |
| D3 | cold | scene_build | 1 | 27.21 | 27.21 | 27.21 |
| D3 | cold | validate | 1 | 36.52 | 36.52 | 36.52 |
| D3 | warm | open_command_to_first_interactive_ms | 1 | 308.30 | 308.30 | 308.30 |
| D3 | warm | first_draw_and_submit_proxy | 1 | 27.86 | 27.86 | 27.86 |
| D3 | warm | first_projection | 1 | 3.70 | 3.70 | 3.70 |
| D3 | warm | first_tiles | 1 | 57.52 | 57.52 | 57.52 |
| D3 | warm | layout | 1 | 2.11 | 2.11 | 2.11 |
| D3 | warm | probe_click_to_frame_proxy | 1 | 32.36 | 32.36 | 32.36 |
| D3 | warm | read | 1 | 0.75 | 0.75 | 0.75 |
| D3 | warm | scene_build | 1 | 29.18 | 29.18 | 29.18 |
| D3 | warm | validate | 1 | 40.96 | 40.96 | 40.96 |
| D10 | cold | open_command_to_first_interactive_ms | 1 | 537.46 | 537.46 | 537.46 |
| D10 | cold | first_draw_and_submit_proxy | 1 | 29.31 | 29.31 | 29.31 |
| D10 | cold | first_projection | 1 | 13.74 | 13.74 | 13.74 |
| D10 | cold | first_tiles | 1 | 71.33 | 71.33 | 71.33 |
| D10 | cold | layout | 1 | 7.00 | 7.00 | 7.00 |
| D10 | cold | probe_click_to_frame_proxy | 1 | 28.08 | 28.08 | 28.08 |
| D10 | cold | read | 1 | 2.01 | 2.01 | 2.01 |
| D10 | cold | scene_build | 1 | 95.67 | 95.67 | 95.67 |
| D10 | cold | validate | 1 | 144.67 | 144.67 | 144.67 |
| D10 | warm | open_command_to_first_interactive_ms | 1 | 594.99 | 594.99 | 594.99 |
| D10 | warm | first_draw_and_submit_proxy | 1 | 30.03 | 30.03 | 30.03 |
| D10 | warm | first_projection | 1 | 13.20 | 13.20 | 13.20 |
| D10 | warm | first_tiles | 1 | 68.88 | 68.88 | 68.88 |
| D10 | warm | layout | 1 | 7.32 | 7.32 | 7.32 |
| D10 | warm | probe_click_to_frame_proxy | 1 | 27.28 | 27.28 | 27.28 |
| D10 | warm | read | 1 | 1.32 | 1.32 | 1.32 |
| D10 | warm | scene_build | 1 | 94.31 | 94.31 | 94.31 |
| D10 | warm | validate | 1 | 138.02 | 138.02 | 138.02 |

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

- D3 cold group_drag buffer_acquire_count：p50=611.000 ms，p95=611.000 ms，max=611.000 ms，count=1
- D3 cold group_drag buffer_acquire_ms_per_call：p50=0.218 ms，p95=0.218 ms，max=0.218 ms，count=1
- D3 cold group_drag buffer_acquire_ms_total：p50=133.364 ms，p95=133.364 ms，max=133.364 ms，count=1
- D3 cold group_drag composite_count：p50=611.000 ms，p95=611.000 ms，max=611.000 ms，count=1
- D3 cold group_drag composite_ms_per_call：p50=13.620 ms，p95=13.620 ms，max=13.620 ms，count=1
- D3 cold group_drag composite_ms_total：p50=8321.582 ms，p95=8321.582 ms，max=8321.582 ms，count=1
- D3 cold group_drag format_conversion_count：p50=36.000 ms，p95=36.000 ms，max=36.000 ms，count=1
- D3 cold group_drag format_conversion_ms_per_call：p50=0.036 ms，p95=0.036 ms，max=0.036 ms，count=1
- D3 cold group_drag format_conversion_ms_total：p50=1.285 ms，p95=1.285 ms，max=1.285 ms，count=1
- D3 cold group_drag present_count：p50=611.000 ms，p95=611.000 ms，max=611.000 ms，count=1
- D3 cold group_drag present_ms_per_call：p50=10.385 ms，p95=10.385 ms，max=10.385 ms，count=1
- D3 cold group_drag present_ms_total：p50=6345.178 ms，p95=6345.178 ms，max=6345.178 ms，count=1
- D3 cold node_drag buffer_acquire_count：p50=632.000 ms，p95=632.000 ms，max=632.000 ms，count=1
- D3 cold node_drag buffer_acquire_ms_per_call：p50=0.222 ms，p95=0.222 ms，max=0.222 ms，count=1
- D3 cold node_drag buffer_acquire_ms_total：p50=140.372 ms，p95=140.372 ms，max=140.372 ms，count=1
- D3 cold node_drag composite_count：p50=632.000 ms，p95=632.000 ms，max=632.000 ms，count=1
- D3 cold node_drag composite_ms_per_call：p50=12.823 ms，p95=12.823 ms，max=12.823 ms，count=1
- D3 cold node_drag composite_ms_total：p50=8103.904 ms，p95=8103.904 ms，max=8103.904 ms，count=1
- D3 cold node_drag format_conversion_count：p50=46.000 ms，p95=46.000 ms，max=46.000 ms，count=1
- D3 cold node_drag format_conversion_ms_per_call：p50=0.036 ms，p95=0.036 ms，max=0.036 ms，count=1
- D3 cold node_drag format_conversion_ms_total：p50=1.635 ms，p95=1.635 ms，max=1.635 ms，count=1
- D3 cold node_drag present_count：p50=632.000 ms，p95=632.000 ms，max=632.000 ms，count=1
- D3 cold node_drag present_ms_per_call：p50=10.374 ms，p95=10.374 ms，max=10.374 ms，count=1
- D3 cold node_drag present_ms_total：p50=6556.435 ms，p95=6556.435 ms，max=6556.435 ms，count=1
- D3 cold pan buffer_acquire_count：p50=717.000 ms，p95=717.000 ms，max=717.000 ms，count=1
- D3 cold pan buffer_acquire_ms_per_call：p50=0.226 ms，p95=0.226 ms，max=0.226 ms，count=1
- D3 cold pan buffer_acquire_ms_total：p50=162.165 ms，p95=162.165 ms，max=162.165 ms，count=1
- D3 cold pan composite_count：p50=717.000 ms，p95=717.000 ms，max=717.000 ms，count=1
- D3 cold pan composite_ms_per_call：p50=9.502 ms，p95=9.502 ms，max=9.502 ms，count=1
- D3 cold pan composite_ms_total：p50=6813.048 ms，p95=6813.048 ms，max=6813.048 ms，count=1
- D3 cold pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D3 cold pan format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D3 cold pan format_conversion_ms_total：p50=10.037 ms，p95=10.037 ms，max=10.037 ms，count=1
- D3 cold pan present_count：p50=717.000 ms，p95=717.000 ms，max=717.000 ms，count=1
- D3 cold pan present_ms_per_call：p50=10.408 ms，p95=10.408 ms，max=10.408 ms，count=1
- D3 cold pan present_ms_total：p50=7462.523 ms，p95=7462.523 ms，max=7462.523 ms，count=1
- D3 cold zoom buffer_acquire_count：p50=745.000 ms，p95=745.000 ms，max=745.000 ms，count=1
- D3 cold zoom buffer_acquire_ms_per_call：p50=0.222 ms，p95=0.222 ms，max=0.222 ms，count=1
- D3 cold zoom buffer_acquire_ms_total：p50=165.533 ms，p95=165.533 ms，max=165.533 ms，count=1
- D3 cold zoom composite_count：p50=745.000 ms，p95=745.000 ms，max=745.000 ms，count=1
- D3 cold zoom composite_ms_per_call：p50=9.231 ms，p95=9.231 ms，max=9.231 ms，count=1
- D3 cold zoom composite_ms_total：p50=6877.155 ms，p95=6877.155 ms，max=6877.155 ms，count=1
- D3 cold zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D3 cold zoom format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D3 cold zoom format_conversion_ms_total：p50=9.460 ms，p95=9.460 ms，max=9.460 ms，count=1
- D3 cold zoom present_count：p50=745.000 ms，p95=745.000 ms，max=745.000 ms，count=1
- D3 cold zoom present_ms_per_call：p50=10.428 ms，p95=10.428 ms，max=10.428 ms，count=1
- D3 cold zoom present_ms_total：p50=7768.983 ms，p95=7768.983 ms，max=7768.983 ms，count=1
- D3 warm group_drag buffer_acquire_count：p50=615.000 ms，p95=615.000 ms，max=615.000 ms，count=1
- D3 warm group_drag buffer_acquire_ms_per_call：p50=0.224 ms，p95=0.224 ms，max=0.224 ms，count=1
- D3 warm group_drag buffer_acquire_ms_total：p50=137.521 ms，p95=137.521 ms，max=137.521 ms，count=1
- D3 warm group_drag composite_count：p50=615.000 ms，p95=615.000 ms，max=615.000 ms，count=1
- D3 warm group_drag composite_ms_per_call：p50=13.539 ms，p95=13.539 ms，max=13.539 ms，count=1
- D3 warm group_drag composite_ms_total：p50=8326.377 ms，p95=8326.377 ms，max=8326.377 ms，count=1
- D3 warm group_drag format_conversion_count：p50=36.000 ms，p95=36.000 ms，max=36.000 ms，count=1
- D3 warm group_drag format_conversion_ms_per_call：p50=0.036 ms，p95=0.036 ms，max=0.036 ms，count=1
- D3 warm group_drag format_conversion_ms_total：p50=1.304 ms，p95=1.304 ms，max=1.304 ms，count=1
- D3 warm group_drag present_count：p50=615.000 ms，p95=615.000 ms，max=615.000 ms，count=1
- D3 warm group_drag present_ms_per_call：p50=10.309 ms，p95=10.309 ms，max=10.309 ms，count=1
- D3 warm group_drag present_ms_total：p50=6339.983 ms，p95=6339.983 ms，max=6339.983 ms，count=1
- D3 warm node_drag buffer_acquire_count：p50=632.000 ms，p95=632.000 ms，max=632.000 ms，count=1
- D3 warm node_drag buffer_acquire_ms_per_call：p50=0.221 ms，p95=0.221 ms，max=0.221 ms，count=1
- D3 warm node_drag buffer_acquire_ms_total：p50=139.870 ms，p95=139.870 ms，max=139.870 ms，count=1
- D3 warm node_drag composite_count：p50=632.000 ms，p95=632.000 ms，max=632.000 ms，count=1
- D3 warm node_drag composite_ms_per_call：p50=12.905 ms，p95=12.905 ms，max=12.905 ms，count=1
- D3 warm node_drag composite_ms_total：p50=8156.005 ms，p95=8156.005 ms，max=8156.005 ms，count=1
- D3 warm node_drag format_conversion_count：p50=46.000 ms，p95=46.000 ms，max=46.000 ms，count=1
- D3 warm node_drag format_conversion_ms_per_call：p50=0.036 ms，p95=0.036 ms，max=0.036 ms，count=1
- D3 warm node_drag format_conversion_ms_total：p50=1.657 ms，p95=1.657 ms，max=1.657 ms，count=1
- D3 warm node_drag present_count：p50=632.000 ms，p95=632.000 ms，max=632.000 ms，count=1
- D3 warm node_drag present_ms_per_call：p50=10.296 ms，p95=10.296 ms，max=10.296 ms，count=1
- D3 warm node_drag present_ms_total：p50=6507.233 ms，p95=6507.233 ms，max=6507.233 ms，count=1
- D3 warm pan buffer_acquire_count：p50=726.000 ms，p95=726.000 ms，max=726.000 ms，count=1
- D3 warm pan buffer_acquire_ms_per_call：p50=0.222 ms，p95=0.222 ms，max=0.222 ms，count=1
- D3 warm pan buffer_acquire_ms_total：p50=161.135 ms，p95=161.135 ms，max=161.135 ms，count=1
- D3 warm pan composite_count：p50=726.000 ms，p95=726.000 ms，max=726.000 ms，count=1
- D3 warm pan composite_ms_per_call：p50=9.387 ms，p95=9.387 ms，max=9.387 ms，count=1
- D3 warm pan composite_ms_total：p50=6815.090 ms，p95=6815.090 ms，max=6815.090 ms，count=1
- D3 warm pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D3 warm pan format_conversion_ms_per_call：p50=0.040 ms，p95=0.040 ms，max=0.040 ms，count=1
- D3 warm pan format_conversion_ms_total：p50=10.431 ms，p95=10.431 ms，max=10.431 ms，count=1
- D3 warm pan present_count：p50=726.000 ms，p95=726.000 ms，max=726.000 ms，count=1
- D3 warm pan present_ms_per_call：p50=10.276 ms，p95=10.276 ms，max=10.276 ms，count=1
- D3 warm pan present_ms_total：p50=7460.647 ms，p95=7460.647 ms，max=7460.647 ms，count=1
- D3 warm zoom buffer_acquire_count：p50=750.000 ms，p95=750.000 ms，max=750.000 ms，count=1
- D3 warm zoom buffer_acquire_ms_per_call：p50=0.221 ms，p95=0.221 ms，max=0.221 ms，count=1
- D3 warm zoom buffer_acquire_ms_total：p50=165.977 ms，p95=165.977 ms，max=165.977 ms，count=1
- D3 warm zoom composite_count：p50=750.000 ms，p95=750.000 ms，max=750.000 ms，count=1
- D3 warm zoom composite_ms_per_call：p50=9.185 ms，p95=9.185 ms，max=9.185 ms，count=1
- D3 warm zoom composite_ms_total：p50=6888.732 ms，p95=6888.732 ms，max=6888.732 ms，count=1
- D3 warm zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D3 warm zoom format_conversion_ms_per_call：p50=0.037 ms，p95=0.037 ms，max=0.037 ms，count=1
- D3 warm zoom format_conversion_ms_total：p50=9.051 ms，p95=9.051 ms，max=9.051 ms，count=1
- D3 warm zoom present_count：p50=750.000 ms，p95=750.000 ms，max=750.000 ms，count=1
- D3 warm zoom present_ms_per_call：p50=10.346 ms，p95=10.346 ms，max=10.346 ms，count=1
- D3 warm zoom present_ms_total：p50=7759.574 ms，p95=7759.574 ms，max=7759.574 ms，count=1
- D10 cold group_drag buffer_acquire_count：p50=612.000 ms，p95=612.000 ms，max=612.000 ms，count=1
- D10 cold group_drag buffer_acquire_ms_per_call：p50=0.221 ms，p95=0.221 ms，max=0.221 ms，count=1
- D10 cold group_drag buffer_acquire_ms_total：p50=135.457 ms，p95=135.457 ms，max=135.457 ms，count=1
- D10 cold group_drag composite_count：p50=612.000 ms，p95=612.000 ms，max=612.000 ms，count=1
- D10 cold group_drag composite_ms_per_call：p50=13.534 ms，p95=13.534 ms，max=13.534 ms，count=1
- D10 cold group_drag composite_ms_total：p50=8282.830 ms，p95=8282.830 ms，max=8282.830 ms，count=1
- D10 cold group_drag format_conversion_count：p50=35.000 ms，p95=35.000 ms，max=35.000 ms，count=1
- D10 cold group_drag format_conversion_ms_per_call：p50=0.037 ms，p95=0.037 ms，max=0.037 ms，count=1
- D10 cold group_drag format_conversion_ms_total：p50=1.285 ms，p95=1.285 ms，max=1.285 ms，count=1
- D10 cold group_drag present_count：p50=612.000 ms，p95=612.000 ms，max=612.000 ms，count=1
- D10 cold group_drag present_ms_per_call：p50=10.324 ms，p95=10.324 ms，max=10.324 ms，count=1
- D10 cold group_drag present_ms_total：p50=6318.442 ms，p95=6318.442 ms，max=6318.442 ms，count=1
- D10 cold node_drag buffer_acquire_count：p50=627.000 ms，p95=627.000 ms，max=627.000 ms，count=1
- D10 cold node_drag buffer_acquire_ms_per_call：p50=0.219 ms，p95=0.219 ms，max=0.219 ms，count=1
- D10 cold node_drag buffer_acquire_ms_total：p50=137.024 ms，p95=137.024 ms，max=137.024 ms，count=1
- D10 cold node_drag composite_count：p50=627.000 ms，p95=627.000 ms，max=627.000 ms，count=1
- D10 cold node_drag composite_ms_per_call：p50=12.891 ms，p95=12.891 ms，max=12.891 ms，count=1
- D10 cold node_drag composite_ms_total：p50=8082.457 ms，p95=8082.457 ms，max=8082.457 ms，count=1
- D10 cold node_drag format_conversion_count：p50=45.000 ms，p95=45.000 ms，max=45.000 ms，count=1
- D10 cold node_drag format_conversion_ms_per_call：p50=0.036 ms，p95=0.036 ms，max=0.036 ms，count=1
- D10 cold node_drag format_conversion_ms_total：p50=1.632 ms，p95=1.632 ms，max=1.632 ms，count=1
- D10 cold node_drag present_count：p50=627.000 ms，p95=627.000 ms，max=627.000 ms，count=1
- D10 cold node_drag present_ms_per_call：p50=10.270 ms，p95=10.270 ms，max=10.270 ms，count=1
- D10 cold node_drag present_ms_total：p50=6439.075 ms，p95=6439.075 ms，max=6439.075 ms，count=1
- D10 cold pan buffer_acquire_count：p50=712.000 ms，p95=712.000 ms，max=712.000 ms，count=1
- D10 cold pan buffer_acquire_ms_per_call：p50=0.221 ms，p95=0.221 ms，max=0.221 ms，count=1
- D10 cold pan buffer_acquire_ms_total：p50=157.489 ms，p95=157.489 ms，max=157.489 ms，count=1
- D10 cold pan composite_count：p50=712.000 ms，p95=712.000 ms，max=712.000 ms，count=1
- D10 cold pan composite_ms_per_call：p50=9.433 ms，p95=9.433 ms，max=9.433 ms，count=1
- D10 cold pan composite_ms_total：p50=6716.483 ms，p95=6716.483 ms，max=6716.483 ms，count=1
- D10 cold pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D10 cold pan format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D10 cold pan format_conversion_ms_total：p50=10.372 ms，p95=10.372 ms，max=10.372 ms，count=1
- D10 cold pan present_count：p50=712.000 ms，p95=712.000 ms，max=712.000 ms，count=1
- D10 cold pan present_ms_per_call：p50=10.309 ms，p95=10.309 ms，max=10.309 ms，count=1
- D10 cold pan present_ms_total：p50=7339.719 ms，p95=7339.719 ms，max=7339.719 ms，count=1
- D10 cold zoom buffer_acquire_count：p50=742.000 ms，p95=742.000 ms，max=742.000 ms，count=1
- D10 cold zoom buffer_acquire_ms_per_call：p50=0.221 ms，p95=0.221 ms，max=0.221 ms，count=1
- D10 cold zoom buffer_acquire_ms_total：p50=164.239 ms，p95=164.239 ms，max=164.239 ms，count=1
- D10 cold zoom composite_count：p50=742.000 ms，p95=742.000 ms，max=742.000 ms，count=1
- D10 cold zoom composite_ms_per_call：p50=9.208 ms，p95=9.208 ms，max=9.208 ms，count=1
- D10 cold zoom composite_ms_total：p50=6832.065 ms，p95=6832.065 ms，max=6832.065 ms，count=1
- D10 cold zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D10 cold zoom format_conversion_ms_per_call：p50=0.037 ms，p95=0.037 ms，max=0.037 ms，count=1
- D10 cold zoom format_conversion_ms_total：p50=9.012 ms，p95=9.012 ms，max=9.012 ms，count=1
- D10 cold zoom present_count：p50=742.000 ms，p95=742.000 ms，max=742.000 ms，count=1
- D10 cold zoom present_ms_per_call：p50=10.392 ms，p95=10.392 ms，max=10.392 ms，count=1
- D10 cold zoom present_ms_total：p50=7710.737 ms，p95=7710.737 ms，max=7710.737 ms，count=1
- D10 warm group_drag buffer_acquire_count：p50=596.000 ms，p95=596.000 ms，max=596.000 ms，count=1
- D10 warm group_drag buffer_acquire_ms_per_call：p50=0.221 ms，p95=0.221 ms，max=0.221 ms，count=1
- D10 warm group_drag buffer_acquire_ms_total：p50=131.897 ms，p95=131.897 ms，max=131.897 ms，count=1
- D10 warm group_drag composite_count：p50=596.000 ms，p95=596.000 ms，max=596.000 ms，count=1
- D10 warm group_drag composite_ms_per_call：p50=13.900 ms，p95=13.900 ms，max=13.900 ms，count=1
- D10 warm group_drag composite_ms_total：p50=8284.421 ms，p95=8284.421 ms，max=8284.421 ms，count=1
- D10 warm group_drag format_conversion_count：p50=35.000 ms，p95=35.000 ms，max=35.000 ms，count=1
- D10 warm group_drag format_conversion_ms_per_call：p50=0.037 ms，p95=0.037 ms，max=0.037 ms，count=1
- D10 warm group_drag format_conversion_ms_total：p50=1.289 ms，p95=1.289 ms，max=1.289 ms，count=1
- D10 warm group_drag present_count：p50=596.000 ms，p95=596.000 ms，max=596.000 ms，count=1
- D10 warm group_drag present_ms_per_call：p50=10.590 ms，p95=10.590 ms，max=10.590 ms，count=1
- D10 warm group_drag present_ms_total：p50=6311.377 ms，p95=6311.377 ms，max=6311.377 ms，count=1
- D10 warm node_drag buffer_acquire_count：p50=618.000 ms，p95=618.000 ms，max=618.000 ms，count=1
- D10 warm node_drag buffer_acquire_ms_per_call：p50=0.220 ms，p95=0.220 ms，max=0.220 ms，count=1
- D10 warm node_drag buffer_acquire_ms_total：p50=135.744 ms，p95=135.744 ms，max=135.744 ms，count=1
- D10 warm node_drag composite_count：p50=618.000 ms，p95=618.000 ms，max=618.000 ms，count=1
- D10 warm node_drag composite_ms_per_call：p50=13.087 ms，p95=13.087 ms，max=13.087 ms，count=1
- D10 warm node_drag composite_ms_total：p50=8087.480 ms，p95=8087.480 ms，max=8087.480 ms，count=1
- D10 warm node_drag format_conversion_count：p50=45.000 ms，p95=45.000 ms，max=45.000 ms，count=1
- D10 warm node_drag format_conversion_ms_per_call：p50=0.036 ms，p95=0.036 ms，max=0.036 ms，count=1
- D10 warm node_drag format_conversion_ms_total：p50=1.621 ms，p95=1.621 ms，max=1.621 ms，count=1
- D10 warm node_drag present_count：p50=618.000 ms，p95=618.000 ms，max=618.000 ms，count=1
- D10 warm node_drag present_ms_per_call：p50=10.404 ms，p95=10.404 ms，max=10.404 ms，count=1
- D10 warm node_drag present_ms_total：p50=6429.486 ms，p95=6429.486 ms，max=6429.486 ms，count=1
- D10 warm pan buffer_acquire_count：p50=713.000 ms，p95=713.000 ms，max=713.000 ms，count=1
- D10 warm pan buffer_acquire_ms_per_call：p50=0.220 ms，p95=0.220 ms，max=0.220 ms，count=1
- D10 warm pan buffer_acquire_ms_total：p50=156.998 ms，p95=156.998 ms，max=156.998 ms，count=1
- D10 warm pan composite_count：p50=713.000 ms，p95=713.000 ms，max=713.000 ms，count=1
- D10 warm pan composite_ms_per_call：p50=9.447 ms，p95=9.447 ms，max=9.447 ms，count=1
- D10 warm pan composite_ms_total：p50=6736.018 ms，p95=6736.018 ms，max=6736.018 ms，count=1
- D10 warm pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D10 warm pan format_conversion_ms_per_call：p50=0.040 ms，p95=0.040 ms，max=0.040 ms，count=1
- D10 warm pan format_conversion_ms_total：p50=10.480 ms，p95=10.480 ms，max=10.480 ms，count=1
- D10 warm pan present_count：p50=713.000 ms，p95=713.000 ms，max=713.000 ms，count=1
- D10 warm pan present_ms_per_call：p50=10.275 ms，p95=10.275 ms，max=10.275 ms，count=1
- D10 warm pan present_ms_total：p50=7325.975 ms，p95=7325.975 ms，max=7325.975 ms，count=1
- D10 warm zoom buffer_acquire_count：p50=736.000 ms，p95=736.000 ms，max=736.000 ms，count=1
- D10 warm zoom buffer_acquire_ms_per_call：p50=0.223 ms，p95=0.223 ms，max=0.223 ms，count=1
- D10 warm zoom buffer_acquire_ms_total：p50=164.185 ms，p95=164.185 ms，max=164.185 ms，count=1
- D10 warm zoom composite_count：p50=736.000 ms，p95=736.000 ms，max=736.000 ms，count=1
- D10 warm zoom composite_ms_per_call：p50=9.312 ms，p95=9.312 ms，max=9.312 ms，count=1
- D10 warm zoom composite_ms_total：p50=6853.488 ms，p95=6853.488 ms，max=6853.488 ms，count=1
- D10 warm zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D10 warm zoom format_conversion_ms_per_call：p50=0.037 ms，p95=0.037 ms，max=0.037 ms，count=1
- D10 warm zoom format_conversion_ms_total：p50=9.091 ms，p95=9.091 ms，max=9.091 ms，count=1
- D10 warm zoom present_count：p50=736.000 ms，p95=736.000 ms，max=736.000 ms，count=1
- D10 warm zoom present_ms_per_call：p50=10.433 ms，p95=10.433 ms，max=10.433 ms，count=1
- D10 warm zoom present_ms_total：p50=7678.777 ms，p95=7678.777 ms，max=7678.777 ms，count=1

## 失败轮次

无失败轮次。

## 总计

- scenarios：4，expected rounds：4，raw records：4，completed：4，failed：0，failure_rate：0.0000
- 缺失或失败字段在 JSON 中为 `null`，不填零，不重跑补齐。
