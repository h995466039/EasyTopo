# M0 Pure-CPU Renderer Notes

## Scope

`crates/topo-render` implements the offscreen renderer contract for EasyTopo. It uses `tiny-skia = "=0.11.4"` and has no GUI, GPU, windowing, or async-runtime dependency. The crate produces opaque RGBA tiles, straight-alpha dynamic overlays, deterministic hit-test candidates, screen-space label layouts, aggregate overview data, and cache bookkeeping.

The permanent artifact at `artifacts/m0/render_contract/tile_consistency_512.ppm` is generated from the shared fixture at `crates/topo-render/tests/fixtures/tile_consistency.json`. It is a 512×512 P6 PPM rendering of one independent full canvas with the selection and hover overlay composited on top. It exercises parallel curved links, self-loops, a long physical edge, L2 dashes, L3 dots, anti-aliased boundaries, and all node tiers.

Reproduce the artifact with:

```text
cargo run --offline -p topo-render --locked --example render_artifact
```

The generated file has 786,447 bytes and this fixed SHA-256 digest:

```text
a7ae2dc98368e6846e0fb3cc66c41353d3f9f169b6311af4dd037748c550a378  artifacts/m0/render_contract/tile_consistency_512.ppm
```

Selection and hover are rendered through `rasterize_overlay` and composited over the static full image. They are not baked into the static raster or its cache key.

## Public API

The crate root re-exports the public types and functions from `crates/topo-render/src/lib.rs`. The principal raster entry points are:

```rust
pub fn rasterize_tile(
    scene: &Scene,
    projection: &Projection,
    coord: TileCoord,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<RenderedTile, RenderError>;

pub fn rasterize_tile_with_stats(
    scene: &Scene,
    projection: &Projection,
    coord: TileCoord,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<TileRasterOutput, RenderError>;

pub fn rasterize_full(
    scene: &Scene,
    projection: &Projection,
    region: TileRegion,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<RenderedImage, RenderError>;

pub fn rasterize_full_with_stats(
    scene: &Scene,
    projection: &Projection,
    region: TileRegion,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<FullRasterOutput, RenderError>;

pub fn rasterize_overlay(
    scene: &Scene,
    projection: &Projection,
    region: TileRegion,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<RenderedImage, RenderError>;
```

`rasterize_tile` returns an opaque 256×256 tile. `rasterize_full` renders one independent canvas over the requested tile-aligned region. `rasterize_overlay` renders only selected and hovered nodes, representations, links, and aggregate edges over a transparent canvas and returns straight-alpha RGBA suitable for source-over compositing.

The picking and label entry points are:

```rust
pub fn pick_at(
    scene: &Scene,
    projection: &Projection,
    pointer_logical: LogicalPoint,
    tolerance: f64,
) -> Option<PickHit>;

pub fn pick_at_default(
    scene: &Scene,
    projection: &Projection,
    pointer_logical: LogicalPoint,
) -> Option<PickHit>;

pub fn pick_candidates(
    scene: &Scene,
    projection: &Projection,
    pointer_logical: LogicalPoint,
    tolerance: f64,
) -> Vec<PickHit>;

pub fn layout_labels(
    scene: &Scene,
    projection: &Projection,
    focus_node: Option<&str>,
    budget: LabelBudget,
) -> LabelLayout;
```

The cancellable variants are `pick_at_with_cancel`, `pick_at_default_with_cancel`, `pick_candidates_with_cancel`, and `layout_labels_with_cancel`. The non-cancellable functions above are compatibility wrappers for callers that do not supply a cancellation callback.

`Scene` construction and position updates use:

```rust
Scene::from_validated(
    package: &ValidatedPackage,
    positions: &[Point],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Scene, RenderError>;

Scene::from_validated_with_metadata(
    package: &ValidatedPackage,
    positions: &[Point],
    metadata: SceneMetadata,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Scene, RenderError>;

Scene::update_positions(
    &mut self,
    updates: &[(NodeIndex, Point)],
) -> Result<PositionUpdateReport, RenderError>;

Scene::update_positions_with_layout(
    &mut self,
    updates: &[(NodeIndex, Point)],
    layout_generation: u64,
) -> Result<PositionUpdateReport, RenderError>;
```

`PositionUpdateReport` contains:

| Field | Meaning |
| --- | --- |
| `changed` | Whether any node position changed |
| `moved_nodes` | Number of nodes whose position changed |
| `moved_links` | Number of incident link geometries rebuilt |
| `dirty_node_cell_entries` | Old/new node-grid entries touched |
| `dirty_link_cell_entries` | Old/new link-grid entries touched |
| `dirty_world_bounds` | Old/new node bounds, incident link bounds, and cached Overview aggregate-invalidation bounds |
| `dirty_aggregate_world_bounds` | Old/new affected Overview representation and aggregate-edge bounds from cached views |
| `position_generation` | New scene position generation |
| `layout_generation` | Active layout generation |

Projection and cache entry points are:

```rust
Camera::new(center_world: Point, zoom: f64) -> Result<Camera, RenderError>;
Camera::fit_all(
    bounds: WorldRect,
    viewport_logical_size: LogicalSize,
    padding_logical: f64,
) -> Result<Camera, RenderError>;
Viewport::new(
    logical_width: f64,
    logical_height: f64,
    dpi_scale: f64,
) -> Result<Viewport, RenderError>;

Projection::new(
    scene: &Scene,
    camera: Camera,
    viewport: Viewport,
    config: ProjectionConfig,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Projection, RenderError>;

Projection::tile_key(&self, scene: &Scene, coord: TileCoord) -> TileContentKey;
Projection::tile_key_with_cancel(
    &self,
    scene: &Scene,
    coord: TileCoord,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<TileContentKey, RenderError>;

TileCache::new() -> TileCache;
TileCache::with_limit_bytes(limit_bytes: usize) -> TileCache;
TileCache::get_or_rasterize(
    &mut self,
    scene: &Scene,
    projection: &Projection,
    coord: TileCoord,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<CachedTile, RenderError>;
TileCache::invalidate_world_rects(
    &mut self,
    projection: &Projection,
    dirty_rects: &[WorldRect],
) -> usize;

RenderMetrics::new(
    projection: &Projection,
    raster: RasterStats,
    labels: Option<&LabelLayout>,
    cache: Option<&TileCache>,
) -> RenderMetrics;
```

Important exported constants and result types include:

| Item | Value or meaning |
| --- | --- |
| `TILE_SIZE` | `256` pixels |
| `TILE_PADDING` | `2` pixels of semantic tile padding |
| `TILE_BYTES` | `262_144` bytes per opaque RGBA tile |
| `DEFAULT_TILE_CACHE_LIMIT_BYTES` | `96 * 1024 * 1024` bytes |
| `DEFAULT_PICK_TOLERANCE_LOGICAL` | `5.0` logical pixels |
| `LINK_WIDTH_LOGICAL` | `1.5` logical pixels |
| `AGGREGATE_MAX_RADIUS_LOGICAL` | `18.0` logical pixels |
| `RenderedTile` | `coord`, `width`, `height`, and row-major RGBA bytes |
| `RenderedImage` | `origin_tile`, `width`, `height`, and row-major RGBA bytes |
| `RenderMetrics` | projection, raster, optional label, and optional cache metrics |

Static tiles and full images are filled with `(244, 246, 248, 255)` before drawing, so every static pixel is fully opaque.

## Scene, Projection, and Thread Safety

`Scene` owns the immutable validated snapshot and network index behind an `Arc<SceneShared>`, plus mutable position, bounds, link-geometry, and spatial-grid state. It also owns an `AggregateCache` guarded by a `Mutex`. Shared references to a `Scene` are safe to use from multiple tile workers. The aggregate cache is serialized internally while tile workers read the immutable scene state without holding that mutex.

`Scene::clone` shares the snapshot and network index and clones the dynamic position and geometry state. A clone starts with a fresh aggregate cache. Position mutation uses `&mut self`, so normal Rust borrowing prevents concurrent rendering through the same `Scene` value during a position update.

`Projection` is an immutable snapshot of camera, viewport, layer masks, selection and hover flags, folded groups, drag exclusions, generation counters, and visible-tile enumeration. It is `Send + Sync` and can be shared by reference across workers for one view. Rebuild it after camera, viewport, layer, fold, filter, or drag-exclusion changes. Selection and hover changes may reuse static tile keys and pixels, while their overlay projection can be rebuilt independently.

`TileCache` is mutable and has no internal lock. Use one cache per owner or serialize access. Cancellation callbacks are `Fn() -> bool + Sync`, so an atomic flag can be shared across workers. Scene construction, projection preparation, cancellable tile-key construction, aggregate lookup, picking, label layout, tile rendering, full rendering, overlay rendering, and cache fill poll cancellation. A cancelled tile cache fill does not insert a partially rendered tile.

Tile rendering is deterministic. Nodes are ordered by stable ID, links by layer rank and stable ID, aggregate representations by key, and aggregate edges by their bucket key. Workers may rasterize visible tiles in any order because each tile has independent immutable inputs and deterministic path construction.

## Camera, Projection, and Snapped Coordinates

The content-pixel scale is:

```text
scale = camera.zoom * viewport.dpi_scale
```

The camera origin is snapped to integer content pixels:

```text
origin_x = round(center_world.x * scale - logical_width * dpi_scale / 2)
origin_y = round(center_world.y * scale - logical_height * dpi_scale / 2)
```

`world_to_logical` and `logical_to_world` use the same snapped origin. Snapping makes tile selection and tile content keys stable for integer-pixel camera positions and avoids subpixel phase shifts between adjacent tiles. Visible tiles are computed from the snapped physical viewport bounds with `floor` at the minimum edge and `ceil` at the maximum edge. The final tile may extend beyond the logical viewport.

`Projection::tile_screen_bounds_logical` converts a tile coordinate back to screen-space logical bounds. `Projection::tile_content_bounds_world` returns the tile's exact 256×256 content-pixel rectangle in world units. `Projection::tiles_for_world_rect` expands a dirty rectangle by `12 / zoom` world units before enumerating affected tiles.

World geometry stays in `f64` from the scene position through the camera scale and global content-pixel coordinates. Raster primitives quantize global coordinates to `1/64` content pixel, subtract the canvas origin in `f64`, and only then cast local coordinates to `f32` for `tiny-skia`. This preserves shapes, strokes, self-loops, and picking around large world coordinates such as `1e9` under high zoom. No absolute-coordinate `f32` conversion occurs before origin subtraction.

## Tile Coordinates, Padding, Guard, and Cropping

A tile coordinate `(x, y)` covers content pixels:

```text
[x * 256, (x + 1) * 256) × [y * 256, (y + 1) * 256)
```

The public tile is always 256×256 RGBA. Tile geometry and tile keys use `TILE_PADDING = 2` content pixels on each side of the nominal tile rectangle. This semantic padding includes nodes, links, and aggregate geometry that can contribute pixels across a tile boundary.

Overview signature construction uses conservative grid queries and then exact geometry. Representation queries use `AGGREGATE_OVERVIEW_MARGIN_LOGICAL = 24.25` logical pixels (maximum 18-pixel aggregate radius, 5-pixel selected-outline offset, and half of the 2.5-pixel outline stroke) plus a `2 / scale` antialias margin, then accept an aggregate representation only when its center is within its actual `aggregate_radius_logical(member_count) + 3.5` folded-ring offset `+ 0.6` half-stroke `+ 1` logical pixel; real-node representations use the node radius plus 2 logical pixels. Aggregate-edge queries use that overview margin plus 8 logical pixels, then apply exact geometry: internal edges test the ring at the source aggregate radius plus 4 logical pixels and half link stroke; non-internal edges test the center-to-center segment with stroke/cull margin; forward arrows test the drawn triangle with target aggregate radius plus 2 logical-pixel clearance, 8-pixel length, and 4-pixel half-width. The target radius is the actual target representation's radius, falling back to 18 only when that representation is unavailable.

The `24.25` value is therefore a conservative query bound rather than a fixed key extent for every representation or arrow. A folded-group rim or forward arrow entering a tile changes that tile's key even when the representation center is outside the public tile bounds, while unrelated tiles retain identical keys. Selection remains overlay-only even though the conservative query bound covers its extent.

The rasterizer uses an additional internal tessellation guard of 40 pixels. The internal tile surface is therefore 340×340 pixels with margin `2 + 40 = 42` pixels per side. Its content origin is:

```text
(tile.x * 256 - 42, tile.y * 256 - 42)
```

After rendering, the central 256×256 region is cropped from `(42, 42)` and returned as the public tile.

The CPU raster paths transfer the padded pixel storage with `tiny_skia::Pixmap::take()` before cropping. Content tiles crop that opaque buffer into the public 256×256 tile, while overlay rendering demultiplies the taken buffer in place to straight-alpha RGBA. This avoids duplicating the entire guarded surface before the public output is formed.

Paths are constructed deterministically in global content-pixel space. Solid stroke outlines are subdivided into chunks of at most 16 pixels, clipped to the output rectangle expanded by the stroke radius plus an 8-pixel cull margin, and kept inside the 42-pixel guard. This prevents `tiny-skia` from choosing different edge-clipping precision for a path that crosses a tile surface boundary but does not touch the public tile. Round caps, join circles, polygon fills, and node outlines use the same global `f64` construction before local conversion. Paths whose global span exceeds exact floating-point chunk counts fall back to visible-length-relative chunks with bounded integer iteration, and the loop batches poll cancellation.

L2 long dashes and L3 dots clip each source segment to the output rectangle before enumerating dash intervals. They iterate only visible cumulative-length intervals and construct only dash segments that can affect the output rectangle. Off-screen portions of very long solid, dashed, or dotted edges do not expand into a full-length chunk sequence. Both the exact and visible-relative fallbacks cap iterations with integer counters and poll cancellation inside their loops, including for ±1e18-world-coordinate edges.

Spatial link grids use a bounded overflow bucket when a polyline spans more than 2,048 grid cells. Extremely long edges therefore do not enumerate millions of 128-world-unit cells during scene construction or position updates. Queries include overflow entries and filter them with exact geometry bounds and distances.

## Independent Full-Canvas Rendering and Statistics

`rasterize_full` is an independent single-canvas renderer. It allocates one padded canvas for the complete requested `TileRegion`, renders the scene once through the same global path builder, and crops the 42-pixel guard. It does not loop over public tiles or compose their pixels.

`rasterize_full_with_stats` reports the real work performed on that single canvas. `RasterStats.tiles` is `1`, and queried, culled, and drawn counts reflect that one canvas. By contrast, merging `rasterize_tile_with_stats` results over a multi-tile region counts features near tile boundaries in multiple guarded tile canvases. The consistency tests assert that the full image is byte-for-byte identical to independently stitched public tiles while the single-canvas stats do not equal the inflated merged tile stats.

`rasterize_tile` and `rasterize_full` use the same global path geometry, `1/64` global quantization, 16-pixel stroke chunking, output-relative clipping, and guard margin. The test suite compares an independent full render against an independently stitched tile grid at 1× and 2× DPI for Detailed and Overview projections. The Detailed fixture covers parallel curves, self-loops, long physical edges, L2 dashes, L3 dots, and anti-aliased features that straddle tile boundaries.

## Tile Keys and Dynamic Selection and Hover

`TileContentKey` includes snapshot digest and snapshot generation, scene generation, `tile_position_signature`, `tile_layout_signature`, layer mask, zoom and DPI bit patterns, detail level, `simplification_bits`, style revision, `folded_groups_hash`, `drag_exclusion_hash`, `filter_hash`, and tile coordinate. The two tile signatures and the fold/drag parts of `simplification_bits` are local to the tile; the key does not directly contain the scene's top-level `position_generation` or `layout_generation`. Position updates bump content versions only for affected nodes and links, so unrelated tiles retain their signatures, and changing `layout_generation` without changing positions does not alter static tile keys. Selection and hover are intentionally absent from the key. Camera center and viewport dimensions are also absent, so panning and resizing can reuse cached tiles while zoom or DPI changes produce new keys.

In Overview, `folded_groups_hash` hashes only folded groups attached to representations or edge endpoints relevant to that tile, and is zero when none are relevant. `drag_exclusion_hash` includes only layer-visible excluded nodes that change a relevant representation or grid cell or would draw as a nearby real node. In non-Overview levels, `folded_groups_hash` is zero and `drag_exclusion_hash` includes only excluded nodes near the tile or incident to links intersecting it. The `DragExclusion` simplification bit follows the same tile locality, even though `ProjectionStats.simplification_reasons` reports a non-empty exclusion configuration globally. In Reduced, visible links from the tile's expanded query are grouped by `medium_merge_key`; a group contributes to the key only when its straight segment (or self-loop geometry) intersects the tile's padded paint region, and the hash includes only its active, non-excluded members. Folding or excluding unrelated items therefore does not invalidate otherwise reusable tiles.

Selection and hover do not change static tile pixels. `rasterize_tile`, `rasterize_full`, and their stats paths omit all selection and hover drawing. Use `rasterize_overlay` to render only the selected and hovered nodes, aggregate representations, links, and aggregate edges. The overlay has transparent background pixels and straight-alpha RGBA pixels where geometry is drawn. A desktop renderer composites that overlay over cached static tiles without invalidating or re-rasterizing the static cache.

The `Projection` still records selection and hover state for picking, label priority, and overlay rendering, but those flags do not enter `TileContentKey` or static raster paths.

## LOD, Styling, and Drag Exclusion

`DetailLevel::from_zoom` uses four zoom thresholds:

| Zoom range | Detail level | Rendering behavior |
| --- | --- | --- |
| `zoom < 0.25` | `Overview` | Spatial aggregation and folded-group proxies |
| `0.25 <= zoom < 0.65` | `Reduced` | Node outlines, straight links, parallel-link merge groups, count pips |
| `0.65 <= zoom < 1.5` | `Detailed` | Curved parallel links, self-loops, layer dashes, status glyphs |
| `zoom >= 1.5` | `Inspection` | Detailed rendering plus port markers |

The exact boundary values `0.25`, `0.65`, and `1.5` map to Reduced, Detailed, and Inspection respectively. Values immediately below each threshold map to the preceding level. The projection records the active `SimplificationReason` values and simplification bits. Overview records `OverviewSpatialAggregation`, and adds `OverviewManualFold` when folded groups are present. Reduced records `ReducedNodeOutline`, `ReducedStraightLinks`, and `ReducedParallelMerge`. Drag exclusion records `DragExclusion` in every LOD.

Node shapes are determined by tier:

| Tier | Shape |
| --- | --- |
| `Core` | Hexagon |
| `Aggregation` | Rounded square |
| `Access` | Circle |
| `Unknown` | Diamond |

Link styles are determined by layer:

| Layer | Style |
| --- | --- |
| `Physical` | Solid |
| `L2` | Long dash, 14 logical pixels on and 6 off |
| `L3` | Dotted, 0.1 logical pixels on and 4 off |

Stroke widths and dash lengths scale by `viewport.dpi_scale`. Parallel links are sampled quadratic curves with 32 segments, 7 world units between slots, and a control-point offset of twice the slot offset. Self-loops are cubic curves distributed around the node. Node and link geometry grids use 128 world-unit cells.

Setting `ProjectionConfig::drag_excluded_nodes` excludes those nodes and every incident link from static tile rendering, full rendering, aggregate overview membership, and picking. The projection reports `drag_excluded_nodes` and a reduced `visible_draw_links` count. A drag overlay for temporary pointer positions remains a presentation responsibility because temporary positions are not committed to `Scene` until drop.

## Overview Aggregation and Position-Update Invalidation

Overview spatial aggregation uses a world grid of:

```text
grid_cell_world = 512 * 2^tier
tier = floor(log2(max(1, 0.25 / zoom))).clamp(0, 31)
```

Nodes are grouped by the outermost folded group when their group hierarchy contains a folded group, otherwise by spatial grid cell. A grid cell with one member remains a `PrimaryRepresentation` whose kind is `PrimaryKind::Node`. A grid cell with two or more members becomes `PrimaryKind::Aggregate`. Any folded group becomes `PrimaryKind::Aggregate`, including a folded group with one member. Folded groups use keys of the form `agg:fold:<group_id>`. Spatial aggregates use keys of the form `agg:grid:<tier>:<x>:<y>`.

Each `PrimaryRepresentation` carries `key`, `center_world`, `world_bounds`, `member_ids`, matching `member_indices` in deterministic member order, and status counts. Aggregate edges are bucketed by source representation, target representation, layer, and direction. Undirected edges canonicalize endpoint order. An edge whose endpoints resolve to the same representation becomes an internal ring edge. Every `AggregateEdge` retains `member_link_ids` and `member_link_indices`, plus a `StatusHistogram`.

Real IDs remain available through `AggregateView::member_node_ids`, `AggregateView::member_link_ids`, `PrimaryRepresentation::member_ids`, `AggregateEdge::member_link_ids`, and the `member_ids`/`member_link_ids` fields on pick hits. Picking an aggregate or merged link group preserves the underlying node and link IDs. `AggregateView::representation_for_node` maps each member node back to its primary representation.

The aggregate view cache has eight entries and is keyed by position generation, layer mask, grid tier, folded groups, and excluded nodes. When `Scene::update_positions` changes positions, it captures every cached aggregate view before mutation. It computes affected representation bounds and incident or member-link aggregate-edge bounds for the old views, mutates positions and link geometry, rebuilds the corresponding views for every cached configuration key, and computes the affected new bounds. Each bound is expanded by half the view's aggregate grid cell to cover markers, arrows, pips, and strokes. The report returns these as `dirty_aggregate_world_bounds` and also appends them to `dirty_world_bounds`, then clears the aggregate cache and increments the position generation.

Passing `report.dirty_world_bounds` to `TileCache::invalidate_world_rects` therefore remove cached Overview tiles covering the old and new aggregate representations, the old and new aggregate edges, and all affected real nodes and links. Overview witnesses that change membership, center, or edge endpoints do not leave stale tiles behind.

## Picking Geometry and Tolerance

`pick_candidates` uses spatial-grid queries as prefilters, keeps only candidates that pass the exact visibility and geometry/tolerance tests, and returns all real hits sorted by priority, then logical distance, then stable ID. `pick_at` returns the first candidate. `pick_at_default` uses `DEFAULT_PICK_TOLERANCE_LOGICAL = 5.0`. A non-finite pointer or a non-finite or negative tolerance produces no hits. The `_with_cancel` variants propagate cancellation into Overview aggregate lookup and candidate loops.

Priorities are `Port = 1`, `Node = 2`, `Aggregate = 2`, and `Link = 3`. Ports therefore win when a pointer is over a port marker, and links are considered after node and aggregate surfaces.

Node picking uses the exact tier polygon at the current LOD's logical node radius. The node radius is `max(16 * zoom, 4.5)` in Overview, `max(16 * zoom, 5.5)` in Reduced, and `16 * zoom` in Detailed and Inspection. Distance is zero inside the polygon and otherwise the distance to the polygon boundary. Nodes hidden by the layer mask or drag exclusion do not produce hits.

Aggregate picking uses a circular marker whose logical radius is `clamp(6 + sqrt(member_count) * 0.8, 6, 18)`. Distance is zero inside the marker and otherwise distance to its surface. Aggregate edges use either the straight center-to-center segment or, for internal edges, the ring radius of the source aggregate plus 4 logical pixels. Edges with no member links are skipped, and forward arrows are not a separate pick shape; the rendered arrow's target radius is still part of tile-key geometry.

Link picking uses `LINK_WIDTH_LOGICAL * 0.5 + tolerance` logical pixels. In Detailed and Inspection, the actual sampled curve or self-loop polyline is tested. In Reduced, visible links are grouped by `medium_merge_key`: non-self-loop groups test the straight source/target segment, self-loops test their stored curve, and each merged group returns all active member link IDs with a combined status histogram. In Overview, aggregate edges return their member link IDs. Link visibility respects the link layer mask and drag exclusion of either endpoint.

Ports are picked only in Inspection. The visible port marker radius is 2.4 logical pixels, and a port is a candidate when the pointer distance is at most `tolerance + 2.4`. The reported port surface distance is clamped to zero inside the marker.

## Desktop Drag and Selection Flow

The desktop interaction flow uses the renderer's exclusion, overlay, and invalidation hooks as follows:

1. Add dragged node IDs to `ProjectionConfig::drag_excluded_nodes`. The projection excludes those nodes and all incident links from static tiles, full rendering, aggregate membership, and picking. The tile-local drag-exclusion hash is part of `TileContentKey`, so static tiles rendered with this configuration contain no stale copies of the dragged elements.
2. Keep the excluded-node static tiles and draw temporary moved nodes and incident links as a dynamic screen-space overlay. The scene itself does not mutate on every pointer event. Static cache entries remain reusable while camera and projection state stay fixed.
3. On drop, call `Scene::update_positions` with the final positions, or `Scene::update_positions_with_layout` when the layout generation changes. The update rebuilds affected node and link grid entries and link geometries, captures and rebuilds cached Overview views, bumps position generation and affected node/link content versions, clears the aggregate cache, and returns a `PositionUpdateReport`.
4. Call `TileCache::invalidate_world_rects` with `report.dirty_world_bounds`. The report includes old/new node bounds, old/new incident link bounds, and old/new cached aggregate representation and edge bounds. The cache expands each dirty rectangle by `12 / zoom` world units and invalidates cached keys whose tile content bounds intersect it. Callers that want to audit Overview invalidation separately can also inspect `report.dirty_aggregate_world_bounds`.
5. Build a normal projection with `drag_excluded_nodes` cleared and restore static tile rendering.

For selection and hover presentation, build a projection with `selected_nodes`, `hovered_node`, `selected_links`, and `hovered_link` populated, call `rasterize_overlay` over the visible tile region, and composite the straight-alpha result over cached static tiles. Selection and hover changes do not alter static keys or pixels and therefore do not cause static tile cache misses.

## Tile Cache Accounting

Each opaque 256×256 RGBA tile is exactly `256 * 256 * 4 = 262_144` bytes, or 256 KiB. The default cache limit is 96 MiB, or `96 * 1024 * 1024 = 100_663_296` bytes, which holds exactly 384 full tiles.

`TileCache` tracks:

| Field | Meaning |
| --- | --- |
| `bytes` | Current retained RGBA bytes |
| `limit_bytes` | Configured byte ceiling |
| `entries` | Number of cached tile keys |
| `hits` | Successful `get` calls |
| `misses` | Failed `get` calls |
| `evictions` | Entries removed to make room |
| `invalidations` | Entries removed by explicit invalidation or clearing |
| `rasterizations` | Tiles rasterized by `get_or_rasterize` |
| `insertions` | Successful insert operations, including replacements |

`get_or_rasterize` polls cancellation, computes the tile key through `Projection::tile_key_with_cancel`, and checks the cache. A hit returns the shared `Arc<RenderedTile>` without rasterizing and reports `raster_stats = None`. A miss rasterizes, polls cancellation again, and only then records the rasterization and inserts the tile; inserts reject tiles larger than the byte limit and evict least-recently-used entries until the new tile fits. Cancellation during key construction (including local exclusion scans/hashes and aggregate lookup), rasterization, or the final check returns `RenderError::Cancelled` without adding or replacing a cache entry or incrementing `rasterizations`/`insertions`.

`invalidate_world_rects` removes all cached entries whose zoom and DPI bit patterns match the supplied projection and whose tile content bounds intersect an expanded dirty rectangle. Because selection and hover are absent from static keys, changing them does not require invalidating static tiles. Invalidation still removes entries across layer, LOD, and drag-exclusion key variants at affected coordinates.

## Rendering and Layout Limitations

The crate renders offscreen geometry and supports dynamic selection and hover overlays. Text shaping and glyph rasterization remain in the desktop presentation layer. Label layout uses estimated text widths, deterministic priority ordering, overlap avoidance, and budgets of 80, 180, 400, or 650 labels, optionally area-scaled for the viewport. `layout_labels_with_cancel` propagates cancellation through Overview aggregate lookup and candidate ordering.

The renderer supports uniform zoom and uniform DPI scale. It does not implement rotation, perspective transforms, gradients, image fills, or GPU backends. Tile rasterization is single-threaded per tile, and parallel tile work is coordinated by the caller. The cache has no internal concurrency protection.

Overview aggregation is spatial grid grouping plus explicit folded groups. It does not perform graph clustering. Aggregate edges connect representation centers, preserve their member links' layer dash style, and internal aggregate edges are drawn as closed rings with that same style. Reduced-mode picking uses the merged straight-segment representation for merged parallel groups.

`tiny-skia` is pinned to `0.11.4` because anti-aliasing and stroking details can change between library versions. The deterministic global path construction, 16-pixel stroke chunks, output-relative clipping, and 42-pixel internal guard keep public tile boundaries and independent full-canvas output byte-for-byte consistent under that pinned implementation.

## Timing Results

The `render_timing` example measures offscreen validation, layout, scene construction, projection preparation, and parallel visible-tile rasterization. Its defaults are seed `42`, viewport `1440×900`, and DPI scale `2.0`. It excludes window presentation, GPU upload, text shaping, and compositor work.

Measured in release mode on the current workspace host with:

```text
cargo run --offline -p topo-render --locked --release --example render_timing -- D3
cargo run --offline -p topo-render --locked --release --example render_timing -- D10
```

| Metric | D3 | D10 |
| --- | ---: | ---: |
| Input bytes | 2,837,413 | 9,457,735 |
| Nodes / ports / links | 3,000 / 18,000 / 9,000 | 10,000 / 60,000 / 30,000 |
| Groups | 180 | 600 |
| Validate | 52.428 ms | 121.267 ms |
| Layout | 1.528 ms | 5.112 ms |
| Scene build | 24.755 ms | 80.704 ms |
| Projection build | 3.646 ms | 12.161 ms |
| Detail / zoom | Overview / 0.045519 | Overview / 0.027810 |
| Viewport / DPI | 1440×900 / 2.0 | 1440×900 / 2.0 |
| Visible tiles | 96 | 96 |
| Workers | 10 | 10 |
| Tile wall time | 4.559 ms | 4.563 ms |
| Tile average / min / max | 0.364 / 0.020 / 3.488 ms | 0.403 / 0.020 / 3.287 ms |
| Tile summed CPU time | 34.960 ms | 38.727 ms |
| Drawn aggregates / aggregate edges | 83 / 737 | 61 / 717 |

Both default runs resolve to Overview because `fit_all` produces a zoom below `0.25`. Timings are single-run measurements and vary with CPU scheduling, thermal state, and host load.
