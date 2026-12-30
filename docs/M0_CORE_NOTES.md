# EasyTopo M0 Core API Notes

## Workspace crates

- `topo-core`: strict JSON decoding, v1.0 structural and semantic validation,
  immutable normalized `Snapshot`, diagnostics, and dense `NetworkIndex`.
- `topo-layout`: deterministic first-pass placement preserving source anchors.
- `topo-fixtures`: streaming deterministic D3/D10/D50 fixture generation,
  SHA-256, and benchmark manifest helpers.

## `topo-core` public API

### Entry points

```rust
pub fn validate_bytes(
    bytes: &[u8],
    limits: &Limits,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<ValidatedPackage, Diagnostics>;

pub fn validate_file(
    path: impl AsRef<std::path::Path>,
    limits: &Limits,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<ValidatedPackage, Diagnostics>;
```

`Limits::default()` sets `max_bytes = 256 MiB` and
`max_entities = 2_000_000`. JSON depth is fixed at 64 with the root value
counted as depth 1. A zero-node package with the required root arrays is valid.

`ValidatedPackage` exposes:

- `snapshot: Arc<Snapshot>`: immutable normalized facts in source array order.
- `index: Arc<NetworkIndex>`: dense indexes and adjacency tables.
- `diagnostics: Diagnostics`: warnings for a successful package.

Decode/validation failures return `Diagnostics` directly. `E_IO` is returned
for unreadable files and `E_CANCEL` for cancellation. All error codes use the
Spec 2.4 strings and each record retains optional `pointer`, `entry`, `line`,
`column`, and `entity_id`. At most 1,000 detailed records are retained while
`total_count`, `omitted_count`, severity totals, per-code totals, and
`error_summary` remain exact. Cancellation is polled at fixed work intervals
while scanning whitespace, strings, numbers, and long numeric literals; long
numbers are normalized to a bounded conversion form so finite `f64` parsing
remains cancellation-aware and overflowing literals are still rejected.

### Snapshot models

- `Snapshot { schema_version, network_id, name, groups, nodes, ports, links, extensions }`
- `Group { id, name, parent_id, extensions }`
- `Node { id, name, tier, status, layers, group_id, position, extensions }`
- `Port { id, node_id, name, status, extensions }`
- `Link { id, name, layer, source_port, target_port, direction, status, supports, extensions }`
- `Point { x, y }`
- `LayerMask`: compact set of `physical`, `l2`, and `l3`.
- `Layer`: `Physical | L2 | L3`.
- `Tier`: `Core | Aggregation | Access | Unknown`.
- `Status`: `Up | Down | Degraded | Unknown`.
- `Direction`: `Forward | Both`.

Defaults are normalized on load: omitted `groups` and `supports` become empty,
omitted status/tier become `unknown`, omitted extensions become empty maps, and
an omitted link name becomes the link ID. Name validation rejects
whitespace-only or control-character names while preserving valid display
strings.

### Dense index

`NetworkIndex` exposes `u32` dense indexes:

- ID maps: `groups_by_id`, `nodes_by_id`, `ports_by_id`, `links_by_id`, plus
  lookup methods.
- `ports_by_node: Vec<Vec<PortIndex>>` in source port order.
- `links_by_port: Vec<Vec<LinkIndex>>`.
- `link_edges: Vec<LinkEdge>` with resolved source/target port and node indexes.
- `links_by_layer: [Vec<LinkIndex>; 3]`.
- `node_layers: LayerBitset` with `contains`, `iter_indices`, and raw word access.
- CSR adjacency: `adjacency_offsets` and `adjacency` entries carrying neighbor,
  link, and relative direction (`Both`, `Forward`, or `Reverse`).
- `supports_by_link` and reverse `supported_by` tables.

## `topo-layout` public API

```rust
pub fn place(
    snapshot: &Snapshot,
    options: &LayoutOptions,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<LayoutResult, LayoutError>;
```

`LayoutResult::positions` and `placement` are aligned with `snapshot.nodes`.
All source coordinates are copied exactly and marked `PlacementKind::Source`.
Missing nodes are placed automatically by tier (core/aggregation/access),
anchored-component BFS, root-group compact blocks with visible child-group
gaps, ungrouped component blocks, and a separate isolated-node grid. Nodes with
resolved same-node loop links remain in normal layered/block placement rather
than the isolated region. Root-group members are partitioned into connectivity
component subblocks; blocks are ordered by full component size descending and
then minimum stable ID. Within a block, rows retain tier order, start in source
group-path and ID order, then receive one deterministic forward and one
backward neighbor-barycenter sweep over already placed rows. Source group-path
gaps are preserved and every tie resolves by stable ID.

`LayoutStats` reports node/source/missing/auto counts, component counts,
isolated and block counts, and collision summaries. `LayoutResult::collisions`
reports exact source-coordinate coincidence; source coordinates are never
altered to resolve it. Default spacing is 120 horizontal and 180 vertical
world units.

## `topo-fixtures` public API

```rust
pub fn generate(seed: u64, set: SetKind) -> GeneratedFixture;
pub fn write_package<W: Write>(
    writer: &mut W,
    seed: u64,
    set: SetKind,
) -> io::Result<FixtureStats>;
pub fn manifest_entry(generated: &GeneratedFixture) -> ManifestSet;
pub fn build_manifest(seed: u64, generated: &[GeneratedFixture]) -> BenchmarkManifest;
```

`SetKind` supports `D3`, `D10`, and `D50`. `generate` returns compact standard
v1.0 JSON bytes, exact statistics, byte length, and lowercase SHA-256.
`write_package` streams directly to a writer for lower peak memory.

Generator rules:

- Each 100-node block has one core (`n00001` and each block start), nine
  aggregation nodes, and ninety access nodes.
- Odd nodes receive Chinese tier names; even nodes receive English tier names.
- Every 20 nodes form one child group `sg00001..`; five consecutive child
  groups belong to parent `g00001..`.
- Each node sources three edges: next-node ring, block core attachment (the
  core attaches to the next node in its block), and `+17 mod N`.
- The first two edges per node are bidirectional `physical`; the third is
  forward `l3`. Every edge allocates two unique ports.
- Every node supports `physical` and `l3`, and no coordinates are emitted.
- All generated statuses are `up`; no synthetic status anomalies are added.
- The seed is included in `network_id` and the network display name, so a
  fixed seed and generator version produce byte-identical output while
  different seeds produce different digests.

Exact counts:

| Set | Nodes | Ports | Links | Groups (parents + children) |
|---|---:|---:|---:|---:|
| D3 | 3,000 | 18,000 | 9,000 | 180 (30 + 150) |
| D10 | 10,000 | 60,000 | 30,000 | 600 (100 + 500) |
| D50 | 50,000 | 300,000 | 150,000 | 3,000 (500 + 2,500) |

Run `cargo run -p topo-fixtures --example generate_bench -- --seed 42 --sets D3,D10`
to regenerate `fixtures/bench/D3.topo.json`, `D10.topo.json`, and
`manifest.json`. Pass `D50` in `--sets` when needed.
