use topo_core::{validate_bytes, Limits, Point, ValidatedPackage};
use topo_render::{
    rasterize_full, rasterize_full_with_stats, rasterize_tile_with_stats, Camera, Projection,
    ProjectionConfig, RasterStats, Scene, TileCoord, TileRegion, Viewport, TILE_BYTES, TILE_SIZE,
};

const CONSISTENCY_JSON: &str = include_str!("fixtures/tile_consistency.json");
const ROUTED_CONSISTENCY_JSON: &str = r#"{
  "schema_version": "1.0",
  "network_id": "routed-tile-consistency",
  "name": "Routed Tile Consistency",
  "groups": [],
  "nodes": [
    {
      "id": "ac",
      "name": "AC",
      "status": "up",
      "layers": ["physical", "l2", "l3"],
      "position": {"x": -315, "y": 0},
      "extensions": {"cn.easytopo.datacom": {"device_type": "ac"}}
    },
    {"id": "blocker-a", "name": "Blocker A", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": -105, "y": 0}},
    {"id": "blocker-b", "name": "Blocker B", "tier": "access", "status": "up", "layers": ["physical"], "position": {"x": 105, "y": 0}},
    {
      "id": "ap",
      "name": "AP",
      "status": "up",
      "layers": ["physical", "l2", "l3"],
      "position": {"x": 315, "y": 0},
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
}"#;

fn consistency_scene() -> Scene {
    consistency_scene_from_json(CONSISTENCY_JSON)
}

fn routed_consistency_scene() -> Scene {
    consistency_scene_from_json(ROUTED_CONSISTENCY_JSON)
}

fn consistency_scene_from_json(json: &str) -> Scene {
    let never = || false;
    let package: ValidatedPackage = validate_bytes(json.as_bytes(), &Limits::default(), &never)
        .expect("consistency fixture validates");
    let positions: Vec<Point> = package
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.expect("fixture provides explicit positions"))
        .collect();
    Scene::from_validated(&package, &positions, &never).expect("consistency scene builds")
}

fn first_difference(left: &[u8], right: &[u8], width: u32) -> Option<String> {
    if left.len() != right.len() {
        return Some(format!(
            "buffer lengths differ: {} versus {}",
            left.len(),
            right.len()
        ));
    }
    let mut first = None;
    let mut count = 0usize;
    let mut min_x = usize::MAX;
    let mut min_y = usize::MAX;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    for (pixel, (left_pixel, right_pixel)) in left
        .as_chunks::<4>()
        .0
        .iter()
        .zip(right.as_chunks::<4>().0.iter())
        .enumerate()
    {
        if left_pixel != right_pixel {
            let x = pixel % width as usize;
            let y = pixel / width as usize;
            count += 1;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            if first.is_none() {
                first = Some(format!(
                    "first mismatch at ({x}, {y}): {left_pixel:?} versus {right_pixel:?}"
                ));
            }
        }
    }
    first.map(|first| {
        format!("{first}; {count} pixels differ in ({min_x},{min_y})..=({max_x},{max_y})")
    })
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
    let mut tile_count = 0usize;
    let mut stats = RasterStats::default();
    for coord in projection.visible_tiles() {
        let output =
            rasterize_tile_with_stats(scene, projection, *coord, &never).expect("tile rasterizes");
        stats.merge_from(&output.stats);
        let tile = output.tile;
        assert_eq!(tile.coord, *coord);
        assert_eq!(tile.width, TILE_SIZE);
        assert_eq!(tile.height, TILE_SIZE);
        assert_eq!(tile.rgba.len(), TILE_BYTES);
        assert!(tile.alpha_all_opaque());
        let destination_x = (coord.x - region.min.x) as usize * TILE_SIZE as usize * 4;
        let destination_y = (coord.y - region.min.y) as usize * TILE_SIZE as usize;
        for row in 0..TILE_SIZE as usize {
            let source_start = row * TILE_SIZE as usize * 4;
            let destination_start = (destination_y + row) * stride + destination_x;
            stitched[destination_start..destination_start + TILE_SIZE as usize * 4]
                .copy_from_slice(&tile.rgba[source_start..source_start + TILE_SIZE as usize * 4]);
        }
        tile_count += 1;
    }
    (stitched, tile_count, stats)
}

fn pixel_is_background(rgba: &[u8], x: usize, y: usize, width: usize) -> bool {
    let offset = (y * width + x) * 4;
    rgba[offset..offset + 4] == [244, 246, 248, 255]
}

fn world_pixel(world: Point, scale: f64, origin_tile: TileCoord) -> (i64, i64) {
    (
        (world.x * scale).round() as i64 - i64::from(origin_tile.x) * i64::from(TILE_SIZE),
        (world.y * scale).round() as i64 - i64::from(origin_tile.y) * i64::from(TILE_SIZE),
    )
}

fn pixel_neighborhood_is_background(
    rgba: &[u8],
    width: usize,
    height: usize,
    center: (i64, i64),
    radius: i64,
) -> bool {
    for y in (center.1 - radius)..=(center.1 + radius) {
        for x in (center.0 - radius)..=(center.0 + radius) {
            if x < 0
                || y < 0
                || x >= width as i64
                || y >= height as i64
                || !pixel_is_background(rgba, x as usize, y as usize, width)
            {
                return false;
            }
        }
    }
    true
}

fn pixel_neighborhood_has_ink(
    rgba: &[u8],
    width: usize,
    height: usize,
    center: (i64, i64),
    radius: i64,
) -> bool {
    for y in (center.1 - radius)..=(center.1 + radius) {
        for x in (center.0 - radius)..=(center.0 + radius) {
            if x >= 0
                && y >= 0
                && x < width as i64
                && y < height as i64
                && !pixel_is_background(rgba, x as usize, y as usize, width)
            {
                return true;
            }
        }
    }
    false
}

fn boundary_has_ink(rgba: &[u8], width: usize, height: usize, boundary: usize) -> bool {
    (0..height).any(|y| {
        !pixel_is_background(rgba, boundary - 1, y, width)
            && !pixel_is_background(rgba, boundary, y, width)
    })
}

fn horizontal_boundary_has_ink(rgba: &[u8], width: usize, boundary: usize) -> bool {
    (0..width).any(|x| {
        !pixel_is_background(rgba, x, boundary - 1, width)
            && !pixel_is_background(rgba, x, boundary, width)
    })
}

#[test]
fn full_raster_matches_stitched_tiles_at_1x_and_2x_dpi() {
    let scene = consistency_scene();
    let never = || false;
    let config = ProjectionConfig::default();

    for (dpi, expected_columns, expected_rows) in [(1.0, 4, 4), (2.0, 8, 6)] {
        let viewport = Viewport::new(770.0, 530.0, dpi).expect("viewport");
        let camera = Camera::new(Point::new(0.0, 0.0), 1.0).expect("camera");
        let projection =
            Projection::new(&scene, camera, viewport, config.clone(), &never).expect("projection");
        let region = projection
            .visible_tile_region()
            .expect("visible tile region");
        assert_eq!(region.columns, expected_columns);
        assert_eq!(region.rows, expected_rows);
        assert_eq!(
            projection.visible_tiles().len(),
            (expected_columns * expected_rows) as usize
        );

        let tail = TileCoord::new(
            region.min.x + region.columns as i32 - 1,
            region.min.y + region.rows as i32 - 1,
        );
        let tail_bounds = projection.tile_screen_bounds_logical(tail);
        assert!(tail_bounds.x < viewport.logical_width);
        assert!(tail_bounds.x + tail_bounds.width > viewport.logical_width);
        assert!(tail_bounds.y < viewport.logical_height);
        assert!(tail_bounds.y + tail_bounds.height > viewport.logical_height);

        let full_output =
            rasterize_full_with_stats(&scene, &projection, region, &never).expect("full raster");
        let full = full_output.image;
        assert_eq!(full_output.stats.tiles, 1);
        assert_eq!(full.origin_tile, region.min);
        assert_eq!(full.width, region.columns * TILE_SIZE);
        assert_eq!(full.height, region.rows * TILE_SIZE);
        assert_eq!(
            full.rgba.len(),
            full.width as usize * full.height as usize * 4
        );
        assert!(full.alpha_all_opaque());

        let (stitched, tile_count, merged_stats) = stitch_tiles(&scene, &projection, region);
        assert_eq!(tile_count, (expected_columns * expected_rows) as usize);
        assert_eq!(merged_stats.tiles, tile_count);
        assert!(
            merged_stats.drawn_links > full_output.stats.drawn_links,
            "multi-tile merged stats should overcount boundary-crossing links"
        );
        if let Some(difference) = first_difference(&stitched, &full.rgba, full.width) {
            panic!("tile stitch differs from full raster at {dpi}x DPI: {difference}");
        }

        let width = full.width as usize;
        let height = full.height as usize;
        assert!(
            (1..region.columns as usize).any(|column| {
                boundary_has_ink(&full.rgba, width, height, column * TILE_SIZE as usize)
            }),
            "expected a feature to straddle a vertical tile boundary at {dpi}x DPI"
        );
        assert!(
            (1..region.rows as usize).any(|row| {
                horizontal_boundary_has_ink(&full.rgba, width, row * TILE_SIZE as usize)
            }),
            "expected a feature to straddle a horizontal tile boundary at {dpi}x DPI"
        );
    }
}

#[test]
fn overview_full_raster_matches_stitched_tiles_at_1x_and_2x_dpi() {
    let scene = consistency_scene();
    let never = || false;
    for dpi in [1.0, 2.0] {
        let viewport = Viewport::new(640.0, 480.0, dpi).expect("viewport");
        let camera = Camera::new(Point::new(0.0, 0.0), 0.05).expect("overview camera");
        let projection = Projection::new(
            &scene,
            camera,
            viewport,
            ProjectionConfig::default(),
            &never,
        )
        .expect("overview projection");
        let region = projection
            .visible_tile_region()
            .expect("visible tile region");
        let full = rasterize_full(&scene, &projection, region, &never).expect("full raster");
        let (stitched, _, _) = stitch_tiles(&scene, &projection, region);
        if let Some(difference) = first_difference(&stitched, &full.rgba, full.width) {
            panic!("overview tile stitch differs from full raster at {dpi}x DPI: {difference}");
        }
    }
}

#[test]
fn routed_capwap_full_raster_matches_stitched_tiles_at_1x_and_2x_dpi() {
    let scene = routed_consistency_scene();
    let never = || false;
    let capwap = scene.link_index("capwap").expect("CAPWAP link");
    let geometry = scene.link_geometry(capwap).expect("CAPWAP geometry");
    assert_eq!(geometry.points.len(), 4);
    assert!(geometry.points[1].y.abs() >= 56.0);
    let shelf_probe = Point::new(
        (geometry.points[1].x + geometry.points[2].x) * 0.5,
        geometry.points[1].y,
    );
    let direct_probe = Point::new(-210.0, 0.0);

    for (dpi, expected_columns, expected_rows) in [(1.0, 4, 4), (2.0, 8, 6)] {
        let viewport = Viewport::new(770.0, 530.0, dpi).expect("viewport");
        let camera = Camera::new(Point::new(0.0, 0.0), 1.0).expect("camera");
        let projection = Projection::new(
            &scene,
            camera,
            viewport,
            ProjectionConfig::default(),
            &never,
        )
        .expect("routed projection");
        let region = projection
            .visible_tile_region()
            .expect("visible tile region");
        assert_eq!(region.columns, expected_columns);
        assert_eq!(region.rows, expected_rows);

        let full_output =
            rasterize_full_with_stats(&scene, &projection, region, &never).expect("full raster");
        let full = full_output.image;
        let (stitched, tile_count, merged_stats) = stitch_tiles(&scene, &projection, region);
        assert_eq!(tile_count, (expected_columns * expected_rows) as usize);
        assert!(
            merged_stats.drawn_links > full_output.stats.drawn_links,
            "the routed CAPWAP polyline must cross tile boundaries"
        );
        if let Some(difference) = first_difference(&stitched, &full.rgba, full.width) {
            panic!("routed tile stitch differs from full raster at {dpi}x DPI: {difference}");
        }

        let shelf_pixel = world_pixel(shelf_probe, projection.scale(), full.origin_tile);
        assert!(
            pixel_neighborhood_has_ink(
                &full.rgba,
                full.width as usize,
                full.height as usize,
                shelf_pixel,
                3,
            ),
            "routed shelf must be visible at {dpi}x DPI"
        );
        let direct_pixel = world_pixel(direct_probe, projection.scale(), full.origin_tile);
        assert!(
            pixel_neighborhood_is_background(
                &full.rgba,
                full.width as usize,
                full.height as usize,
                direct_pixel,
                3,
            ),
            "direct path through the blockers must stay empty at {dpi}x DPI"
        );
    }
}
