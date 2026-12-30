# EasyTopo M0 基准报告

生成时间：`2026-12-29T16:50:28.307Z`（Unix ms: `1798563028307`）

> **口径：** 提交侧代理、非平台扫描输出。本报告只使用 desktop 记录的 Iced 提交侧代理指标，不能替代平台扫描输出确认，也不代表平台呈现达标。

> 失败策略：Rounds are never retried or dropped. Expected rounds are the denominator, and completed plus failed rounds equals expected rounds.

> 聚合口径：Metrics aggregate every validated raw record, including rounds failed for process or track reasons. Missing or null fields are omitted and never imputed. The count field is the number of actual values.

## 环境

- CPU：Apple M4，10 逻辑核，总内存 16384.0 MiB
- 系统：macOS 26.6.2，架构 arm64
- 系统负载 1m：3.677，热状态：Note: No thermal warning level has been recorded Note: No performance warning level has been recorded Note: No CPU power status has been recorded
- 字体候选：`/Library/Fonts/NotoSansCJK-Regular.ttc`=missing, `/System/Library/Fonts/NotoNastaliq.ttc`=present, `/System/Library/Fonts/NotoSansArmenian.ttc`=present, `/System/Library/Fonts/NotoSansKannada.ttc`=present, `/System/Library/Fonts/NotoSansMyanmar.ttc`=present, `/System/Library/Fonts/NotoSansOriya.ttc`=present, `/System/Library/Fonts/NotoSerifMyanmar.ttc`=present, `/System/Library/Fonts/PingFang.ttc`=missing, `/System/Library/Fonts/Supplemental/NotoSansAdlam-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansAvestan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBamum-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBassaVah-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBatak-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBhaiksuki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBrahmi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBuginese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansBuhid-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCJK-Regular.ttc`=missing, `/System/Library/Fonts/Supplemental/NotoSansCanadianAboriginal-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansCarian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCaucasianAlbanian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansChakma-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCham-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCoptic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCuneiform-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansCypriot-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansDuployan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansEgyptianHieroglyphs-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansElbasan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGlagolitic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGothic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansGunjalaGondi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansHanifiRohingya-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansHanunoo-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansHatran-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansImperialAramaic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansInscriptionalPahlavi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansInscriptionalParthian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansJavanese-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansKaithi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKayahLi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKharoshthi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKhojki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansKhudawadi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLepcha-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLimbu-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLinearA-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLinearB-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLisu-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLycian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansLydian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMahajani-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMandaic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansManichaean-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMarchen-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMasaramGondi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansMeeteiMayek-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMendeKikakui-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMeroitic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMiao-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansModi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMongolian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMro-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansMultani-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNKo-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNabataean-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNagMundari-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNewTaiLue-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansNewa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOlChiki-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldHungarian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldItalic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldNorthArabian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldPermic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldPersian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldSouthArabian-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOldTurkic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOsage-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansOsmanya-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPahawhHmong-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPalmyrene-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPauCinHau-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPhagsPa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPhoenician-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansPsalterPahlavi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansRejang-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSamaritan-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSaurashtra-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSharada-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSiddham-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansSoraSompeng-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSundanese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSylotiNagri-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansSyriac-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTagalog-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTagbanwa-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiLe-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiTham-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTaiViet-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTakri-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansThaana-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansTifinagh-Regular.otf`=present, `/System/Library/Fonts/Supplemental/NotoSansTirhuta-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansUgaritic-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansVai-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansWancho-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansWarangCiti-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSansYi-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifAhom-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifBalinese-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifNyiakengPuachueHmong-Regular.ttf`=present, `/System/Library/Fonts/Supplemental/NotoSerifYezidi-Regular.otf`=present, `/System/Library/Fonts/Supplemental/PingFang.ttc`=missing, `/Users/w3s/Library/Fonts/NotoSansCJK-Regular.ttc`=missing
- Desktop 二进制：`/Users/w3s/Documents/EasyTopo/target/release/desktop`，7956128 bytes，SHA-256 `ed606ff01c12292a130944209bc7af4767e8ced3a67e360b64921244c6fe9554`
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
| D3 | cold | 1 | 1 | 1 | 0 | 286.41 / 286.41 / 286.41 | 326.52 | 19.93 / 19.93 / 19.93 | true |
| D3 | warm | 1 | 1 | 1 | 0 | 280.34 / 280.34 / 280.34 | 326.28 | 20.31 / 20.31 / 20.31 | true |
| D10 | cold | 1 | 1 | 1 | 0 | 446.11 / 446.11 / 446.11 | 445.64 | 20.62 / 20.62 / 20.62 | true |
| D10 | warm | 1 | 1 | 1 | 0 | 491.52 / 491.52 / 491.52 | 437.77 | 19.87 / 19.87 / 19.87 | true |

## 轨迹延迟

| Set | Mode | Track | Records | Frame observed ms p50/p95/max | Frame intervals ms p50/p95/max | Input latency ms p50/p95/max | Clear recovery ms p50/p95/max | Effective frames p50/p95/max |
|---|---|---|---:|---|---|---|---|---|
| D3 | cold | group_drag | 1 | 7344.85 / 14202.59 / 15049.36 | 31.03 / 34.75 / 50.51 | 31.02 / 34.75 / 50.51 | 68.70 / 68.70 / 68.70 | 482.00 / 482.00 / 482.00 |
| D3 | cold | node_drag | 1 | 7409.33 / 14287.11 / 15045.97 | 31.04 / 35.61 / 43.07 | 31.05 / 35.60 / 43.07 | 49.44 / 49.44 / 49.44 | 471.00 / 471.00 / 471.00 |
| D3 | cold | pan | 1 | 7520.20 / 14295.26 / 15021.65 | 20.01 / 21.98 / 60.78 | 20.00 / 21.98 / 60.77 | 21.52 / 21.52 / 21.52 | 736.00 / 736.00 / 736.00 |
| D3 | cold | zoom | 1 | 7439.42 / 14295.27 / 15029.07 | 19.64 / 21.86 / 22.74 | 19.64 / 21.86 / 22.74 | 44.12 / 44.12 / 44.12 | 756.00 / 756.00 / 756.00 |
| D3 | warm | group_drag | 1 | 7397.15 / 14265.93 / 15047.84 | 31.30 / 34.78 / 42.87 | 31.29 / 34.78 / 42.87 | 52.38 / 52.38 / 52.38 | 482.00 / 482.00 / 482.00 |
| D3 | warm | node_drag | 1 | 7417.96 / 14251.89 / 15056.32 | 31.69 / 36.09 / 54.65 | 31.69 / 36.08 / 54.64 | 61.96 / 61.96 / 61.96 | 464.00 / 464.00 / 464.00 |
| D3 | warm | pan | 1 | 7487.71 / 14300.54 / 15035.71 | 20.46 / 22.71 / 44.79 | 20.47 / 22.76 / 44.78 | 21.24 / 21.24 / 21.24 | 725.00 / 725.00 / 725.00 |
| D3 | warm | zoom | 1 | 7505.59 / 14281.89 / 15023.30 | 19.91 / 22.03 / 22.97 | 19.91 / 22.03 / 24.13 | 44.47 / 44.47 / 44.47 | 746.00 / 746.00 / 746.00 |
| D10 | cold | group_drag | 1 | 7388.28 / 14262.41 / 15047.15 | 31.01 / 35.56 / 41.48 | 31.01 / 35.55 / 41.49 | 56.55 / 56.55 / 56.55 | 481.00 / 481.00 / 481.00 |
| D10 | cold | node_drag | 1 | 7419.96 / 14292.99 / 15058.98 | 31.38 / 35.78 / 50.89 | 31.38 / 35.78 / 50.88 | 53.35 / 53.35 / 53.35 | 466.00 / 466.00 / 466.00 |
| D10 | cold | pan | 1 | 7515.79 / 14279.20 / 15040.45 | 20.73 / 22.62 / 35.27 | 20.72 / 22.67 / 35.26 | 22.12 / 22.12 / 22.12 | 718.00 / 718.00 / 718.00 |
| D10 | cold | zoom | 1 | 7510.45 / 14288.55 / 15023.22 | 20.14 / 22.26 / 39.46 | 20.14 / 22.25 / 39.46 | 44.66 / 44.66 / 44.66 | 737.00 / 737.00 / 737.00 |
| D10 | warm | group_drag | 1 | 7356.51 / 14246.98 / 15039.31 | 30.93 / 34.89 / 45.48 | 30.93 / 34.91 / 45.48 | 60.88 / 60.88 / 60.88 | 482.00 / 482.00 / 482.00 |
| D10 | warm | node_drag | 1 | 7431.15 / 14271.50 / 15043.29 | 31.51 / 35.91 / 40.28 | 31.53 / 35.91 / 40.27 | 52.61 / 52.61 / 52.61 | 465.00 / 465.00 / 465.00 |
| D10 | warm | pan | 1 | 7516.76 / 14314.31 / 15037.22 | 20.66 / 22.44 / 31.98 | 20.67 / 22.43 / 31.97 | 21.50 / 21.50 / 21.50 | 719.00 / 719.00 / 719.00 |
| D10 | warm | zoom | 1 | 7440.44 / 14295.99 / 15029.49 | 20.06 / 22.25 / 34.77 | 20.06 / 22.25 / 34.76 | 45.53 / 45.53 / 45.53 | 739.00 / 739.00 / 739.00 |

## 输入、缓存与简化

| Set | Mode | Track | Valid inputs p50/p95/max | Merged p50/p95/max | No change p50/p95/max | Unresponsive p50/p95/max | Cache hits p50/p95/max | Cache misses p50/p95/max | Cache bytes end p50/p95/max | Tile rasters p50/p95/max | Tile raster ms p50/p95/max | Dirty ratio peak p50/p95/max | Labels p50/p95/max | Simplification |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| D3 | cold | group_drag | 899 / 899 / 899 | 417 / 417 / 417 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 109 / 109 / 109 | 24117248 / 24117248 / 24117248 | 109 / 109 / 109 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | cold | node_drag | 899 / 899 / 899 | 428 / 428 / 428 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 93 / 93 / 93 | 27000832 / 27000832 / 27000832 | 93 / 93 / 93 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | cold | pan | 900 / 900 / 900 | 164 / 164 / 164 | 1 / 1 / 1 | 0 / 0 / 0 | 54146 / 54146 / 54146 | 55 / 55 / 55 | 28311552 / 28311552 / 28311552 | 55 / 55 / 55 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D3 | cold | zoom | 900 / 900 / 900 | 144 / 144 / 144 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 64 / 64 / 64 | 33554432 / 33554432 / 33554432 | 64 / 64 / 64 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | group_drag | 899 / 899 / 899 | 417 / 417 / 417 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 91 / 91 / 91 | 24117248 / 24117248 / 24117248 | 91 / 91 / 91 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | node_drag | 899 / 899 / 899 | 435 / 435 / 435 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 97 / 97 / 97 | 27000832 / 27000832 / 27000832 | 97 / 97 / 97 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D3 | warm | pan | 900 / 900 / 900 | 175 / 175 / 175 | 1 / 1 / 1 | 0 / 0 / 0 | 54160 / 54160 / 54160 | 48 / 48 / 48 | 28311552 / 28311552 / 28311552 | 48 / 48 / 48 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D3 | warm | zoom | 900 / 900 / 900 | 154 / 154 / 154 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 64 / 64 / 64 | 33554432 / 33554432 / 33554432 | 64 / 64 / 64 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | group_drag | 899 / 899 / 899 | 418 / 418 / 418 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 100 / 100 / 100 | 24117248 / 24117248 / 24117248 | 100 / 100 / 100 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | node_drag | 899 / 899 / 899 | 433 / 433 / 433 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 93 / 93 / 93 | 27000832 / 27000832 / 27000832 | 93 / 93 / 93 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | cold | pan | 900 / 900 / 900 | 182 / 182 / 182 | 1 / 1 / 1 | 0 / 0 / 0 | 54152 / 54152 / 54152 | 57 / 57 / 57 | 28311552 / 28311552 / 28311552 | 57 / 57 / 57 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D10 | cold | zoom | 900 / 900 / 900 | 163 / 163 / 163 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 64 / 64 / 64 | 33554432 / 33554432 / 33554432 | 64 / 64 / 64 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | group_drag | 899 / 899 / 899 | 417 / 417 / 417 | 2 / 2 / 2 | 0 / 0 / 0 | 36 / 36 / 36 | 113 / 113 / 113 | 24117248 / 24117248 / 24117248 | 113 / 113 / 113 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | node_drag | 899 / 899 / 899 | 434 / 434 / 434 | 2 / 2 / 2 | 0 / 0 / 0 | 39 / 39 / 39 | 92 / 92 / 92 | 27000832 / 27000832 / 27000832 | 92 / 92 / 92 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |
| D10 | warm | pan | 900 / 900 / 900 | 181 / 181 / 181 | 1 / 1 / 1 | 0 / 0 / 0 | 54160 / 54160 / 54160 | 52 / 52 / 52 | 28311552 / 28311552 / 28311552 | 52 / 52 / 52 | null / null / null | 0.125 / 0.125 / 0.125 | null / null / null | none=1 |
| D10 | warm | zoom | 900 / 900 / 900 | 161 / 161 / 161 | 1 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 64 / 64 / 64 | 33554432 / 33554432 / 33554432 | 64 / 64 / 64 | null / null / null | 1.000 / 1.000 / 1.000 | null / null / null | none=1 |

## 启动阶段

| Set | Mode | Phase | Count | p50 ms | p95 ms | max ms |
|---|---|---|---:|---:|---:|---:|
| D3 | cold | open_command_to_first_interactive_ms | 1 | 286.41 | 286.41 | 286.41 |
| D3 | cold | first_draw_and_submit_proxy | 1 | 41.41 | 41.41 | 41.41 |
| D3 | cold | first_projection | 1 | 3.51 | 3.51 | 3.51 |
| D3 | cold | first_tiles | 1 | 23.34 | 23.34 | 23.34 |
| D3 | cold | layout | 1 | 1.77 | 1.77 | 1.77 |
| D3 | cold | probe_click_to_frame_proxy | 1 | 25.83 | 25.83 | 25.83 |
| D3 | cold | read | 1 | 0.45 | 0.45 | 0.45 |
| D3 | cold | scene_build | 1 | 27.56 | 27.56 | 27.56 |
| D3 | cold | validate | 1 | 39.28 | 39.28 | 39.28 |
| D3 | warm | open_command_to_first_interactive_ms | 1 | 280.34 | 280.34 | 280.34 |
| D3 | warm | first_draw_and_submit_proxy | 1 | 31.95 | 31.95 | 31.95 |
| D3 | warm | first_projection | 1 | 4.03 | 4.03 | 4.03 |
| D3 | warm | first_tiles | 1 | 45.00 | 45.00 | 45.00 |
| D3 | warm | layout | 1 | 1.83 | 1.83 | 1.83 |
| D3 | warm | probe_click_to_frame_proxy | 1 | 25.37 | 25.37 | 25.37 |
| D3 | warm | read | 1 | 0.81 | 0.81 | 0.81 |
| D3 | warm | scene_build | 1 | 30.16 | 30.16 | 30.16 |
| D3 | warm | validate | 1 | 42.67 | 42.67 | 42.67 |
| D10 | cold | open_command_to_first_interactive_ms | 1 | 446.11 | 446.11 | 446.11 |
| D10 | cold | first_draw_and_submit_proxy | 1 | 29.89 | 29.89 | 29.89 |
| D10 | cold | first_projection | 1 | 12.86 | 12.86 | 12.86 |
| D10 | cold | first_tiles | 1 | 47.03 | 47.03 | 47.03 |
| D10 | cold | layout | 1 | 6.08 | 6.08 | 6.08 |
| D10 | cold | probe_click_to_frame_proxy | 1 | 27.77 | 27.77 | 27.77 |
| D10 | cold | read | 1 | 1.38 | 1.38 | 1.38 |
| D10 | cold | scene_build | 1 | 95.25 | 95.25 | 95.25 |
| D10 | cold | validate | 1 | 138.57 | 138.57 | 138.57 |
| D10 | warm | open_command_to_first_interactive_ms | 1 | 491.52 | 491.52 | 491.52 |
| D10 | warm | first_draw_and_submit_proxy | 1 | 29.56 | 29.56 | 29.56 |
| D10 | warm | first_projection | 1 | 13.04 | 13.04 | 13.04 |
| D10 | warm | first_tiles | 1 | 48.11 | 48.11 | 48.11 |
| D10 | warm | layout | 1 | 5.69 | 5.69 | 5.69 |
| D10 | warm | probe_click_to_frame_proxy | 1 | 27.01 | 27.01 | 27.01 |
| D10 | warm | read | 1 | 1.24 | 1.24 | 1.24 |
| D10 | warm | scene_build | 1 | 94.71 | 94.71 | 94.71 |
| D10 | warm | validate | 1 | 139.48 | 139.48 | 139.48 |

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

- D3 cold group_drag buffer_acquire_count：p50=485.000 ms，p95=485.000 ms，max=485.000 ms，count=1
- D3 cold group_drag buffer_acquire_ms_per_call：p50=0.216 ms，p95=0.216 ms，max=0.216 ms，count=1
- D3 cold group_drag buffer_acquire_ms_total：p50=104.549 ms，p95=104.549 ms，max=104.549 ms，count=1
- D3 cold group_drag composite_count：p50=485.000 ms，p95=485.000 ms，max=485.000 ms，count=1
- D3 cold group_drag composite_ms_per_call：p50=20.165 ms，p95=20.165 ms，max=20.165 ms，count=1
- D3 cold group_drag composite_ms_total：p50=9779.931 ms，p95=9779.931 ms，max=9779.931 ms，count=1
- D3 cold group_drag format_conversion_count：p50=112.000 ms，p95=112.000 ms，max=112.000 ms，count=1
- D3 cold group_drag format_conversion_ms_per_call：p50=0.041 ms，p95=0.041 ms，max=0.041 ms，count=1
- D3 cold group_drag format_conversion_ms_total：p50=4.623 ms，p95=4.623 ms，max=4.623 ms，count=1
- D3 cold group_drag present_count：p50=485.000 ms，p95=485.000 ms，max=485.000 ms，count=1
- D3 cold group_drag present_ms_per_call：p50=10.363 ms，p95=10.363 ms，max=10.363 ms，count=1
- D3 cold group_drag present_ms_total：p50=5026.004 ms，p95=5026.004 ms，max=5026.004 ms，count=1
- D3 cold node_drag buffer_acquire_count：p50=474.000 ms，p95=474.000 ms，max=474.000 ms，count=1
- D3 cold node_drag buffer_acquire_ms_per_call：p50=0.213 ms，p95=0.213 ms，max=0.213 ms，count=1
- D3 cold node_drag buffer_acquire_ms_total：p50=100.764 ms，p95=100.764 ms，max=100.764 ms，count=1
- D3 cold node_drag composite_count：p50=474.000 ms，p95=474.000 ms，max=474.000 ms，count=1
- D3 cold node_drag composite_ms_per_call：p50=21.012 ms，p95=21.012 ms，max=21.012 ms，count=1
- D3 cold node_drag composite_ms_total：p50=9959.843 ms，p95=9959.843 ms，max=9959.843 ms，count=1
- D3 cold node_drag format_conversion_count：p50=128.000 ms，p95=128.000 ms，max=128.000 ms，count=1
- D3 cold node_drag format_conversion_ms_per_call：p50=0.037 ms，p95=0.037 ms，max=0.037 ms，count=1
- D3 cold node_drag format_conversion_ms_total：p50=4.798 ms，p95=4.798 ms，max=4.798 ms，count=1
- D3 cold node_drag present_count：p50=474.000 ms，p95=474.000 ms，max=474.000 ms，count=1
- D3 cold node_drag present_ms_per_call：p50=10.204 ms，p95=10.204 ms，max=10.204 ms，count=1
- D3 cold node_drag present_ms_total：p50=4836.626 ms，p95=4836.626 ms，max=4836.626 ms，count=1
- D3 cold pan buffer_acquire_count：p50=738.000 ms，p95=738.000 ms，max=738.000 ms，count=1
- D3 cold pan buffer_acquire_ms_per_call：p50=0.219 ms，p95=0.219 ms，max=0.219 ms，count=1
- D3 cold pan buffer_acquire_ms_total：p50=161.668 ms，p95=161.668 ms，max=161.668 ms，count=1
- D3 cold pan composite_count：p50=738.000 ms，p95=738.000 ms，max=738.000 ms，count=1
- D3 cold pan composite_ms_per_call：p50=9.222 ms，p95=9.222 ms，max=9.222 ms，count=1
- D3 cold pan composite_ms_total：p50=6805.642 ms，p95=6805.642 ms，max=6805.642 ms，count=1
- D3 cold pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D3 cold pan format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D3 cold pan format_conversion_ms_total：p50=9.926 ms，p95=9.926 ms，max=9.926 ms，count=1
- D3 cold pan present_count：p50=738.000 ms，p95=738.000 ms，max=738.000 ms，count=1
- D3 cold pan present_ms_per_call：p50=10.253 ms，p95=10.253 ms，max=10.253 ms，count=1
- D3 cold pan present_ms_total：p50=7566.661 ms，p95=7566.661 ms，max=7566.661 ms，count=1
- D3 cold zoom buffer_acquire_count：p50=758.000 ms，p95=758.000 ms，max=758.000 ms，count=1
- D3 cold zoom buffer_acquire_ms_per_call：p50=0.218 ms，p95=0.218 ms，max=0.218 ms，count=1
- D3 cold zoom buffer_acquire_ms_total：p50=164.931 ms，p95=164.931 ms，max=164.931 ms，count=1
- D3 cold zoom composite_count：p50=758.000 ms，p95=758.000 ms，max=758.000 ms，count=1
- D3 cold zoom composite_ms_per_call：p50=9.039 ms，p95=9.039 ms，max=9.039 ms，count=1
- D3 cold zoom composite_ms_total：p50=6851.192 ms，p95=6851.192 ms，max=6851.192 ms，count=1
- D3 cold zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D3 cold zoom format_conversion_ms_per_call：p50=0.037 ms，p95=0.037 ms，max=0.037 ms，count=1
- D3 cold zoom format_conversion_ms_total：p50=9.123 ms，p95=9.123 ms，max=9.123 ms，count=1
- D3 cold zoom present_count：p50=758.000 ms，p95=758.000 ms，max=758.000 ms，count=1
- D3 cold zoom present_ms_per_call：p50=10.301 ms，p95=10.301 ms，max=10.301 ms，count=1
- D3 cold zoom present_ms_total：p50=7807.898 ms，p95=7807.898 ms，max=7807.898 ms，count=1
- D3 warm group_drag buffer_acquire_count：p50=485.000 ms，p95=485.000 ms，max=485.000 ms，count=1
- D3 warm group_drag buffer_acquire_ms_per_call：p50=0.218 ms，p95=0.218 ms，max=0.218 ms，count=1
- D3 warm group_drag buffer_acquire_ms_total：p50=105.883 ms，p95=105.883 ms，max=105.883 ms，count=1
- D3 warm group_drag composite_count：p50=485.000 ms，p95=485.000 ms，max=485.000 ms，count=1
- D3 warm group_drag composite_ms_per_call：p50=20.125 ms，p95=20.125 ms，max=20.125 ms，count=1
- D3 warm group_drag composite_ms_total：p50=9760.426 ms，p95=9760.426 ms，max=9760.426 ms，count=1
- D3 warm group_drag format_conversion_count：p50=112.000 ms，p95=112.000 ms，max=112.000 ms，count=1
- D3 warm group_drag format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D3 warm group_drag format_conversion_ms_total：p50=4.360 ms，p95=4.360 ms，max=4.360 ms，count=1
- D3 warm group_drag present_count：p50=485.000 ms，p95=485.000 ms，max=485.000 ms，count=1
- D3 warm group_drag present_ms_per_call：p50=10.382 ms，p95=10.382 ms，max=10.382 ms，count=1
- D3 warm group_drag present_ms_total：p50=5035.485 ms，p95=5035.485 ms，max=5035.485 ms，count=1
- D3 warm node_drag buffer_acquire_count：p50=467.000 ms，p95=467.000 ms，max=467.000 ms，count=1
- D3 warm node_drag buffer_acquire_ms_per_call：p50=0.221 ms，p95=0.221 ms，max=0.221 ms，count=1
- D3 warm node_drag buffer_acquire_ms_total：p50=103.320 ms，p95=103.320 ms，max=103.320 ms，count=1
- D3 warm node_drag composite_count：p50=467.000 ms，p95=467.000 ms，max=467.000 ms，count=1
- D3 warm node_drag composite_ms_per_call：p50=21.343 ms，p95=21.343 ms，max=21.343 ms，count=1
- D3 warm node_drag composite_ms_total：p50=9967.112 ms，p95=9967.112 ms，max=9967.112 ms，count=1
- D3 warm node_drag format_conversion_count：p50=128.000 ms，p95=128.000 ms，max=128.000 ms，count=1
- D3 warm node_drag format_conversion_ms_per_call：p50=0.041 ms，p95=0.041 ms，max=0.041 ms，count=1
- D3 warm node_drag format_conversion_ms_total：p50=5.202 ms，p95=5.202 ms，max=5.202 ms，count=1
- D3 warm node_drag present_count：p50=467.000 ms，p95=467.000 ms，max=467.000 ms，count=1
- D3 warm node_drag present_ms_per_call：p50=10.351 ms，p95=10.351 ms，max=10.351 ms，count=1
- D3 warm node_drag present_ms_total：p50=4833.828 ms，p95=4833.828 ms，max=4833.828 ms，count=1
- D3 warm pan buffer_acquire_count：p50=727.000 ms，p95=727.000 ms，max=727.000 ms，count=1
- D3 warm pan buffer_acquire_ms_per_call：p50=0.224 ms，p95=0.224 ms，max=0.224 ms，count=1
- D3 warm pan buffer_acquire_ms_total：p50=162.734 ms，p95=162.734 ms，max=162.734 ms，count=1
- D3 warm pan composite_count：p50=727.000 ms，p95=727.000 ms，max=727.000 ms，count=1
- D3 warm pan composite_ms_per_call：p50=9.419 ms，p95=9.419 ms，max=9.419 ms，count=1
- D3 warm pan composite_ms_total：p50=6847.912 ms，p95=6847.912 ms，max=6847.912 ms，count=1
- D3 warm pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D3 warm pan format_conversion_ms_per_call：p50=0.041 ms，p95=0.041 ms，max=0.041 ms，count=1
- D3 warm pan format_conversion_ms_total：p50=10.790 ms，p95=10.790 ms，max=10.790 ms，count=1
- D3 warm pan present_count：p50=727.000 ms，p95=727.000 ms，max=727.000 ms，count=1
- D3 warm pan present_ms_per_call：p50=10.347 ms，p95=10.347 ms，max=10.347 ms，count=1
- D3 warm pan present_ms_total：p50=7522.225 ms，p95=7522.225 ms，max=7522.225 ms，count=1
- D3 warm zoom buffer_acquire_count：p50=748.000 ms，p95=748.000 ms，max=748.000 ms，count=1
- D3 warm zoom buffer_acquire_ms_per_call：p50=0.223 ms，p95=0.223 ms，max=0.223 ms，count=1
- D3 warm zoom buffer_acquire_ms_total：p50=166.586 ms，p95=166.586 ms，max=166.586 ms，count=1
- D3 warm zoom composite_count：p50=748.000 ms，p95=748.000 ms，max=748.000 ms，count=1
- D3 warm zoom composite_ms_per_call：p50=9.166 ms，p95=9.166 ms，max=9.166 ms，count=1
- D3 warm zoom composite_ms_total：p50=6856.454 ms，p95=6856.454 ms，max=6856.454 ms，count=1
- D3 warm zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D3 warm zoom format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D3 warm zoom format_conversion_ms_total：p50=9.498 ms，p95=9.498 ms，max=9.498 ms，count=1
- D3 warm zoom present_count：p50=748.000 ms，p95=748.000 ms，max=748.000 ms，count=1
- D3 warm zoom present_ms_per_call：p50=10.418 ms，p95=10.418 ms，max=10.418 ms，count=1
- D3 warm zoom present_ms_total：p50=7792.887 ms，p95=7792.887 ms，max=7792.887 ms，count=1
- D10 cold group_drag buffer_acquire_count：p50=484.000 ms，p95=484.000 ms，max=484.000 ms，count=1
- D10 cold group_drag buffer_acquire_ms_per_call：p50=0.218 ms，p95=0.218 ms，max=0.218 ms，count=1
- D10 cold group_drag buffer_acquire_ms_total：p50=105.629 ms，p95=105.629 ms，max=105.629 ms，count=1
- D10 cold group_drag composite_count：p50=484.000 ms，p95=484.000 ms，max=484.000 ms，count=1
- D10 cold group_drag composite_ms_per_call：p50=20.140 ms，p95=20.140 ms，max=20.140 ms，count=1
- D10 cold group_drag composite_ms_total：p50=9747.588 ms，p95=9747.588 ms，max=9747.588 ms，count=1
- D10 cold group_drag format_conversion_count：p50=112.000 ms，p95=112.000 ms，max=112.000 ms，count=1
- D10 cold group_drag format_conversion_ms_per_call：p50=0.036 ms，p95=0.036 ms，max=0.036 ms，count=1
- D10 cold group_drag format_conversion_ms_total：p50=3.990 ms，p95=3.990 ms，max=3.990 ms，count=1
- D10 cold group_drag present_count：p50=484.000 ms，p95=484.000 ms，max=484.000 ms，count=1
- D10 cold group_drag present_ms_per_call：p50=10.294 ms，p95=10.294 ms，max=10.294 ms，count=1
- D10 cold group_drag present_ms_total：p50=4982.240 ms，p95=4982.240 ms，max=4982.240 ms，count=1
- D10 cold node_drag buffer_acquire_count：p50=469.000 ms，p95=469.000 ms，max=469.000 ms，count=1
- D10 cold node_drag buffer_acquire_ms_per_call：p50=0.219 ms，p95=0.219 ms，max=0.219 ms，count=1
- D10 cold node_drag buffer_acquire_ms_total：p50=102.607 ms，p95=102.607 ms，max=102.607 ms，count=1
- D10 cold node_drag composite_count：p50=469.000 ms，p95=469.000 ms，max=469.000 ms，count=1
- D10 cold node_drag composite_ms_per_call：p50=21.006 ms，p95=21.006 ms，max=21.006 ms，count=1
- D10 cold node_drag composite_ms_total：p50=9851.722 ms，p95=9851.722 ms，max=9851.722 ms，count=1
- D10 cold node_drag format_conversion_count：p50=128.000 ms，p95=128.000 ms，max=128.000 ms，count=1
- D10 cold node_drag format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 cold node_drag format_conversion_ms_total：p50=4.827 ms，p95=4.827 ms，max=4.827 ms，count=1
- D10 cold node_drag present_count：p50=469.000 ms，p95=469.000 ms，max=469.000 ms，count=1
- D10 cold node_drag present_ms_per_call：p50=10.316 ms，p95=10.316 ms，max=10.316 ms，count=1
- D10 cold node_drag present_ms_total：p50=4838.251 ms，p95=4838.251 ms，max=4838.251 ms，count=1
- D10 cold pan buffer_acquire_count：p50=720.000 ms，p95=720.000 ms，max=720.000 ms，count=1
- D10 cold pan buffer_acquire_ms_per_call：p50=0.219 ms，p95=0.219 ms，max=0.219 ms，count=1
- D10 cold pan buffer_acquire_ms_total：p50=158.012 ms，p95=158.012 ms，max=158.012 ms，count=1
- D10 cold pan composite_count：p50=720.000 ms，p95=720.000 ms，max=720.000 ms，count=1
- D10 cold pan composite_ms_per_call：p50=9.401 ms，p95=9.401 ms，max=9.401 ms，count=1
- D10 cold pan composite_ms_total：p50=6768.915 ms，p95=6768.915 ms，max=6768.915 ms，count=1
- D10 cold pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D10 cold pan format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D10 cold pan format_conversion_ms_total：p50=10.329 ms，p95=10.329 ms，max=10.329 ms，count=1
- D10 cold pan present_count：p50=720.000 ms，p95=720.000 ms，max=720.000 ms，count=1
- D10 cold pan present_ms_per_call：p50=10.259 ms，p95=10.259 ms，max=10.259 ms，count=1
- D10 cold pan present_ms_total：p50=7386.524 ms，p95=7386.524 ms，max=7386.524 ms，count=1
- D10 cold zoom buffer_acquire_count：p50=739.000 ms，p95=739.000 ms，max=739.000 ms，count=1
- D10 cold zoom buffer_acquire_ms_per_call：p50=0.222 ms，p95=0.222 ms，max=0.222 ms，count=1
- D10 cold zoom buffer_acquire_ms_total：p50=163.922 ms，p95=163.922 ms，max=163.922 ms，count=1
- D10 cold zoom composite_count：p50=739.000 ms，p95=739.000 ms，max=739.000 ms，count=1
- D10 cold zoom composite_ms_per_call：p50=9.256 ms，p95=9.256 ms，max=9.256 ms，count=1
- D10 cold zoom composite_ms_total：p50=6840.042 ms，p95=6840.042 ms，max=6840.042 ms，count=1
- D10 cold zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D10 cold zoom format_conversion_ms_per_call：p50=0.037 ms，p95=0.037 ms，max=0.037 ms，count=1
- D10 cold zoom format_conversion_ms_total：p50=9.008 ms，p95=9.008 ms，max=9.008 ms，count=1
- D10 cold zoom present_count：p50=739.000 ms，p95=739.000 ms，max=739.000 ms，count=1
- D10 cold zoom present_ms_per_call：p50=10.410 ms，p95=10.410 ms，max=10.410 ms，count=1
- D10 cold zoom present_ms_total：p50=7693.210 ms，p95=7693.210 ms，max=7693.210 ms，count=1
- D10 warm group_drag buffer_acquire_count：p50=485.000 ms，p95=485.000 ms，max=485.000 ms，count=1
- D10 warm group_drag buffer_acquire_ms_per_call：p50=0.214 ms，p95=0.214 ms，max=0.214 ms，count=1
- D10 warm group_drag buffer_acquire_ms_total：p50=103.925 ms，p95=103.925 ms，max=103.925 ms，count=1
- D10 warm group_drag composite_count：p50=485.000 ms，p95=485.000 ms，max=485.000 ms，count=1
- D10 warm group_drag composite_ms_per_call：p50=20.111 ms，p95=20.111 ms，max=20.111 ms，count=1
- D10 warm group_drag composite_ms_total：p50=9753.919 ms，p95=9753.919 ms，max=9753.919 ms，count=1
- D10 warm group_drag format_conversion_count：p50=112.000 ms，p95=112.000 ms，max=112.000 ms，count=1
- D10 warm group_drag format_conversion_ms_per_call：p50=0.036 ms，p95=0.036 ms，max=0.036 ms，count=1
- D10 warm group_drag format_conversion_ms_total：p50=4.067 ms，p95=4.067 ms，max=4.067 ms，count=1
- D10 warm group_drag present_count：p50=485.000 ms，p95=485.000 ms，max=485.000 ms，count=1
- D10 warm group_drag present_ms_per_call：p50=10.249 ms，p95=10.249 ms，max=10.249 ms，count=1
- D10 warm group_drag present_ms_total：p50=4970.572 ms，p95=4970.572 ms，max=4970.572 ms，count=1
- D10 warm node_drag buffer_acquire_count：p50=468.000 ms，p95=468.000 ms，max=468.000 ms，count=1
- D10 warm node_drag buffer_acquire_ms_per_call：p50=0.214 ms，p95=0.214 ms，max=0.214 ms，count=1
- D10 warm node_drag buffer_acquire_ms_total：p50=100.286 ms，p95=100.286 ms，max=100.286 ms，count=1
- D10 warm node_drag composite_count：p50=468.000 ms，p95=468.000 ms，max=468.000 ms，count=1
- D10 warm node_drag composite_ms_per_call：p50=21.088 ms，p95=21.088 ms，max=21.088 ms，count=1
- D10 warm node_drag composite_ms_total：p50=9869.091 ms，p95=9869.091 ms，max=9869.091 ms，count=1
- D10 warm node_drag format_conversion_count：p50=128.000 ms，p95=128.000 ms，max=128.000 ms，count=1
- D10 warm node_drag format_conversion_ms_per_call：p50=0.038 ms，p95=0.038 ms，max=0.038 ms，count=1
- D10 warm node_drag format_conversion_ms_total：p50=4.904 ms，p95=4.904 ms，max=4.904 ms，count=1
- D10 warm node_drag present_count：p50=468.000 ms，p95=468.000 ms，max=468.000 ms，count=1
- D10 warm node_drag present_ms_per_call：p50=10.282 ms，p95=10.282 ms，max=10.282 ms，count=1
- D10 warm node_drag present_ms_total：p50=4812.079 ms，p95=4812.079 ms，max=4812.079 ms，count=1
- D10 warm pan buffer_acquire_count：p50=720.000 ms，p95=720.000 ms，max=720.000 ms，count=1
- D10 warm pan buffer_acquire_ms_per_call：p50=0.220 ms，p95=0.220 ms，max=0.220 ms，count=1
- D10 warm pan buffer_acquire_ms_total：p50=158.448 ms，p95=158.448 ms，max=158.448 ms，count=1
- D10 warm pan composite_count：p50=720.000 ms，p95=720.000 ms，max=720.000 ms，count=1
- D10 warm pan composite_ms_per_call：p50=9.406 ms，p95=9.406 ms，max=9.406 ms，count=1
- D10 warm pan composite_ms_total：p50=6772.100 ms，p95=6772.100 ms，max=6772.100 ms，count=1
- D10 warm pan format_conversion_count：p50=264.000 ms，p95=264.000 ms，max=264.000 ms，count=1
- D10 warm pan format_conversion_ms_per_call：p50=0.039 ms，p95=0.039 ms，max=0.039 ms，count=1
- D10 warm pan format_conversion_ms_total：p50=10.213 ms，p95=10.213 ms，max=10.213 ms，count=1
- D10 warm pan present_count：p50=720.000 ms，p95=720.000 ms，max=720.000 ms，count=1
- D10 warm pan present_ms_per_call：p50=10.254 ms，p95=10.254 ms，max=10.254 ms，count=1
- D10 warm pan present_ms_total：p50=7382.612 ms，p95=7382.612 ms，max=7382.612 ms，count=1
- D10 warm zoom buffer_acquire_count：p50=741.000 ms，p95=741.000 ms，max=741.000 ms，count=1
- D10 warm zoom buffer_acquire_ms_per_call：p50=0.221 ms，p95=0.221 ms，max=0.221 ms，count=1
- D10 warm zoom buffer_acquire_ms_total：p50=163.649 ms，p95=163.649 ms，max=163.649 ms，count=1
- D10 warm zoom composite_count：p50=741.000 ms，p95=741.000 ms，max=741.000 ms，count=1
- D10 warm zoom composite_ms_per_call：p50=9.243 ms，p95=9.243 ms，max=9.243 ms，count=1
- D10 warm zoom composite_ms_total：p50=6848.720 ms，p95=6848.720 ms，max=6848.720 ms，count=1
- D10 warm zoom format_conversion_count：p50=244.000 ms，p95=244.000 ms，max=244.000 ms，count=1
- D10 warm zoom format_conversion_ms_per_call：p50=0.037 ms，p95=0.037 ms，max=0.037 ms，count=1
- D10 warm zoom format_conversion_ms_total：p50=9.023 ms，p95=9.023 ms，max=9.023 ms，count=1
- D10 warm zoom present_count：p50=741.000 ms，p95=741.000 ms，max=741.000 ms，count=1
- D10 warm zoom present_ms_per_call：p50=10.373 ms，p95=10.373 ms，max=10.373 ms，count=1
- D10 warm zoom present_ms_total：p50=7686.749 ms，p95=7686.749 ms，max=7686.749 ms，count=1

## 失败轮次

无失败轮次。

## 总计

- scenarios：4，expected rounds：4，raw records：4，completed：4，failed：0，failure_rate：0.0000
- 缺失或失败字段在 JSON 中为 `null`，不填零，不重跑补齐。
