use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use topo_core::{validate_bytes, Limits};
use topo_fixtures::{generate, SetKind};
use topo_layout::{place, LayoutOptions};
use topo_render::{
    rasterize_tile_with_stats, Camera, Projection, ProjectionConfig, RasterStats, Scene, Viewport,
};

#[derive(Debug)]
struct TileMeasurement {
    elapsed: Duration,
    stats: RasterStats,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let set_name = args.next().unwrap_or_else(|| "D3".to_owned());
    let seed = args
        .next()
        .map(|value| value.parse::<u64>())
        .transpose()?
        .unwrap_or(42);
    let kind = match set_name.as_str() {
        "D3" => SetKind::D3,
        "D10" => SetKind::D10,
        other => {
            return Err(format!("expected fixture set D3 or D10, got {other}").into());
        }
    };

    let generated = generate(seed, kind);
    let bytes = generated.json.as_slice();
    let never = || false;

    let started = Instant::now();
    let package = validate_bytes(bytes, &Limits::default(), &never)?;
    let validate_elapsed = started.elapsed();

    let started = Instant::now();
    let layout = place(&package.snapshot, &LayoutOptions::default(), &never)?;
    let layout_elapsed = started.elapsed();

    let started = Instant::now();
    let scene = Scene::from_validated(&package, &layout.positions, &never)?;
    let scene_elapsed = started.elapsed();

    let viewport = Viewport::new(1440.0, 900.0, 2.0)?;
    let camera = Camera::fit_all(scene.world_bounds(), viewport.logical_size(), 64.0)?;
    let started = Instant::now();
    let projection = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &never,
    )?;
    let projection_elapsed = started.elapsed();

    let visible_tiles = projection.visible_tiles();
    let worker_count = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .min(visible_tiles.len().max(1));
    let next_tile = AtomicUsize::new(0);
    let started = Instant::now();
    let worker_results: Vec<Vec<TileMeasurement>> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            handles.push(scope.spawn(|| {
                let mut measurements = Vec::new();
                loop {
                    let index = next_tile.fetch_add(1, Ordering::Relaxed);
                    let Some(coord) = visible_tiles.get(index).copied() else {
                        break;
                    };
                    let tile_started = Instant::now();
                    let output = rasterize_tile_with_stats(&scene, &projection, coord, &never)
                        .expect("generated fixture tile rasterizes");
                    measurements.push(TileMeasurement {
                        elapsed: tile_started.elapsed(),
                        stats: output.stats,
                    });
                }
                measurements
            }));
        }
        handles
            .into_iter()
            .map(|handle| handle.join().expect("tile worker does not panic"))
            .collect()
    });
    let raster_wall_elapsed = started.elapsed();

    let mut measurements: Vec<TileMeasurement> = worker_results.into_iter().flatten().collect();
    let mut raster_stats = RasterStats::default();
    for measurement in &measurements {
        raster_stats.merge_from(&measurement.stats);
    }
    measurements.sort_by_key(|measurement| measurement.elapsed);
    let raster_cpu_elapsed: Duration = measurements
        .iter()
        .fold(Duration::ZERO, |total, measurement| {
            total + measurement.elapsed
        });
    let average_tile = raster_cpu_elapsed / measurements.len().max(1) as u32;
    let min_tile = measurements
        .first()
        .map_or(Duration::ZERO, |measurement| measurement.elapsed);
    let max_tile = measurements
        .last()
        .map_or(Duration::ZERO, |measurement| measurement.elapsed);

    let aggregate_view = projection.aggregate_view(&scene, &never)?;
    let aggregate_representations = aggregate_view
        .as_ref()
        .map_or(0, |view| view.representations.len());
    let aggregate_points = aggregate_view
        .as_ref()
        .map_or(0, |view| view.aggregate_points().count());
    let aggregate_edges = aggregate_view
        .as_ref()
        .map_or(0, |view| view.aggregate_edges.len());

    println!("Topo renderer offscreen timing");
    println!("fixture: {set_name} seed={seed} bytes={}", bytes.len());
    println!(
        "graph: nodes={} ports={} links={} groups={}",
        scene.node_count(),
        scene.port_count(),
        scene.link_count(),
        scene.snapshot().groups.len()
    );
    println!(
        "prepare: validate={:.3} ms layout={:.3} ms scene={:.3} ms projection={:.3} ms",
        millis(validate_elapsed),
        millis(layout_elapsed),
        millis(scene_elapsed),
        millis(projection_elapsed),
    );
    println!(
        "view: detail={:?} zoom={:.6} dpi={:.1} viewport={}x{} visible_tiles={} workers={worker_count}",
        projection.detail_level(),
        camera.zoom,
        viewport.dpi_scale,
        viewport.logical_width,
        viewport.logical_height,
        visible_tiles.len(),
    );
    println!(
        "tiles: wall={:.3} ms average={:.3} ms min={:.3} ms max={:.3} ms sum={:.3} ms",
        millis(raster_wall_elapsed),
        millis(average_tile),
        millis(min_tile),
        millis(max_tile),
        millis(raster_cpu_elapsed),
    );
    println!(
        "raster_stats: drawn_nodes={} drawn_links={} drawn_aggregates={} drawn_aggregate_edges={} culled_nodes={} culled_links={}",
        raster_stats.drawn_nodes,
        raster_stats.drawn_links,
        raster_stats.drawn_aggregates,
        raster_stats.drawn_aggregate_edges,
        raster_stats.culled_nodes,
        raster_stats.culled_links,
    );
    println!(
        "aggregates: representations={aggregate_representations} aggregate_points={aggregate_points} edges={aggregate_edges} visible_representations={} visible_aggregates={} visible_members={} visible_edges={}",
        projection.stats().visible_representations,
        projection.stats().visible_aggregates,
        projection.stats().visible_aggregate_members,
        projection.stats().visible_aggregate_edges,
    );
    println!("scope: this measures offscreen renderer work, not window presentation.");
    Ok(())
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}
