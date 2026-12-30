use iced::widget::canvas;
use iced::{Color, Point, Size};
use topo_core::datacom::{canonical_device_type, Datacom};
use topo_core::{Node, NodeIndex, Status, Tier};
use topo_render::DetailLevel;

use super::{
    draw_status_marker, node_shape_path, status_color, status_tint, NodeRenderStyle,
    CANVAS_BACKGROUND, NODE_ICON_MUTED,
};

pub(super) const DATACOM_NAVY: Color = Color::from_rgb8(24, 52, 82);
pub(super) const DATACOM_BLUE: Color = Color::from_rgb8(43, 113, 182);
pub(super) const DATACOM_NODE_FILL: Color = Color::from_rgb8(250, 252, 255);
pub(super) const DATACOM_NODE_BORDER: Color = Color::from_rgb8(167, 190, 214);
const DATACOM_PALE_FILL: Color = Color::from_rgb8(235, 244, 253);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeviceGlyph {
    Router,
    AccessRouter,
    Switch,
    DataCenterSwitch,
    Firewall,
    Wlan,
    AccessController,
    AccessPoint,
    Server,
    Cloud,
    Other,
}

pub(super) fn device_glyph(datacom: &Datacom, node_index: NodeIndex) -> Option<DeviceGlyph> {
    let declared = datacom.node(node_index)?.device_type.as_deref()?;
    Some(match canonical_device_type(declared).unwrap_or(declared) {
        "router" => DeviceGlyph::Router,
        "ar" => DeviceGlyph::AccessRouter,
        "switch" | "s_switch" => DeviceGlyph::Switch,
        "ce_switch" => DeviceGlyph::DataCenterSwitch,
        "firewall" => DeviceGlyph::Firewall,
        "wlan" => DeviceGlyph::Wlan,
        "ac" => DeviceGlyph::AccessController,
        "ap" => DeviceGlyph::AccessPoint,
        "server" => DeviceGlyph::Server,
        "cloud" => DeviceGlyph::Cloud,
        _ => DeviceGlyph::Other,
    })
}

pub(super) fn draw_datacom_device(
    frame: &mut canvas::Frame<iced::Renderer>,
    node: &Node,
    outline_tier: Tier,
    center: Point,
    muted: bool,
    style: NodeRenderStyle,
    glyph: DeviceGlyph,
) {
    let shape = node_shape_path(outline_tier, center, style.radius);
    let glyph_scale = style.glyph_scale();
    let (primary, accent) = if muted {
        (NODE_ICON_MUTED, NODE_ICON_MUTED)
    } else {
        (DATACOM_NAVY, DATACOM_BLUE)
    };

    match style.detail {
        DetailLevel::Overview => {
            frame.fill(
                &shape,
                if muted {
                    Color::from_rgb8(241, 244, 248)
                } else {
                    status_tint(node.status)
                },
            );
            frame.stroke(
                &shape,
                canvas::Stroke::default()
                    .with_color(if muted {
                        Color::from_rgb8(210, 218, 227)
                    } else {
                        status_color(node.status)
                    })
                    .with_width(2.0),
            );
            draw_glyph(frame, glyph, center, primary, accent, glyph_scale);
            if !muted && matches!(node.status, Status::Down | Status::Degraded) {
                let dot = Point::new(
                    center.x + style.radius * 0.72,
                    center.y - style.radius * 0.72,
                );
                frame.fill(&canvas::Path::circle(dot, 2.2), status_color(node.status));
            }
        }
        DetailLevel::Reduced => {
            frame.fill(
                &shape,
                if muted {
                    Color::from_rgb8(241, 244, 248)
                } else {
                    CANVAS_BACKGROUND
                },
            );
            frame.stroke(
                &shape,
                canvas::Stroke::default()
                    .with_color(if muted {
                        Color::from_rgb8(210, 218, 227)
                    } else {
                        status_color(node.status)
                    })
                    .with_width(1.8),
            );
            draw_glyph(frame, glyph, center, primary, accent, glyph_scale);
        }
        DetailLevel::Detailed | DetailLevel::Inspection => {
            frame.fill(
                &shape,
                if muted {
                    Color::from_rgb8(241, 244, 248)
                } else {
                    DATACOM_NODE_FILL
                },
            );
            frame.stroke(
                &shape,
                canvas::Stroke::default()
                    .with_color(if muted {
                        Color::from_rgb8(210, 218, 227)
                    } else {
                        DATACOM_NODE_BORDER
                    })
                    .with_width(2.0),
            );
            draw_glyph(frame, glyph, center, primary, accent, glyph_scale);
            draw_status_marker(
                frame,
                Point::new(center.x + 10.2 * glyph_scale, center.y - 10.2 * glyph_scale),
                node.status,
                muted,
                glyph_scale,
            );
        }
    }
}

fn draw_glyph(
    frame: &mut canvas::Frame<iced::Renderer>,
    glyph: DeviceGlyph,
    center: Point,
    primary: Color,
    accent: Color,
    scale: f32,
) {
    match glyph {
        DeviceGlyph::Router => draw_router(frame, center, primary, accent, scale),
        DeviceGlyph::AccessRouter => draw_access_router(frame, center, primary, accent, scale),
        DeviceGlyph::Switch => draw_switch(frame, center, primary, accent, scale),
        DeviceGlyph::DataCenterSwitch => {
            draw_data_center_switch(frame, center, primary, accent, scale)
        }
        DeviceGlyph::Firewall => draw_firewall(frame, center, primary, accent, scale),
        DeviceGlyph::Wlan => draw_wlan(frame, center, primary, accent, scale),
        DeviceGlyph::AccessController => {
            draw_access_controller(frame, center, primary, accent, scale)
        }
        DeviceGlyph::AccessPoint => draw_access_point(frame, center, primary, accent, scale),
        DeviceGlyph::Server => draw_server(frame, center, primary, accent, scale),
        DeviceGlyph::Cloud => draw_cloud(frame, center, primary, scale),
        DeviceGlyph::Other => draw_other_device(frame, center, primary, accent, scale),
    }
}

fn draw_router(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    primary: Color,
    accent: Color,
    scale: f32,
) {
    let start = 2.1 * scale;
    let tip = 6.9 * scale;
    for (direction_x, direction_y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        let start_point = Point::new(
            center.x + direction_x * start,
            center.y + direction_y * start,
        );
        let tip_point = Point::new(center.x + direction_x * tip, center.y + direction_y * tip);
        frame.stroke(
            &line_path(start_point, tip_point),
            scaled_stroke(primary, 1.35, scale),
        );
        draw_arrow_head(
            frame,
            tip_point,
            direction_x,
            direction_y,
            2.35 * scale,
            1.65 * scale,
            accent,
        );
    }
    frame.fill(
        &canvas::Path::circle(center, (1.55 * scale).max(0.7)),
        DATACOM_PALE_FILL,
    );
    frame.stroke(
        &canvas::Path::circle(center, (1.55 * scale).max(0.7)),
        scaled_stroke(primary, 1.25, scale),
    );
}

fn draw_access_router(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    primary: Color,
    accent: Color,
    scale: f32,
) {
    let chassis = canvas::Path::rounded_rectangle(
        Point::new(center.x - 6.2 * scale, center.y - 0.9 * scale),
        Size::new(12.4 * scale, 6.8 * scale),
        (1.3 * scale).max(0.55).into(),
    );
    frame.fill(&chassis, DATACOM_PALE_FILL);
    frame.stroke(&chassis, scaled_stroke(primary, 1.35, scale));
    for column in [-3.7_f32, 0.0, 3.7] {
        frame.fill_rectangle(
            Point::new(center.x + (column - 0.72) * scale, center.y + 2.75 * scale),
            Size::new((1.44 * scale).max(0.7), (1.35 * scale).max(0.65)),
            accent,
        );
    }
    draw_arrow_line(
        frame,
        Point::new(center.x - 3.5 * scale, center.y + 0.8 * scale),
        Point::new(center.x + 3.5 * scale, center.y + 0.8 * scale),
        accent,
        accent,
        1.35,
        scale,
    );
    let uplink_start = Point::new(center.x, center.y - 1.1 * scale);
    let uplink_tip = Point::new(center.x, center.y - 6.9 * scale);
    frame.stroke(
        &line_path(uplink_start, uplink_tip),
        scaled_stroke(accent, 1.45, scale),
    );
    draw_arrow_head(
        frame,
        uplink_tip,
        0.0,
        -1.0,
        2.4 * scale,
        1.7 * scale,
        accent,
    );
}

fn draw_switch(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    primary: Color,
    accent: Color,
    scale: f32,
) {
    let body = canvas::Path::rounded_rectangle(
        Point::new(center.x - 6.5 * scale, center.y - 4.6 * scale),
        Size::new(13.0 * scale, 9.2 * scale),
        (1.2 * scale).max(0.55).into(),
    );
    frame.fill(&body, DATACOM_PALE_FILL);
    frame.stroke(&body, scaled_stroke(primary, 1.35, scale));
    draw_arrow_line(
        frame,
        Point::new(center.x - 4.5 * scale, center.y - 1.8 * scale),
        Point::new(center.x + 4.5 * scale, center.y - 1.8 * scale),
        accent,
        accent,
        1.45,
        scale,
    );
    draw_arrow_line(
        frame,
        Point::new(center.x + 4.5 * scale, center.y + 1.2 * scale),
        Point::new(center.x - 4.5 * scale, center.y + 1.2 * scale),
        accent,
        accent,
        1.45,
        scale,
    );
    for column in [-4.6_f32, -2.3, 0.0, 2.3, 4.6] {
        frame.fill(
            &canvas::Path::circle(
                Point::new(center.x + column * scale, center.y + 3.25 * scale),
                (0.62 * scale).max(0.35),
            ),
            primary,
        );
    }
}

fn draw_data_center_switch(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    primary: Color,
    accent: Color,
    scale: f32,
) {
    for row in [-5.7_f32, 2.2] {
        let blade = canvas::Path::rounded_rectangle(
            Point::new(center.x - 6.5 * scale, center.y + row * scale),
            Size::new(13.0 * scale, 3.5 * scale),
            (0.85 * scale).max(0.45).into(),
        );
        frame.fill(&blade, DATACOM_PALE_FILL);
        frame.stroke(&blade, scaled_stroke(primary, 1.25, scale));
        for column in [-4.8_f32, -2.4, 0.0, 2.4, 4.8] {
            frame.fill_rectangle(
                Point::new(
                    center.x + (column - 0.55) * scale,
                    center.y + (row + 1.35) * scale,
                ),
                Size::new((1.1 * scale).max(0.55), (0.9 * scale).max(0.45)),
                if column.abs() > 3.0 { accent } else { primary },
            );
        }
    }
    let fabric = canvas::Path::new(|builder| {
        builder.move_to(Point::new(center.x - 3.8 * scale, center.y - 2.2 * scale));
        builder.line_to(Point::new(center.x + 3.8 * scale, center.y + 2.2 * scale));
        builder.move_to(Point::new(center.x + 3.8 * scale, center.y - 2.2 * scale));
        builder.line_to(Point::new(center.x - 3.8 * scale, center.y + 2.2 * scale));
    });
    frame.stroke(&fabric, scaled_stroke(accent, 1.15, scale));
}

fn draw_firewall(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    primary: Color,
    accent: Color,
    scale: f32,
) {
    let shield = polygon_path(&scaled_points(
        center,
        scale,
        &[
            (0.0, -6.8),
            (6.0, -5.4),
            (6.0, 0.7),
            (4.9, 3.5),
            (0.0, 7.0),
            (-4.9, 3.5),
            (-6.0, 0.7),
            (-6.0, -5.4),
        ],
    ));
    frame.fill(&shield, DATACOM_PALE_FILL);
    frame.stroke(&shield, scaled_stroke(primary, 1.45, scale));
    for (left_x, right_x, y) in [
        (-5.1_f32, 5.1_f32, -2.6_f32),
        (-5.5, 5.5, 0.25),
        (-3.6, 3.6, 3.0),
    ] {
        frame.stroke(
            &line_path(
                Point::new(center.x + left_x * scale, center.y + y * scale),
                Point::new(center.x + right_x * scale, center.y + y * scale),
            ),
            scaled_stroke(accent, 1.05, scale),
        );
    }
    for (x, top, bottom) in [
        (-2.1_f32, -5.25_f32, -2.75_f32),
        (2.55, -5.2, -2.75),
        (-2.75, -2.45, 0.05),
        (2.2, -2.45, 0.05),
        (-1.75, 0.45, 2.8),
        (1.75, 0.45, 2.8),
    ] {
        frame.stroke(
            &line_path(
                Point::new(center.x + x * scale, center.y + top * scale),
                Point::new(center.x + x * scale, center.y + bottom * scale),
            ),
            scaled_stroke(accent, 1.0, scale),
        );
    }
}

fn draw_wlan(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    primary: Color,
    accent: Color,
    scale: f32,
) {
    let origin = Point::new(center.x, center.y + 5.0 * scale);
    draw_wireless_waves(frame, origin, accent, scale);
    frame.fill(
        &canvas::Path::circle(origin, (1.45 * scale).max(0.6)),
        primary,
    );
    frame.stroke(
        &line_path(
            Point::new(origin.x, origin.y),
            Point::new(origin.x, center.y - 2.2 * scale),
        ),
        scaled_stroke(primary, 1.35, scale),
    );
    let diamond = polygon_path(&scaled_points(
        center,
        scale,
        &[(0.0, -6.7), (1.7, -4.6), (0.0, -2.5), (-1.7, -4.6)],
    ));
    frame.fill(&diamond, DATACOM_PALE_FILL);
    frame.stroke(&diamond, scaled_stroke(primary, 1.2, scale));
}

fn draw_access_controller(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    primary: Color,
    accent: Color,
    scale: f32,
) {
    let origin = Point::new(center.x, center.y + 1.2 * scale);
    draw_wireless_waves(frame, origin, accent, scale);
    let controller = canvas::Path::rounded_rectangle(
        Point::new(center.x - 5.8 * scale, center.y + 1.8 * scale),
        Size::new(11.6 * scale, 4.5 * scale),
        (1.0 * scale).max(0.5).into(),
    );
    frame.fill(&controller, DATACOM_PALE_FILL);
    frame.stroke(&controller, scaled_stroke(primary, 1.3, scale));
    frame.stroke(
        &line_path(
            Point::new(center.x - 3.6 * scale, center.y + 3.5 * scale),
            Point::new(center.x + 1.4 * scale, center.y + 3.5 * scale),
        ),
        scaled_stroke(accent, 1.2, scale),
    );
    for column in [3.1_f32, 4.7] {
        frame.fill(
            &canvas::Path::circle(
                Point::new(center.x + column * scale, center.y + 3.6 * scale),
                (0.55 * scale).max(0.3),
            ),
            primary,
        );
    }
}

fn draw_access_point(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    primary: Color,
    accent: Color,
    scale: f32,
) {
    let origin = Point::new(center.x, center.y + 5.2 * scale);
    draw_wireless_waves(frame, origin, accent, scale);
    let base = canvas::Path::rounded_rectangle(
        Point::new(center.x - 4.4 * scale, center.y + 4.1 * scale),
        Size::new(8.8 * scale, 2.8 * scale),
        (1.2 * scale).max(0.55).into(),
    );
    frame.fill(&base, DATACOM_PALE_FILL);
    frame.stroke(&base, scaled_stroke(primary, 1.35, scale));
    frame.fill(
        &canvas::Path::circle(
            Point::new(center.x, center.y + 5.45 * scale),
            (0.85 * scale).max(0.35),
        ),
        primary,
    );
}

fn draw_wireless_waves(
    frame: &mut canvas::Frame<iced::Renderer>,
    origin: Point,
    color: Color,
    scale: f32,
) {
    for radius in [3.2_f32, 5.1, 7.0] {
        let points = arc_points(
            origin,
            radius * scale,
            -142.0_f32.to_radians(),
            -38.0_f32.to_radians(),
            10,
        );
        frame.stroke(&polyline_path(&points), scaled_stroke(color, 1.35, scale));
    }
}

fn draw_server(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    primary: Color,
    accent: Color,
    scale: f32,
) {
    let rack = canvas::Path::rounded_rectangle(
        Point::new(center.x - 5.0 * scale, center.y - 6.7 * scale),
        Size::new(10.0 * scale, 13.4 * scale),
        (1.25 * scale).max(0.55).into(),
    );
    frame.fill(&rack, DATACOM_PALE_FILL);
    frame.stroke(&rack, scaled_stroke(primary, 1.4, scale));
    for y in [-2.25_f32, 2.25] {
        frame.stroke(
            &line_path(
                Point::new(center.x - 4.1 * scale, center.y + y * scale),
                Point::new(center.x + 4.1 * scale, center.y + y * scale),
            ),
            scaled_stroke(primary, 1.05, scale),
        );
    }
    for y in [-4.45_f32, 0.05, 4.45] {
        frame.stroke(
            &line_path(
                Point::new(center.x - 2.8 * scale, center.y + y * scale),
                Point::new(center.x + 0.5 * scale, center.y + y * scale),
            ),
            scaled_stroke(primary, 1.25, scale),
        );
        frame.fill(
            &canvas::Path::circle(
                Point::new(center.x + 2.7 * scale, center.y + y * scale),
                (0.62 * scale).max(0.32),
            ),
            accent,
        );
    }
}

fn draw_cloud(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    primary: Color,
    scale: f32,
) {
    let cloud = polygon_path(&scaled_points(
        center,
        scale,
        &[
            (-6.7, 4.4),
            (-6.9, 2.8),
            (-6.4, 1.1),
            (-5.3, -0.3),
            (-4.8, -2.0),
            (-3.5, -3.5),
            (-1.7, -4.4),
            (0.2, -4.7),
            (2.0, -4.1),
            (3.3, -3.2),
            (5.0, -2.8),
            (6.3, -1.7),
            (7.0, -0.1),
            (6.9, 1.7),
            (6.0, 3.2),
            (4.7, 4.1),
            (2.8, 4.4),
            (0.8, 4.0),
            (-1.5, 4.4),
            (-3.8, 4.0),
            (-5.6, 4.7),
        ],
    ));
    frame.fill(&cloud, DATACOM_PALE_FILL);
    frame.stroke(&cloud, scaled_stroke(primary, 1.45, scale));
}

fn draw_other_device(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    primary: Color,
    accent: Color,
    scale: f32,
) {
    let chassis = canvas::Path::rounded_rectangle(
        Point::new(center.x - 6.1 * scale, center.y - 4.7 * scale),
        Size::new(12.2 * scale, 9.4 * scale),
        (1.3 * scale).max(0.55).into(),
    );
    frame.fill(&chassis, DATACOM_PALE_FILL);
    frame.stroke(&chassis, scaled_stroke(primary, 1.35, scale));
    for column in [-3.7_f32, 0.0, 3.7] {
        frame.fill_rectangle(
            Point::new(center.x + (column - 0.85) * scale, center.y + 2.25 * scale),
            Size::new((1.7 * scale).max(0.65), (1.5 * scale).max(0.55)),
            accent,
        );
    }
    draw_arrow_line(
        frame,
        Point::new(center.x - 3.7 * scale, center.y - 0.4 * scale),
        Point::new(center.x + 3.7 * scale, center.y - 0.4 * scale),
        accent,
        accent,
        1.35,
        scale,
    );
}

fn scaled_stroke(color: Color, width: f32, scale: f32) -> canvas::Stroke<'static> {
    canvas::Stroke::default()
        .with_color(color)
        .with_width((width * scale).clamp(0.85, 2.2))
        .with_line_cap(canvas::LineCap::Round)
        .with_line_join(canvas::LineJoin::Round)
}

#[allow(clippy::too_many_arguments)]
fn draw_arrow_line(
    frame: &mut canvas::Frame<iced::Renderer>,
    start: Point,
    end: Point,
    line_color: Color,
    head_color: Color,
    width: f32,
    scale: f32,
) {
    frame.stroke(
        &line_path(start, end),
        scaled_stroke(line_color, width, scale),
    );
    let delta_x = end.x - start.x;
    let delta_y = end.y - start.y;
    let length = delta_x.hypot(delta_y);
    if length > f32::EPSILON {
        draw_arrow_head(
            frame,
            end,
            delta_x / length,
            delta_y / length,
            2.15 * scale,
            1.45 * scale,
            head_color,
        );
    }
}

fn draw_arrow_head(
    frame: &mut canvas::Frame<iced::Renderer>,
    tip: Point,
    direction_x: f32,
    direction_y: f32,
    length: f32,
    half_width: f32,
    color: Color,
) {
    let base_x = tip.x - direction_x * length;
    let base_y = tip.y - direction_y * length;
    let perpendicular_x = -direction_y;
    let perpendicular_y = direction_x;
    frame.fill(
        &polygon_path(&[
            tip,
            Point::new(
                base_x + perpendicular_x * half_width,
                base_y + perpendicular_y * half_width,
            ),
            Point::new(
                base_x - perpendicular_x * half_width,
                base_y - perpendicular_y * half_width,
            ),
        ]),
        color,
    );
}

fn line_path(start: Point, end: Point) -> canvas::Path {
    canvas::Path::new(|builder| {
        builder.move_to(start);
        builder.line_to(end);
    })
}

fn polyline_path(points: &[Point]) -> canvas::Path {
    canvas::Path::new(|builder| {
        if let Some(&first) = points.first() {
            builder.move_to(first);
            for &point in &points[1..] {
                builder.line_to(point);
            }
        }
    })
}

fn polygon_path(points: &[Point]) -> canvas::Path {
    canvas::Path::new(|builder| {
        if let Some(&first) = points.first() {
            builder.move_to(first);
            for &point in &points[1..] {
                builder.line_to(point);
            }
            builder.close();
        }
    })
}

fn scaled_points(center: Point, scale: f32, points: &[(f32, f32)]) -> Vec<Point> {
    points
        .iter()
        .map(|&(x, y)| Point::new(center.x + x * scale, center.y + y * scale))
        .collect()
}

fn arc_points(
    center: Point,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    steps: usize,
) -> Vec<Point> {
    let steps = steps.max(1);
    (0..=steps)
        .map(|step| {
            let fraction = step as f32 / steps as f32;
            let angle = start_angle + (end_angle - start_angle) * fraction;
            Point::new(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use topo_core::{Limits, Point as WorldPoint};
    use topo_render::{node_shape_unit_points, Scene};

    fn scene_from_json(value: serde_json::Value, positions: &[WorldPoint]) -> Scene {
        let bytes = serde_json::to_vec(&value).expect("test graph serializes");
        let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false)
            .expect("graph validates");
        Scene::from_validated(&package, positions, &|| false).expect("scene builds")
    }

    fn live_primitives(geometry: &iced_tiny_skia::Geometry) -> &[iced_tiny_skia::Primitive] {
        match geometry {
            iced_tiny_skia::Geometry::Live { primitives, .. } => primitives,
            iced_tiny_skia::Geometry::Cache(_) => panic!("geometry should be live"),
        }
    }

    #[test]
    fn datacom_glyph_uses_only_declared_device_type() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "datacom-glyphs",
                "name": "Datacom glyphs",
                "nodes": [
                    {
                        "id": "router",
                        "name": "router",
                        "tier": "unknown",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {"device_type": "router"}
                        }
                    },
                    {
                        "id": "name-only",
                        "name": "router switch firewall AP 01",
                        "tier": "unknown",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "unknown-type",
                        "name": "device",
                        "tier": "unknown",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {"device_type": "custom-appliance"}
                        }
                    }
                ],
                "ports": [],
                "links": []
            }),
            &[
                WorldPoint::new(0.0, 0.0),
                WorldPoint::new(60.0, 0.0),
                WorldPoint::new(120.0, 0.0),
            ],
        );

        assert_eq!(device_glyph(scene.datacom(), 0), Some(DeviceGlyph::Router));
        assert_eq!(device_glyph(scene.datacom(), 1), None);
        assert_eq!(device_glyph(scene.datacom(), 2), Some(DeviceGlyph::Other));
    }

    #[test]
    fn datacom_icon_uses_inherited_outline_without_changing_node_tier() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "datacom-outline",
                "name": "Datacom outline",
                "nodes": [{
                    "id": "fw",
                    "name": "FW",
                    "tier": "unknown",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {"device_type": "firewall"}
                    }
                }],
                "ports": [],
                "links": []
            }),
            &[WorldPoint::new(0.0, 0.0)],
        );
        let node = &scene.snapshot().nodes[0];
        let outline_tier = scene.node_outline_tier(0);
        let style = NodeRenderStyle::from_zoom(0.97);
        let center = Point::new(120.0, 90.0);
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(240.0, 180.0));

        draw_datacom_device(
            &mut frame,
            node,
            outline_tier,
            center,
            false,
            style,
            device_glyph(scene.datacom(), 0).expect("declared glyph"),
        );

        assert_eq!(node.tier, Tier::Unknown);
        assert_eq!(outline_tier, Tier::Aggregation);
        let geometry = frame.into_geometry();
        let primitives = live_primitives(&geometry);
        if !matches!(
            primitives.first(),
            Some(iced_tiny_skia::Primitive::Fill { .. })
        ) {
            panic!("node background should be the first primitive");
        }
        let bounds = primitives[0].visible_bounds();
        let expected_x = node_shape_unit_points(outline_tier)
            .iter()
            .map(|unit| center.x + unit.0 as f32 * style.radius)
            .fold(f32::INFINITY, f32::min);
        let expected_y = node_shape_unit_points(outline_tier)
            .iter()
            .map(|unit| center.y + unit.1 as f32 * style.radius)
            .fold(f32::INFINITY, f32::min);
        let expected_width = node_shape_unit_points(outline_tier)
            .iter()
            .map(|unit| center.x + unit.0 as f32 * style.radius)
            .fold(f32::NEG_INFINITY, f32::max)
            - expected_x;
        let expected_height = node_shape_unit_points(outline_tier)
            .iter()
            .map(|unit| center.y + unit.1 as f32 * style.radius)
            .fold(f32::NEG_INFINITY, f32::max)
            - expected_y;
        let radius = style.radius;
        assert!(radius > 0.0);
        assert!((bounds.x - expected_x).abs() < 1.0e-3);
        assert!((bounds.y - expected_y).abs() < 1.0e-3);
        assert!((bounds.width - expected_width).abs() < 1.0e-3);
        assert!((bounds.height - expected_height).abs() < 1.0e-3);
        assert!(primitives.len() > 4);
    }
}
