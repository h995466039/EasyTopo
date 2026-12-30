use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

mod datacom;
mod datacom_labels;
mod drag_overlay;
mod incident_focus;
mod selection;

use iced::mouse;
use iced::widget::canvas;
use iced::widget::image::Handle;
use iced::{window, Color, Point, Rectangle, Size};
use topo_core::{Direction, LinkIndex, NodeIndex, Point as WorldPoint, Status, Tier};
use topo_render::{
    aggregate_radius_logical, node_radius_logical_for_zoom, node_shape_unit_points, DetailLevel,
    LinkGeometry, LogicalRect, Projection, Scene, TileContentKey, TileCoord, WorldRect,
};

use crate::analysis::{IncidentAnalysis, IncidentSource};
use crate::pipeline::GroupBox;
use crate::replay::PreviewTransform;
use drag_overlay::{
    disable_drag_antialiasing, draw_drag_links, logical_runs_path, moved_geometry_point,
    prepare_drag_links, PreparedDragLinks,
};

pub const CANVAS_BACKGROUND: Color = Color::from_rgb8(244, 246, 248);
pub const INK: Color = Color::from_rgb8(23, 35, 51);
pub const SECONDARY_INK: Color = Color::from_rgb8(74, 91, 112);
pub const SELECTED: Color = Color::from_rgb8(19, 93, 193);
pub const HOVERED: Color = Color::from_rgb8(47, 122, 214);
pub const GROUP_BORDER: Color = Color::from_rgb8(184, 196, 211);
pub const GROUP_TITLE_BG: Color = Color::from_rgb8(255, 255, 255);
const INCIDENT_RED: Color = Color::from_rgb8(179, 36, 50);
const INCIDENT_AMBER: Color = Color::from_rgb8(217, 119, 6);
const INCIDENT_AMBER_INK: Color = Color::from_rgb8(146, 79, 0);
const INCIDENT_PURPLE: Color = Color::from_rgb8(124, 58, 237);
const NODE_ICON: Color = Color::from_rgb8(42, 57, 76);
const NODE_ICON_MUTED: Color = Color::from_rgb8(140, 153, 169);
const GROUP_TITLE_MIN_ZOOM: f64 = 0.25;
const LABEL_MIN_ZOOM: f64 = 0.32;
const STACKED_LABEL_MIN_ZOOM: f64 = 0.55;
const STACKED_LABEL_MAX_GROUPS: usize = 200;
const SHALLOW_GROUP_VERTICAL_RELIEF: f64 = 24.0;
const LABEL_GROUP_INSET: f64 = 7.0;
const LABEL_HEIGHT: f64 = 19.0;
const LABEL_HORIZONTAL_PADDING: f32 = 6.0;
const LABEL_ASCII_WIDTH_FACTOR: f32 = 0.68;
const NODE_GLYPH_REFERENCE_RADIUS: f32 = 16.0;
const INCIDENT_SOURCE_RING_OFFSET: f32 = 2.2;
const INCIDENT_OTHER_RING_OFFSET: f32 = 1.2;
const INCIDENT_SUPPORT_RING_OFFSET: f32 = 3.0;
const LINK_SOURCE_MARKER_CLEARANCE: f32 = 16.0;
const SOURCE_MARKER_WIDTH: f32 = 54.0;
const SOURCE_MARKER_HEIGHT: f32 = 22.0;
const SOURCE_MARKER_GAP: f32 = 5.0;
const SOURCE_MARKER_BADGE_MARGIN: f32 = 6.0;
const SOURCE_MARKER_RESERVED_MARGIN: f32 = 3.0;
const SOURCE_MARKER_POINTER_HALF_WIDTH: f32 = 4.0;
const LINK_SOURCE_POINTER_OFFSET: f32 = 2.0;
const SOURCE_MARKER_NODE_CLEARANCE: f32 = 6.0;
const SOURCE_MARKER_LINK_NEIGHBOR_BUDGET: usize = 128;
const SOURCE_MARKER_LINK_RAW_BUDGET: usize = 1024;
const SOURCE_MARKER_NODE_BUDGET: usize = 512;
// Max selected-link halo width 8.8 / 2 plus antialias margin.
const SOURCE_MARKER_NEIGHBOR_CLEARANCE: f64 = 5.6;
const SOURCE_MARKER_SOURCE_LINK_PADDING: f64 = 2.0;
const SOURCE_MARKER_POINTER_TARGET_RADIUS: f64 = 6.0;
const SOURCE_MARKER_SIDES: [SourceMarkerSide; 4] = [
    SourceMarkerSide::Above,
    SourceMarkerSide::Below,
    SourceMarkerSide::Right,
    SourceMarkerSide::Left,
];
const MARQUEE_FILL: Color = Color {
    r: 19.0 / 255.0,
    g: 93.0 / 255.0,
    b: 193.0 / 255.0,
    a: 38.0 / 255.0,
};

#[derive(Clone, Debug)]
pub struct TileDraw {
    pub coord: TileCoord,
    pub key: TileContentKey,
    pub handle: Handle,
}

pub use selection::{MarqueeMode, Selection, SelectionMarquee};

#[derive(Clone, Debug, PartialEq)]
pub enum Hover {
    None,
    Node {
        id: String,
    },
    Aggregate {
        key: String,
        member_ids: Vec<String>,
        center_world: WorldPoint,
    },
    Link {
        id: String,
    },
    Port {
        id: String,
        node_id: String,
        world_position: WorldPoint,
    },
}

impl Hover {
    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

#[derive(Clone, Debug)]
pub struct DragOverlay {
    pub group_id: Option<String>,
    pub moving_nodes: Vec<NodeIndex>,
    pub moving_links: Vec<LinkIndex>,
    pub delta_world: WorldPoint,
}

#[derive(Clone)]
pub struct PreviewModel {
    pub base_projection: Arc<Projection>,
    pub current_camera: topo_render::Camera,
    pub transform: PreviewTransform,
}

#[derive(Clone)]
pub struct CanvasModel {
    pub scene: Option<Arc<Scene>>,
    pub projection: Option<Arc<Projection>>,
    pub tiles: Arc<Vec<TileDraw>>,
    pub labels: Option<Arc<topo_render::LabelLayout>>,
    pub groups: Arc<Vec<GroupBox>>,
    pub preview: Option<PreviewModel>,
    pub selection: Selection,
    pub marquee: Option<SelectionMarquee>,
    pub hover: Hover,
    pub drag: Option<DragOverlay>,
    pub incident: Option<Arc<IncidentAnalysis>>,
    pub revision: u64,
    pub projection_generation: u64,
    pub ready: bool,
    pub keep_redrawing: bool,
    pub simplify_gesture: bool,
    pub pan_tool: bool,
    pub drawn_revision: Arc<AtomicU64>,
    pub drawn_ready_revision: Arc<AtomicU64>,
    pub drawn_projection_generation: Arc<AtomicU64>,
}

impl CanvasModel {
    pub fn empty(
        drawn_revision: Arc<AtomicU64>,
        drawn_ready_revision: Arc<AtomicU64>,
        drawn_projection_generation: Arc<AtomicU64>,
    ) -> Self {
        Self {
            scene: None,
            projection: None,
            tiles: Arc::new(Vec::new()),
            labels: None,
            groups: Arc::new(Vec::new()),
            preview: None,
            selection: Selection::None,
            marquee: None,
            hover: Hover::None,
            drag: None,
            incident: None,
            revision: 0,
            projection_generation: 0,
            ready: false,
            keep_redrawing: false,
            simplify_gesture: false,
            pan_tool: false,
            drawn_revision,
            drawn_ready_revision,
            drawn_projection_generation,
        }
    }
}

#[derive(Clone, Debug)]
pub enum CanvasEvent {
    PointerMoved {
        x: f64,
        y: f64,
    },
    PointerMovedOutside {
        x: f64,
        y: f64,
    },
    PointerLeft,
    ButtonPressed {
        button: mouse::Button,
        x: f64,
        y: f64,
    },
    ButtonReleased {
        button: mouse::Button,
        x: f64,
        y: f64,
    },
    ButtonReleasedOutside {
        button: mouse::Button,
        x: f64,
        y: f64,
    },
    Wheel {
        x: f64,
        y: f64,
        delta_x: f32,
        delta_y: f32,
        pixels: bool,
    },
}

#[derive(Clone)]
pub struct CanvasProgram {
    pub model: Arc<CanvasModel>,
}

struct ImageCanvasProgram {
    model: Arc<CanvasModel>,
}

fn snap_preview_tile_bounds(
    logical: LogicalRect,
    transform: PreviewTransform,
    dpi_scale: f64,
) -> Rectangle {
    let (left, top) = transform.apply(logical.x, logical.y);
    let (right, bottom) = transform.apply(logical.max_x(), logical.max_y());
    let left = (left * dpi_scale).round() / dpi_scale;
    let top = (top * dpi_scale).round() / dpi_scale;
    let right = (right * dpi_scale).round() / dpi_scale;
    let bottom = (bottom * dpi_scale).round() / dpi_scale;
    let left = left as f32;
    let top = top as f32;
    let right = right as f32;
    let bottom = bottom as f32;

    Rectangle::new(Point::new(left, top), Size::new(right - left, bottom - top))
}

pub fn topology_canvas(model: Arc<CanvasModel>) -> iced::Element<'static, crate::app::Message> {
    let background = iced::widget::container(iced::widget::space())
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .style(|_| iced::widget::container::Style {
            background: Some(CANVAS_BACKGROUND.into()),
            ..Default::default()
        });
    let images = canvas(ImageCanvasProgram {
        model: Arc::clone(&model),
    })
    .width(iced::Length::Fill)
    .height(iced::Length::Fill);
    let overlay = canvas(CanvasProgram { model })
        .width(iced::Length::Fill)
        .height(iced::Length::Fill);

    iced::widget::Stack::new()
        .push(background)
        .push(images)
        .push(overlay)
        .clip(true)
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .into()
}

struct AggregateCache {
    scene: Arc<Scene>,
    projection: Arc<Projection>,
    projection_generation: u64,
    zoom_bits: u64,
    center_x_bits: u64,
    center_y_bits: u64,
    viewport_width_bits: u64,
    viewport_height_bits: u64,
    view: Option<Arc<topo_render::AggregateView>>,
}

pub struct CanvasState {
    last_size: Option<Size>,
    published_size: Option<Size>,
    active_button: Option<mouse::Button>,
    last_inside: Option<Point>,
    aggregate_cache: Mutex<Option<AggregateCache>>,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            last_size: None,
            published_size: None,
            active_button: None,
            last_inside: None,
            aggregate_cache: Mutex::new(None),
        }
    }
}

impl canvas::Program<crate::app::Message> for ImageCanvasProgram {
    type State = ();

    fn update(
        &self,
        _state: &mut Self::State,
        _event: &canvas::Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<crate::app::Message>> {
        None
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let Some(projection) = self.model.projection.as_ref() else {
            return Vec::new();
        };
        if self.model.tiles.is_empty() {
            return Vec::new();
        }
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        if let Some(preview) = &self.model.preview {
            let dpi_scale = preview.base_projection.viewport().dpi_scale;
            for tile in self.model.tiles.iter() {
                let logical = preview
                    .base_projection
                    .tile_screen_bounds_logical(tile.coord);
                let target = snap_preview_tile_bounds(logical, preview.transform, dpi_scale);
                if target.x + target.width >= 0.0
                    && target.y + target.height >= 0.0
                    && target.x <= bounds.width
                    && target.y <= bounds.height
                {
                    let mut image: iced::widget::canvas::Image = (&tile.handle).into();
                    image.snap = true;
                    if self.model.simplify_gesture {
                        image.filter_method = iced::widget::image::FilterMethod::Nearest;
                    }
                    frame.draw_image(target, image);
                }
            }
        } else {
            for tile in self.model.tiles.iter() {
                let logical = projection.tile_screen_bounds_logical(tile.coord);
                if logical.max_x() >= 0.0
                    && logical.max_y() >= 0.0
                    && logical.min_x() <= f64::from(bounds.width)
                    && logical.min_y() <= f64::from(bounds.height)
                {
                    frame.draw_image(
                        Rectangle::new(
                            Point::new(logical.x as f32, logical.y as f32),
                            Size::new(logical.width as f32, logical.height as f32),
                        ),
                        &tile.handle,
                    );
                }
            }
        }

        vec![frame.into_geometry()]
    }
}

impl canvas::Program<crate::app::Message> for CanvasProgram {
    type State = CanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<crate::app::Message>> {
        match event {
            canvas::Event::Window(window::Event::Resized(_))
            | canvas::Event::Window(window::Event::RedrawRequested(_)) => {
                let size = bounds.size();
                state.last_size = Some(size);
                if state.published_size != Some(size) {
                    state.published_size = Some(size);
                    return Some(canvas::Action::publish(crate::app::Message::CanvasSize {
                        width: f64::from(size.width),
                        height: f64::from(size.height),
                    }));
                }
                if self.model.keep_redrawing {
                    return Some(canvas::Action::request_redraw());
                }
            }
            canvas::Event::Mouse(mouse_event) => {
                let message = match mouse_event {
                    mouse::Event::CursorMoved { position } => {
                        let (point, outside) = if let Some(point) = cursor.position_in(bounds) {
                            (Some(point), false)
                        } else if state.active_button.is_some() {
                            (Some(clamp_to_bounds(*position, bounds)), true)
                        } else {
                            (None, true)
                        };
                        if let Some(point) = point {
                            state.last_inside = Some(point);
                            let event = if outside {
                                CanvasEvent::PointerMovedOutside {
                                    x: f64::from(point.x),
                                    y: f64::from(point.y),
                                }
                            } else {
                                CanvasEvent::PointerMoved {
                                    x: f64::from(point.x),
                                    y: f64::from(point.y),
                                }
                            };
                            Some(crate::app::Message::CanvasEvent(event))
                        } else if state.last_inside.take().is_some() {
                            Some(crate::app::Message::CanvasEvent(CanvasEvent::PointerLeft))
                        } else {
                            None
                        }
                    }
                    mouse::Event::CursorLeft => {
                        // Keep the held-button release anchor, but still cancel click chains.
                        if state.active_button.is_none() {
                            state.last_inside = None;
                        }
                        Some(crate::app::Message::CanvasEvent(CanvasEvent::PointerLeft))
                    }
                    mouse::Event::ButtonPressed(button) => {
                        let point = cursor.position_in(bounds);
                        if let Some(point) = point {
                            state.active_button = Some(*button);
                            state.last_inside = Some(point);
                            Some(crate::app::Message::CanvasEvent(
                                CanvasEvent::ButtonPressed {
                                    button: *button,
                                    x: f64::from(point.x),
                                    y: f64::from(point.y),
                                },
                            ))
                        } else {
                            None
                        }
                    }
                    mouse::Event::ButtonReleased(button) => {
                        let was_active = state.active_button == Some(*button);
                        if !was_active {
                            return None;
                        }
                        let (point, outside) = if let Some(point) = cursor.position_in(bounds) {
                            (point, false)
                        } else {
                            (
                                cursor
                                    .position()
                                    .map(|position| clamp_to_bounds(position, bounds))
                                    .or(state.last_inside)
                                    .unwrap_or(Point::ORIGIN),
                                true,
                            )
                        };
                        state.active_button = None;
                        state.last_inside = Some(point);
                        let event = if outside {
                            CanvasEvent::ButtonReleasedOutside {
                                button: *button,
                                x: f64::from(point.x),
                                y: f64::from(point.y),
                            }
                        } else {
                            CanvasEvent::ButtonReleased {
                                button: *button,
                                x: f64::from(point.x),
                                y: f64::from(point.y),
                            }
                        };
                        Some(crate::app::Message::CanvasEvent(event))
                    }
                    mouse::Event::WheelScrolled { delta } => {
                        cursor.position_in(bounds).map(|point| {
                            let (delta_x, delta_y, pixels) = match delta {
                                mouse::ScrollDelta::Lines { x, y } => (*x, *y, false),
                                mouse::ScrollDelta::Pixels { x, y } => (*x, *y, true),
                            };
                            crate::app::Message::CanvasEvent(CanvasEvent::Wheel {
                                x: f64::from(point.x),
                                y: f64::from(point.y),
                                delta_x,
                                delta_y,
                                pixels,
                            })
                        })
                    }
                    mouse::Event::CursorEntered => None,
                };
                return message.map(canvas::Action::publish);
            }
            _ => {}
        }
        None
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let mut isolated_drag_layers = Vec::new();
        let Some(scene) = self.model.scene.as_ref() else {
            draw_empty_state(&mut frame);
            store_drawn_state(&self.model, false, false);
            return vec![frame.into_geometry()];
        };
        let Some(projection) = self.model.projection.as_ref() else {
            draw_empty_state(&mut frame);
            store_drawn_state(&self.model, false, false);
            return vec![frame.into_geometry()];
        };

        if let Some(preview) = &self.model.preview {
            let transform = ViewTransform::from_camera(
                preview.current_camera,
                preview.base_projection.viewport(),
            );
            let aggregate_view = aggregate_view_cached(
                state,
                scene,
                &preview.base_projection,
                self.model.projection_generation,
            );
            let title_scale =
                (preview.current_camera.zoom / preview.base_projection.camera().zoom) as f32;
            if let Some(incident) = self.model.incident.as_deref() {
                draw_incident_veil(&mut frame);
                draw_incident_links(
                    &mut frame,
                    scene,
                    projection,
                    transform,
                    incident,
                    self.model.simplify_gesture,
                    None,
                );
                incident_focus::draw_selected_basis_links(
                    &mut frame,
                    scene,
                    projection,
                    transform,
                    incident,
                    &self.model.selection,
                    aggregate_view.is_some(),
                    None,
                );
            }
            draw_link_overlays(
                &mut frame,
                scene,
                projection,
                transform,
                &self.model.selection,
                &self.model.hover,
                None,
            );
            if let Some(incident) = self.model.incident.as_deref() {
                draw_incident_source_link(
                    &mut frame,
                    scene,
                    projection,
                    transform,
                    incident,
                    &self.model.selection,
                    None,
                );
            }
            let title_placements = draw_group_boxes(
                &mut frame,
                scene,
                projection,
                &self.model.groups,
                transform,
                title_scale,
                &self.model.selection,
                None,
                self.model.simplify_gesture,
            );
            let source_marker = self.model.incident.as_deref().and_then(|incident| {
                incident_source_marker(
                    scene,
                    projection,
                    transform,
                    incident,
                    frame.width(),
                    frame.height(),
                    &title_placements,
                    None,
                )
            });
            if let Some(incident) = self.model.incident.as_deref() {
                draw_incident_groups(
                    &mut frame,
                    scene,
                    projection,
                    &self.model.groups,
                    transform,
                    incident,
                    self.model.simplify_gesture,
                    None,
                );
            }
            let mut visible_nodes = Vec::new();
            if let Some(view) = aggregate_view.as_deref() {
                draw_representations(
                    &mut frame,
                    scene,
                    projection,
                    &view.representations,
                    transform,
                    self.model.incident.as_deref(),
                );
            } else {
                visible_nodes = visible_nodes_in_view(
                    scene,
                    projection,
                    transform,
                    frame.width(),
                    frame.height(),
                    None,
                );
                draw_visible_nodes(
                    &mut frame,
                    scene,
                    &visible_nodes,
                    transform,
                    self.model.incident.as_deref(),
                );
            }
            let label_placements = draw_labels(
                &mut frame,
                self.model.labels.as_deref(),
                scene,
                projection,
                &self.model.groups,
                transform,
                Some(&preview.transform),
                None,
                &title_placements,
                source_marker,
            );
            datacom_labels::draw_annotations_with_source_marker(
                datacom_labels::AnnotationContext {
                    frame: &mut frame,
                    scene,
                    projection,
                    transform,
                    groups: &self.model.groups,
                    title_placements: &title_placements,
                    label_placements: &label_placements,
                    visible_nodes: &visible_nodes,
                    selection: &self.model.selection,
                    hover: &self.model.hover,
                    drag: None,
                    prepared_drag_links: None,
                    incident: self.model.incident.as_deref(),
                    simplify_gesture: self.model.simplify_gesture,
                    aggregate_view_active: aggregate_view.is_some(),
                },
                source_marker.map(|marker| marker.reserved_rect),
            );
            draw_overlays(
                &mut frame,
                OverlayContext {
                    scene,
                    projection,
                    transform,
                    aggregate_view: aggregate_view.as_deref(),
                },
                &self.model.selection,
                &self.model.hover,
                None,
            );
            if let Some(incident) = self.model.incident.as_deref() {
                draw_incident_nodes(
                    &mut frame,
                    scene,
                    projection,
                    transform,
                    incident,
                    self.model.simplify_gesture,
                    None,
                );
                draw_incident_source_marker_cached(&mut frame, incident, source_marker);
            }
            store_drawn_state(&self.model, false, false);
        } else {
            let transform = ViewTransform::from_projection(projection);
            let aggregate_view =
                aggregate_view_cached(state, scene, projection, self.model.projection_generation);
            let prepared_drag_links = self.model.drag.as_ref().map(|drag| {
                prepare_drag_links(
                    scene,
                    projection,
                    transform,
                    drag,
                    frame.width(),
                    frame.height(),
                )
            });
            if self.model.incident.is_some() {
                draw_incident_veil(&mut frame);
            }
            // Dynamic links stay above the incident veil and below every link highlight.
            if let Some(prepared) = prepared_drag_links.as_ref() {
                if prepared.should_isolate_antialiasing(transform.viewport.dpi_scale) {
                    let mut drag_frame = canvas::Frame::new(renderer, bounds.size());
                    draw_drag_links(&mut drag_frame, prepared);
                    if self.model.incident.is_some() {
                        isolated_drag_layers.push(
                            std::mem::replace(
                                &mut frame,
                                canvas::Frame::new(renderer, bounds.size()),
                            )
                            .into_geometry(),
                        );
                    }
                    isolated_drag_layers
                        .push(disable_drag_antialiasing(drag_frame.into_geometry()));
                } else {
                    draw_drag_links(&mut frame, prepared);
                }
            }
            if let Some(incident) = self.model.incident.as_deref() {
                draw_incident_links(
                    &mut frame,
                    scene,
                    projection,
                    transform,
                    incident,
                    self.model.simplify_gesture,
                    prepared_drag_links.as_ref(),
                );
                incident_focus::draw_selected_basis_links(
                    &mut frame,
                    scene,
                    projection,
                    transform,
                    incident,
                    &self.model.selection,
                    aggregate_view.is_some(),
                    prepared_drag_links.as_ref(),
                );
            }
            draw_link_overlays(
                &mut frame,
                scene,
                projection,
                transform,
                &self.model.selection,
                &self.model.hover,
                prepared_drag_links.as_ref(),
            );
            if let Some(incident) = self.model.incident.as_deref() {
                draw_incident_source_link(
                    &mut frame,
                    scene,
                    projection,
                    transform,
                    incident,
                    &self.model.selection,
                    prepared_drag_links.as_ref(),
                );
            }
            let title_placements = draw_group_boxes(
                &mut frame,
                scene,
                projection,
                &self.model.groups,
                transform,
                1.0,
                &self.model.selection,
                self.model.drag.as_ref(),
                self.model.simplify_gesture,
            );
            let source_marker = self.model.incident.as_deref().and_then(|incident| {
                incident_source_marker_with_prepared(
                    scene,
                    projection,
                    transform,
                    incident,
                    frame.width(),
                    frame.height(),
                    &title_placements,
                    self.model.drag.as_ref(),
                    prepared_drag_links.as_ref(),
                )
            });
            if let Some(incident) = self.model.incident.as_deref() {
                draw_incident_groups(
                    &mut frame,
                    scene,
                    projection,
                    &self.model.groups,
                    transform,
                    incident,
                    self.model.simplify_gesture,
                    self.model.drag.as_ref(),
                );
            }
            let mut visible_nodes = Vec::new();
            if let Some(view) = aggregate_view.as_deref() {
                draw_representations(
                    &mut frame,
                    scene,
                    projection,
                    &view.representations,
                    transform,
                    self.model.incident.as_deref(),
                );
            } else {
                visible_nodes = visible_nodes_in_view(
                    scene,
                    projection,
                    transform,
                    frame.width(),
                    frame.height(),
                    self.model.drag.as_ref(),
                );
                draw_visible_nodes(
                    &mut frame,
                    scene,
                    &visible_nodes,
                    transform,
                    self.model.incident.as_deref(),
                );
            }
            let label_placements = draw_labels(
                &mut frame,
                self.model.labels.as_deref(),
                scene,
                projection,
                &self.model.groups,
                transform,
                None,
                self.model.drag.as_ref(),
                &title_placements,
                source_marker,
            );
            datacom_labels::draw_annotations_with_source_marker(
                datacom_labels::AnnotationContext {
                    frame: &mut frame,
                    scene,
                    projection,
                    transform,
                    groups: &self.model.groups,
                    title_placements: &title_placements,
                    label_placements: &label_placements,
                    visible_nodes: &visible_nodes,
                    selection: &self.model.selection,
                    hover: &self.model.hover,
                    drag: self.model.drag.as_ref(),
                    prepared_drag_links: prepared_drag_links.as_ref(),
                    incident: self.model.incident.as_deref(),
                    simplify_gesture: self.model.simplify_gesture,
                    aggregate_view_active: aggregate_view.is_some(),
                },
                source_marker.map(|marker| marker.reserved_rect),
            );
            draw_overlays(
                &mut frame,
                OverlayContext {
                    scene,
                    projection,
                    transform,
                    aggregate_view: aggregate_view.as_deref(),
                },
                &self.model.selection,
                &self.model.hover,
                self.model.drag.as_ref(),
            );
            if let Some(incident) = self.model.incident.as_deref() {
                draw_incident_nodes(
                    &mut frame,
                    scene,
                    projection,
                    transform,
                    incident,
                    self.model.simplify_gesture,
                    self.model.drag.as_ref(),
                );
                draw_incident_source_marker_cached(&mut frame, incident, source_marker);
            }

            let has_content =
                !scene.snapshot().nodes.is_empty() || !scene.snapshot().links.is_empty();
            let ready = self.model.ready && has_content && !self.model.tiles.is_empty();
            store_drawn_state(&self.model, true, ready);
        }

        if let Some(marquee) = self.model.marquee.as_ref().filter(|marquee| marquee.active) {
            draw_selection_marquee(&mut frame, marquee);
        }
        isolated_drag_layers.push(frame.into_geometry());
        isolated_drag_layers
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let Some(_) = cursor.position_in(bounds) else {
            return mouse::Interaction::default();
        };
        if self
            .model
            .marquee
            .as_ref()
            .is_some_and(|marquee| marquee.active)
        {
            return mouse::Interaction::Crosshair;
        }
        if state.active_button.is_some() || self.model.drag.is_some() {
            return mouse::Interaction::Grabbing;
        }
        if self.model.pan_tool {
            return mouse::Interaction::Grab;
        }
        match self.model.hover {
            Hover::None => {
                if self.model.scene.is_some() && self.model.projection.is_some() {
                    mouse::Interaction::Grab
                } else {
                    mouse::Interaction::default()
                }
            }
            Hover::Node { .. }
            | Hover::Aggregate { .. }
            | Hover::Link { .. }
            | Hover::Port { .. } => mouse::Interaction::Pointer,
        }
    }
}

fn clamp_to_bounds(position: Point, bounds: Rectangle) -> Point {
    Point::new(
        (position.x - bounds.x).clamp(0.0, bounds.width),
        (position.y - bounds.y).clamp(0.0, bounds.height),
    )
}

fn aggregate_view_cached(
    state: &CanvasState,
    scene: &Arc<Scene>,
    projection: &Arc<Projection>,
    projection_generation: u64,
) -> Option<Arc<topo_render::AggregateView>> {
    let camera = projection.camera();
    let viewport = projection.viewport();
    let zoom_bits = camera.zoom.to_bits();
    let center_x_bits = camera.center_world.x.to_bits();
    let center_y_bits = camera.center_world.y.to_bits();
    let viewport_width_bits = viewport.logical_width.to_bits();
    let viewport_height_bits = viewport.logical_height.to_bits();
    if let Ok(mut cache) = state.aggregate_cache.lock() {
        if let Some(cache) = cache.as_ref() {
            if Arc::ptr_eq(&cache.scene, scene)
                && Arc::ptr_eq(&cache.projection, projection)
                && cache.projection_generation == projection_generation
                && cache.zoom_bits == zoom_bits
                && cache.center_x_bits == center_x_bits
                && cache.center_y_bits == center_y_bits
                && cache.viewport_width_bits == viewport_width_bits
                && cache.viewport_height_bits == viewport_height_bits
            {
                return cache.view.clone();
            }
        }
        let view = projection
            .aggregate_view(scene.as_ref(), &|| false)
            .ok()
            .flatten();
        *cache = Some(AggregateCache {
            scene: Arc::clone(scene),
            projection: Arc::clone(projection),
            projection_generation,
            zoom_bits,
            center_x_bits,
            center_y_bits,
            viewport_width_bits,
            viewport_height_bits,
            view: view.clone(),
        });
        return view;
    }

    projection
        .aggregate_view(scene.as_ref(), &|| false)
        .ok()
        .flatten()
}

fn visible_nodes_in_view(
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    frame_width: f32,
    frame_height: f32,
    drag: Option<&DragOverlay>,
) -> Vec<NodeIndex> {
    let style = NodeRenderStyle::from_zoom(transform.camera.zoom);
    let Some(bounds) = visible_world_bounds(
        transform,
        frame_width,
        frame_height,
        node_cull_margin(style.radius),
    ) else {
        return Vec::new();
    };
    let mut visible = scene.nodes_in_world_rect(bounds);
    visible.retain(|&index| {
        projection.node_draw_visible(index)
            && !drag.is_some_and(|drag| drag.moving_nodes.binary_search(&index).is_ok())
            && scene
                .node_position(index)
                .is_some_and(|position| world_point_in_rect(position, bounds))
    });
    let snapshot = scene.snapshot();
    visible.sort_by(|&left, &right| {
        snapshot.nodes[left as usize]
            .id
            .cmp(&snapshot.nodes[right as usize].id)
    });
    visible
}

fn world_point_in_rect(point: WorldPoint, rect: WorldRect) -> bool {
    point.x >= rect.min_x && point.x <= rect.max_x && point.y >= rect.min_y && point.y <= rect.max_y
}

fn group_draw_visible(scene: &Scene, projection: &Projection, group: &GroupBox) -> bool {
    group.member_ids.is_empty()
        || group.member_ids.iter().any(|id| {
            scene
                .node_index(id)
                .is_some_and(|node_index| node_group_visible(projection, node_index))
        })
}

fn node_group_visible(projection: &Projection, node_index: NodeIndex) -> bool {
    projection.node_filter_visible(node_index)
}

fn visible_world_bounds(
    transform: ViewTransform,
    frame_width: f32,
    frame_height: f32,
    screen_margin: f64,
) -> Option<WorldRect> {
    let zoom = transform.camera.zoom;
    if !zoom.is_finite() || zoom <= f64::EPSILON {
        return None;
    }
    let half_viewport_width = transform.viewport.logical_width * 0.5;
    let half_viewport_height = transform.viewport.logical_height * 0.5;
    let left = transform.camera.center_world.x + (-half_viewport_width) / zoom;
    let right =
        transform.camera.center_world.x + (f64::from(frame_width) - half_viewport_width) / zoom;
    let top = transform.camera.center_world.y + (-half_viewport_height) / zoom;
    let bottom =
        transform.camera.center_world.y + (f64::from(frame_height) - half_viewport_height) / zoom;
    let margin = (screen_margin / zoom).max(0.0);
    Some(WorldRect {
        min_x: left.min(right) - margin,
        max_x: left.max(right) + margin,
        min_y: top.min(bottom) - margin,
        max_y: top.max(bottom) + margin,
    })
}

fn store_drawn_state(model: &CanvasModel, projection_drawn: bool, ready_drawn: bool) {
    model
        .drawn_revision
        .store(model.revision, Ordering::Release);
    if projection_drawn {
        model
            .drawn_projection_generation
            .store(model.projection_generation, Ordering::Release);
    }
    if ready_drawn {
        model
            .drawn_ready_revision
            .store(model.revision, Ordering::Release);
    }
}

fn draw_empty_state(frame: &mut canvas::Frame<iced::Renderer>) {
    let title = text("拖入 .topo.json，或使用顶栏打开文件 / 打开样本", 16.0, INK);
    let mut title = title;
    title.position = Point::new(
        (frame.width() * 0.5 - 210.0).max(24.0),
        (frame.height() * 0.5 - 16.0).max(24.0),
    );
    frame.fill_text(title);
}

#[derive(Clone, Copy)]
struct ViewTransform {
    camera: topo_render::Camera,
    viewport: topo_render::Viewport,
}

impl ViewTransform {
    fn from_projection(projection: &Projection) -> Self {
        Self {
            camera: projection.camera(),
            viewport: projection.viewport(),
        }
    }

    fn from_camera(camera: topo_render::Camera, viewport: topo_render::Viewport) -> Self {
        Self { camera, viewport }
    }

    fn world_to_logical(self, world: WorldPoint) -> topo_render::LogicalPoint {
        topo_render::LogicalPoint::new(
            (world.x - self.camera.center_world.x) * self.camera.zoom
                + self.viewport.logical_width * 0.5,
            (world.y - self.camera.center_world.y) * self.camera.zoom
                + self.viewport.logical_height * 0.5,
        )
    }
}

#[derive(Clone, Copy)]
struct OverlayContext<'a> {
    scene: &'a Scene,
    projection: &'a Projection,
    transform: ViewTransform,
    aggregate_view: Option<&'a topo_render::AggregateView>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct NodeRenderStyle {
    radius: f32,
    detail: DetailLevel,
}

impl NodeRenderStyle {
    fn from_zoom(zoom: f64) -> Self {
        Self {
            radius: node_radius_logical_for_zoom(zoom) as f32,
            detail: DetailLevel::from_zoom(zoom),
        }
    }

    fn glyph_scale(self) -> f32 {
        self.radius / NODE_GLYPH_REFERENCE_RADIUS
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum OutlineStyle {
    Selected,
    Hovered,
    Group,
}

impl OutlineStyle {
    fn offset(self) -> f32 {
        match self {
            Self::Selected | Self::Group => 5.0,
            Self::Hovered => 3.5,
        }
    }

    fn width(self) -> f32 {
        match self {
            Self::Selected => 2.5,
            Self::Hovered | Self::Group => 1.8,
        }
    }
}

fn node_cull_margin(radius: f32) -> f64 {
    f64::from((radius * 1.25).max(radius + 8.0))
}

fn aggregate_cull_margin(count: usize) -> f64 {
    aggregate_radius_logical(count) + 10.0
}

fn point_in_frame(
    center: topo_render::LogicalPoint,
    margin: f64,
    frame_width: f32,
    frame_height: f32,
) -> bool {
    center.x.is_finite()
        && center.y.is_finite()
        && center.x >= -margin
        && center.y >= -margin
        && center.x <= f64::from(frame_width) + margin
        && center.y <= f64::from(frame_height) + margin
}

#[allow(clippy::too_many_arguments)]
fn draw_labels(
    frame: &mut canvas::Frame<iced::Renderer>,
    labels: Option<&topo_render::LabelLayout>,
    scene: &Scene,
    projection: &Projection,
    groups: &[GroupBox],
    transform: ViewTransform,
    preview_transform: Option<&PreviewTransform>,
    drag: Option<&DragOverlay>,
    title_placements: &[GroupTitlePlacement],
    source_marker: Option<IncidentSourceMarker>,
) -> Vec<NodeLabelPlacement> {
    let Some(labels) = labels else {
        return Vec::new();
    };
    if transform.camera.zoom < LABEL_MIN_ZOOM {
        return Vec::new();
    }
    let node_style = NodeRenderStyle::from_zoom(transform.camera.zoom);
    let node_label_clearance = f64::from(node_style.radius + 6.0);
    let stacked_labels =
        preview_transform.is_none() && transform.camera.zoom >= STACKED_LABEL_MIN_ZOOM;
    let shallow_groups_enabled =
        preview_transform.is_none() && groups.len() <= STACKED_LABEL_MAX_GROUPS;
    let group_rects = if shallow_groups_enabled {
        groups
            .iter()
            .filter(|group| group_draw_visible(scene, projection, group))
            .filter_map(|group| {
                let delta = drag
                    .filter(|drag| drag.group_id.as_deref() == Some(group.id.as_str()))
                    .map_or(WorldPoint::new(0.0, 0.0), |drag| drag.delta_world);
                group_screen_rect(group, transform, delta)
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let reserved_source = source_marker.map(|marker| marker.reserved_rect);
    let vertical_label_need = node_label_clearance + LABEL_HEIGHT;
    let mut drawn = 0;
    let mut placed = Vec::new();
    let mut placements = Vec::new();
    for label in &labels.labels {
        if drawn >= 420 {
            break;
        }
        let Some(node_index) = scene.node_index(&label.node_id) else {
            continue;
        };
        if !projection.node_draw_visible(node_index)
            || drag.is_some_and(|drag| drag.moving_nodes.binary_search(&node_index).is_ok())
        {
            continue;
        }

        let (anchor_x, anchor_y) = if let Some(preview) = preview_transform {
            preview.apply(label.anchor_logical.x, label.anchor_logical.y)
        } else {
            (label.anchor_logical.x, label.anchor_logical.y)
        };
        let anchor = Point::new(anchor_x as f32, anchor_y as f32);

        let raw_rect = label.rect_logical;
        let (x, y, width, height) = if let Some(preview) = preview_transform {
            let (x, y) = preview.apply(raw_rect.x, raw_rect.y);
            (
                x,
                y,
                raw_rect.width * preview.scale,
                raw_rect.height * preview.scale,
            )
        } else {
            (raw_rect.x, raw_rect.y, raw_rect.width, raw_rect.height)
        };
        let measured_width = f64::from(label_text_width(&label.text, 12.0).max(32.0));
        let mut rect = ScreenRect {
            min_x: x,
            min_y: y,
            max_x: x + width.max(measured_width).max(28.0),
            max_y: y + height.max(18.0),
        };

        let label_bounds = label_bounds_for_anchor(
            anchor,
            &group_rects,
            frame.width(),
            frame.height(),
            vertical_label_need,
        );
        let vertical_labels = stacked_labels || (shallow_groups_enabled && label_bounds.shallow);
        if vertical_labels {
            if let Some(chosen) = pick_vertical_label(
                anchor,
                measured_width,
                LABEL_HEIGHT,
                node_label_clearance,
                label_bounds,
                &placed,
                title_placements,
                reserved_source,
            ) {
                rect = chosen;
            } else if let Some(chosen) = pick_fallback_label(
                anchor,
                measured_width,
                LABEL_HEIGHT,
                node_label_clearance,
                label_bounds,
                label_canvas_bounds(frame),
                rect,
                &placed,
                title_placements,
                reserved_source,
                frame.width(),
                frame.height(),
            ) {
                rect = chosen;
            } else {
                continue;
            }
        } else {
            if rect.max_x < 0.0
                || rect.max_y < 0.0
                || rect.min_x > f64::from(frame.width())
                || rect.min_y > f64::from(frame.height())
            {
                continue;
            }
            rect = avoid_node_center(rect, anchor, node_label_clearance);
            if let Some(reserved) = reserved_source {
                rect = avoid_reserved_rect(rect, reserved, frame.width(), frame.height());
            }
            rect = clamp_screen_rect(rect, frame.width(), frame.height());
            if label_collides(rect, &placed) || label_collides_group_titles(rect, title_placements)
            {
                continue;
            }
        }

        let background = canvas::Path::rounded_rectangle(
            Point::new(rect.min_x as f32, rect.min_y as f32),
            Size::new(
                (rect.max_x - rect.min_x) as f32,
                (rect.max_y - rect.min_y) as f32,
            ),
            4.0.into(),
        );
        let status = scene
            .snapshot()
            .nodes
            .get(node_index as usize)
            .map(|node| node.status);
        let (color, background_color, border_color) = label_palette(label.priority, status);
        frame.fill(&background, background_color);
        frame.stroke(
            &background,
            canvas::Stroke::default()
                .with_color(border_color)
                .with_width(0.8),
        );
        let mut label_text = text(&label.text, 12.0, color);
        label_text.position = Point::new(
            (rect.min_x + f64::from(LABEL_HORIZONTAL_PADDING)) as f32,
            (rect.min_y + 1.5) as f32,
        );
        frame.fill_text(label_text);
        placed.push(rect);
        placements.push(NodeLabelPlacement { node_index, rect });
        drawn += 1;
    }
    placements
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LabelAnchorBounds {
    regular: ScreenRect,
    relaxed: ScreenRect,
    shallow: bool,
}

fn label_bounds_for_anchor(
    anchor: Point,
    group_rects: &[ScreenRect],
    frame_width: f32,
    frame_height: f32,
    vertical_label_need: f64,
) -> LabelAnchorBounds {
    let canvas = ScreenRect {
        min_x: 4.0,
        min_y: 4.0,
        max_x: f64::from(frame_width) - 4.0,
        max_y: f64::from(frame_height) - 4.0,
    };
    let mut regular = canvas;
    let mut relaxed = canvas;
    let mut shallow = false;
    for group in group_rects {
        if !group.contains(anchor) {
            continue;
        }
        if let Some(inset) = group.inset(LABEL_GROUP_INSET) {
            if let Some(intersection) = regular.intersection(inset) {
                regular = intersection;
            }
            let anchor_y = f64::from(anchor.y);
            let available_above = anchor_y - inset.min_y;
            let available_below = inset.max_y - anchor_y;
            if available_above < vertical_label_need && available_below < vertical_label_need {
                shallow = true;
                let relieved = ScreenRect {
                    min_x: inset.min_x,
                    min_y: group.min_y - SHALLOW_GROUP_VERTICAL_RELIEF,
                    max_x: inset.max_x,
                    max_y: group.max_y + SHALLOW_GROUP_VERTICAL_RELIEF,
                };
                if let Some(intersection) = relaxed.intersection(relieved) {
                    relaxed = intersection;
                }
            } else if let Some(intersection) = relaxed.intersection(inset) {
                relaxed = intersection;
            }
        }
    }
    LabelAnchorBounds {
        regular,
        relaxed,
        shallow,
    }
}

fn centered_label_rect(
    anchor: Point,
    width: f64,
    height: f64,
    y_offset: f64,
    bounds: ScreenRect,
) -> ScreenRect {
    let max_x = (bounds.max_x - width).max(bounds.min_x);
    let min_x = (f64::from(anchor.x) - width * 0.5).clamp(bounds.min_x, max_x);
    let min_y = f64::from(anchor.y) + y_offset;
    ScreenRect {
        min_x,
        min_y,
        max_x: min_x + width,
        max_y: min_y + height,
    }
}

#[allow(clippy::too_many_arguments)]
fn pick_vertical_label(
    anchor: Point,
    width: f64,
    height: f64,
    clearance: f64,
    bounds: LabelAnchorBounds,
    placed: &[ScreenRect],
    title_placements: &[GroupTitlePlacement],
    reserved: Option<ScreenRect>,
) -> Option<ScreenRect> {
    let passes = [(bounds.regular, true), (bounds.relaxed, bounds.shallow)];
    for (allowed, enabled) in passes {
        if !enabled {
            continue;
        }
        for offset in [clearance, -clearance - height] {
            let candidate = centered_label_rect(anchor, width, height, offset, allowed);
            if label_rect_available(candidate, allowed, placed, title_placements, reserved) {
                return Some(candidate);
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn pick_fallback_label(
    anchor: Point,
    width: f64,
    height: f64,
    clearance: f64,
    bounds: LabelAnchorBounds,
    canvas: ScreenRect,
    raw_rect: ScreenRect,
    placed: &[ScreenRect],
    title_placements: &[GroupTitlePlacement],
    reserved: Option<ScreenRect>,
    frame_width: f32,
    frame_height: f32,
) -> Option<ScreenRect> {
    let anchor_x = f64::from(anchor.x);
    let anchor_y = f64::from(anchor.y);
    let candidates = [
        clamp_rect_to_bounds(raw_rect, bounds.relaxed),
        ScreenRect {
            min_x: anchor_x - clearance - width,
            min_y: anchor_y - height * 0.5,
            max_x: anchor_x - clearance,
            max_y: anchor_y + height * 0.5,
        },
        ScreenRect {
            min_x: anchor_x + clearance,
            min_y: anchor_y - height * 0.5,
            max_x: anchor_x + clearance + width,
            max_y: anchor_y + height * 0.5,
        },
        ScreenRect {
            min_x: anchor_x + clearance,
            min_y: anchor_y - clearance - height,
            max_x: anchor_x + clearance + width,
            max_y: anchor_y - clearance,
        },
        ScreenRect {
            min_x: anchor_x - clearance - width,
            min_y: anchor_y - clearance - height,
            max_x: anchor_x - clearance,
            max_y: anchor_y - clearance,
        },
        ScreenRect {
            min_x: anchor_x + clearance,
            min_y: anchor_y + clearance,
            max_x: anchor_x + clearance + width,
            max_y: anchor_y + clearance + height,
        },
        ScreenRect {
            min_x: anchor_x - clearance - width,
            min_y: anchor_y + clearance,
            max_x: anchor_x - clearance,
            max_y: anchor_y + clearance + height,
        },
    ];
    let mut scopes = Vec::with_capacity(2);
    scopes.push(bounds.relaxed);
    if bounds.shallow && bounds.relaxed != canvas {
        scopes.push(canvas);
    }
    for scope in scopes {
        for candidate in candidates {
            let mut candidate = avoid_node_center(candidate, anchor, clearance);
            if let Some(reserved) = reserved {
                candidate = avoid_reserved_rect(candidate, reserved, frame_width, frame_height);
            }
            if label_rect_available(candidate, scope, placed, title_placements, reserved) {
                return Some(candidate);
            }
        }
    }
    None
}

fn label_canvas_bounds(frame: &canvas::Frame<iced::Renderer>) -> ScreenRect {
    ScreenRect {
        min_x: 4.0,
        min_y: 4.0,
        max_x: f64::from(frame.width()) - 4.0,
        max_y: f64::from(frame.height()) - 4.0,
    }
}

fn label_rect_available(
    candidate: ScreenRect,
    allowed: ScreenRect,
    placed: &[ScreenRect],
    title_placements: &[GroupTitlePlacement],
    reserved: Option<ScreenRect>,
) -> bool {
    allowed.contains_rect(candidate)
        && !label_collides(candidate, placed)
        && !label_collides_group_titles(candidate, title_placements)
        && !reserved.is_some_and(|rect| candidate.intersects_padded(rect, 3.0))
}

fn label_collides(candidate: ScreenRect, placed: &[ScreenRect]) -> bool {
    placed
        .iter()
        .any(|existing| existing.intersects_padded(candidate, 2.0))
}

fn label_collides_group_titles(
    candidate: ScreenRect,
    title_placements: &[GroupTitlePlacement],
) -> bool {
    title_placements
        .iter()
        .any(|placement| candidate.intersects_padded(placement.rect, 2.0))
}

fn clamp_rect_to_bounds(rect: ScreenRect, bounds: ScreenRect) -> ScreenRect {
    let width = rect.max_x - rect.min_x;
    let height = rect.max_y - rect.min_y;
    let min_x = rect
        .min_x
        .clamp(bounds.min_x, (bounds.max_x - width).max(bounds.min_x));
    let min_y = rect
        .min_y
        .clamp(bounds.min_y, (bounds.max_y - height).max(bounds.min_y));
    ScreenRect {
        min_x,
        min_y,
        max_x: min_x + width,
        max_y: min_y + height,
    }
}

fn label_palette(
    priority: topo_render::LabelPriority,
    status: Option<Status>,
) -> (Color, Color, Color) {
    match priority {
        topo_render::LabelPriority::Selected | topo_render::LabelPriority::Focused => (
            SELECTED,
            Color::from_rgb8(232, 241, 255),
            Color::from_rgba8(19, 93, 193, 110.0 / 255.0),
        ),
        topo_render::LabelPriority::Hovered => (
            HOVERED,
            Color::WHITE,
            Color::from_rgba8(47, 122, 214, 90.0 / 255.0),
        ),
        topo_render::LabelPriority::Abnormal => match status {
            Some(Status::Degraded) => (
                INCIDENT_AMBER_INK,
                Color::from_rgb8(255, 247, 237),
                Color::from_rgba8(217, 119, 6, 92.0 / 255.0),
            ),
            Some(Status::Unknown) => (
                SECONDARY_INK,
                Color::WHITE,
                Color::from_rgba8(130, 146, 165, 75.0 / 255.0),
            ),
            Some(Status::Up) => (
                INK,
                Color::WHITE,
                Color::from_rgba8(130, 146, 165, 75.0 / 255.0),
            ),
            Some(Status::Down) | None => (
                INCIDENT_RED,
                Color::from_rgb8(255, 245, 246),
                Color::from_rgba8(179, 36, 50, 85.0 / 255.0),
            ),
        },
        topo_render::LabelPriority::Normal => match status {
            Some(Status::Down) => (
                INCIDENT_RED,
                Color::from_rgb8(255, 245, 246),
                Color::from_rgba8(179, 36, 50, 75.0 / 255.0),
            ),
            Some(Status::Degraded) => (
                INCIDENT_AMBER_INK,
                Color::from_rgb8(255, 247, 237),
                Color::from_rgba8(217, 119, 6, 80.0 / 255.0),
            ),
            _ => (
                INK,
                Color::WHITE,
                Color::from_rgba8(130, 146, 165, 58.0 / 255.0),
            ),
        },
    }
}

fn avoid_node_center(mut rect: ScreenRect, anchor: Point, clearance: f64) -> ScreenRect {
    let anchor_x = f64::from(anchor.x);
    let anchor_y = f64::from(anchor.y);
    let intersects_x = rect.min_x < anchor_x + clearance && rect.max_x > anchor_x - clearance;
    let intersects_y = rect.min_y < anchor_y + clearance && rect.max_y > anchor_y - clearance;
    if !(intersects_x && intersects_y) {
        return rect;
    }

    let width = rect.max_x - rect.min_x;
    if (rect.min_x + rect.max_x) * 0.5 >= anchor_x {
        rect.min_x = anchor_x + clearance;
        rect.max_x = rect.min_x + width;
    } else {
        rect.max_x = anchor_x - clearance;
        rect.min_x = rect.max_x - width;
    }
    rect
}

fn avoid_reserved_rect(
    mut rect: ScreenRect,
    reserved: ScreenRect,
    frame_width: f32,
    frame_height: f32,
) -> ScreenRect {
    if !rect.intersects_padded(reserved, 3.0) {
        return rect;
    }
    let width = rect.max_x - rect.min_x;
    let height = rect.max_y - rect.min_y;
    let below = reserved.max_y + 5.0;
    if below + height <= f64::from(frame_height) - 4.0 {
        rect.min_y = below;
        rect.max_y = below + height;
        return rect;
    }
    let above = reserved.min_y - 5.0;
    if above - height >= 4.0 {
        rect.max_y = above;
        rect.min_y = above - height;
        return rect;
    }
    let right = reserved.max_x + 5.0;
    if right + width <= f64::from(frame_width) - 4.0 {
        rect.min_x = right;
        rect.max_x = right + width;
    } else {
        rect.max_x = reserved.min_x - 5.0;
        rect.min_x = rect.max_x - width;
    }
    rect
}

fn clamp_screen_rect(rect: ScreenRect, frame_width: f32, frame_height: f32) -> ScreenRect {
    let width = rect.max_x - rect.min_x;
    let height = rect.max_y - rect.min_y;
    let max_x = (f64::from(frame_width) - width - 4.0).max(4.0);
    let max_y = (f64::from(frame_height) - height - 4.0).max(4.0);
    let min_x = rect.min_x.clamp(4.0, max_x);
    let min_y = rect.min_y.clamp(4.0, max_y);
    ScreenRect {
        min_x,
        min_y,
        max_x: min_x + width,
        max_y: min_y + height,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct GroupTitlePlacement {
    group_index: usize,
    rect: ScreenRect,
    selected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct NodeLabelPlacement {
    node_index: NodeIndex,
    rect: ScreenRect,
}

#[allow(clippy::too_many_arguments)]
fn draw_group_boxes(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    projection: &Projection,
    groups: &[GroupBox],
    transform: ViewTransform,
    title_scale: f32,
    selection: &Selection,
    drag: Option<&DragOverlay>,
    simplify_gesture: bool,
) -> Vec<GroupTitlePlacement> {
    let selected_group = match selection {
        Selection::Group { id, .. } => Some(id.as_str()),
        _ => None,
    };
    let dragged_group = drag.and_then(|drag| drag.group_id.as_deref());

    for group in groups {
        let selected = selected_group == Some(group.id.as_str());
        let dragged = dragged_group == Some(group.id.as_str());
        if simplify_gesture && !selected && !dragged {
            continue;
        }
        if !group_outline_visible(scene, projection, group, transform, selected || dragged) {
            continue;
        }
        let delta = if dragged {
            drag.map_or(WorldPoint::new(0.0, 0.0), |drag| drag.delta_world)
        } else {
            WorldPoint::new(0.0, 0.0)
        };
        draw_one_group_outline(frame, group, transform, delta, selected);
    }

    let placements = group_title_placements(
        scene,
        projection,
        groups,
        transform,
        title_scale,
        selection,
        drag,
        frame.width(),
        frame.height(),
    );
    for placement in &placements {
        draw_group_title(
            frame,
            &groups[placement.group_index],
            placement.rect,
            placement.selected,
        );
    }
    placements
}

fn group_outline_visible(
    scene: &Scene,
    projection: &Projection,
    group: &GroupBox,
    transform: ViewTransform,
    selected_or_dragged: bool,
) -> bool {
    let zoom = transform.camera.zoom;
    if !zoom.is_finite() || zoom <= 0.0 {
        return false;
    }
    (selected_or_dragged || zoom >= GROUP_TITLE_MIN_ZOOM)
        && group_draw_visible(scene, projection, group)
}

pub(crate) fn hit_group_title(
    groups: &[GroupBox],
    scene: &Scene,
    projection: &Projection,
    selection: &Selection,
    pointer: topo_render::LogicalPoint,
) -> Option<usize> {
    let viewport = projection.viewport();
    let placements = group_title_placements(
        scene,
        projection,
        groups,
        ViewTransform::from_projection(projection),
        1.0,
        selection,
        None,
        viewport.logical_width as f32,
        viewport.logical_height as f32,
    );
    let point = Point::new(pointer.x as f32, pointer.y as f32);
    placements
        .iter()
        .rev()
        .find(|placement| placement.rect.contains(point))
        .map(|placement| placement.group_index)
}

#[allow(clippy::too_many_arguments)]
fn group_title_placements(
    scene: &Scene,
    projection: &Projection,
    groups: &[GroupBox],
    transform: ViewTransform,
    title_scale: f32,
    selection: &Selection,
    drag: Option<&DragOverlay>,
    frame_width: f32,
    frame_height: f32,
) -> Vec<GroupTitlePlacement> {
    if transform.camera.zoom < GROUP_TITLE_MIN_ZOOM {
        return Vec::new();
    }
    let selected_group = match selection {
        Selection::Group { id, .. } => Some(id.as_str()),
        _ => None,
    };
    let dragged_group = drag.and_then(|drag| drag.group_id.as_deref());
    let primary_group = selected_group.or(dragged_group);
    let mut placements = Vec::new();
    let mut occupied = Vec::new();

    if let Some(group_id) = primary_group {
        if let Some((group_index, group)) = groups
            .iter()
            .enumerate()
            .find(|(_, group)| group.id == group_id)
        {
            if group_draw_visible(scene, projection, group) {
                let delta = if dragged_group == Some(group_id) {
                    drag.map_or(WorldPoint::new(0.0, 0.0), |drag| drag.delta_world)
                } else {
                    WorldPoint::new(0.0, 0.0)
                };
                if let Some(rect) = group_title_rect(group, transform, delta, title_scale) {
                    if title_rect_on_screen(rect, frame_width, frame_height) {
                        placements.push(GroupTitlePlacement {
                            group_index,
                            rect,
                            selected: selected_group == Some(group_id),
                        });
                        occupied.push(rect);
                    }
                }
            }
        }
    }

    for (group_index, group) in groups.iter().enumerate() {
        if placements.len() >= 120 {
            break;
        }
        if primary_group == Some(group.id.as_str()) || !group_draw_visible(scene, projection, group)
        {
            continue;
        }
        let Some(rect) = group_title_rect(group, transform, WorldPoint::new(0.0, 0.0), title_scale)
        else {
            continue;
        };
        if !title_rect_on_screen(rect, frame_width, frame_height)
            || occupied
                .iter()
                .any(|existing| existing.intersects_padded(rect, 4.0))
        {
            continue;
        }
        placements.push(GroupTitlePlacement {
            group_index,
            rect,
            selected: false,
        });
        occupied.push(rect);
    }
    placements
}

fn title_rect_on_screen(rect: ScreenRect, frame_width: f32, frame_height: f32) -> bool {
    rect.max_x >= 0.0
        && rect.max_y >= 0.0
        && rect.min_x <= f64::from(frame_width)
        && rect.min_y <= f64::from(frame_height)
}

fn draw_one_group_outline(
    frame: &mut canvas::Frame<iced::Renderer>,
    group: &GroupBox,
    transform: ViewTransform,
    delta_world: WorldPoint,
    selected: bool,
) {
    let border = if selected { SELECTED } else { GROUP_BORDER };
    draw_group_outline(
        frame,
        group,
        transform,
        delta_world,
        Color {
            r: border.r,
            g: border.g,
            b: border.b,
            a: if selected { 0.95 } else { 0.64 },
        },
        if selected { 1.8 } else { 1.0 },
    );
}

fn draw_group_outline(
    frame: &mut canvas::Frame<iced::Renderer>,
    group: &GroupBox,
    transform: ViewTransform,
    delta_world: WorldPoint,
    color: Color,
    width: f32,
) {
    let Some(bounds) = group_screen_rect(group, transform, delta_world) else {
        return;
    };
    if bounds.max_x < 0.0
        || bounds.max_y < 0.0
        || bounds.min_x > f64::from(frame.width())
        || bounds.min_y > f64::from(frame.height())
    {
        return;
    }

    let path = canvas::Path::rounded_rectangle(
        Point::new(bounds.min_x as f32, bounds.min_y as f32),
        Size::new(
            (bounds.max_x - bounds.min_x) as f32,
            (bounds.max_y - bounds.min_y) as f32,
        ),
        10.0.into(),
    );
    frame.stroke(
        &path,
        canvas::Stroke::default()
            .with_color(color)
            .with_width(width),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_incident_groups(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    projection: &Projection,
    groups: &[GroupBox],
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    simplify_gesture: bool,
    drag: Option<&DragOverlay>,
) {
    if simplify_gesture || incident.affected_groups.is_empty() {
        return;
    }
    let affected = incident
        .affected_groups
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let color = Color {
        r: INCIDENT_AMBER.r,
        g: INCIDENT_AMBER.g,
        b: INCIDENT_AMBER.b,
        a: 0.88,
    };
    for group in groups {
        if affected.contains(group.id.as_str())
            && incident_group_draw_visible(scene, projection, incident, group, drag)
        {
            let delta = drag
                .filter(|drag| drag.group_id.as_deref() == Some(group.id.as_str()))
                .map_or(WorldPoint::new(0.0, 0.0), |drag| drag.delta_world);
            draw_group_outline(frame, group, transform, delta, color, 1.5);
        }
    }
}

fn drag_delta_for_node(drag: Option<&DragOverlay>, node_index: NodeIndex) -> Option<WorldPoint> {
    drag.and_then(|drag| {
        drag.moving_nodes
            .binary_search(&node_index)
            .ok()
            .map(|_| drag.delta_world)
    })
}

fn moved_node_world_position(
    scene: &Scene,
    node_index: NodeIndex,
    drag: Option<&DragOverlay>,
) -> Option<WorldPoint> {
    let position = scene.node_position(node_index)?;
    Some(
        drag_delta_for_node(drag, node_index).map_or(position, |delta| {
            WorldPoint::new(position.x + delta.x, position.y + delta.y)
        }),
    )
}

fn moved_link_world_point(
    geometry: &LinkGeometry,
    drag: Option<&DragOverlay>,
    point_index: usize,
) -> Option<(bool, WorldPoint)> {
    let point = *geometry.points.get(point_index)?;
    let Some(drag) = drag else {
        return Some((false, point));
    };
    let source_delta = drag_delta_for_node(Some(drag), geometry.source_node);
    let target_delta = drag_delta_for_node(Some(drag), geometry.target_node);
    if source_delta.is_none() && target_delta.is_none() {
        return Some((false, point));
    }
    let origin = WorldPoint::new(0.0, 0.0);
    Some((
        true,
        moved_geometry_point(
            geometry,
            point_index,
            source_delta.unwrap_or(origin),
            target_delta.unwrap_or(origin),
        ),
    ))
}

fn incident_node_draw_visible(
    scene: &Scene,
    projection: &Projection,
    incident: &IncidentAnalysis,
    node_index: NodeIndex,
    drag: Option<&DragOverlay>,
) -> bool {
    let Some(node) = scene.snapshot().nodes.get(node_index as usize) else {
        return false;
    };
    node.layers.bits() & incident.layers.bits() != 0
        && projection.node_filter_visible(node_index)
        && (projection.node_draw_visible(node_index)
            || drag_delta_for_node(drag, node_index).is_some())
}

fn incident_group_draw_visible(
    scene: &Scene,
    projection: &Projection,
    incident: &IncidentAnalysis,
    group: &GroupBox,
    drag: Option<&DragOverlay>,
) -> bool {
    group.member_ids.iter().any(|id| {
        scene.node_index(id).is_some_and(|node_index| {
            incident_node_draw_visible(scene, projection, incident, node_index, drag)
        })
    })
}

fn group_title_rect(
    group: &GroupBox,
    transform: ViewTransform,
    delta_world: WorldPoint,
    title_scale: f32,
) -> Option<ScreenRect> {
    let anchor = transform.world_to_logical(WorldPoint::new(
        group.title_world.x + delta_world.x,
        group.title_world.y + delta_world.y,
    ));
    if !anchor.x.is_finite() || !anchor.y.is_finite() {
        return None;
    }
    let measured = group
        .name
        .chars()
        .map(|character| if character.is_ascii() { 7.0 } else { 12.0 })
        .sum::<f32>();
    let base_width = if group.title_width_logical > 0.0 {
        group.title_width_logical
    } else {
        measured + 8.0
    };
    let title_width = f64::from((base_width * title_scale).max(24.0));
    Some(ScreenRect {
        min_x: anchor.x - 4.0,
        min_y: anchor.y - 21.0,
        max_x: anchor.x + title_width + 4.0,
        max_y: anchor.y + 1.0,
    })
}

fn draw_group_title(
    frame: &mut canvas::Frame<iced::Renderer>,
    group: &GroupBox,
    title_rect: ScreenRect,
    selected: bool,
) {
    let title_path = canvas::Path::rounded_rectangle(
        Point::new(title_rect.min_x as f32, title_rect.min_y as f32),
        Size::new(
            (title_rect.max_x - title_rect.min_x) as f32,
            (title_rect.max_y - title_rect.min_y) as f32,
        ),
        5.0.into(),
    );
    frame.fill(
        &title_path,
        if selected {
            Color::from_rgb8(232, 241, 255)
        } else {
            GROUP_TITLE_BG
        },
    );
    frame.stroke(
        &title_path,
        canvas::Stroke::default()
            .with_color(if selected { SELECTED } else { GROUP_BORDER })
            .with_width(if selected { 1.8 } else { 1.0 }),
    );
    let mut title = text(
        &group.name,
        11.5,
        if selected { SELECTED } else { SECONDARY_INK },
    );
    title.position = Point::new(
        (title_rect.min_x + 7.0) as f32,
        (title_rect.min_y + 2.0) as f32,
    );
    frame.fill_text(title);
}

fn group_screen_rect(
    group: &GroupBox,
    transform: ViewTransform,
    delta_world: WorldPoint,
) -> Option<ScreenRect> {
    let min = transform.world_to_logical(WorldPoint::new(
        group.bounds_world.min_x + delta_world.x,
        group.bounds_world.min_y + delta_world.y,
    ));
    let max = transform.world_to_logical(WorldPoint::new(
        group.bounds_world.max_x + delta_world.x,
        group.bounds_world.max_y + delta_world.y,
    ));
    Some(ScreenRect {
        min_x: min.x.min(max.x),
        min_y: min.y.min(max.y),
        max_x: min.x.max(max.x),
        max_y: min.y.max(max.y),
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ScreenRect {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl ScreenRect {
    fn contains(self, point: Point) -> bool {
        let x = f64::from(point.x);
        let y = f64::from(point.y);
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }

    fn contains_rect(self, rect: Self) -> bool {
        rect.min_x >= self.min_x
            && rect.max_x <= self.max_x
            && rect.min_y >= self.min_y
            && rect.max_y <= self.max_y
    }

    fn inset(self, padding: f64) -> Option<Self> {
        let inset = Self {
            min_x: self.min_x + padding,
            min_y: self.min_y + padding,
            max_x: self.max_x - padding,
            max_y: self.max_y - padding,
        };
        (inset.min_x < inset.max_x && inset.min_y < inset.max_y).then_some(inset)
    }

    fn intersection(self, other: Self) -> Option<Self> {
        let intersection = Self {
            min_x: self.min_x.max(other.min_x),
            min_y: self.min_y.max(other.min_y),
            max_x: self.max_x.min(other.max_x),
            max_y: self.max_y.min(other.max_y),
        };
        (intersection.min_x < intersection.max_x && intersection.min_y < intersection.max_y)
            .then_some(intersection)
    }

    fn union(self, other: Self) -> Self {
        Self {
            min_x: self.min_x.min(other.min_x),
            min_y: self.min_y.min(other.min_y),
            max_x: self.max_x.max(other.max_x),
            max_y: self.max_y.max(other.max_y),
        }
    }

    fn intersects_padded(self, other: Self, padding: f64) -> bool {
        self.min_x <= other.max_x + padding
            && self.max_x + padding >= other.min_x
            && self.min_y <= other.max_y + padding
            && self.max_y + padding >= other.min_y
    }
}

fn draw_incident_veil(frame: &mut canvas::Frame<iced::Renderer>) {
    frame.fill_rectangle(
        Point::ORIGIN,
        Size::new(frame.width(), frame.height()),
        Color::from_rgba8(244, 246, 248, 132.0 / 255.0),
    );
}

const CLIP_MARGIN_PX: f64 = 16.0;

fn clip_segment_to_frame(
    start: (f64, f64),
    end: (f64, f64),
    frame_width: f32,
    frame_height: f32,
) -> Option<[(f64, f64); 2]> {
    if !start.0.is_finite() || !start.1.is_finite() || !end.0.is_finite() || !end.1.is_finite() {
        return None;
    }
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    if !dx.is_finite() || !dy.is_finite() {
        return None;
    }
    let min_x = -CLIP_MARGIN_PX;
    let max_x = f64::from(frame_width) + CLIP_MARGIN_PX;
    let min_y = -CLIP_MARGIN_PX;
    let max_y = f64::from(frame_height) + CLIP_MARGIN_PX;
    let within = |point: (f64, f64)| {
        point.0 >= min_x && point.0 <= max_x && point.1 >= min_y && point.1 <= max_y
    };
    let start_inside = within(start);
    let end_inside = within(end);
    if start_inside && end_inside {
        return Some([start, end]);
    }
    if start_inside != end_inside {
        let (inside, outside, reversed) = if start_inside {
            (start, end, false)
        } else {
            (end, start, true)
        };
        let dx = outside.0 - inside.0;
        let dy = outside.1 - inside.1;
        let tx = if dx > 0.0 {
            (max_x - inside.0) / dx
        } else if dx < 0.0 {
            (min_x - inside.0) / dx
        } else {
            f64::INFINITY
        };
        let ty = if dy > 0.0 {
            (max_y - inside.1) / dy
        } else if dy < 0.0 {
            (min_y - inside.1) / dy
        } else {
            f64::INFINITY
        };
        let exit = tx.min(ty);
        if !exit.is_finite() || exit < 0.0 || exit > 1.0 {
            return None;
        }
        let boundary = (
            (inside.0 + exit * dx).clamp(min_x, max_x),
            (inside.1 + exit * dy).clamp(min_y, max_y),
        );
        return Some(if reversed {
            [boundary, inside]
        } else {
            [inside, boundary]
        });
    }

    let between = |value: f64, first: f64, second: f64| {
        value >= first.min(second) && value <= first.max(second)
    };
    let mut intersections = Vec::with_capacity(4);
    if dx != 0.0 {
        for x in [min_x, max_x] {
            if between(x, start.0, end.0) {
                let y = start.1 + (x - start.0) * (dy / dx);
                if y.is_finite() && y >= min_y && y <= max_y {
                    intersections.push((x, y));
                }
            }
        }
    }
    if dy != 0.0 {
        for y in [min_y, max_y] {
            if between(y, start.1, end.1) {
                let x = start.0 + (y - start.1) * (dx / dy);
                if x.is_finite() && x >= min_x && x <= max_x {
                    intersections.push((x, y));
                }
            }
        }
    }
    if intersections.len() < 2 {
        return None;
    }
    if dx.abs() >= dy.abs() {
        if dx > 0.0 {
            intersections.sort_by(|left, right| left.0.total_cmp(&right.0));
        } else {
            intersections.sort_by(|left, right| right.0.total_cmp(&left.0));
        }
    } else if dy > 0.0 {
        intersections.sort_by(|left, right| left.1.total_cmp(&right.1));
    } else {
        intersections.sort_by(|left, right| right.1.total_cmp(&left.1));
    }
    let first = intersections[0];
    let last = intersections[intersections.len() - 1];
    (first != last).then_some([first, last])
}

fn clipped_logical_segments(
    points: &[WorldPoint],
    transform: ViewTransform,
    frame_width: f32,
    frame_height: f32,
    straight: bool,
) -> Vec<[Point; 2]> {
    if points.len() < 2 {
        return Vec::new();
    }
    let mut segments = Vec::new();
    let mut push_segment = |first: WorldPoint, second: WorldPoint| {
        let first = transform.world_to_logical(first);
        let second = transform.world_to_logical(second);
        if let Some(clipped) = clip_segment_to_frame(
            (first.x, first.y),
            (second.x, second.y),
            frame_width,
            frame_height,
        ) {
            segments.push([
                Point::new(clipped[0].0 as f32, clipped[0].1 as f32),
                Point::new(clipped[1].0 as f32, clipped[1].1 as f32),
            ]);
        }
    };
    if straight {
        push_segment(points[0], points[points.len() - 1]);
    } else {
        for pair in points.windows(2) {
            push_segment(pair[0], pair[1]);
        }
    }
    segments
}

fn segments_path(segments: &[[Point; 2]]) -> Option<canvas::Path> {
    if segments.is_empty() {
        return None;
    }
    Some(canvas::Path::new(|builder| {
        for &[start, end] in segments {
            builder.move_to(start);
            builder.line_to(end);
        }
    }))
}

#[derive(Clone, Copy)]
struct IncidentLinkGeometry<'a> {
    geometry: &'a LinkGeometry,
    moving_runs: Option<&'a [Vec<Point>]>,
    moving_endpoints: Option<[Point; 2]>,
}

fn draw_incident_links(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    simplify_gesture: bool,
    prepared_drag_links: Option<&PreparedDragLinks>,
) {
    let mut buckets: [Vec<IncidentLinkGeometry<'_>>; 3] = std::array::from_fn(|_| Vec::new());
    for &link_index in &incident.affected_links {
        let Some(link) = scene.snapshot().links.get(link_index as usize) else {
            continue;
        };
        if !incident.layers.contains(link.layer) {
            continue;
        }
        let moving_runs = prepared_drag_links
            .and_then(|prepared| prepared.runs_for(link_index))
            .filter(|_| projection.link_filter_visible(link_index));
        if moving_runs.is_none() && !projection.link_draw_visible(scene, link_index) {
            continue;
        }
        let Some(geometry) = scene.link_geometry(link_index) else {
            continue;
        };
        if geometry.points.len() < 2 {
            continue;
        }
        let distance = incident
            .link_distances
            .get(link_index as usize)
            .copied()
            .flatten()
            .unwrap_or_else(|| {
                if matches!(&incident.source, IncidentSource::Link(id) if id == &link.id) {
                    0
                } else {
                    1
                }
            });
        let bucket = if distance == 0 {
            0
        } else if distance <= 4 {
            1
        } else {
            2
        };
        buckets[bucket].push(IncidentLinkGeometry {
            geometry,
            moving_runs,
            moving_endpoints: prepared_drag_links
                .and_then(|prepared| prepared.endpoints_for(link_index)),
        });
    }

    let colors = [INCIDENT_RED, INCIDENT_AMBER, INCIDENT_PURPLE];
    let widths = [3.6, 2.8, 2.4];
    let use_actual_polylines = !simplify_gesture && incident.affected_links.len() <= 2_400;
    for bucket in 0..3 {
        if buckets[bucket].is_empty() {
            continue;
        }
        let mut segments = Vec::new();
        for visual in &buckets[bucket] {
            append_incident_link_segments(
                &mut segments,
                *visual,
                transform,
                frame.width(),
                frame.height(),
                !use_actual_polylines,
            );
        }
        if let Some(path) = segments_path(&segments) {
            frame.stroke(
                &path,
                canvas::Stroke::default()
                    .with_color(colors[bucket])
                    .with_width(widths[bucket])
                    .with_line_cap(canvas::LineCap::Round)
                    .with_line_join(canvas::LineJoin::Round),
            );
        }

        if !simplify_gesture && incident.affected_links.len() <= 240 {
            let snapshot = scene.snapshot();
            for visual in &buckets[bucket] {
                let Some(link) = snapshot.links.get(visual.geometry.link_index as usize) else {
                    continue;
                };
                if link.direction == Direction::Forward {
                    draw_direction_arrow(
                        frame,
                        visual.geometry,
                        visual.moving_runs,
                        transform,
                        colors[bucket],
                    );
                }
            }
        }
    }
}

fn append_incident_link_segments(
    segments: &mut Vec<[Point; 2]>,
    visual: IncidentLinkGeometry<'_>,
    transform: ViewTransform,
    frame_width: f32,
    frame_height: f32,
    straight: bool,
) {
    if straight {
        if let Some(endpoints) = visual.moving_endpoints {
            append_clipped_segment(
                segments,
                endpoints[0],
                endpoints[1],
                frame_width,
                frame_height,
            );
            return;
        }
    } else if let Some(runs) = visual.moving_runs {
        append_run_segments(segments, runs);
        return;
    }
    segments.extend_from_slice(&clipped_logical_segments(
        &visual.geometry.points,
        transform,
        frame_width,
        frame_height,
        straight,
    ));
}

fn append_clipped_segment(
    segments: &mut Vec<[Point; 2]>,
    start: Point,
    end: Point,
    frame_width: f32,
    frame_height: f32,
) {
    let Some(clipped) = clip_segment_to_frame(
        (f64::from(start.x), f64::from(start.y)),
        (f64::from(end.x), f64::from(end.y)),
        frame_width,
        frame_height,
    ) else {
        return;
    };
    segments.push([
        Point::new(clipped[0].0 as f32, clipped[0].1 as f32),
        Point::new(clipped[1].0 as f32, clipped[1].1 as f32),
    ]);
}

fn append_run_segments(segments: &mut Vec<[Point; 2]>, runs: &[Vec<Point>]) {
    for run in runs {
        segments.extend(run.windows(2).map(|pair| [pair[0], pair[1]]));
    }
}

fn segments_from_runs(runs: &[Vec<Point>]) -> Vec<[Point; 2]> {
    let mut segments = Vec::new();
    append_run_segments(&mut segments, runs);
    segments
}

fn draw_incident_source_link(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    selection: &Selection,
    prepared_drag_links: Option<&PreparedDragLinks>,
) {
    let IncidentSource::Link(id) = &incident.source else {
        return;
    };
    if !matches!(selection, Selection::Link { id: selected } if selected == id) {
        return;
    }
    let Some(geometry) = scene.link_geometry_by_id(id) else {
        return;
    };
    let moving_runs = prepared_drag_links
        .and_then(|prepared| prepared.runs_for(geometry.link_index))
        .filter(|_| projection.link_filter_visible(geometry.link_index));
    if moving_runs.is_none() && !projection.link_draw_visible(scene, geometry.link_index) {
        return;
    }
    draw_overlay_link_polyline(
        frame,
        geometry,
        moving_runs,
        transform,
        Color::from_rgba8(255, 255, 255, 232.0 / 255.0),
        5.6,
    );
    draw_overlay_link_polyline(frame, geometry, moving_runs, transform, INCIDENT_RED, 3.6);
    if scene
        .snapshot()
        .links
        .get(geometry.link_index as usize)
        .is_some_and(|link| link.direction == Direction::Forward)
    {
        draw_direction_arrow(frame, geometry, moving_runs, transform, INCIDENT_RED);
    }
}

fn draw_direction_arrow(
    frame: &mut canvas::Frame<iced::Renderer>,
    geometry: &LinkGeometry,
    moving_runs: Option<&[Vec<Point>]>,
    transform: ViewTransform,
    color: Color,
) {
    let segments = if let Some(runs) = moving_runs {
        segments_from_runs(runs)
    } else if geometry.points.len() >= 2 {
        clipped_logical_segments(
            &geometry.points,
            transform,
            frame.width(),
            frame.height(),
            false,
        )
    } else {
        return;
    };
    let total_length = segments
        .iter()
        .map(|[start, end]| f64::from(end.x - start.x).hypot(f64::from(end.y - start.y)))
        .sum::<f64>();
    if total_length < 14.0 {
        return;
    }
    let target = total_length * 0.58;
    let mut travelled = 0.0_f64;
    let mut marker = None;
    for [start, end] in segments {
        let delta = (f64::from(end.x - start.x), f64::from(end.y - start.y));
        let length = delta.0.hypot(delta.1);
        if length <= f64::EPSILON {
            continue;
        }
        if travelled + length >= target {
            let direction = (delta.0 / length, delta.1 / length);
            let advance = (target - travelled).clamp(0.0, length);
            marker = Some((
                Point::new(
                    (f64::from(start.x) + direction.0 * advance) as f32,
                    (f64::from(start.y) + direction.1 * advance) as f32,
                ),
                direction,
            ));
            break;
        }
        travelled += length;
    }
    let Some((middle, direction)) = marker else {
        return;
    };
    let tip = Point::new(
        middle.x + (direction.0 * 4.8) as f32,
        middle.y + (direction.1 * 4.8) as f32,
    );
    let base = Point::new(
        middle.x - (direction.0 * 1.8) as f32,
        middle.y - (direction.1 * 1.8) as f32,
    );
    let perpendicular = (-direction.1, direction.0);
    let left = Point::new(
        base.x + (perpendicular.0 * 2.8) as f32,
        base.y + (perpendicular.1 * 2.8) as f32,
    );
    let right = Point::new(
        base.x - (perpendicular.0 * 2.8) as f32,
        base.y - (perpendicular.1 * 2.8) as f32,
    );
    frame.fill(&polygon_path(&[tip, left, right]), color);
}

fn draw_representations(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    projection: &Projection,
    representations: &[topo_render::PrimaryRepresentation],
    transform: ViewTransform,
    incident: Option<&IncidentAnalysis>,
) {
    let style = NodeRenderStyle::from_zoom(transform.camera.zoom);
    for representation in representations {
        let logical = transform.world_to_logical(representation.center_world);
        let cull_margin = if representation.is_aggregate() {
            aggregate_cull_margin(representation.count())
        } else {
            node_cull_margin(style.radius)
        };
        if !point_in_frame(logical, cull_margin, frame.width(), frame.height()) {
            continue;
        }
        let center = Point::new(logical.x as f32, logical.y as f32);
        match &representation.kind {
            topo_render::PrimaryKind::Node { node_index } => {
                if !projection.node_draw_visible(*node_index) {
                    continue;
                }
                let Some(node) = scene.snapshot().nodes.get(*node_index as usize) else {
                    continue;
                };
                let muted = incident.is_some_and(|incident| {
                    node.layers.bits() & incident.layers.bits() == 0
                        || incident
                            .node_distances
                            .get(*node_index as usize)
                            .copied()
                            .flatten()
                            .is_none()
                });
                draw_device_node(frame, scene, *node_index, node, center, muted, style);
            }
            topo_render::PrimaryKind::Aggregate { .. } => {
                let count = representation.count();
                draw_aggregate_marker(
                    frame,
                    center,
                    count,
                    representation.down_count,
                    representation.degraded_count + representation.abnormal_count,
                    representation.unknown_count,
                );
            }
        }
    }
}

fn draw_visible_nodes(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    node_indices: &[NodeIndex],
    transform: ViewTransform,
    incident: Option<&IncidentAnalysis>,
) {
    let snapshot = scene.snapshot();
    let style = NodeRenderStyle::from_zoom(transform.camera.zoom);
    for &node_index in node_indices {
        let Some(node) = snapshot.nodes.get(node_index as usize) else {
            continue;
        };
        let Some(position) = scene.node_position(node_index) else {
            continue;
        };
        let logical = transform.world_to_logical(position);
        let muted = incident.is_some_and(|incident| {
            node.layers.bits() & incident.layers.bits() == 0
                || incident
                    .node_distances
                    .get(node_index as usize)
                    .copied()
                    .flatten()
                    .is_none()
        });
        draw_device_node(
            frame,
            scene,
            node_index,
            node,
            Point::new(logical.x as f32, logical.y as f32),
            muted,
            style,
        );
    }
}

fn draw_aggregate_marker(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    count: usize,
    down_count: usize,
    degraded_count: usize,
    unknown_count: usize,
) {
    let radius = aggregate_radius_logical(count) as f32;
    let accent = if down_count > 0 {
        INCIDENT_RED
    } else if degraded_count > 0 {
        INCIDENT_AMBER
    } else if unknown_count >= count {
        Color::from_rgb8(105, 120, 139)
    } else {
        Color::from_rgb8(28, 126, 88)
    };

    let outer = canvas::Path::circle(center, radius);
    frame.fill(&outer, Color::from_rgb8(31, 47, 67));
    frame.stroke(
        &outer,
        canvas::Stroke::default().with_color(accent).with_width(2.0),
    );

    let label = count.to_string();
    if let Some(font_size) = aggregate_count_font_size(&label, radius) {
        let text_width = label.chars().count() as f32 * font_size * 0.62;
        let mut count_text = text(&label, font_size, Color::WHITE);
        count_text.position = Point::new(center.x - text_width * 0.5, center.y - font_size * 0.62);
        frame.fill_text(count_text);
    }
    if down_count > 0 || degraded_count > 0 {
        let dot = Point::new(center.x + radius * 0.72, center.y - radius * 0.72);
        frame.fill(
            &canvas::Path::circle(dot, 3.0),
            status_color(if down_count > 0 {
                Status::Down
            } else {
                Status::Degraded
            }),
        );
    }
}

fn aggregate_count_font_size(label: &str, radius: f32) -> Option<f32> {
    let digits = label.chars().count() as f32;
    if digits <= 0.0 || !radius.is_finite() || radius <= 0.0 {
        return None;
    }
    let width_limited = radius * 1.45 / (digits * 0.62);
    let font_size = width_limited.min(radius * 0.90).min(11.5);
    (font_size >= 5.0).then_some(font_size)
}

fn draw_device_node(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    node_index: NodeIndex,
    node: &topo_core::Node,
    center: Point,
    muted: bool,
    style: NodeRenderStyle,
) {
    let outline_tier = scene.node_outline_tier(node_index);
    if let Some(glyph) = scene
        .datacom()
        .has_data()
        .then(|| datacom::device_glyph(scene.datacom(), node_index))
        .flatten()
    {
        datacom::draw_datacom_device(frame, node, outline_tier, center, muted, style, glyph);
        return;
    }
    let shape = node_shape_path(outline_tier, center, style.radius);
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
            if !muted && matches!(node.status, Status::Down | Status::Degraded) {
                let dot = Point::new(
                    center.x + style.radius * 0.72,
                    center.y - style.radius * 0.72,
                );
                frame.fill(&canvas::Path::circle(dot, 2.2), status_color(node.status));
            }
            return;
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
            return;
        }
        DetailLevel::Detailed | DetailLevel::Inspection => {}
    }

    frame.fill(
        &shape,
        if muted {
            Color::from_rgb8(241, 244, 248)
        } else {
            Color::from_rgb8(249, 251, 253)
        },
    );
    frame.stroke(
        &shape,
        canvas::Stroke::default()
            .with_color(if muted {
                Color::from_rgb8(210, 218, 227)
            } else {
                Color::from_rgb8(184, 196, 211)
            })
            .with_width(2.0),
    );

    let icon_color = if muted { NODE_ICON_MUTED } else { NODE_ICON };
    let glyph_scale = style.glyph_scale();
    match outline_tier {
        Tier::Core => draw_router_icon(frame, center, icon_color, glyph_scale),
        Tier::Aggregation => draw_aggregation_icon(frame, center, icon_color, glyph_scale),
        Tier::Access => draw_access_icon(frame, center, icon_color, glyph_scale),
        Tier::Unknown => draw_unknown_device_icon(frame, center, icon_color, glyph_scale),
    }
    draw_status_marker(
        frame,
        Point::new(center.x + 10.2 * glyph_scale, center.y - 10.2 * glyph_scale),
        node.status,
        muted,
        glyph_scale,
    );
}

fn draw_router_icon(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    color: Color,
    scale: f32,
) {
    let extent = 6.8 * scale;
    let horizontal = canvas::Path::new(|builder| {
        builder.move_to(Point::new(center.x - extent, center.y));
        builder.line_to(Point::new(center.x + extent, center.y));
    });
    let vertical = canvas::Path::new(|builder| {
        builder.move_to(Point::new(center.x, center.y - extent));
        builder.line_to(Point::new(center.x, center.y + extent));
    });
    let stroke = canvas::Stroke::default()
        .with_color(color)
        .with_width((1.55 * scale).clamp(0.9, 2.0))
        .with_line_cap(canvas::LineCap::Round);
    frame.stroke(&horizontal, stroke);
    frame.stroke(&vertical, stroke);

    for points in [
        [
            Point::new(center.x + 7.0 * scale, center.y),
            Point::new(center.x + 3.8 * scale, center.y - 2.25 * scale),
            Point::new(center.x + 3.8 * scale, center.y + 2.25 * scale),
        ],
        [
            Point::new(center.x - 7.0 * scale, center.y),
            Point::new(center.x - 3.8 * scale, center.y + 2.25 * scale),
            Point::new(center.x - 3.8 * scale, center.y - 2.25 * scale),
        ],
        [
            Point::new(center.x, center.y - 7.0 * scale),
            Point::new(center.x - 2.25 * scale, center.y - 3.8 * scale),
            Point::new(center.x + 2.25 * scale, center.y - 3.8 * scale),
        ],
        [
            Point::new(center.x, center.y + 7.0 * scale),
            Point::new(center.x + 2.25 * scale, center.y + 3.8 * scale),
            Point::new(center.x - 2.25 * scale, center.y + 3.8 * scale),
        ],
    ] {
        frame.fill(&polygon_path(&points), color);
    }
}

fn draw_aggregation_icon(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    color: Color,
    scale: f32,
) {
    for row in [-4.4_f32, 0.9] {
        for column in [-4.7_f32, 0.0, 4.7] {
            frame.fill_rectangle(
                Point::new(center.x + (column - 1.55) * scale, center.y + row * scale),
                Size::new(3.1 * scale, 2.25 * scale),
                color,
            );
        }
    }
}

fn draw_access_icon(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    color: Color,
    scale: f32,
) {
    let uplink = canvas::Path::new(|builder| {
        builder.move_to(Point::new(center.x, center.y - 0.2 * scale));
        builder.line_to(Point::new(center.x, center.y - 5.6 * scale));
    });
    frame.stroke(
        &uplink,
        canvas::Stroke::default()
            .with_color(color)
            .with_width((1.45 * scale).clamp(0.9, 2.0))
            .with_line_cap(canvas::LineCap::Round),
    );
    frame.fill(
        &polygon_path(&[
            Point::new(center.x, center.y - 6.8 * scale),
            Point::new(center.x - 2.25 * scale, center.y - 3.7 * scale),
            Point::new(center.x + 2.25 * scale, center.y - 3.7 * scale),
        ]),
        color,
    );
    for column in [-4.7_f32, 0.0, 4.7] {
        frame.fill_rectangle(
            Point::new(center.x + (column - 1.55) * scale, center.y + 1.9 * scale),
            Size::new(3.1 * scale, 2.6 * scale),
            color,
        );
    }
}

fn draw_unknown_device_icon(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    color: Color,
    scale: f32,
) {
    let ring = canvas::Path::circle(center, 3.7 * scale);
    frame.stroke(
        &ring,
        canvas::Stroke::default()
            .with_color(color)
            .with_width((1.5 * scale).clamp(0.9, 2.0)),
    );
    let dot = canvas::Path::circle(center, 1.15 * scale);
    frame.fill(&dot, color);
}

fn draw_status_marker(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    status: Status,
    muted: bool,
    scale: f32,
) {
    let halo = canvas::Path::circle(center, 4.9 * scale);
    frame.fill(&halo, Color::WHITE);
    let (color, marker) = match (status, muted) {
        (Status::Up, false) => (Color::from_rgb8(25, 113, 79), 0),
        (Status::Up, true) => (Color::from_rgb8(98, 143, 121), 0),
        (Status::Degraded, false) => (Color::from_rgb8(190, 102, 0), 1),
        (Status::Degraded, true) => (Color::from_rgb8(170, 133, 82), 1),
        (Status::Down, false) => (Color::from_rgb8(183, 38, 53), 2),
        (Status::Down, true) => (Color::from_rgb8(172, 104, 113), 2),
        (Status::Unknown, false) => (Color::from_rgb8(95, 111, 131), 3),
        (Status::Unknown, true) => (Color::from_rgb8(139, 150, 164), 3),
    };
    match marker {
        0 => {
            frame.fill(&canvas::Path::circle(center, 3.25 * scale), color);
        }
        1 => {
            frame.fill(
                &polygon_path(&[
                    Point::new(center.x, center.y - 3.9 * scale),
                    Point::new(center.x + 3.5 * scale, center.y + 3.0 * scale),
                    Point::new(center.x - 3.5 * scale, center.y + 3.0 * scale),
                ]),
                color,
            );
        }
        2 => {
            frame.fill(
                &polygon_path(&[
                    Point::new(center.x, center.y - 4.0 * scale),
                    Point::new(center.x + 3.6 * scale, center.y),
                    Point::new(center.x, center.y + 4.0 * scale),
                    Point::new(center.x - 3.6 * scale, center.y),
                ]),
                color,
            );
        }
        _ => {
            let ring = canvas::Path::circle(center, 3.0 * scale);
            frame.stroke(
                &ring,
                canvas::Stroke::default()
                    .with_color(color)
                    .with_width((1.5 * scale).clamp(0.9, 2.0)),
            );
        }
    }
}

fn draw_incident_nodes(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    simplify_gesture: bool,
    drag: Option<&DragOverlay>,
) {
    let style = NodeRenderStyle::from_zoom(transform.camera.zoom);
    let source_node = match &incident.source {
        IncidentSource::Node(id) => scene.node_index(id),
        IncidentSource::Link(_) => None,
    };
    let compact_nodes = simplify_gesture || incident.affected_nodes.len() > 1_200;
    let show_hops =
        !simplify_gesture && incident.affected_nodes.len() <= 180 && style.radius >= 13.0;

    for &node_index in &incident.affected_nodes {
        if !incident_node_draw_visible(scene, projection, incident, node_index, drag) {
            continue;
        }
        let Some(position) = moved_node_world_position(scene, node_index, drag) else {
            continue;
        };
        let logical = transform.world_to_logical(position);
        let is_source = source_node == Some(node_index);
        let distance = if is_source {
            0
        } else {
            incident
                .node_distances
                .get(node_index as usize)
                .copied()
                .flatten()
                .unwrap_or(1)
        };
        let ring_radius = style.radius
            + if is_source {
                INCIDENT_SOURCE_RING_OFFSET
            } else {
                INCIDENT_OTHER_RING_OFFSET
            };
        let stroke_width = if is_source { 3.2 } else { 2.4 };
        let show_hop = show_hops && distance > 0;
        let cull_margin = f64::from((ring_radius + stroke_width * 0.5).max(if show_hop {
            ring_radius + 3.0
        } else {
            0.0
        }));
        if !point_in_frame(logical, cull_margin, frame.width(), frame.height()) {
            continue;
        }

        let color = incident_color(distance);
        let center = Point::new(logical.x as f32, logical.y as f32);
        if compact_nodes && !is_source {
            let dot_radius = (style.radius * 0.58).clamp(2.4, 4.6);
            frame.fill(&canvas::Path::circle(center, dot_radius), color);
            continue;
        }

        let ring = node_shape_path(scene.node_outline_tier(node_index), center, ring_radius);
        frame.stroke(
            &ring,
            canvas::Stroke::default()
                .with_color(color)
                .with_width(stroke_width)
                .with_line_join(canvas::LineJoin::Round),
        );
        if show_hop {
            draw_hop_badge(frame, center, style.radius, ring_radius, distance, color);
        }
    }
    draw_incident_support_nodes(frame, scene, projection, transform, incident, drag);
}

fn draw_incident_support_nodes(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    drag: Option<&DragOverlay>,
) {
    if incident.support_only_nodes.is_empty() {
        return;
    }
    let style = NodeRenderStyle::from_zoom(transform.camera.zoom);
    let ring_radius = style.radius + INCIDENT_SUPPORT_RING_OFFSET;
    let stroke_width = 2.2;
    for &node_index in &incident.support_only_nodes {
        if incident
            .node_distances
            .get(node_index as usize)
            .copied()
            .flatten()
            .is_some()
            || !incident_node_draw_visible(scene, projection, incident, node_index, drag)
        {
            continue;
        }
        let Some(position) = moved_node_world_position(scene, node_index, drag) else {
            continue;
        };
        let logical = transform.world_to_logical(position);
        if !point_in_frame(
            logical,
            f64::from(ring_radius + stroke_width * 0.5),
            frame.width(),
            frame.height(),
        ) {
            continue;
        }
        let center = Point::new(logical.x as f32, logical.y as f32);
        let ring = node_shape_path(scene.node_outline_tier(node_index), center, ring_radius);
        let mut stroke = canvas::Stroke::default()
            .with_color(INCIDENT_PURPLE)
            .with_width(stroke_width)
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round);
        stroke.line_dash = canvas::LineDash {
            segments: &[4.0, 3.0],
            offset: 0,
        };
        frame.stroke(&ring, stroke);
    }
}

fn incident_color(distance: u8) -> Color {
    if distance == 0 {
        INCIDENT_RED
    } else if distance <= 4 {
        INCIDENT_AMBER
    } else {
        INCIDENT_PURPLE
    }
}

fn draw_hop_badge(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: Point,
    display_radius: f32,
    ring_radius: f32,
    distance: u8,
    color: Color,
) {
    let badge_radius = (display_radius * 0.39).clamp(4.2, 6.5);
    let center_distance = ring_radius - badge_radius * 0.75;
    let diagonal = center_distance * std::f32::consts::FRAC_1_SQRT_2;
    let marker_center = Point::new(center.x - diagonal, center.y - diagonal);
    let marker = canvas::Path::circle(marker_center, badge_radius);
    frame.fill(&marker, Color::WHITE);
    frame.fill(
        &canvas::Path::circle(marker_center, badge_radius * 0.80),
        color,
    );
    let label = distance.to_string();
    let font_size = (badge_radius * 1.38).clamp(7.4, 9.0);
    let text_width = label.chars().count() as f32 * font_size * 0.62;
    let mut hop = text(&label, font_size, Color::WHITE);
    hop.position = Point::new(
        marker_center.x - text_width * 0.5,
        marker_center.y - font_size * 0.62,
    );
    frame.fill_text(hop);
}

fn incident_source_clearance_radius(incident: &IncidentAnalysis, transform: ViewTransform) -> f32 {
    match &incident.source {
        IncidentSource::Node(_) => NodeRenderStyle::from_zoom(transform.camera.zoom).radius,
        IncidentSource::Link(_) => LINK_SOURCE_MARKER_CLEARANCE,
    }
}

fn incident_source_pointer_radius(incident: &IncidentAnalysis, transform: ViewTransform) -> f32 {
    match &incident.source {
        IncidentSource::Node(_) => NodeRenderStyle::from_zoom(transform.camera.zoom).radius,
        IncidentSource::Link(_) => LINK_SOURCE_POINTER_OFFSET,
    }
}

#[cfg(test)]
fn draw_incident_source_marker(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    title_placements: &[GroupTitlePlacement],
    drag: Option<&DragOverlay>,
) {
    let source_marker = incident_source_marker(
        scene,
        projection,
        transform,
        incident,
        frame.width(),
        frame.height(),
        title_placements,
        drag,
    );
    draw_incident_source_marker_cached(frame, incident, source_marker);
}

fn draw_incident_source_marker_cached(
    frame: &mut canvas::Frame<iced::Renderer>,
    incident: &IncidentAnalysis,
    source_marker: Option<IncidentSourceMarker>,
) {
    let Some(marker) = source_marker else {
        return;
    };
    let layout = marker.layout;

    let outer = canvas::Path::rounded_rectangle(
        Point::new(layout.x - 2.0, layout.y - 2.0),
        Size::new(SOURCE_MARKER_WIDTH + 4.0, SOURCE_MARKER_HEIGHT + 4.0),
        8.0.into(),
    );
    frame.fill(&outer, Color::from_rgba8(255, 255, 255, 246.0 / 255.0));
    let badge = canvas::Path::rounded_rectangle(
        Point::new(layout.x, layout.y),
        Size::new(SOURCE_MARKER_WIDTH, SOURCE_MARKER_HEIGHT),
        6.0.into(),
    );
    frame.fill(&badge, INCIDENT_RED);
    frame.fill(&polygon_path(&layout.pointer), INCIDENT_RED);

    let mut label = text(
        incident_focus::source_marker_label(incident),
        11.5,
        Color::WHITE,
    );
    label.position = Point::new(layout.x + 9.5, layout.y + 3.0);
    frame.fill_text(label);
}

fn incident_source_logical_center(
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    frame_width: f32,
    frame_height: f32,
    drag: Option<&DragOverlay>,
) -> Option<topo_render::LogicalPoint> {
    match &incident.source {
        IncidentSource::Node(id) => {
            let node_index = scene.node_index(id)?;
            if !incident_node_draw_visible(scene, projection, incident, node_index, drag) {
                return None;
            }
            moved_node_world_position(scene, node_index, drag)
                .map(|position| transform.world_to_logical(position))
        }
        IncidentSource::Link(_) => incident_focus::visible_source_link_midpoint(
            scene,
            projection,
            transform,
            incident,
            drag,
            frame_width,
            frame_height,
        ),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum SourceMarkerSide {
    Above,
    Below,
    Right,
    Left,
}

impl SourceMarkerSide {
    fn vector(self) -> (f64, f64) {
        match self {
            Self::Above => (0.0, -1.0),
            Self::Below => (0.0, 1.0),
            Self::Right => (1.0, 0.0),
            Self::Left => (-1.0, 0.0),
        }
    }

    fn default_rank(self) -> usize {
        match self {
            Self::Above => 0,
            Self::Below => 1,
            Self::Right => 2,
            Self::Left => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SourceMarkerLayout {
    x: f32,
    y: f32,
    side: SourceMarkerSide,
    pointer: [Point; 3],
}

impl SourceMarkerLayout {
    fn badge_rect(self) -> ScreenRect {
        ScreenRect {
            min_x: f64::from(self.x - 2.0),
            min_y: f64::from(self.y - 2.0),
            max_x: f64::from(self.x + SOURCE_MARKER_WIDTH + 2.0),
            max_y: f64::from(self.y + SOURCE_MARKER_HEIGHT + 2.0),
        }
    }

    fn pointer_rect(self) -> ScreenRect {
        let min_x = self
            .pointer
            .iter()
            .map(|point| f64::from(point.x))
            .fold(f64::INFINITY, f64::min);
        let min_y = self
            .pointer
            .iter()
            .map(|point| f64::from(point.y))
            .fold(f64::INFINITY, f64::min);
        let max_x = self
            .pointer
            .iter()
            .map(|point| f64::from(point.x))
            .fold(f64::NEG_INFINITY, f64::max);
        let max_y = self
            .pointer
            .iter()
            .map(|point| f64::from(point.y))
            .fold(f64::NEG_INFINITY, f64::max);
        ScreenRect {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    fn pointer_far_rect(self, target: Point, target_radius: f64) -> Option<ScreenRect> {
        let rect = self.pointer_rect();
        // The triangle must approach its target, so its near-tip area is
        // intentionally exempt from the source-link clearance check.
        let (min_x, min_y, max_x, max_y) = match self.side {
            SourceMarkerSide::Above => (
                rect.min_x,
                rect.min_y,
                rect.max_x,
                f64::from(target.y) - target_radius,
            ),
            SourceMarkerSide::Below => (
                rect.min_x,
                f64::from(target.y) + target_radius,
                rect.max_x,
                rect.max_y,
            ),
            SourceMarkerSide::Right => (
                f64::from(target.x) + target_radius,
                rect.min_y,
                rect.max_x,
                rect.max_y,
            ),
            SourceMarkerSide::Left => (
                rect.min_x,
                rect.min_y,
                f64::from(target.x) - target_radius,
                rect.max_y,
            ),
        };
        (min_x < max_x && min_y < max_y).then_some(ScreenRect {
            min_x,
            min_y,
            max_x,
            max_y,
        })
    }

    fn reserved_rect(self) -> ScreenRect {
        let mut rect = ScreenRect {
            min_x: f64::from(self.x - SOURCE_MARKER_RESERVED_MARGIN),
            min_y: f64::from(self.y - SOURCE_MARKER_RESERVED_MARGIN),
            max_x: f64::from(self.x + SOURCE_MARKER_WIDTH + SOURCE_MARKER_RESERVED_MARGIN),
            max_y: f64::from(self.y + SOURCE_MARKER_HEIGHT + SOURCE_MARKER_RESERVED_MARGIN),
        };
        for point in self.pointer {
            rect = rect.union(ScreenRect {
                min_x: f64::from(point.x - 2.0),
                min_y: f64::from(point.y - 2.0),
                max_x: f64::from(point.x + 2.0),
                max_y: f64::from(point.y + 2.0),
            });
        }
        rect
    }
}

fn source_marker_layout(
    center: Point,
    clearance_radius: f32,
    pointer_radius: f32,
    frame_width: f32,
    frame_height: f32,
    title_placements: &[GroupTitlePlacement],
    node_clear: impl Fn(ScreenRect) -> bool,
) -> Option<SourceMarkerLayout> {
    source_marker_candidates(
        center,
        clearance_radius,
        pointer_radius,
        frame_width,
        frame_height,
        SOURCE_MARKER_SIDES,
    )
    .into_iter()
    .find(|layout| {
        source_marker_layout_fits(*layout, frame_width, frame_height, title_placements)
            && node_clear(layout.reserved_rect())
    })
}

fn source_marker_candidates(
    center: Point,
    clearance_radius: f32,
    pointer_radius: f32,
    frame_width: f32,
    frame_height: f32,
    side_order: [SourceMarkerSide; 4],
) -> Vec<SourceMarkerLayout> {
    side_order
        .into_iter()
        .filter_map(|side| {
            source_marker_side_layout(
                center,
                clearance_radius,
                pointer_radius,
                frame_width,
                frame_height,
                side,
            )
        })
        .collect()
}

fn source_marker_layout_fits(
    layout: SourceMarkerLayout,
    frame_width: f32,
    frame_height: f32,
    title_placements: &[GroupTitlePlacement],
) -> bool {
    let rect = layout.reserved_rect();
    rect.min_x >= 0.0
        && rect.min_y >= 0.0
        && rect.max_x <= f64::from(frame_width)
        && rect.max_y <= f64::from(frame_height)
        && title_placements
            .iter()
            .all(|placement| !rect.intersects_padded(placement.rect, 2.0))
}

fn source_marker_sides_for_tangent((tangent_x, tangent_y): (f64, f64)) -> [SourceMarkerSide; 4] {
    let length = tangent_x.hypot(tangent_y);
    if !length.is_finite() || length <= f64::EPSILON {
        return SOURCE_MARKER_SIDES;
    }
    let tangent_x = tangent_x / length;
    let tangent_y = tangent_y / length;
    let alignment = |side: SourceMarkerSide| {
        let (side_x, side_y) = side.vector();
        (side_x * tangent_x + side_y * tangent_y).abs()
    };
    let mut sides = SOURCE_MARKER_SIDES;
    sides.sort_by(|left, right| {
        alignment(*left)
            .total_cmp(&alignment(*right))
            .then_with(|| left.default_rank().cmp(&right.default_rank()))
    });
    sides
}

fn source_marker_side_layout(
    center: Point,
    clearance_radius: f32,
    pointer_radius: f32,
    frame_width: f32,
    frame_height: f32,
    side: SourceMarkerSide,
) -> Option<SourceMarkerLayout> {
    let width = SOURCE_MARKER_WIDTH;
    let height = SOURCE_MARKER_HEIGHT;
    let gap = clearance_radius + SOURCE_MARKER_GAP;
    let margin = SOURCE_MARKER_BADGE_MARGIN;
    let max_x = frame_width - width - margin;
    let max_y = frame_height - height - margin;
    if max_x < margin || max_y < margin {
        return None;
    }

    let (x, y, pointer) = match side {
        SourceMarkerSide::Above => {
            let x = (center.x - width * 0.5).clamp(margin, max_x);
            let y = center.y - gap - height;
            if y < margin || y > max_y {
                return None;
            }
            if center.x < x + 5.0 || center.x > x + width - 5.0 {
                return None;
            }
            let base_x = center.x;
            (
                x,
                y,
                [
                    Point::new(base_x, center.y - pointer_radius),
                    Point::new(base_x - SOURCE_MARKER_POINTER_HALF_WIDTH, y + height - 0.5),
                    Point::new(base_x + SOURCE_MARKER_POINTER_HALF_WIDTH, y + height - 0.5),
                ],
            )
        }
        SourceMarkerSide::Below => {
            let x = (center.x - width * 0.5).clamp(margin, max_x);
            let y = center.y + gap;
            if y < margin || y > max_y {
                return None;
            }
            if center.x < x + 5.0 || center.x > x + width - 5.0 {
                return None;
            }
            let base_x = center.x;
            (
                x,
                y,
                [
                    Point::new(base_x, center.y + pointer_radius),
                    Point::new(base_x - SOURCE_MARKER_POINTER_HALF_WIDTH, y + 0.5),
                    Point::new(base_x + SOURCE_MARKER_POINTER_HALF_WIDTH, y + 0.5),
                ],
            )
        }
        SourceMarkerSide::Right => {
            let x = center.x + gap;
            let y = (center.y - height * 0.5).clamp(margin, max_y);
            if x < margin || x > max_x {
                return None;
            }
            if center.y < y + 5.0 || center.y > y + height - 5.0 {
                return None;
            }
            let base_y = center.y;
            (
                x,
                y,
                [
                    Point::new(center.x + pointer_radius, base_y),
                    Point::new(x + 0.5, base_y - SOURCE_MARKER_POINTER_HALF_WIDTH),
                    Point::new(x + 0.5, base_y + SOURCE_MARKER_POINTER_HALF_WIDTH),
                ],
            )
        }
        SourceMarkerSide::Left => {
            let x = center.x - gap - width;
            let y = (center.y - height * 0.5).clamp(margin, max_y);
            if x < margin || x > max_x {
                return None;
            }
            if center.y < y + 5.0 || center.y > y + height - 5.0 {
                return None;
            }
            let base_y = center.y;
            (
                x,
                y,
                [
                    Point::new(center.x - pointer_radius, base_y),
                    Point::new(x + width - 0.5, base_y - SOURCE_MARKER_POINTER_HALF_WIDTH),
                    Point::new(x + width - 0.5, base_y + SOURCE_MARKER_POINTER_HALF_WIDTH),
                ],
            )
        }
    };
    Some(SourceMarkerLayout {
        x,
        y,
        side,
        pointer,
    })
}

fn screen_rect_to_world_bounds(
    rect: ScreenRect,
    transform: ViewTransform,
    screen_padding: f64,
) -> Option<WorldRect> {
    let zoom = transform.camera.zoom;
    if !zoom.is_finite() || zoom <= f64::EPSILON {
        return None;
    }
    let half_width = transform.viewport.logical_width * 0.5;
    let half_height = transform.viewport.logical_height * 0.5;
    let left = transform.camera.center_world.x + (rect.min_x - screen_padding - half_width) / zoom;
    let right = transform.camera.center_world.x + (rect.max_x + screen_padding - half_width) / zoom;
    let top = transform.camera.center_world.y + (rect.min_y - screen_padding - half_height) / zoom;
    let bottom =
        transform.camera.center_world.y + (rect.max_y + screen_padding - half_height) / zoom;
    let bounds = WorldRect {
        min_x: left.min(right),
        max_x: left.max(right),
        min_y: top.min(bottom),
        max_y: top.max(bottom),
    };
    (bounds.min_x.is_finite()
        && bounds.min_y.is_finite()
        && bounds.max_x.is_finite()
        && bounds.max_y.is_finite())
    .then_some(bounds)
}

#[allow(clippy::too_many_arguments)]
fn source_marker_link_obstacles(
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    candidates: &[SourceMarkerLayout],
    source_link: LinkIndex,
    drag: Option<&DragOverlay>,
    prepared_drag_links: Option<&PreparedDragLinks>,
    frame_width: f32,
    frame_height: f32,
) -> Option<Vec<Vec<[Point; 2]>>> {
    let query_rect = candidates
        .iter()
        .map(|layout| layout.reserved_rect())
        .reduce(ScreenRect::union)?;
    let obstacle_rect = ScreenRect {
        min_x: query_rect.min_x - SOURCE_MARKER_NEIGHBOR_CLEARANCE,
        min_y: query_rect.min_y - SOURCE_MARKER_NEIGHBOR_CLEARANCE,
        max_x: query_rect.max_x + SOURCE_MARKER_NEIGHBOR_CLEARANCE,
        max_y: query_rect.max_y + SOURCE_MARKER_NEIGHBOR_CLEARANCE,
    };
    let world_bounds =
        screen_rect_to_world_bounds(query_rect, transform, SOURCE_MARKER_NEIGHBOR_CLEARANCE)?;
    let static_links =
        scene.links_in_world_rect_bounded(world_bounds, SOURCE_MARKER_LINK_RAW_BUDGET)?;
    let moving_links = drag.map_or(&[][..], |drag| drag.moving_links.as_slice());
    if moving_links.len() > SOURCE_MARKER_LINK_RAW_BUDGET {
        return None;
    }
    let mut obstacles = Vec::new();
    for link_index in static_links {
        if link_index == source_link || moving_links.binary_search(&link_index).is_ok() {
            continue;
        }
        let segments = incident_focus::visible_link_segments(
            scene,
            projection,
            transform,
            link_index,
            drag,
            frame_width,
            frame_height,
        );
        if segments
            .iter()
            .any(|segment| datacom_labels::segment_intersects_rect(*segment, obstacle_rect, 0.0))
        {
            if obstacles.len() >= SOURCE_MARKER_LINK_NEIGHBOR_BUDGET {
                return None;
            }
            obstacles.push(segments);
        }
    }
    let Some(drag) = drag else {
        return Some(obstacles);
    };
    let mut seen_moving = HashSet::with_capacity(moving_links.len());
    for &link_index in moving_links {
        if link_index == source_link || !seen_moving.insert(link_index) {
            continue;
        }
        let segments = if let Some(prepared) = prepared_drag_links {
            let Some(runs) = prepared.runs_for(link_index) else {
                continue;
            };
            if !runs.iter().any(|run| {
                run.windows(2).any(|pair| {
                    datacom_labels::segment_intersects_rect([pair[0], pair[1]], obstacle_rect, 0.0)
                })
            }) {
                continue;
            }
            let mut segments = Vec::new();
            for run in runs {
                for pair in run.windows(2) {
                    segments.push([pair[0], pair[1]]);
                }
            }
            segments
        } else {
            let Some(geometry) = scene.link_geometry(link_index) else {
                continue;
            };
            if geometry.points.len() < 2 || !projection.link_filter_visible(link_index) {
                continue;
            }
            if !moved_link_bounds_intersect(geometry, drag, world_bounds) {
                continue;
            }
            let segments = incident_focus::visible_link_segments(
                scene,
                projection,
                transform,
                link_index,
                Some(drag),
                frame_width,
                frame_height,
            );
            if !segments.iter().any(|segment| {
                datacom_labels::segment_intersects_rect(*segment, obstacle_rect, 0.0)
            }) {
                continue;
            }
            segments
        };
        if obstacles.len() >= SOURCE_MARKER_LINK_NEIGHBOR_BUDGET {
            return None;
        }
        obstacles.push(segments);
    }
    Some(obstacles)
}

fn moved_link_bounds_intersect(
    geometry: &LinkGeometry,
    drag: &DragOverlay,
    bounds: WorldRect,
) -> bool {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for point_index in 0..geometry.points.len() {
        let Some((_, point)) = moved_link_world_point(geometry, Some(drag), point_index) else {
            return false;
        };
        min_x = min_x.min(point.x);
        min_y = min_y.min(point.y);
        max_x = max_x.max(point.x);
        max_y = max_y.max(point.y);
    }
    min_x <= bounds.max_x && max_x >= bounds.min_x && min_y <= bounds.max_y && max_y >= bounds.min_y
}

fn source_marker_link_layout_clear(
    source: &incident_focus::VisibleSourceLink,
    obstacles: &[Vec<[Point; 2]>],
    layout: SourceMarkerLayout,
    target: Point,
) -> bool {
    let badge = layout.badge_rect();
    if source.segments.iter().any(|segment| {
        datacom_labels::segment_intersects_rect(*segment, badge, SOURCE_MARKER_SOURCE_LINK_PADDING)
    }) {
        return false;
    }
    if let Some(pointer) = layout.pointer_far_rect(target, SOURCE_MARKER_POINTER_TARGET_RADIUS) {
        if source
            .segments
            .iter()
            .any(|segment| datacom_labels::segment_intersects_rect(*segment, pointer, 0.0))
        {
            return false;
        }
    }

    let pointer = layout.pointer_rect();
    !obstacles.iter().flatten().any(|segment| {
        datacom_labels::segment_intersects_rect(*segment, badge, SOURCE_MARKER_NEIGHBOR_CLEARANCE)
            || datacom_labels::segment_intersects_rect(
                *segment,
                pointer,
                SOURCE_MARKER_NEIGHBOR_CLEARANCE,
            )
    })
}

fn source_marker_overlaps_nodes(
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    rect: ScreenRect,
    drag: Option<&DragOverlay>,
) -> bool {
    let node_radius = f64::from(
        NodeRenderStyle::from_zoom(transform.camera.zoom).radius + SOURCE_MARKER_NODE_CLEARANCE,
    );
    let Some(query_bounds) = screen_rect_to_world_bounds(rect, transform, node_radius) else {
        return true;
    };
    let source_node = match &incident.source {
        IncidentSource::Node(id) => scene.node_index(id),
        IncidentSource::Link(_) => None,
    };
    let mut overlaps = |node_index: NodeIndex| {
        if source_node == Some(node_index)
            || !projection.node_filter_visible(node_index)
            || (!projection.node_draw_visible(node_index)
                && drag_delta_for_node(drag, node_index).is_none())
        {
            return false;
        }
        let Some(world) = moved_node_world_position(scene, node_index, drag) else {
            return false;
        };
        if !world_point_in_rect(world, query_bounds) {
            return false;
        }
        let center = transform.world_to_logical(world);
        match incident.source {
            // Preserve the established node-source placement contract.
            IncidentSource::Node(_) => {
                let node_rect = ScreenRect {
                    min_x: center.x - node_radius,
                    min_y: center.y - node_radius,
                    max_x: center.x + node_radius,
                    max_y: center.y + node_radius,
                };
                rect.intersects_padded(node_rect, 0.0)
            }
            // Link badges are already checked as separate shapes. Using the
            // node's actual circular footprint avoids rejecting self-loops on
            // empty corners of a combined reserved rectangle.
            IncidentSource::Link(_) => {
                let distance_x = if rect.max_x < center.x {
                    center.x - rect.max_x
                } else if rect.min_x > center.x {
                    rect.min_x - center.x
                } else {
                    0.0
                };
                let distance_y = if rect.max_y < center.y {
                    center.y - rect.max_y
                } else if rect.min_y > center.y {
                    rect.min_y - center.y
                } else {
                    0.0
                };
                distance_x.hypot(distance_y) <= node_radius
            }
        }
    };

    let Some(node_indices) =
        scene.nodes_in_world_rect_bounded(query_bounds, SOURCE_MARKER_NODE_BUDGET)
    else {
        return true;
    };
    if drag.is_some_and(|drag| drag.moving_nodes.len() > SOURCE_MARKER_NODE_BUDGET) {
        return true;
    }
    node_indices.into_iter().any(&mut overlaps)
        || drag.is_some_and(|drag| drag.moving_nodes.iter().copied().any(&mut overlaps))
}

#[derive(Clone, Copy, Debug)]
struct IncidentSourceMarker {
    layout: SourceMarkerLayout,
    reserved_rect: ScreenRect,
}

#[allow(clippy::too_many_arguments)]
fn incident_source_marker(
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    frame_width: f32,
    frame_height: f32,
    title_placements: &[GroupTitlePlacement],
    drag: Option<&DragOverlay>,
) -> Option<IncidentSourceMarker> {
    incident_source_marker_with_prepared(
        scene,
        projection,
        transform,
        incident,
        frame_width,
        frame_height,
        title_placements,
        drag,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn incident_source_marker_with_prepared(
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    frame_width: f32,
    frame_height: f32,
    title_placements: &[GroupTitlePlacement],
    drag: Option<&DragOverlay>,
    prepared_drag_links: Option<&PreparedDragLinks>,
) -> Option<IncidentSourceMarker> {
    if projection.detail_level() == DetailLevel::Overview {
        return None;
    }
    let clearance_radius = incident_source_clearance_radius(incident, transform);
    let layout = match &incident.source {
        IncidentSource::Node(_) => {
            let center = incident_source_logical_center(
                scene,
                projection,
                transform,
                incident,
                frame_width,
                frame_height,
                drag,
            )?;
            source_marker_layout(
                Point::new(center.x as f32, center.y as f32),
                clearance_radius,
                incident_source_pointer_radius(incident, transform),
                frame_width,
                frame_height,
                title_placements,
                |rect| {
                    !source_marker_overlaps_nodes(
                        scene, projection, transform, incident, rect, drag,
                    )
                },
            )?
        }
        IncidentSource::Link(_) => {
            let source = incident_focus::visible_source_link_geometry(
                scene,
                projection,
                transform,
                incident,
                drag,
                frame_width,
                frame_height,
            )?;
            let target = Point::new(source.midpoint.x as f32, source.midpoint.y as f32);
            let candidates = source_marker_candidates(
                target,
                clearance_radius,
                incident_source_pointer_radius(incident, transform),
                frame_width,
                frame_height,
                source_marker_sides_for_tangent(source.tangent),
            )
            .into_iter()
            .filter(|layout| {
                source_marker_layout_fits(*layout, frame_width, frame_height, title_placements)
                    && !source_marker_overlaps_nodes(
                        scene,
                        projection,
                        transform,
                        incident,
                        layout.badge_rect(),
                        drag,
                    )
                    && !source_marker_overlaps_nodes(
                        scene,
                        projection,
                        transform,
                        incident,
                        layout.pointer_rect(),
                        drag,
                    )
            })
            .collect::<Vec<_>>();
            let obstacles = source_marker_link_obstacles(
                scene,
                projection,
                transform,
                &candidates,
                source.link_index,
                drag,
                prepared_drag_links,
                frame_width,
                frame_height,
            )?;
            candidates.into_iter().find(|layout| {
                source_marker_link_layout_clear(&source, &obstacles, *layout, target)
            })?
        }
    };
    Some(IncidentSourceMarker {
        layout,
        reserved_rect: layout.reserved_rect(),
    })
}

#[allow(clippy::too_many_arguments)]
fn incident_source_badge_rect(
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    frame_width: f32,
    frame_height: f32,
    title_placements: &[GroupTitlePlacement],
    drag: Option<&DragOverlay>,
) -> Option<ScreenRect> {
    incident_source_marker(
        scene,
        projection,
        transform,
        incident,
        frame_width,
        frame_height,
        title_placements,
        drag,
    )
    .map(|marker| marker.reserved_rect)
}

fn draw_link_overlays(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    selection: &Selection,
    hover: &Hover,
    prepared_drag_links: Option<&PreparedDragLinks>,
) {
    if let Hover::Link { id } = hover {
        if let Some(geometry) = scene.link_geometry_by_id(id) {
            let moving_runs = prepared_drag_links
                .and_then(|prepared| prepared.runs_for(geometry.link_index))
                .filter(|_| projection.link_filter_visible(geometry.link_index));
            if moving_runs.is_some() || projection.link_draw_visible(scene, geometry.link_index) {
                draw_overlay_link_polyline(
                    frame,
                    geometry,
                    moving_runs,
                    transform,
                    Color::from_rgba8(47, 122, 214, 152.0 / 255.0),
                    2.2,
                );
            }
        }
    }
    if let Selection::Link { id } = selection {
        if let Some(geometry) = scene.link_geometry_by_id(id) {
            let moving_runs = prepared_drag_links
                .and_then(|prepared| prepared.runs_for(geometry.link_index))
                .filter(|_| projection.link_filter_visible(geometry.link_index));
            if moving_runs.is_some() || projection.link_draw_visible(scene, geometry.link_index) {
                draw_overlay_link_polyline(
                    frame,
                    geometry,
                    moving_runs,
                    transform,
                    Color::from_rgba8(19, 93, 193, 64.0 / 255.0),
                    8.8,
                );
                draw_overlay_link_polyline(
                    frame,
                    geometry,
                    moving_runs,
                    transform,
                    Color::from_rgba8(19, 93, 193, 138.0 / 255.0),
                    2.4,
                );
            }
        }
    }
}

fn draw_overlays(
    frame: &mut canvas::Frame<iced::Renderer>,
    context: OverlayContext<'_>,
    selection: &Selection,
    hover: &Hover,
    drag: Option<&DragOverlay>,
) {
    if let Some(drag) = drag {
        draw_drag_nodes(
            frame,
            context.scene,
            context.projection,
            context.transform,
            drag,
        );
    } else {
        draw_hover(frame, context, hover);
        draw_selection(frame, context, selection);
    }
}

fn draw_selection(
    frame: &mut canvas::Frame<iced::Renderer>,
    context: OverlayContext<'_>,
    target: &Selection,
) {
    let color = SELECTED;
    match target {
        Selection::None => {}
        Selection::Node { id } => {
            if let Some(index) = context.scene.node_index(id) {
                draw_node_ring_in_context(frame, context, index, color, OutlineStyle::Selected);
            }
        }
        Selection::Nodes { ids } => {
            draw_nodes_ring(frame, context, ids, color, OutlineStyle::Selected);
        }
        Selection::Aggregate {
            key,
            member_ids,
            center_world,
            ..
        } => {
            if let Some(representation) = matching_aggregate_representation(
                context.aggregate_view,
                key,
                member_ids,
                *center_world,
            ) {
                draw_aggregate_ring(
                    frame,
                    context
                        .transform
                        .world_to_logical(representation.center_world),
                    representation.count(),
                    color,
                    OutlineStyle::Selected,
                );
            }
        }
        Selection::Link { .. } => {}
        Selection::Port { id, node_id, .. } => {
            if let Some(position) = port_overlay_position(
                context.scene,
                context.projection,
                context.transform,
                id,
                node_id,
            ) {
                draw_port_marker(frame, position, color);
            }
        }
        Selection::Group { member_ids, .. } => {
            draw_group_ring(frame, context, member_ids, color);
        }
    }
}

fn draw_nodes_ring(
    frame: &mut canvas::Frame<iced::Renderer>,
    context: OverlayContext<'_>,
    node_ids: &[String],
    color: Color,
    outline: OutlineStyle,
) {
    if let Some(view) = context.aggregate_view {
        let mut drawn = HashSet::new();
        for id in node_ids {
            let Some(index) = context.scene.node_index(id) else {
                continue;
            };
            if !context.projection.node_draw_visible(index) {
                continue;
            }
            let Some(representation) = view.representation_for_node(index) else {
                continue;
            };
            if drawn.insert(representation.key.as_str()) {
                draw_representation_ring(frame, context, representation, color, outline);
            }
        }
        return;
    }
    for id in node_ids {
        let Some(index) = context.scene.node_index(id) else {
            continue;
        };
        draw_node_ring(
            frame,
            context.scene,
            context.projection,
            index,
            context.transform,
            color,
            outline,
        );
    }
}

fn draw_selection_marquee(frame: &mut canvas::Frame<iced::Renderer>, marquee: &SelectionMarquee) {
    let [min_x, min_y, max_x, max_y] = marquee.bounds();
    let left = min_x.max(0.0);
    let top = min_y.max(0.0);
    let right = max_x.min(f64::from(frame.width()));
    let bottom = max_y.min(f64::from(frame.height()));
    if right <= left || bottom <= top {
        return;
    }
    let path = canvas::Path::rectangle(
        Point::new(left as f32, top as f32),
        Size::new((right - left) as f32, (bottom - top) as f32),
    );
    frame.fill(&path, MARQUEE_FILL);
    frame.stroke(
        &path,
        canvas::Stroke::default()
            .with_color(SELECTED)
            .with_width(1.0),
    );
}

fn draw_hover(
    frame: &mut canvas::Frame<iced::Renderer>,
    context: OverlayContext<'_>,
    target: &Hover,
) {
    match target {
        Hover::None => {}
        Hover::Node { id } => {
            if let Some(index) = context.scene.node_index(id) {
                draw_node_ring_in_context(frame, context, index, HOVERED, OutlineStyle::Hovered);
            }
        }
        Hover::Aggregate {
            key,
            member_ids,
            center_world,
            ..
        } => {
            if let Some(representation) = matching_aggregate_representation(
                context.aggregate_view,
                key,
                member_ids,
                *center_world,
            ) {
                draw_aggregate_ring(
                    frame,
                    context
                        .transform
                        .world_to_logical(representation.center_world),
                    representation.count(),
                    HOVERED,
                    OutlineStyle::Hovered,
                );
            }
        }
        Hover::Link { .. } => {}
        Hover::Port { id, node_id, .. } => {
            if let Some(position) = port_overlay_position(
                context.scene,
                context.projection,
                context.transform,
                id,
                node_id,
            ) {
                draw_port_marker(frame, position, HOVERED);
            }
        }
    }
}

fn matching_aggregate_representation<'a>(
    aggregate_view: Option<&'a topo_render::AggregateView>,
    key: &str,
    member_ids: &[String],
    center_world: WorldPoint,
) -> Option<&'a topo_render::PrimaryRepresentation> {
    let representation = aggregate_view?.representation_by_key(key)?;
    (representation.is_aggregate()
        && representation.count() == member_ids.len()
        && representation.member_ids.as_slice() == member_ids
        && representation.center_world == center_world)
        .then_some(representation)
}

fn draw_node_ring_in_context(
    frame: &mut canvas::Frame<iced::Renderer>,
    context: OverlayContext<'_>,
    index: NodeIndex,
    color: Color,
    outline: OutlineStyle,
) {
    if let Some(view) = context.aggregate_view {
        let Some(representation) = view.representation_for_node(index) else {
            return;
        };
        draw_representation_ring(frame, context, representation, color, outline);
        return;
    }
    draw_node_ring(
        frame,
        context.scene,
        context.projection,
        index,
        context.transform,
        color,
        outline,
    );
}

fn draw_representation_ring(
    frame: &mut canvas::Frame<iced::Renderer>,
    context: OverlayContext<'_>,
    representation: &topo_render::PrimaryRepresentation,
    color: Color,
    outline: OutlineStyle,
) {
    match representation.kind {
        topo_render::PrimaryKind::Node { node_index } => draw_node_ring(
            frame,
            context.scene,
            context.projection,
            node_index,
            context.transform,
            color,
            outline,
        ),
        topo_render::PrimaryKind::Aggregate { .. } => draw_aggregate_ring(
            frame,
            context
                .transform
                .world_to_logical(representation.center_world),
            representation.count(),
            color,
            outline,
        ),
    }
}

fn draw_group_ring(
    frame: &mut canvas::Frame<iced::Renderer>,
    context: OverlayContext<'_>,
    member_ids: &[String],
    color: Color,
) {
    if let Some(view) = context.aggregate_view {
        for representation in unique_member_representations(context.scene, view, member_ids) {
            draw_representation_ring(frame, context, representation, color, OutlineStyle::Group);
        }
        return;
    }
    for id in member_ids {
        if let Some(index) = context.scene.node_index(id) {
            draw_node_ring(
                frame,
                context.scene,
                context.projection,
                index,
                context.transform,
                color,
                OutlineStyle::Group,
            );
        }
    }
}

fn unique_member_representations<'a>(
    scene: &Scene,
    view: &'a topo_render::AggregateView,
    member_ids: &[String],
) -> Vec<&'a topo_render::PrimaryRepresentation> {
    let mut drawn = HashSet::new();
    let mut representations = Vec::new();
    for id in member_ids {
        let Some(index) = scene.node_index(id) else {
            continue;
        };
        let Some(representation) = view.representation_for_node(index) else {
            continue;
        };
        if drawn.insert(representation.key.as_str()) {
            representations.push(representation);
        }
    }
    representations
}

fn draw_node_ring(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    projection: &Projection,
    index: NodeIndex,
    transform: ViewTransform,
    color: Color,
    outline: OutlineStyle,
) {
    if !projection.node_draw_visible(index) {
        return;
    }
    let Some(position) = scene.node_position(index) else {
        return;
    };
    let logical = transform.world_to_logical(position);
    let style = NodeRenderStyle::from_zoom(transform.camera.zoom);
    let radius = style.radius + outline.offset();
    let width = outline.width();
    if !point_in_frame(
        logical,
        f64::from(radius + width * 0.5),
        frame.width(),
        frame.height(),
    ) {
        return;
    }
    let path = node_shape_path(
        scene.node_outline_tier(index),
        Point::new(logical.x as f32, logical.y as f32),
        radius,
    );
    frame.stroke(
        &path,
        canvas::Stroke::default()
            .with_color(color)
            .with_width(width)
            .with_line_join(canvas::LineJoin::Round),
    );
}

fn draw_aggregate_ring(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: topo_render::LogicalPoint,
    count: usize,
    color: Color,
    outline: OutlineStyle,
) {
    let radius = aggregate_radius_logical(count) + f64::from(outline.offset());
    let width = outline.width();
    if !point_in_frame(
        center,
        radius + f64::from(width * 0.5),
        frame.width(),
        frame.height(),
    ) {
        return;
    }
    let path = canvas::Path::circle(Point::new(center.x as f32, center.y as f32), radius as f32);
    frame.stroke(
        &path,
        canvas::Stroke::default()
            .with_color(color)
            .with_width(width),
    );
}

fn port_overlay_position(
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    port_id: &str,
    node_id: &str,
) -> Option<topo_render::LogicalPoint> {
    if projection.detail_level() != DetailLevel::Inspection {
        return None;
    }
    let node_index = scene.node_index(node_id)?;
    if !projection.node_draw_visible(node_index) {
        return None;
    }
    let snapshot = scene.snapshot();
    let port_index = scene.port_index(port_id)?;
    let port = snapshot.ports.get(port_index as usize)?;
    if port.node_id != node_id {
        return None;
    }

    // topo-render places a node's ports in stable-id order around the perimeter.
    let mut node_port_ids = snapshot
        .ports
        .iter()
        .filter(|port| port.node_id == node_id)
        .map(|port| port.id.as_str())
        .collect::<Vec<_>>();
    node_port_ids.sort_unstable();
    let port_offset = node_port_ids.iter().position(|&id| id == port_id)?;
    let world_position = scene.node_position(node_index)?;
    let radius = projection.node_radius_logical();
    let angle = -std::f64::consts::FRAC_PI_2
        + std::f64::consts::TAU * port_offset as f64 / node_port_ids.len() as f64;
    let boundary_radius =
        node_shape_radius_at_angle(scene.node_outline_tier(node_index), angle, radius);
    let zoom = projection.camera().zoom;
    let port_world = WorldPoint::new(
        world_position.x + angle.cos() * boundary_radius / zoom,
        world_position.y + angle.sin() * boundary_radius / zoom,
    );
    Some(transform.world_to_logical(port_world))
}

fn draw_port_marker(
    frame: &mut canvas::Frame<iced::Renderer>,
    center: topo_render::LogicalPoint,
    color: Color,
) {
    if !center.x.is_finite()
        || !center.y.is_finite()
        || center.x < -20.0
        || center.y < -20.0
        || center.x > f64::from(frame.width()) + 20.0
        || center.y > f64::from(frame.height()) + 20.0
    {
        return;
    }
    let path = canvas::Path::circle(Point::new(center.x as f32, center.y as f32), 5.2);
    frame.fill(&path, Color::from_rgba8(255, 255, 255, 235.0 / 255.0));
    frame.stroke(
        &path,
        canvas::Stroke::default().with_color(color).with_width(2.0),
    );
}

fn draw_link_polyline(
    frame: &mut canvas::Frame<iced::Renderer>,
    geometry: &LinkGeometry,
    transform: ViewTransform,
    color: Color,
    width: f32,
) {
    let segments = clipped_logical_segments(
        &geometry.points,
        transform,
        frame.width(),
        frame.height(),
        false,
    );
    let Some(path) = segments_path(&segments) else {
        return;
    };
    frame.stroke(
        &path,
        canvas::Stroke::default()
            .with_color(color)
            .with_width(width)
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round),
    );
}

fn draw_overlay_link_polyline(
    frame: &mut canvas::Frame<iced::Renderer>,
    geometry: &LinkGeometry,
    moving_runs: Option<&[Vec<Point>]>,
    transform: ViewTransform,
    color: Color,
    width: f32,
) {
    if let Some(runs) = moving_runs {
        draw_logical_runs_polyline(frame, runs, color, width);
    } else {
        draw_link_polyline(frame, geometry, transform, color, width);
    }
}

fn draw_logical_runs_polyline(
    frame: &mut canvas::Frame<iced::Renderer>,
    runs: &[Vec<Point>],
    color: Color,
    width: f32,
) {
    let Some(path) = logical_runs_path(runs) else {
        return;
    };
    frame.stroke(
        &path,
        canvas::Stroke::default()
            .with_color(color)
            .with_width(width)
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round),
    );
}

fn draw_drag_nodes(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    drag: &DragOverlay,
) {
    let style = NodeRenderStyle::from_zoom(transform.camera.zoom);
    let ring_radius = style.radius + OutlineStyle::Selected.offset();
    let ring_width = OutlineStyle::Selected.width();
    for &node_index in &drag.moving_nodes {
        let Some(node) = scene.snapshot().nodes.get(node_index as usize) else {
            continue;
        };
        if !projection.node_filter_visible(node_index) {
            continue;
        }
        let Some(position) = scene.node_position(node_index) else {
            continue;
        };
        let world = WorldPoint::new(
            position.x + drag.delta_world.x,
            position.y + drag.delta_world.y,
        );
        let logical = transform.world_to_logical(world);
        if !point_in_frame(
            logical,
            f64::from(ring_radius + ring_width * 0.5),
            frame.width(),
            frame.height(),
        ) {
            continue;
        }
        let center = Point::new(logical.x as f32, logical.y as f32);
        draw_device_node(frame, scene, node_index, node, center, false, style);

        let ring = node_shape_path(scene.node_outline_tier(node_index), center, ring_radius);
        frame.stroke(
            &ring,
            canvas::Stroke::default()
                .with_color(SELECTED)
                .with_width(ring_width)
                .with_line_join(canvas::LineJoin::Round),
        );
        if drag.group_id.is_none() && drag.moving_nodes.len() == 1 {
            let width = label_text_width(&node.name, 12.0).max(34.0);
            let label_offset = style.radius + 8.0;
            let x = if center.x + label_offset + width <= frame.width() {
                center.x + label_offset
            } else {
                (center.x - label_offset - width).max(4.0)
            };
            let y = (center.y - 10.0).clamp(4.0, (frame.height() - 22.0).max(4.0));
            let background = canvas::Path::rounded_rectangle(
                Point::new(x, y),
                Size::new(width, 20.0),
                4.0.into(),
            );
            frame.fill(&background, Color::from_rgba8(255, 255, 255, 242.0 / 255.0));
            frame.stroke(
                &background,
                canvas::Stroke::default()
                    .with_color(Color::from_rgba8(19, 93, 193, 70.0 / 255.0))
                    .with_width(1.0),
            );
            let mut label = text(&node.name, 12.0, INK);
            label.position = Point::new(x + LABEL_HORIZONTAL_PADDING, y + 1.5);
            frame.fill_text(label);
        }
    }
}

fn label_text_width(value: &str, font_size: f32) -> f32 {
    value
        .chars()
        .map(|character| {
            if character.is_ascii() {
                font_size * LABEL_ASCII_WIDTH_FACTOR
            } else {
                font_size
            }
        })
        .sum::<f32>()
        + LABEL_HORIZONTAL_PADDING * 2.0
}

fn node_shape_path(tier: Tier, center: Point, radius: f32) -> canvas::Path {
    canvas::Path::new(|builder| {
        let points = node_shape_unit_points(tier);
        if let Some(&unit) = points.first() {
            builder.move_to(node_shape_point(unit, center, radius));
            for &unit in &points[1..] {
                builder.line_to(node_shape_point(unit, center, radius));
            }
            builder.close();
        }
    })
}

fn node_shape_point(unit: (f64, f64), center: Point, radius: f32) -> Point {
    Point::new(
        (f64::from(center.x) + unit.0 * f64::from(radius)) as f32,
        (f64::from(center.y) + unit.1 * f64::from(radius)) as f32,
    )
}

fn node_shape_radius_at_angle(tier: Tier, angle_radians: f64, radius: f64) -> f64 {
    let direction_x = angle_radians.cos();
    let direction_y = angle_radians.sin();
    let points = node_shape_unit_points(tier);
    let mut best = radius;
    let mut found = false;
    for index in 0..points.len() {
        let (start_x, start_y) = points[index];
        let (end_x, end_y) = points[(index + 1) % points.len()];
        let edge_x = end_x - start_x;
        let edge_y = end_y - start_y;
        let denominator = direction_x * edge_y - direction_y * edge_x;
        if denominator.abs() < 1.0e-12 {
            continue;
        }
        let ray_distance = (start_x * edge_y - start_y * edge_x) / denominator;
        let edge_fraction = (start_x * direction_y - start_y * direction_x) / denominator;
        if ray_distance >= 0.0 && (-1.0e-9..=1.0 + 1.0e-9).contains(&edge_fraction) {
            let candidate = ray_distance * radius;
            if !found || candidate < best {
                best = candidate;
                found = true;
            }
        }
    }
    best
}

fn polygon_path(points: &[Point]) -> canvas::Path {
    canvas::Path::new(|builder| {
        if let Some(first) = points.first() {
            builder.move_to(*first);
            for &point in &points[1..] {
                builder.line_to(point);
            }
            builder.close();
        }
    })
}

fn status_rgb(status: Status) -> (u8, u8, u8) {
    match status {
        Status::Up => (25, 113, 79),
        Status::Down => (179, 36, 50),
        Status::Degraded => (148, 84, 0),
        Status::Unknown => (82, 98, 117),
    }
}

fn status_color(status: Status) -> Color {
    let (red, green, blue) = status_rgb(status);
    Color::from_rgb8(red, green, blue)
}

fn status_tint(status: Status) -> Color {
    let (red, green, blue) = status_rgb(status);
    let mix = |channel: u8| ((u16::from(channel) * 18 + 255 * 82) / 100) as u8;
    Color::from_rgb8(mix(red), mix(green), mix(blue))
}

fn text(content: &str, size: f32, color: Color) -> canvas::Text {
    let mut value: canvas::Text = content.to_owned().into();
    value.size = size.into();
    value.color = color;
    value.font = ui_font();
    value.shaping = iced::widget::text::Shaping::Advanced;
    value
}

fn ui_font() -> iced::Font {
    #[cfg(target_os = "macos")]
    {
        iced::Font::with_name("PingFang SC")
    }
    #[cfg(not(target_os = "macos"))]
    {
        iced::Font::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{IncidentDirection, ViewMode};
    use serde_json::json;
    use std::path::PathBuf;
    use topo_core::{LayerMask, Limits};
    use topo_render::{Camera, ProjectionConfig, Viewport};

    fn scene_from_json(value: serde_json::Value, positions: &[WorldPoint]) -> Scene {
        let bytes = serde_json::to_vec(&value).expect("test graph serializes");
        let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false)
            .expect("graph validates");
        Scene::from_validated(&package, positions, &|| false).expect("scene builds")
    }

    fn projection_for(scene: &Scene, zoom: f64, config: ProjectionConfig) -> Projection {
        Projection::new(
            scene,
            Camera::new(WorldPoint::new(0.0, 0.0), zoom).expect("camera builds"),
            Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
            config,
            &|| false,
        )
        .expect("projection builds")
    }

    fn two_node_link_scene(
        positions: [WorldPoint; 2],
        node_layers: &[&str],
        links: Vec<serde_json::Value>,
    ) -> Scene {
        scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "link-source-marker",
                "name": "Link source marker",
                "nodes": [
                    {"id": "n0", "name": "N0", "tier": "core", "status": "up", "layers": node_layers},
                    {"id": "n1", "name": "N1", "tier": "core", "status": "up", "layers": node_layers}
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"}
                ],
                "links": links
            }),
            &positions,
        )
    }

    fn assert_link_marker_avoids_visible_links(
        scene: &Scene,
        projection: &Projection,
        transform: ViewTransform,
        incident: &IncidentAnalysis,
        drag: Option<&DragOverlay>,
        marker: IncidentSourceMarker,
        neighbor_ids: &[&str],
    ) {
        let source = incident_focus::visible_source_link_geometry(
            scene, projection, transform, incident, drag, 800.0, 600.0,
        )
        .expect("source link geometry remains visible");
        for segment in &source.segments {
            assert!(
                !datacom_labels::segment_intersects_rect(
                    *segment,
                    marker.layout.badge_rect(),
                    SOURCE_MARKER_SOURCE_LINK_PADDING,
                ),
                "source marker badge crosses its own link: {marker:?}"
            );
            if let Some(pointer) = marker.layout.pointer_far_rect(
                Point::new(source.midpoint.x as f32, source.midpoint.y as f32),
                SOURCE_MARKER_POINTER_TARGET_RADIUS,
            ) {
                assert!(
                    !datacom_labels::segment_intersects_rect(*segment, pointer, 0.0),
                    "source marker pointer crosses its own link: {marker:?}"
                );
            }
        }
        for id in neighbor_ids {
            let link_index = scene
                .link_index(id)
                .unwrap_or_else(|| panic!("neighbor link {id} exists"));
            let segments = incident_focus::visible_link_segments(
                scene, projection, transform, link_index, drag, 800.0, 600.0,
            );
            assert!(
                !segments.is_empty(),
                "neighbor link {id} must be visible for the clearance assertion"
            );
            for segment in segments {
                assert!(
                    !datacom_labels::segment_intersects_rect(
                        segment,
                        marker.layout.badge_rect(),
                        SOURCE_MARKER_NEIGHBOR_CLEARANCE,
                    ),
                    "source marker badge crosses neighbor {id}: {marker:?}"
                );
                assert!(
                    !datacom_labels::segment_intersects_rect(
                        segment,
                        marker.layout.pointer_rect(),
                        SOURCE_MARKER_NEIGHBOR_CLEARANCE,
                    ),
                    "source marker pointer crosses neighbor {id}: {marker:?}"
                );
            }
        }
    }

    fn single_node_scene() -> Scene {
        scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-label-fixture",
                "name": "Canvas label fixture",
                "nodes": [{
                    "id": "n0",
                    "name": "N0",
                    "tier": "core",
                    "status": "up",
                    "layers": ["physical"]
                }],
                "ports": [],
                "links": []
            }),
            &[WorldPoint::new(0.0, 0.0)],
        )
    }

    fn datacom_router_scene() -> Scene {
        scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-datacom-outline",
                "name": "Canvas datacom outline",
                "nodes": [{
                    "id": "n0",
                    "name": "Router",
                    "tier": "unknown",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {"device_type": "router"}
                    }
                }],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n0", "name": "P1", "status": "up"},
                    {"id": "p2", "node_id": "n0", "name": "P2", "status": "up"}
                ],
                "links": []
            }),
            &[WorldPoint::new(0.0, 0.0)],
        )
    }

    fn test_group(id: &str, name: &str, bounds: WorldRect, title_world: WorldPoint) -> GroupBox {
        GroupBox {
            id: id.to_owned(),
            name: name.to_owned(),
            depth: 0,
            member_ids: vec!["n0".to_owned()],
            bounds_world: bounds,
            title_world,
            title_width_logical: 48.0,
        }
    }

    fn live_primitives(geometry: &iced_tiny_skia::Geometry) -> &[iced_tiny_skia::Primitive] {
        match geometry {
            iced_tiny_skia::Geometry::Live { primitives, .. } => primitives,
            iced_tiny_skia::Geometry::Cache(_) => panic!("geometry should be live"),
        }
    }

    fn stroke_width(primitive: &iced_tiny_skia::Primitive) -> Option<f32> {
        match primitive {
            iced_tiny_skia::Primitive::Stroke { stroke, .. } => Some(stroke.width),
            iced_tiny_skia::Primitive::Fill { .. } => None,
        }
    }

    fn aggregate_scene() -> Scene {
        scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-aggregate",
                "name": "Canvas aggregate fixture",
                "nodes": [
                    {
                        "id": "n0",
                        "name": "N0",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "n1",
                        "name": "N1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "n2",
                        "name": "N2",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    }
                ],
                "ports": [],
                "links": []
            }),
            &[
                WorldPoint::new(10.0, 10.0),
                WorldPoint::new(20.0, 20.0),
                WorldPoint::new(2_000.0, 2_000.0),
            ],
        )
    }

    fn multi_plane_link_scene() -> Scene {
        scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-link-planes",
                "name": "Canvas link plane fixture",
                "nodes": [
                    {
                        "id": "n0",
                        "name": "N0",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical", "l2", "l3"]
                    },
                    {
                        "id": "n1",
                        "name": "N1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical", "l2", "l3"]
                    },
                    {
                        "id": "n2",
                        "name": "N2",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical", "l2", "l3"]
                    },
                    {
                        "id": "n3",
                        "name": "N3",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical", "l2", "l3"]
                    }
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"},
                    {"id": "p2", "node_id": "n2", "name": "P2", "status": "up"},
                    {"id": "p3", "node_id": "n3", "name": "P3", "status": "up"}
                ],
                "links": [
                    {
                        "id": "underlay",
                        "name": "Underlay",
                        "layer": "physical",
                        "source_port": "p0",
                        "target_port": "p1",
                        "direction": "forward",
                        "status": "up",
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "kind": "heartbeat",
                                "plane": "underlay"
                            }
                        }
                    },
                    {
                        "id": "overlay",
                        "name": "Overlay",
                        "layer": "physical",
                        "source_port": "p1",
                        "target_port": "p2",
                        "direction": "forward",
                        "status": "up",
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "kind": "peer_link",
                                "plane": "overlay"
                            }
                        }
                    },
                    {
                        "id": "control",
                        "name": "Control",
                        "layer": "physical",
                        "source_port": "p2",
                        "target_port": "p3",
                        "direction": "forward",
                        "status": "up",
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "kind": "keepalive",
                                "plane": "control"
                            }
                        }
                    }
                ]
            }),
            &[
                WorldPoint::new(10.0, 10.0),
                WorldPoint::new(20.0, 10.0),
                WorldPoint::new(30.0, 10.0),
                WorldPoint::new(40.0, 10.0),
            ],
        )
    }

    fn incident_for_affected_links(
        scene: &Scene,
        source: IncidentSource,
        affected_links: Vec<LinkIndex>,
    ) -> IncidentAnalysis {
        let mut link_distances = vec![None; scene.snapshot().links.len()];
        for &link_index in &affected_links {
            link_distances[link_index as usize] = Some(1);
        }
        IncidentAnalysis {
            source,
            source_control_only: false,
            radius: 2,
            direction: IncidentDirection::Both,
            layers: LayerMask::from_bits(0b111),
            source_nodes: Vec::new(),
            node_distances: vec![None; scene.snapshot().nodes.len()],
            node_predecessors: vec![None; scene.snapshot().nodes.len()],
            link_distances,
            affected_nodes: Vec::new(),
            affected_links,
            neighborhood_links: Vec::new(),
            support_links: Vec::new(),
            support_depths: Vec::new(),
            support_predecessors: Vec::new(),
            support_only_nodes: Vec::new(),
            support_only_groups: Vec::new(),
            affected_groups: Vec::new(),
            affected_business_links: Vec::new(),
            boundary_nodes: Vec::new(),
            upstream_dependencies: Vec::new(),
            downstream_dependencies: Vec::new(),
            bypass_candidates: Vec::new(),
        }
    }

    #[test]
    fn canvas_clips_huge_crossing_segment_to_visible_span() {
        let clipped = clip_segment_to_frame((-1e18, 0.0), (1e18, 0.0), 904.0, 820.0)
            .expect("segment crosses the viewport");

        assert!(clipped.iter().all(|&(x, y)| x.is_finite() && y.is_finite()));
        assert!(clipped[0].0 >= -CLIP_MARGIN_PX);
        assert!(clipped[1].0 <= 904.0 + CLIP_MARGIN_PX);
        assert!(clipped[1].0 - clipped[0].0 > 800.0);
        assert!(clipped[1].0 > clipped[0].0);
    }

    #[test]
    fn canvas_clips_diagonal_segment_without_reversing_direction() {
        let clipped = clip_segment_to_frame((-1e18, -1e18), (1e18, 1e18), 904.0, 820.0)
            .expect("diagonal segment crosses the viewport");

        assert!(clipped.iter().all(|&(x, y)| x.is_finite() && y.is_finite()));
        assert!(clipped[1].0 > clipped[0].0);
        assert!(clipped[1].1 > clipped[0].1);
    }

    #[test]
    fn canvas_preserves_inside_endpoint_for_huge_segment() {
        let clipped = clip_segment_to_frame((-1e18, 300.0), (500.0, 300.0), 904.0, 820.0)
            .expect("segment enters the viewport");

        assert!(clipped[0].0 < -15.0);
        assert_eq!(clipped[1], (500.0, 300.0));
        assert!(clipped[1].0 - clipped[0].0 > 500.0);
    }

    #[test]
    fn canvas_culls_non_crossing_huge_segment() {
        assert!(clip_segment_to_frame((-2e18, 0.0), (-1e18, 0.0), 904.0, 820.0).is_none());
    }

    #[test]
    fn canvas_node_radius_matches_shared_zoom_contract() {
        for (zoom, expected_radius, expected_detail) in [
            (0.2, 4.5_f64, DetailLevel::Overview),
            (0.5, 8.0, DetailLevel::Reduced),
            (0.97, 15.52, DetailLevel::Detailed),
            (1.5, 24.0, DetailLevel::Inspection),
        ] {
            let style = NodeRenderStyle::from_zoom(zoom);
            let shared_radius = node_radius_logical_for_zoom(zoom) as f32;

            assert!((f64::from(style.radius) - expected_radius).abs() < 1.0e-5);
            assert_eq!(style.radius, shared_radius);
            assert_eq!(style.detail, expected_detail);
        }
    }

    #[test]
    fn canvas_single_row_labels_choose_vertical_candidates_outside_shallow_groups() {
        let group = ScreenRect {
            min_x: 100.0,
            min_y: 200.0,
            max_x: 420.0,
            max_y: 216.0,
        };
        let anchor = Point::new(360.0, 208.0);
        let clearance = 12.0;
        let bounds =
            label_bounds_for_anchor(anchor, &[group], 800.0, 600.0, clearance + LABEL_HEIGHT);

        assert!(bounds.shallow);
        assert_eq!(
            bounds.regular,
            ScreenRect {
                min_x: 107.0,
                min_y: 207.0,
                max_x: 413.0,
                max_y: 209.0,
            }
        );
        assert_eq!(
            bounds.relaxed,
            ScreenRect {
                min_x: 107.0,
                min_y: 176.0,
                max_x: 413.0,
                max_y: 240.0,
            }
        );

        let below = pick_vertical_label(
            anchor,
            56.0,
            LABEL_HEIGHT,
            clearance,
            bounds,
            &[],
            &[],
            None,
        )
        .expect("the shallow group allows a vertical label");
        assert_eq!(below.min_y, f64::from(anchor.y) + clearance);
        assert!(below.max_y > group.max_y);
        assert!(below.min_x >= bounds.regular.min_x);
        assert!(below.max_x <= bounds.regular.max_x);

        let below_title = GroupTitlePlacement {
            group_index: 0,
            rect: below,
            selected: false,
        };
        let above = pick_vertical_label(
            anchor,
            56.0,
            LABEL_HEIGHT,
            clearance,
            bounds,
            &[],
            &[below_title],
            None,
        )
        .expect("a group title should move the label to the opposite side");
        assert_eq!(above.min_y, f64::from(anchor.y) - clearance - LABEL_HEIGHT);

        assert!(pick_vertical_label(
            anchor,
            56.0,
            LABEL_HEIGHT,
            clearance,
            bounds,
            &[above],
            &[below_title],
            None,
        )
        .is_none());

        let edge_bounds =
            label_bounds_for_anchor(anchor, &[group], 800.0, 230.0, clearance + LABEL_HEIGHT);
        assert_eq!(edge_bounds.relaxed.max_y, 226.0);
        let above_title = GroupTitlePlacement {
            group_index: 0,
            rect: above,
            selected: false,
        };
        assert!(pick_vertical_label(
            anchor,
            56.0,
            LABEL_HEIGHT,
            clearance,
            edge_bounds,
            &[],
            &[above_title],
            None,
        )
        .is_none());
    }

    #[test]
    fn canvas_multirow_group_keeps_vertical_labels_inside() {
        let group = ScreenRect {
            min_x: 100.0,
            min_y: 140.0,
            max_x: 420.0,
            max_y: 320.0,
        };
        let anchor = Point::new(360.0, 160.0);
        let clearance = 12.0;
        let bounds =
            label_bounds_for_anchor(anchor, &[group], 800.0, 600.0, clearance + LABEL_HEIGHT);

        assert!(!bounds.shallow);
        assert_eq!(bounds.relaxed, bounds.regular);
        let label = pick_vertical_label(
            anchor,
            56.0,
            LABEL_HEIGHT,
            clearance,
            bounds,
            &[],
            &[],
            None,
        )
        .expect("the multirow group has space below its top row");
        assert!(label.min_y >= bounds.regular.min_y);
        assert!(label.max_y <= bounds.regular.max_y);
    }

    #[test]
    fn canvas_group_titles_start_at_quarter_zoom_and_hit_matches_draw() {
        let scene = single_node_scene();
        let group = test_group(
            "group",
            "Group",
            WorldRect::new(-30.0, -30.0, 30.0, 30.0),
            WorldPoint::new(-30.0, -30.0),
        );
        let below = projection_for(&scene, 0.2499, ProjectionConfig::default());
        let below_placements = group_title_placements(
            &scene,
            &below,
            std::slice::from_ref(&group),
            ViewTransform::from_projection(&below),
            1.0,
            &Selection::None,
            None,
            800.0,
            600.0,
        );
        assert!(below_placements.is_empty());
        assert_eq!(
            hit_group_title(
                std::slice::from_ref(&group),
                &scene,
                &below,
                &Selection::None,
                group.title_rect_logical(&below).center(),
            ),
            None
        );

        let at_quarter = projection_for(&scene, 0.25, ProjectionConfig::default());
        let placements = group_title_placements(
            &scene,
            &at_quarter,
            std::slice::from_ref(&group),
            ViewTransform::from_projection(&at_quarter),
            1.0,
            &Selection::None,
            None,
            800.0,
            600.0,
        );
        assert_eq!(placements.len(), 1);
        let center = placements[0].rect;
        let pointer = topo_render::LogicalPoint::new(
            (center.min_x + center.max_x) * 0.5,
            (center.min_y + center.max_y) * 0.5,
        );
        assert_eq!(
            hit_group_title(
                std::slice::from_ref(&group),
                &scene,
                &at_quarter,
                &Selection::None,
                pointer,
            ),
            Some(0)
        );
    }

    #[test]
    fn canvas_dense_group_titles_do_not_overlap_or_hit_hidden_titles() {
        let scene = single_node_scene();
        let groups = [-260.0, -170.0, -150.0]
            .into_iter()
            .enumerate()
            .map(|(index, title_x)| {
                test_group(
                    &format!("group-{index}"),
                    &format!("Group {index}"),
                    WorldRect::new(-30.0, -30.0, 30.0, 30.0),
                    WorldPoint::new(title_x, -200.0),
                )
            })
            .collect::<Vec<_>>();
        let projection = projection_for(&scene, 1.0, ProjectionConfig::default());
        let placements = group_title_placements(
            &scene,
            &projection,
            &groups,
            ViewTransform::from_projection(&projection),
            1.0,
            &Selection::None,
            None,
            800.0,
            600.0,
        );

        assert_eq!(placements.len(), 2);
        assert!(placements.iter().enumerate().all(|(left_index, left)| {
            placements.iter().enumerate().all(|(right_index, right)| {
                left_index == right_index || !left.rect.intersects_padded(right.rect, 0.0)
            })
        }));
        let hidden = groups[2].title_rect_logical(&projection);
        let hidden_only_point =
            topo_render::LogicalPoint::new(hidden.max_x() - 1.0, hidden.center().y);
        assert_eq!(
            hit_group_title(
                &groups,
                &scene,
                &projection,
                &Selection::None,
                hidden_only_point,
            ),
            None
        );
        let visible_point = topo_render::LogicalPoint::new(
            (placements[1].rect.min_x + placements[1].rect.max_x) * 0.5,
            (placements[1].rect.min_y + placements[1].rect.max_y) * 0.5,
        );
        assert_eq!(
            hit_group_title(
                &groups,
                &scene,
                &projection,
                &Selection::None,
                visible_point,
            ),
            Some(1)
        );
    }

    #[test]
    fn canvas_overview_hides_unselected_groups_and_keeps_selected_visible() {
        let empty_scene = single_node_scene();
        let mut empty_group = test_group(
            "empty",
            "Empty",
            WorldRect::new(-30.0, -30.0, 30.0, 30.0),
            WorldPoint::new(-30.0, -30.0),
        );
        empty_group.member_ids.clear();
        let overview = projection_for(&empty_scene, 0.2, ProjectionConfig::default());
        let overview_transform = ViewTransform::from_projection(&overview);

        assert!(!group_outline_visible(
            &empty_scene,
            &overview,
            &empty_group,
            overview_transform,
            false,
        ));
        assert!(group_outline_visible(
            &empty_scene,
            &overview,
            &empty_group,
            overview_transform,
            true,
        ));

        let reduced = projection_for(&empty_scene, 0.5, ProjectionConfig::default());
        assert!(group_outline_visible(
            &empty_scene,
            &reduced,
            &empty_group,
            ViewTransform::from_projection(&reduced),
            false,
        ));

        let visible_group_scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-visible-group",
                "name": "Canvas visible group",
                "nodes": [{
                    "id": "n0",
                    "name": "N0",
                    "tier": "core",
                    "status": "up",
                    "layers": ["physical"]
                }],
                "ports": [],
                "links": []
            }),
            &[WorldPoint::new(0.0, 0.0)],
        );
        let visible_group = test_group(
            "visible",
            "Visible",
            WorldRect::new(-30.0, -30.0, 30.0, 30.0),
            WorldPoint::new(-30.0, -30.0),
        );
        let overview = projection_for(&visible_group_scene, 0.2, ProjectionConfig::default());
        assert!(!group_outline_visible(
            &visible_group_scene,
            &overview,
            &visible_group,
            ViewTransform::from_projection(&overview),
            false,
        ));
        assert!(group_outline_visible(
            &visible_group_scene,
            &overview,
            &visible_group,
            ViewTransform::from_projection(&overview),
            true,
        ));

        let offscreen_scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-offscreen-group",
                "name": "Canvas offscreen group",
                "nodes": [{
                    "id": "n0",
                    "name": "N0",
                    "tier": "core",
                    "status": "up",
                    "layers": ["physical"]
                }],
                "ports": [],
                "links": []
            }),
            &[WorldPoint::new(5_000.0, 5_000.0)],
        );
        let offscreen_group = test_group(
            "offscreen",
            "Offscreen",
            WorldRect::new(4_970.0, 4_970.0, 5_030.0, 5_030.0),
            WorldPoint::new(4_970.0, 4_970.0),
        );
        let offscreen_projection =
            projection_for(&offscreen_scene, 0.2, ProjectionConfig::default());
        assert!(!group_outline_visible(
            &offscreen_scene,
            &offscreen_projection,
            &offscreen_group,
            ViewTransform::from_projection(&offscreen_projection),
            false,
        ));
    }

    #[test]
    fn canvas_drag_excluded_group_members_keep_outline_and_title_visible() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-drag-excluded-group",
                "name": "Canvas drag excluded group",
                "nodes": [
                    {
                        "id": "n0",
                        "name": "N0",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "n1",
                        "name": "N1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    }
                ],
                "ports": [],
                "links": []
            }),
            &[
                WorldPoint::new(5_000.0, 5_000.0),
                WorldPoint::new(5_020.0, 5_000.0),
            ],
        );
        let mut group = test_group(
            "group",
            "Moved group",
            WorldRect::new(4_970.0, 4_970.0, 5_030.0, 5_030.0),
            WorldPoint::new(4_970.0, 4_970.0),
        );
        group.member_ids.push("n1".to_owned());
        assert_eq!(group.member_ids.len(), 2);
        let drag = DragOverlay {
            group_id: Some(group.id.clone()),
            moving_nodes: vec![0, 1],
            moving_links: Vec::new(),
            delta_world: WorldPoint::new(-5_000.0, -5_000.0),
        };
        let excluded_config = ProjectionConfig {
            drag_excluded_nodes: vec!["n0".to_owned(), "n1".to_owned()],
            ..ProjectionConfig::default()
        };
        let overview = projection_for(&scene, 0.2, excluded_config.clone());
        assert!(!overview.node_draw_visible(0));
        assert!(!overview.node_draw_visible(1));
        assert!(node_group_visible(&overview, 0));
        assert!(node_group_visible(&overview, 1));
        assert!(!group_outline_visible(
            &scene,
            &overview,
            &group,
            ViewTransform::from_projection(&overview),
            false,
        ));
        assert!(group_outline_visible(
            &scene,
            &overview,
            &group,
            ViewTransform::from_projection(&overview),
            true,
        ));

        let zoomed = projection_for(&scene, 0.5, excluded_config);
        let title_placements = group_title_placements(
            &scene,
            &zoomed,
            std::slice::from_ref(&group),
            ViewTransform::from_projection(&zoomed),
            1.0,
            &Selection::None,
            Some(&drag),
            800.0,
            600.0,
        );
        assert_eq!(title_placements.len(), 1);
        assert!(title_placements[0].rect.max_x >= 0.0);
        assert!(title_placements[0].rect.max_y >= 0.0);
        assert!(title_placements[0].rect.min_x <= 800.0);
        assert!(title_placements[0].rect.min_y <= 600.0);
    }

    #[test]
    fn canvas_benchmark_g00001_title_is_pickable() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-g00001-fixture",
                "name": "Canvas g00001 fixture",
                "groups": [
                    {"id": "g00001", "name": "Primary"},
                    {"id": "g00002", "name": "Secondary"}
                ],
                "nodes": [{
                    "id": "n00001",
                    "name": "N1",
                    "tier": "core",
                    "status": "up",
                    "layers": ["physical"],
                    "group_id": "g00001"
                }, {
                    "id": "n00002",
                    "name": "N2",
                    "tier": "core",
                    "status": "up",
                    "layers": ["physical"],
                    "group_id": "g00002"
                }],
                "ports": [],
                "links": []
            }),
            &[
                WorldPoint::new(-120.0, -100.0),
                WorldPoint::new(120.0, 100.0),
            ],
        );
        let groups =
            crate::pipeline::compute_group_boxes(scene.snapshot(), scene.positions(), false);
        let projection = projection_for(&scene, 1.0, ProjectionConfig::default());
        let pointer = groups[0].title_rect_logical(&projection).center();
        let hit = hit_group_title(&groups, &scene, &projection, &Selection::None, pointer)
            .expect("g00001 title should be pickable in the benchmark view");

        assert_eq!(groups[hit].id, "g00001");
    }

    #[test]
    fn canvas_aggregate_radius_and_count_text_fit() {
        for count in [1_usize, 2, 4, 10, 100, 1_000, 10_000] {
            let radius = aggregate_radius_logical(count) as f32;
            let label = count.to_string();
            let font_size =
                aggregate_count_font_size(&label, radius).expect("count text should fit");
            let text_width = label.chars().count() as f32 * font_size * 0.62;

            assert!(text_width <= radius * 1.45 + 1.0e-4);
            assert!(font_size <= radius * 0.90 + 1.0e-4);
            assert!(font_size >= 5.0);
        }
        assert_eq!(aggregate_radius_logical(0), 6.0);
        assert_eq!(aggregate_radius_logical(10_000), 18.0);
        assert!(aggregate_count_font_size("1000000000", 18.0).is_none());
    }

    #[test]
    fn incident_colors_use_the_four_and_five_hop_tiers() {
        assert_eq!(incident_color(0), INCIDENT_RED);
        assert_eq!(incident_color(4), INCIDENT_AMBER);
        assert_eq!(incident_color(5), INCIDENT_PURPLE);
    }

    #[test]
    fn canvas_node_shapes_use_shared_outline_vertices() {
        let center = Point::new(37.5, -12.25);
        let radius = 15.52_f32;
        for (tier, vertex_count) in [
            (Tier::Core, 6),
            (Tier::Aggregation, 12),
            (Tier::Access, 24),
            (Tier::Unknown, 4),
        ] {
            let vertices = node_shape_unit_points(tier)
                .iter()
                .map(|&unit| node_shape_point(unit, center, radius))
                .collect::<Vec<_>>();

            assert_eq!(vertices.len(), vertex_count);
            for (&unit, vertex) in node_shape_unit_points(tier).iter().zip(&vertices) {
                assert_eq!(
                    *vertex,
                    Point::new(
                        (f64::from(center.x) + unit.0 * f64::from(radius)) as f32,
                        (f64::from(center.y) + unit.1 * f64::from(radius)) as f32,
                    )
                );
            }
        }
    }

    #[test]
    fn canvas_rings_and_ports_use_inherited_outline_without_mutating_snapshot_tier() {
        let scene = datacom_router_scene();
        assert_eq!(scene.snapshot().nodes[0].tier, Tier::Unknown);
        assert_eq!(scene.node_outline_tier(0), Tier::Core);
        let projection = projection_for(&scene, 1.0, ProjectionConfig::default());
        let transform = ViewTransform::from_projection(&projection);
        let center = transform.world_to_logical(scene.node_position(0).expect("node position"));
        let center = Point::new(center.x as f32, center.y as f32);
        let style = NodeRenderStyle::from_zoom(projection.camera().zoom);
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());

        for (outline, color) in [
            (OutlineStyle::Selected, SELECTED),
            (OutlineStyle::Hovered, HOVERED),
        ] {
            let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
            draw_node_ring(
                &mut frame,
                &scene,
                &projection,
                0,
                transform,
                color,
                outline,
            );
            let geometry = frame.into_geometry();
            let primitives = live_primitives(&geometry);
            assert_eq!(primitives.len(), 1);
            let bounds = primitives[0].visible_bounds();
            let radius = f64::from(style.radius + outline.offset());
            let expected_x = node_shape_unit_points(Tier::Core)
                .iter()
                .map(|unit| f64::from(center.x) + unit.0 * radius)
                .fold(f64::INFINITY, f64::min);
            let expected_y = node_shape_unit_points(Tier::Core)
                .iter()
                .map(|unit| f64::from(center.y) + unit.1 * radius)
                .fold(f64::INFINITY, f64::min);
            let expected_width = node_shape_unit_points(Tier::Core)
                .iter()
                .map(|unit| f64::from(center.x) + unit.0 * radius)
                .fold(f64::NEG_INFINITY, f64::max)
                - expected_x;
            assert!((f64::from(bounds.x) - expected_x).abs() < 1.0e-3);
            assert!((f64::from(bounds.y) - expected_y).abs() < 1.0e-3);
            assert!((f64::from(bounds.width) - expected_width).abs() < 1.0e-3);
        }

        let inspection = projection_for(&scene, 1.5, ProjectionConfig::default());
        let transform = ViewTransform::from_projection(&inspection);
        let center = transform.world_to_logical(scene.node_position(0).expect("node position"));
        let radius = inspection.node_radius_logical();
        let angle = -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU / 3.0;
        let inherited_radius =
            node_shape_radius_at_angle(scene.node_outline_tier(0), angle, radius);
        let legacy_radius =
            node_shape_radius_at_angle(scene.snapshot().nodes[0].tier, angle, radius);
        assert!((inherited_radius - legacy_radius).abs() > 1.0e-3);
        let port = port_overlay_position(&scene, &inspection, transform, "p1", "n0")
            .expect("inspection resolves the port");
        assert!((port.x - (center.x + angle.cos() * inherited_radius)).abs() < 1.0e-6);
        assert!((port.y - (center.y + angle.sin() * inherited_radius)).abs() < 1.0e-6);
        assert_eq!(scene.snapshot().nodes[0].tier, Tier::Unknown);
    }

    #[test]
    fn canvas_support_only_incident_nodes_draw_purple_dashed_rings_without_hop_badges() {
        let scene = datacom_router_scene();
        let projection = projection_for(&scene, 1.0, ProjectionConfig::default());
        let transform = ViewTransform::from_projection(&projection);
        let layer_mask = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);
        let incident = IncidentAnalysis {
            source: IncidentSource::Node("n0".to_owned()),
            source_control_only: false,
            radius: 2,
            direction: IncidentDirection::Both,
            layers: layer_mask,
            source_nodes: Vec::new(),
            node_distances: vec![None],
            node_predecessors: vec![None],
            link_distances: Vec::new(),
            affected_nodes: Vec::new(),
            affected_links: Vec::new(),
            neighborhood_links: Vec::new(),
            support_links: Vec::new(),
            support_depths: Vec::new(),
            support_predecessors: Vec::new(),
            support_only_nodes: vec![0],
            support_only_groups: Vec::new(),
            affected_groups: Vec::new(),
            affected_business_links: Vec::new(),
            boundary_nodes: Vec::new(),
            upstream_dependencies: Vec::new(),
            downstream_dependencies: Vec::new(),
            bypass_candidates: Vec::new(),
        };
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_nodes(
            &mut frame,
            &scene,
            &projection,
            transform,
            &incident,
            false,
            None,
        );
        let geometry = frame.into_geometry();
        let primitives = live_primitives(&geometry);
        assert_eq!(
            primitives.len(),
            1,
            "support node must not draw a hop badge"
        );
        match &primitives[0] {
            iced_tiny_skia::Primitive::Stroke { stroke, .. } => {
                assert!((stroke.width - 2.2).abs() < 1.0e-6);
                assert!(stroke.dash.is_some(), "support ring must be dashed");
            }
            iced_tiny_skia::Primitive::Fill { .. } => panic!("support ring must be a stroke"),
        }
        let bounds = primitives[0].visible_bounds();
        let center = transform.world_to_logical(scene.node_position(0).expect("node position"));
        let ring_radius =
            projection.node_radius_logical() + f64::from(INCIDENT_SUPPORT_RING_OFFSET);
        let expected_x = node_shape_unit_points(Tier::Core)
            .iter()
            .map(|unit| center.x + unit.0 * ring_radius)
            .fold(f64::INFINITY, f64::min);
        let expected_width = node_shape_unit_points(Tier::Core)
            .iter()
            .map(|unit| center.x + unit.0 * ring_radius)
            .fold(f64::NEG_INFINITY, f64::max)
            - expected_x;
        assert!((f64::from(bounds.x) - expected_x).abs() < 1.0e-3);
        assert!((f64::from(bounds.width) - expected_width).abs() < 1.0e-3);

        let mut one_hop = incident.clone();
        one_hop.node_distances[0] = Some(1);
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_nodes(
            &mut frame,
            &scene,
            &projection,
            transform,
            &one_hop,
            false,
            None,
        );
        let geometry = frame.into_geometry();
        assert!(live_primitives(&geometry).is_empty());

        let mut eight_hop = incident.clone();
        eight_hop.source = IncidentSource::Link("source-link".to_owned());
        eight_hop.node_distances[0] = Some(8);
        eight_hop.affected_nodes = vec![0];
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_nodes(
            &mut frame,
            &scene,
            &projection,
            transform,
            &eight_hop,
            false,
            None,
        );
        let geometry = frame.into_geometry();
        assert!(
            !live_primitives(&geometry).is_empty(),
            "eighth-hop incident nodes must remain visible on the canvas"
        );

        let hidden = projection_for(
            &scene,
            1.0,
            ProjectionConfig {
                layers: LayerMask::from_bits(LayerMask::L2_BIT),
                ..ProjectionConfig::default()
            },
        );
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_nodes(
            &mut frame,
            &scene,
            &hidden,
            ViewTransform::from_projection(&hidden),
            &incident,
            false,
            None,
        );
        let geometry = frame.into_geometry();
        assert!(live_primitives(&geometry).is_empty());
    }

    #[test]
    fn canvas_incident_drag_moves_markers_groups_and_source_reservation_without_old_copies() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-incident-drag",
                "name": "Canvas incident drag fixture",
                "nodes": [
                    {
                        "id": "n0",
                        "name": "N0",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "n1",
                        "name": "N1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "n2",
                        "name": "N2",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical", "l2"]
                    },
                    {
                        "id": "n3",
                        "name": "N3",
                        "tier": "core",
                        "status": "up",
                        "layers": ["l2"]
                    }
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"},
                    {"id": "p2", "node_id": "n2", "name": "P2", "status": "up"},
                    {"id": "p3", "node_id": "n3", "name": "P3", "status": "up"}
                ],
                "links": [
                    {
                        "id": "l0",
                        "name": "L0",
                        "layer": "physical",
                        "source_port": "p0",
                        "target_port": "p1",
                        "direction": "forward",
                        "status": "up"
                    },
                    {
                        "id": "l1",
                        "name": "L1",
                        "layer": "physical",
                        "source_port": "p1",
                        "target_port": "p2",
                        "direction": "forward",
                        "status": "up"
                    },
                    {
                        "id": "l2",
                        "name": "L2",
                        "layer": "l2",
                        "source_port": "p2",
                        "target_port": "p3",
                        "direction": "forward",
                        "status": "up"
                    }
                ]
            }),
            &[
                WorldPoint::new(300.0, 100.0),
                WorldPoint::new(450.0, 130.0),
                WorldPoint::new(620.0, 130.0),
                WorldPoint::new(450.0, -20.0),
            ],
        );
        let physical = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);
        let projection = Projection::new(
            &scene,
            Camera::new(WorldPoint::new(300.0, 100.0), 1.0).expect("camera builds"),
            Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
            ProjectionConfig {
                layers: physical,
                drag_excluded_nodes: vec!["n0".to_owned(), "n1".to_owned(), "n2".to_owned()],
                ..ProjectionConfig::default()
            },
            &|| false,
        )
        .expect("projection builds");
        let transform = ViewTransform::from_projection(&projection);
        let drag = DragOverlay {
            group_id: Some("incident-group".to_owned()),
            moving_nodes: vec![0, 1, 2],
            moving_links: vec![0, 1],
            delta_world: WorldPoint::new(30.0, 20.0),
        };
        let incident = IncidentAnalysis {
            source: IncidentSource::Node("n0".to_owned()),
            source_control_only: false,
            radius: 2,
            direction: IncidentDirection::Both,
            layers: physical,
            source_nodes: Vec::new(),
            node_distances: vec![Some(0), Some(2), None, Some(1)],
            node_predecessors: vec![None; 4],
            link_distances: vec![Some(1), Some(2), Some(1)],
            affected_nodes: vec![0, 1, 3],
            affected_links: vec![0, 1, 2],
            neighborhood_links: Vec::new(),
            support_links: Vec::new(),
            support_depths: Vec::new(),
            support_predecessors: Vec::new(),
            support_only_nodes: vec![2],
            support_only_groups: Vec::new(),
            affected_groups: vec!["incident-group".to_owned()],
            affected_business_links: Vec::new(),
            boundary_nodes: Vec::new(),
            upstream_dependencies: Vec::new(),
            downstream_dependencies: Vec::new(),
            bypass_candidates: Vec::new(),
        };
        for node_index in [0, 1, 2] {
            assert!(!projection.node_draw_visible(node_index));
        }

        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_nodes(
            &mut frame,
            &scene,
            &projection,
            transform,
            &incident,
            false,
            Some(&drag),
        );
        let geometry = frame.into_geometry();
        let primitives = live_primitives(&geometry);
        let original_to_logical = |position: WorldPoint| transform.world_to_logical(position);
        let moved_to_logical = |position: WorldPoint| {
            transform.world_to_logical(WorldPoint::new(
                position.x + drag.delta_world.x,
                position.y + drag.delta_world.y,
            ))
        };
        let moved_positions = [
            moved_to_logical(WorldPoint::new(300.0, 100.0)),
            moved_to_logical(WorldPoint::new(450.0, 130.0)),
            moved_to_logical(WorldPoint::new(620.0, 130.0)),
        ];
        let style = NodeRenderStyle::from_zoom(projection.camera().zoom);
        let ring_bounds = |center: topo_render::LogicalPoint, radius: f32| {
            let points = node_shape_unit_points(Tier::Core);
            let min_x = points
                .iter()
                .map(|unit| center.x + unit.0 * f64::from(radius))
                .fold(f64::INFINITY, f64::min);
            let min_y = points
                .iter()
                .map(|unit| center.y + unit.1 * f64::from(radius))
                .fold(f64::INFINITY, f64::min);
            let max_x = points
                .iter()
                .map(|unit| center.x + unit.0 * f64::from(radius))
                .fold(f64::NEG_INFINITY, f64::max);
            let max_y = points
                .iter()
                .map(|unit| center.y + unit.1 * f64::from(radius))
                .fold(f64::NEG_INFINITY, f64::max);
            (min_x, min_y, max_x - min_x, max_y - min_y)
        };
        for (width, center, radius) in [
            (
                3.2,
                moved_positions[0],
                style.radius + INCIDENT_SOURCE_RING_OFFSET,
            ),
            (
                2.4,
                moved_positions[1],
                style.radius + INCIDENT_OTHER_RING_OFFSET,
            ),
            (
                2.2,
                moved_positions[2],
                style.radius + INCIDENT_SUPPORT_RING_OFFSET,
            ),
        ] {
            let primitive = primitives
                .iter()
                .find(|primitive| {
                    stroke_width(primitive).is_some_and(|value| (value - width).abs() < 1.0e-6)
                })
                .unwrap_or_else(|| panic!("incident marker with stroke width {width} exists"));
            let bounds = primitive.visible_bounds();
            let expected = ring_bounds(center, radius);
            assert!((f64::from(bounds.x) - expected.0).abs() < 1.0e-3);
            assert!((f64::from(bounds.y) - expected.1).abs() < 1.0e-3);
            assert!((f64::from(bounds.width) - expected.2).abs() < 1.0e-3);
            assert!((f64::from(bounds.height) - expected.3).abs() < 1.0e-3);
        }

        let badge_radius = (style.radius * 0.39).clamp(4.2, 6.5);
        let badge_distance = style.radius + INCIDENT_OTHER_RING_OFFSET - badge_radius * 0.75;
        let diagonal = badge_distance * std::f32::consts::FRAC_1_SQRT_2;
        let expected_badge = Point::new(
            moved_positions[1].x as f32 - diagonal,
            moved_positions[1].y as f32 - diagonal,
        );
        assert!(
            primitives.iter().any(|primitive| {
                let bounds = primitive.visible_bounds();
                let center_x = bounds.x + bounds.width * 0.5;
                let center_y = bounds.y + bounds.height * 0.5;
                (center_x - expected_badge.x).hypot(center_y - expected_badge.y) < 1.0
                    && (bounds.width - badge_radius * 2.0).abs() < 1.0
            }),
            "hop badge must render at the moved target position"
        );

        for (original, width) in [
            (original_to_logical(WorldPoint::new(300.0, 100.0)), 3.2_f32),
            (original_to_logical(WorldPoint::new(450.0, 130.0)), 2.4_f32),
            (original_to_logical(WorldPoint::new(620.0, 130.0)), 2.2_f32),
        ] {
            assert!(!primitives.iter().any(|primitive| {
                if !stroke_width(primitive).is_some_and(|value| (value - width).abs() < 1.0e-6) {
                    return false;
                }
                let bounds = primitive.visible_bounds();
                let center_x = f64::from(bounds.x + bounds.width * 0.5);
                let center_y = f64::from(bounds.y + bounds.height * 0.5);
                (center_x - original.x).hypot(center_y - original.y) < 2.0
            }));
        }
        assert!(!primitives.iter().any(|primitive| {
            let bounds = primitive.visible_bounds();
            let center_x = bounds.x + bounds.width * 0.5;
            let center_y = bounds.y + bounds.height * 0.5;
            (center_x - 550.0).hypot(center_y - 180.0) < 2.0
        }));

        let mut group = test_group(
            "incident-group",
            "Incident group",
            WorldRect::new(270.0, 70.0, 500.0, 170.0),
            WorldPoint::new(270.0, 70.0),
        );
        group.member_ids = vec!["n0".to_owned(), "n1".to_owned()];
        let mut hidden_group = test_group(
            "hidden-group",
            "Hidden group",
            WorldRect::new(400.0, -50.0, 500.0, 10.0),
            WorldPoint::new(400.0, -50.0),
        );
        hidden_group.member_ids = vec!["n3".to_owned()];
        assert!(incident_group_draw_visible(
            &scene,
            &projection,
            &incident,
            &group,
            Some(&drag),
        ));
        assert!(!incident_group_draw_visible(
            &scene,
            &projection,
            &incident,
            &hidden_group,
            Some(&drag),
        ));
        let mut group_frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_groups(
            &mut group_frame,
            &scene,
            &projection,
            std::slice::from_ref(&group),
            transform,
            &incident,
            false,
            Some(&drag),
        );
        let group_geometry = group_frame.into_geometry();
        let group_primitives = live_primitives(&group_geometry);
        assert_eq!(group_primitives.len(), 1);
        let moved_group = group_screen_rect(&group, transform, drag.delta_world)
            .expect("moved group bounds exist");
        assert!(
            (f64::from(group_primitives[0].visible_bounds().x) - moved_group.min_x).abs() < 1.0e-3
        );

        let source_center = incident_source_logical_center(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            Some(&drag),
        )
        .expect("moving source remains visible");
        assert!((source_center.x - moved_positions[0].x).abs() < 1.0e-3);
        assert!((source_center.y - moved_positions[0].y).abs() < 1.0e-3);
        let static_projection = Projection::new(
            &scene,
            projection.camera(),
            projection.viewport(),
            ProjectionConfig {
                layers: physical,
                ..ProjectionConfig::default()
            },
            &|| false,
        )
        .expect("static projection builds");
        let static_transform = ViewTransform::from_projection(&static_projection);
        let static_source = incident_source_badge_rect(
            &scene,
            &static_projection,
            static_transform,
            &incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .expect("static source reservation exists");
        let moving_source = incident_source_badge_rect(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            &[],
            Some(&drag),
        )
        .expect("moving source reservation exists");
        assert!((moving_source.min_x - static_source.min_x - 30.0).abs() < 1.0e-3);
        assert!((moving_source.min_y - static_source.min_y - 20.0).abs() < 1.0e-3);
    }

    #[test]
    fn canvas_incident_source_marker_avoids_titles_and_reserves_its_exact_rect() {
        let scene = single_node_scene();
        let projection = projection_for(&scene, 1.0, ProjectionConfig::default());
        let transform = ViewTransform::from_projection(&projection);
        let layer = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);
        let incident = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("n0".to_owned()),
            2,
            IncidentDirection::Both,
            layer,
        )
        .unwrap();
        let default_marker = incident_source_marker(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .expect("default source marker exists");
        assert_eq!(default_marker.layout.side, SourceMarkerSide::Above);
        assert_eq!(incident_focus::source_marker_label(&incident), "事故源");

        let title = GroupTitlePlacement {
            group_index: 0,
            rect: ScreenRect {
                min_x: default_marker.reserved_rect.min_x - 8.0,
                min_y: default_marker.reserved_rect.min_y - 8.0,
                max_x: default_marker.reserved_rect.max_x + 8.0,
                max_y: default_marker.reserved_rect.max_y + 8.0,
            },
            selected: false,
        };
        let moved_marker = incident_source_marker(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            std::slice::from_ref(&title),
            None,
        )
        .expect("source marker finds another side");
        assert_eq!(moved_marker.layout.side, SourceMarkerSide::Below);
        assert!(!moved_marker
            .reserved_rect
            .intersects_padded(title.rect, 2.0));
        let reserved = incident_source_badge_rect(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            std::slice::from_ref(&title),
            None,
        )
        .unwrap();
        assert_eq!(reserved, moved_marker.reserved_rect);

        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_source_marker(
            &mut frame,
            &scene,
            &projection,
            transform,
            &incident,
            std::slice::from_ref(&title),
            None,
        );
        let geometry = frame.into_geometry();
        let outer = live_primitives(&geometry)[0].visible_bounds();
        assert!((f64::from(outer.x) - f64::from(moved_marker.layout.x - 2.0)).abs() < 1.0e-3);
        assert!((f64::from(outer.y) - f64::from(moved_marker.layout.y - 2.0)).abs() < 1.0e-3);
        assert!((f64::from(outer.width) - f64::from(SOURCE_MARKER_WIDTH + 4.0)).abs() < 1.0e-3);
        assert!((f64::from(outer.height) - f64::from(SOURCE_MARKER_HEIGHT + 4.0)).abs() < 1.0e-3);

        let center = transform.world_to_logical(WorldPoint::new(0.0, 0.0));
        let center = Point::new(center.x as f32, center.y as f32);
        let clearance = incident_source_clearance_radius(&incident, transform);
        let all_sides = [
            SourceMarkerSide::Above,
            SourceMarkerSide::Below,
            SourceMarkerSide::Right,
            SourceMarkerSide::Left,
        ]
        .into_iter()
        .enumerate()
        .map(|(group_index, side)| {
            let layout =
                source_marker_side_layout(center, clearance, clearance, 800.0, 600.0, side)
                    .unwrap();
            GroupTitlePlacement {
                group_index,
                rect: layout.reserved_rect(),
                selected: false,
            }
        })
        .collect::<Vec<_>>();
        assert!(incident_source_marker(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            &all_sides,
            None,
        )
        .is_none());
        assert!(incident_source_badge_rect(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            &all_sides,
            None,
        )
        .is_none());

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_source_marker(
            &mut frame,
            &scene,
            &projection,
            transform,
            &incident,
            &all_sides,
            None,
        );
        assert!(live_primitives(&frame.into_geometry()).is_empty());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_nodes(
            &mut frame,
            &scene,
            &projection,
            transform,
            &incident,
            false,
            None,
        );
        assert!(
            !live_primitives(&frame.into_geometry()).is_empty(),
            "source highlighting remains when the badge cannot be placed safely"
        );
    }

    #[test]
    fn canvas_incident_source_marker_hides_for_short_link_or_aggregate_view() {
        let link_scene = |positions: &[WorldPoint], link_ids: &[&str]| {
            let links = link_ids
                .iter()
                .map(|id| {
                    json!({
                        "id": id,
                        "name": id,
                        "layer": "physical",
                        "source_port": "p0",
                        "target_port": "p1",
                        "direction": "both",
                        "status": "up"
                    })
                })
                .collect::<Vec<_>>();
            scene_from_json(
                json!({
                    "schema_version": "1.0",
                    "network_id": "incident-source-marker",
                    "name": "Incident source marker",
                    "nodes": [
                        {"id": "n0", "name": "N0", "tier": "core", "status": "up", "layers": ["physical"]},
                        {"id": "n1", "name": "N1", "tier": "core", "status": "up", "layers": ["physical"]}
                    ],
                    "ports": [
                        {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                        {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"}
                    ],
                    "links": links
                }),
                positions,
            )
        };
        let incident_for = |scene: &Scene| {
            IncidentAnalysis::compute(
                scene,
                IncidentSource::Link("source".to_owned()),
                2,
                IncidentDirection::Both,
                LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
            )
            .unwrap()
        };
        let renderer = iced::Renderer::new(iced::Font::default(), 16.0.into());

        let short_scene = link_scene(
            &[WorldPoint::new(-10.0, 0.0), WorldPoint::new(10.0, 0.0)],
            &["source"],
        );
        let short_projection = projection_for(&short_scene, 1.0, ProjectionConfig::default());
        let short_transform = ViewTransform::from_projection(&short_projection);
        let short_incident = incident_for(&short_scene);
        assert!(incident_source_marker(
            &short_scene,
            &short_projection,
            short_transform,
            &short_incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .is_none());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_links(
            &mut frame,
            &short_scene,
            &short_projection,
            short_transform,
            &short_incident,
            false,
            None,
        );
        assert!(
            !live_primitives(&frame.into_geometry()).is_empty(),
            "short links retain their incident highlight without an ambiguous badge"
        );

        let aggregate_scene = link_scene(
            &[WorldPoint::new(-500.0, 0.0), WorldPoint::new(500.0, 0.0)],
            &["source"],
        );
        let aggregate_projection =
            projection_for(&aggregate_scene, 0.2, ProjectionConfig::default());
        let aggregate_transform = ViewTransform::from_projection(&aggregate_projection);
        let aggregate_incident = incident_for(&aggregate_scene);
        assert_eq!(aggregate_projection.detail_level(), DetailLevel::Overview);
        assert!(incident_source_marker(
            &aggregate_scene,
            &aggregate_projection,
            aggregate_transform,
            &aggregate_incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .is_none());
        assert!(incident_source_badge_rect(
            &aggregate_scene,
            &aggregate_projection,
            aggregate_transform,
            &aggregate_incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .is_none());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_links(
            &mut frame,
            &aggregate_scene,
            &aggregate_projection,
            aggregate_transform,
            &aggregate_incident,
            false,
            None,
        );
        assert!(
            !live_primitives(&frame.into_geometry()).is_empty(),
            "aggregate views retain the source-line highlight without a floating badge"
        );
    }

    #[test]
    fn canvas_incident_link_source_marker_prefers_perpendicular_side_and_tracks_zoom_preview() {
        let scene = two_node_link_scene(
            [WorldPoint::new(0.0, -200.0), WorldPoint::new(0.0, 200.0)],
            &["physical"],
            vec![json!({
                "id": "source",
                "name": "Source",
                "layer": "physical",
                "source_port": "p0",
                "target_port": "p1",
                "direction": "both",
                "status": "up"
            })],
        );
        let projection = projection_for(&scene, 1.0, ProjectionConfig::default());
        let transform = ViewTransform::from_projection(&projection);
        let incident = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("source".to_owned()),
            2,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
        )
        .unwrap();

        let marker = incident_source_marker(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .expect("vertical source link retains a marker");
        assert!(
            matches!(
                marker.layout.side,
                SourceMarkerSide::Left | SourceMarkerSide::Right
            ),
            "a vertical link must prefer a side perpendicular to its tangent"
        );
        let source = incident_focus::visible_source_link_geometry(
            &scene,
            &projection,
            transform,
            &incident,
            None,
            800.0,
            600.0,
        )
        .unwrap();
        assert!(source.tangent.0.abs() < 1.0e-6);
        assert!(source.tangent.1.abs() > 0.999);
        let badge = marker.layout.badge_rect();
        assert!(
            badge.max_x < f64::from(source.midpoint.x as f32)
                || badge.min_x > f64::from(source.midpoint.x as f32),
            "the badge must remain entirely on one side of the vertical source link"
        );
        let tip = marker.layout.pointer[0];
        assert!((f64::from(tip.y) - source.midpoint.y).abs() < 1.0e-3);
        assert!(
            (f64::from(tip.x) - source.midpoint.x).abs()
                <= f64::from(LINK_SOURCE_POINTER_OFFSET + 0.001)
        );
        assert_link_marker_avoids_visible_links(
            &scene,
            &projection,
            transform,
            &incident,
            None,
            marker,
            &[],
        );

        let preview_transform = ViewTransform::from_camera(
            Camera::new(WorldPoint::new(50.0, 0.0), 2.0).unwrap(),
            projection.viewport(),
        );
        let preview_marker = incident_source_marker(
            &scene,
            &projection,
            preview_transform,
            &incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .expect("zoom preview retains a visible source marker");
        let preview_source = incident_focus::visible_source_link_geometry(
            &scene,
            &projection,
            preview_transform,
            &incident,
            None,
            800.0,
            600.0,
        )
        .unwrap();
        let preview_tip = preview_marker.layout.pointer[0];
        assert!((f64::from(preview_tip.y) - preview_source.midpoint.y).abs() < 1.0e-3);
        assert!(
            (f64::from(preview_tip.x) - preview_source.midpoint.x).abs()
                <= f64::from(LINK_SOURCE_POINTER_OFFSET + 0.001)
        );
        assert_link_marker_avoids_visible_links(
            &scene,
            &projection,
            preview_transform,
            &incident,
            None,
            preview_marker,
            &[],
        );
    }

    #[test]
    fn canvas_incident_link_source_marker_clears_parallel_neighbors_and_hides_when_boxed_in() {
        let link = |id: &str| {
            json!({
                "id": id,
                "name": id,
                "layer": "physical",
                "source_port": "p0",
                "target_port": "p1",
                "direction": "both",
                "status": "up"
            })
        };
        let scene = two_node_link_scene(
            [WorldPoint::new(-200.0, 0.0), WorldPoint::new(200.0, 0.0)],
            &["physical"],
            vec![link("a-source"), link("b-peer")],
        );
        let projection = projection_for(&scene, 1.0, ProjectionConfig::default());
        let transform = ViewTransform::from_projection(&projection);
        let incident_for = |id: &str| {
            IncidentAnalysis::compute(
                &scene,
                IncidentSource::Link(id.to_owned()),
                2,
                IncidentDirection::Both,
                LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
            )
            .unwrap()
        };

        let source_a = incident_focus::visible_source_link_geometry(
            &scene,
            &projection,
            transform,
            &incident_for("a-source"),
            None,
            800.0,
            600.0,
        )
        .unwrap();
        let source_b = incident_focus::visible_source_link_geometry(
            &scene,
            &projection,
            transform,
            &incident_for("b-peer"),
            None,
            800.0,
            600.0,
        )
        .unwrap();
        assert!(
            (source_b.midpoint.y - source_a.midpoint.y - 7.0).abs() < 0.01,
            "parallel links must remain seven world units apart at their midpoint"
        );

        let incident_a = incident_for("a-source");
        let marker_a = incident_source_marker(
            &scene,
            &projection,
            transform,
            &incident_a,
            800.0,
            600.0,
            &[],
            None,
        )
        .expect("upper parallel link retains a marker on its free side");
        assert_eq!(marker_a.layout.side, SourceMarkerSide::Above);
        assert_link_marker_avoids_visible_links(
            &scene,
            &projection,
            transform,
            &incident_a,
            None,
            marker_a,
            &["b-peer"],
        );

        let incident_b = incident_for("b-peer");
        let marker_b = incident_source_marker(
            &scene,
            &projection,
            transform,
            &incident_b,
            800.0,
            600.0,
            &[],
            None,
        )
        .expect("lower parallel link retains a marker on its free side");
        assert_eq!(marker_b.layout.side, SourceMarkerSide::Below);
        assert_link_marker_avoids_visible_links(
            &scene,
            &projection,
            transform,
            &incident_b,
            None,
            marker_b,
            &["a-source"],
        );

        let boxed_scene = two_node_link_scene(
            [WorldPoint::new(-200.0, 0.0), WorldPoint::new(200.0, 0.0)],
            &["physical"],
            vec![link("a-upper"), link("b-source"), link("c-lower")],
        );
        let boxed_projection = projection_for(&boxed_scene, 1.0, ProjectionConfig::default());
        let boxed_transform = ViewTransform::from_projection(&boxed_projection);
        let boxed_incident = IncidentAnalysis::compute(
            &boxed_scene,
            IncidentSource::Link("b-source".to_owned()),
            2,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
        )
        .unwrap();
        assert!(incident_source_marker(
            &boxed_scene,
            &boxed_projection,
            boxed_transform,
            &boxed_incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .is_none());
        let renderer = iced::Renderer::new(iced::Font::default(), 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_links(
            &mut frame,
            &boxed_scene,
            &boxed_projection,
            boxed_transform,
            &boxed_incident,
            false,
            None,
        );
        assert!(
            !live_primitives(&frame.into_geometry()).is_empty(),
            "the source link keeps its red highlight when no safe badge position exists"
        );
    }

    #[test]
    fn canvas_incident_link_source_marker_ignores_filtered_parallel_neighbors() {
        let scene = two_node_link_scene(
            [WorldPoint::new(400.0, 0.0), WorldPoint::new(0.0, 0.0)],
            &["physical", "l2"],
            vec![
                json!({
                    "id": "source",
                    "name": "Source",
                    "layer": "physical",
                    "source_port": "p0",
                    "target_port": "p1",
                    "direction": "both",
                    "status": "up"
                }),
                json!({
                    "id": "peer",
                    "name": "Peer",
                    "layer": "l2",
                    "source_port": "p0",
                    "target_port": "p1",
                    "direction": "both",
                    "status": "up"
                }),
            ],
        );
        let incident = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("source".to_owned()),
            2,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
        )
        .unwrap();
        let visible_projection = projection_for(&scene, 1.0, ProjectionConfig::default());
        let visible_transform = ViewTransform::from_projection(&visible_projection);
        let visible_marker = incident_source_marker(
            &scene,
            &visible_projection,
            visible_transform,
            &incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .expect("source link retains a marker beside its visible peer");
        assert_eq!(visible_marker.layout.side, SourceMarkerSide::Below);
        assert_link_marker_avoids_visible_links(
            &scene,
            &visible_projection,
            visible_transform,
            &incident,
            None,
            visible_marker,
            &["peer"],
        );

        let physical_only_projection = projection_for(
            &scene,
            1.0,
            ProjectionConfig {
                layers: LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
                ..ProjectionConfig::default()
            },
        );
        let physical_only_transform = ViewTransform::from_projection(&physical_only_projection);
        let filtered_marker = incident_source_marker(
            &scene,
            &physical_only_projection,
            physical_only_transform,
            &incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .expect("filtered peer must not reserve an otherwise clear side");
        assert_eq!(filtered_marker.layout.side, SourceMarkerSide::Above);
        assert_link_marker_avoids_visible_links(
            &scene,
            &physical_only_projection,
            physical_only_transform,
            &incident,
            None,
            filtered_marker,
            &[],
        );
    }

    #[test]
    fn canvas_incident_link_source_marker_handles_self_loops() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "self-loop-source-marker",
                "name": "Self loop source marker",
                "nodes": [
                    {"id": "n0", "name": "N0", "tier": "core", "status": "up", "layers": ["physical"]}
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n0", "name": "P1", "status": "up"}
                ],
                "links": [{
                    "id": "loop",
                    "name": "Loop",
                    "layer": "physical",
                    "source_port": "p0",
                    "target_port": "p1",
                    "direction": "both",
                    "status": "up"
                }]
            }),
            &[WorldPoint::new(0.0, 0.0)],
        );
        let projection = projection_for(&scene, 2.0, ProjectionConfig::default());
        let transform = ViewTransform::from_projection(&projection);
        let incident = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("loop".to_owned()),
            2,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
        )
        .unwrap();
        let marker = incident_source_marker(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .expect("self-loop retains a marker on its free side");
        assert_eq!(marker.layout.side, SourceMarkerSide::Right);
        assert_link_marker_avoids_visible_links(
            &scene,
            &projection,
            transform,
            &incident,
            None,
            marker,
            &[],
        );
    }

    #[test]
    fn canvas_incident_link_source_marker_counts_only_visible_nearby_neighbors() {
        let marker_scene = |neighbor_layer: &str| {
            let node_layers = json!(["physical", "l2"]);
            let mut nodes = vec![
                json!({"id": "source-top", "name": "Source top", "tier": "core", "status": "up", "layers": node_layers}),
                json!({"id": "source-bottom", "name": "Source bottom", "tier": "core", "status": "up", "layers": node_layers}),
            ];
            let mut ports = vec![
                json!({"id": "source-top-p", "node_id": "source-top", "name": "P", "status": "up"}),
                json!({"id": "source-bottom-p", "node_id": "source-bottom", "name": "P", "status": "up"}),
            ];
            let mut links = vec![json!({
                "id": "source",
                "name": "Source",
                "layer": "physical",
                "source_port": "source-top-p",
                "target_port": "source-bottom-p",
                "direction": "both",
                "status": "up"
            })];
            let mut positions = vec![WorldPoint::new(0.0, -200.0), WorldPoint::new(0.0, 200.0)];
            for index in 0..129 {
                let left = format!("left-{index}");
                let right = format!("right-{index}");
                nodes.push(json!({"id": left, "name": left, "tier": "core", "status": "up", "layers": node_layers}));
                nodes.push(json!({"id": right, "name": right, "tier": "core", "status": "up", "layers": node_layers}));
                ports.push(json!({"id": format!("{left}-p"), "node_id": left, "name": "P", "status": "up"}));
                ports.push(json!({"id": format!("{right}-p"), "node_id": right, "name": "P", "status": "up"}));
                links.push(json!({
                    "id": format!("cross-{index}"),
                    "name": "Cross",
                    "layer": neighbor_layer,
                    "source_port": format!("{left}-p"),
                    "target_port": format!("{right}-p"),
                    "direction": "both",
                    "status": "up"
                }));
                positions.push(WorldPoint::new(-200.0, 0.0));
                positions.push(WorldPoint::new(200.0, 0.0));
            }
            scene_from_json(
                json!({
                    "schema_version": "1.0",
                    "network_id": format!("bounded-marker-{neighbor_layer}"),
                    "name": "Bounded marker neighbors",
                    "nodes": nodes,
                    "ports": ports,
                    "links": links
                }),
                &positions,
            )
        };
        let scene = marker_scene("physical");
        let projection = projection_for(&scene, 1.0, ProjectionConfig::default());
        let transform = ViewTransform::from_projection(&projection);
        let incident = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("source".to_owned()),
            2,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
        )
        .unwrap();
        assert!(incident_source_marker(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .is_none());

        let filtered_scene = marker_scene("l2");
        let filtered_projection = projection_for(
            &filtered_scene,
            1.0,
            ProjectionConfig {
                layers: LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
                ..ProjectionConfig::default()
            },
        );
        let filtered_transform = ViewTransform::from_projection(&filtered_projection);
        let filtered_incident = IncidentAnalysis::compute(
            &filtered_scene,
            IncidentSource::Link("source".to_owned()),
            2,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
        )
        .unwrap();
        let filtered_marker = incident_source_marker(
            &filtered_scene,
            &filtered_projection,
            filtered_transform,
            &filtered_incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .expect("filtered neighbors must not consume the visible obstacle budget");
        assert_eq!(filtered_marker.layout.side, SourceMarkerSide::Right);

        let moving_links = (0..129)
            .map(|index| scene.link_index(&format!("cross-{index}")).unwrap())
            .collect::<Vec<_>>();
        let mut moving_nodes = (0..129)
            .flat_map(|index| {
                [
                    scene.node_index(&format!("left-{index}")).unwrap(),
                    scene.node_index(&format!("right-{index}")).unwrap(),
                ]
            })
            .collect::<Vec<_>>();
        moving_nodes.sort_unstable();
        let drag = DragOverlay {
            group_id: None,
            moving_nodes,
            moving_links,
            delta_world: WorldPoint::new(5_000.0, 5_000.0),
        };
        let prepared = prepare_drag_links(&scene, &projection, transform, &drag, 800.0, 600.0);
        let moved_marker = incident_source_marker_with_prepared(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            &[],
            Some(&drag),
            Some(&prepared),
        )
        .expect("offscreen moving links must not consume the nearby obstacle budget");
        assert_eq!(moved_marker.layout.side, SourceMarkerSide::Right);
    }

    #[test]
    fn canvas_incident_link_source_marker_preserves_hrp_fixture() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/sample/branch-ha.topo.json");
        let loaded = crate::pipeline::load_pipeline(&path).unwrap();
        let scene = &loaded.scene;
        let geometry = scene
            .link_geometry_by_id("br-phy-fw-hb")
            .expect("heartbeat geometry exists");
        let bounds = geometry.bounds;
        let camera = Camera::new(
            WorldPoint::new(
                (bounds.min_x + bounds.max_x) * 0.5,
                (bounds.min_y + bounds.max_y) * 0.5,
            ),
            2.0,
        )
        .unwrap();
        let viewport = Viewport::new(2_000.0, 1_600.0, 1.0).unwrap();
        let projection = Projection::new(
            scene,
            camera,
            viewport,
            ProjectionConfig::default(),
            &|| false,
        )
        .unwrap();
        let transform = ViewTransform::from_projection(&projection);
        let incident = IncidentAnalysis::compute(
            scene,
            IncidentSource::Link("br-phy-fw-hb".to_owned()),
            2,
            IncidentDirection::Both,
            ViewMode::Comprehensive.layer_mask(),
        )
        .unwrap();
        let marker = incident_source_marker(
            scene,
            &projection,
            transform,
            &incident,
            2_000.0,
            1_600.0,
            &[],
            None,
        )
        .expect("HRP source link retains its source marker");
        let source = incident_focus::visible_source_link_geometry(
            scene,
            &projection,
            transform,
            &incident,
            None,
            2_000.0,
            1_600.0,
        )
        .unwrap();
        assert!(!source.segments.is_empty());
        assert!(
            source
                .segments
                .iter()
                .all(|segment| !datacom_labels::segment_intersects_rect(
                    *segment,
                    marker.layout.badge_rect(),
                    SOURCE_MARKER_SOURCE_LINK_PADDING,
                )),
            "HRP marker badge must clear the visible link geometry"
        );
    }

    #[test]
    fn canvas_incident_source_marker_tracks_a_panned_dragged_parallel_link() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "dragged-source-marker",
                "name": "Dragged source marker",
                "nodes": [
                    {"id": "n0", "name": "N0", "tier": "core", "status": "up", "layers": ["physical"]},
                    {"id": "n1", "name": "N1", "tier": "core", "status": "up", "layers": ["physical"]}
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"}
                ],
                "links": [
                    {"id": "source", "name": "Source", "layer": "physical", "source_port": "p0", "target_port": "p1", "direction": "both", "status": "up"},
                    {"id": "peer", "name": "Peer", "layer": "physical", "source_port": "p0", "target_port": "p1", "direction": "both", "status": "up"}
                ]
            }),
            &[WorldPoint::new(0.0, 0.0), WorldPoint::new(400.0, 60.0)],
        );
        let projection = Projection::new(
            &scene,
            Camera::new(WorldPoint::new(250.0, 40.0), 1.0).expect("camera builds"),
            Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
            ProjectionConfig {
                drag_excluded_nodes: vec!["n0".to_owned(), "n1".to_owned()],
                ..ProjectionConfig::default()
            },
            &|| false,
        )
        .unwrap();
        let transform = ViewTransform::from_projection(&projection);
        let incident = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("source".to_owned()),
            2,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
        )
        .unwrap();
        let drag = DragOverlay {
            group_id: None,
            moving_nodes: vec![0, 1],
            moving_links: vec![0, 1],
            delta_world: WorldPoint::new(60.0, 80.0),
        };
        let geometry = scene
            .link_geometry_by_id("source")
            .expect("parallel source geometry exists");
        assert!(
            geometry.points.len() > 2,
            "parallel source link must exercise curved geometry"
        );
        let moved_points = geometry
            .points
            .iter()
            .map(|point| {
                WorldPoint::new(point.x + drag.delta_world.x, point.y + drag.delta_world.y)
            })
            .collect::<Vec<_>>();
        let expected =
            incident_focus::visible_polyline_midpoint(&moved_points, transform, 800.0, 600.0)
                .expect("dragged visible midpoint exists");
        let marker = incident_source_marker(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            &[],
            Some(&drag),
        )
        .expect("panned dragged curve retains its source marker");
        let tip = marker.layout.pointer[0];
        assert!(
            (f64::from(tip.x) - expected.x).abs() <= f64::from(LINK_SOURCE_POINTER_OFFSET + 0.001)
        );
        assert!(
            (f64::from(tip.y) - expected.y).abs() <= f64::from(LINK_SOURCE_POINTER_OFFSET + 0.001)
        );
        assert!(
            (f64::from(tip.x) - expected.x).abs() < 0.01
                || (f64::from(tip.y) - expected.y).abs() < 0.01,
            "the pointer must be aligned with the curved link midpoint"
        );
        assert_eq!(marker.layout.side, SourceMarkerSide::Below);
        assert_link_marker_avoids_visible_links(
            &scene,
            &projection,
            transform,
            &incident,
            Some(&drag),
            marker,
            &["peer"],
        );
    }

    #[test]
    fn canvas_outline_offsets_match_raster_contract() {
        assert_eq!(OutlineStyle::Selected.offset(), 5.0);
        assert_eq!(OutlineStyle::Selected.width(), 2.5);
        assert_eq!(OutlineStyle::Hovered.offset(), 3.5);
        assert_eq!(OutlineStyle::Hovered.width(), 1.8);
        assert_eq!(OutlineStyle::Group.offset(), 5.0);
    }

    #[test]
    fn canvas_drag_layer_filter_keeps_excluded_moving_nodes_and_hides_inactive_layers() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-drag-layers",
                "name": "Canvas drag layer fixture",
                "nodes": [
                    {
                        "id": "n0",
                        "name": "N0",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical", "l2"]
                    },
                    {
                        "id": "n1",
                        "name": "N1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "n2",
                        "name": "N2",
                        "tier": "core",
                        "status": "up",
                        "layers": ["l2"]
                    }
                ],
                "ports": [
                    {"id": "p0a", "node_id": "n0", "name": "P0A", "status": "up"},
                    {"id": "p1a", "node_id": "n1", "name": "P1A", "status": "up"},
                    {"id": "p0b", "node_id": "n0", "name": "P0B", "status": "up"},
                    {"id": "p2a", "node_id": "n2", "name": "P2A", "status": "up"}
                ],
                "links": [
                    {
                        "id": "l0",
                        "name": "L0",
                        "layer": "physical",
                        "source_port": "p0a",
                        "target_port": "p1a",
                        "direction": "both",
                        "status": "up"
                    },
                    {
                        "id": "l1",
                        "name": "L1",
                        "layer": "l2",
                        "source_port": "p0b",
                        "target_port": "p2a",
                        "direction": "both",
                        "status": "up"
                    }
                ]
            }),
            &[
                WorldPoint::new(0.0, 0.0),
                WorldPoint::new(100.0, 0.0),
                WorldPoint::new(200.0, 0.0),
            ],
        );
        let config = ProjectionConfig {
            layers: LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
            drag_excluded_nodes: vec!["n0".to_owned()],
            ..ProjectionConfig::default()
        };
        let projection = projection_for(&scene, 1.0, config);
        assert!(projection.node_filter_visible(0));
        assert!(!projection.node_draw_visible(0));
        assert!(!projection.node_filter_visible(2));
        assert!(!projection.node_draw_visible(2));

        let visible_link = scene.link_index("l0").expect("l0 exists");
        assert!(projection.link_filter_visible(visible_link));
        assert!(!projection.link_draw_visible(&scene, visible_link));
        let hidden_link = scene.link_index("l1").expect("l1 exists");
        assert!(!projection.link_filter_visible(hidden_link));
        assert!(!projection.link_draw_visible(&scene, hidden_link));
    }

    #[test]
    fn canvas_link_planes_filter_upper_draw_paths_without_hiding_nodes() {
        let scene = Arc::new(multi_plane_link_scene());
        let underlay = scene.link_index("underlay").expect("underlay link exists");
        let overlay = scene.link_index("overlay").expect("overlay link exists");
        let control = scene.link_index("control").expect("control link exists");
        let unfiltered = projection_for(&scene, 1.0, ProjectionConfig::default());
        for link_index in [underlay, overlay, control] {
            assert!(unfiltered.link_filter_visible(link_index));
            assert!(unfiltered.link_draw_visible(&scene, link_index));
        }
        let overlay_static = Arc::new(projection_for(
            &scene,
            1.0,
            ProjectionConfig {
                link_plane: Some("overlay".to_owned()),
                ..ProjectionConfig::default()
            },
        ));
        let control_static = Arc::new(projection_for(
            &scene,
            1.0,
            ProjectionConfig {
                link_plane: Some("control".to_owned()),
                ..ProjectionConfig::default()
            },
        ));

        assert!(overlay_static.link_filter_visible(overlay));
        assert!(!overlay_static.link_filter_visible(underlay));
        assert!(!overlay_static.link_filter_visible(control));
        assert!(control_static.link_filter_visible(control));
        assert!(!control_static.link_filter_visible(overlay));
        for projection in [&overlay_static, &control_static] {
            for node_index in 0..4 {
                assert!(projection.node_filter_visible(node_index));
                assert!(projection.node_draw_visible(node_index));
                assert!(node_group_visible(projection, node_index));
            }
        }

        let overlay_transform = ViewTransform::from_projection(&overlay_static);
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let hidden_selection = Selection::Link {
            id: "underlay".to_owned(),
        };
        let hidden_hover = Hover::Link {
            id: "underlay".to_owned(),
        };
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_link_overlays(
            &mut frame,
            &scene,
            &overlay_static,
            overlay_transform,
            &hidden_selection,
            &hidden_hover,
            None,
        );
        let geometry = frame.into_geometry();
        assert!(live_primitives(&geometry).is_empty());

        let visible_selection = Selection::Link {
            id: "overlay".to_owned(),
        };
        let visible_hover = Hover::Link {
            id: "overlay".to_owned(),
        };
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_link_overlays(
            &mut frame,
            &scene,
            &overlay_static,
            overlay_transform,
            &visible_selection,
            &visible_hover,
            None,
        );
        let geometry = frame.into_geometry();
        let primitives = live_primitives(&geometry);
        assert_eq!(primitives.len(), 3);
        assert_eq!(stroke_width(&primitives[0]), Some(2.2));
        assert_eq!(stroke_width(&primitives[1]), Some(8.8));
        assert_eq!(stroke_width(&primitives[2]), Some(2.4));

        let drag = DragOverlay {
            group_id: None,
            moving_nodes: vec![1],
            moving_links: vec![underlay, overlay],
            delta_world: WorldPoint::new(12.0, -6.0),
        };
        let overlay_drag = projection_for(
            &scene,
            1.0,
            ProjectionConfig {
                link_plane: Some("overlay".to_owned()),
                drag_excluded_nodes: vec!["n1".to_owned()],
                ..ProjectionConfig::default()
            },
        );
        let overlay_drag_transform = ViewTransform::from_projection(&overlay_drag);
        let prepared = prepare_drag_links(
            &scene,
            &overlay_drag,
            overlay_drag_transform,
            &drag,
            800.0,
            600.0,
        );
        assert!(prepared.runs_for(underlay).is_none());
        assert!(prepared.runs_for(overlay).is_some());
        assert!(overlay_drag.node_filter_visible(1));
        assert!(!overlay_drag.node_draw_visible(1));

        let all_drag = projection_for(
            &scene,
            1.0,
            ProjectionConfig {
                drag_excluded_nodes: vec!["n1".to_owned()],
                ..ProjectionConfig::default()
            },
        );
        let all_drag_transform = ViewTransform::from_projection(&all_drag);
        let all_prepared =
            prepare_drag_links(&scene, &all_drag, all_drag_transform, &drag, 800.0, 600.0);
        assert!(all_prepared.runs_for(underlay).is_some());
        assert!(all_prepared.runs_for(overlay).is_some());

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_link_overlays(
            &mut frame,
            &scene,
            &overlay_drag,
            overlay_drag_transform,
            &hidden_selection,
            &hidden_hover,
            Some(&all_prepared),
        );
        let geometry = frame.into_geometry();
        assert!(live_primitives(&geometry).is_empty());

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_drag_nodes(
            &mut frame,
            &scene,
            &overlay_drag,
            overlay_drag_transform,
            &drag,
        );
        let geometry = frame.into_geometry();
        assert!(!live_primitives(&geometry).is_empty());

        let hidden_incident = incident_for_affected_links(
            &scene,
            IncidentSource::Link("underlay".to_owned()),
            vec![underlay],
        );
        let visible_incident = incident_for_affected_links(
            &scene,
            IncidentSource::Link("overlay".to_owned()),
            vec![overlay],
        );
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_links(
            &mut frame,
            &scene,
            &overlay_static,
            overlay_transform,
            &hidden_incident,
            false,
            None,
        );
        let geometry = frame.into_geometry();
        assert!(live_primitives(&geometry).is_empty());

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_links(
            &mut frame,
            &scene,
            &overlay_static,
            overlay_transform,
            &visible_incident,
            false,
            None,
        );
        let geometry = frame.into_geometry();
        assert!(!live_primitives(&geometry).is_empty());

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_links(
            &mut frame,
            &scene,
            &overlay_drag,
            overlay_drag_transform,
            &hidden_incident,
            false,
            Some(&all_prepared),
        );
        let geometry = frame.into_geometry();
        assert!(live_primitives(&geometry).is_empty());

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_source_link(
            &mut frame,
            &scene,
            &overlay_static,
            overlay_transform,
            &hidden_incident,
            &hidden_selection,
            None,
        );
        let geometry = frame.into_geometry();
        assert!(live_primitives(&geometry).is_empty());

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_source_link(
            &mut frame,
            &scene,
            &overlay_drag,
            overlay_drag_transform,
            &hidden_incident,
            &hidden_selection,
            Some(&all_prepared),
        );
        let geometry = frame.into_geometry();
        assert!(live_primitives(&geometry).is_empty());

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_incident_source_link(
            &mut frame,
            &scene,
            &overlay_static,
            overlay_transform,
            &visible_incident,
            &visible_selection,
            None,
        );
        let geometry = frame.into_geometry();
        assert!(!live_primitives(&geometry).is_empty());

        assert!(incident_source_logical_center(
            &scene,
            &overlay_static,
            overlay_transform,
            &hidden_incident,
            800.0,
            600.0,
            None,
        )
        .is_none());
        assert!(incident_source_logical_center(
            &scene,
            &overlay_drag,
            overlay_drag_transform,
            &hidden_incident,
            800.0,
            600.0,
            Some(&drag),
        )
        .is_none());
        assert!(incident_source_logical_center(
            &scene,
            &overlay_static,
            overlay_transform,
            &visible_incident,
            800.0,
            600.0,
            None,
        )
        .is_some());
        assert!(incident_source_logical_center(
            &scene,
            &overlay_drag,
            overlay_drag_transform,
            &visible_incident,
            800.0,
            600.0,
            Some(&drag),
        )
        .is_some());
    }

    #[test]
    fn canvas_aggregate_cache_tracks_projection_identity_for_same_generation() {
        let scene = Arc::new(multi_plane_link_scene());
        let overlay_projection = Arc::new(projection_for(
            &scene,
            0.2,
            ProjectionConfig {
                link_plane: Some("overlay".to_owned()),
                ..ProjectionConfig::default()
            },
        ));
        let control_projection = Arc::new(projection_for(
            &scene,
            0.2,
            ProjectionConfig {
                link_plane: Some("control".to_owned()),
                ..ProjectionConfig::default()
            },
        ));
        let state = CanvasState::default();

        let overlay_view = aggregate_view_cached(&state, &scene, &overlay_projection, 41)
            .expect("overlay aggregate view builds");
        assert_eq!(overlay_view.member_link_ids(), vec!["overlay".to_owned()]);

        let control_view = aggregate_view_cached(&state, &scene, &control_projection, 41)
            .expect("control aggregate view builds");
        assert_eq!(control_view.member_link_ids(), vec!["control".to_owned()]);

        let overlay_again = aggregate_view_cached(&state, &scene, &overlay_projection, 41)
            .expect("overlay aggregate view rebuilds");
        assert_eq!(overlay_again.member_link_ids(), vec!["overlay".to_owned()]);
    }

    #[test]
    fn canvas_drag_nodes_use_declared_datacom_glyph_and_shared_outline() {
        let scene_for = |declared: bool| {
            let mut node = json!({
                "id": "router",
                "name": "Router",
                "tier": "core",
                "status": "up",
                "layers": ["physical"]
            });
            if declared {
                node["extensions"] = json!({
                    "cn.easytopo.datacom": {"device_type": "router"}
                });
            }
            scene_from_json(
                json!({
                    "schema_version": "1.0",
                    "network_id": "canvas-drag-datacom",
                    "name": "Canvas drag datacom",
                    "nodes": [node],
                    "ports": [],
                    "links": []
                }),
                &[WorldPoint::new(0.0, 0.0)],
            )
        };
        let render_drag = |scene: &Scene| {
            let projection = projection_for(scene, 1.0, ProjectionConfig::default());
            let transform = ViewTransform::from_projection(&projection);
            let drag = DragOverlay {
                group_id: Some("group".to_owned()),
                moving_nodes: vec![0],
                moving_links: Vec::new(),
                delta_world: WorldPoint::new(0.0, 0.0),
            };
            let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
            let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
            draw_drag_nodes(&mut frame, scene, &projection, transform, &drag);
            let geometry = frame.into_geometry();
            let primitives = live_primitives(&geometry);
            let bounds = primitives[0].visible_bounds();
            (primitives.len(), bounds)
        };

        let plain_scene = scene_for(false);
        let datacom_scene = scene_for(true);
        let (plain_count, plain_bounds) = render_drag(&plain_scene);
        let (datacom_count, datacom_bounds) = render_drag(&datacom_scene);

        assert!(
            datacom_count > plain_count,
            "declared datacom router should render its detailed glyph ({datacom_count} primitives) instead of the tier fallback ({plain_count})"
        );
        assert!((datacom_bounds.x - plain_bounds.x).abs() < 1.0e-3);
        assert!((datacom_bounds.y - plain_bounds.y).abs() < 1.0e-3);
        assert!((datacom_bounds.width - plain_bounds.width).abs() < 1.0e-3);
        assert!((datacom_bounds.height - plain_bounds.height).abs() < 1.0e-3);
    }

    #[test]
    fn canvas_unknown_tier_drag_uses_inherited_outline_at_moved_position() {
        let scene = datacom_router_scene();
        assert_eq!(scene.snapshot().nodes[0].tier, Tier::Unknown);
        assert_eq!(scene.node_outline_tier(0), Tier::Core);
        let projection = projection_for(&scene, 1.0, ProjectionConfig::default());
        let transform = ViewTransform::from_projection(&projection);
        let drag = DragOverlay {
            group_id: None,
            moving_nodes: vec![0],
            moving_links: Vec::new(),
            delta_world: WorldPoint::new(35.0, -20.0),
        };
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_drag_nodes(&mut frame, &scene, &projection, transform, &drag);
        let geometry = frame.into_geometry();
        let primitives = live_primitives(&geometry);
        let ring = primitives
            .iter()
            .find(|primitive| stroke_width(primitive) == Some(OutlineStyle::Selected.width()))
            .expect("drag draws the selected ring");
        let bounds = ring.visible_bounds();
        let center = transform.world_to_logical(drag.delta_world);
        let style = NodeRenderStyle::from_zoom(projection.camera().zoom);
        let radius = f64::from(style.radius + OutlineStyle::Selected.offset());
        let expected_points = node_shape_unit_points(scene.node_outline_tier(0));
        let expected_x = expected_points
            .iter()
            .map(|unit| center.x + unit.0 * radius)
            .fold(f64::INFINITY, f64::min);
        let expected_y = expected_points
            .iter()
            .map(|unit| center.y + unit.1 * radius)
            .fold(f64::INFINITY, f64::min);
        let expected_width = expected_points
            .iter()
            .map(|unit| center.x + unit.0 * radius)
            .fold(f64::NEG_INFINITY, f64::max)
            - expected_x;
        assert!((f64::from(bounds.x) - expected_x).abs() < 1.0e-3);
        assert!((f64::from(bounds.y) - expected_y).abs() < 1.0e-3);
        assert!((f64::from(bounds.width) - expected_width).abs() < 1.0e-3);
        assert_eq!(scene.snapshot().nodes[0].tier, Tier::Unknown);
    }

    #[test]
    fn canvas_aggregate_overlays_require_the_current_representation() {
        let scene = aggregate_scene();
        let projection = projection_for(&scene, 0.2, ProjectionConfig::default());
        let view = projection
            .aggregate_view(&scene, &|| false)
            .expect("aggregate view succeeds")
            .expect("overview returns an aggregate view");
        let aggregate = view
            .representations
            .iter()
            .find(|representation| representation.is_aggregate())
            .expect("two nodes in one grid cell aggregate");

        assert!(matching_aggregate_representation(
            Some(&view),
            &aggregate.key,
            &aggregate.member_ids,
            aggregate.center_world,
        )
        .is_some());
        assert!(matching_aggregate_representation(
            Some(&view),
            "agg:grid:stale",
            &aggregate.member_ids,
            aggregate.center_world,
        )
        .is_none());
        assert!(matching_aggregate_representation(
            Some(&view),
            &aggregate.key,
            &aggregate.member_ids[..1],
            aggregate.center_world,
        )
        .is_none());
        assert!(matching_aggregate_representation(
            Some(&view),
            &aggregate.key,
            &aggregate.member_ids,
            WorldPoint::new(aggregate.center_world.x + 1.0, aggregate.center_world.y),
        )
        .is_none());

        let node_representation = view
            .representation_for_node(2)
            .expect("the isolated node has a representation");
        assert!(matching_aggregate_representation(
            Some(&view),
            &node_representation.key,
            &node_representation.member_ids,
            node_representation.center_world,
        )
        .is_none());
        assert!(matching_aggregate_representation(
            None,
            &aggregate.key,
            &aggregate.member_ids,
            aggregate.center_world,
        )
        .is_none());

        let member_ids = ["n0", "n1", "n2", "missing"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let unique = unique_member_representations(&scene, &view, &member_ids);
        assert_eq!(unique.len(), 2);
        assert!(unique[0].is_aggregate());
        assert_eq!(unique[1].key, "node:n2");
    }

    #[test]
    fn overview_multi_selection_draws_each_visible_proxy_once() {
        let scene = aggregate_scene();
        let projection = projection_for(&scene, 0.2, ProjectionConfig::default());
        let view = projection
            .aggregate_view(&scene, &|| false)
            .expect("aggregate view succeeds")
            .expect("overview returns an aggregate view");
        let transform = ViewTransform::from_projection(&projection);
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        let ids = ["n0", "n1", "n0", "missing"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();

        draw_nodes_ring(
            &mut frame,
            OverlayContext {
                scene: &scene,
                projection: &projection,
                transform,
                aggregate_view: Some(&view),
            },
            &ids,
            SELECTED,
            OutlineStyle::Selected,
        );

        let geometry = frame.into_geometry();
        let primitives = live_primitives(&geometry);
        assert_eq!(primitives.len(), 1);
        assert_eq!(
            stroke_width(&primitives[0]),
            Some(OutlineStyle::Selected.width())
        );
    }

    #[test]
    fn canvas_port_overlays_use_current_inspection_state_not_cached_position() {
        let mut scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-ports",
                "name": "Canvas port fixture",
                "nodes": [{
                    "id": "n0",
                    "name": "N0",
                    "tier": "core",
                    "status": "up",
                    "layers": ["physical"]
                }],
                "ports": [
                    {"id": "d", "node_id": "n0", "name": "D", "status": "up"},
                    {"id": "b", "node_id": "n0", "name": "B", "status": "up"},
                    {"id": "a", "node_id": "n0", "name": "A", "status": "up"},
                    {"id": "c", "node_id": "n0", "name": "C", "status": "up"}
                ],
                "links": []
            }),
            &[WorldPoint::new(10.0, 20.0)],
        );
        let inspection = projection_for(&scene, 1.5, ProjectionConfig::default());
        let transform = ViewTransform::from_projection(&inspection);
        let center = transform.world_to_logical(scene.node_position(0).expect("node position"));
        let radius = inspection.node_radius_logical();
        let hex_edge_radius = radius * 0.866_025_403_8;

        for (port_id, offset_x, offset_y) in [
            ("a", 0.0, -radius),
            ("b", hex_edge_radius, 0.0),
            ("c", 0.0, radius),
            ("d", -hex_edge_radius, 0.0),
        ] {
            let position = port_overlay_position(&scene, &inspection, transform, port_id, "n0")
                .expect("inspection resolves the current port");
            assert!((position.x - (center.x + offset_x)).abs() < 1.0e-6);
            assert!((position.y - (center.y + offset_y)).abs() < 1.0e-6);
        }

        scene
            .update_positions(&[(0, WorldPoint::new(110.0, 120.0))])
            .expect("node moves");
        let moved_center =
            transform.world_to_logical(scene.node_position(0).expect("moved node position"));
        let moved = port_overlay_position(&scene, &inspection, transform, "a", "n0")
            .expect("moved port resolves");
        assert!((moved.x - moved_center.x).abs() < 1.0e-6);
        assert!((moved.y - (moved_center.y - radius)).abs() < 1.0e-6);

        let detailed = projection_for(&scene, 0.97, ProjectionConfig::default());
        assert!(port_overlay_position(
            &scene,
            &detailed,
            ViewTransform::from_projection(&detailed),
            "a",
            "n0",
        )
        .is_none());

        let hidden_config = ProjectionConfig {
            layers: LayerMask::from_bits(LayerMask::L2_BIT),
            ..ProjectionConfig::default()
        };
        let hidden = projection_for(&scene, 1.5, hidden_config);
        assert!(port_overlay_position(
            &scene,
            &hidden,
            ViewTransform::from_projection(&hidden),
            "a",
            "n0",
        )
        .is_none());
    }

    #[test]
    fn canvas_moving_link_highlights_follow_dragged_geometry_below_drag_order() {
        let scene = Arc::new(scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-moving-highlight",
                "name": "Canvas moving highlight fixture",
                "nodes": [
                    {
                        "id": "n0",
                        "name": "N0",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "n1",
                        "name": "N1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    }
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"}
                ],
                "links": [{
                    "id": "l0",
                    "name": "L0",
                    "layer": "physical",
                    "source_port": "p0",
                    "target_port": "p1",
                    "direction": "both",
                    "status": "up"
                }]
            }),
            &[WorldPoint::new(100.0, 100.0), WorldPoint::new(300.0, 100.0)],
        ));
        let projection = Arc::new(
            Projection::new(
                &scene,
                Camera::new(WorldPoint::new(200.0, 100.0), 1.0).expect("camera builds"),
                Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
                ProjectionConfig {
                    drag_excluded_nodes: vec!["n0".to_owned(), "n1".to_owned()],
                    ..ProjectionConfig::default()
                },
                &|| false,
            )
            .expect("projection builds"),
        );
        let incident = Arc::new(
            IncidentAnalysis::compute(
                &scene,
                IncidentSource::Link("l0".to_owned()),
                2,
                IncidentDirection::Both,
                LayerMask::from_bits(0b111),
            )
            .expect("incident analysis builds"),
        );
        let model = CanvasModel {
            scene: Some(Arc::clone(&scene)),
            projection: Some(Arc::clone(&projection)),
            tiles: Arc::new(Vec::new()),
            labels: None,
            groups: Arc::new(Vec::new()),
            preview: None,
            selection: Selection::Link {
                id: "l0".to_owned(),
            },
            marquee: None,
            hover: Hover::None,
            drag: Some(DragOverlay {
                group_id: None,
                moving_nodes: vec![0, 1],
                moving_links: vec![0],
                delta_world: WorldPoint::new(0.0, 100.0),
            }),
            incident: Some(Arc::clone(&incident)),
            revision: 1,
            projection_generation: 1,
            ready: false,
            keep_redrawing: false,
            simplify_gesture: false,
            pan_tool: false,
            drawn_revision: Arc::new(AtomicU64::new(0)),
            drawn_ready_revision: Arc::new(AtomicU64::new(0)),
            drawn_projection_generation: Arc::new(AtomicU64::new(0)),
        };
        let program = CanvasProgram {
            model: Arc::new(model.clone()),
        };
        let moved_source = incident_source_logical_center(
            scene.as_ref(),
            projection.as_ref(),
            ViewTransform::from_projection(projection.as_ref()),
            incident.as_ref(),
            800.0,
            600.0,
            model.drag.as_ref(),
        )
        .expect("moving incident source stays visible");
        let transform = ViewTransform::from_projection(projection.as_ref());
        let geometry = scene
            .link_geometry_by_id("l0")
            .expect("incident source link geometry exists");
        let original_center =
            incident_focus::visible_polyline_midpoint(&geometry.points, transform, 800.0, 600.0)
                .expect("visible source midpoint exists");
        assert!((moved_source.x - original_center.x).abs() < 1.0e-3);
        assert!((moved_source.y - original_center.y - 100.0).abs() < 1.0e-3);
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let state = CanvasState::default();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 600.0));
        let layers = <CanvasProgram as canvas::Program<crate::app::Message>>::draw(
            &program,
            &state,
            &renderer,
            &iced::Theme::Light,
            bounds,
            mouse::Cursor::Unavailable,
        );

        assert_eq!(layers.len(), 1);
        let primitives = live_primitives(&layers[0]);
        assert!(matches!(
            primitives[0],
            iced_tiny_skia::Primitive::Fill { .. }
        ));
        assert_eq!(stroke_width(&primitives[1]), Some(1.5));
        let drag_bounds = primitives[1].visible_bounds();
        assert!((drag_bounds.y - 400.0).abs() < 1.0e-3);
        assert!((drag_bounds.x - 300.0).abs() < 1.0e-3);
        assert!((drag_bounds.width - 200.0).abs() < 1.0e-3);

        for (offset, expected_width) in [3.6_f32, 8.8, 2.4, 5.6, 3.6].into_iter().enumerate() {
            let highlight = &primitives[offset + 2];
            assert_eq!(stroke_width(highlight), Some(expected_width));
            let bounds = highlight.visible_bounds();
            assert!((bounds.y - 400.0).abs() < 1.0e-3);
            assert!((bounds.x - 300.0).abs() < 1.0e-3);
            assert!((bounds.width - 200.0).abs() < 1.0e-3);
        }
    }

    #[test]
    fn canvas_isolates_high_fanout_drag_geometry_without_reordering_iced_layers() {
        let mut links = (0..24)
            .map(|index| {
                json!({
                    "id": format!("l{index}"),
                    "name": format!("L{index}"),
                    "layer": "physical",
                    "source_port": "p0",
                    "target_port": "p1",
                    "direction": "both",
                    "status": "up"
                })
            })
            .collect::<Vec<_>>();
        links.push(json!({
            "id": "static",
            "name": "Static",
            "layer": "physical",
            "source_port": "p1",
            "target_port": "p2",
            "direction": "both",
            "status": "up"
        }));
        let scene = Arc::new(scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "canvas-high-fanout",
                "name": "Canvas high fanout fixture",
                "nodes": [
                    {
                        "id": "n0",
                        "name": "N0",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "n1",
                        "name": "N1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "n2",
                        "name": "N2",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    }
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"},
                    {"id": "p2", "node_id": "n2", "name": "P2", "status": "up"}
                ],
                "links": links
            }),
            &[
                WorldPoint::new(400.0, 300.0),
                WorldPoint::new(500.0, 300.0),
                WorldPoint::new(650.0, 300.0),
            ],
        ));
        let config = ProjectionConfig {
            drag_excluded_nodes: vec!["n0".to_owned()],
            ..ProjectionConfig::default()
        };
        let projection = Arc::new(
            Projection::new(
                &scene,
                Camera::new(WorldPoint::new(450.0, 300.0), 1.0).expect("camera builds"),
                Viewport::new(800.0, 600.0, 2.0).expect("viewport builds"),
                config,
                &|| false,
            )
            .expect("projection builds"),
        );
        let incident = Arc::new(
            IncidentAnalysis::compute(
                &scene,
                IncidentSource::Link("static".to_owned()),
                2,
                IncidentDirection::Both,
                LayerMask::from_bits(0b111),
            )
            .expect("incident analysis builds"),
        );
        let model = CanvasModel {
            scene: Some(Arc::clone(&scene)),
            projection: Some(Arc::clone(&projection)),
            tiles: Arc::new(Vec::new()),
            labels: None,
            groups: Arc::new(Vec::new()),
            preview: None,
            selection: Selection::Link {
                id: "static".to_owned(),
            },
            marquee: None,
            hover: Hover::None,
            drag: Some(DragOverlay {
                group_id: None,
                moving_nodes: vec![0],
                moving_links: (0..24).collect(),
                delta_world: WorldPoint::new(12.0, -6.0),
            }),
            incident: Some(incident),
            revision: 1,
            projection_generation: 1,
            ready: false,
            keep_redrawing: false,
            simplify_gesture: true,
            pan_tool: false,
            drawn_revision: Arc::new(AtomicU64::new(0)),
            drawn_ready_revision: Arc::new(AtomicU64::new(0)),
            drawn_projection_generation: Arc::new(AtomicU64::new(0)),
        };
        let program = CanvasProgram {
            model: Arc::new(model),
        };
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let state = CanvasState::default();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 600.0));
        let layers = <CanvasProgram as canvas::Program<crate::app::Message>>::draw(
            &program,
            &state,
            &renderer,
            &iced::Theme::Light,
            bounds,
            mouse::Cursor::Unavailable,
        );

        assert_eq!(layers.len(), 3);
        let underlay = live_primitives(&layers[0]);
        assert_eq!(underlay.len(), 1);
        assert!(matches!(
            underlay[0],
            iced_tiny_skia::Primitive::Fill { .. }
        ));

        let drag_layer = live_primitives(&layers[1]);
        assert!(!drag_layer.is_empty());
        assert!(drag_layer.iter().all(|primitive| matches!(
            primitive,
            iced_tiny_skia::Primitive::Fill { paint, .. } if !paint.anti_alias
        )));

        let overlay_layer = live_primitives(&layers[2]);
        assert!(overlay_layer.iter().any(|primitive| matches!(
            primitive,
            iced_tiny_skia::Primitive::Stroke { paint, .. } if paint.anti_alias
        )));
        assert!(overlay_layer.iter().any(|primitive| matches!(
            primitive,
            iced_tiny_skia::Primitive::Fill { paint, .. } if paint.anti_alias
        )));

        let mut ended_model = (*program.model).clone();
        ended_model.drag = None;
        let ended_program = CanvasProgram {
            model: Arc::new(ended_model),
        };
        let ended_layers = <CanvasProgram as canvas::Program<crate::app::Message>>::draw(
            &ended_program,
            &state,
            &renderer,
            &iced::Theme::Light,
            bounds,
            mouse::Cursor::Unavailable,
        );
        assert_eq!(ended_layers.len(), 1);
    }

    #[test]
    fn pan_tool_uses_grab_cursor_even_over_an_interactive_node() {
        let mut model = CanvasModel::empty(
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicU64::new(0)),
        );
        model.hover = Hover::Node {
            id: "n0".to_owned(),
        };
        let select_program = CanvasProgram {
            model: Arc::new(model.clone()),
        };
        let mut pan_model = model;
        pan_model.pan_tool = true;
        let pan_program = CanvasProgram {
            model: Arc::new(pan_model),
        };
        let state = CanvasState::default();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(200.0, 120.0));
        let cursor = mouse::Cursor::Available(Point::new(50.0, 50.0));

        let select_interaction =
            <CanvasProgram as canvas::Program<crate::app::Message>>::mouse_interaction(
                &select_program,
                &state,
                bounds,
                cursor,
            );
        let pan_interaction =
            <CanvasProgram as canvas::Program<crate::app::Message>>::mouse_interaction(
                &pan_program,
                &state,
                bounds,
                cursor,
            );

        assert_eq!(select_interaction, mouse::Interaction::Pointer);
        assert_eq!(pan_interaction, mouse::Interaction::Grab);
    }

    #[test]
    fn preview_tile_bounds_round_shared_device_pixel_edges() {
        let expected_x = [44, 364, 684, 1004];
        let expected_y = [-178, 142, 462, 782];

        for dpi in [1.0_f64, 2.0_f64] {
            let transform = PreviewTransform {
                scale: 1.250_000_000_000_000_2,
                translate_x: 44.0 / dpi,
                translate_y: -178.0 / dpi,
            };
            let tile_size = 256.0 / dpi;
            let tiles: Vec<Vec<Rectangle>> = (0..4)
                .map(|row| {
                    (0..4)
                        .map(|column| {
                            snap_preview_tile_bounds(
                                LogicalRect::new(
                                    column as f64 * tile_size,
                                    row as f64 * tile_size,
                                    tile_size,
                                    tile_size,
                                ),
                                transform,
                                dpi,
                            )
                        })
                        .collect()
                })
                .collect();

            for (column, expected) in expected_x.into_iter().enumerate() {
                let tile = tiles[0][column];
                assert_eq!((f64::from(tile.x) * dpi).round() as i32, expected);
                assert_eq!(
                    ((f64::from(tile.x) + f64::from(tile.width)) * dpi).round() as i32,
                    expected + 320
                );
            }

            for (row, expected) in expected_y.into_iter().enumerate() {
                let tile = tiles[row][0];
                assert_eq!((f64::from(tile.y) * dpi).round() as i32, expected);
                assert_eq!(
                    ((f64::from(tile.y) + f64::from(tile.height)) * dpi).round() as i32,
                    expected + 320
                );
            }
        }

        for dpi in [1.0_f64, 2.0_f64] {
            let transform = PreviewTransform {
                scale: 1.37,
                translate_x: 12.345_67,
                translate_y: -20.678_9,
            };
            let tile_size = 256.0 / dpi;

            for column in -2..8 {
                let left = snap_preview_tile_bounds(
                    LogicalRect::new(column as f64 * tile_size, 0.0, tile_size, tile_size),
                    transform,
                    dpi,
                );
                let right = snap_preview_tile_bounds(
                    LogicalRect::new((column + 1) as f64 * tile_size, 0.0, tile_size, tile_size),
                    transform,
                    dpi,
                );
                let shared_left_edge = (f64::from(left.x) + f64::from(left.width)) * dpi;
                let shared_right_edge = f64::from(right.x) * dpi;

                assert_eq!(shared_left_edge.round(), shared_right_edge.round());
                assert!((shared_left_edge - shared_right_edge).abs() < 1.0e-3);
            }
        }

        let negative_half = snap_preview_tile_bounds(
            LogicalRect::new(0.0, 0.0, 256.0, 256.0),
            PreviewTransform {
                scale: 1.0,
                translate_x: -178.5,
                translate_y: 0.0,
            },
            1.0,
        );
        assert_eq!(negative_half.x, -179.0);
    }
}
