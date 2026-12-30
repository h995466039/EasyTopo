# EasyTopo M0 基准报告

生成时间：`2026-12-29T17:23:29.705Z`（Unix ms: `1798565009705`）

> **口径：** 提交侧代理、非平台扫描输出。本报告只使用 desktop 记录的 Iced 提交侧代理指标，不能替代平台扫描输出确认，也不代表平台呈现达标。

> 失败策略：Rounds are never retried or dropped. Expected rounds are the denominator, and completed plus failed rounds equals expected rounds.

> 聚合口径：Metrics aggregate every validated raw record, including rounds failed for process or track reasons. Missing or null fields are omitted and never imputed. The count field is the number of actual values.

## 环境

- CPU：Apple M4，10 逻辑核，总内存 16384.0 MiB
- 系统：macOS 26.6.2，架构 arm64
- 系统负载 1m：3.598，热状态：Note: No thermal warning level has been recorded Note: No performance warning level has been recorded Note: No CPU power status has been recorded
- 字体候选：`/Library/Fonts/NotoSansCJK-Regular.ttc`=missing, `/System/Library/Fonts/NotoNastaliq.ttc`=present, `/System/Library/Fonts/NotoSansArmenian.ttc`=present, `/System/Library/Fonts/NotoSansKannada.ttc`=present, `/System/Library/Fonts/NotoSansMyanmar.ttc`=present, `/System/Library/Fonts/NotoSansOriya.ttc`=present, `/System/Library/Fonts/NotoSerifMyanmar.ttc`=present, `/System/Library/Fonts/PingFang.ttc`=missing, `/System/Library/Fonts/Supplemental/NotoSansAdlam-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansAvestan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBamum-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBassaVah-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBatak-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBhaiksuki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBrahmi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBuginese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBuhid-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCJK-Regular.ttc`=missing, `/System/Library/Fonts/Supplemental/NotoSansCanadianAboriginal-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansCarian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCaucasianAlbanian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansChakma-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCham-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCoptic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCuneiform-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCypriot-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansDuployan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansEgyptianHieroglyphs-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansElbasan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGlagolitic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGothic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGunjalaGondi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansHanifiRohingya-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansHanunoo-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansHatran-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansImperialAramaic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansInscriptionalPahlavi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansInscriptionalParthian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansJavanese-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansKaithi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKayahLi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKharoshthi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKhojki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKhudawadi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLepcha-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLimbu-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLinearA-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLinearB-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLisu-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLycian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLydian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMahajani-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMandaic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansManichaean-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMarchen-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMasaramGondi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansMeeteiMayek-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMendeKikakui-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMeroitic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMiao-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansModi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMongolian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMro-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMultani-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNKo-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNabataean-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNagMundari-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNewTaiLue-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNewa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOlChiki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldHungarian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldItalic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldNorthArabian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldPermic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldPersian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldSouthArabian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldTurkic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOsage-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOsmanya-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPahawhHmong-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPalmyrene-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPauCinHau-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPhagsPa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPhoenician-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPsalterPahlavi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansRejang-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSamaritan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSaurashtra-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSharada-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSiddham-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansSoraSompeng-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSundanese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSylotiNagri-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSyriac-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTagalog-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTagbanwa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiLe-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiTham-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiViet-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTakri-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansThaana-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTifinagh-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansTirhuta-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansUgaritic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansVai-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansWancho-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansWarangCiti-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansYi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifAhom-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifBalinese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifNyiakengPuachueHmong-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifYezidi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/PingFang.ttc`=missing, `/Users/w3s/Library/Fonts/NotoSansCJK-Regular.ttc`=missing
- Desktop 二进制：`/Users/w3s/Documents/EasyTopo/target/release/desktop`，8016432 bytes，SHA-256 `c375c949dabe07143eb7870bf34ed28931d058985bff50515e2e153ffe2015f1`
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
| D3 | cold | 1 | 1 | 1 | 0 | 336.11 / 336.11 / 336.11 | 355.42 | 18.49 / 18.49 / 18.49 | true |
| D3 | warm | 1 | 1 | 1 | 0 | 243.23 / 243.23 / 243.23 | 321.31 | 18.03 / 18.03 / 18.03 | true |
| D10 | cold | 1 | 1 | 1 | 0 | 460.35 / 460.35 / 460.35 | 442.38 | 19.82 / 19.82 / 19.82 | true |
| D10 | warm | 1 | 1 | 1 | 0 | 441.69 / 441.69 / 441.69 | 443.59 | 20.09 / 20.09 / 20.09 | true |

## 轨迹延迟

| Set | Mode | Track | Records | Frame observed ms p50/p95/max | Frame intervals ms p50/p95/max | Input latency ms p50/p95/max | Clear recovery ms p50/p95/max | Effective frames p50/p95/max |
|---|---|---|---:|---|---|---|---|---|
| D3 | cold | group_drag | 1 | 7438.53 / 14276.23 / 15042.64 | 24.01 / 25.46 / 54.72 | 24.00 / 25.54 / 54.71 | 51.72 / 51.72 / 51.72 | 626.00 / 626.00 / 626.00 |
| D3 | cold | node_drag | 1 | 7503.05 / 14291.49 / 15028.15 | 23.52 / 24.73 / 40.31 | 23.52 / 24.73 / 40.31 | 47.45 / 47.45 / 47.45 | 636.00 / 636.00 / 636.00 |
| D3 | cold | pan | 1 | 7513.51 / 14302.63 / 15032.70 | 20.25 / 22.52 / 39.34 | 20.23 / 22.48 / 39.34 | 21.86 / 21.86 / 21.86 | 726.00 / 726.00 / 726.00 |
| D3 | cold | zoom | 1 | 7421.58 / 14285.75 / 15025.83 | 19.73 / 22.04 / 39.36 | 19.73 / 22.03 / 39.35 | 44.78 / 44.78 / 44.78 | 751.00 / 751.00 / 751.00 |
| D3 | warm | group_drag | 1 | 7482.59 / 14295.13 / 15049.78 | 23.77 / 25.42 / 38.47 | 23.77 / 25.42 / 38.47 | 50.60 / 50.60 / 50.60 | 630.00 / 630.00 / 630.00 |
| D3 | warm | node_drag | 1 | 7525.59 / 14288.77 / 15046.90 | 23.34 / 24.55 / 26.72 | 23.34 / 24.55 / 36.54 | 47.59 / 47.59 / 47.59 | 641.00 / 641.00 / 641.00 |
| D3 | warm | pan | 1 | 7479.72 / 14285.68 / 15022.20 | 20.35 / 22.34 / 47.18 | 20.33 / 22.36 / 47.17 | 21.68 / 21.68 / 21.68 | 728.00 / 728.00 / 728.00 |
| D3 | warm | zoom | 1 | 7482.90 / 14292.63 / 15036.64 | 19.71 / 22.10 / 35.55 | 19.71 / 22.09 / 35.43 | 44.82 / 44.82 / 44.82 | 751.00 / 751.00 / 751.00 |
| D10 | cold | group_drag | 1 | 7457.44 / 14265.85 / 15037.92 | 24.04 / 25.50 / 33.40 | 24.05 / 25.51 / 33.40 | 56.71 / 56.71 / 56.71 | 623.00 / 623.00 / 623.00 |
| D10 | cold | node_drag | 1 | 7492.85 / 14291.72 / 15036.37 | 23.66 / 24.99 / 65.04 | 23.66 / 24.99 / 65.04 | 52.15 / 52.15 / 52.15 | 629.00 / 629.00 / 629.00 |
| D10 | cold | pan | 1 | 7526.25 / 14300.22 / 15031.08 | 20.95 / 22.91 / 32.35 | 20.95 / 22.90 / 32.87 | 22.10 / 22.10 / 22.10 | 710.00 / 710.00 / 710.00 |
| D10 | cold | zoom | 1 | 7439.20 / 14285.29 / 15033.01 | 19.95 / 22.26 / 38.65 | 19.95 / 22.25 / 38.65 | 44.77 / 44.77 / 44.77 | 742.00 / 742.00 / 742.00 |
| D10 | warm | group_drag | 1 | 7451.45 / 14256.64 / 15048.56 | 24.17 / 25.51 / 55.92 | 24.17 / 25.51 / 55.91 | 71.82 / 71.82 / 71.82 | 621.00 / 621.00 / 621.00 |
| D10 | warm | node_drag | 1 | 7511.87 / 14297.44 / 15046.50 | 23.76 / 24.90 / 42.76 | 23.75 / 24.89 / 42.76 | 51.31 / 51.31 / 51.31 | 630.00 / 630.00 / 630.00 |
| D10 | warm | pan | 1 | 7476.59 / 14307.38 / 15034.45 | 20.67 / 22.70 / 47.51 | 20.66 / 22.70 / 48.88 | 22.32 / 22.32 / 22.32 | 716.00 / 716.00 / 716.00 |
| D10 | warm | zoom | 1 | 7456.36 / 14273.33 / 15024.82 | 19.95 / 22.21 / 40.66 | 19.94 / 22.20 / 40.66 | 45.64 / 45.64 / 45.64 | 743.00 / 743.00 / 743.00 |

## 输入、缓存与简化

| Set | Mode | Track | Valid inputs p50/p95/max | Merged p50/p95/max | No change p50/p95/max | Unresponsive p50/p95/max | Cache hits p50/p95/max | Cache misses p50/p95/max | Cache bytes end p50/p95/max | Tile rasters p50/p95/max | Tile raster ms p50/p95/max | Dirty ratio peak p50/p95/max | Labels p50/p95/max | Simplification |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| D3 | cold | group_drag | 899 / 899 / 899 | 273 / 273 / 273 | 2 / 2 / 2 | 0 / 0 / 0 | 75 / 75 / 75 | 37 / 37 / 37 | 14680064 / 14680064 / 14680064 | 37 / 37 / 37 | null / null / null | 0.357 / 0.357 / 0.357 | null / null / null | none=1 |
| D3 | cold | node_drag | 899 / 899 / 899 | 263 / 263 / 263 | 2 / 2 / 2 | 0 / 0 / 0 | 81 / 81 / 81 | 47 / 47 / 47 | 16777216 / 16777216 / 16777216 | 47 / 47 / 47 | null / null / null | 0.391 / 0.391 / 0.391 | null / null / null | none=1 |
| D3 | cold | pan | 900 / 900 / 900 | 174 / 174 / 174 | 1 / 1 / 1 | 0 / 0 / 0 | 54153 / 54153 / 54153 | 52 / 52 / 52 | 28311552 / 28311552 / 28311552 | 52 / 52 / 52 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D3 | cold | zoom | 900 / 900 / 900 | 149 / 149 / 149 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 64 / 64 / 64 | 33554432 / 33554432 / 33554432 | 64 / 64 / 64 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | group_drag | 899 / 899 / 899 | 269 / 269 / 269 | 2 / 2 / 2 | 0 / 0 / 0 | 75 / 75 / 75 | 37 / 37 / 37 | 14680064 / 14680064 / 14680064 | 37 / 37 / 37 | null / null / null | 0.357 / 0.357 / 0.357 | null / null / null | none=1 |
| D3 | warm | node_drag | 899 / 899 / 899 | 258 / 258 / 258 | 2 / 2 / 2 | 0 / 0 / 0 | 81 / 81 / 81 | 47 / 47 / 47 | 16777216 / 16777216 / 16777216 | 47 / 47 / 47 | null / null / null | 0.391 / 0.391 / 0.391 | null / null / null | none=1 |
| D3 | warm | pan | 900 / 900 / 900 | 172 / 172 / 172 | 1 / 1 / 1 | 0 / 0 / 0 | 54137 / 54137 / 54137 | 65 / 65 / 65 | 28311552 / 28311552 / 28311552 | 65 / 65 / 65 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D3 | warm | zoom | 900 / 900 / 900 | 149 / 149 / 149 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 64 / 64 / 64 | 33554432 / 33554432 / 33554432 | 64 / 64 / 64 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | group_drag | 899 / 899 / 899 | 276 / 276 / 276 | 2 / 2 / 2 | 0 / 0 / 0 | 75 / 75 / 75 | 37 / 37 / 37 | 14680064 / 14680064 / 14680064 | 37 / 37 / 37 | null / null / null | 0.357 / 0.357 / 0.357 | null / null / null | none=1 |
| D10 | cold | node_drag | 899 / 899 / 899 | 270 / 270 / 270 | 2 / 2 / 2 | 0 / 0 / 0 | 81 / 81 / 81 | 47 / 47 / 47 | 16777216 / 16777216 / 16777216 | 47 / 47 / 47 | null / null / null | 0.391 / 0.391 / 0.391 | null / null / null | none=1 |
| D10 | cold | pan | 900 / 900 / 900 | 190 / 190 / 190 | 1 / 1 / 1 | 0 / 0 / 0 | 54153 / 54153 / 54153 | 55 / 55 / 55 | 28311552 / 28311552 / 28311552 | 55 / 55 / 55 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D10 | cold | zoom | 900 / 900 / 900 | 158 / 158 / 158 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 64 / 64 / 64 | 33554432 / 33554432 / 33554432 | 64 / 64 / 64 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | group_drag | 899 / 899 / 899 | 278 / 278 / 278 | 2 / 2 / 2 | 0 / 0 / 0 | 75 / 75 / 75 | 37 / 37 / 37 | 14680064 / 14680064 / 14680064 | 37 / 37 / 37 | null / null / null | 0.357 / 0.357 / 0.357 | null / null / null | none=1 |
| D10 | warm | node_drag | 899 / 899 / 899 | 269 / 269 / 269 | 2 / 2 / 2 | 0 / 0 / 0 | 81 / 81 / 81 | 50 / 50 / 50 | 16777216 / 16777216 / 16777216 | 50 / 50 / 50 | null / null / null | 0.391 / 0.391 / 0.391 | null / null / null | none=1 |
| D10 | warm | pan | 900 / 900 / 900 | 184 / 184 / 184 | 1 / 1 / 1 | 0 / 0 / 0 | 54148 / 54148 / 54148 | 53 / 53 / 53 | 28311552 / 28311552 / 28311552 | 53 / 53 / 53 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D10 | warm | zoom | 900 / 900 / 900 | 157 / 157 / 157 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 64 / 64 / 64 | 33554432 / 33554432 / 33554432 | 64 / 64 / 64 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |

## 启动阶段

| Set | Mode | Phase | Count | p50 ms | p95 ms | max ms |
|---|---|---|---:|---:|---:|---:|
| D3 | cold | open_command_to_first_interactive_ms | 1 | 336.11 | 336.11 | 336.11 |
| D3 | cold | first_draw_and_submit_proxy | 1 | 18.53 | 18.53 | 18.53 |
| D3 | cold | first_projection | 1 | 3.94 | 3.94 | 3.94 |
| D3 | cold | first_tiles | 1 | 22.67 | 22.67 | 22.67 |
| D3 | cold | layout | 1 | 1.65 | 1.65 | 1.65 |
| D3 | cold | probe_click_to_frame_proxy | 1 | 58.44 | 58.44 | 58.44 |
| D3 | cold | read | 1 | 0.40 | 0.40 | 0.40 |
| D3 | cold | scene_build | 1 | 26.68 | 26.68 | 26.68 |
| D3 | cold | validate | 1 | 38.48 | 38.48 | 38.48 |
| D3 | warm | open_command_to_first_interactive_ms | 1 | 243.23 | 243.23 | 243.23 |
| D3 | warm | first_draw_and_submit_proxy | 1 | 38.62 | 38.62 | 38.62 |
| D3 | warm | first_projection | 1 | 4.11 | 4.11 | 4.11 |
| D3 | warm | first_tiles | 1 | 23.88 | 23.88 | 23.88 |
| D3 | warm | layout | 1 | 1.77 | 1.77 | 1.77 |
| D3 | warm | probe_click_to_frame_proxy | 1 | 26.48 | 26.48 | 26.48 |
| D3 | warm | read | 1 | 0.59 | 0.59 | 0.59 |
| D3 | warm | scene_build | 1 | 27.64 | 27.64 | 27.64 |
| D3 | warm | validate | 1 | 39.73 | 39.73 | 39.73 |
| D10 | cold | open_command_to_first_interactive_ms | 1 | 460.35 | 460.35 | 460.35 |
| D10 | cold | first_draw_and_submit_proxy | 1 | 30.03 | 30.03 | 30.03 |
| D10 | cold | first_projection | 1 | 14.62 | 14.62 | 14.62 |
| D10 | cold | first_tiles | 1 | 45.58 | 45.58 | 45.58 |
| D10 | cold | layout | 1 | 6.63 | 6.63 | 6.63 |
| D10 | cold | probe_click_to_frame_proxy | 1 | 28.55 | 28.55 | 28.55 |
| D10 | cold | read | 1 | 1.56 | 1.56 | 1.56 |
| D10 | cold | scene_build | 1 | 94.48 | 94.48 | 94.48 |
| D10 | cold | validate | 1 | 141.18 | 141.18 | 141.18 |
| D10 | warm | open_command_to_first_interactive_ms | 1 | 441.69 | 441.69 | 441.69 |
| D10 | warm | first_draw_and_submit_proxy | 1 | 29.52 | 29.52 | 29.52 |
| D10 | warm | first_projection | 1 | 14.05 | 14.05 | 14.05 |
| D10 | warm | first_tiles | 1 | 44.13 | 44.13 | 44.13 |
| D10 | warm | layout | 1 | 5.69 | 5.69 | 5.69 |
| D10 | warm | probe_click_to_frame_proxy | 1 | 27.95 | 27.95 | 27.95 |
| D10 | warm | read | 1 | 1.39 | 1.39 | 1.39 |
| D10 | warm | scene_build | 1 | 93.51 | 93.51 | 93.51 |
| D10 | warm | validate | 1 | 138.97 | 138.97 | 138.97 |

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

- D3 cold group_drag buffer_acquire_count：p50=629.000 ms，p95=629.000 ms，max=629.000 ms，count=1
- D3 cold group_drag buffer_acquire_ms_per_call：p50=0.222 ms，p95=0.222 ms，max=0.222 ms，count=1
- D3 cold group_drag buffer_acquire_ms_total：p50=139.721 ms，p95=139.721 ms，max=139.721 ms，count=1
- D3 cold group_drag composite_count：p50=629.000 ms，p95=629.000 ms，max=629.000 ms，count=1
- D3 cold group_drag composite_ms_per_call：p50=13.124 ms，p95=13.124 ms，max=13.124 ms，count=1
- D3 cold group_drag composite_ms_total：p50=8255.103 ms，p95=8255.103 ms，max=8255.103 ms，count=1
- D3 cold group_drag format_conversion_count：p50=36.000 ms，p95=36.000 ms，max=36.000 ms，count=1
- D3 cold group_drag format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D3 cold group_drag format_conversion_ms_total：p50=1.405 ms，p95=1.405 ms，max=1.405 ms，count=1
- D3 cold group_drag present_count：p50=629.000 ms，p95=629.000 ms，max=629.000 ms，count=1
- D3 cold group_drag present_ms_per_call：p50=10.247 ms，p95=10.247 ms，max=10.247 ms，count=1
- D3 cold group_drag present_ms_total：p50=6445.272 ms，p95=6445.272 ms，max=6445.272 ms，count=1
- D3 cold node_drag buffer_acquire_count：p50=639.000 ms，p95=639.000 ms，max=639.000 ms，count=1
- D3 cold node_drag buffer_acquire_ms_per_call：p50=0.220 ms，p95=0.220 ms，max=0.220 ms，count=1
- D3 cold node_drag buffer_acquire_ms_total：p50=140.799 ms，p95=140.799 ms，max=140.799 ms，count=1
- D3 cold node_drag composite_count：p50=639.000 ms，p95=639.000 ms，max=639.000 ms，count=1
- D3 cold node_drag composite_ms_per_call：p50=12.677 ms，p95=12.677 ms，max=12.677 ms，count=1
- D3 cold node_drag composite_ms_total：p50=8100.416 ms，p95=8100.416 ms，max=8100.416 ms，count=1
- D3 cold node_drag format_conversion_count：p50=46.000 ms，p95=46.000 ms，max=46.000 ms，count=1
- D3 cold node_drag format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D3 cold node_drag format_conversion_ms_total：p50=1.736 ms，p95=1.736 ms，max=1.736 ms，count=1
- D3 cold node_drag present_count：p50=639.000 ms，p95=639.000 ms，max=639.000 ms，count=1
- D3 cold node_drag present_ms_per_call：p50=10.284 ms，p95=10.284 ms，max=10.284 ms，count=1
- D3 cold node_drag present_ms_total：p50=6571.605 ms，p95=6571.605 ms，max=6571.605 ms，count=1
- D3 cold pan buffer_acquire_count：p50=728.000 ms，p95=728.000 ms，max=728.000 ms，count=1
- D3 cold pan buffer_acquire_ms_per_call：p50=0.222 ms，p95=0.222 ms，max=0.222 ms，count=1
- D3 cold pan buffer_acquire_ms_total：p50=161.545 ms，p95=161.545 ms，max=161.545 ms，count=1
- D3 cold pan composite_count：p50=728.000 ms，p95=728.000 ms，max=728.000 ms，count=1
- D3 cold pan composite_ms_per_call：p50=9.423 ms，p95=9.423 ms，max=9.423 ms，count=1
- D3 cold pan composite_ms_total：p50=6859.714 ms，p95=6859.714 ms，max=6859.714 ms，count=1
- D3 cold pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D3 cold pan format_conversion_ms_per_call：p50=0.040 ms，p95=0.040 ms，max=0.040 ms，count=1
- D3 cold pan format_conversion_ms_total：p50=10.434 ms，p95=10.434 ms，max=10.434 ms，count=1
- D3 cold pan present_count：p50=728.000 ms，p95=728.000 ms，max=728.000 ms，count=1
- D3 cold pan present_ms_per_call：p50=10.179 ms，p95=10.179 ms，max=10.179 ms，count=1
- D3 cold pan present_ms_total：p50=7410.421 ms，p95=7410.421 ms，max=7410.421 ms，count=1
- D3 cold zoom buffer_acquire_count：p50=753.000 ms，p95=753.000 ms，max=753.000 ms，count=1
- D3 cold zoom buffer_acquire_ms_per_call：p50=0.223 ms，p95=0.223 ms，max=0.223 ms，count=1
- D3 cold zoom buffer_acquire_ms_total：p50=167.852 ms，p95=167.852 ms，max=167.852 ms，count=1
- D3 cold zoom composite_count：p50=753.000 ms，p95=753.000 ms，max=753.000 ms，count=1
- D3 cold zoom composite_ms_per_call：p50=9.129 ms，p95=9.129 ms，max=9.129 ms，count=1
- D3 cold zoom composite_ms_total：p50=6873.762 ms，p95=6873.762 ms，max=6873.762 ms，count=1
- D3 cold zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D3 cold zoom format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D3 cold zoom format_conversion_ms_total：p50=9.276 ms，p95=9.276 ms，max=9.276 ms，count=1
- D3 cold zoom present_count：p50=753.000 ms，p95=753.000 ms，max=753.000 ms，count=1
- D3 cold zoom present_ms_per_call：p50=10.325 ms，p95=10.325 ms，max=10.325 ms，count=1
- D3 cold zoom present_ms_total：p50=7774.888 ms，p95=7774.888 ms，max=7774.888 ms，count=1
- D3 warm group_drag buffer_acquire_count：p50=633.000 ms，p95=633.000 ms，max=633.000 ms，count=1
- D3 warm group_drag buffer_acquire_ms_per_call：p50=0.218 ms，p95=0.218 ms，max=0.218 ms，count=1
- D3 warm group_drag buffer_acquire_ms_total：p50=137.753 ms，p95=137.753 ms，max=137.753 ms，count=1
- D3 warm group_drag composite_count：p50=633.000 ms，p95=633.000 ms，max=633.000 ms，count=1
- D3 warm group_drag composite_ms_per_call：p50=12.961 ms，p95=12.961 ms，max=12.961 ms，count=1
- D3 warm group_drag composite_ms_total：p50=8204.096 ms，p95=8204.096 ms，max=8204.096 ms，count=1
- D3 warm group_drag format_conversion_count：p50=36.000 ms，p95=36.000 ms，max=36.000 ms，count=1
- D3 warm group_drag format_conversion_ms_per_call：p50=0.037 ms，p95=0.037 ms，max=0.037 ms，count=1
- D3 warm group_drag format_conversion_ms_total：p50=1.325 ms，p95=1.325 ms，max=1.325 ms，count=1
- D3 warm group_drag present_count：p50=633.000 ms，p95=633.000 ms，max=633.000 ms，count=1
- D3 warm group_drag present_ms_per_call：p50=10.281 ms，p95=10.281 ms，max=10.281 ms，count=1
- D3 warm group_drag present_ms_total：p50=6507.617 ms，p95=6507.617 ms，max=6507.617 ms，count=1
- D3 warm node_drag buffer_acquire_count：p50=643.000 ms，p95=643.000 ms，max=643.000 ms，count=1
- D3 warm node_drag buffer_acquire_ms_per_call：p50=0.220 ms，p95=0.220 ms，max=0.220 ms，count=1
- D3 warm node_drag buffer_acquire_ms_total：p50=141.590 ms，p95=141.590 ms，max=141.590 ms，count=1
- D3 warm node_drag composite_count：p50=643.000 ms，p95=643.000 ms，max=643.000 ms，count=1
- D3 warm node_drag composite_ms_per_call：p50=12.593 ms，p95=12.593 ms，max=12.593 ms，count=1
- D3 warm node_drag composite_ms_total：p50=8097.202 ms，p95=8097.202 ms，max=8097.202 ms，count=1
- D3 warm node_drag format_conversion_count：p50=46.000 ms，p95=46.000 ms，max=46.000 ms，count=1
- D3 warm node_drag format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D3 warm node_drag format_conversion_ms_total：p50=1.801 ms，p95=1.801 ms，max=1.801 ms，count=1
- D3 warm node_drag present_count：p50=643.000 ms，p95=643.000 ms，max=643.000 ms，count=1
- D3 warm node_drag present_ms_per_call：p50=10.244 ms，p95=10.244 ms，max=10.244 ms，count=1
- D3 warm node_drag present_ms_total：p50=6587.185 ms，p95=6587.185 ms，max=6587.185 ms，count=1
- D3 warm pan buffer_acquire_count：p50=729.000 ms，p95=729.000 ms，max=729.000 ms，count=1
- D3 warm pan buffer_acquire_ms_per_call：p50=0.221 ms，p95=0.221 ms，max=0.221 ms，count=1
- D3 warm pan buffer_acquire_ms_total：p50=161.049 ms，p95=161.049 ms，max=161.049 ms，count=1
- D3 warm pan composite_count：p50=729.000 ms，p95=729.000 ms，max=729.000 ms，count=1
- D3 warm pan composite_ms_per_call：p50=9.354 ms，p95=9.354 ms，max=9.354 ms，count=1
- D3 warm pan composite_ms_total：p50=6819.275 ms，p95=6819.275 ms，max=6819.275 ms，count=1
- D3 warm pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D3 warm pan format_conversion_ms_per_call：p50=0.040 ms，p95=0.040 ms，max=0.040 ms，count=1
- D3 warm pan format_conversion_ms_total：p50=10.567 ms，p95=10.567 ms，max=10.567 ms，count=1
- D3 warm pan present_count：p50=729.000 ms，p95=729.000 ms，max=729.000 ms，count=1
- D3 warm pan present_ms_per_call：p50=10.244 ms，p95=10.244 ms，max=10.244 ms，count=1
- D3 warm pan present_ms_total：p50=7468.199 ms，p95=7468.199 ms，max=7468.199 ms，count=1
- D3 warm zoom buffer_acquire_count：p50=753.000 ms，p95=753.000 ms，max=753.000 ms，count=1
- D3 warm zoom buffer_acquire_ms_per_call：p50=0.221 ms，p95=0.221 ms，max=0.221 ms，count=1
- D3 warm zoom buffer_acquire_ms_total：p50=166.175 ms，p95=166.175 ms，max=166.175 ms，count=1
- D3 warm zoom composite_count：p50=753.000 ms，p95=753.000 ms，max=753.000 ms，count=1
- D3 warm zoom composite_ms_per_call：p50=9.151 ms，p95=9.151 ms，max=9.151 ms，count=1
- D3 warm zoom composite_ms_total：p50=6890.455 ms，p95=6890.455 ms，max=6890.455 ms，count=1
- D3 warm zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D3 warm zoom format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D3 warm zoom format_conversion_ms_total：p50=9.490 ms，p95=9.490 ms，max=9.490 ms，count=1
- D3 warm zoom present_count：p50=753.000 ms，p95=753.000 ms，max=753.000 ms，count=1
- D3 warm zoom present_ms_per_call：p50=10.322 ms，p95=10.322 ms，max=10.322 ms，count=1
- D3 warm zoom present_ms_total：p50=7772.655 ms，p95=7772.655 ms，max=7772.655 ms，count=1
- D10 cold group_drag buffer_acquire_count：p50=626.000 ms，p95=626.000 ms，max=626.000 ms，count=1
- D10 cold group_drag buffer_acquire_ms_per_call：p50=0.223 ms，p95=0.223 ms，max=0.223 ms，count=1
- D10 cold group_drag buffer_acquire_ms_total：p50=139.369 ms，p95=139.369 ms，max=139.369 ms，count=1
- D10 cold group_drag composite_count：p50=626.000 ms，p95=626.000 ms，max=626.000 ms，count=1
- D10 cold group_drag composite_ms_per_call：p50=13.031 ms，p95=13.031 ms，max=13.031 ms，count=1
- D10 cold group_drag composite_ms_total：p50=8157.093 ms，p95=8157.093 ms，max=8157.093 ms，count=1
- D10 cold group_drag format_conversion_count：p50=36.000 ms，p95=36.000 ms，max=36.000 ms，count=1
- D10 cold group_drag format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 cold group_drag format_conversion_ms_total：p50=1.351 ms，p95=1.351 ms，max=1.351 ms，count=1
- D10 cold group_drag present_count：p50=626.000 ms，p95=626.000 ms，max=626.000 ms，count=1
- D10 cold group_drag present_ms_per_call：p50=10.311 ms，p95=10.311 ms，max=10.311 ms，count=1
- D10 cold group_drag present_ms_total：p50=6454.925 ms，p95=6454.925 ms，max=6454.925 ms，count=1
- D10 cold node_drag buffer_acquire_count：p50=632.000 ms，p95=632.000 ms，max=632.000 ms，count=1
- D10 cold node_drag buffer_acquire_ms_per_call：p50=0.219 ms，p95=0.219 ms，max=0.219 ms，count=1
- D10 cold node_drag buffer_acquire_ms_total：p50=138.613 ms，p95=138.613 ms，max=138.613 ms，count=1
- D10 cold node_drag composite_count：p50=632.000 ms，p95=632.000 ms，max=632.000 ms，count=1
- D10 cold node_drag composite_ms_per_call：p50=12.693 ms，p95=12.693 ms，max=12.693 ms，count=1
- D10 cold node_drag composite_ms_total：p50=8022.030 ms，p95=8022.030 ms，max=8022.030 ms，count=1
- D10 cold node_drag format_conversion_count：p50=46.000 ms，p95=46.000 ms，max=46.000 ms，count=1
- D10 cold node_drag format_conversion_ms_per_call：p50=0.036 ms，p95=0.036 ms，max=0.036 ms，count=1
- D10 cold node_drag format_conversion_ms_total：p50=1.648 ms，p95=1.648 ms，max=1.648 ms，count=1
- D10 cold node_drag present_count：p50=632.000 ms，p95=632.000 ms，max=632.000 ms，count=1
- D10 cold node_drag present_ms_per_call：p50=10.296 ms，p95=10.296 ms，max=10.296 ms，count=1
- D10 cold node_drag present_ms_total：p50=6507.256 ms，p95=6507.256 ms，max=6507.256 ms，count=1
- D10 cold pan buffer_acquire_count：p50=712.000 ms，p95=712.000 ms，max=712.000 ms，count=1
- D10 cold pan buffer_acquire_ms_per_call：p50=0.220 ms，p95=0.220 ms，max=0.220 ms，count=1
- D10 cold pan buffer_acquire_ms_total：p50=156.960 ms，p95=156.960 ms，max=156.960 ms，count=1
- D10 cold pan composite_count：p50=712.000 ms，p95=712.000 ms，max=712.000 ms，count=1
- D10 cold pan composite_ms_per_call：p50=9.449 ms，p95=9.449 ms，max=9.449 ms，count=1
- D10 cold pan composite_ms_total：p50=6727.896 ms，p95=6727.896 ms，max=6727.896 ms，count=1
- D10 cold pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D10 cold pan format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D10 cold pan format_conversion_ms_total：p50=10.400 ms，p95=10.400 ms，max=10.400 ms，count=1
- D10 cold pan present_count：p50=712.000 ms，p95=712.000 ms，max=712.000 ms，count=1
- D10 cold pan present_ms_per_call：p50=10.294 ms，p95=10.294 ms，max=10.294 ms，count=1
- D10 cold pan present_ms_total：p50=7329.169 ms，p95=7329.169 ms，max=7329.169 ms，count=1
- D10 cold zoom buffer_acquire_count：p50=744.000 ms，p95=744.000 ms，max=744.000 ms，count=1
- D10 cold zoom buffer_acquire_ms_per_call：p50=0.222 ms，p95=0.222 ms，max=0.222 ms，count=1
- D10 cold zoom buffer_acquire_ms_total：p50=164.976 ms，p95=164.976 ms，max=164.976 ms，count=1
- D10 cold zoom composite_count：p50=744.000 ms，p95=744.000 ms，max=744.000 ms，count=1
- D10 cold zoom composite_ms_per_call：p50=9.170 ms，p95=9.170 ms，max=9.170 ms，count=1
- D10 cold zoom composite_ms_total：p50=6822.708 ms，p95=6822.708 ms，max=6822.708 ms，count=1
- D10 cold zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D10 cold zoom format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 cold zoom format_conversion_ms_total：p50=9.339 ms，p95=9.339 ms，max=9.339 ms，count=1
- D10 cold zoom present_count：p50=744.000 ms，p95=744.000 ms，max=744.000 ms，count=1
- D10 cold zoom present_ms_per_call：p50=10.375 ms，p95=10.375 ms，max=10.375 ms，count=1
- D10 cold zoom present_ms_total：p50=7718.866 ms，p95=7718.866 ms，max=7718.866 ms，count=1
- D10 warm group_drag buffer_acquire_count：p50=624.000 ms，p95=624.000 ms，max=624.000 ms，count=1
- D10 warm group_drag buffer_acquire_ms_per_call：p50=0.223 ms，p95=0.223 ms，max=0.223 ms，count=1
- D10 warm group_drag buffer_acquire_ms_total：p50=139.081 ms，p95=139.081 ms，max=139.081 ms，count=1
- D10 warm group_drag composite_count：p50=624.000 ms，p95=624.000 ms，max=624.000 ms，count=1
- D10 warm group_drag composite_ms_per_call：p50=13.150 ms，p95=13.150 ms，max=13.150 ms，count=1
- D10 warm group_drag composite_ms_total：p50=8205.751 ms，p95=8205.751 ms，max=8205.751 ms，count=1
- D10 warm group_drag format_conversion_count：p50=35.000 ms，p95=35.000 ms，max=35.000 ms，count=1
- D10 warm group_drag format_conversion_ms_per_call：p50=0.044 ms，p95=0.044 ms，max=0.044 ms，count=1
- D10 warm group_drag format_conversion_ms_total：p50=1.527 ms，p95=1.527 ms，max=1.527 ms，count=1
- D10 warm group_drag present_count：p50=624.000 ms，p95=624.000 ms，max=624.000 ms，count=1
- D10 warm group_drag present_ms_per_call：p50=10.278 ms，p95=10.278 ms，max=10.278 ms，count=1
- D10 warm group_drag present_ms_total：p50=6413.594 ms，p95=6413.594 ms，max=6413.594 ms，count=1
- D10 warm node_drag buffer_acquire_count：p50=633.000 ms，p95=633.000 ms，max=633.000 ms，count=1
- D10 warm node_drag buffer_acquire_ms_per_call：p50=0.223 ms，p95=0.223 ms，max=0.223 ms，count=1
- D10 warm node_drag buffer_acquire_ms_total：p50=141.094 ms，p95=141.094 ms，max=141.094 ms，count=1
- D10 warm node_drag composite_count：p50=633.000 ms，p95=633.000 ms，max=633.000 ms，count=1
- D10 warm node_drag composite_ms_per_call：p50=12.696 ms，p95=12.696 ms，max=12.696 ms，count=1
- D10 warm node_drag composite_ms_total：p50=8036.609 ms，p95=8036.609 ms，max=8036.609 ms，count=1
- D10 warm node_drag format_conversion_count：p50=45.000 ms，p95=45.000 ms，max=45.000 ms，count=1
- D10 warm node_drag format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D10 warm node_drag format_conversion_ms_total：p50=1.742 ms，p95=1.742 ms，max=1.742 ms，count=1
- D10 warm node_drag present_count：p50=633.000 ms，p95=633.000 ms，max=633.000 ms，count=1
- D10 warm node_drag present_ms_per_call：p50=10.267 ms，p95=10.267 ms，max=10.267 ms，count=1
- D10 warm node_drag present_ms_total：p50=6498.759 ms，p95=6498.759 ms，max=6498.759 ms，count=1
- D10 warm pan buffer_acquire_count：p50=718.000 ms，p95=718.000 ms，max=718.000 ms，count=1
- D10 warm pan buffer_acquire_ms_per_call：p50=0.221 ms，p95=0.221 ms，max=0.221 ms，count=1
- D10 warm pan buffer_acquire_ms_total：p50=158.322 ms，p95=158.322 ms，max=158.322 ms，count=1
- D10 warm pan composite_count：p50=718.000 ms，p95=718.000 ms，max=718.000 ms，count=1
- D10 warm pan composite_ms_per_call：p50=9.399 ms，p95=9.399 ms，max=9.399 ms，count=1
- D10 warm pan composite_ms_total：p50=6748.275 ms，p95=6748.275 ms，max=6748.275 ms，count=1
- D10 warm pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D10 warm pan format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 warm pan format_conversion_ms_total：p50=10.012 ms，p95=10.012 ms，max=10.012 ms，count=1
- D10 warm pan present_count：p50=718.000 ms，p95=718.000 ms，max=718.000 ms，count=1
- D10 warm pan present_ms_per_call：p50=10.189 ms，p95=10.189 ms，max=10.189 ms，count=1
- D10 warm pan present_ms_total：p50=7315.837 ms，p95=7315.837 ms，max=7315.837 ms，count=1
- D10 warm zoom buffer_acquire_count：p50=745.000 ms，p95=745.000 ms，max=745.000 ms，count=1
- D10 warm zoom buffer_acquire_ms_per_call：p50=0.219 ms，p95=0.219 ms，max=0.219 ms，count=1
- D10 warm zoom buffer_acquire_ms_total：p50=163.436 ms，p95=163.436 ms，max=163.436 ms，count=1
- D10 warm zoom composite_count：p50=745.000 ms，p95=745.000 ms，max=745.000 ms，count=1
- D10 warm zoom composite_ms_per_call：p50=9.182 ms，p95=9.182 ms，max=9.182 ms，count=1
- D10 warm zoom composite_ms_total：p50=6840.219 ms，p95=6840.219 ms，max=6840.219 ms，count=1
- D10 warm zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D10 warm zoom format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 warm zoom format_conversion_ms_total：p50=9.198 ms，p95=9.198 ms，max=9.198 ms，count=1
- D10 warm zoom present_count：p50=745.000 ms，p95=745.000 ms，max=745.000 ms，count=1
- D10 warm zoom present_ms_per_call：p50=10.332 ms，p95=10.332 ms，max=10.332 ms，count=1
- D10 warm zoom present_ms_total：p50=7697.455 ms，p95=7697.455 ms，max=7697.455 ms，count=1

## 失败轮次

无失败轮次。

## 总计

- scenarios：4，expected rounds：4，raw records：4，completed：4，failed：0，failure_rate：0.0000
- 缺失或失败字段在 JSON 中为 `null`，不填零，不重跑补齐。
