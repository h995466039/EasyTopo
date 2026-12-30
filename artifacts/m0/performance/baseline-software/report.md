# EasyTopo M0 基准报告

生成时间：`2026-12-29T15:51:39.797Z`（Unix ms: `1798559499797`）

> **口径：** 提交侧代理、非平台扫描输出。本报告只使用 desktop 记录的 Iced 提交侧代理指标，不能替代平台扫描输出确认，也不代表平台呈现达标。

> 失败策略：Rounds are never retried or dropped. Expected rounds are the denominator, and completed plus failed rounds equals expected rounds.

> 聚合口径：Metrics aggregate every validated raw record, including rounds failed for process or track reasons. Missing or null fields are omitted and never imputed. The count field is the number of actual values.

## 环境

- CPU：Apple M4，10 逻辑核，总内存 16384.0 MiB
- 系统：macOS 26.6.2，架构 arm64
- 系统负载 1m：2.491，热状态：Note: No thermal warning level has been recorded Note: No performance warning level has been recorded Note: No CPU power status has been recorded
- 字体候选：`/Library/Fonts/NotoSansCJK-Regular.ttc`=missing, `/System/Library/Fonts/NotoNastaliq.ttc`=present, `/System/Library/Fonts/NotoSansArmenian.ttc`=present, `/System/Library/Fonts/NotoSansKannada.ttc`=present, `/System/Library/Fonts/NotoSansMyanmar.ttc`=present, `/System/Library/Fonts/NotoSansOriya.ttc`=present, `/System/Library/Fonts/NotoSerifMyanmar.ttc`=present, `/System/Library/Fonts/PingFang.ttc`=missing, `/System/Library/Fonts/Supplemental/NotoSansAdlam-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansAvestan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBamum-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBassaVah-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBatak-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBhaiksuki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBrahmi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBuginese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBuhid-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCJK-Regular.ttc`=missing, `/System/Library/Fonts/Supplemental/NotoSansCanadianAboriginal-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansCarian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCaucasianAlbanian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansChakma-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCham-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCoptic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCuneiform-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCypriot-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansDuployan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansEgyptianHieroglyphs-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansElbasan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGlagolitic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGothic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGunjalaGondi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansHanifiRohingya-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansHanunoo-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansHatran-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansImperialAramaic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansInscriptionalPahlavi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansInscriptionalParthian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansJavanese-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansKaithi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKayahLi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKharoshthi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKhojki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKhudawadi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLepcha-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLimbu-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLinearA-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLinearB-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLisu-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLycian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLydian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMahajani-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMandaic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansManichaean-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMarchen-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMasaramGondi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansMeeteiMayek-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMendeKikakui-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMeroitic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMiao-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansModi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMongolian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMro-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMultani-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNKo-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNabataean-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNagMundari-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNewTaiLue-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNewa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOlChiki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldHungarian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldItalic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldNorthArabian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldPermic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldPersian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldSouthArabian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldTurkic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOsage-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOsmanya-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPahawhHmong-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPalmyrene-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPauCinHau-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPhagsPa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPhoenician-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPsalterPahlavi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansRejang-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSamaritan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSaurashtra-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSharada-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSiddham-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansSoraSompeng-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSundanese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSylotiNagri-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSyriac-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTagalog-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTagbanwa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiLe-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiTham-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiViet-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTakri-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansThaana-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTifinagh-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansTirhuta-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansUgaritic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansVai-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansWancho-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansWarangCiti-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansYi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifAhom-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifBalinese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifNyiakengPuachueHmong-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifYezidi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/PingFang.ttc`=missing, `/Users/w3s/Library/Fonts/NotoSansCJK-Regular.ttc`=missing
- Desktop 二进制：`/Users/w3s/Documents/EasyTopo/target/release/desktop`，7856448 bytes，SHA-256 `8f46ebb5d0bfca8a1a718ef22825a36a527621e80ddf6ecc067077615b0829cd`
- Fixture manifest：`/Users/w3s/Documents/EasyTopo/fixtures/bench/manifest.json`，SHA-256 `66f96b2f3425495f1e06461a58cff7e1adfb98cf7556d6fac6d7bcdd4d14fabb`，generator `1.0.0`，seed `42`，standard `true`
- Fixture D10：`/Users/w3s/Documents/EasyTopo/fixtures/bench/D10.topo.json`，9457735 bytes，SHA-256 `6e507647bfeb00a8aa5b84ebb1de1ca9368b61a3594f0d67f3b1169e1a63f35f`
- Fixture D3：`/Users/w3s/Documents/EasyTopo/fixtures/bench/D3.topo.json`，2837413 bytes，SHA-256 `e85400b49964f240f8feacde5f028fc788fe7656a99a774d689332ed450c8eba`
- Rust：`rustc 1.101.0 (4fe83d837 2026-12-22)`，Cargo：`cargo 1.101.0 (6b5fa4792 2026-12-16)`，Cargo.lock SHA-256：`d2fcbb94418b1fc87baf6093ffbffbd0d54c258976118dc3358e80651230e553`

## 协议

- sets：D3,D10，modes：cold,warm，runs：1，tracks：pan,zoom,node_drag,group_drag，seconds：15
- standard_protocol：`false`，round timeout：105000 ms（default: seconds * tracks + 45s），采样间隔：50 ms
- 非标准原因：runs must be 20
- CPU 口径：percent_of_all_logical_cores (process-tree CPU-time delta / wall-time delta / logical CPU count)；进程累计 CPU 时间按每 50 ms 刷新重算
- presentation_proxy：`iced_frame_observed_after_draw_and_present_call; not platform scanout`

## 场景总览

| Set | Mode | Expected | Raw | Completed | Failed | First interactive ms p50/p95/max | Peak RSS MiB (max) | Peak CPU % all cores p50/p95/max | All OK |
|---|---|---:|---:|---:|---:|---|---:|---:|---|
| D3 | cold | 1 | 1 | 1 | 0 | 593.18 / 593.18 / 593.18 | 375.78 | 19.77 / 19.77 / 19.77 | true |
| D3 | warm | 1 | 1 | 1 | 0 | 427.56 / 427.56 / 427.56 | 337.31 | 18.70 / 18.70 / 18.70 | true |
| D10 | cold | 1 | 1 | 1 | 0 | 2104.54 / 2104.54 / 2104.54 | 477.27 | 21.91 / 21.91 / 21.91 | true |
| D10 | warm | 1 | 1 | 1 | 0 | 1976.86 / 1976.86 / 1976.86 | 467.86 | 20.05 / 20.05 / 20.05 | true |

## 轨迹延迟

| Set | Mode | Track | Records | Frame observed ms p50/p95/max | Frame intervals ms p50/p95/max | Input latency ms p50/p95/max | Clear recovery ms p50/p95/max | Effective frames p50/p95/max |
|---|---|---|---:|---|---|---|---|---|
| D3 | cold | group_drag | 1 | 7426.95 / 14314.44 / 15081.53 | 57.17 / 63.05 / 69.25 | 57.03 / 62.91 / 69.11 | 93.94 / 93.94 / 93.94 | 262.00 / 262.00 / 262.00 |
| D3 | cold | node_drag | 1 | 7575.06 / 14352.39 / 15068.27 | 59.63 / 68.54 / 108.49 | 59.47 / 68.32 / 107.86 | 94.95 / 94.95 / 94.95 | 250.00 / 250.00 / 250.00 |
| D3 | cold | pan | 1 | 7540.60 / 14319.92 / 15075.65 | 38.99 / 41.01 / 51.32 | 38.84 / 40.77 / 51.20 | 42.52 / 42.52 / 42.52 | 385.00 / 385.00 / 385.00 |
| D3 | cold | zoom | 1 | 7890.52 / 14417.91 / 15046.02 | 34.51 / 42.74 / 66.59 | 34.34 / 42.58 / 66.37 | 75.56 / 75.56 / 75.56 | 427.00 / 427.00 / 427.00 |
| D3 | warm | group_drag | 1 | 7421.02 / 14264.44 / 15055.46 | 57.17 / 63.29 / 70.36 | 57.03 / 63.31 / 70.21 | 95.36 / 95.36 / 95.36 | 261.00 / 261.00 / 261.00 |
| D3 | warm | node_drag | 1 | 7572.25 / 14357.32 / 15070.54 | 59.58 / 67.86 / 84.78 | 59.50 / 67.63 / 84.54 | 94.52 / 94.52 / 94.52 | 251.00 / 251.00 / 251.00 |
| D3 | warm | pan | 1 | 7509.40 / 14308.67 / 15062.90 | 39.13 / 41.66 / 71.38 | 39.06 / 41.48 / 70.87 | 41.17 / 41.17 / 41.17 | 381.00 / 381.00 / 381.00 |
| D3 | warm | zoom | 1 | 7852.09 / 14430.77 / 15070.11 | 34.81 / 43.03 / 45.98 | 34.70 / 42.86 / 45.80 | 74.33 / 74.33 / 74.33 | 423.00 / 423.00 / 423.00 |
| D10 | cold | group_drag | 1 | 7478.94 / 14373.71 / 15095.96 | 58.77 / 64.58 / 75.07 | 58.62 / 64.38 / 74.89 | 101.64 / 101.64 / 101.64 | 256.00 / 256.00 / 256.00 |
| D10 | cold | node_drag | 1 | 7428.60 / 14344.13 / 15084.84 | 59.40 / 65.31 / 67.33 | 59.22 / 65.13 / 67.10 | 103.68 / 103.68 / 103.68 | 252.00 / 252.00 / 252.00 |
| D10 | cold | pan | 1 | 7545.31 / 14334.43 / 15079.36 | 40.39 / 44.00 / 56.39 | 40.35 / 43.80 / 56.22 | 43.71 / 43.71 / 43.71 | 369.00 / 369.00 / 369.00 |
| D10 | cold | zoom | 1 | 7836.46 / 14428.59 / 15085.18 | 36.55 / 45.01 / 56.55 | 36.45 / 44.87 / 56.37 | 56.37 / 56.37 / 56.37 | 407.00 / 407.00 / 407.00 |
| D10 | warm | group_drag | 1 | 7448.49 / 14372.26 / 15100.44 | 57.87 / 63.81 / 83.18 | 57.74 / 63.66 / 83.03 | 102.46 / 102.46 / 102.46 | 259.00 / 259.00 / 259.00 |
| D10 | warm | node_drag | 1 | 7461.49 / 14324.50 / 15061.45 | 59.04 / 64.62 / 78.71 | 58.86 / 64.44 / 78.53 | 60.36 / 60.36 / 60.36 | 253.00 / 253.00 / 253.00 |
| D10 | warm | pan | 1 | 7519.98 / 14326.28 / 15060.54 | 40.26 / 42.58 / 45.64 | 40.13 / 42.41 / 45.45 | 43.43 / 43.43 / 43.43 | 372.00 / 372.00 / 372.00 |
| D10 | warm | zoom | 1 | 7872.93 / 14425.71 / 15047.76 | 35.43 / 43.61 / 55.60 | 35.41 / 43.43 / 55.41 | 81.39 / 81.39 / 81.39 | 415.00 / 415.00 / 415.00 |

## 输入、缓存与简化

| Set | Mode | Track | Valid inputs p50/p95/max | Merged p50/p95/max | No change p50/p95/max | Unresponsive p50/p95/max | Cache hits p50/p95/max | Cache misses p50/p95/max | Cache bytes end p50/p95/max | Tile rasters p50/p95/max | Tile raster ms p50/p95/max | Dirty ratio peak p50/p95/max | Labels p50/p95/max | Simplification |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| D3 | cold | group_drag | 899 / 899 / 899 | 637 / 637 / 637 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 108 / 108 / 108 | 24117248 / 24117248 / 24117248 | 108 / 108 / 108 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | cold | node_drag | 899 / 899 / 899 | 649 / 649 / 649 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 130 / 130 / 130 | 27000832 / 27000832 / 27000832 | 130 / 130 / 130 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | cold | pan | 900 / 900 / 900 | 515 / 515 / 515 | 1 / 1 / 1 | 0 / 0 / 0 | 54137 / 54137 / 54137 | 73 / 73 / 73 | 28311552 / 28311552 / 28311552 | 73 / 73 / 73 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D3 | cold | zoom | 900 / 900 / 900 | 473 / 473 / 473 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 67 / 67 / 67 | 33554432 / 33554432 / 33554432 | 67 / 67 / 67 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | group_drag | 899 / 899 / 899 | 638 / 638 / 638 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 109 / 109 / 109 | 24117248 / 24117248 / 24117248 | 109 / 109 / 109 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | node_drag | 899 / 899 / 899 | 648 / 648 / 648 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 109 / 109 / 109 | 27000832 / 27000832 / 27000832 | 109 / 109 / 109 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | pan | 900 / 900 / 900 | 519 / 519 / 519 | 1 / 1 / 1 | 0 / 0 / 0 | 54131 / 54131 / 54131 | 71 / 71 / 71 | 28311552 / 28311552 / 28311552 | 71 / 71 / 71 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D3 | warm | zoom | 900 / 900 / 900 | 477 / 477 / 477 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 68 / 68 / 68 | 33554432 / 33554432 / 33554432 | 68 / 68 / 68 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | group_drag | 899 / 899 / 899 | 643 / 643 / 643 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 81 / 81 / 81 | 24117248 / 24117248 / 24117248 | 81 / 81 / 81 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | node_drag | 899 / 899 / 899 | 647 / 647 / 647 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 124 / 124 / 124 | 27000832 / 27000832 / 27000832 | 124 / 124 / 124 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | pan | 900 / 900 / 900 | 531 / 531 / 531 | 1 / 1 / 1 | 0 / 0 / 0 | 54095 / 54095 / 54095 | 95 / 95 / 95 | 28311552 / 28311552 / 28311552 | 95 / 95 / 95 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D10 | cold | zoom | 900 / 900 / 900 | 493 / 493 / 493 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 107 / 107 / 107 | 33554432 / 33554432 / 33554432 | 98 / 98 / 98 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | group_drag | 899 / 899 / 899 | 640 / 640 / 640 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 82 / 82 / 82 | 24117248 / 24117248 / 24117248 | 82 / 82 / 82 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | node_drag | 899 / 899 / 899 | 646 / 646 / 646 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 126 / 126 / 126 | 27000832 / 27000832 / 27000832 | 126 / 126 / 126 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | pan | 900 / 900 / 900 | 528 / 528 / 528 | 1 / 1 / 1 | 0 / 0 / 0 | 54124 / 54124 / 54124 | 85 / 85 / 85 | 28311552 / 28311552 / 28311552 | 85 / 85 / 85 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D10 | warm | zoom | 900 / 900 / 900 | 485 / 485 / 485 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 84 / 84 / 84 | 33554432 / 33554432 / 33554432 | 84 / 84 / 84 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |

## 启动阶段

| Set | Mode | Phase | Count | p50 ms | p95 ms | max ms |
|---|---|---|---:|---:|---:|---:|
| D3 | cold | open_command_to_first_interactive_ms | 1 | 593.18 | 593.18 | 593.18 |
| D3 | cold | first_draw_and_submit_proxy | 1 | 109.38 | 109.38 | 109.38 |
| D3 | cold | first_projection | 1 | 5.83 | 5.83 | 5.83 |
| D3 | cold | first_tiles | 1 | 31.83 | 31.83 | 31.83 |
| D3 | cold | layout | 1 | 1.60 | 1.60 | 1.60 |
| D3 | cold | probe_click_to_frame_proxy | 1 | 83.79 | 83.79 | 83.79 |
| D3 | cold | read | 1 | 0.43 | 0.43 | 0.43 |
| D3 | cold | scene_build | 1 | 26.92 | 26.92 | 26.92 |
| D3 | cold | validate | 1 | 39.21 | 39.21 | 39.21 |
| D3 | warm | open_command_to_first_interactive_ms | 1 | 427.56 | 427.56 | 427.56 |
| D3 | warm | first_draw_and_submit_proxy | 1 | 71.35 | 71.35 | 71.35 |
| D3 | warm | first_projection | 1 | 3.70 | 3.70 | 3.70 |
| D3 | warm | first_tiles | 1 | 55.40 | 55.40 | 55.40 |
| D3 | warm | layout | 1 | 1.85 | 1.85 | 1.85 |
| D3 | warm | probe_click_to_frame_proxy | 1 | 61.62 | 61.62 | 61.62 |
| D3 | warm | read | 1 | 2.16 | 2.16 | 2.16 |
| D3 | warm | scene_build | 1 | 28.52 | 28.52 | 28.52 |
| D3 | warm | validate | 1 | 39.34 | 39.34 | 39.34 |
| D10 | cold | open_command_to_first_interactive_ms | 1 | 2104.54 | 2104.54 | 2104.54 |
| D10 | cold | first_draw_and_submit_proxy | 1 | 611.93 | 611.93 | 611.93 |
| D10 | cold | first_projection | 1 | 13.98 | 13.98 | 13.98 |
| D10 | cold | first_tiles | 1 | 75.27 | 75.27 | 75.27 |
| D10 | cold | layout | 1 | 7.19 | 7.19 | 7.19 |
| D10 | cold | probe_click_to_frame_proxy | 1 | 381.72 | 381.72 | 381.72 |
| D10 | cold | read | 1 | 4.79 | 4.79 | 4.79 |
| D10 | cold | scene_build | 1 | 97.65 | 97.65 | 97.65 |
| D10 | cold | validate | 1 | 145.29 | 145.29 | 145.29 |
| D10 | warm | open_command_to_first_interactive_ms | 1 | 1976.86 | 1976.86 | 1976.86 |
| D10 | warm | first_draw_and_submit_proxy | 1 | 515.04 | 515.04 | 515.04 |
| D10 | warm | first_projection | 1 | 12.95 | 12.95 | 12.95 |
| D10 | warm | first_tiles | 1 | 74.99 | 74.99 | 74.99 |
| D10 | warm | layout | 1 | 6.06 | 6.06 | 6.06 |
| D10 | warm | probe_click_to_frame_proxy | 1 | 334.48 | 334.48 | 334.48 |
| D10 | warm | read | 1 | 1.28 | 1.28 | 1.28 |
| D10 | warm | scene_build | 1 | 95.47 | 95.47 | 95.47 |
| D10 | warm | validate | 1 | 140.22 | 140.22 | 140.22 |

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

desktop 未提供 `render_timing`，对应聚合为 null。

## 失败轮次

无失败轮次。

## 总计

- scenarios：4，expected rounds：4，raw records：4，completed：4，failed：0，failure_rate：0.0000
- 缺失或失败字段在 JSON 中为 `null`，不填零，不重跑补齐。
