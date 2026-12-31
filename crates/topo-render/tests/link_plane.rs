use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Value};
use topo_core::{
    validate_bytes, Direction, LayerMask, Limits, LinkIndex, NodeIndex, Point, Status,
    ValidatedPackage,
};
use topo_render::{
    pick_at, pick_candidates, rasterize_full, rasterize_overlay, rasterize_tile_with_stats,
    AggregateView, CacheStatus, Camera, DetailLevel, PickHit, Projection, ProjectionConfig,
    RasterStats, RenderError, Scene, TileCache, TileCoord, TileRegion, Viewport, TILE_SIZE,
};

fn validated_package_from_json(value: Value) -> ValidatedPackage {
    let bytes = serde_json::to_vec(&value).expect("fixture serializes");
    let never = || false;
    validate_bytes(&bytes, &Limits::default(), &never).expect("fixture validates")
}

fn scene_with_positions(package: &ValidatedPackage, positions: &[Point]) -> Scene {
    let never = || false;
    Scene::from_validated(package, positions, &never).expect("fixture scene builds")
}

fn scene_from_json(value: Value) -> Scene {
    let package = validated_package_from_json(value);
    let positions: Vec<Point> = package
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.expect("fixture node has a position"))
        .collect();
    scene_with_positions(&package, &positions)
}

fn projection_config(
    layers: LayerMask,
    link_plane: Option<&str>,
    folded_groups: Vec<String>,
) -> ProjectionConfig {
    ProjectionConfig {
        layers,
        link_plane: link_plane.map(str::to_owned),
        folded_groups,
        ..ProjectionConfig::default()
    }
}

fn all_layers() -> LayerMask {
    ProjectionConfig::default().layers
}

fn overview_projection(scene: &Scene, config: ProjectionConfig) -> Projection {
    let never = || false;
    Projection::new(
        scene,
        Camera::new(Point::new(0.0, 100.0), 0.05).expect("overview camera"),
        Viewport::new(1200.0, 800.0, 1.0).expect("overview viewport"),
        config,
        &never,
    )
    .expect("overview projection builds")
}

fn plane_filter_scene() -> Scene {
    scene_from_json(json!({
        "schema_version": "1.0",
        "network_id": "plane-filter",
        "name": "Plane Filter",
        "groups": [],
        "nodes": [
            {
                "id": "left",
                "name": "Left",
                "tier": "access",
                "status": "up",
                "layers": ["physical", "l2", "l3"],
                "position": {"x": -400, "y": 0}
            },
            {
                "id": "right",
                "name": "Right",
                "tier": "access",
                "status": "up",
                "layers": ["physical", "l2", "l3"],
                "position": {"x": 400, "y": 0}
            },
            {
                "id": "l2-only",
                "name": "L2 Only",
                "tier": "access",
                "status": "up",
                "layers": ["l2"],
                "position": {"x": 400, "y": 200}
            }
        ],
        "ports": [
            {"id": "left-p", "node_id": "left", "name": "Left P", "status": "up"},
            {"id": "right-p", "node_id": "right", "name": "Right P", "status": "up"},
            {"id": "l2-p", "node_id": "l2-only", "name": "L2 P", "status": "up"}
        ],
        "links": [
            {
                "id": "underlay",
                "name": "Underlay",
                "layer": "physical",
                "source_port": "left-p",
                "target_port": "right-p",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "underlay"}}
            },
            {
                "id": "overlay-l2",
                "name": "Overlay L2",
                "layer": "l2",
                "source_port": "left-p",
                "target_port": "right-p",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
            },
            {
                "id": "overlay-l3",
                "name": "Overlay L3",
                "layer": "l3",
                "source_port": "left-p",
                "target_port": "right-p",
                "direction": "both",
                "status": "degraded",
                "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
            },
            {
                "id": "overlay-physical-visible",
                "name": "Overlay Physical Visible",
                "layer": "physical",
                "source_port": "left-p",
                "target_port": "right-p",
                "direction": "both",
                "status": "down",
                "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
            },
            {
                "id": "overlay-l2-endpoint",
                "name": "Overlay L2 Endpoint",
                "layer": "l2",
                "source_port": "left-p",
                "target_port": "l2-p",
                "direction": "both",
                "status": "unknown",
                "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
            },
            {
                "id": "control-alias",
                "name": "Control Alias",
                "layer": "l3",
                "source_port": "left-p",
                "target_port": "right-p",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "控制平面"}}
            },
            {
                "id": "unknown-plane",
                "name": "Unknown Plane",
                "layer": "l2",
                "source_port": "left-p",
                "target_port": "right-p",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "unknown"}}
            },
            {
                "id": "undeclared",
                "name": "Undeclared",
                "layer": "physical",
                "source_port": "left-p",
                "target_port": "right-p",
                "direction": "both",
                "status": "up"
            },
            {
                "id": "custom-plane",
                "name": "Custom Plane",
                "layer": "l3",
                "source_port": "left-p",
                "target_port": "right-p",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "campus_backbone"}}
            }
        ]
    }))
}

fn hidden_selection_scene() -> Scene {
    fn lane_nodes(prefix: &str, y: i64) -> Value {
        json!([
            {
                "id": format!("{prefix}-left"),
                "name": format!("{prefix} Left"),
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "position": {"x": 100, "y": y}
            },
            {
                "id": format!("{prefix}-right"),
                "name": format!("{prefix} Right"),
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "position": {"x": 240, "y": y}
            }
        ])
    }

    let mut nodes = Vec::new();
    nodes.extend(lane_nodes("under", 0).as_array().expect("array").clone());
    nodes.extend(
        lane_nodes("selected", 120)
            .as_array()
            .expect("array")
            .clone(),
    );
    nodes.extend(
        lane_nodes("hovered", 240)
            .as_array()
            .expect("array")
            .clone(),
    );
    let ports: Vec<Value> = ["under", "selected", "hovered"]
        .into_iter()
        .flat_map(|prefix| {
            [
                json!({
                    "id": format!("{prefix}-left-p"),
                    "node_id": format!("{prefix}-left"),
                    "name": "Left P",
                    "status": "up"
                }),
                json!({
                    "id": format!("{prefix}-right-p"),
                    "node_id": format!("{prefix}-right"),
                    "name": "Right P",
                    "status": "up"
                }),
            ]
        })
        .collect();
    scene_from_json(json!({
        "schema_version": "1.0",
        "network_id": "hidden-selection",
        "name": "Hidden Selection",
        "groups": [],
        "nodes": nodes,
        "ports": ports,
        "links": [
            {
                "id": "under",
                "name": "Under",
                "layer": "physical",
                "source_port": "under-left-p",
                "target_port": "under-right-p",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "underlay"}}
            },
            {
                "id": "selected-over",
                "name": "Selected Overlay",
                "layer": "physical",
                "source_port": "selected-left-p",
                "target_port": "selected-right-p",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
            },
            {
                "id": "hovered-over",
                "name": "Hovered Overlay",
                "layer": "physical",
                "source_port": "hovered-left-p",
                "target_port": "hovered-right-p",
                "direction": "both",
                "status": "degraded",
                "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
            }
        ]
    }))
}

fn parallel_plane_scene() -> Scene {
    let mut ports = Vec::new();
    for index in 0..7 {
        ports.push(json!({
            "id": format!("left-p-{index}"),
            "node_id": "left-node",
            "name": format!("L{index}"),
            "status": "up"
        }));
        ports.push(json!({
            "id": format!("right-p-{index}"),
            "node_id": "right-node",
            "name": format!("R{index}"),
            "status": "up"
        }));
    }
    let mut links = Vec::new();
    let specs = [
        ("under-a", Some("underlay"), "up", 0),
        ("under-b", Some("underlay"), "down", 1),
        ("over-a", Some("overlay"), "degraded", 2),
        ("control-a", Some("控制"), "up", 3),
        ("unknown-a", Some("unknown"), "up", 4),
        ("undeclared", None, "up", 5),
        ("custom-a", Some("custom_plane"), "up", 6),
    ];
    for (id, plane, status, index) in specs {
        let mut link = json!({
            "id": id,
            "name": id,
            "layer": "physical",
            "source_port": format!("left-p-{index}"),
            "target_port": format!("right-p-{index}"),
            "direction": "both",
            "status": status
        });
        if let Some(plane) = plane {
            link["extensions"] = json!({"cn.easytopo.datacom": {"plane": plane}});
        }
        links.push(link);
    }
    scene_from_json(json!({
        "schema_version": "1.0",
        "network_id": "parallel-planes",
        "name": "Parallel Planes",
        "groups": [
            {"id": "left-group", "name": "Left Group"},
            {"id": "right-group", "name": "Right Group"}
        ],
        "nodes": [
            {
                "id": "left-node",
                "name": "Left Node",
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "group_id": "left-group",
                "position": {"x": -70, "y": 0}
            },
            {
                "id": "right-node",
                "name": "Right Node",
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "group_id": "right-group",
                "position": {"x": 70, "y": 0}
            }
        ],
        "ports": ports,
        "links": links
    }))
}

fn two_tile_scene() -> Scene {
    scene_from_json(json!({
        "schema_version": "1.0",
        "network_id": "plane-tiles",
        "name": "Plane Tiles",
        "groups": [],
        "nodes": [
            {
                "id": "overlay-left",
                "name": "Overlay Left",
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "position": {"x": 48, "y": 96}
            },
            {
                "id": "overlay-right",
                "name": "Overlay Right",
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "position": {"x": 198, "y": 96}
            },
            {
                "id": "under-left",
                "name": "Under Left",
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "position": {"x": 48, "y": 416}
            },
            {
                "id": "under-right",
                "name": "Under Right",
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "position": {"x": 198, "y": 416}
            }
        ],
        "ports": [
            {"id": "overlay-left-p", "node_id": "overlay-left", "name": "P", "status": "up"},
            {"id": "overlay-right-p", "node_id": "overlay-right", "name": "P", "status": "up"},
            {"id": "under-left-p", "node_id": "under-left", "name": "P", "status": "up"},
            {"id": "under-right-p", "node_id": "under-right", "name": "P", "status": "up"}
        ],
        "links": [
            {
                "id": "overlay-link",
                "name": "Overlay Link",
                "layer": "physical",
                "source_port": "overlay-left-p",
                "target_port": "overlay-right-p",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
            },
            {
                "id": "underlay-link",
                "name": "Underlay Link",
                "layer": "physical",
                "source_port": "under-left-p",
                "target_port": "under-right-p",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "underlay"}}
            }
        ]
    }))
}

fn cache_isolation_package() -> ValidatedPackage {
    validated_package_from_json(json!({
        "schema_version": "1.0",
        "network_id": "plane-cache-isolation",
        "name": "Plane Cache Isolation",
        "groups": [],
        "nodes": [
            {
                "id": "left",
                "name": "Left",
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "position": {"x": -800, "y": 0}
            },
            {
                "id": "right",
                "name": "Right",
                "tier": "access",
                "status": "up",
                "layers": ["physical"],
                "position": {"x": 800, "y": 0}
            }
        ],
        "ports": [
            {"id": "left-p", "node_id": "left", "name": "Left P", "status": "up"},
            {"id": "right-p", "node_id": "right", "name": "Right P", "status": "up"}
        ],
        "links": [
            {
                "id": "overlay-link",
                "name": "Overlay Link",
                "layer": "physical",
                "source_port": "left-p",
                "target_port": "right-p",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
            },
            {
                "id": "underlay-link",
                "name": "Underlay Link",
                "layer": "physical",
                "source_port": "left-p",
                "target_port": "right-p",
                "direction": "both",
                "status": "down",
                "extensions": {"cn.easytopo.datacom": {"plane": "underlay"}}
            }
        ]
    }))
}

fn representation_center(view: &AggregateView, node_id: &str) -> Point {
    view.representation_by_key(&format!("node:{node_id}"))
        .expect("node representation exists")
        .center_world
}

fn link_midpoint(scene: &Scene, link_id: &str) -> Point {
    let index = scene.link_index(link_id).expect("link exists");
    let geometry = scene.link_geometry(index).expect("geometry exists");
    let first = geometry.points[0];
    let last = *geometry.points.last().expect("geometry has an end");
    Point::new((first.x + last.x) * 0.5, (first.y + last.y) * 0.5)
}

fn stitch_tiles(
    scene: &Scene,
    projection: &Projection,
    region: TileRegion,
) -> (Vec<u8>, usize, RasterStats) {
    let never = || false;
    let width = region.pixel_width().expect("width fits");
    let height = region.pixel_height().expect("height fits");
    let stride = width as usize * 4;
    let mut stitched = vec![0u8; width as usize * height as usize * 4];
    let mut count = 0usize;
    let mut stats = RasterStats::default();
    for &coord in projection.visible_tiles() {
        let output =
            rasterize_tile_with_stats(scene, projection, coord, &never).expect("tile rasterizes");
        stats.merge_from(&output.stats);
        let destination_x = (coord.x - region.min.x) as usize * TILE_SIZE as usize * 4;
        let destination_y = (coord.y - region.min.y) as usize * TILE_SIZE as usize;
        for row in 0..TILE_SIZE as usize {
            let source_start = row * TILE_SIZE as usize * 4;
            let destination_start = (destination_y + row) * stride + destination_x;
            stitched[destination_start..destination_start + TILE_SIZE as usize * 4]
                .copy_from_slice(
                    &output.tile.rgba[source_start..source_start + TILE_SIZE as usize * 4],
                );
        }
        count += 1;
    }
    (stitched, count, stats)
}

fn neighborhood_is_background(
    rgba: &[u8],
    width: usize,
    height: usize,
    center_x: i64,
    center_y: i64,
    radius: i64,
) -> bool {
    for y in (center_y - radius)..=(center_y + radius) {
        for x in (center_x - radius)..=(center_x + radius) {
            if x < 0 || y < 0 || x >= width as i64 || y >= height as i64 {
                return false;
            }
            let offset = (y as usize * width + x as usize) * 4;
            if rgba[offset..offset + 4] != [244, 246, 248, 255] {
                return false;
            }
        }
    }
    true
}

fn world_pixel(projection: &Projection, region: TileRegion, world: Point) -> (i64, i64) {
    let scale = projection.scale();
    (
        (world.x * scale).round() as i64 - i64::from(region.min.x) * i64::from(TILE_SIZE),
        (world.y * scale).round() as i64 - i64::from(region.min.y) * i64::from(TILE_SIZE),
    )
}

#[test]
fn link_plane_matches_exact_values_layers_and_endpoints_without_hiding_nodes() {
    let scene = plane_filter_scene();
    let all_layers = all_layers();
    let control_index = scene.link_index("control-alias").expect("control link");
    assert_eq!(
        scene
            .datacom()
            .link(control_index)
            .and_then(|facts| facts.plane.as_deref()),
        Some("control")
    );
    let custom_index = scene.link_index("custom-plane").expect("custom link");
    assert_eq!(
        scene
            .datacom()
            .link(custom_index)
            .and_then(|facts| facts.plane.as_deref()),
        Some("campus_backbone")
    );

    let unfiltered = overview_projection(&scene, projection_config(all_layers, None, Vec::new()));
    assert_eq!(unfiltered.detail_level(), DetailLevel::Overview);
    assert_eq!(unfiltered.stats().filtered_real_nodes, 3);
    assert_eq!(unfiltered.stats().filtered_real_links, 9);
    assert_eq!(unfiltered.stats().visible_real_links, 9);
    let unfiltered_links = unfiltered
        .aggregate_view(&scene, &|| false)
        .expect("aggregate view")
        .expect("overview view")
        .member_link_ids();
    assert_eq!(unfiltered_links.len(), 9);
    assert!(unfiltered_links.contains(&"undeclared".to_owned()));

    for (plane, expected_links) in [
        ("underlay", 1),
        ("overlay", 4),
        ("control", 1),
        ("unknown", 1),
        ("campus_backbone", 1),
        ("undeclared", 0),
        ("Overlay", 0),
        ("", 0),
        ("no-such-plane", 0),
    ] {
        let projection = overview_projection(
            &scene,
            projection_config(all_layers, Some(plane), Vec::new()),
        );
        assert_eq!(
            projection.stats().filtered_real_links,
            expected_links,
            "filtered links for {plane:?}"
        );
        assert_eq!(
            projection.stats().visible_real_links,
            expected_links,
            "visible links for {plane:?}"
        );
        let view = projection
            .aggregate_view(&scene, &|| false)
            .expect("aggregate view")
            .expect("overview view");
        assert_eq!(
            view.member_link_ids().len(),
            expected_links,
            "aggregate members for {plane:?}"
        );
    }
    let unfiltered_again = unfiltered
        .aggregate_view(&scene, &|| false)
        .expect("unfiltered aggregate view after filtered entries")
        .expect("overview view");
    assert_eq!(unfiltered_again.member_link_ids().len(), 9);

    let physical = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);
    let physical_overlay = overview_projection(
        &scene,
        projection_config(physical, Some("overlay"), Vec::new()),
    );
    assert_eq!(physical_overlay.stats().filtered_real_nodes, 2);
    assert_eq!(physical_overlay.stats().filtered_real_links, 1);
    assert_eq!(physical_overlay.stats().visible_real_links, 1);
    let physical_overlay_view = physical_overlay
        .aggregate_view(&scene, &|| false)
        .expect("aggregate view")
        .expect("overview view");
    assert_eq!(
        physical_overlay_view.member_link_ids(),
        vec!["overlay-physical-visible".to_owned()]
    );
    assert_eq!(
        physical_overlay_view.member_node_ids(),
        vec!["left".to_owned(), "right".to_owned()]
    );

    let l3 = LayerMask::from_bits(LayerMask::L3_BIT);
    let no_match = overview_projection(&scene, projection_config(l3, Some("underlay"), Vec::new()));
    assert_eq!(no_match.stats().filtered_real_nodes, 2);
    assert_eq!(no_match.stats().filtered_real_links, 0);
    assert_eq!(no_match.stats().visible_real_nodes, 2);
    assert_eq!(no_match.stats().visible_real_links, 0);
    let no_match_view = no_match
        .aggregate_view(&scene, &|| false)
        .expect("aggregate view")
        .expect("overview view");
    assert!(no_match_view.aggregate_edges.is_empty());
    assert_eq!(
        no_match_view.member_node_ids(),
        vec!["left".to_owned(), "right".to_owned()]
    );
    assert_eq!(no_match.stats().visible_aggregate_edges, 0);
}

#[test]
fn filtered_selected_and_hovered_links_stay_hidden_and_unpickable() {
    let scene = hidden_selection_scene();
    let hidden_selected = link_midpoint(&scene, "selected-over");
    let hidden_hovered = link_midpoint(&scene, "hovered-over");
    let visible_midpoint = link_midpoint(&scene, "under");
    let viewport = Viewport::new(600.0, 500.0, 1.0).expect("viewport");
    let never = || false;

    for (zoom, expected_detail) in [(0.5, DetailLevel::Reduced), (1.0, DetailLevel::Detailed)] {
        let mut config = projection_config(all_layers(), Some("underlay"), Vec::new());
        config.selected_links = vec!["selected-over".to_owned()];
        config.hovered_link = Some("hovered-over".to_owned());
        let projection = Projection::new(
            &scene,
            Camera::new(Point::new(170.0, 120.0), zoom).expect("camera"),
            viewport,
            config,
            &never,
        )
        .expect("filtered projection");
        assert_eq!(projection.detail_level(), expected_detail);
        assert_eq!(projection.stats().filtered_real_links, 1);
        assert_eq!(projection.stats().visible_real_links, 1);
        assert_eq!(projection.stats().visible_draw_links, 1);

        for hidden in [hidden_selected, hidden_hovered] {
            let pointer = projection.world_to_logical(hidden);
            assert!(pick_at(&scene, &projection, pointer, 5.0).is_none());
        }
        match pick_at(
            &scene,
            &projection,
            projection.world_to_logical(visible_midpoint),
            5.0,
        ) {
            Some(PickHit::Link(link)) => assert_eq!(link.link_id, "under"),
            other => panic!("expected visible underlay link, got {other:?}"),
        }

        let region = projection.visible_tile_region().expect("tile region");
        let overlay =
            rasterize_overlay(&scene, &projection, region, &never).expect("overlay renders");
        assert!(
            overlay
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 0),
            "hidden selected and hovered links must not draw overlay pixels at {expected_detail:?}"
        );
        let full = rasterize_full(&scene, &projection, region, &never).expect("full renders");
        let width = full.width as usize;
        let height = full.height as usize;
        for hidden in [hidden_selected, hidden_hovered] {
            let (x, y) = world_pixel(&projection, region, hidden);
            assert!(
                neighborhood_is_background(&full.rgba, width, height, x, y, 2),
                "hidden link must be absent from raster at {expected_detail:?}"
            );
        }
        let (visible_x, visible_y) = world_pixel(&projection, region, visible_midpoint);
        assert!(
            !neighborhood_is_background(&full.rgba, width, height, visible_x, visible_y, 2),
            "visible link must still draw at {expected_detail:?}"
        );
    }

    let mut overview_config = projection_config(all_layers(), Some("underlay"), Vec::new());
    overview_config.selected_links = vec!["selected-over".to_owned()];
    overview_config.hovered_link = Some("hovered-over".to_owned());
    let overview = Projection::new(
        &scene,
        Camera::new(Point::new(170.0, 120.0), 0.05).expect("overview camera"),
        Viewport::new(1200.0, 800.0, 1.0).expect("overview viewport"),
        overview_config,
        &never,
    )
    .expect("overview projection");
    let view = overview
        .aggregate_view(&scene, &never)
        .expect("aggregate view")
        .expect("overview view");
    assert_eq!(view.member_link_ids(), vec!["under".to_owned()]);
    let region = overview.visible_tile_region().expect("overview region");
    let overlay =
        rasterize_overlay(&scene, &overview, region, &never).expect("overview overlay renders");
    assert!(overlay
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .all(|pixel| pixel[3] == 0));
}

#[test]
fn filtered_parallel_and_aggregate_edges_keep_only_matching_members_and_statuses() {
    let scene = parallel_plane_scene();
    let never = || false;
    let reduced_viewport = Viewport::new(600.0, 400.0, 1.0).expect("reduced viewport");
    let overview_viewport = Viewport::new(1200.0, 800.0, 1.0).expect("overview viewport");

    for (plane, expected, worst_status) in [
        ("underlay", vec!["under-a", "under-b"], Status::Down),
        ("overlay", vec!["over-a"], Status::Degraded),
        ("control", vec!["control-a"], Status::Up),
        ("unknown", vec!["unknown-a"], Status::Up),
        ("custom_plane", vec!["custom-a"], Status::Up),
    ] {
        let reduced = Projection::new(
            &scene,
            Camera::new(Point::new(0.0, 0.0), 0.5).expect("reduced camera"),
            reduced_viewport,
            projection_config(all_layers(), Some(plane), Vec::new()),
            &never,
        )
        .expect("reduced projection");
        assert_eq!(reduced.detail_level(), DetailLevel::Reduced);
        assert_eq!(reduced.stats().filtered_real_links, expected.len());
        assert_eq!(reduced.stats().visible_real_links, expected.len());
        assert_eq!(reduced.stats().visible_draw_links, 1);

        let pointer = reduced.world_to_logical(Point::new(0.0, 0.0));
        match pick_at(&scene, &reduced, pointer, 5.0) {
            Some(PickHit::Link(link)) => {
                assert_eq!(link.member_link_ids, expected);
                assert_eq!(link.status_counts.total(), expected.len());
                assert_eq!(link.status, worst_status);
            }
            other => panic!("expected reduced link pick for {plane}, got {other:?}"),
        }

        let overview = Projection::new(
            &scene,
            Camera::new(Point::new(0.0, 0.0), 0.05).expect("overview camera"),
            overview_viewport,
            projection_config(
                all_layers(),
                Some(plane),
                vec!["left-group".to_owned(), "right-group".to_owned()],
            ),
            &never,
        )
        .expect("overview projection");
        assert_eq!(overview.stats().filtered_real_links, expected.len());
        assert_eq!(overview.stats().visible_aggregate_edges, 1);
        let view = overview
            .aggregate_view(&scene, &never)
            .expect("aggregate view")
            .expect("overview view");
        assert_eq!(view.aggregate_edges.len(), 1);
        let edge = &view.aggregate_edges[0];
        assert_eq!(edge.member_link_ids, expected);
        assert_eq!(edge.total_count, expected.len());
        assert_eq!(edge.status_counts.total(), expected.len());
        assert_eq!(edge.worst_status(), worst_status);
        assert_eq!(edge.layer, topo_core::Layer::Physical);
        assert_eq!(edge.direction, Direction::Both);

        let overview_pointer = overview.world_to_logical(Point::new(0.0, 0.0));
        let overview_link = pick_candidates(&scene, &overview, overview_pointer, 5.0)
            .into_iter()
            .find_map(|hit| match hit {
                PickHit::Link(link) => Some(link),
                _ => None,
            })
            .expect("overview aggregate edge is pickable");
        assert_eq!(overview_link.member_link_ids, expected);
        assert_eq!(overview_link.status_counts.total(), expected.len());
        assert_eq!(overview_link.status, worst_status);
    }

    let all_reduced = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 0.0), 0.5).expect("reduced camera"),
        reduced_viewport,
        projection_config(all_layers(), None, Vec::new()),
        &never,
    )
    .expect("unfiltered projection");
    let all_pointer = all_reduced.world_to_logical(Point::new(0.0, 0.0));
    match pick_at(&scene, &all_reduced, all_pointer, 5.0) {
        Some(PickHit::Link(link)) => {
            assert_eq!(
                link.member_link_ids.into_iter().collect::<BTreeSet<_>>(),
                [
                    "control-a",
                    "custom-a",
                    "over-a",
                    "under-a",
                    "under-b",
                    "undeclared",
                    "unknown-a"
                ]
                .into_iter()
                .map(str::to_owned)
                .collect::<BTreeSet<_>>()
            );
            assert_eq!(link.status_counts.total(), 7);
            assert_eq!(link.status_counts.up, 5);
            assert_eq!(link.status_counts.down, 1);
            assert_eq!(link.status_counts.degraded, 1);
            assert_eq!(link.status_counts.unknown, 0);
        }
        other => panic!("expected unfiltered reduced pick, got {other:?}"),
    }

    let no_match = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 0.0), 0.05).expect("overview camera"),
        overview_viewport,
        projection_config(
            all_layers(),
            Some("missing-plane"),
            vec!["left-group".to_owned(), "right-group".to_owned()],
        ),
        &never,
    )
    .expect("no-match overview projection");
    let no_match_view = no_match
        .aggregate_view(&scene, &never)
        .expect("aggregate view")
        .expect("overview view");
    assert_eq!(no_match.stats().filtered_real_nodes, 2);
    assert_eq!(no_match.stats().filtered_real_links, 0);
    assert!(no_match_view.aggregate_edges.is_empty());
    assert_eq!(
        no_match_view.member_node_ids(),
        vec!["left-node".to_owned(), "right-node".to_owned()]
    );
}

#[test]
fn aggregate_cache_is_isolated_across_scenes_clones_and_plane_options() {
    let package = cache_isolation_package();
    let positions_a = [Point::new(-800.0, 0.0), Point::new(800.0, 0.0)];
    let positions_b = [Point::new(-1200.0, 200.0), Point::new(1200.0, -200.0)];
    let camera = Camera::new(Point::new(0.0, 0.0), 0.05).expect("overview camera");
    let viewport = Viewport::new(1200.0, 800.0, 1.0).expect("overview viewport");
    let never = || false;

    for link_plane in [None, Some("overlay"), Some("underlay")] {
        let scene_a = scene_with_positions(&package, &positions_a);
        let mut scene_b = scene_with_positions(&package, &positions_b);
        assert_eq!(scene_a.stats().metadata.position_generation, 1);
        assert_eq!(scene_b.stats().metadata.position_generation, 1);

        let projection_a = Projection::new(
            &scene_a,
            camera,
            viewport,
            projection_config(all_layers(), link_plane, Vec::new()),
            &never,
        )
        .expect("scene A projection");
        let view_a = projection_a
            .aggregate_view(&scene_a, &never)
            .expect("scene A aggregate view")
            .expect("overview scene A view");
        assert_eq!(representation_center(&view_a, "left"), positions_a[0]);
        assert_eq!(representation_center(&view_a, "right"), positions_a[1]);

        let view_b = projection_a
            .aggregate_view(&scene_b, &never)
            .expect("scene B aggregate view")
            .expect("overview scene B view");
        assert_eq!(representation_center(&view_b, "left"), positions_b[0]);
        assert_eq!(representation_center(&view_b, "right"), positions_b[1]);

        let projection_b = Projection::new(
            &scene_b,
            camera,
            viewport,
            projection_config(all_layers(), link_plane, Vec::new()),
            &never,
        )
        .expect("scene B projection");
        let scene_clone = scene_a.clone();
        assert_eq!(scene_clone.stats().metadata.position_generation, 1);
        let clone_view = projection_b
            .aggregate_view(&scene_clone, &never)
            .expect("clone aggregate view")
            .expect("overview clone view");
        assert_eq!(representation_center(&clone_view, "left"), positions_a[0]);
        assert_eq!(representation_center(&clone_view, "right"), positions_a[1]);

        let moved_left = Point::new(-1600.0, 320.0);
        let left_index = scene_b.node_index("left").expect("left node index");
        assert!(
            scene_b
                .update_positions(&[(left_index, moved_left)])
                .expect("scene B move succeeds")
                .changed
        );
        let moved_view = projection_b
            .aggregate_view(&scene_b, &never)
            .expect("moved aggregate view")
            .expect("overview moved view");
        assert_eq!(representation_center(&moved_view, "left"), moved_left);
        assert_eq!(representation_center(&moved_view, "right"), positions_b[1]);

        let expected_links: BTreeSet<String> = match link_plane {
            None => vec!["overlay-link".to_owned(), "underlay-link".to_owned()],
            Some("overlay") => vec!["overlay-link".to_owned()],
            Some("underlay") => vec!["underlay-link".to_owned()],
            Some(_) => unreachable!(),
        }
        .into_iter()
        .collect();
        assert_eq!(
            view_a
                .member_link_ids()
                .into_iter()
                .collect::<BTreeSet<_>>(),
            expected_links
        );
        assert_eq!(
            moved_view
                .member_link_ids()
                .into_iter()
                .collect::<BTreeSet<_>>(),
            expected_links
        );
    }
}

#[test]
fn public_filter_and_draw_visibility_align_on_temporary_drag_exclusion() {
    let scene = parallel_plane_scene();
    let never = || false;
    let mut config = projection_config(all_layers(), Some("underlay"), Vec::new());
    config.drag_excluded_nodes = vec!["left-node".to_owned()];
    let projection = Projection::new(
        &scene,
        Camera::new(Point::new(0.0, 0.0), 0.5).expect("camera"),
        Viewport::new(600.0, 400.0, 1.0).expect("viewport"),
        config,
        &never,
    )
    .expect("drag-excluded projection");

    let left = scene.node_index("left-node").expect("left node");
    let right = scene.node_index("right-node").expect("right node");
    let underlay = scene.link_index("under-a").expect("underlay link");
    let overlay = scene.link_index("over-a").expect("overlay link");

    assert!(projection.node_filter_visible(left));
    assert!(!projection.node_draw_visible(left));
    assert!(projection.node_filter_visible(right));
    assert!(projection.node_draw_visible(right));

    assert!(projection.link_filter_visible(underlay));
    assert!(!projection.link_draw_visible(&scene, underlay));
    assert!(!projection.link_filter_visible(overlay));
    assert!(!projection.link_draw_visible(&scene, overlay));

    assert!(!projection.node_filter_visible(NodeIndex::MAX));
    assert!(!projection.node_draw_visible(NodeIndex::MAX));
    assert!(!projection.link_filter_visible(LinkIndex::MAX));
    assert!(!projection.link_draw_visible(&scene, LinkIndex::MAX));

    let static_scene = plane_filter_scene();
    let physical = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);
    let static_projection = overview_projection(
        &static_scene,
        projection_config(physical, Some("overlay"), Vec::new()),
    );
    let visible = static_scene
        .link_index("overlay-physical-visible")
        .expect("visible physical overlay link");
    assert!(static_projection.link_filter_visible(visible));
    for hidden_id in [
        "underlay",
        "overlay-l2",
        "overlay-l2-endpoint",
        "undeclared",
    ] {
        let hidden = static_scene
            .link_index(hidden_id)
            .expect("hidden link exists");
        assert!(
            !static_projection.link_filter_visible(hidden),
            "{hidden_id} must fail layer, endpoint, or plane filtering"
        );
    }
}

#[test]
fn link_plane_isolates_tile_keys_cache_entries_and_one_by_two_stitching() {
    let scene = two_tile_scene();
    let camera = Camera::new(Point::new(128.0, 256.0), 1.0).expect("camera");
    let viewport = Viewport::new(256.0, 512.0, 1.0).expect("viewport");
    let never = || false;
    let filter_hash = 0xCAFE_u64;

    let all_config = ProjectionConfig {
        filter_hash,
        ..ProjectionConfig::default()
    };
    let overlay_config = ProjectionConfig {
        link_plane: Some("overlay".to_owned()),
        filter_hash,
        ..ProjectionConfig::default()
    };
    let underlay_config = ProjectionConfig {
        link_plane: Some("underlay".to_owned()),
        filter_hash,
        ..ProjectionConfig::default()
    };
    let all =
        Projection::new(&scene, camera, viewport, all_config, &never).expect("all projection");
    let overlay = Projection::new(&scene, camera, viewport, overlay_config, &never)
        .expect("overlay projection");
    let underlay = Projection::new(&scene, camera, viewport, underlay_config, &never)
        .expect("underlay projection");

    let region = TileRegion {
        min: TileCoord::new(0, 0),
        columns: 1,
        rows: 2,
    };
    for projection in [&all, &overlay, &underlay] {
        assert_eq!(projection.visible_tile_region(), Some(region));
        assert_eq!(projection.visible_tiles().len(), 2);
    }

    let key_coord = TileCoord::new(0, 0);
    let all_key = all.tile_key(&scene, key_coord);
    let overlay_key = overlay.tile_key(&scene, key_coord);
    let underlay_key = underlay.tile_key(&scene, key_coord);
    assert_eq!(all_key.filter_hash, filter_hash);
    assert_eq!(overlay_key.filter_hash, filter_hash);
    assert_eq!(underlay_key.filter_hash, filter_hash);
    assert_eq!(all_key.link_plane_hash, 0);
    assert_ne!(overlay_key.link_plane_hash, 0);
    assert_ne!(underlay_key.link_plane_hash, 0);
    assert_ne!(overlay_key.link_plane_hash, underlay_key.link_plane_hash);
    assert_ne!(all_key, overlay_key);
    assert_ne!(all_key, underlay_key);
    assert_ne!(overlay_key, underlay_key);

    let alternate_overlay = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig {
            link_plane: Some("overlay".to_owned()),
            filter_hash: 0xBEEF,
            ..ProjectionConfig::default()
        },
        &never,
    )
    .expect("alternate overlay projection");
    let alternate_overlay_key = alternate_overlay.tile_key(&scene, key_coord);
    assert_eq!(alternate_overlay_key.filter_hash, 0xBEEF);
    assert_eq!(
        alternate_overlay_key.link_plane_hash,
        overlay_key.link_plane_hash
    );
    assert_ne!(alternate_overlay_key, overlay_key);

    let overlay_full = rasterize_full(&scene, &overlay, region, &never).expect("overlay full");
    let underlay_full = rasterize_full(&scene, &underlay, region, &never).expect("underlay full");
    let all_full = rasterize_full(&scene, &all, region, &never).expect("all full");
    assert!(overlay_full.rgba != underlay_full.rgba);
    assert!(all_full.rgba != overlay_full.rgba);
    assert!(all_full.rgba != underlay_full.rgba);

    let overlay_width = overlay_full.width as usize;
    let overlay_height = overlay_full.height as usize;
    let overlay_midpoint = Point::new(123.0, 96.0);
    let underlay_midpoint = Point::new(123.0, 416.0);
    let (overlay_x, overlay_y) = world_pixel(&overlay, region, overlay_midpoint);
    let (underlay_x, underlay_y) = world_pixel(&underlay, region, underlay_midpoint);
    assert!(!neighborhood_is_background(
        &overlay_full.rgba,
        overlay_width,
        overlay_height,
        overlay_x,
        overlay_y,
        2
    ));
    assert!(neighborhood_is_background(
        &overlay_full.rgba,
        overlay_width,
        overlay_height,
        underlay_x,
        underlay_y,
        2
    ));
    assert!(!neighborhood_is_background(
        &underlay_full.rgba,
        overlay_width,
        overlay_height,
        underlay_x,
        underlay_y,
        2
    ));
    assert!(neighborhood_is_background(
        &underlay_full.rgba,
        overlay_width,
        overlay_height,
        overlay_x,
        overlay_y,
        2
    ));

    for (projection, full) in [
        (&overlay, &overlay_full),
        (&underlay, &underlay_full),
        (&all, &all_full),
    ] {
        let (stitched, tile_count, _) = stitch_tiles(&scene, projection, region);
        assert_eq!(tile_count, 2);
        assert_eq!(stitched, full.rgba);
    }

    let mut cache = TileCache::new();
    let first_all = cache
        .get_or_rasterize(&scene, &all, key_coord, &never)
        .expect("all cache miss succeeds");
    assert_eq!(first_all.status, CacheStatus::Miss);
    let first_overlay = cache
        .get_or_rasterize(&scene, &overlay, key_coord, &never)
        .expect("overlay cache miss succeeds");
    assert_eq!(first_overlay.status, CacheStatus::Miss);
    let second_overlay = cache
        .get_or_rasterize(&scene, &overlay, key_coord, &never)
        .expect("overlay cache hit succeeds");
    assert_eq!(second_overlay.status, CacheStatus::Hit);
    assert_eq!(second_overlay.tile.rgba, first_overlay.tile.rgba);
    let first_underlay = cache
        .get_or_rasterize(&scene, &underlay, key_coord, &never)
        .expect("underlay cache miss succeeds");
    assert_eq!(first_underlay.status, CacheStatus::Miss);
    assert!(first_underlay.tile.rgba != first_overlay.tile.rgba);
    assert!(first_underlay.tile.rgba != first_all.tile.rgba);
    assert_eq!(first_overlay.tile.rgba, first_all.tile.rgba);
    assert_eq!(cache.stats().entries, 3);
    assert_eq!(cache.stats().hits, 1);
    assert_eq!(cache.stats().misses, 3);
}

#[test]
fn filtered_overview_cancellation_is_observed() {
    let scene = plane_filter_scene();
    let camera = Camera::new(Point::new(0.0, 100.0), 0.05).expect("overview camera");
    let viewport = Viewport::new(1200.0, 800.0, 1.0).expect("overview viewport");
    let never = || false;

    Projection::new(
        &scene,
        camera,
        viewport,
        projection_config(all_layers(), None, Vec::new()),
        &never,
    )
    .expect("base overview populates the scene aggregate cache");

    let calls = AtomicUsize::new(0);
    let cancel = || calls.fetch_add(1, Ordering::Relaxed) >= 6;
    let result = Projection::new(
        &scene,
        camera,
        viewport,
        projection_config(all_layers(), Some("overlay"), Vec::new()),
        &cancel,
    );
    assert_eq!(result.unwrap_err(), RenderError::Cancelled);
    assert!(calls.load(Ordering::Relaxed) >= 7);
}
