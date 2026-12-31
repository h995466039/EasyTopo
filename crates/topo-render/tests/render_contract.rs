use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use serde_json::json;
use topo_core::{
    validate_bytes, validate_file, Direction, Layer, LayerMask, Limits, Point, Tier,
    ValidatedPackage,
};
use topo_layout::{place, LayoutOptions};
use topo_render::{
    aggregate_radius_logical, layout_labels, layout_labels_with_cancel, link_line_style_for_layer,
    node_shape_for_tier, pick_at, pick_at_default, pick_at_with_cancel, pick_candidates,
    pick_candidates_with_cancel, rasterize_full, rasterize_full_with_stats, rasterize_overlay,
    rasterize_tile, rasterize_tile_with_stats, CacheInsertOutcome, CacheStatus, Camera,
    DetailLevel, LabelBudget, LabelBudgetTier, LinkLineStyle, LogicalPoint, NodeShape, PickHit,
    Projection, ProjectionConfig, RenderError, RenderMetrics, RenderedImage, RenderedTile, Scene,
    SimplificationReason, TileCache, TileCoord, TileRegion, Viewport,
    DEFAULT_TILE_CACHE_LIMIT_BYTES, LABEL_BUDGET_180, LABEL_BUDGET_400, LABEL_BUDGET_650,
    LABEL_BUDGET_80, TILE_BYTES, TILE_SIZE,
};

const VARIANT_JSON: &str = r#"{
  "schema_version": "1.0",
  "network_id": "render-contract",
  "name": "Render Contract",
  "groups": [
    {"id": "g1", "name": "Group One"}
  ],
  "nodes": [
    {"id": "n-core", "name": "核心节点甲", "tier": "core", "status": "up", "layers": ["physical", "l2", "l3"], "group_id": "g1", "position": {"x": -120, "y": -40}},
    {"id": "n-agg", "name": "AG-01", "tier": "aggregation", "status": "degraded", "layers": ["physical", "l2", "l3"], "position": {"x": 120, "y": 40}},
    {"id": "n-loop", "name": "Loop Node", "tier": "access", "status": "down", "layers": ["physical"], "group_id": "g1", "position": {"x": 0, "y": 120}},
    {"id": "n-isolated", "name": "孤立点", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 0, "y": -200}},
    {"id": "n-far-a", "name": "Far A", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": -800, "y": 0}},
    {"id": "n-far-b", "name": "Far B", "tier": "access", "status": "degraded", "layers": ["physical"], "position": {"x": 800, "y": 0}}
  ],
  "ports": [
    {"id": "c1", "node_id": "n-core", "name": "C1", "status": "up"},
    {"id": "c2", "node_id": "n-core", "name": "C2", "status": "down"},
    {"id": "c3", "node_id": "n-core", "name": "C3", "status": "up"},
    {"id": "c4", "node_id": "n-core", "name": "C4", "status": "up"},
    {"id": "c5", "node_id": "n-core", "name": "C5", "status": "up"},
    {"id": "a1", "node_id": "n-agg", "name": "A1", "status": "up"},
    {"id": "a2", "node_id": "n-agg", "name": "A2", "status": "down"},
    {"id": "a3", "node_id": "n-agg", "name": "A3", "status": "degraded"},
    {"id": "a4", "node_id": "n-agg", "name": "A4", "status": "up"},
    {"id": "a5", "node_id": "n-agg", "name": "A5", "status": "up"},
    {"id": "l1", "node_id": "n-loop", "name": "L1", "status": "up"},
    {"id": "l2", "node_id": "n-loop", "name": "L2", "status": "up"},
    {"id": "l3", "node_id": "n-loop", "name": "L3", "status": "down"},
    {"id": "l4", "node_id": "n-loop", "name": "L4", "status": "down"},
    {"id": "i1", "node_id": "n-isolated", "name": "I1", "status": "up"},
    {"id": "fa1", "node_id": "n-far-a", "name": "FA1", "status": "up"},
    {"id": "fb1", "node_id": "n-far-b", "name": "FB1", "status": "up"}
  ],
  "links": [
    {"id": "p-l1", "name": "Parallel 1", "layer": "physical", "source_port": "c1", "target_port": "a1", "direction": "both", "status": "up"},
    {"id": "p-l2", "name": "Parallel 2", "layer": "physical", "source_port": "c2", "target_port": "a2", "direction": "both", "status": "down"},
    {"id": "p-l3", "name": "Parallel 3", "layer": "physical", "source_port": "c3", "target_port": "a3", "direction": "forward", "status": "degraded"},
    {"id": "l2-link", "name": "L2 Link", "layer": "l2", "source_port": "c4", "target_port": "a4", "direction": "both", "status": "up"},
    {"id": "l3-link", "name": "L3 Link", "layer": "l3", "source_port": "c5", "target_port": "a5", "direction": "forward", "status": "up"},
    {"id": "loop-1", "name": "Loop 1", "layer": "physical", "source_port": "l1", "target_port": "l2", "direction": "both", "status": "up"},
    {"id": "loop-2", "name": "Loop 2", "layer": "physical", "source_port": "l3", "target_port": "l4", "direction": "forward", "status": "down"},
    {"id": "long-edge", "name": "Long Edge", "layer": "physical", "source_port": "fa1", "target_port": "fb1", "direction": "both", "status": "degraded"}
  ]
}"#;

const EMPTY_JSON: &str = r#"{
  "schema_version": "1.0",
  "network_id": "empty",
  "name": "Empty",
  "groups": [],
  "nodes": [],
  "ports": [],
  "links": []
}"#;

const OVERVIEW_UPDATE_JSON: &str = r#"{
  "schema_version": "1.0",
  "network_id": "overview-update",
  "name": "Overview Update",
  "groups": [],
  "nodes": [
    {"id": "a1", "name": "A1", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": -500, "y": 0}},
    {"id": "a2", "name": "A2", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": -400, "y": 0}},
    {"id": "b1", "name": "B1", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 5500, "y": 0}},
    {"id": "b2", "name": "B2", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 5600, "y": 0}}
  ],
  "ports": [
    {"id": "a1-p", "node_id": "a1", "name": "A1P", "status": "up"},
    {"id": "a2-p", "node_id": "a2", "name": "A2P", "status": "up"},
    {"id": "b1-p", "node_id": "b1", "name": "B1P", "status": "up"},
    {"id": "b2-p", "node_id": "b2", "name": "B2P", "status": "up"}
  ],
  "links": [
    {"id": "a1-b1", "name": "A1 B1", "layer": "physical", "source_port": "a1-p", "target_port": "b1-p", "direction": "both", "status": "up"}
  ]
}"#;

const NESTED_FOLD_JSON: &str = r#"{
  "schema_version": "1.0",
  "network_id": "nested-fold",
  "name": "Nested Fold",
  "groups": [
    {"id": "outer", "name": "Outer"},
    {"id": "inner", "name": "Inner", "parent_id": "outer"}
  ],
  "nodes": [
    {"id": "inner-a", "name": "Inner A", "tier": "access", "status": "up", "layers": ["physical"], "group_id": "inner", "position": {"x": -40, "y": 0}},
    {"id": "inner-b", "name": "Inner B", "tier": "access", "status": "up", "layers": ["physical"], "group_id": "inner", "position": {"x": 40, "y": 0}},
    {"id": "outer-a", "name": "Outer A", "tier": "access", "status": "up", "layers": ["physical"], "group_id": "outer", "position": {"x": 0, "y": 0}},
    {"id": "far", "name": "Far", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 20000, "y": 0}}
  ],
  "ports": [],
  "links": []
}"#;

const LARGE_COORD_JSON: &str = r#"{
  "schema_version": "1.0",
  "network_id": "large-coordinate",
  "name": "Large Coordinate",
  "groups": [],
  "nodes": [
    {"id": "n-loop", "name": "Large Loop", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 0, "y": 0}}
  ],
  "ports": [
    {"id": "loop-p1", "node_id": "n-loop", "name": "P1", "status": "up"},
    {"id": "loop-p2", "node_id": "n-loop", "name": "P2", "status": "up"}
  ],
  "links": [
    {"id": "self-loop", "name": "Self Loop", "layer": "physical", "source_port": "loop-p1", "target_port": "loop-p2", "direction": "both", "status": "up"}
  ]
}"#;

const LONG_EDGE_JSON: &str = r#"{
  "schema_version": "1.0",
  "network_id": "long-edge",
  "name": "Long Edge",
  "groups": [],
  "nodes": [
    {"id": "n-left", "name": "Left", "tier": "access", "status": "up", "layers": ["physical", "l2", "l3"], "position": {"x": 0, "y": 0}},
    {"id": "n-right", "name": "Right", "tier": "access", "status": "up", "layers": ["physical", "l2", "l3"], "position": {"x": 1, "y": 0}}
  ],
  "ports": [
    {"id": "left-p1", "node_id": "n-left", "name": "L1", "status": "up"},
    {"id": "left-p2", "node_id": "n-left", "name": "L2", "status": "up"},
    {"id": "left-p3", "node_id": "n-left", "name": "L3", "status": "up"},
    {"id": "right-p1", "node_id": "n-right", "name": "R1", "status": "up"},
    {"id": "right-p2", "node_id": "n-right", "name": "R2", "status": "up"},
    {"id": "right-p3", "node_id": "n-right", "name": "R3", "status": "up"}
  ],
  "links": [
    {"id": "physical-long", "name": "Physical", "layer": "physical", "source_port": "left-p1", "target_port": "right-p1", "direction": "both", "status": "up"},
    {"id": "l2-long", "name": "L2", "layer": "l2", "source_port": "left-p2", "target_port": "right-p2", "direction": "both", "status": "up"},
    {"id": "l3-long", "name": "L3", "layer": "l3", "source_port": "left-p3", "target_port": "right-p3", "direction": "both", "status": "up"}
  ]
}"#;

const OVERLAY_BOUNDARY_JSON: &str = r#"{
  "schema_version": "1.0",
  "network_id": "overlay-boundary",
  "name": "Overlay Boundary",
  "groups": [],
  "nodes": [
    {"id": "n-edge-left", "name": "Edge Left", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 10, "y": 128}},
    {"id": "n-edge-right", "name": "Edge Right", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 262, "y": 128}}
  ],
  "ports": [
    {"id": "left-p", "node_id": "n-edge-left", "name": "Left", "status": "up"},
    {"id": "right-p", "node_id": "n-edge-right", "name": "Right", "status": "up"}
  ],
  "links": [
    {"id": "boundary-edge", "name": "Boundary Edge", "layer": "physical", "source_port": "left-p", "target_port": "right-p", "direction": "both", "status": "up"}
  ]
}"#;

const OVERVIEW_DASH_EDGE_JSON: &str = r#"{
  "schema_version": "1.0",
  "network_id": "overview-dash-edge",
  "name": "Overview Dash Edge",
  "groups": [
    {"id": "g-left", "name": "Left Group"},
    {"id": "g-right", "name": "Right Group"}
  ],
  "nodes": [
    {"id": "left-a", "name": "Left A", "tier": "access", "status": "up", "layers": ["l2", "l3"], "group_id": "g-left", "position": {"x": -260, "y": 0}},
    {"id": "left-b", "name": "Left B", "tier": "access", "status": "up", "layers": ["l2", "l3"], "group_id": "g-left", "position": {"x": -240, "y": 0}},
    {"id": "right-a", "name": "Right A", "tier": "access", "status": "up", "layers": ["l2", "l3"], "group_id": "g-right", "position": {"x": 240, "y": 0}},
    {"id": "right-b", "name": "Right B", "tier": "access", "status": "up", "layers": ["l2", "l3"], "group_id": "g-right", "position": {"x": 260, "y": 0}}
  ],
  "ports": [
    {"id": "left-a-p", "node_id": "left-a", "name": "Left A P", "status": "up"},
    {"id": "right-a-p", "node_id": "right-a", "name": "Right A P", "status": "up"}
  ],
  "links": [
    {"id": "overview-l2", "name": "Overview L2", "layer": "l2", "source_port": "left-a-p", "target_port": "right-a-p", "direction": "both", "status": "up"},
    {"id": "overview-l3", "name": "Overview L3", "layer": "l3", "source_port": "left-a-p", "target_port": "right-a-p", "direction": "both", "status": "up"}
  ]
}"#;

fn workspace_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn validate_json(json: &str) -> ValidatedPackage {
    let never = || false;
    validate_bytes(json.as_bytes(), &Limits::default(), &never).expect("fixture validates")
}

fn scene_from_package(package: &ValidatedPackage) -> Scene {
    let never = || false;
    let layout =
        place(&package.snapshot, &LayoutOptions::default(), &never).expect("layout succeeds");
    Scene::from_validated(package, &layout.positions, &never).expect("scene builds")
}

fn sample_scene() -> Scene {
    let never = || false;
    let package = validate_file(
        workspace_path("fixtures/sample/campus.topo.json"),
        &Limits::default(),
        &never,
    )
    .expect("sample validates");
    scene_from_package(&package)
}

fn variant_scene() -> Scene {
    scene_from_package(&validate_json(VARIANT_JSON))
}

fn large_exclusion_payload(node_count: usize) -> String {
    let nodes: Vec<_> = (0..node_count)
        .map(|index| {
            json!({
                "id": format!("n-{index:04}"),
                "name": format!("Node {index}"),
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "position": {"x": index as f64 * 2.0, "y": 0.0}
            })
        })
        .collect();
    json!({
        "schema_version": "1.0",
        "network_id": "large-drag-exclusion",
        "name": "Large Drag Exclusion",
        "groups": [],
        "nodes": nodes,
        "ports": [],
        "links": []
    })
    .to_string()
}

fn tile_coord_for_world(projection: &Projection, world: Point) -> TileCoord {
    let scale = projection.scale();
    TileCoord::new(
        (world.x * scale / TILE_SIZE as f64).floor() as i32,
        (world.y * scale / TILE_SIZE as f64).floor() as i32,
    )
}

fn rgba_at(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    let offset = (y * width + x) * 4;
    [
        rgba[offset],
        rgba[offset + 1],
        rgba[offset + 2],
        rgba[offset + 3],
    ]
}

fn crop_tile_column(
    rgba: &[u8],
    source_width: usize,
    source_height: usize,
    x_offset: usize,
) -> Vec<u8> {
    let stride = source_width * 4;
    let mut cropped = Vec::with_capacity(TILE_BYTES);
    for y in 0..source_height {
        let start = y * stride + x_offset * 4;
        cropped.extend_from_slice(&rgba[start..start + TILE_SIZE as usize * 4]);
    }
    cropped
}

fn point_to_polyline_distance(point: Point, points: &[Point]) -> f64 {
    points
        .windows(2)
        .map(|segment| {
            let start = segment[0];
            let end = segment[1];
            let dx = end.x - start.x;
            let dy = end.y - start.y;
            let length_sq = dx * dx + dy * dy;
            let fraction = if length_sq <= f64::EPSILON {
                0.0
            } else {
                (((point.x - start.x) * dx + (point.y - start.y) * dy) / length_sq).clamp(0.0, 1.0)
            };
            let projected = Point::new(start.x + dx * fraction, start.y + dy * fraction);
            (point.x - projected.x).hypot(point.y - projected.y)
        })
        .fold(f64::INFINITY, f64::min)
}

fn overlay_has_alpha_near(image: &RenderedImage, projection: &Projection, world: Point) -> bool {
    let scale = projection.scale();
    let center_x =
        (world.x * scale).round() as i64 - i64::from(image.origin_tile.x) * i64::from(TILE_SIZE);
    let center_y =
        (world.y * scale).round() as i64 - i64::from(image.origin_tile.y) * i64::from(TILE_SIZE);
    for y in (center_y - 2)..=(center_y + 2) {
        for x in (center_x - 2)..=(center_x + 2) {
            if x < 0 || y < 0 || x >= i64::from(image.width) || y >= i64::from(image.height) {
                continue;
            }
            if rgba_at(&image.rgba, image.width as usize, x as usize, y as usize)[3] != 0 {
                return true;
            }
        }
    }
    false
}

#[test]
fn sample_styles_layers_lod_and_selection_contract() {
    let scene = sample_scene();
    assert_eq!(scene.node_count(), 3);
    assert_eq!(scene.port_count(), 8);
    assert_eq!(scene.link_count(), 4);
    assert_eq!(scene.snapshot().groups.len(), 2);

    assert_eq!(node_shape_for_tier(Tier::Core), NodeShape::Hexagon);
    assert_eq!(
        node_shape_for_tier(Tier::Aggregation),
        NodeShape::RoundedSquare
    );
    assert_eq!(node_shape_for_tier(Tier::Access), NodeShape::Circle);
    assert_eq!(node_shape_for_tier(Tier::Unknown), NodeShape::Diamond);
    assert_eq!(
        link_line_style_for_layer(Layer::Physical),
        LinkLineStyle::Solid
    );
    assert_eq!(
        link_line_style_for_layer(Layer::L2),
        LinkLineStyle::LongDash
    );
    assert_eq!(link_line_style_for_layer(Layer::L3), LinkLineStyle::Dotted);

    let never = || false;
    let viewport = Viewport::new(904.0, 820.0, 1.0).expect("viewport");
    let camera =
        Camera::fit_all(scene.world_bounds(), viewport.logical_size(), 32.0).expect("fit all");
    let projection = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("projection");
    assert_eq!(projection.stats().visible_real_nodes, 3);
    assert_eq!(projection.stats().visible_real_links, 4);
    assert!(!projection.visible_tiles().is_empty());

    let region = projection.visible_tile_region().expect("tile region");
    let full = rasterize_full(&scene, &projection, region, &never).expect("full raster");
    assert!(full.alpha_all_opaque());
    assert_eq!(full.width, region.columns * TILE_SIZE);
    assert_eq!(full.height, region.rows * TILE_SIZE);
    let tile = rasterize_tile(&scene, &projection, projection.visible_tiles()[0], &never)
        .expect("tile raster");
    assert_eq!(tile.width, 256);
    assert_eq!(tile.height, 256);
    assert_eq!(tile.rgba.len(), TILE_BYTES);
    assert!(tile.alpha_all_opaque());

    let lod_cases = [
        (0.10, DetailLevel::Overview),
        (0.40, DetailLevel::Reduced),
        (1.00, DetailLevel::Detailed),
        (2.00, DetailLevel::Inspection),
    ];
    for (zoom, expected) in lod_cases {
        let camera = Camera::new(Point::new(0.0, 0.0), zoom).expect("camera");
        let projection = Projection::new(
            &scene,
            camera,
            viewport,
            ProjectionConfig::default(),
            &never,
        )
        .expect("projection");
        assert_eq!(projection.detail_level(), expected);
        let reasons = &projection.stats().simplification_reasons;
        match expected {
            DetailLevel::Overview => {
                assert!(reasons.contains(&SimplificationReason::OverviewSpatialAggregation));
                assert!(projection.stats().aggregate_grid_tier.is_some());
            }
            DetailLevel::Reduced => {
                assert!(reasons.contains(&SimplificationReason::ReducedNodeOutline));
                assert!(reasons.contains(&SimplificationReason::ReducedStraightLinks));
                assert!(reasons.contains(&SimplificationReason::ReducedParallelMerge));
            }
            DetailLevel::Detailed | DetailLevel::Inspection => assert!(reasons.is_empty()),
        }
    }

    let l3_config = ProjectionConfig {
        layers: LayerMask::from_bits(LayerMask::L3_BIT),
        ..ProjectionConfig::default()
    };
    let l3_projection =
        Projection::new(&scene, camera, viewport, l3_config, &never).expect("l3 projection");
    assert_eq!(l3_projection.stats().filtered_real_nodes, 2);
    assert_eq!(l3_projection.stats().filtered_real_links, 1);

    let all_projection = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("all projection");
    let pe_index = scene.node_index("pe-01").expect("pe-01 exists");
    let pe_position = scene.node_position(pe_index).expect("pe position");
    let coord = tile_coord_for_world(&all_projection, pe_position);
    let base_key = all_projection.tile_key(&scene, coord);
    let base_tile = rasterize_tile(&scene, &all_projection, coord, &never).expect("base tile");

    let mut selected_config = ProjectionConfig::default();
    selected_config.selected_nodes.push("pe-01".to_owned());
    selected_config.hovered_node = Some("ag-01".to_owned());
    selected_config.selected_links.push("phy-1".to_owned());
    selected_config.hovered_link = Some("vpn-100".to_owned());
    let selected_projection = Projection::new(&scene, camera, viewport, selected_config, &never)
        .expect("selected projection");
    for &visible in all_projection.visible_tiles() {
        assert_eq!(
            all_projection.tile_key(&scene, visible),
            selected_projection.tile_key(&scene, visible),
            "selection and hover must not change static tile keys"
        );
    }
    assert_eq!(base_key, selected_projection.tile_key(&scene, coord));
    let selected_tile =
        rasterize_tile(&scene, &selected_projection, coord, &never).expect("selected tile");
    assert_eq!(base_tile.rgba, selected_tile.rgba);
    assert!(base_tile.alpha_all_opaque());
    assert!(selected_tile.alpha_all_opaque());

    let region = all_projection
        .visible_tile_region()
        .expect("visible tile region");
    let base_overlay =
        rasterize_overlay(&scene, &all_projection, region, &never).expect("base overlay");
    assert!(base_overlay
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .all(|pixel| pixel[3] == 0));
    let selected_overlay =
        rasterize_overlay(&scene, &selected_projection, region, &never).expect("selected overlay");
    assert!(selected_overlay
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel[3] != 0));
    assert!(!selected_overlay.alpha_all_opaque());

    let mut cache = TileCache::new();
    assert_eq!(
        cache
            .get_or_rasterize(&scene, &all_projection, coord, &never)
            .expect("base cache fill")
            .status,
        CacheStatus::Miss
    );
    assert_eq!(
        cache
            .get_or_rasterize(&scene, &selected_projection, coord, &never)
            .expect("selected cache reuse")
            .status,
        CacheStatus::Hit
    );
}

#[test]
fn overlay_guard_preserves_edge_nodes_and_cross_tile_links() {
    let never = || false;
    let package = validate_json(OVERLAY_BOUNDARY_JSON);
    let positions = [Point::new(10.0, 128.0), Point::new(262.0, 128.0)];
    let scene = Scene::from_validated(&package, &positions, &never).expect("overlay scene");
    let viewport = Viewport::new(512.0, 256.0, 1.0).expect("viewport");
    let camera = Camera::new(Point::new(256.0, 128.0), 1.0).expect("camera");
    let projection = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("projection");
    let region = projection
        .visible_tile_region()
        .expect("visible tile region");
    assert_eq!(region.columns, 2);
    assert_eq!(region.rows, 1);

    let unselected =
        rasterize_overlay(&scene, &projection, region, &never).expect("unselected overlay");
    assert!(unselected
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .all(|pixel| pixel[3] == 0));

    let mut link_config = ProjectionConfig::default();
    link_config.selected_links.push("boundary-edge".to_owned());
    let link_projection =
        Projection::new(&scene, camera, viewport, link_config, &never).expect("link projection");
    let full =
        rasterize_overlay(&scene, &link_projection, region, &never).expect("full link overlay");
    assert_eq!((full.width, full.height), (512, 256));
    let alpha_at = |x: usize, y: usize| rgba_at(&full.rgba, 512, x, y)[3];
    assert!(
        (250..256).any(|x| (126..=130).any(|y| alpha_at(x, y) != 0)),
        "cross-tile link must be visible immediately left of the tile seam"
    );
    assert!(
        (256..262).any(|x| (126..=130).any(|y| alpha_at(x, y) != 0)),
        "cross-tile link must be visible immediately right of the tile seam"
    );

    let left_tile = rasterize_overlay(
        &scene,
        &link_projection,
        TileRegion::single(TileCoord::new(0, 0)),
        &never,
    )
    .expect("left link overlay");
    let right_tile = rasterize_overlay(
        &scene,
        &link_projection,
        TileRegion::single(TileCoord::new(1, 0)),
        &never,
    )
    .expect("right link overlay");
    assert_eq!(
        crop_tile_column(&full.rgba, 512, 256, 0),
        left_tile.rgba,
        "full overlay left tile must match an independent tile render"
    );
    assert_eq!(
        crop_tile_column(&full.rgba, 512, 256, 256),
        right_tile.rgba,
        "full overlay right tile must match an independent tile render"
    );

    let mut node_config = ProjectionConfig::default();
    node_config.selected_nodes.push("n-edge-left".to_owned());
    let node_projection =
        Projection::new(&scene, camera, viewport, node_config, &never).expect("node projection");
    let node_tile = rasterize_overlay(
        &scene,
        &node_projection,
        TileRegion::single(TileCoord::new(0, 0)),
        &never,
    )
    .expect("edge node overlay");
    let mut edge_alpha = 0usize;
    let mut outside_alpha = 0usize;
    for y in 0..node_tile.height as usize {
        for x in 0..node_tile.width as usize {
            if rgba_at(&node_tile.rgba, node_tile.width as usize, x, y)[3] != 0 {
                if x < 42 {
                    edge_alpha += 1;
                } else {
                    outside_alpha += 1;
                }
            }
        }
    }
    assert!(
        edge_alpha > 0,
        "selected node at x=10 must draw inside the former 42-pixel clipped margin"
    );
    assert_eq!(
        outside_alpha, 0,
        "selected edge node must not leak beyond its local outline"
    );
}

#[test]
fn lod_thresholds_are_exact() {
    let epsilon = 1e-12;
    let cases = [
        (0.25 - epsilon, DetailLevel::Overview),
        (0.25, DetailLevel::Reduced),
        (0.25 + epsilon, DetailLevel::Reduced),
        (0.65 - epsilon, DetailLevel::Reduced),
        (0.65, DetailLevel::Detailed),
        (0.65 + epsilon, DetailLevel::Detailed),
        (1.5 - epsilon, DetailLevel::Detailed),
        (1.5, DetailLevel::Inspection),
        (1.5 + epsilon, DetailLevel::Inspection),
    ];
    for (zoom, expected) in cases {
        assert_eq!(DetailLevel::from_zoom(zoom), expected, "zoom {zoom}");
    }

    let scene = variant_scene();
    let never = || false;
    let viewport = Viewport::new(900.0, 600.0, 1.0).expect("viewport");
    for (zoom, expected) in [
        (0.25, DetailLevel::Reduced),
        (0.65, DetailLevel::Detailed),
        (1.5, DetailLevel::Inspection),
    ] {
        let projection = Projection::new(
            &scene,
            Camera::new(Point::new(0.0, 0.0), zoom).expect("camera"),
            viewport,
            ProjectionConfig::default(),
            &never,
        )
        .expect("projection at exact threshold");
        assert_eq!(projection.detail_level(), expected, "zoom {zoom}");
    }
}

#[test]
fn empty_graph_and_cancellation_contract() {
    let never = || false;
    let package = validate_json(EMPTY_JSON);
    let scene = scene_from_package(&package);
    assert_eq!(scene.node_count(), 0);
    assert_eq!(scene.link_count(), 0);
    assert!(scene.world_bounds().is_empty());

    let viewport = Viewport::new(600.0, 400.0, 1.0).expect("viewport");
    let camera =
        Camera::fit_all(scene.world_bounds(), viewport.logical_size(), 32.0).expect("empty fit");
    let projection = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("empty projection");
    assert_eq!(projection.stats().visible_real_nodes, 0);
    assert_eq!(projection.stats().visible_real_links, 0);
    assert_eq!(projection.stats().visible_representations, 0);
    let coord = projection.visible_tiles()[0];
    let tile = rasterize_tile(&scene, &projection, coord, &never).expect("empty tile");
    assert!(tile.alpha_all_opaque());
    assert_eq!(&tile.rgba[..4], &[244, 246, 248, 255]);
    assert!(pick_at_default(
        &scene,
        &projection,
        topo_render::LogicalPoint::new(10.0, 10.0)
    )
    .is_none());
    let labels = layout_labels(&scene, &projection, None, LABEL_BUDGET_80);
    assert!(labels.labels.is_empty());

    let calls = AtomicUsize::new(0);
    let cancel_in_scene = || calls.fetch_add(1, Ordering::Relaxed) >= 3;
    let variant = validate_json(VARIANT_JSON);
    let positions: Vec<Point> = variant
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.unwrap_or_else(|| Point::new(0.0, 0.0)))
        .collect();
    let cancelled_scene = Scene::from_validated(&variant, &positions, &cancel_in_scene);
    assert_eq!(cancelled_scene.unwrap_err(), RenderError::Cancelled);
    assert!(calls.load(Ordering::Relaxed) >= 3);

    let always_cancel = || true;
    let projection_cancel = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &always_cancel,
    );
    assert_eq!(projection_cancel.unwrap_err(), RenderError::Cancelled);
    assert_eq!(
        rasterize_tile(&scene, &projection, coord, &always_cancel).unwrap_err(),
        RenderError::Cancelled
    );
    let region = projection.visible_tile_region().expect("region");
    assert_eq!(
        rasterize_full(&scene, &projection, region, &always_cancel).unwrap_err(),
        RenderError::Cancelled
    );
    assert_eq!(
        rasterize_overlay(&scene, &projection, region, &always_cancel).unwrap_err(),
        RenderError::Cancelled
    );
    assert_eq!(
        projection
            .tile_key_with_cancel(&scene, coord, &always_cancel)
            .unwrap_err(),
        RenderError::Cancelled
    );
    assert_eq!(
        pick_at_with_cancel(
            &scene,
            &projection,
            topo_render::LogicalPoint::new(10.0, 10.0),
            5.0,
            &always_cancel,
        )
        .unwrap_err(),
        RenderError::Cancelled
    );
    assert_eq!(
        pick_candidates_with_cancel(
            &scene,
            &projection,
            topo_render::LogicalPoint::new(10.0, 10.0),
            5.0,
            &always_cancel,
        )
        .unwrap_err(),
        RenderError::Cancelled
    );
    assert_eq!(
        layout_labels_with_cancel(&scene, &projection, None, LABEL_BUDGET_80, &always_cancel)
            .unwrap_err(),
        RenderError::Cancelled
    );

    let variant_scene = variant_scene();
    let variant_projection = Projection::new(
        &variant_scene,
        Camera::new(Point::new(0.0, 0.0), 1.0).expect("camera"),
        Viewport::new(900.0, 600.0, 1.0).expect("viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("variant projection");
    let overview_projection = Projection::new(
        &variant_scene,
        Camera::new(Point::new(0.0, 0.0), 0.05).expect("overview camera"),
        Viewport::new(900.0, 600.0, 1.0).expect("overview viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("overview projection");
    assert_eq!(
        overview_projection
            .tile_key_with_cancel(&variant_scene, TileCoord::new(0, 0), &always_cancel)
            .unwrap_err(),
        RenderError::Cancelled
    );
    assert_eq!(
        pick_candidates_with_cancel(
            &variant_scene,
            &overview_projection,
            topo_render::LogicalPoint::new(450.0, 300.0),
            5.0,
            &always_cancel,
        )
        .unwrap_err(),
        RenderError::Cancelled
    );
    assert_eq!(
        layout_labels_with_cancel(
            &variant_scene,
            &overview_projection,
            None,
            LABEL_BUDGET_80,
            &always_cancel,
        )
        .unwrap_err(),
        RenderError::Cancelled
    );
    let mid_cancel_calls = AtomicUsize::new(0);
    let mid_cancel = || mid_cancel_calls.fetch_add(1, Ordering::Relaxed) >= 4;
    let cancelled_tile = rasterize_tile_with_stats(
        &variant_scene,
        &variant_projection,
        TileCoord::new(0, 0),
        &mid_cancel,
    );
    assert_eq!(cancelled_tile.unwrap_err(), RenderError::Cancelled);
    assert!(mid_cancel_calls.load(Ordering::Relaxed) >= 4);

    let mut cache = TileCache::with_limit_bytes(4 * TILE_BYTES);
    let cache_cancel = cache
        .get_or_rasterize(&scene, &projection, coord, &always_cancel)
        .unwrap_err();
    assert_eq!(cache_cancel, RenderError::Cancelled);
    assert_eq!(cache.bytes(), 0);
    assert_eq!(cache.len(), 0);
    assert_eq!(cache.stats().rasterizations, 0);
}

#[test]
fn parallel_self_loop_and_pick_geometry_contract() {
    let scene = variant_scene();
    let never = || false;
    let detailed = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, -20.0), 1.0).expect("camera"),
        Viewport::new(900.0, 600.0, 1.0).expect("viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("detailed projection");
    assert_eq!(detailed.detail_level(), DetailLevel::Detailed);

    for id in ["p-l1", "p-l2", "p-l3", "l2-link", "l3-link"] {
        let geometry = scene.link_geometry_by_id(id).expect("geometry");
        assert_eq!(geometry.slot_count, 5);
        assert!(!geometry.points.is_empty());
    }
    let parallel_midpoints: BTreeSet<(u64, u64)> = ["p-l1", "p-l2", "p-l3"]
        .into_iter()
        .map(|id| {
            let geometry = scene.link_geometry_by_id(id).expect("geometry");
            let midpoint = geometry.points[geometry.points.len() / 2];
            (midpoint.x.to_bits(), midpoint.y.to_bits())
        })
        .collect();
    assert_eq!(parallel_midpoints.len(), 3);

    for id in ["p-l1", "p-l2", "p-l3"] {
        let geometry = scene.link_geometry_by_id(id).expect("geometry");
        // Use a quarter point so the straight middle parallel edge does not
        // overlap the long horizontal edge at the exact same world point.
        let sample = geometry.points[geometry.points.len() / 4];
        let pointer = detailed.world_to_logical(sample);
        let hit = pick_at(&scene, &detailed, pointer, 5.0).expect("parallel hit");
        match hit {
            PickHit::Link(link) => {
                assert_eq!(link.link_id, id);
                assert_eq!(link.member_link_ids, vec![id.to_owned()]);
            }
            other => panic!("expected link hit, got {other:?}"),
        }
    }

    for id in ["loop-1", "loop-2"] {
        let geometry = scene.link_geometry_by_id(id).expect("self loop geometry");
        assert!(geometry.self_loop);
        let node_position = scene
            .node_position(geometry.source_node)
            .expect("node position");
        let farthest = geometry
            .points
            .iter()
            .copied()
            .max_by(|left, right| {
                let left_distance = (left.x - node_position.x).hypot(left.y - node_position.y);
                let right_distance = (right.x - node_position.x).hypot(right.y - node_position.y);
                left_distance.total_cmp(&right_distance)
            })
            .expect("loop point");
        let pointer = detailed.world_to_logical(farthest);
        match pick_at(&scene, &detailed, pointer, 5.0).expect("loop hit") {
            PickHit::Link(link) => assert_eq!(link.link_id, id),
            other => panic!("expected self-loop link hit, got {other:?}"),
        }
    }

    let reduced = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 0.0), 0.4).expect("camera"),
        Viewport::new(900.0, 600.0, 1.0).expect("viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("reduced projection");
    // Avoid the exact crossing with the long horizontal edge so the reduced
    // merged group is the unambiguous target.
    let merged_pointer = reduced.world_to_logical(Point::new(-60.0, -20.0));
    let reduced_hits = topo_render::pick_candidates(&scene, &reduced, merged_pointer, 5.0);
    let merged = reduced_hits
        .iter()
        .find_map(|hit| match hit {
            PickHit::Link(link)
                if link.member_link_ids.contains(&"p-l1".to_owned())
                    && link.member_link_ids.contains(&"p-l2".to_owned()) =>
            {
                Some(link)
            }
            _ => None,
        })
        .expect("merged parallel group remains pickable among overlapping layers");
    assert_eq!(merged.status_counts.total(), 2);

    let core = scene.node_index("n-core").expect("core");
    let core_position = scene.node_position(core).expect("core position");
    let core_pointer = detailed.world_to_logical(core_position);
    let hits = topo_render::pick_candidates(&scene, &detailed, core_pointer, 5.0);
    assert!(matches!(hits.first(), Some(PickHit::Node(_))));
    assert!(hits
        .iter()
        .all(|hit| { !matches!(hit, PickHit::Link(_)) || hit.priority() >= hits[0].priority() }));

    let long_pointer_hit = detailed.world_to_logical(Point::new(-300.0, 5.6));
    match pick_at(&scene, &detailed, long_pointer_hit, 5.0).expect("long edge hit") {
        PickHit::Link(link) => assert_eq!(link.link_id, "long-edge"),
        other => panic!("expected long edge hit, got {other:?}"),
    }
    let long_pointer_miss = detailed.world_to_logical(Point::new(-300.0, 6.2));
    assert!(pick_at(&scene, &detailed, long_pointer_miss, 5.0).is_none());

    let isolated_projection = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, -40.0), 1.0).expect("camera"),
        Viewport::new(900.0, 600.0, 1.0).expect("viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("isolated projection");
    let inside_tolerance = isolated_projection.world_to_logical(Point::new(0.0, -220.8));
    match pick_at(&scene, &isolated_projection, inside_tolerance, 5.0).expect("node hit") {
        PickHit::Node(node) => assert_eq!(node.node_id, "n-isolated"),
        other => panic!("expected node hit, got {other:?}"),
    }
    let outside_tolerance = isolated_projection.world_to_logical(Point::new(0.0, -222.0));
    assert!(pick_at(&scene, &isolated_projection, outside_tolerance, 5.0).is_none());

    let isolated = scene.node_index("n-isolated").expect("isolated");
    let old_world = scene.node_position(isolated).expect("old position");
    let old_pointer = isolated_projection.world_to_logical(old_world);
    assert!(matches!(
        pick_at_default(&scene, &isolated_projection, old_pointer),
        Some(PickHit::Node(_))
    ));
    let mut moved_scene = scene.clone();
    let old_node_tile = tile_coord_for_world(&isolated_projection, old_world);
    let far_tile = TileCoord::new(1, -1);
    let old_node_key = isolated_projection.tile_key(&moved_scene, old_node_tile);
    let old_far_key = isolated_projection.tile_key(&moved_scene, far_tile);
    let report = moved_scene
        .update_positions(&[(isolated, Point::new(60.0, -200.0))])
        .expect("position update");
    assert!(report.changed);
    assert_eq!(report.moved_nodes, 1);
    assert_eq!(report.moved_links, 0);
    assert!(!report.dirty_world_bounds.is_empty());
    assert_ne!(
        old_node_key,
        isolated_projection.tile_key(&moved_scene, old_node_tile)
    );
    assert_eq!(
        old_far_key,
        isolated_projection.tile_key(&moved_scene, far_tile)
    );
    assert!(pick_at_default(&moved_scene, &isolated_projection, old_pointer).is_none());
    let new_pointer = isolated_projection.world_to_logical(Point::new(60.0, -200.0));
    match pick_at_default(&moved_scene, &isolated_projection, new_pointer)
        .expect("new position hit")
    {
        PickHit::Node(node) => assert_eq!(node.node_id, "n-isolated"),
        other => panic!("expected moved node, got {other:?}"),
    }

    let core_position = moved_scene.node_position(core).expect("core position");
    let agg = moved_scene.node_index("n-agg").expect("agg");
    let agg_position = moved_scene.node_position(agg).expect("agg position");
    let batch = moved_scene
        .update_positions(&[
            (
                core,
                Point::new(core_position.x + 10.0, core_position.y + 5.0),
            ),
            (agg, Point::new(agg_position.x + 10.0, agg_position.y + 5.0)),
        ])
        .expect("batch update");
    assert_eq!(batch.moved_nodes, 2);
    assert_eq!(batch.moved_links, 5);
    assert!(batch.dirty_world_bounds.len() >= 7);
}

#[test]
fn drag_excluded_nodes_and_incident_links_are_omitted() {
    let scene = variant_scene();
    let never = || false;
    let viewport = Viewport::new(900.0, 600.0, 1.0).expect("viewport");
    let camera = Camera::new(Point::new(0.0, -20.0), 1.0).expect("camera");
    let base_projection = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("base projection");

    let mut excluded_config = ProjectionConfig::default();
    excluded_config
        .drag_excluded_nodes
        .push("n-core".to_owned());
    let excluded_projection = Projection::new(&scene, camera, viewport, excluded_config, &never)
        .expect("drag-excluded projection");
    assert_eq!(excluded_projection.stats().drag_excluded_nodes, 1);
    assert_eq!(
        base_projection.stats().visible_draw_links,
        excluded_projection.stats().visible_draw_links + 5
    );

    let region = base_projection
        .visible_tile_region()
        .expect("visible tile region");
    let base_full =
        rasterize_full_with_stats(&scene, &base_projection, region, &never).expect("base full");
    let excluded_full = rasterize_full_with_stats(&scene, &excluded_projection, region, &never)
        .expect("excluded full");
    assert_ne!(base_full.image.rgba, excluded_full.image.rgba);
    assert_eq!(excluded_full.stats.tiles, 1);
    assert_eq!(
        excluded_full.stats.drawn_nodes,
        base_full.stats.drawn_nodes - 1
    );
    assert_eq!(
        excluded_full.stats.drawn_links,
        base_full.stats.drawn_links - 5
    );

    let core = scene.node_index("n-core").expect("core");
    let core_position = scene.node_position(core).expect("core position");
    let core_pointer = base_projection.world_to_logical(core_position);
    assert!(matches!(
        pick_at_default(&scene, &base_projection, core_pointer),
        Some(PickHit::Node(node)) if node.node_id == "n-core"
    ));
    assert!(pick_at_default(&scene, &excluded_projection, core_pointer).is_none());

    let parallel = scene
        .link_geometry_by_id("p-l1")
        .expect("parallel geometry");
    let parallel_pointer =
        base_projection.world_to_logical(parallel.points[parallel.points.len() / 4]);
    assert!(matches!(
        pick_at(&scene, &base_projection, parallel_pointer, 5.0),
        Some(PickHit::Link(link)) if link.link_id == "p-l1"
    ));
    assert!(pick_at(&scene, &excluded_projection, parallel_pointer, 5.0).is_none());

    let loop_node = scene.node_index("n-loop").expect("loop node");
    let loop_pointer = excluded_projection
        .world_to_logical(scene.node_position(loop_node).expect("loop position"));
    assert!(matches!(
        pick_at_default(&scene, &excluded_projection, loop_pointer),
        Some(PickHit::Node(node)) if node.node_id == "n-loop"
    ));
}

#[test]
fn projection_cancels_while_resolving_large_drag_exclusion_set() {
    const NODE_COUNT: usize = 320;

    let package = validate_json(&large_exclusion_payload(NODE_COUNT));
    let never = || false;
    let positions = vec![Point::new(0.0, 0.0); NODE_COUNT];
    let scene = Scene::from_validated(&package, &positions, &never).expect("scene");
    let config = ProjectionConfig {
        drag_excluded_nodes: package
            .snapshot
            .nodes
            .iter()
            .map(|node| node.id.clone())
            .collect(),
        ..ProjectionConfig::default()
    };

    let calls = AtomicUsize::new(0);
    let cancel_after_node_scan = || calls.fetch_add(1, Ordering::Relaxed) >= 6;
    let result = Projection::new(
        &scene,
        Camera::new(Point::new(1_000_000.0, 1_000_000.0), 1.0).expect("camera"),
        Viewport::new(900.0, 600.0, 1.0).expect("viewport"),
        config,
        &cancel_after_node_scan,
    );

    assert_eq!(result.unwrap_err(), RenderError::Cancelled);
    assert!(calls.load(Ordering::Relaxed) >= 7);
}

#[test]
fn overview_tile_key_cancels_during_exclusion_scan_and_hashing() {
    const NODE_COUNT: usize = 320;

    let package = validate_json(&large_exclusion_payload(NODE_COUNT));
    let never = || false;
    let positions: Vec<_> = (0..NODE_COUNT)
        .map(|index| Point::new(100.0 + index as f64 * 2.0, 100.0))
        .collect();
    let scene = Scene::from_validated(&package, &positions, &never).expect("scene");
    let config = ProjectionConfig {
        drag_excluded_nodes: package
            .snapshot
            .nodes
            .iter()
            .map(|node| node.id.clone())
            .collect(),
        ..ProjectionConfig::default()
    };
    let camera = Camera::new(Point::new(0.0, 0.0), 0.05).expect("overview camera");
    let viewport = Viewport::new(1200.0, 600.0, 1.0).expect("viewport");
    let projection =
        Projection::new(&scene, camera, viewport, config, &never).expect("overview projection");
    let coord = TileCoord::new(0, 0);

    let scan_calls = AtomicUsize::new(0);
    let cancel_during_scan = || scan_calls.fetch_add(1, Ordering::Relaxed) >= 4;
    assert_eq!(
        projection
            .tile_key_with_cancel(&scene, coord, &cancel_during_scan)
            .unwrap_err(),
        RenderError::Cancelled
    );
    assert!(scan_calls.load(Ordering::Relaxed) >= 5);

    let hash_calls = AtomicUsize::new(0);
    let cancel_during_hash = || hash_calls.fetch_add(1, Ordering::Relaxed) >= 7;
    assert_eq!(
        projection
            .tile_key_with_cancel(&scene, coord, &cancel_during_hash)
            .unwrap_err(),
        RenderError::Cancelled
    );
    assert!(hash_calls.load(Ordering::Relaxed) >= 8);
}

#[test]
fn nested_fold_uses_outermost_group_and_preserves_far_tile_locality() {
    let package = validate_json(NESTED_FOLD_JSON);
    let never = || false;
    let positions: Vec<_> = package
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.expect("explicit position"))
        .collect();
    let scene = Scene::from_validated(&package, &positions, &never).expect("scene");
    let viewport = Viewport::new(1200.0, 600.0, 1.0).expect("viewport");
    let camera = Camera::new(Point::new(0.0, 0.0), 0.05).expect("overview camera");
    let mut config = ProjectionConfig {
        folded_groups: vec!["outer".to_owned(), "inner".to_owned()],
        ..ProjectionConfig::default()
    };
    let projection = Projection::new(&scene, camera, viewport, config.clone(), &never)
        .expect("overview projection");

    let view = projection
        .aggregate_view(&scene, &never)
        .expect("aggregate view")
        .expect("overview aggregate view");
    let folded: Vec<_> = view
        .representations
        .iter()
        .filter(|representation| representation.folded_group_id().is_some())
        .collect();
    assert_eq!(folded.len(), 1);
    assert_eq!(folded[0].folded_group_id(), Some("outer"));
    assert_eq!(folded[0].count(), 3);
    let mut member_ids = folded[0].member_ids.clone();
    member_ids.sort();
    assert_eq!(member_ids, ["inner-a", "inner-b", "outer-a"]);
    assert!(view.representation_by_key("agg:fold:inner").is_none());

    let folded_tile = tile_coord_for_world(&projection, folded[0].center_world);
    let far = scene.node_index("far").expect("far node");
    let far_tile = tile_coord_for_world(&projection, scene.node_position(far).expect("far"));
    assert_ne!(folded_tile, far_tile);
    assert_ne!(
        projection.tile_key(&scene, folded_tile).folded_groups_hash,
        0
    );
    assert_eq!(projection.tile_key(&scene, far_tile).folded_groups_hash, 0);

    config.drag_excluded_nodes.push("inner-a".to_owned());
    let excluded_projection =
        Projection::new(&scene, camera, viewport, config, &never).expect("excluded projection");
    let excluded_view = excluded_projection
        .aggregate_view(&scene, &never)
        .expect("excluded aggregate view")
        .expect("excluded overview view");
    let outer = excluded_view
        .representations
        .iter()
        .find(|representation| representation.folded_group_id() == Some("outer"))
        .expect("outer folded representation");
    assert_eq!(outer.count(), 2);
    let excluded_key = excluded_projection.tile_key(&scene, folded_tile);
    assert_ne!(excluded_key.folded_groups_hash, 0);
    assert_ne!(excluded_key.drag_exclusion_hash, 0);
}

#[test]
fn large_world_coordinates_render_and_pick_at_high_zoom() {
    let never = || false;
    let package = validate_json(LARGE_COORD_JSON);
    let base = 1_000_000_000.0;
    let scene = Scene::from_validated(&package, &[Point::new(base, base)], &never)
        .expect("large-coordinate scene");
    let viewport = Viewport::new(700.0, 600.0, 2.0).expect("viewport");
    let projection = Projection::new(
        &scene,
        Camera::new(Point::new(base, base), 4.0).expect("high-zoom camera"),
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("high-zoom projection");
    let scale = projection.scale();
    let node_radius_px = 16.0 * scale;
    assert_eq!(
        (base * scale) as f32,
        (base * scale + node_radius_px) as f32,
        "the fixture must be beyond absolute f32 coordinate precision"
    );

    let region = projection
        .visible_tile_region()
        .expect("visible tile region");
    let full = rasterize_full(&scene, &projection, region, &never).expect("large full raster");
    let width = full.width as usize;
    let height = full.height as usize;
    let origin_x = region.min.x as f64 * TILE_SIZE as f64;
    let origin_y = region.min.y as f64 * TILE_SIZE as f64;
    let to_full_pixel = |world: Point| {
        (
            (world.x * scale - origin_x).round() as isize,
            (world.y * scale - origin_y).round() as isize,
        )
    };
    let pixel_is_ink = |x: isize, y: isize| {
        if x < 0 || y < 0 || x >= width as isize || y >= height as isize {
            return false;
        }
        let offset = (y as usize * width + x as usize) * 4;
        full.rgba[offset..offset + 4] != [244, 246, 248, 255]
    };
    let has_ink_near =
        |x: isize, y: isize| (-2..=2).any(|dy| (-2..=2).any(|dx| pixel_is_ink(x + dx, y + dy)));

    let node_position = Point::new(base, base);
    let (node_x, node_y) = to_full_pixel(node_position);
    assert!(pixel_is_ink(node_x, node_y));
    assert!(matches!(
        pick_at_default(
            &scene,
            &projection,
            projection.world_to_logical(node_position)
        ),
        Some(PickHit::Node(node)) if node.node_id == "n-loop"
    ));

    let geometry = scene
        .link_geometry_by_id("self-loop")
        .expect("self-loop geometry");
    let farthest = geometry
        .points
        .iter()
        .copied()
        .max_by(|left, right| {
            let left_distance = (left.x - base).hypot(left.y - base);
            let right_distance = (right.x - base).hypot(right.y - base);
            left_distance.total_cmp(&right_distance)
        })
        .expect("self-loop points");
    let (loop_x, loop_y) = to_full_pixel(farthest);
    assert!(has_ink_near(loop_x, loop_y));
    assert!(matches!(
        pick_at(
            &scene,
            &projection,
            projection.world_to_logical(farthest),
            5.0
        ),
        Some(PickHit::Link(link)) if link.link_id == "self-loop"
    ));
}

#[test]
fn long_edges_clip_before_chunking_and_propagate_cancellation() {
    let never = || false;
    let package = validate_json(LONG_EDGE_JSON);
    let viewport = Viewport::new(600.0, 400.0, 1.0).expect("viewport");
    let camera = Camera::new(Point::new(0.0, 100.0), 1.0).expect("camera");
    let visible_coord = TileCoord::new(1, 0);

    for magnitude in [1.0e12, 1.0e18] {
        let positions = [Point::new(-magnitude, 100.0), Point::new(magnitude, 100.0)];
        let scene = Scene::from_validated(&package, &positions, &never).expect("long-edge scene");
        for (name, bits) in [
            ("physical", LayerMask::PHYSICAL_BIT),
            ("l2", LayerMask::L2_BIT),
            ("l3", LayerMask::L3_BIT),
        ] {
            let config = ProjectionConfig {
                layers: LayerMask::from_bits(bits),
                ..ProjectionConfig::default()
            };
            let projection = Projection::new(&scene, camera, viewport, config, &never)
                .expect("layer projection");
            assert!(
                projection.visible_tiles().contains(&visible_coord),
                "{name} test tile must be visible"
            );

            let polls = AtomicUsize::new(0);
            let bounded = || polls.fetch_add(1, Ordering::Relaxed) >= 4_096;
            let tile = rasterize_tile(&scene, &projection, visible_coord, &bounded)
                .expect("clipped long edge rasterizes");
            assert!(tile.alpha_all_opaque());
            assert!(
                tile.rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| *pixel != [244, 246, 248, 255]),
                "{name} edge at +/-{magnitude:e} must draw visible ink"
            );
            assert!(
                polls.load(Ordering::Relaxed) < 4_096,
                "{name} long edge walked too many iterations before reaching cancellation"
            );

            let cancel_polls = AtomicUsize::new(0);
            let cancel = || cancel_polls.fetch_add(1, Ordering::Relaxed) >= 12;
            assert_eq!(
                rasterize_tile(&scene, &projection, visible_coord, &cancel).unwrap_err(),
                RenderError::Cancelled,
                "{name} long edge must propagate cancellation"
            );
            assert!(cancel_polls.load(Ordering::Relaxed) >= 12);
        }
    }
}

#[test]
fn extreme_long_edges_match_full_and_stitched_tiles_with_full_coverage() {
    let never = || false;
    let package = validate_json(LONG_EDGE_JSON);
    let positions = [Point::new(-1.0e18, 100.0), Point::new(1.0e18, 100.0)];
    let scene = Scene::from_validated(&package, &positions, &never).expect("long-edge scene");
    let viewport = Viewport::new(1024.0, 256.0, 1.0).expect("viewport");
    let camera = Camera::new(Point::new(512.0, 100.0), 1.0).expect("camera");
    let region = TileRegion {
        min: TileCoord::new(0, 0),
        columns: 4,
        rows: 1,
    };

    for (name, bits) in [
        ("physical", LayerMask::PHYSICAL_BIT),
        ("l2", LayerMask::L2_BIT),
        ("l3", LayerMask::L3_BIT),
    ] {
        let config = ProjectionConfig {
            layers: LayerMask::from_bits(bits),
            ..ProjectionConfig::default()
        };
        let projection =
            Projection::new(&scene, camera, viewport, config, &never).expect("layer projection");
        let full = rasterize_full(&scene, &projection, region, &never).expect("full raster");
        assert_eq!((full.width, full.height), (1024, 256));

        let width = full.width as usize;
        let mut stitched = vec![0u8; full.rgba.len()];
        for tile_x in 0..4 {
            let coord = TileCoord::new(tile_x, 0);
            let tile = rasterize_tile(&scene, &projection, coord, &never).expect("tile raster");
            for row in 0..TILE_SIZE as usize {
                let source_start = row * TILE_SIZE as usize * 4;
                let destination_start = row * width * 4 + tile_x as usize * TILE_SIZE as usize * 4;
                stitched[destination_start..destination_start + TILE_SIZE as usize * 4]
                    .copy_from_slice(
                        &tile.rgba[source_start..source_start + TILE_SIZE as usize * 4],
                    );
            }
        }

        let mismatch = full
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(stitched.as_chunks::<4>().0.iter())
            .enumerate()
            .find(|(_, (full_pixel, stitched_pixel))| full_pixel != stitched_pixel);
        if let Some((index, (full_pixel, stitched_pixel))) = mismatch {
            panic!(
                "{name} full raster differs from stitched tiles at ({}, {}): {full_pixel:?} versus {stitched_pixel:?}",
                index % width,
                index / width
            );
        }

        let background = [244, 246, 248, 255];
        let column_has_ink = |x: usize| {
            (0..full.height as usize).any(|y| {
                let offset = (y * width + x) * 4;
                full.rgba[offset..offset + 4] != background
            })
        };
        let ink_columns = (0..width).filter(|&x| column_has_ink(x)).count();
        if name == "physical" {
            assert_eq!(
                ink_columns, width,
                "physical edge must cover every column across all four tiles"
            );
        } else {
            assert!(
                ink_columns > width / 4,
                "{name} edge must retain substantial dashing across all four tiles"
            );
            assert!(
                ink_columns < width,
                "{name} edge must retain gaps between dashes"
            );
        }
        for tile_x in 0..4usize {
            let start = tile_x * TILE_SIZE as usize;
            let end = start + TILE_SIZE as usize;
            assert!(
                (start..end).any(column_has_ink),
                "{name} edge must contain ink in tile column {tile_x}"
            );
        }
    }
}

#[test]
fn extreme_tile_coordinates_and_invalid_inputs_are_safe() {
    let never = || false;
    let scene = variant_scene();
    let viewport = Viewport::new(256.0, 256.0, 1.0).expect("viewport");
    let projection = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 0.0), 1.0).expect("camera"),
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("projection");

    for coord in [
        TileCoord::new(i32::MIN, i32::MIN),
        TileCoord::new(i32::MAX, i32::MAX),
    ] {
        let key = projection
            .tile_key_with_cancel(&scene, coord, &never)
            .expect("extreme coordinate tile key");
        assert_eq!(key.coord, coord);
        let bounds = projection.tile_content_bounds_world(coord);
        assert!(bounds.min_x.is_finite() && bounds.max_x.is_finite());
        assert!(bounds.min_y.is_finite() && bounds.max_y.is_finite());
        assert!((bounds.width() - 256.0).abs() < 1e-9);
        assert!((bounds.height() - 256.0).abs() < 1e-9);
        let screen = projection.tile_screen_bounds_logical(coord);
        assert!(screen.x.is_finite() && screen.y.is_finite());
        assert!(screen.width.is_finite() && screen.height.is_finite());

        let region = TileRegion::single(coord);
        let tile = rasterize_tile(&scene, &projection, coord, &never)
            .expect("extreme coordinate tile rasterizes");
        assert!(tile.alpha_all_opaque());
        let full = rasterize_full(&scene, &projection, region, &never)
            .expect("extreme coordinate full rasterizes");
        assert_eq!(full.rgba, tile.rgba);
        let overlay = rasterize_overlay(&scene, &projection, region, &never)
            .expect("extreme coordinate overlay rasterizes");
        assert!(overlay
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 0));
    }

    let bad_camera = Projection::new(
        &scene,
        Camera::new(Point::new(1.0e20, 0.0), 1.0).expect("finite camera"),
        viewport,
        ProjectionConfig::default(),
        &never,
    );
    assert_eq!(bad_camera.unwrap_err(), RenderError::InvalidCoordinate);

    let bad_index = scene.node_count() as u32;
    assert_eq!(
        scene
            .clone()
            .update_positions(&[(bad_index, Point::new(0.0, 0.0))]),
        Err(RenderError::NodeIndexOutOfRange {
            node_index: scene.node_count(),
            node_count: scene.node_count(),
        })
    );

    let pointer = projection.world_to_logical(Point::new(0.0, 0.0));
    for tolerance in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(pick_at(&scene, &projection, pointer, tolerance).is_none());
        assert!(pick_candidates(&scene, &projection, pointer, tolerance).is_empty());
        assert!(
            pick_candidates_with_cancel(&scene, &projection, pointer, tolerance, &never,)
                .expect("invalid tolerance is a no-hit query")
                .is_empty()
        );
    }
    assert!(pick_at(
        &scene,
        &projection,
        topo_render::LogicalPoint::new(f64::NAN, 0.0),
        5.0,
    )
    .is_none());
}

#[test]
fn overview_aggregation_members_and_edges_contract() {
    let scene = variant_scene();
    let never = || false;
    let viewport = Viewport::new(904.0, 820.0, 1.0).expect("viewport");
    let projection = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 0.0), 0.05).expect("camera"),
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("overview projection");
    assert_eq!(projection.detail_level(), DetailLevel::Overview);
    let stats = projection.stats();
    assert!(stats.visible_aggregates >= 1);
    assert!(stats.visible_aggregate_edges >= 1);

    let view = projection
        .aggregate_view(&scene, &never)
        .expect("aggregate view")
        .expect("overview view exists");
    let expected_nodes: BTreeSet<String> = scene
        .snapshot()
        .nodes
        .iter()
        .map(|node| node.id.clone())
        .collect();
    let mut actual_members = Vec::new();
    for representation in &view.representations {
        let mut sorted_ids = representation.member_ids.clone();
        sorted_ids.sort();
        assert_eq!(representation.member_ids, sorted_ids);
        assert_eq!(representation.member_ids.len(), representation.count());
        if representation.is_aggregate() {
            assert!(representation.key.starts_with("agg:"));
            assert!(representation.count() >= 2);
            assert!(representation.grid_key().is_some());
        }
        actual_members.extend(representation.member_ids.iter().cloned());
    }
    assert_eq!(
        actual_members.len(),
        expected_nodes.len(),
        "each visible node has one primary representation"
    );
    let actual_set: BTreeSet<String> = actual_members.into_iter().collect();
    assert_eq!(actual_set, expected_nodes);
    assert!(view
        .representations
        .iter()
        .any(|representation| representation.abnormal_count > 0));

    let expected_links: BTreeSet<String> = scene
        .snapshot()
        .links
        .iter()
        .map(|link| link.id.clone())
        .collect();
    let mut edge_members = Vec::new();
    for edge in &view.aggregate_edges {
        assert_eq!(edge.member_link_ids.len(), edge.total_count);
        assert_eq!(edge.status_counts.total(), edge.total_count);
        let mut sorted = edge.member_link_ids.clone();
        sorted.sort();
        assert_eq!(edge.member_link_ids, sorted);
        edge_members.extend(edge.member_link_ids.iter().cloned());
    }
    let edge_set: BTreeSet<String> = edge_members.into_iter().collect();
    assert_eq!(edge_set, expected_links);

    let aggregate_rep = view
        .representations
        .iter()
        .find(|representation| representation.is_aggregate())
        .expect("aggregate rep");
    let pointer = projection.world_to_logical(aggregate_rep.center_world);
    match pick_at_default(&scene, &projection, pointer).expect("aggregate pick") {
        PickHit::Aggregate(hit) => {
            assert_eq!(hit.key, aggregate_rep.key);
            assert_eq!(hit.member_ids, aggregate_rep.member_ids);
        }
        other => panic!("expected aggregate pick, got {other:?}"),
    }

    let l3_config = ProjectionConfig {
        layers: LayerMask::from_bits(LayerMask::L3_BIT),
        ..ProjectionConfig::default()
    };
    let l3_projection = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 0.0), 0.05).expect("camera"),
        viewport,
        l3_config,
        &never,
    )
    .expect("l3 overview");
    let l3_view = l3_projection
        .aggregate_view(&scene, &never)
        .expect("l3 view")
        .expect("l3 view exists");
    let l3_nodes: BTreeSet<String> = l3_view.member_node_ids().into_iter().collect();
    assert_eq!(
        l3_nodes,
        BTreeSet::from(["n-core".to_owned(), "n-agg".to_owned()])
    );
    assert_eq!(l3_view.member_link_ids(), vec!["l3-link".to_owned()]);

    let mut folded_config = ProjectionConfig::default();
    folded_config.folded_groups.push("g1".to_owned());
    let folded_projection = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 0.0), 0.05).expect("camera"),
        viewport,
        folded_config,
        &never,
    )
    .expect("folded overview");
    let folded_view = folded_projection
        .aggregate_view(&scene, &never)
        .expect("folded view")
        .expect("folded view exists");
    let folded = folded_view
        .representations
        .iter()
        .find(|representation| representation.folded_group_id() == Some("g1"))
        .expect("folded proxy");
    let folded_tile = tile_coord_for_world(&projection, folded.center_world);
    let unfolded_key = projection.tile_key(&scene, folded_tile);
    let folded_key = folded_projection.tile_key(&scene, folded_tile);
    assert_ne!(unfolded_key, folded_key);
    assert_eq!(unfolded_key.folded_groups_hash, 0);
    assert_ne!(folded_key.folded_groups_hash, 0);
    let unrelated_tile = TileCoord::new(0, 1);
    assert!(projection.visible_tiles().contains(&unrelated_tile));
    assert_eq!(
        projection.tile_key(&scene, unrelated_tile),
        folded_projection.tile_key(&scene, unrelated_tile)
    );
    assert_eq!(
        folded_projection
            .tile_key(&scene, unrelated_tile)
            .folded_groups_hash,
        0
    );
    assert_eq!(
        folded.member_ids,
        vec!["n-core".to_owned(), "n-loop".to_owned()]
    );
    assert_eq!(
        folded_view
            .member_node_ids()
            .into_iter()
            .collect::<BTreeSet<_>>(),
        expected_nodes
    );

    let mut selected_config = ProjectionConfig::default();
    selected_config.selected_nodes.push("n-core".to_owned());
    selected_config.hovered_node = Some("n-agg".to_owned());
    selected_config.selected_links.push("p-l1".to_owned());
    selected_config.hovered_link = Some("long-edge".to_owned());
    let selected_projection = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 0.0), 0.05).expect("camera"),
        viewport,
        selected_config,
        &never,
    )
    .expect("selected overview");
    let region = projection
        .visible_tile_region()
        .expect("overview tile region");
    assert_eq!(
        projection.tile_key(&scene, region.min),
        selected_projection.tile_key(&scene, region.min)
    );
    let overlay = rasterize_overlay(&scene, &selected_projection, region, &never)
        .expect("overview selection overlay");
    assert!(overlay
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel[3] != 0));
}

#[test]
fn overview_aggregate_edges_follow_layer_dash_styles() {
    let never = || false;
    let package = validate_json(OVERVIEW_DASH_EDGE_JSON);
    let positions: Vec<Point> = package
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.expect("explicit position"))
        .collect();
    let scene = Scene::from_validated(&package, &positions, &never).expect("dash edge scene");
    let viewport = Viewport::new(600.0, 400.0, 1.0).expect("viewport");

    for (name, bits) in [("l2", LayerMask::L2_BIT), ("l3", LayerMask::L3_BIT)] {
        let mut config = ProjectionConfig {
            layers: LayerMask::from_bits(bits),
            ..ProjectionConfig::default()
        };
        config.folded_groups = vec!["g-left".to_owned(), "g-right".to_owned()];
        let projection = Projection::new(
            &scene,
            Camera::new(Point::new(0.0, 0.0), 0.2).expect("overview camera"),
            viewport,
            config,
            &never,
        )
        .expect("overview projection");
        let view = projection
            .aggregate_view(&scene, &never)
            .expect("aggregate view")
            .expect("overview view");
        assert_eq!(view.aggregate_edges.len(), 1, "{name} edge count");
        let edge = &view.aggregate_edges[0];
        assert!(!edge.internal, "{name} edge must connect two groups");
        assert_eq!(edge.member_link_ids, vec![format!("overview-{name}")]);

        let region = projection
            .visible_tile_region()
            .expect("visible tile region");
        let full = rasterize_full(&scene, &projection, region, &never).expect("full overview");
        let scale = projection.scale();
        let to_full_pixel = |point: Point| {
            (
                point.x * scale - f64::from(region.min.x) * f64::from(TILE_SIZE),
                point.y * scale - f64::from(region.min.y) * f64::from(TILE_SIZE),
            )
        };
        let (source_x, source_y) = to_full_pixel(edge.source_center);
        let (target_x, target_y) = to_full_pixel(edge.target_center);
        assert!((source_y - target_y).abs() < 1e-9);
        let y = source_y.round() as usize;
        let width = full.width as usize;
        let x_start = (source_x.min(target_x) + 25.0).ceil() as usize;
        let x_end = (source_x.max(target_x) - 25.0).floor() as usize;
        let background = [244, 246, 248, 255];
        let mut ink_columns = 0usize;
        let mut gap_columns = 0usize;
        for x in x_start..=x_end {
            let has_ink = (y.saturating_sub(2)..=y + 2)
                .any(|sample_y| rgba_at(&full.rgba, width, x, sample_y) != background);
            if has_ink {
                ink_columns += 1;
            } else {
                gap_columns += 1;
            }
        }
        assert!(
            ink_columns > (x_end - x_start + 1) / 4,
            "{name} overview aggregate edge must retain visible dashes"
        );
        assert!(
            gap_columns > 0,
            "{name} overview aggregate edge must not be rendered as a solid line"
        );
    }
}

#[test]
fn overview_folded_outer_ring_is_covered_by_tile_key_geometry() {
    let never = || false;
    let nodes: Vec<_> = (0..225)
        .map(|index| {
            json!({
                "id": format!("n-{index:03}"),
                "name": format!("Node {index}"),
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "group_id": "g-edge"
            })
        })
        .collect();
    let payload = json!({
        "schema_version": "1.0",
        "network_id": "folded-edge-collision",
        "name": "Folded Edge Collision",
        "groups": [{"id": "g-edge", "name": "Edge Group"}],
        "nodes": nodes,
        "ports": [],
        "links": []
    });
    let package = validate_json(&payload.to_string());
    let initial = vec![Point::new(-105.0, 640.0); 225];
    let mut scene = Scene::from_validated(&package, &initial, &never).expect("folded edge scene");
    let mut config = ProjectionConfig::default();
    config.folded_groups.push("g-edge".to_owned());
    let projection = Projection::new(
        &scene,
        Camera::new(Point::new(640.0, 640.0), 0.2).expect("overview camera"),
        Viewport::new(256.0, 256.0, 1.0).expect("viewport"),
        config,
        &never,
    )
    .expect("overview projection");
    let tile_coord = TileCoord::new(0, 0);
    assert_eq!(projection.visible_tiles(), [tile_coord]);
    assert_eq!(
        projection
            .world_to_logical(scene.node_position(0).expect("initial position"))
            .x,
        -21.0
    );

    let before_key = projection.tile_key(&scene, tile_coord);
    let before_tile = rasterize_tile(&scene, &projection, tile_coord, &never).expect("before tile");
    let background = [244, 246, 248, 255];
    let before_ink = before_tile
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| **pixel != background)
        .count();
    assert!(
        before_ink > 0,
        "folded-group outer ring at -21 must enter the tile"
    );

    let updates: Vec<_> = (0..scene.node_count() as u32)
        .map(|index| (index, Point::new(-115.0, 640.0)))
        .collect();
    scene.update_positions(&updates).expect("move folded group");
    assert_eq!(
        projection
            .world_to_logical(scene.node_position(0).expect("moved position"))
            .x,
        -23.0
    );
    let after_key = projection.tile_key(&scene, tile_coord);
    let after_tile = rasterize_tile(&scene, &projection, tile_coord, &never).expect("after tile");
    let after_ink = after_tile
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| **pixel != background)
        .count();
    assert!(
        after_ink < before_ink,
        "folded-group outer ring at -23 must leave less ink in the tile"
    );
    assert_ne!(
        before_key, after_key,
        "tile keys must differ when the folded-group outer ring changes tile pixels"
    );
}

#[test]
fn overview_position_update_invalidates_old_and_new_aggregate_geometry() {
    let never = || false;
    let package = validate_json(OVERVIEW_UPDATE_JSON);
    let positions: Vec<Point> = package
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.expect("explicit position"))
        .collect();
    let mut scene = Scene::from_validated(&package, &positions, &never).expect("scene");
    let viewport = Viewport::new(1200.0, 600.0, 1.0).expect("viewport");
    let projection = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 0.0), 0.05).expect("overview camera"),
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("overview projection");
    assert_eq!(projection.detail_level(), DetailLevel::Overview);

    let old_view = projection
        .aggregate_view(&scene, &never)
        .expect("old aggregate view")
        .expect("overview view");
    let a1 = scene.node_index("a1").expect("a1");
    let old_representation = old_view
        .representation_for_node(a1)
        .expect("a1 representation")
        .clone();
    let old_edge = old_view
        .aggregate_edges
        .iter()
        .find(|edge| edge.member_link_ids == ["a1-b1"])
        .expect("old aggregate edge")
        .clone();
    assert!(old_representation.is_aggregate());
    assert_eq!(old_edge.source_center.x, old_representation.center_world.x);

    let cached_coords = [
        TileCoord::new(-1, 0),
        TileCoord::new(0, 0),
        TileCoord::new(1, 0),
        TileCoord::new(2, 1),
    ];
    let mut cache = TileCache::new();
    let cached_keys: Vec<_> = cached_coords
        .iter()
        .map(|&coord| projection.tile_key(&scene, coord))
        .collect();
    for (coord, key) in cached_coords.into_iter().zip(cached_keys.iter().cloned()) {
        let tile = RenderedTile::new(coord, vec![255; TILE_BYTES]).expect("synthetic tile");
        cache
            .insert(key, Arc::new(tile))
            .expect("synthetic cache insert");
    }
    assert_eq!(cache.len(), cached_coords.len());

    let report = scene
        .update_positions(&[(a1, Point::new(-100.0, 0.0))])
        .expect("overview position update");
    assert!(report.changed);
    assert!(!report.dirty_aggregate_world_bounds.is_empty());
    for bounds in &report.dirty_aggregate_world_bounds {
        assert!(
            report.dirty_world_bounds.contains(bounds),
            "aggregate invalidation bounds must be part of dirty_world_bounds"
        );
    }

    let new_view = projection
        .aggregate_view(&scene, &never)
        .expect("new aggregate view")
        .expect("overview view");
    let new_representation = new_view
        .representation_for_node(a1)
        .expect("new a1 representation");
    let new_edge = new_view
        .aggregate_edges
        .iter()
        .find(|edge| edge.member_link_ids == ["a1-b1"])
        .expect("new aggregate edge");
    assert_ne!(
        old_representation.center_world.x,
        new_representation.center_world.x
    );
    assert!(report
        .dirty_aggregate_world_bounds
        .iter()
        .any(|bounds| bounds.contains_point(old_representation.center_world)));
    assert!(report
        .dirty_aggregate_world_bounds
        .iter()
        .any(|bounds| bounds.contains_point(new_representation.center_world)));
    assert!(report
        .dirty_aggregate_world_bounds
        .iter()
        .any(|bounds| bounds.intersects(old_edge.bounds)));
    assert!(report
        .dirty_aggregate_world_bounds
        .iter()
        .any(|bounds| bounds.intersects(new_edge.bounds)));

    let invalidated = cache.invalidate_world_rects(&projection, &report.dirty_world_bounds);
    assert_eq!(invalidated, 3);
    for (index, key) in cached_keys.iter().take(3).enumerate() {
        assert!(
            cache.get(key).is_none(),
            "overview tile {:?} should be invalidated",
            cached_coords[index]
        );
    }
    assert!(
        cache.get(&cached_keys[3]).is_some(),
        "unrelated overview tile should remain cached"
    );
}

#[test]
fn tile_cache_reuse_invalidation_lru_and_96_mib_contract() {
    let scene = variant_scene();
    let never = || false;
    let viewport = Viewport::new(904.0, 820.0, 1.0).expect("viewport");
    let camera = Camera::new(Point::new(0.0, -40.0), 1.0).expect("camera");
    let config = ProjectionConfig::default();
    let projection =
        Projection::new(&scene, camera, viewport, config.clone(), &never).expect("projection");
    let first_tile = TileCoord::new(0, -1);
    let second_tile = TileCoord::new(1, -1);
    let first_key = projection.tile_key(&scene, first_tile);
    let second_key = projection.tile_key(&scene, second_tile);

    let mut cache = TileCache::new();
    let first = cache
        .get_or_rasterize(&scene, &projection, first_tile, &never)
        .expect("first tile");
    assert_eq!(first.status, CacheStatus::Miss);
    assert!(first.raster_stats.is_some());
    let repeated = cache
        .get_or_rasterize(&scene, &projection, first_tile, &never)
        .expect("cached tile");
    assert_eq!(repeated.status, CacheStatus::Hit);
    assert!(repeated.raster_stats.is_none());
    let second = cache
        .get_or_rasterize(&scene, &projection, second_tile, &never)
        .expect("second tile");
    assert_eq!(second.status, CacheStatus::Miss);
    assert_eq!(cache.stats().misses, 2);
    assert_eq!(cache.stats().hits, 1);

    let mut panned_camera = camera;
    panned_camera.center_world.x += 50.0;
    panned_camera.center_world.y += 30.0;
    let panned = Projection::new(&scene, panned_camera, viewport, config.clone(), &never)
        .expect("panned projection");
    assert_eq!(first_key, panned.tile_key(&scene, first_tile));
    assert_eq!(
        cache
            .get_or_rasterize(&scene, &panned, first_tile, &never)
            .expect("panned reuse")
            .status,
        CacheStatus::Hit
    );

    let resized_viewport = Viewport::new(700.0, 500.0, 1.0).expect("resized viewport");
    let resized = Projection::new(&scene, camera, resized_viewport, config.clone(), &never)
        .expect("resized projection");
    assert_eq!(first_key, resized.tile_key(&scene, first_tile));

    let mut zoomed_camera = camera;
    zoomed_camera.zoom = 1.2;
    let zoomed = Projection::new(&scene, zoomed_camera, viewport, config.clone(), &never)
        .expect("zoomed projection");
    assert_ne!(first_key, zoomed.tile_key(&scene, first_tile));

    let dpi_viewport = Viewport::new(904.0, 820.0, 2.0).expect("dpi viewport");
    let dpi_projection = Projection::new(&scene, camera, dpi_viewport, config.clone(), &never)
        .expect("dpi projection");
    assert_ne!(first_key, dpi_projection.tile_key(&scene, first_tile));

    let mut layer_config = config.clone();
    layer_config.layers = LayerMask::from_bits(LayerMask::L3_BIT);
    let layer_projection =
        Projection::new(&scene, camera, viewport, layer_config, &never).expect("layer projection");
    assert_ne!(first_key, layer_projection.tile_key(&scene, first_tile));

    let isolated = scene.node_index("n-isolated").expect("isolated node");
    let report = scene
        .clone()
        .update_positions(&[(isolated, Point::new(10.0, -195.0))])
        .expect("update");
    let mut moved_scene = scene.clone();
    moved_scene
        .update_positions(&[(isolated, Point::new(10.0, -195.0))])
        .expect("update scene");
    assert_ne!(first_key, projection.tile_key(&moved_scene, first_tile));
    assert_eq!(second_key, projection.tile_key(&moved_scene, second_tile));
    let invalidated = cache.invalidate_world_rects(&projection, &report.dirty_world_bounds);
    assert_eq!(invalidated, 1);
    assert_eq!(
        cache
            .get_or_rasterize(&scene, &projection, first_tile, &never)
            .expect("re-rasterize first")
            .status,
        CacheStatus::Miss
    );
    assert_eq!(
        cache
            .get_or_rasterize(&moved_scene, &projection, second_tile, &never)
            .expect("second still cached")
            .status,
        CacheStatus::Hit
    );

    assert_eq!(DEFAULT_TILE_CACHE_LIMIT_BYTES, 96 * 1024 * 1024);
    assert_eq!(DEFAULT_TILE_CACHE_LIMIT_BYTES / TILE_BYTES, 384);
    let mut lru = TileCache::new();
    for index in 0..385 {
        let coord = TileCoord::new(index, 7);
        let key = projection.tile_key(&scene, coord);
        let tile = Arc::new(RenderedTile {
            coord,
            width: TILE_SIZE,
            height: TILE_SIZE,
            rgba: vec![255; TILE_BYTES],
        });
        assert!(matches!(
            lru.insert(key, tile).expect("cache insert"),
            CacheInsertOutcome::Inserted
        ));
    }
    assert_eq!(lru.len(), 384);
    assert_eq!(lru.bytes(), 96 * 1024 * 1024);
    assert!(lru.bytes() <= lru.limit_bytes());
    assert_eq!(lru.stats().evictions, 1);
}

#[test]
fn drag_exclusion_tile_keys_remain_local_and_match_pixels() {
    let payload = json!({
        "schema_version": "1.0",
        "network_id": "drag-locality",
        "name": "Drag Locality",
        "groups": [],
        "nodes": [
            {"id": "left", "name": "Left", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 100, "y": 128}},
            {"id": "right", "name": "Right", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 900, "y": 128}}
        ],
        "ports": [
            {"id": "left-1", "node_id": "left", "name": "L1", "status": "up"},
            {"id": "left-2", "node_id": "left", "name": "L2", "status": "up"},
            {"id": "right-1", "node_id": "right", "name": "R1", "status": "up"},
            {"id": "right-2", "node_id": "right", "name": "R2", "status": "up"}
        ],
        "links": [
            {"id": "left-loop", "name": "Left Loop", "layer": "physical", "source_port": "left-1", "target_port": "left-2", "direction": "both", "status": "up"},
            {"id": "right-loop", "name": "Right Loop", "layer": "physical", "source_port": "right-1", "target_port": "right-2", "direction": "both", "status": "up"}
        ]
    });
    let scene = scene_from_package(&validate_json(&payload.to_string()));
    let never = || false;
    let viewport = Viewport::new(1000.0, 256.0, 1.0).expect("viewport");
    let camera = Camera::new(Point::new(500.0, 128.0), 1.0).expect("camera");
    let base_projection = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("base projection");
    let mut excluded_config = ProjectionConfig::default();
    excluded_config.drag_excluded_nodes.push("left".to_owned());
    let excluded_projection = Projection::new(&scene, camera, viewport, excluded_config, &never)
        .expect("excluded projection");

    let left = scene.node_index("left").expect("left node");
    let right = scene.node_index("right").expect("right node");
    let left_tile = tile_coord_for_world(&base_projection, scene.node_position(left).unwrap());
    let right_tile = tile_coord_for_world(&base_projection, scene.node_position(right).unwrap());
    let empty_tile = TileCoord::new(left_tile.x + 1, left_tile.y);
    for &coord in base_projection.visible_tiles() {
        let base_key = base_projection.tile_key(&scene, coord);
        let excluded_key = excluded_projection.tile_key(&scene, coord);
        let base_tile = rasterize_tile(&scene, &base_projection, coord, &never).expect("base tile");
        let excluded_tile =
            rasterize_tile(&scene, &excluded_projection, coord, &never).expect("excluded tile");
        if base_key == excluded_key {
            assert_eq!(
                base_tile.rgba, excluded_tile.rgba,
                "equal keys at {coord:?} must reuse identical pixels"
            );
        }
    }
    let base_left_key = base_projection.tile_key(&scene, left_tile);
    let excluded_left_key = excluded_projection.tile_key(&scene, left_tile);
    assert_ne!(base_left_key, excluded_left_key);
    assert_eq!(base_left_key.drag_exclusion_hash, 0);
    assert_ne!(excluded_left_key.drag_exclusion_hash, 0);
    assert_eq!(base_left_key.simplification_bits & (1 << 5), 0);
    assert_ne!(excluded_left_key.simplification_bits & (1 << 5), 0);
    assert_ne!(
        rasterize_tile(&scene, &base_projection, left_tile, &never)
            .unwrap()
            .rgba,
        rasterize_tile(&scene, &excluded_projection, left_tile, &never)
            .unwrap()
            .rgba
    );
    for coord in [right_tile, empty_tile] {
        assert_eq!(
            base_projection.tile_key(&scene, coord),
            excluded_projection.tile_key(&scene, coord),
            "unrelated tile {coord:?} must retain its key"
        );
        assert_eq!(
            rasterize_tile(&scene, &base_projection, coord, &never)
                .unwrap()
                .rgba,
            rasterize_tile(&scene, &excluded_projection, coord, &never)
                .unwrap()
                .rgba
        );
    }

    let mut unknown_config = ProjectionConfig::default();
    unknown_config
        .drag_excluded_nodes
        .push("missing-node".to_owned());
    let unknown_projection = Projection::new(&scene, camera, viewport, unknown_config, &never)
        .expect("unknown exclusion projection");
    for &coord in base_projection.visible_tiles() {
        assert_eq!(
            base_projection.tile_key(&scene, coord),
            unknown_projection.tile_key(&scene, coord),
            "unknown exclusion IDs must not invalidate {coord:?}"
        );
    }
}

#[test]
fn tile_keys_cover_ports_cross_tile_edges_and_reduced_groups() {
    let payload = json!({
        "schema_version": "1.0",
        "network_id": "paint-extent",
        "name": "Paint Extent",
        "groups": [],
        "nodes": [
            {"id": "left", "name": "Left", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 188, "y": 128}},
            {"id": "right", "name": "Right", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 834, "y": 128}}
        ],
        "ports": [
            {"id": "left-1", "node_id": "left", "name": "L1", "status": "up"},
            {"id": "left-2", "node_id": "left", "name": "L2", "status": "up"},
            {"id": "left-3", "node_id": "left", "name": "L3", "status": "up"},
            {"id": "left-4", "node_id": "left", "name": "L4", "status": "down"},
            {"id": "right-1", "node_id": "right", "name": "R1", "status": "up"},
            {"id": "right-2", "node_id": "right", "name": "R2", "status": "up"}
        ],
        "links": [
            {"id": "parallel-1", "name": "Parallel 1", "layer": "physical", "source_port": "left-1", "target_port": "right-1", "direction": "forward", "status": "up"},
            {"id": "parallel-2", "name": "Parallel 2", "layer": "physical", "source_port": "left-2", "target_port": "right-2", "direction": "forward", "status": "degraded"}
        ]
    });
    let mut scene = scene_from_package(&validate_json(&payload.to_string()));
    let never = || false;
    let viewport = Viewport::new(1200.0, 200.0, 1.0).expect("viewport");
    let camera = Camera::new(Point::new(550.0, 128.0), 1.5).expect("camera");
    let projection = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("inspection projection");
    assert_eq!(projection.detail_level(), DetailLevel::Inspection);
    let left = scene.node_index("left").expect("left node");
    let right = scene.node_index("right").expect("right node");
    let left_tile = tile_coord_for_world(&projection, scene.node_position(left).unwrap());
    let left_edge_tile = TileCoord::new(left_tile.x - 1, left_tile.y);
    let unrelated_tile = TileCoord::new(left_tile.x, left_tile.y + 1);

    let before_left_neighbor = projection.tile_key(&scene, left_edge_tile);
    let before_left_image = rasterize_tile(&scene, &projection, left_edge_tile, &never).unwrap();
    let before_left_center = projection.tile_key(&scene, left_tile);
    let before_unrelated = projection.tile_key(&scene, unrelated_tile);
    let before_unrelated_image =
        rasterize_tile(&scene, &projection, unrelated_tile, &never).unwrap();

    scene
        .update_positions(&[(left, Point::new(200.0, 128.0))])
        .expect("move port-bearing node");
    assert_ne!(
        before_left_neighbor,
        projection.tile_key(&scene, left_edge_tile)
    );
    assert_ne!(
        before_left_image.rgba,
        rasterize_tile(&scene, &projection, left_edge_tile, &never)
            .unwrap()
            .rgba,
        "the left-facing port must be the only paint crossing into the neighboring tile"
    );
    assert_ne!(before_left_center, projection.tile_key(&scene, left_tile));
    assert_eq!(
        before_unrelated,
        projection.tile_key(&scene, unrelated_tile)
    );
    assert_eq!(
        before_unrelated_image.rgba,
        rasterize_tile(&scene, &projection, unrelated_tile, &never)
            .unwrap()
            .rgba
    );

    let crossing_tile = TileCoord::new(left_tile.x + 2, left_tile.y);
    let before_crossing = projection.tile_key(&scene, crossing_tile);
    let before_crossing_image = rasterize_tile(&scene, &projection, crossing_tile, &never).unwrap();
    scene
        .update_positions(&[(
            right,
            Point::new(
                scene.node_position(right).unwrap().x,
                scene.node_position(right).unwrap().y + 20.0,
            ),
        )])
        .expect("move remote endpoint");
    assert_ne!(before_crossing, projection.tile_key(&scene, crossing_tile));
    assert_ne!(
        before_crossing_image.rgba,
        rasterize_tile(&scene, &projection, crossing_tile, &never)
            .unwrap()
            .rgba
    );

    let reduced_payload = json!({
        "schema_version": "1.0",
        "network_id": "reduced-locality",
        "name": "Reduced Locality",
        "groups": [],
        "nodes": [
            {"id": "left", "name": "Left", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 100, "y": 128}},
            {"id": "right", "name": "Right", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 2000, "y": 128}}
        ],
        "ports": [
            {"id": "left-1", "node_id": "left", "name": "L1", "status": "up"},
            {"id": "left-2", "node_id": "left", "name": "L2", "status": "up"},
            {"id": "right-1", "node_id": "right", "name": "R1", "status": "up"},
            {"id": "right-2", "node_id": "right", "name": "R2", "status": "up"}
        ],
        "links": [
            {"id": "parallel-1", "name": "Parallel 1", "layer": "physical", "source_port": "left-1", "target_port": "right-1", "direction": "forward", "status": "up"},
            {"id": "parallel-2", "name": "Parallel 2", "layer": "physical", "source_port": "left-2", "target_port": "right-2", "direction": "forward", "status": "degraded"}
        ]
    });
    let mut reduced_scene = scene_from_package(&validate_json(&reduced_payload.to_string()));
    let reduced_viewport = Viewport::new(2400.0, 1024.0, 1.0).expect("reduced viewport");
    let reduced_camera = Camera::new(Point::new(1000.0, 128.0), 0.5).expect("reduced camera");
    let reduced_projection = Projection::new(
        &reduced_scene,
        reduced_camera,
        reduced_viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("reduced projection");
    assert_eq!(reduced_projection.detail_level(), DetailLevel::Reduced);
    let crossing_tile = TileCoord::new(2, 0);
    let unrelated_tile = TileCoord::new(2, -1);
    let before_crossing = reduced_projection.tile_key(&reduced_scene, crossing_tile);
    let before_crossing_image =
        rasterize_tile(&reduced_scene, &reduced_projection, crossing_tile, &never).unwrap();
    let before_unrelated = reduced_projection.tile_key(&reduced_scene, unrelated_tile);
    let before_unrelated_image =
        rasterize_tile(&reduced_scene, &reduced_projection, unrelated_tile, &never).unwrap();
    let reduced_right = reduced_scene.node_index("right").expect("reduced right");
    reduced_scene
        .update_positions(&[(reduced_right, Point::new(2000.0, 148.0))])
        .expect("move reduced endpoint");
    assert_ne!(
        before_crossing,
        reduced_projection.tile_key(&reduced_scene, crossing_tile)
    );
    assert_ne!(
        before_crossing_image.rgba,
        rasterize_tile(&reduced_scene, &reduced_projection, crossing_tile, &never)
            .unwrap()
            .rgba
    );
    assert_eq!(
        before_unrelated,
        reduced_projection.tile_key(&reduced_scene, unrelated_tile)
    );
    assert_eq!(
        before_unrelated_image.rgba,
        rasterize_tile(&reduced_scene, &reduced_projection, unrelated_tile, &never)
            .unwrap()
            .rgba
    );
}

#[test]
fn overview_tile_keys_localize_member_and_endpoint_changes() {
    let never = || false;
    let package = validate_json(OVERVIEW_UPDATE_JSON);
    let positions: Vec<Point> = package
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.expect("explicit position"))
        .collect();
    let mut scene = Scene::from_validated(&package, &positions, &never).expect("scene");
    let viewport = Viewport::new(1200.0, 600.0, 1.0).expect("viewport");
    let camera = Camera::new(Point::new(0.0, 0.0), 0.05).expect("overview camera");
    let projection = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("overview projection");
    assert_eq!(projection.detail_level(), DetailLevel::Overview);
    let affected_tile = TileCoord::new(-1, 0);
    let crossing_tile = TileCoord::new(0, 0);
    let unrelated_tile = TileCoord::new(-2, 0);
    let base_affected_key = projection.tile_key(&scene, affected_tile);
    let base_crossing_key = projection.tile_key(&scene, crossing_tile);
    let base_unrelated_key = projection.tile_key(&scene, unrelated_tile);
    let base_affected_image = rasterize_tile(&scene, &projection, affected_tile, &never).unwrap();
    let base_unrelated_image = rasterize_tile(&scene, &projection, unrelated_tile, &never).unwrap();

    let mut excluded_config = ProjectionConfig::default();
    excluded_config.drag_excluded_nodes.push("a1".to_owned());
    let excluded_projection = Projection::new(&scene, camera, viewport, excluded_config, &never)
        .expect("excluded overview projection");
    assert_ne!(
        base_affected_key,
        excluded_projection.tile_key(&scene, affected_tile)
    );
    assert_ne!(
        base_affected_image.rgba,
        rasterize_tile(&scene, &excluded_projection, affected_tile, &never)
            .unwrap()
            .rgba
    );
    let excluded_crossing_key = excluded_projection.tile_key(&scene, crossing_tile);
    assert_ne!(base_crossing_key, excluded_crossing_key);
    assert_eq!(
        excluded_projection
            .tile_key(&scene, unrelated_tile)
            .drag_exclusion_hash,
        0
    );
    assert_eq!(
        base_unrelated_key,
        excluded_projection.tile_key(&scene, unrelated_tile)
    );
    assert_eq!(
        base_unrelated_image.rgba,
        rasterize_tile(&scene, &excluded_projection, unrelated_tile, &never)
            .unwrap()
            .rgba
    );

    let a1 = scene.node_index("a1").expect("a1");
    scene
        .update_positions(&[(a1, Point::new(-100.0, 80.0))])
        .expect("move aggregate member");
    assert_ne!(
        base_affected_key,
        projection.tile_key(&scene, affected_tile)
    );
    assert_ne!(
        base_crossing_key,
        projection.tile_key(&scene, crossing_tile)
    );
    assert_ne!(
        base_affected_image.rgba,
        rasterize_tile(&scene, &projection, affected_tile, &never)
            .unwrap()
            .rgba
    );
    assert_eq!(
        base_unrelated_key,
        projection.tile_key(&scene, unrelated_tile)
    );
    assert_eq!(
        base_unrelated_image.rgba,
        rasterize_tile(&scene, &projection, unrelated_tile, &never)
            .unwrap()
            .rgba
    );
}

#[test]
fn overview_forward_arrow_boundary_key_tracks_target_radius_at_1x_and_2x() {
    const MEMBER_COUNT: usize = 226;
    const TARGET_X: f64 = 530.0;
    const TARGET_Y: f64 = 500.0;

    let mut nodes = Vec::with_capacity(MEMBER_COUNT + 1);
    nodes.push(json!({
        "id": "source",
        "name": "Source",
        "tier": "access",
        "status": "up",
        "layers": ["physical"],
        "position": {"x": 0, "y": 0}
    }));
    for index in 0..MEMBER_COUNT {
        nodes.push(json!({
            "id": format!("member-{index:03}"),
            "name": format!("Member {index}"),
            "tier": "access",
            "status": "up",
            "layers": ["physical"],
            "position": {"x": 0, "y": 0}
        }));
    }
    let payload = json!({
        "schema_version": "1.0",
        "network_id": "overview-arrow-boundary",
        "name": "Overview Arrow Boundary",
        "groups": [],
        "nodes": nodes,
        "ports": [
            {"id": "source-p", "node_id": "source", "name": "Source P", "status": "up"},
            {"id": "member-p", "node_id": "member-000", "name": "Member P", "status": "up"}
        ],
        "links": [
            {"id": "forward-link", "name": "Forward", "layer": "physical", "source_port": "source-p", "target_port": "member-p", "direction": "forward", "status": "up"}
        ]
    });
    let package = validate_json(&payload.to_string());
    let never = || false;
    let target_center = Point::new(TARGET_X, TARGET_Y);
    let mut initial_positions = Vec::with_capacity(MEMBER_COUNT + 1);
    initial_positions.push(Point::new(-8000.0, TARGET_Y));
    initial_positions.push(Point::new(TARGET_X - 10.0, TARGET_Y));
    initial_positions.push(Point::new(TARGET_X + 10.0, TARGET_Y));
    initial_positions
        .extend((2..MEMBER_COUNT).map(|index| Point::new(12000.0 + index as f64 * 2.0, TARGET_Y)));
    let initial_scene =
        Scene::from_validated(&package, &initial_positions, &never).expect("initial scene");
    let anchor = initial_scene.node_index("member-000").expect("anchor node");
    let link = initial_scene
        .link_index("forward-link")
        .expect("forward link");

    for dpi in [1.0, 2.0] {
        let mut scene = initial_scene.clone();
        let viewport = Viewport::new(1200.0, 600.0, dpi).expect("viewport");
        let projection = Projection::new(
            &scene,
            Camera::new(Point::new(0.0, TARGET_Y), 0.05).expect("overview camera"),
            viewport,
            ProjectionConfig::default(),
            &never,
        )
        .expect("overview projection");
        let arrow_tile = TileCoord::new(-1, 0);
        let far_tile = TileCoord::new(-2, 0);
        assert_eq!(
            tile_coord_for_world(&projection, target_center),
            TileCoord::new(0, 0)
        );

        let initial_view = projection
            .aggregate_view(&scene, &never)
            .expect("initial view")
            .expect("overview aggregate view");
        let initial_target = initial_view
            .representations
            .iter()
            .find(|representation| representation.member_indices.contains(&anchor))
            .expect("initial target representation");
        assert_eq!(initial_target.count(), 2);
        assert_eq!(initial_target.center_world, target_center);
        assert!(initial_target.is_aggregate());
        let target_key = initial_target.key.clone();
        let initial_radius = aggregate_radius_logical(initial_target.count());
        let initial_edge = initial_view
            .aggregate_edges
            .iter()
            .find(|edge| edge.member_link_indices.contains(&link))
            .expect("initial aggregate edge");
        assert_eq!(initial_edge.direction, Direction::Forward);
        assert_eq!(initial_edge.target_key, target_key);
        assert_eq!(initial_edge.target_center, target_center);
        drop(initial_view);

        let initial_arrow_key = projection.tile_key(&scene, arrow_tile);
        let initial_arrow =
            rasterize_tile(&scene, &projection, arrow_tile, &never).expect("initial arrow tile");
        let initial_far_key = projection.tile_key(&scene, far_tile);
        let initial_far =
            rasterize_tile(&scene, &projection, far_tile, &never).expect("initial far tile");

        let mut updates = Vec::with_capacity(MEMBER_COUNT - 2);
        for offset_index in 0..112 {
            let distance = (offset_index + 1) as f64;
            let left = scene
                .node_index(&format!("member-{:03}", 2 + offset_index * 2))
                .expect("left member");
            let right = scene
                .node_index(&format!("member-{:03}", 3 + offset_index * 2))
                .expect("right member");
            updates.push((left, Point::new(TARGET_X - distance, TARGET_Y)));
            updates.push((right, Point::new(TARGET_X + distance, TARGET_Y)));
        }
        scene.update_positions(&updates).expect("position update");

        let updated_view = projection
            .aggregate_view(&scene, &never)
            .expect("updated view")
            .expect("overview aggregate view");
        let updated_target = updated_view
            .representation_by_key(&target_key)
            .expect("updated target representation");
        assert_eq!(updated_target.count(), MEMBER_COUNT);
        assert_eq!(updated_target.center_world, target_center);
        assert!(aggregate_radius_logical(updated_target.count()) > initial_radius);
        let updated_edge = updated_view
            .aggregate_edges
            .iter()
            .find(|edge| edge.member_link_indices.contains(&link))
            .expect("updated aggregate edge");
        assert_eq!(updated_edge.target_key, target_key);
        assert_eq!(updated_edge.target_center, target_center);
        drop(updated_view);

        let updated_arrow_key = projection.tile_key(&scene, arrow_tile);
        let updated_arrow =
            rasterize_tile(&scene, &projection, arrow_tile, &never).expect("updated arrow tile");
        let differing_pixels = initial_arrow
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(updated_arrow.rgba.as_chunks::<4>().0.iter())
            .filter(|(before, after)| before != after)
            .count();
        assert!(
            differing_pixels > 0,
            "dpi {dpi}: target radius growth must move visible arrow pixels into the boundary tile"
        );
        assert_ne!(
            initial_arrow_key, updated_arrow_key,
            "dpi {dpi}: changed arrow pixels require a distinct tile key"
        );

        assert_eq!(
            projection.tile_key(&scene, far_tile),
            initial_far_key,
            "dpi {dpi}: tiles away from the arrow must retain their key"
        );
        assert_eq!(
            rasterize_tile(&scene, &projection, far_tile, &never)
                .expect("updated far tile")
                .rgba,
            initial_far.rgba,
            "dpi {dpi}: tiles away from the arrow must keep identical pixels"
        );
    }
}

#[test]
fn labels_metrics_and_jsonl_contract() {
    let scene = variant_scene();
    let never = || false;
    let viewport = Viewport::new(904.0, 820.0, 1.0).expect("viewport");
    let camera = Camera::new(Point::new(0.0, -40.0), 1.0).expect("camera");
    let projection = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &never,
    )
    .expect("projection");

    assert_eq!(LABEL_BUDGET_80.base_budget, 80);
    assert_eq!(LABEL_BUDGET_180.base_budget, 180);
    assert_eq!(LABEL_BUDGET_400.base_budget, 400);
    assert_eq!(LABEL_BUDGET_650.base_budget, 650);

    let layout = layout_labels(&scene, &projection, Some("n-core"), LABEL_BUDGET_80);
    assert!(!layout.labels.is_empty());
    assert_eq!(layout.labels[0].node_id, "n-core");
    assert_eq!(layout.labels[0].text, "核心节点甲");
    assert_eq!(layout.stats.actual, layout.labels.len());
    assert_eq!(layout.stats.base_budget, 80);
    assert_eq!(layout.stats.effective_budget, 80);
    for left in 0..layout.labels.len() {
        for right in left + 1..layout.labels.len() {
            assert!(
                !layout.labels[left]
                    .rect_logical
                    .intersects(layout.labels[right].rect_logical),
                "labels must not overlap"
            );
        }
    }
    let priorities: Vec<_> = layout.labels.iter().map(|label| label.priority).collect();
    assert!(priorities.windows(2).all(|pair| pair[0] <= pair[1]));

    let one_label = LabelBudget::with_effective_budget(LabelBudgetTier::Compact, 1);
    let focused = layout_labels(&scene, &projection, Some("n-core"), one_label);
    assert_eq!(focused.labels.len(), 1);
    assert_eq!(focused.labels[0].node_id, "n-core");
    assert!(focused.stats.skipped_budget >= 1);

    let scaled = LabelBudget::scaled(LabelBudgetTier::Full, 904.0 * 820.0);
    assert_eq!(scaled.effective_budget, 650);
    assert!((scaled.area_scale - 1.0).abs() < 1e-9);

    let coord = projection.visible_tiles()[0];
    let mut cache = TileCache::new();
    let cached = cache
        .get_or_rasterize(&scene, &projection, coord, &never)
        .expect("cached raster");
    let raster_stats = cached.raster_stats.clone().expect("miss stats");
    let metrics = RenderMetrics::new(&projection, raster_stats, Some(&layout), Some(&cache));
    let value = serde_json::to_value(&metrics).expect("metrics serialize");
    assert_eq!(value["projection"]["detail_level"], "Detailed");
    assert_eq!(value["labels"]["effective_budget"], 80);
    assert_eq!(value["label_budget"], 80);
    assert_eq!(value["label_count"], layout.labels.len());
    assert_eq!(
        value["cache"]["limit_bytes"],
        DEFAULT_TILE_CACHE_LIMIT_BYTES as u64
    );
    assert!(value["raster"]["tiles"].as_u64().unwrap() >= 1);
    assert!(serde_json::to_string(&metrics).is_ok());
}

#[test]
fn datacom_outline_tier_preserves_facts_and_drives_shapes_ports_and_picks() {
    let cases = [
        ("router", "router", None, Tier::Core),
        ("ar", "ar", None, Tier::Core),
        ("switch", "switch", None, Tier::Aggregation),
        ("s-switch", "s_switch", None, Tier::Aggregation),
        ("ce-switch", "ce_switch", None, Tier::Aggregation),
        ("firewall", "firewall", None, Tier::Aggregation),
        ("server", "server", None, Tier::Aggregation),
        ("wlan", "wlan", None, Tier::Access),
        ("ac", "ac", None, Tier::Access),
        ("ap", "ap", None, Tier::Access),
        ("cloud", "cloud", None, Tier::Access),
        ("unknown-word", "unknown-word", None, Tier::Unknown),
        (
            "explicit-router",
            "router",
            Some(Tier::Access),
            Tier::Access,
        ),
    ];
    let nodes: Vec<_> = cases
        .iter()
        .enumerate()
        .map(|(index, (id, device_type, tier, _))| {
            let mut node = json!({
                "id": id,
                "name": id,
                "status": "up",
                "layers": ["physical", "l2", "l3"],
                "position": {
                    "x": index as f64 * 2000.0,
                    "y": (index % 2) as f64 * 2000.0
                },
                "extensions": {
                    "cn.easytopo.datacom": {"device_type": device_type}
                }
            });
            if let Some(tier) = tier {
                node["tier"] = json!(tier.as_str());
            }
            node
        })
        .collect();
    let payload = json!({
        "schema_version": "1.0",
        "network_id": "datacom-outline-semantics",
        "name": "Datacom Outline Semantics",
        "groups": [],
        "nodes": nodes,
        "ports": [
            {"id": "router-p0", "node_id": "router", "name": "P0", "status": "up"},
            {"id": "router-p1", "node_id": "router", "name": "P1", "status": "up"},
            {"id": "router-p2", "node_id": "router", "name": "P2", "status": "up"}
        ],
        "links": []
    });
    let package = validate_json(&payload.to_string());
    let positions: Vec<Point> = package
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.expect("explicit position"))
        .collect();
    let never = || false;
    let scene = Scene::from_validated(&package, &positions, &never).expect("outline scene");

    for (index, (id, _, explicit_tier, outline_tier)) in cases.iter().enumerate() {
        let node_index = scene.node_index(id).expect("known node");
        assert_eq!(node_index as usize, index);
        assert_eq!(
            scene.snapshot().nodes[index].tier,
            explicit_tier.unwrap_or(Tier::Unknown),
            "{id} snapshot tier must stay factual"
        );
        assert_eq!(scene.node_outline_tier(node_index), *outline_tier, "{id}");
    }

    let router = scene.node_index("router").expect("router");
    let router_position = scene.node_position(router).expect("router position");
    let detailed = Projection::new(
        &scene,
        Camera::new(router_position, 1.0).expect("camera"),
        Viewport::new(600.0, 400.0, 1.0).expect("viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("detailed projection");
    let radius = 16.0;
    let vertex_offset = Point::new(0.866_025_403_8 * radius, -0.5 * radius);
    let router_pointer = detailed.world_to_logical(Point::new(
        router_position.x + vertex_offset.x,
        router_position.y + vertex_offset.y,
    ));
    match pick_at(&scene, &detailed, router_pointer, 0.0).expect("router pick") {
        PickHit::Node(hit) => {
            assert_eq!(hit.node_id, "router");
            assert_eq!(hit.tier, Tier::Unknown, "pick tier remains snapshot fact");
        }
        other => panic!("expected router node pick, got {other:?}"),
    }

    let unknown = scene.node_index("unknown-word").expect("unknown word");
    let unknown_position = scene.node_position(unknown).expect("unknown position");
    let unknown_pointer = detailed.world_to_logical(Point::new(
        unknown_position.x + vertex_offset.x,
        unknown_position.y + vertex_offset.y,
    ));
    assert!(
        pick_at(&scene, &detailed, unknown_pointer, 0.0).is_none(),
        "unknown declared words must remain diamonds"
    );

    let overview = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 0.0), 0.1).expect("overview camera"),
        Viewport::new(1600.0, 900.0, 1.0).expect("overview viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("overview projection");
    let overview_offset = Point::new(0.866_025_403_8 * 4.5 / 0.1, -0.5 * 4.5 / 0.1);
    let overview_router_pointer = overview.world_to_logical(Point::new(
        router_position.x + overview_offset.x,
        router_position.y + overview_offset.y,
    ));
    match pick_at(&scene, &overview, overview_router_pointer, 0.0).expect("overview pick") {
        PickHit::Node(hit) => {
            assert_eq!(hit.node_id, "router");
            assert_eq!(hit.tier, Tier::Unknown);
        }
        other => panic!("expected overview router node pick, got {other:?}"),
    }
    let overview_unknown_pointer = overview.world_to_logical(Point::new(
        unknown_position.x + overview_offset.x,
        unknown_position.y + overview_offset.y,
    ));
    assert!(
        pick_at(&scene, &overview, overview_unknown_pointer, 0.0).is_none(),
        "overview hits must use the same outline selector"
    );

    let inspection = Projection::new(
        &scene,
        Camera::new(router_position, 2.0).expect("inspection camera"),
        Viewport::new(600.0, 400.0, 1.0).expect("inspection viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("inspection projection");
    let router_logical = inspection.world_to_logical(router_position);
    let port_angle = std::f64::consts::FRAC_PI_6;
    let port_pointer = LogicalPoint::new(
        router_logical.x + port_angle.cos() * 32.0,
        router_logical.y + port_angle.sin() * 32.0,
    );
    match pick_at(&scene, &inspection, port_pointer, 0.0).expect("port pick") {
        PickHit::Port(hit) => assert_eq!(hit.port_id, "router-p1"),
        other => panic!("expected router port on hex boundary, got {other:?}"),
    }

    let selected_radius = 21.0;
    for hovered in [false, true] {
        let radius = if hovered { 19.5 } else { selected_radius };
        let angle = -std::f64::consts::FRAC_PI_6;
        let offset = Point::new(angle.cos() * radius, angle.sin() * radius);

        let mut router_config = ProjectionConfig::default();
        if hovered {
            router_config.hovered_node = Some("router".to_owned());
        } else {
            router_config.selected_nodes.push("router".to_owned());
        }
        let router_projection = Projection::new(
            &scene,
            Camera::new(router_position, 1.0).expect("router camera"),
            Viewport::new(420.0, 420.0, 1.0).expect("router viewport"),
            router_config,
            &never,
        )
        .expect("router overlay projection");
        let router_region = router_projection
            .visible_tile_region()
            .expect("router visible region");
        let router_overlay = rasterize_overlay(&scene, &router_projection, router_region, &never)
            .expect("router overlay");
        let router_outline_point =
            Point::new(router_position.x + offset.x, router_position.y + offset.y);
        assert!(
            overlay_has_alpha_near(&router_overlay, &router_projection, router_outline_point),
            "hovered={hovered}: router outline must use hexagon geometry"
        );

        let mut unknown_config = ProjectionConfig::default();
        if hovered {
            unknown_config.hovered_node = Some("unknown-word".to_owned());
        } else {
            unknown_config
                .selected_nodes
                .push("unknown-word".to_owned());
        }
        let unknown_projection = Projection::new(
            &scene,
            Camera::new(unknown_position, 1.0).expect("unknown camera"),
            Viewport::new(420.0, 420.0, 1.0).expect("unknown viewport"),
            unknown_config,
            &never,
        )
        .expect("unknown overlay projection");
        let unknown_region = unknown_projection
            .visible_tile_region()
            .expect("unknown visible region");
        let unknown_overlay =
            rasterize_overlay(&scene, &unknown_projection, unknown_region, &never)
                .expect("unknown overlay");
        let unknown_outline_point =
            Point::new(unknown_position.x + offset.x, unknown_position.y + offset.y);
        assert!(
            !overlay_has_alpha_near(&unknown_overlay, &unknown_projection, unknown_outline_point),
            "hovered={hovered}: unknown device outline must stay a diamond"
        );
    }
}

#[test]
fn declared_long_horizontal_links_route_around_nodes_and_update_incrementally() {
    let payload = json!({
        "schema_version": "1.0",
        "network_id": "long-horizontal-routing",
        "name": "Long Horizontal Routing",
        "groups": [],
        "nodes": [
            {"id": "leaf-0", "name": "Leaf 0", "tier": "access", "status": "up", "layers": ["physical", "l2", "l3"], "position": {"x": -315, "y": 256}},
            {"id": "leaf-1", "name": "Leaf 1", "tier": "access", "status": "up", "layers": ["physical", "l2", "l3"], "position": {"x": -105, "y": 256}},
            {"id": "leaf-2", "name": "Leaf 2", "tier": "access", "status": "up", "layers": ["physical", "l2", "l3"], "position": {"x": 105, "y": 256}},
            {"id": "leaf-3", "name": "Leaf 3", "tier": "access", "status": "up", "layers": ["physical", "l2", "l3"], "position": {"x": 315, "y": 256}}
        ],
        "ports": [
            {"id": "leaf-0-p0", "node_id": "leaf-0", "name": "P0", "status": "up"},
            {"id": "leaf-0-p1", "node_id": "leaf-0", "name": "P1", "status": "up"},
            {"id": "leaf-1-p0", "node_id": "leaf-1", "name": "P0", "status": "up"},
            {"id": "leaf-2-p0", "node_id": "leaf-2", "name": "P0", "status": "up"},
            {"id": "leaf-2-p1", "node_id": "leaf-2", "name": "P1", "status": "up"},
            {"id": "leaf-3-p0", "node_id": "leaf-3", "name": "P0", "status": "up"},
            {"id": "leaf-3-p1", "node_id": "leaf-3", "name": "P1", "status": "up"},
            {"id": "leaf-3-p2", "node_id": "leaf-3", "name": "P2", "status": "up"}
        ],
        "links": [
            {
                "id": "overlay-left",
                "name": "Overlay Left",
                "layer": "l3",
                "source_port": "leaf-0-p0",
                "target_port": "leaf-2-p0",
                "direction": "forward",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"kind": "vxlan", "plane": "overlay"}}
            },
            {
                "id": "overlay-right",
                "name": "Overlay Right",
                "layer": "l3",
                "source_port": "leaf-1-p0",
                "target_port": "leaf-3-p0",
                "direction": "forward",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"kind": "vxlan", "plane": "overlay"}}
            },
            {
                "id": "peer-physical",
                "name": "Peer Physical",
                "layer": "physical",
                "source_port": "leaf-2-p1",
                "target_port": "leaf-3-p1",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"kind": "interconnect", "plane": "underlay"}}
            },
            {
                "id": "physical-overlay",
                "name": "Physical Overlay Declaration",
                "layer": "physical",
                "source_port": "leaf-0-p1",
                "target_port": "leaf-3-p2",
                "direction": "forward",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
            }
        ]
    });
    let package = validate_json(&payload.to_string());
    let initial_positions: Vec<Point> = package
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.expect("explicit position"))
        .collect();
    let never = || false;
    let mut scene =
        Scene::from_validated(&package, &initial_positions, &never).expect("routing scene");

    assert_eq!(scene.snapshot().links.len(), 4);
    let left_index = scene.link_index("overlay-left").expect("left link");
    let right_index = scene.link_index("overlay-right").expect("right link");
    let physical_index = scene.link_index("peer-physical").expect("physical link");
    let physical_overlay_index = scene
        .link_index("physical-overlay")
        .expect("physical overlay link");
    let left_geometry = scene
        .link_geometry(left_index)
        .expect("left geometry")
        .clone();
    let right_geometry = scene
        .link_geometry(right_index)
        .expect("right geometry")
        .clone();
    let physical_geometry = scene
        .link_geometry(physical_index)
        .expect("physical geometry");
    let physical_overlay_geometry = scene
        .link_geometry(physical_overlay_index)
        .expect("physical overlay geometry");

    assert_eq!(left_geometry.points.len(), 4);
    assert_eq!(right_geometry.points.len(), 4);
    assert_eq!(
        physical_overlay_geometry.points.len(),
        2,
        "physical declarations must keep nominal straight geometry"
    );
    assert!(left_geometry.bounds.height() >= 40.0);
    assert!(right_geometry.bounds.height() >= 40.0);
    assert!(
        (left_geometry.points[1].y - right_geometry.points[1].y).abs() >= 40.0,
        "overlapping spans must occupy distinct lanes"
    );
    assert_eq!(physical_geometry.points.len(), 2);

    for (geometry, endpoint_ids) in [
        (&left_geometry, ["leaf-0", "leaf-2"]),
        (&right_geometry, ["leaf-1", "leaf-3"]),
    ] {
        let source = scene
            .node_position(geometry.source_node)
            .expect("source position");
        let target = scene
            .node_position(geometry.target_node)
            .expect("target position");
        assert_eq!(geometry.points.first().copied(), Some(source));
        assert_eq!(geometry.points.last().copied(), Some(target));
        assert_eq!(
            scene.snapshot().nodes[geometry.source_node as usize].id,
            endpoint_ids[0]
        );
        assert_eq!(
            scene.snapshot().nodes[geometry.target_node as usize].id,
            endpoint_ids[1]
        );
        let direction = if target.x >= source.x { 1.0 } else { -1.0 };
        assert!((geometry.points[1].x - (source.x + direction * 16.0)).abs() <= f64::EPSILON);
        assert!((geometry.points[2].x - (target.x - direction * 16.0)).abs() <= f64::EPSILON);
        assert!((geometry.points[1].y - geometry.points[2].y).abs() <= f64::EPSILON);
        let min_x = source.x.min(target.x);
        let max_x = source.x.max(target.x);
        for node_index in 0..scene.node_count() {
            if node_index as u32 == geometry.source_node
                || node_index as u32 == geometry.target_node
            {
                continue;
            }
            let position = scene
                .node_position(node_index as u32)
                .expect("candidate position");
            if position.x < min_x || position.x > max_x {
                continue;
            }
            assert!(
                point_to_polyline_distance(position, &geometry.points) >= 40.0,
                "routed link {} must clear intermediate node {node_index}",
                scene.snapshot().links[geometry.link_index as usize].id
            );
        }
    }

    let detailed = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 256.0), 1.0).expect("detailed camera"),
        Viewport::new(900.0, 600.0, 1.0).expect("detailed viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("detailed projection");
    let left_shelf_world = Point::new(
        (left_geometry.points[1].x + left_geometry.points[2].x) * 0.5,
        left_geometry.points[1].y,
    );
    let right_shelf_world = Point::new(
        (right_geometry.points[1].x + right_geometry.points[2].x) * 0.5,
        right_geometry.points[1].y,
    );
    match pick_at(
        &scene,
        &detailed,
        detailed.world_to_logical(left_shelf_world),
        5.0,
    )
    .expect("left route hit")
    {
        PickHit::Link(hit) => {
            assert_eq!(hit.link_id, "overlay-left");
            assert_eq!(hit.member_link_ids, vec!["overlay-left"]);
        }
        other => panic!("expected routed overlay-left hit, got {other:?}"),
    }
    match pick_at(
        &scene,
        &detailed,
        detailed.world_to_logical(right_shelf_world),
        5.0,
    )
    .expect("right route hit")
    {
        PickHit::Link(hit) => assert_eq!(hit.link_id, "overlay-right"),
        other => panic!("expected routed overlay-right hit, got {other:?}"),
    }

    let reduced = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 256.0), 0.4).expect("reduced camera"),
        Viewport::new(900.0, 600.0, 1.0).expect("reduced viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("reduced projection");
    assert_eq!(reduced.detail_level(), DetailLevel::Reduced);
    match pick_at(
        &scene,
        &reduced,
        reduced.world_to_logical(left_shelf_world),
        5.0,
    )
    .expect("reduced route hit")
    {
        PickHit::Link(hit) => assert_eq!(hit.link_id, "overlay-left"),
        other => panic!("expected reduced routed link hit, got {other:?}"),
    }

    let selected_projection = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 256.0), 1.0).expect("selected camera"),
        Viewport::new(900.0, 600.0, 1.0).expect("selected viewport"),
        ProjectionConfig {
            selected_links: vec!["overlay-left".to_owned()],
            ..ProjectionConfig::default()
        },
        &never,
    )
    .expect("selected projection");
    let selected_region = selected_projection
        .visible_tile_region()
        .expect("selected region");
    let selected_overlay = rasterize_overlay(&scene, &selected_projection, selected_region, &never)
        .expect("selected overlay");
    assert!(overlay_has_alpha_near(
        &selected_overlay,
        &selected_projection,
        left_shelf_world
    ));
    assert!(!overlay_has_alpha_near(
        &selected_overlay,
        &selected_projection,
        Point::new(-105.0, 256.0)
    ));

    let leaf_one = scene.node_index("leaf-1").expect("leaf one");
    let old_left_bounds = left_geometry.bounds;
    let moved_position = Point::new(-105.0, 520.0);
    let report = scene
        .update_positions(&[(leaf_one, moved_position)])
        .expect("move obstacle away");
    assert_eq!(report.moved_links, 2);
    let new_left_geometry = scene
        .link_geometry(left_index)
        .expect("updated left geometry");
    assert_eq!(new_left_geometry.points.len(), 2);
    let expected_dirty = old_left_bounds.union(new_left_geometry.bounds);
    assert!(
        report.dirty_world_bounds.contains(&expected_dirty),
        "dirty bounds must include old and new routed geometry"
    );

    let mut updated_positions = initial_positions.clone();
    updated_positions[leaf_one as usize] = moved_position;
    let rebuilt =
        Scene::from_validated(&package, &updated_positions, &never).expect("rebuilt scene");
    for link_index in 0..scene.link_count() {
        assert_eq!(
            scene
                .link_geometry(link_index as u32)
                .expect("updated geometry")
                .points,
            rebuilt
                .link_geometry(link_index as u32)
                .expect("rebuilt geometry")
                .points,
            "incremental and full rebuild geometry must agree"
        );
    }

    let back_report = scene
        .update_positions(&[(leaf_one, initial_positions[leaf_one as usize])])
        .expect("move obstacle back");
    assert_eq!(back_report.moved_links, 2);
    assert_eq!(
        scene
            .link_geometry(left_index)
            .expect("restored left geometry")
            .points,
        left_geometry.points
    );
}

#[test]
fn declared_long_capwap_links_route_between_ac_and_ap_around_nodes() {
    let payload = json!({
        "schema_version": "1.0",
        "network_id": "long-capwap-routing",
        "name": "Long CAPWAP Routing",
        "groups": [],
        "nodes": [
            {
                "id": "ac",
                "name": "AC",
                "status": "up",
                "layers": ["physical", "l2", "l3"],
                "position": {"x": -315, "y": 256},
                "extensions": {"cn.easytopo.datacom": {"device_type": "ac"}}
            },
            {"id": "blocker-a", "name": "Blocker A", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": -105, "y": 256}},
            {"id": "blocker-b", "name": "Blocker B", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 105, "y": 256}},
            {
                "id": "ap",
                "name": "AP",
                "status": "up",
                "layers": ["physical", "l2", "l3"],
                "position": {"x": 315, "y": 256},
                "extensions": {"cn.easytopo.datacom": {"device_type": "ap"}}
            }
        ],
        "ports": [
            {"id": "ac-p", "node_id": "ac", "name": "P", "status": "up"},
            {"id": "ap-p", "node_id": "ap", "name": "P", "status": "up"}
        ],
        "links": [
            {
                "id": "capwap",
                "name": "CAPWAP",
                "layer": "l3",
                "source_port": "ac-p",
                "target_port": "ap-p",
                "direction": "forward",
                "status": "up",
                "extensions": {
                    "cn.easytopo.datacom": {"plane": "control", "protocol": "CAPWAP"}
                }
            }
        ]
    });
    let package = validate_json(&payload.to_string());
    let positions: Vec<Point> = package
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.expect("explicit position"))
        .collect();
    let never = || false;
    let scene = Scene::from_validated(&package, &positions, &never).expect("CAPWAP routing scene");
    let capwap_index = scene.link_index("capwap").expect("CAPWAP link");
    assert!(scene
        .datacom()
        .link(capwap_index)
        .expect("CAPWAP facts")
        .is_control_only());
    let ac = scene.node_index("ac").expect("AC node");
    let ap = scene.node_index("ap").expect("AP node");
    assert_eq!(scene.node_outline_tier(ac), Tier::Access);
    assert_eq!(scene.node_outline_tier(ap), Tier::Access);

    let geometry = scene.link_geometry(capwap_index).expect("CAPWAP geometry");
    assert_eq!(geometry.points.len(), 4);
    assert_eq!(geometry.points.first().copied(), scene.node_position(ac));
    assert_eq!(geometry.points.last().copied(), scene.node_position(ap));
    assert!((geometry.points[1].x - geometry.points[0].x).abs() >= 16.0 - f64::EPSILON);
    assert!((geometry.points[2].x - geometry.points[3].x).abs() >= 16.0 - f64::EPSILON);
    assert!((geometry.points[1].y - 256.0).abs() >= 56.0);
    for blocker in ["blocker-a", "blocker-b"] {
        let blocker = scene.node_index(blocker).expect("blocker");
        let position = scene.node_position(blocker).expect("blocker position");
        assert!(
            point_to_polyline_distance(position, &geometry.points) >= 40.0,
            "CAPWAP route must clear intermediate nodes"
        );
    }

    let projection = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 256.0), 1.0).expect("camera"),
        Viewport::new(900.0, 600.0, 1.0).expect("viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("projection");
    let shelf = Point::new(
        (geometry.points[1].x + geometry.points[2].x) * 0.5,
        geometry.points[1].y,
    );
    match pick_at(&scene, &projection, projection.world_to_logical(shelf), 5.0)
        .expect("CAPWAP route hit")
    {
        PickHit::Link(hit) => assert_eq!(hit.link_id, "capwap"),
        other => panic!("expected routed CAPWAP pick, got {other:?}"),
    }
}

#[test]
fn horizontal_routing_falls_back_safely_for_extreme_spans_and_dense_semantics() {
    let extreme_payload = json!({
        "schema_version": "1.0",
        "network_id": "extreme-horizontal-routing",
        "name": "Extreme Horizontal Routing",
        "groups": [],
        "nodes": [
            {
                "id": "left",
                "name": "Left",
                "tier": "access",
                "status": "up",
                "layers": ["physical", "l3"],
                "position": {"x": -10_000_000, "y": 0}
            },
            {
                "id": "blocker",
                "name": "Blocker",
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "position": {"x": 0, "y": 200}
            },
            {
                "id": "right",
                "name": "Right",
                "tier": "access",
                "status": "up",
                "layers": ["physical", "l3"],
                "position": {"x": 10_000_000, "y": 0}
            }
        ],
        "ports": [
            {"id": "left-p", "node_id": "left", "name": "P", "status": "up"},
            {"id": "right-p", "node_id": "right", "name": "P", "status": "up"}
        ],
        "links": [
            {
                "id": "extreme-overlay",
                "name": "Extreme Overlay",
                "layer": "l3",
                "source_port": "left-p",
                "target_port": "right-p",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
            }
        ]
    });
    let extreme_package = validate_json(&extreme_payload.to_string());
    let extreme_positions: Vec<Point> = extreme_package
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.expect("explicit position"))
        .collect();
    let never = || false;
    let mut extreme_scene =
        Scene::from_validated(&extreme_package, &extreme_positions, &never).expect("extreme scene");
    let extreme_link = extreme_scene
        .link_index("extreme-overlay")
        .expect("extreme link");
    assert_eq!(
        extreme_scene
            .link_geometry(extreme_link)
            .expect("extreme geometry")
            .points,
        vec![
            Point::new(-10_000_000.0, 0.0),
            Point::new(10_000_000.0, 0.0)
        ]
    );
    let projection = Projection::new(
        &extreme_scene,
        Camera::new(Point::new(0.0, 0.0), 1.0).expect("camera"),
        Viewport::new(900.0, 600.0, 1.0).expect("viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("extreme projection");
    match pick_at(
        &extreme_scene,
        &projection,
        projection.world_to_logical(Point::new(0.0, 0.0)),
        5.0,
    )
    .expect("nominal extreme pick")
    {
        PickHit::Link(hit) => assert_eq!(hit.link_id, "extreme-overlay"),
        other => panic!("expected nominal extreme link pick, got {other:?}"),
    }
    let blocker = extreme_scene.node_index("blocker").expect("blocker");
    let report = extreme_scene
        .update_positions(&[(blocker, Point::new(0.0, 0.0))])
        .expect("move blocker");
    assert_eq!(report.moved_nodes, 1);
    assert_eq!(report.moved_links, 0);
    assert_eq!(
        extreme_scene
            .link_geometry(extreme_link)
            .expect("extreme geometry")
            .points
            .len(),
        2
    );

    let pair_count = 5_000usize;
    let mut nodes = Vec::with_capacity(pair_count * 2 + 1);
    let mut ports = Vec::with_capacity(pair_count * 2);
    let mut links = Vec::with_capacity(pair_count * 2);
    for index in 0..pair_count {
        let y = index as f64 * 80.0;
        let left_id = format!("left-{index:04}");
        let right_id = format!("right-{index:04}");
        let left_port = format!("{left_id}-p");
        let right_port = format!("{right_id}-p");
        nodes.push(json!({
            "id": left_id,
            "name": left_id,
            "tier": "access",
            "status": "up",
            "layers": ["physical", "l3"],
            "position": {"x": -1000, "y": y}
        }));
        nodes.push(json!({
            "id": right_id,
            "name": right_id,
            "tier": "access",
            "status": "up",
            "layers": ["physical", "l3"],
            "position": {"x": 1000, "y": y}
        }));
        ports.push(json!({
            "id": left_port,
            "node_id": left_id,
            "name": "P",
            "status": "up"
        }));
        ports.push(json!({
            "id": right_port,
            "node_id": right_id,
            "name": "P",
            "status": "up"
        }));
        links.push(json!({
            "id": format!("semantic-{index:04}a"),
            "name": "Semantic A",
            "layer": "l3",
            "source_port": left_port,
            "target_port": right_port,
            "direction": "forward",
            "status": "up",
            "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
        }));
        links.push(json!({
            "id": format!("semantic-{index:04}b"),
            "name": "Semantic B",
            "layer": "l3",
            "source_port": left_port,
            "target_port": right_port,
            "direction": "both",
            "status": "up",
            "extensions": {"cn.easytopo.datacom": {"plane": "control"}}
        }));
    }
    nodes.push(json!({
        "id": "dense-blocker",
        "name": "Dense Blocker",
        "tier": "access",
        "status": "up",
        "layers": ["physical"],
        "position": {"x": 0, "y": 0}
    }));
    let dense_payload = json!({
        "schema_version": "1.0",
        "network_id": "dense-horizontal-routing",
        "name": "Dense Horizontal Routing",
        "groups": [],
        "nodes": nodes,
        "ports": ports,
        "links": links
    });
    let dense_package = validate_json(&dense_payload.to_string());
    let dense_positions: Vec<Point> = dense_package
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.expect("explicit position"))
        .collect();
    let mut dense_scene =
        Scene::from_validated(&dense_package, &dense_positions, &never).expect("dense scene");
    assert_eq!(dense_scene.link_count(), pair_count * 2);
    for link_index in 0..dense_scene.link_count() {
        assert_eq!(
            dense_scene
                .link_geometry(link_index as u32)
                .expect("dense geometry")
                .points
                .len(),
            33,
            "dense semantic graphs must keep nominal parallel curves"
        );
    }
    let dense_projection = Projection::new(
        &dense_scene,
        Camera::new(Point::new(0.0, 80.0), 1.0).expect("dense camera"),
        Viewport::new(900.0, 600.0, 1.0).expect("dense viewport"),
        ProjectionConfig::default(),
        &never,
    )
    .expect("dense projection");
    match pick_at(
        &dense_scene,
        &dense_projection,
        dense_projection.world_to_logical(Point::new(0.0, 80.0)),
        5.0,
    )
    .expect("dense nominal pick")
    {
        PickHit::Link(hit) => assert!(hit.link_id.starts_with("semantic-0001")),
        other => panic!("expected dense nominal link pick, got {other:?}"),
    }
    let dense_blocker = dense_scene
        .node_index("dense-blocker")
        .expect("dense blocker");
    let report = dense_scene
        .update_positions(&[(dense_blocker, Point::new(0.0, 80.0))])
        .expect("move dense blocker");
    assert_eq!(report.moved_nodes, 1);
    assert_eq!(report.moved_links, 0);
}

#[test]
fn snapshot_digest_tracks_declared_datacom_semantics() {
    let make_scene =
        |device_type: Option<&str>, topology: Option<&str>, link_plane: Option<&str>| {
            let mut node = json!({
                "id": "n1",
                "name": "Node 1",
                "status": "up",
                "layers": ["physical", "l3"],
                "position": {"x": 0, "y": 0}
            });
            if let Some(device_type) = device_type {
                node["extensions"] = json!({
                    "cn.easytopo.datacom": {"device_type": device_type}
                });
            }
            let mut link = json!({
                "id": "l1",
                "name": "Link 1",
                "layer": "l3",
                "source_port": "p1",
                "target_port": "p2",
                "direction": "forward",
                "status": "up"
            });
            if let Some(plane) = link_plane {
                link["extensions"] = json!({
                    "cn.easytopo.datacom": {"plane": plane}
                });
            }
            let mut payload = json!({
                "schema_version": "1.0",
                "network_id": "digest-semantics",
                "name": "Digest Semantics",
                "groups": [],
                "nodes": [
                    node,
                    {
                        "id": "n2",
                        "name": "Node 2",
                        "tier": "access",
                        "status": "up",
                        "layers": ["physical", "l3"],
                        "position": {"x": 400, "y": 0}
                    }
                ],
                "ports": [
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"},
                    {"id": "p2", "node_id": "n2", "name": "P2", "status": "up"}
                ],
                "links": [link]
            });
            if let Some(topology) = topology {
                payload["extensions"] = json!({
                    "cn.easytopo.datacom": {"topology": topology}
                });
            }
            let package = validate_json(&payload.to_string());
            let positions = vec![Point::new(0.0, 0.0), Point::new(400.0, 0.0)];
            let never = || false;
            Scene::from_validated(&package, &positions, &never).expect("digest scene")
        };

    let plain = make_scene(None, None, None);
    let router = make_scene(Some("router"), None, None);
    let switch = make_scene(Some("switch"), None, None);
    let clos = make_scene(None, Some("clos"), None);
    let overlay = make_scene(None, None, Some("overlay"));
    let control = make_scene(None, None, Some("control"));

    assert!(!plain.datacom().has_data());
    for scene in [&router, &switch, &clos, &overlay, &control] {
        assert!(scene.datacom().has_data());
        assert_eq!(
            scene.snapshot_digest(),
            scene.metadata().snapshot_generation
        );
    }
    let digests: BTreeSet<u64> = [
        plain.snapshot_digest(),
        router.snapshot_digest(),
        switch.snapshot_digest(),
        clos.snapshot_digest(),
        overlay.snapshot_digest(),
        control.snapshot_digest(),
    ]
    .into_iter()
    .collect();
    assert_eq!(
        digests.len(),
        6,
        "datacom declarations must not alias cache keys"
    );
    assert_eq!(
        router.snapshot().nodes[0].tier,
        Tier::Unknown,
        "semantic digesting does not rewrite snapshot facts"
    );
    assert_eq!(
        router.node_outline_tier(router.node_index("n1").expect("n1")),
        Tier::Core
    );
}
