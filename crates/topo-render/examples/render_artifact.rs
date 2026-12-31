use std::fs;
use std::path::PathBuf;

use topo_core::{validate_bytes, Limits};
use topo_render::{
    rasterize_full, rasterize_overlay, Camera, Projection, ProjectionConfig, RenderedImage, Scene,
    Viewport,
};

const CONSISTENCY_JSON: &str = include_str!("../tests/fixtures/tile_consistency.json");
const WIDTH: u32 = 512;
const HEIGHT: u32 = 512;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let never = || false;
    let package = validate_bytes(CONSISTENCY_JSON.as_bytes(), &Limits::default(), &never)?;
    let positions = package
        .snapshot
        .nodes
        .iter()
        .map(|node| node.position.ok_or("fixture node is missing a position"))
        .collect::<Result<Vec<_>, _>>()?;
    let scene = Scene::from_validated(&package, &positions, &never)?;
    let viewport = Viewport::new(f64::from(WIDTH), f64::from(HEIGHT), 1.0)?;
    let camera = Camera::new(topo_core::Point::new(0.0, 0.0), 1.0)?;
    let static_projection = Projection::new(
        &scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &never,
    )?;
    let region = static_projection
        .visible_tile_region()
        .ok_or("fixture has no visible tile region")?;
    let base = rasterize_full(&scene, &static_projection, region, &never)?;
    if base.width != WIDTH || base.height != HEIGHT {
        return Err(format!(
            "expected {WIDTH}x{HEIGHT} render, got {}x{}",
            base.width, base.height
        )
        .into());
    }

    let mut overlay_config = ProjectionConfig::default();
    overlay_config.selected_nodes.push("n-center".to_owned());
    overlay_config.hovered_node = Some("n-right".to_owned());
    overlay_config.selected_links.push("p-l2".to_owned());
    overlay_config.hovered_link = Some("long-edge".to_owned());
    let overlay_projection = Projection::new(&scene, camera, viewport, overlay_config, &never)?;
    let overlay = rasterize_overlay(&scene, &overlay_projection, region, &never)?;
    let has_alpha_in_columns = |start: u32, end: u32| {
        (0..overlay.height).any(|y| {
            (start..end).any(|x| {
                let offset = ((y * overlay.width + x) * 4 + 3) as usize;
                overlay.rgba[offset] != 0
            })
        })
    };
    if !has_alpha_in_columns(0, 42)
        || !has_alpha_in_columns(250, 262)
        || !has_alpha_in_columns(WIDTH - 42, WIDTH)
    {
        return Err("overlay was clipped at an output boundary or tile seam".into());
    }
    let rgb = composite_overlay(&base, &overlay)?;

    let output_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/m0/render_contract/tile_consistency_512.ppm");
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let header = format!("P6\n{WIDTH} {HEIGHT}\n255\n");
    let mut ppm = Vec::with_capacity(header.len() + rgb.len());
    ppm.extend_from_slice(header.as_bytes());
    ppm.extend_from_slice(&rgb);
    fs::write(&output_path, ppm)?;
    println!(
        "wrote {} ({}x{}, {} RGB bytes)",
        output_path.display(),
        WIDTH,
        HEIGHT,
        rgb.len()
    );
    Ok(())
}

fn composite_overlay(
    background: &RenderedImage,
    overlay: &RenderedImage,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    if background.width != overlay.width || background.height != overlay.height {
        return Err("background and overlay dimensions differ".into());
    }
    let pixel_count = background.width as usize * background.height as usize;
    if background.rgba.len() != pixel_count * 4 || overlay.rgba.len() != pixel_count * 4 {
        return Err("background or overlay buffer length is invalid".into());
    }
    let mut rgb = Vec::with_capacity(pixel_count * 3);
    for (backdrop, foreground) in background
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(overlay.rgba.as_chunks::<4>().0.iter())
    {
        let alpha = u32::from(foreground[3]);
        let inverse = 255 - alpha;
        for channel in 0..3 {
            let blended = (u32::from(foreground[channel]) * alpha
                + u32::from(backdrop[channel]) * inverse
                + 127)
                / 255;
            rgb.push(blended as u8);
        }
    }
    Ok(rgb)
}
