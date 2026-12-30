use std::time::{Duration, Instant};

use iced::keyboard;
use topo_render::{AggregatePick, Camera, LogicalPoint};

use crate::analysis::LayoutMode;
use crate::canvas::Selection;

use super::{selection, AppState, NoticeTone, TemporaryReturnKind, WorkbenchNotice};

const AGGREGATE_DOUBLE_CLICK_TIMEOUT: Duration = Duration::from_millis(500);
const AGGREGATE_DOUBLE_CLICK_SLOP_LOGICAL: f64 = 6.0;

#[derive(Clone, Debug, PartialEq)]
struct AggregateProxy {
    key: String,
    member_count: usize,
    center_world: topo_core::Point,
}

impl AggregateProxy {
    fn from_pick(aggregate: &AggregatePick) -> Self {
        Self {
            key: aggregate.key.clone(),
            member_count: aggregate.member_ids.len(),
            center_world: aggregate.center_world,
        }
    }

    fn matches_selection(&self, selection: &Selection) -> bool {
        matches!(
            selection,
            Selection::Aggregate {
                key,
                member_ids,
                center_world,
            } if key == &self.key
                && member_ids.len() == self.member_count
                && *center_world == self.center_world
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct AggregateViewToken {
    session_id: u64,
    document_generation: u64,
    edit_version: u64,
    view_generation: u64,
    projection_generation: u64,
    layout_mode: LayoutMode,
    camera: Camera,
}

#[derive(Clone, Debug)]
struct AggregatePress {
    proxy: AggregateProxy,
    press_pointer: LogicalPoint,
    started_at: Instant,
    view: AggregateViewToken,
}

#[derive(Clone, Debug)]
struct AggregateClick {
    proxy: AggregateProxy,
    press_pointer: LogicalPoint,
    release_pointer: LogicalPoint,
    started_at: Instant,
    view: AggregateViewToken,
}

#[derive(Default)]
pub(super) struct AggregateClickTracker {
    press: Option<AggregatePress>,
    last_click: Option<AggregateClick>,
}

impl AggregateClickTracker {
    fn cancel(&mut self) {
        self.press = None;
        self.last_click = None;
    }

    pub(super) fn cancel_if_pressed_away(&mut self, pointer: LogicalPoint) {
        if self.press.as_ref().is_some_and(|press| {
            logical_distance(pointer, press.press_pointer) > AGGREGATE_DOUBLE_CLICK_SLOP_LOGICAL
        }) {
            self.cancel();
        }
    }

    fn note_press(&mut self, press: AggregatePress, now: Instant) {
        if self.last_click.as_ref().is_some_and(|click| {
            now.saturating_duration_since(click.started_at) > AGGREGATE_DOUBLE_CLICK_TIMEOUT
        }) {
            self.last_click = None;
        }
        self.press = Some(press);
    }

    fn finish_release(
        &mut self,
        selection: &Selection,
        modifiers: keyboard::Modifiers,
        view: Option<AggregateViewToken>,
        pointer: LogicalPoint,
        now: Instant,
    ) -> Option<bool> {
        let press = self.press.take()?;
        let valid = view == Some(press.view)
            && modifiers.is_empty()
            && logical_distance(pointer, press.press_pointer)
                <= AGGREGATE_DOUBLE_CLICK_SLOP_LOGICAL
            && now.saturating_duration_since(press.started_at) <= AGGREGATE_DOUBLE_CLICK_TIMEOUT
            && press.proxy.matches_selection(selection);
        if !valid {
            self.last_click = None;
            return None;
        }

        let completed = AggregateClick {
            proxy: press.proxy,
            press_pointer: press.press_pointer,
            release_pointer: pointer,
            started_at: press.started_at,
            view: press.view,
        };
        let double_click = self.last_click.take().is_some_and(|previous| {
            previous.view == completed.view
                && previous.proxy == completed.proxy
                && now.saturating_duration_since(previous.started_at)
                    <= AGGREGATE_DOUBLE_CLICK_TIMEOUT
                && logical_distance(previous.press_pointer, completed.press_pointer)
                    <= AGGREGATE_DOUBLE_CLICK_SLOP_LOGICAL
                && logical_distance(previous.release_pointer, completed.release_pointer)
                    <= AGGREGATE_DOUBLE_CLICK_SLOP_LOGICAL
        });
        if double_click {
            return Some(true);
        }

        self.last_click = Some(completed);
        Some(false)
    }
}

fn logical_distance(left: LogicalPoint, right: LogicalPoint) -> f64 {
    let dx = left.x - right.x;
    let dy = left.y - right.y;
    (dx * dx + dy * dy).sqrt()
}

impl AppState {
    pub(super) fn cancel_aggregate_click(&mut self) {
        self.aggregate_click_tracker.cancel();
    }

    pub(super) fn record_aggregate_click_press(
        &mut self,
        pointer: LogicalPoint,
        aggregate: &AggregatePick,
        now: Instant,
    ) {
        let view = self.aggregate_view_token();
        if view.is_none()
            || self.bench.is_some()
            || self.loading
            || self.load_error.is_some()
            || !self.modifiers.is_empty()
        {
            self.cancel_aggregate_click();
            return;
        }
        self.aggregate_click_tracker.note_press(
            AggregatePress {
                proxy: AggregateProxy::from_pick(aggregate),
                press_pointer: pointer,
                started_at: now,
                view: view.expect("aggregate view token checked above"),
            },
            now,
        );
    }

    pub(super) fn finish_aggregate_click_release(
        &mut self,
        pointer: LogicalPoint,
        now: Instant,
    ) -> bool {
        if self.bench.is_some() || self.loading || self.load_error.is_some() {
            self.cancel_aggregate_click();
            return false;
        }
        let view = self.aggregate_view_token();
        match self.aggregate_click_tracker.finish_release(
            &self.selection,
            self.modifiers,
            view,
            pointer,
            now,
        ) {
            None => false,
            Some(should_zoom) => {
                if should_zoom {
                    self.zoom_selected_aggregate();
                }
                true
            }
        }
    }

    fn aggregate_view_token(&self) -> Option<AggregateViewToken> {
        self.scene.as_ref()?;
        self.projection.as_ref()?;
        Some(AggregateViewToken {
            session_id: self.session_id,
            document_generation: self.document_generation,
            edit_version: self.edit_version,
            view_generation: self.view_generation,
            projection_generation: self.projection_generation,
            layout_mode: self.layout_mode,
            camera: self.camera?,
        })
    }

    pub(super) fn zoom_selected_aggregate(&mut self) -> bool {
        let member_count = match &self.selection {
            Selection::Aggregate { member_ids, .. } => member_ids.len(),
            _ => return false,
        };
        let Some(current_camera) = self.camera else {
            self.aggregate_zoom_unavailable();
            return false;
        };
        let Some(target_camera) = self.selection_fit_camera() else {
            self.aggregate_zoom_unavailable();
            return false;
        };
        if target_camera.zoom <= current_camera.zoom + f64::EPSILON {
            self.notice = Some(WorkbenchNotice {
                text: "当前镜头已覆盖该聚合范围，无法继续放大".to_owned(),
                tone: NoticeTone::Neutral,
            });
            return false;
        }

        let previous = self.capture_reveal_return(TemporaryReturnKind::AggregateDrill);
        let Selection::Aggregate { member_ids, .. } =
            std::mem::replace(&mut self.selection, Selection::None)
        else {
            unreachable!("aggregate selection checked above")
        };
        self.replace_selection(selection::selection_from_node_ids(member_ids));
        self.apply_selection_fit_camera(target_camera);
        self.push_temporary_return(previous);
        self.notice = Some(WorkbenchNotice {
            text: format!("已放大到 {} 个聚合网元 · Esc 返回聚合详情", member_count),
            tone: NoticeTone::Success,
        });
        true
    }

    fn aggregate_zoom_unavailable(&mut self) {
        self.notice = Some(WorkbenchNotice {
            text: "当前视图无法放大该聚合".to_owned(),
            tone: NoticeTone::Neutral,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::AGGREGATE_DOUBLE_CLICK_TIMEOUT;
    use crate::analysis::{FocusTarget, LayoutMode, ViewMode};
    use crate::app::workbench::CanvasTool;
    use crate::app::{
        assert_representative_geometry_returns, boot, seed_representative_geometry_returns, update,
        AppState, BenchController, Message, NavigationCategory, NoticeTone, PanelPage, RightTab,
        SceneOrigin, TemporaryReturnKind, MAX_TEMPORARY_RETURNS,
    };
    use crate::canvas::{CanvasEvent, CanvasProgram, CanvasState, Selection};
    use crate::cli::{BenchCli, BenchMode, CliOptions};
    use crate::pipeline::{
        load_builtin, load_demo, load_pipeline_cancellable, load_sample, BuiltinNetwork,
        LoadedScene,
    };
    use iced::widget::canvas;
    use iced::{keyboard, mouse, window, Point, Rectangle, Size};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use topo_core::Point as WorldPoint;
    use topo_render::{pick_at_default, Camera, LogicalPoint, PickHit};

    #[derive(Clone)]
    struct AggregateTarget {
        point: LogicalPoint,
        key: String,
        member_ids: Vec<String>,
    }

    fn app_state_for(loaded: LoadedScene, origin: Option<SceneOrigin>) -> AppState {
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        state.canvas_logical_size = Some(Size::new(800.0, 600.0));
        state.content_logical_size = Size::new(1_440.0, 900.0);
        state.dpi_scale = 1.0;
        state.accept_normal_loaded(loaded, origin);
        state.loading = false;
        state.load_cancel = None;
        state.tile_pool.cancel_all();
        state
    }

    fn demo_state() -> AppState {
        app_state_for(
            load_demo().expect("demo fixture should load"),
            Some(SceneOrigin::Builtin(BuiltinNetwork::Campus)),
        )
    }

    fn branch_ha_state() -> AppState {
        app_state_for(
            load_builtin(BuiltinNetwork::BranchHa).expect("branch HA fixture should load"),
            Some(SceneOrigin::Builtin(BuiltinNetwork::BranchHa)),
        )
    }

    fn set_overview_camera(state: &mut AppState, zoom: f64) {
        let center = state
            .scene
            .as_ref()
            .expect("scene should exist")
            .bounds()
            .center();
        state.camera = Some(Camera::new(center, zoom).expect("zoom should be valid"));
        state.view_generation = state.view_generation.wrapping_add(1).max(1);
        let _ = state.discard_pointer_interaction();
        state.rebuild_projection(state.base_projection_config(), None);
        state.tile_pool.cancel_all();
    }

    fn set_overview(state: &mut AppState, zoom: f64) {
        set_overview_camera(state, zoom);
        state.clear_selection();
        state.clear_temporary_returns();
    }

    fn visible_aggregate_targets(state: &AppState, limit: usize) -> Vec<AggregateTarget> {
        let Some(scene) = state.scene.as_ref() else {
            return Vec::new();
        };
        let Some(projection) = state.projection.as_ref() else {
            return Vec::new();
        };
        let Ok(Some(view)) = projection.aggregate_view(scene, &|| false) else {
            return Vec::new();
        };
        let size = projection.viewport().logical_size();
        let mut targets = Vec::new();
        for representation in view.aggregate_points() {
            let point = projection.world_to_logical(representation.center_world);
            if point.x < 0.0 || point.y < 0.0 || point.x > size.width || point.y > size.height {
                continue;
            }
            let Some(PickHit::Aggregate(pick)) = pick_at_default(scene, projection, point) else {
                continue;
            };
            if pick.key != representation.key {
                continue;
            }
            targets.push(AggregateTarget {
                point,
                key: pick.key,
                member_ids: pick.member_ids,
            });
            if targets.len() >= limit {
                break;
            }
        }
        targets
    }

    fn demo_target(state: &mut AppState, minimum_members: usize) -> AggregateTarget {
        for zoom in [0.24, 0.2, 0.15, 0.1, 0.05, 0.02] {
            set_overview(state, zoom);
            let targets = visible_aggregate_targets(state, 64);
            if let Some(target) = targets
                .into_iter()
                .filter(|target| target.member_ids.len() >= minimum_members)
                .max_by_key(|target| target.member_ids.len())
            {
                return target;
            }
        }
        panic!("demo overview should contain an aggregate");
    }

    fn demo_targets(state: &mut AppState, required: usize) -> Vec<AggregateTarget> {
        for zoom in [0.24, 0.2, 0.15, 0.1, 0.05, 0.02] {
            set_overview(state, zoom);
            let targets = visible_aggregate_targets(state, required);
            if targets.len() >= required {
                return targets;
            }
        }
        panic!("demo overview should contain at least {required} visible aggregates");
    }

    fn send_canvas(state: &mut AppState, event: CanvasEvent) {
        let _ = update(state, Message::CanvasEvent(event));
    }

    fn send_canvas_mouse(
        state: &mut AppState,
        canvas_state: &mut CanvasState,
        event: mouse::Event,
        cursor: mouse::Cursor,
    ) -> Option<CanvasEvent> {
        let program = CanvasProgram {
            model: Arc::clone(&state.model),
        };
        let action = <CanvasProgram as canvas::Program<Message>>::update(
            &program,
            canvas_state,
            &canvas::Event::Mouse(event),
            Rectangle::new(Point::ORIGIN, Size::new(800.0, 600.0)),
            cursor,
        )?;
        let (message, _, _) = action.into_inner();
        let message = message?;
        let event = match &message {
            Message::CanvasEvent(event) => event.clone(),
            _ => return None,
        };
        let _ = update(state, message);
        Some(event)
    }

    fn near_edge_aggregate() -> (AppState, AggregateTarget) {
        let mut state = demo_state();
        let mut target = demo_target(&mut state, 2);
        let projection = state.projection.as_ref().expect("projection should exist");
        let viewport = projection.viewport().logical_size();
        let zoom = projection.camera().zoom;
        let world = projection.logical_to_world(target.point);
        let edge = LogicalPoint::new(viewport.width - 3.0, viewport.height * 0.5);
        let camera_center = WorldPoint::new(
            world.x - (edge.x - viewport.width * 0.5) / zoom,
            world.y - (edge.y - viewport.height * 0.5) / zoom,
        );
        state.camera = Some(Camera::new(camera_center, zoom).expect("camera should build"));
        state.view_generation = state.view_generation.wrapping_add(1).max(1);
        state.rebuild_projection(state.base_projection_config(), None);
        state.tile_pool.cancel_all();
        target.point = edge;
        assert!(matches!(
            pick_at_default(
                state.scene.as_ref().expect("scene should exist"),
                state.projection.as_ref().expect("projection should exist"),
                target.point,
            ),
            Some(PickHit::Aggregate(pick)) if pick.key == target.key
        ));
        (state, target)
    }

    fn primed_edge_double_click() -> (AppState, CanvasState, LogicalPoint, Camera) {
        let (mut state, target) = near_edge_aggregate();
        let mut canvas_state = CanvasState::default();
        let point = Point::new(target.point.x as f32, target.point.y as f32);
        for event in [
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ] {
            send_canvas_mouse(
                &mut state,
                &mut canvas_state,
                event,
                mouse::Cursor::Available(point),
            );
        }
        assert!(state.aggregate_click_tracker.last_click.is_some());
        let camera = state.camera.expect("camera should exist");
        (state, canvas_state, target.point, camera)
    }

    fn assert_no_aggregate_drill(state: &AppState, camera: Camera) {
        assert_eq!(state.camera, Some(camera));
        assert!(state.temporary_returns.is_empty());
        assert!(state.aggregate_click_tracker.press.is_none());
        assert!(state.aggregate_click_tracker.last_click.is_none());
    }

    fn key_press_with_modifiers(
        key: keyboard::Key,
        physical_key: keyboard::key::Physical,
        modifiers: keyboard::Modifiers,
    ) -> keyboard::Event {
        keyboard::Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key,
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }
    }

    fn key_press(key: keyboard::Key, physical_key: keyboard::key::Physical) -> keyboard::Event {
        key_press_with_modifiers(key, physical_key, keyboard::Modifiers::empty())
    }

    fn send_escape(state: &mut AppState) {
        let _ = update(
            state,
            Message::Keyboard(key_press(
                keyboard::Key::Named(keyboard::key::Named::Escape),
                keyboard::key::Physical::Code(keyboard::key::Code::Escape),
            )),
        );
    }

    fn send_undo_shortcut(state: &mut AppState) {
        let _ = update(
            state,
            Message::Keyboard(key_press_with_modifiers(
                keyboard::Key::Character("z".into()),
                keyboard::key::Physical::Code(keyboard::key::Code::KeyZ),
                keyboard::Modifiers::COMMAND,
            )),
        );
    }

    fn send_redo_shortcut(state: &mut AppState) {
        let _ = update(
            state,
            Message::Keyboard(key_press_with_modifiers(
                keyboard::Key::Character("Z".into()),
                keyboard::key::Physical::Code(keyboard::key::Code::KeyZ),
                keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT,
            )),
        );
    }

    fn push_stale_aggregate_return_stack(state: &mut AppState) -> (Selection, Camera, usize) {
        let target = demo_target(state, 2);
        for kind in [
            TemporaryReturnKind::IncidentHop,
            TemporaryReturnKind::Locate,
            TemporaryReturnKind::Navigation,
        ] {
            let previous = state.capture_reveal_return(kind);
            state.push_temporary_return(previous);
        }

        let camera = state.camera.expect("camera should exist");
        click(state, target.point);
        let selection = state.selection.clone();
        assert!(matches!(selection, Selection::Aggregate { .. }));
        let _ = update(state, Message::SelectPage(PanelPage::AggregateMembers, 1));
        let _ = update(state, Message::FitSelection);
        assert_eq!(state.temporary_returns.len(), 4);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::AggregateDrill)
        );
        (selection, camera, 1)
    }

    fn visible_alignment_pair(state: &AppState) -> [String; 2] {
        let scene = state.scene.as_ref().expect("scene should exist");
        let projection = state.projection.as_ref().expect("projection should exist");
        let nodes = scene
            .snapshot()
            .nodes
            .iter()
            .filter_map(|node| {
                let index = scene.node_index(&node.id)?;
                if !projection.node_draw_visible(index) {
                    return None;
                }
                Some((node.id.clone(), scene.node_bounds(index)?.center()))
            })
            .collect::<Vec<_>>();
        for (offset, (left_id, left)) in nodes.iter().enumerate() {
            for (right_id, right) in &nodes[offset + 1..] {
                if left.x != right.x && left.y != right.y {
                    return [left_id.clone(), right_id.clone()];
                }
            }
        }
        panic!("demo should contain two visible nodes with distinct centers");
    }

    fn prime_pending_aggregate_click_chain(state: &mut AppState) -> Camera {
        set_overview_camera(state, 0.02);
        let target = visible_aggregate_targets(state, 1)
            .into_iter()
            .next()
            .expect("overview should expose an aggregate");
        click(state, target.point);
        send_canvas(
            state,
            CanvasEvent::ButtonPressed {
                button: mouse::Button::Left,
                x: target.point.x,
                y: target.point.y,
            },
        );
        assert!(matches!(state.selection, Selection::Aggregate { .. }));
        assert!(state.aggregate_click_tracker.last_click.is_some());
        assert!(state.aggregate_click_tracker.press.is_some());
        state.camera.expect("camera should exist")
    }

    fn hidden_role_bucket_index(state: &AppState) -> usize {
        let snapshot = state.scene.as_ref().expect("scene should exist").snapshot();
        let l3 = ViewMode::L3.layer_mask();
        state
            .summary
            .as_ref()
            .expect("summary should exist")
            .datacom
            .roles
            .iter()
            .position(|bucket| {
                bucket.nodes.iter().any(|index| {
                    snapshot
                        .nodes
                        .get(*index as usize)
                        .is_some_and(|node| node.layers.bits() & l3.bits() == 0)
                })
            })
            .expect("fixture should have a role hidden by the L3 filter")
    }

    fn click(state: &mut AppState, point: LogicalPoint) {
        send_canvas(
            state,
            CanvasEvent::ButtonPressed {
                button: mouse::Button::Left,
                x: point.x,
                y: point.y,
            },
        );
        send_canvas(
            state,
            CanvasEvent::ButtonReleased {
                button: mouse::Button::Left,
                x: point.x,
                y: point.y,
            },
        );
    }

    fn selected_ids(selection: &Selection) -> Vec<&str> {
        match selection {
            Selection::Node { id } => vec![id.as_str()],
            Selection::Nodes { ids } => ids.iter().map(String::as_str).collect(),
            Selection::Aggregate { member_ids, .. } | Selection::Group { member_ids, .. } => {
                member_ids.iter().map(String::as_str).collect()
            }
            Selection::None | Selection::Link { .. } | Selection::Port { .. } => Vec::new(),
        }
    }

    fn assert_single_aggregate_click_does_not_zoom(state: &mut AppState, target: &AggregateTarget) {
        let camera = state.camera;
        let returns = state.temporary_returns.len();
        click(state, target.point);
        assert_eq!(state.camera, camera);
        assert_eq!(state.temporary_returns.len(), returns);
    }

    #[test]
    fn real_pointer_double_click_zooms_members_and_restore_keeps_page_camera_and_panels() {
        let mut state = demo_state();
        let target = demo_target(&mut state, 7);
        click(&mut state, target.point);
        let Selection::Aggregate {
            key, member_ids, ..
        } = state.selection.clone()
        else {
            panic!("first click should select the aggregate");
        };
        assert_eq!(key, target.key);
        assert_eq!(member_ids, target.member_ids);

        let _ = update(
            &mut state,
            Message::SelectPage(PanelPage::AggregateMembers, 1),
        );
        state.left_panel_open = false;
        state.right_tab = RightTab::Details;
        state.workbench.set_group_tree_scroll_y(37.0);
        let before_selection = state.selection.clone();
        let before_camera = state.camera.expect("camera should exist");
        let before_page = state.workbench.page(PanelPage::AggregateMembers);
        assert_eq!(before_page, 1);

        click(&mut state, target.point);
        send_canvas(
            &mut state,
            CanvasEvent::PointerMoved {
                x: target.point.x + 1.0,
                y: target.point.y + 1.0,
            },
        );
        let _ = update(&mut state, Message::Frame(Instant::now()));
        let _ = update(&mut state, Message::Tick(Instant::now()));
        click(
            &mut state,
            LogicalPoint::new(target.point.x + 2.0, target.point.y + 2.0),
        );

        assert!(state.camera.expect("camera should exist").zoom > before_camera.zoom);
        assert_eq!(
            selected_ids(&state.selection)
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
            target.member_ids
        );
        assert_eq!(state.temporary_returns.len(), 1);

        let _ = update(&mut state, Message::ToggleLeftPanel);
        let _ = update(&mut state, Message::SelectRightTab(RightTab::Relations));
        assert_eq!(state.temporary_returns.len(), 1);
        let _ = state.handle_escape();
        assert_eq!(state.selection, before_selection);
        assert_eq!(state.camera, Some(before_camera));
        assert_eq!(
            state.workbench.page(PanelPage::AggregateMembers),
            before_page
        );
        assert_eq!(
            state.workbench.group_tree_scroll_y(),
            37.0,
            "unrelated panel scroll state should survive restore"
        );
        assert!(!state.left_panel_open);
        assert_eq!(state.right_tab, RightTab::Details);
        assert!(state.temporary_returns.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn fit_selection_drills_and_clickable_return_restores_the_aggregate_detail() {
        let mut state = demo_state();
        let target = demo_target(&mut state, 2);
        click(&mut state, target.point);
        let _ = update(
            &mut state,
            Message::SelectPage(PanelPage::AggregateMembers, 1),
        );
        let before_selection = state.selection.clone();
        let before_camera = state.camera;
        let before_page = state.workbench.page(PanelPage::AggregateMembers);
        assert!(state.temporary_returns.is_empty());

        let _ = update(&mut state, Message::FitSelection);
        assert!(state.camera.expect("camera should exist").zoom > before_camera.unwrap().zoom);
        assert_eq!(
            selected_ids(&state.selection)
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
            target.member_ids
        );
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::AggregateDrill)
        );

        let _ = update(&mut state, Message::ReturnFromLocate);
        assert_eq!(state.selection, before_selection);
        assert_eq!(state.camera, before_camera);
        assert_eq!(
            state.workbench.page(PanelPage::AggregateMembers),
            before_page
        );
        assert!(state.temporary_returns.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn keyboard_f_drills_and_pushes_one_aggregate_return() {
        let mut state = demo_state();
        let target = demo_target(&mut state, 2);
        click(&mut state, target.point);
        let before_camera = state.camera.expect("camera should exist");

        let _ = update(
            &mut state,
            Message::Keyboard(key_press(
                keyboard::Key::Character("f".into()),
                keyboard::key::Physical::Code(keyboard::key::Code::KeyF),
            )),
        );

        assert!(state.camera.expect("camera should exist").zoom > before_camera.zoom);
        assert_eq!(
            selected_ids(&state.selection)
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
            target.member_ids
        );
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::AggregateDrill)
        );
        state.tile_pool.cancel_all();
    }

    #[test]
    fn temporary_returns_are_bounded() {
        let mut state = demo_state();
        for kind in [
            TemporaryReturnKind::Locate,
            TemporaryReturnKind::Navigation,
            TemporaryReturnKind::IncidentHop,
            TemporaryReturnKind::AggregateDrill,
        ] {
            for _ in 0..MAX_TEMPORARY_RETURNS + 3 {
                let previous = state.capture_reveal_return(kind);
                state.push_temporary_return(previous);
            }
        }
        assert_eq!(state.temporary_returns.len(), MAX_TEMPORARY_RETURNS);
        assert!(state
            .temporary_returns
            .iter()
            .all(|previous| previous.kind == TemporaryReturnKind::AggregateDrill));
    }

    #[test]
    fn parent_drill_keeps_all_members_and_can_drill_a_remaining_child_proxy() {
        let mut state = demo_state();
        set_overview(&mut state, 0.02);
        let parent = visible_aggregate_targets(&state, 64)
            .into_iter()
            .max_by_key(|target| target.member_ids.len())
            .expect("zoomed-out demo should contain an aggregate");
        let initial_camera = state.camera;
        let parent_center = state
            .projection
            .as_ref()
            .expect("projection should exist")
            .logical_to_world(parent.point);
        click(&mut state, parent.point);
        click(&mut state, parent.point);
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(selected_ids(&state.selection), parent.member_ids);

        let mut child = None;
        for zoom in [0.24, 0.2, 0.15, 0.1, 0.05] {
            state.camera = Some(Camera::new(parent_center, zoom).expect("overview zoom is valid"));
            state.view_generation = state.view_generation.wrapping_add(1).max(1);
            state.rebuild_projection(state.base_projection_config(), None);
            state.tile_pool.cancel_all();
            assert_eq!(
                selected_ids(&state.selection)
                    .into_iter()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
                parent.member_ids,
                "changing to an overview with child proxies must keep all parent members selected"
            );
            child = visible_aggregate_targets(&state, 64)
                .into_iter()
                .find(|candidate| {
                    candidate.member_ids.len() < parent.member_ids.len()
                        && candidate
                            .member_ids
                            .iter()
                            .all(|id| parent.member_ids.contains(id))
                });
            if child.is_some() {
                break;
            }
        }
        let child = child.expect("parent aggregate should contain a visible child proxy");
        let before_child_zoom = state.camera.expect("camera should exist").zoom;
        click(&mut state, child.point);
        click(&mut state, child.point);
        assert_eq!(state.temporary_returns.len(), 2);
        assert!(state.camera.expect("camera should exist").zoom > before_child_zoom);
        assert_eq!(
            selected_ids(&state.selection)
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
            child.member_ids
        );

        let _ = state.handle_escape();
        assert_eq!(state.temporary_returns.len(), 1);
        assert!(matches!(state.selection, Selection::Aggregate { .. }));
        let _ = state.handle_escape();
        assert!(state.temporary_returns.is_empty());
        assert!(matches!(state.selection, Selection::Aggregate { .. }));
        assert_eq!(state.camera, initial_camera);
        state.tile_pool.cancel_all();
    }

    #[test]
    fn different_proxy_jitter_timeout_modifiers_and_cancel_never_drill() {
        let mut state = demo_state();
        let targets = demo_targets(&mut state, 2);
        let first = targets[0].clone();
        let second = targets[1].clone();
        let initial_camera = state.camera;

        click(&mut state, first.point);
        click(&mut state, second.point);
        assert_eq!(state.camera, initial_camera);
        assert!(state.temporary_returns.is_empty());

        set_overview(&mut state, 0.02);
        let target = demo_target(&mut state, 2);
        let initial_camera = state.camera;
        click(&mut state, target.point);
        click(
            &mut state,
            LogicalPoint::new(target.point.x + 8.0, target.point.y),
        );
        assert_eq!(state.camera, initial_camera);
        assert!(state.temporary_returns.is_empty());

        set_overview(&mut state, 0.02);
        let target = demo_target(&mut state, 2);
        click(&mut state, target.point);
        state
            .aggregate_click_tracker
            .last_click
            .as_mut()
            .expect("first click should be pending")
            .started_at =
            Instant::now() - AGGREGATE_DOUBLE_CLICK_TIMEOUT - Duration::from_millis(1);
        click(&mut state, target.point);
        assert_eq!(state.camera, initial_camera);
        assert!(state.temporary_returns.is_empty());

        for modifier in [
            keyboard::Modifiers::SHIFT,
            keyboard::Modifiers::ALT,
            keyboard::Modifiers::CTRL,
            keyboard::Modifiers::LOGO,
        ] {
            set_overview(&mut state, 0.02);
            let target = demo_target(&mut state, 2);
            let camera = state.camera;
            state.modifiers = modifier;
            click(&mut state, target.point);
            click(&mut state, target.point);
            assert_eq!(state.camera, camera);
            assert!(state.temporary_returns.is_empty());
        }
        state.modifiers = keyboard::Modifiers::empty();

        set_overview(&mut state, 0.02);
        let target = demo_target(&mut state, 2);
        let camera = state.camera;
        click(&mut state, target.point);
        let _ = state.handle_escape();
        assert_single_aggregate_click_does_not_zoom(&mut state, &target);
        assert_eq!(state.camera, camera);
        assert!(state.temporary_returns.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn pan_unfocus_pan_tool_benchmark_and_view_changes_break_the_click_pair() {
        let mut state = demo_state();
        let target = demo_target(&mut state, 2);

        click(&mut state, target.point);
        send_canvas(
            &mut state,
            CanvasEvent::ButtonPressed {
                button: mouse::Button::Middle,
                x: target.point.x,
                y: target.point.y,
            },
        );
        send_canvas(
            &mut state,
            CanvasEvent::PointerMoved {
                x: target.point.x + 12.0,
                y: target.point.y,
            },
        );
        send_canvas(
            &mut state,
            CanvasEvent::ButtonReleased {
                button: mouse::Button::Middle,
                x: target.point.x + 12.0,
                y: target.point.y,
            },
        );
        assert!(state.temporary_returns.is_empty());
        assert!(state.aggregate_click_tracker.last_click.is_none());

        set_overview(&mut state, 0.02);
        let target = demo_target(&mut state, 2);
        click(&mut state, target.point);
        let _ = update(
            &mut state,
            Message::WindowEvent(window::Id::unique(), window::Event::Unfocused),
        );
        assert_single_aggregate_click_does_not_zoom(&mut state, &target);
        assert!(state.temporary_returns.is_empty());

        set_overview(&mut state, 0.02);
        let target = demo_target(&mut state, 2);
        let camera = state.camera;
        state.workbench.set_canvas_tool(CanvasTool::Pan);
        click(&mut state, target.point);
        click(&mut state, target.point);
        assert_eq!(state.camera, camera);
        assert!(state.temporary_returns.is_empty());
        state.workbench.set_canvas_tool(CanvasTool::Select);

        set_overview(&mut state, 0.02);
        let target = demo_target(&mut state, 2);
        let camera = state.camera;
        click(&mut state, target.point);
        let _ = update(&mut state, Message::SetView(ViewMode::Physical));
        assert!(state.aggregate_click_tracker.press.is_none());
        assert!(state.aggregate_click_tracker.last_click.is_none());
        if let Some(target) = visible_aggregate_targets(&state, 1).into_iter().next() {
            click(&mut state, target.point);
        }
        assert_eq!(state.camera, camera);
        assert!(state.temporary_returns.is_empty());

        let mut benchmark = demo_state();
        let target = demo_target(&mut benchmark, 2);
        benchmark.bench = Some(BenchController::new(
            BenchCli {
                mode: BenchMode::Cold,
                runs: 1,
                round_index: 0,
                set: "D3".to_owned(),
                output: PathBuf::from("unused-bench.jsonl"),
                tracks: Vec::new(),
                seconds: 1.0,
            },
            Instant::now(),
            0,
        ));
        click(&mut benchmark, target.point);
        click(&mut benchmark, target.point);
        assert!(benchmark.temporary_returns.is_empty());
        assert!(benchmark.aggregate_click_tracker.last_click.is_none());

        state.tile_pool.cancel_all();
        benchmark.tile_pool.cancel_all();
    }

    #[test]
    fn package_and_layout_changes_clear_pending_double_clicks() {
        let mut state = demo_state();
        let target = demo_target(&mut state, 2);
        click(&mut state, target.point);
        state.accept_normal_loaded(
            load_sample().expect("sample fixture should load"),
            Some(SceneOrigin::Builtin(BuiltinNetwork::Sample)),
        );
        assert!(state.aggregate_click_tracker.press.is_none());
        assert!(state.aggregate_click_tracker.last_click.is_none());
        assert!(state.temporary_returns.is_empty());

        set_overview(&mut state, 0.02);
        let target = demo_target(&mut state, 2);
        click(&mut state, target.point);
        let _ = update(&mut state, Message::SetLayout(LayoutMode::Hierarchical));
        assert!(state.aggregate_click_tracker.press.is_none());
        assert!(state.aggregate_click_tracker.last_click.is_none());
        assert!(state.temporary_returns.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn no_actual_zoom_gives_feedback_without_pushing_a_return() {
        let mut state = demo_state();
        let target = demo_target(&mut state, 2);
        click(&mut state, target.point);
        let target_camera = state
            .selection_fit_camera()
            .expect("aggregate should have a fitted camera");
        let selection = state.selection.clone();
        state.camera = Some(target_camera);
        state.cancel_aggregate_click();

        let _ = update(&mut state, Message::FitSelection);
        assert_eq!(state.selection, selection);
        assert_eq!(state.camera, Some(target_camera));
        assert!(state.temporary_returns.is_empty());
        let notice = state.notice.as_ref().expect("feedback should be visible");
        assert_eq!(notice.text, "当前镜头已覆盖该聚合范围，无法继续放大");
        assert_eq!(notice.tone, NoticeTone::Neutral);
        state.tile_pool.cancel_all();
    }

    #[test]
    fn incident_hop_then_aggregate_drill_restores_both_layers_in_lifo_order() {
        let mut state = demo_state();
        let _ = update(&mut state, Message::SetView(ViewMode::Physical));
        let _ = update(
            &mut state,
            Message::SetIncidentSource(FocusTarget::Node("pe-01".to_owned())),
        );
        let _ = update(
            &mut state,
            Message::Locate(FocusTarget::Node("ag-01".to_owned())),
        );
        let incident_basis_selection = state.selection.clone();
        let incident_basis_camera = state.camera;
        let _ = update(&mut state, Message::LocateIncidentLink("phy-1".to_owned()));
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::IncidentHop)
        );

        set_overview_camera(&mut state, 0.02);
        let jump_target = visible_aggregate_targets(&state, 1)
            .into_iter()
            .next()
            .expect("incident basis should expose an aggregate when zoomed out");
        click(&mut state, jump_target.point);
        click(&mut state, jump_target.point);
        assert_eq!(state.temporary_returns.len(), 2);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::AggregateDrill)
        );
        assert_eq!(
            state.temporary_returns[0].kind,
            TemporaryReturnKind::IncidentHop
        );

        let _ = update(
            &mut state,
            Message::Keyboard(key_press(
                keyboard::Key::Named(keyboard::key::Named::Escape),
                keyboard::key::Physical::Code(keyboard::key::Code::Escape),
            )),
        );
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::IncidentHop)
        );
        assert!(matches!(state.selection, Selection::Aggregate { .. }));
        assert!(state.incident.is_some());

        let _ = update(
            &mut state,
            Message::Keyboard(key_press(
                keyboard::Key::Named(keyboard::key::Named::Escape),
                keyboard::key::Physical::Code(keyboard::key::Code::Escape),
            )),
        );
        assert!(state.temporary_returns.is_empty());
        assert_eq!(state.selection, incident_basis_selection);
        assert_eq!(state.camera, incident_basis_camera);
        assert!(state.incident.is_some());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn drag_release_beyond_slop_is_not_a_double_click() {
        let mut state = demo_state();
        let target = demo_target(&mut state, 2);
        let camera = state.camera;
        click(&mut state, target.point);
        send_canvas(
            &mut state,
            CanvasEvent::ButtonPressed {
                button: mouse::Button::Left,
                x: target.point.x,
                y: target.point.y,
            },
        );
        send_canvas(
            &mut state,
            CanvasEvent::PointerMoved {
                x: target.point.x + 14.0,
                y: target.point.y,
            },
        );
        send_canvas(
            &mut state,
            CanvasEvent::ButtonReleased {
                button: mouse::Button::Left,
                x: target.point.x + 14.0,
                y: target.point.y,
            },
        );
        assert_eq!(state.camera, camera);
        assert!(state.temporary_returns.is_empty());
        assert!(state.aggregate_click_tracker.last_click.is_none());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn moving_away_while_pressed_permanently_cancels_the_double_click_chain() {
        let mut state = demo_state();
        let target = demo_target(&mut state, 2);
        let camera = state.camera;

        click(&mut state, target.point);
        send_canvas(
            &mut state,
            CanvasEvent::ButtonPressed {
                button: mouse::Button::Left,
                x: target.point.x,
                y: target.point.y,
            },
        );
        send_canvas(
            &mut state,
            CanvasEvent::PointerMoved {
                x: target.point.x + 12.0,
                y: target.point.y,
            },
        );
        send_canvas(
            &mut state,
            CanvasEvent::PointerMoved {
                x: target.point.x,
                y: target.point.y,
            },
        );
        assert!(state.aggregate_click_tracker.press.is_none());
        assert!(state.aggregate_click_tracker.last_click.is_none());
        send_canvas(
            &mut state,
            CanvasEvent::ButtonReleased {
                button: mouse::Button::Left,
                x: target.point.x,
                y: target.point.y,
            },
        );
        assert_eq!(state.camera, camera);
        assert!(state.temporary_returns.is_empty());

        click(&mut state, target.point);
        assert_eq!(state.camera, camera);
        assert!(state.temporary_returns.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn pointer_left_cancels_pending_press_and_prior_click() {
        let mut state = demo_state();
        let target = demo_target(&mut state, 2);
        let camera = state.camera;

        click(&mut state, target.point);
        assert!(state.aggregate_click_tracker.last_click.is_some());
        send_canvas(
            &mut state,
            CanvasEvent::ButtonPressed {
                button: mouse::Button::Left,
                x: target.point.x,
                y: target.point.y,
            },
        );
        assert!(state.aggregate_click_tracker.press.is_some());
        send_canvas(&mut state, CanvasEvent::PointerLeft);
        assert!(state.aggregate_click_tracker.press.is_none());
        assert!(state.aggregate_click_tracker.last_click.is_none());

        send_canvas(
            &mut state,
            CanvasEvent::ButtonReleased {
                button: mouse::Button::Left,
                x: target.point.x,
                y: target.point.y,
            },
        );
        assert_eq!(state.camera, camera);
        assert!(state.temporary_returns.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn canvas_boundary_signals_cancel_aggregate_double_click_chain() {
        let point = |logical: LogicalPoint| Point::new(logical.x as f32, logical.y as f32);

        let (mut state, mut canvas_state, target, camera) = primed_edge_double_click();
        let target_point = point(target);
        send_canvas_mouse(
            &mut state,
            &mut canvas_state,
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Cursor::Available(target_point),
        );
        assert!(matches!(
            send_canvas_mouse(
                &mut state,
                &mut canvas_state,
                mouse::Event::CursorLeft,
                mouse::Cursor::Unavailable,
            ),
            Some(CanvasEvent::PointerLeft)
        ));
        assert_no_aggregate_drill(&state, camera);
        send_canvas_mouse(
            &mut state,
            &mut canvas_state,
            mouse::Event::CursorMoved {
                position: target_point,
            },
            mouse::Cursor::Available(target_point),
        );
        send_canvas_mouse(
            &mut state,
            &mut canvas_state,
            mouse::Event::ButtonReleased(mouse::Button::Left),
            mouse::Cursor::Available(target_point),
        );
        assert_no_aggregate_drill(&state, camera);

        let (mut state, mut canvas_state, target, camera) = primed_edge_double_click();
        let target_point = point(target);
        let outside = Point::new(808.0, target_point.y);
        send_canvas_mouse(
            &mut state,
            &mut canvas_state,
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Cursor::Available(target_point),
        );
        assert!(matches!(
            send_canvas_mouse(
                &mut state,
                &mut canvas_state,
                mouse::Event::CursorMoved { position: outside },
                mouse::Cursor::Available(outside),
            ),
            Some(CanvasEvent::PointerMovedOutside { x, y })
                if x == 800.0 && y == f64::from(target_point.y)
        ));
        assert_no_aggregate_drill(&state, camera);
        send_canvas_mouse(
            &mut state,
            &mut canvas_state,
            mouse::Event::CursorMoved {
                position: target_point,
            },
            mouse::Cursor::Available(target_point),
        );
        send_canvas_mouse(
            &mut state,
            &mut canvas_state,
            mouse::Event::ButtonReleased(mouse::Button::Left),
            mouse::Cursor::Available(target_point),
        );
        assert_no_aggregate_drill(&state, camera);

        let (mut state, mut canvas_state, target, camera) = primed_edge_double_click();
        let target_point = point(target);
        send_canvas_mouse(
            &mut state,
            &mut canvas_state,
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Cursor::Available(target_point),
        );
        assert!(matches!(
            send_canvas_mouse(
                &mut state,
                &mut canvas_state,
                mouse::Event::ButtonReleased(mouse::Button::Left),
                mouse::Cursor::Unavailable,
            ),
            Some(CanvasEvent::ButtonReleasedOutside { x, y, .. })
                if x == f64::from(target_point.x) && y == f64::from(target_point.y)
        ));
        assert_no_aggregate_drill(&state, camera);
    }

    #[test]
    fn navigation_then_requiring_locate_restores_in_lifo_order() {
        let mut state = branch_ha_state();
        state.content_logical_size = Size::new(1_440.0, 900.0);
        let _ = update(&mut state, Message::SetView(ViewMode::L3));
        state
            .workbench
            .set_navigation_category(NavigationCategory::Roles);
        state.workbench.set_page(PanelPage::NodePorts, 2);
        state.workbench.set_page(PanelPage::RelationDirect, 2);
        state.workbench.set_page(PanelPage::IncidentLinks, 1);
        let baseline_selection = state.selection.clone();
        let baseline_camera = state.camera;
        let baseline_view_mode = state.view_mode;
        let baseline_layers = state.layers;
        let baseline_collapsed = state.collapsed_groups.clone();
        let baseline_left_panel = state.left_panel_open;

        let bucket = hidden_role_bucket_index(&state);
        let _ = update(&mut state, Message::SelectNavigationBucket(bucket));
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::Navigation)
        );

        let _ = update(&mut state, Message::ToggleGroup("lv-access".to_owned()));
        let collapsed_selection = state.selection.clone();
        let collapsed_camera = state.camera;
        let collapsed_view_mode = state.view_mode;
        let collapsed_layers = state.layers;
        let collapsed_groups = state.collapsed_groups.clone();
        let collapsed_left_panel = state.left_panel_open;
        let collapsed_node_ports_page = state.workbench.page(PanelPage::NodePorts);
        let collapsed_relation_page = state.workbench.page(PanelPage::RelationDirect);
        let collapsed_incident_page = state.workbench.page(PanelPage::IncidentLinks);

        let _ = update(
            &mut state,
            Message::Locate(FocusTarget::Group("lv-access".to_owned())),
        );
        assert_eq!(state.temporary_returns.len(), 2);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::Locate)
        );
        assert!(matches!(
            &state.selection,
            Selection::Group { id, .. } if id == "lv-access"
        ));

        send_escape(&mut state);
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::Navigation)
        );
        assert_eq!(state.selection, collapsed_selection);
        assert_eq!(state.camera, collapsed_camera);
        assert_eq!(state.view_mode, collapsed_view_mode);
        assert_eq!(state.layers, collapsed_layers);
        assert_eq!(state.collapsed_groups, collapsed_groups);
        assert_eq!(state.left_panel_open, collapsed_left_panel);
        assert_eq!(
            state.workbench.page(PanelPage::NodePorts),
            collapsed_node_ports_page
        );
        assert_eq!(
            state.workbench.page(PanelPage::RelationDirect),
            collapsed_relation_page
        );
        assert_eq!(
            state.workbench.page(PanelPage::IncidentLinks),
            collapsed_incident_page
        );
        assert_eq!(state.workbench.page(PanelPage::GroupTree), 0);

        send_escape(&mut state);
        assert!(state.temporary_returns.is_empty());
        assert_eq!(state.selection, baseline_selection);
        assert_eq!(state.camera, baseline_camera);
        assert_eq!(state.view_mode, baseline_view_mode);
        assert_eq!(state.layers, baseline_layers);
        assert_eq!(state.collapsed_groups, baseline_collapsed);
        assert_eq!(state.left_panel_open, baseline_left_panel);
        assert_eq!(state.workbench.page(PanelPage::GroupTree), 0);
        assert_eq!(state.workbench.page(PanelPage::NodePorts), 2);
        assert_eq!(state.workbench.page(PanelPage::RelationDirect), 2);
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 1);
        state.tile_pool.cancel_all();
    }

    #[test]
    fn aggregate_navigation_and_locate_restore_in_lifo_order() {
        let mut state = demo_state();
        let _ = update(&mut state, Message::SetView(ViewMode::L3));
        set_overview(&mut state, 0.02);
        let target = visible_aggregate_targets(&state, 1)
            .into_iter()
            .next()
            .expect("L3 overview should expose an aggregate");
        click(&mut state, target.point);
        let aggregate_selection = state.selection.clone();
        let aggregate_camera = state.camera;
        click(&mut state, target.point);
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::AggregateDrill)
        );
        let drilled_selection = state.selection.clone();
        let drilled_camera = state.camera;
        let drilled_view_mode = state.view_mode;
        let drilled_layers = state.layers;

        state
            .workbench
            .set_navigation_category(NavigationCategory::Roles);
        let bucket = hidden_role_bucket_index(&state);
        let _ = update(&mut state, Message::SelectNavigationBucket(bucket));
        assert_eq!(state.temporary_returns.len(), 2);
        assert_eq!(
            state.temporary_returns[0].kind,
            TemporaryReturnKind::AggregateDrill
        );
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::Navigation)
        );

        let _ = update(
            &mut state,
            Message::ToggleGroup("grp-production".to_owned()),
        );
        let collapsed_selection = state.selection.clone();
        let collapsed_camera = state.camera;
        let collapsed_view_mode = state.view_mode;
        let collapsed_layers = state.layers;
        let collapsed_groups = state.collapsed_groups.clone();

        let _ = update(
            &mut state,
            Message::Locate(FocusTarget::Group("grp-production".to_owned())),
        );
        assert_eq!(state.temporary_returns.len(), 3);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::Locate)
        );

        send_escape(&mut state);
        assert_eq!(state.temporary_returns.len(), 2);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::Navigation)
        );
        assert_eq!(state.selection, collapsed_selection);
        assert_eq!(state.camera, collapsed_camera);
        assert_eq!(state.view_mode, collapsed_view_mode);
        assert_eq!(state.layers, collapsed_layers);
        assert_eq!(state.collapsed_groups, collapsed_groups);

        send_escape(&mut state);
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::AggregateDrill)
        );
        assert_eq!(state.selection, drilled_selection);
        assert_eq!(state.camera, drilled_camera);
        assert_eq!(state.view_mode, drilled_view_mode);
        assert_eq!(state.layers, drilled_layers);

        send_escape(&mut state);
        assert!(state.temporary_returns.is_empty());
        assert_eq!(state.selection, aggregate_selection);
        assert_eq!(state.camera, aggregate_camera);
        state.tile_pool.cancel_all();
    }

    #[test]
    fn ordinary_locate_clears_incident_hop_without_stacking_a_return() {
        let mut state = demo_state();
        let _ = update(&mut state, Message::SetView(ViewMode::Comprehensive));
        let _ = update(
            &mut state,
            Message::SetIncidentSource(FocusTarget::Node("pe-01".to_owned())),
        );
        let _ = update(&mut state, Message::LocateIncidentLink("phy-1".to_owned()));
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::IncidentHop)
        );

        let _ = update(&mut state, Message::LocateIncidentLink("phy-1".to_owned()));
        assert_eq!(state.temporary_returns.len(), 1);

        let _ = update(
            &mut state,
            Message::Locate(FocusTarget::Node("ag-01".to_owned())),
        );
        assert!(state.temporary_returns.is_empty());
        assert_eq!(
            state.selection,
            Selection::Node {
                id: "ag-01".to_owned()
            }
        );
        assert!(state.incident.is_some());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn clearing_incident_hop_return_preserves_unrelated_entries() {
        let mut state = demo_state();
        for kind in [
            TemporaryReturnKind::Locate,
            TemporaryReturnKind::Navigation,
            TemporaryReturnKind::IncidentHop,
            TemporaryReturnKind::AggregateDrill,
        ] {
            let previous = state.capture_reveal_return(kind);
            state.push_temporary_return(previous);
        }

        state.clear_incident_hop_returns();
        assert_eq!(
            state
                .temporary_returns
                .iter()
                .map(|previous| previous.kind)
                .collect::<Vec<_>>(),
            vec![
                TemporaryReturnKind::Locate,
                TemporaryReturnKind::Navigation,
                TemporaryReturnKind::AggregateDrill,
            ]
        );
    }

    #[test]
    fn alignment_clears_temporary_returns_only_after_coordinates_change() {
        let mut state = demo_state();
        let ids = visible_alignment_pair(&state);
        state.selection = Selection::Nodes { ids: ids.into() };
        state.selection_sources.clear();
        seed_representative_geometry_returns(&mut state);
        let initial = state
            .scene
            .as_ref()
            .expect("scene should exist")
            .positions()
            .to_vec();

        let _ = update(
            &mut state,
            Message::AlignSelection(crate::app::AlignmentAction::DistributeHorizontally),
        );
        assert_representative_geometry_returns(&state);
        assert_eq!(
            state
                .scene
                .as_ref()
                .expect("scene should exist")
                .positions(),
            initial
        );

        let _ = update(
            &mut state,
            Message::AlignSelection(crate::app::AlignmentAction::Left),
        );
        let aligned = state
            .scene
            .as_ref()
            .expect("scene should exist")
            .positions()
            .to_vec();
        assert_ne!(aligned, initial);
        assert!(state.temporary_returns.is_empty());
        assert!(state.aggregate_click_tracker.press.is_none());
        assert!(state.aggregate_click_tracker.last_click.is_none());

        seed_representative_geometry_returns(&mut state);
        let _ = update(
            &mut state,
            Message::AlignSelection(crate::app::AlignmentAction::Left),
        );
        assert_representative_geometry_returns(&state);
        assert_eq!(
            state
                .scene
                .as_ref()
                .expect("scene should exist")
                .positions(),
            aligned
        );
        state.tile_pool.cancel_all();
    }

    #[test]
    fn successful_drag_clears_all_temporary_returns_after_noop_drag_preserves_them() {
        let mut state = demo_state();
        let (node_id, start) = {
            let scene = state.scene.as_ref().expect("scene should exist");
            let projection = state.projection.as_ref().expect("projection should exist");
            scene
                .snapshot()
                .nodes
                .iter()
                .find_map(|node| {
                    let index = scene.node_index(&node.id)?;
                    if !projection.node_draw_visible(index) {
                        return None;
                    }
                    let position = scene.node_position(index)?;
                    Some((node.id.clone(), projection.world_to_logical(position)))
                })
                .expect("demo should contain a visible node")
        };
        state.selection = Selection::Node { id: node_id };
        state.selection_sources.clear();
        seed_representative_geometry_returns(&mut state);
        let initial = state
            .scene
            .as_ref()
            .expect("scene should exist")
            .positions()
            .to_vec();

        for event in [
            CanvasEvent::ButtonPressed {
                button: mouse::Button::Left,
                x: start.x,
                y: start.y,
            },
            CanvasEvent::ButtonReleased {
                button: mouse::Button::Left,
                x: start.x,
                y: start.y,
            },
        ] {
            send_canvas(&mut state, event);
        }
        assert_representative_geometry_returns(&state);
        assert_eq!(
            state
                .scene
                .as_ref()
                .expect("scene should exist")
                .positions(),
            initial
        );

        send_canvas(
            &mut state,
            CanvasEvent::ButtonPressed {
                button: mouse::Button::Left,
                x: start.x,
                y: start.y,
            },
        );
        send_canvas(
            &mut state,
            CanvasEvent::PointerMoved {
                x: start.x + 12.0,
                y: start.y + 8.0,
            },
        );
        send_canvas(
            &mut state,
            CanvasEvent::ButtonReleased {
                button: mouse::Button::Left,
                x: start.x + 12.0,
                y: start.y + 8.0,
            },
        );
        assert_ne!(
            state
                .scene
                .as_ref()
                .expect("scene should exist")
                .positions(),
            initial
        );
        assert!(state.temporary_returns.is_empty());
        assert!(state.aggregate_click_tracker.press.is_none());
        assert!(state.aggregate_click_tracker.last_click.is_none());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn keyboard_undo_applies_geometry_then_clears_all_temporary_returns() {
        let mut state = demo_state();
        let initial_positions = state
            .scene
            .as_ref()
            .expect("scene should exist")
            .positions()
            .to_vec();
        let initial_layout = state.layout_mode;
        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        let circular_positions = state
            .scene
            .as_ref()
            .expect("scene should exist")
            .positions()
            .to_vec();
        assert_ne!(circular_positions, initial_positions);
        assert!(state.geometry_history.can_undo());

        let (stale_selection, stale_camera, _) = push_stale_aggregate_return_stack(&mut state);
        let latest_camera = prime_pending_aggregate_click_chain(&mut state);
        assert_ne!(Some(latest_camera), Some(stale_camera));
        assert_eq!(state.temporary_returns.len(), 4);
        assert!(state.aggregate_click_tracker.press.is_some());
        assert!(state.aggregate_click_tracker.last_click.is_some());

        send_undo_shortcut(&mut state);

        assert_eq!(state.layout_mode, initial_layout);
        assert_eq!(
            state
                .scene
                .as_ref()
                .expect("scene should exist")
                .positions(),
            initial_positions.as_slice()
        );
        assert!(!state.geometry_history.can_undo());
        assert!(state.geometry_history.can_redo());
        assert!(state.temporary_returns.is_empty());
        assert!(state.aggregate_click_tracker.press.is_none());
        assert!(state.aggregate_click_tracker.last_click.is_none());
        assert_eq!(state.selection, Selection::None);
        assert_eq!(state.camera, Some(latest_camera));

        let _ = update(
            &mut state,
            Message::SelectPage(PanelPage::AggregateMembers, 2),
        );
        send_escape(&mut state);

        assert_ne!(state.selection, stale_selection);
        assert_ne!(state.camera, Some(stale_camera));
        assert_eq!(state.camera, Some(latest_camera));
        assert_eq!(
            state.workbench.page(PanelPage::AggregateMembers),
            2,
            "Escape must not restore the cleared aggregate return"
        );
        assert!(state.temporary_returns.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn keyboard_redo_applies_geometry_then_clears_all_temporary_returns() {
        let mut state = demo_state();
        let initial_positions = state
            .scene
            .as_ref()
            .expect("scene should exist")
            .positions()
            .to_vec();
        let initial_layout = state.layout_mode;
        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        let circular_positions = state
            .scene
            .as_ref()
            .expect("scene should exist")
            .positions()
            .to_vec();
        assert_ne!(circular_positions, initial_positions);
        state.undo_geometry();
        assert_eq!(state.layout_mode, initial_layout);
        assert!(state.geometry_history.can_redo());

        let (stale_selection, stale_camera, _) = push_stale_aggregate_return_stack(&mut state);
        let latest_camera = prime_pending_aggregate_click_chain(&mut state);
        assert_ne!(Some(latest_camera), Some(stale_camera));
        assert_eq!(state.temporary_returns.len(), 4);
        assert!(state.aggregate_click_tracker.press.is_some());
        assert!(state.aggregate_click_tracker.last_click.is_some());

        send_redo_shortcut(&mut state);

        assert_eq!(state.layout_mode, LayoutMode::Circular);
        assert_eq!(
            state
                .scene
                .as_ref()
                .expect("scene should exist")
                .positions(),
            circular_positions.as_slice()
        );
        assert!(state.geometry_history.can_undo());
        assert!(!state.geometry_history.can_redo());
        assert!(state.temporary_returns.is_empty());
        assert!(state.aggregate_click_tracker.press.is_none());
        assert!(state.aggregate_click_tracker.last_click.is_none());
        assert_eq!(state.selection, Selection::None);
        assert_eq!(state.camera, Some(latest_camera));

        let _ = update(
            &mut state,
            Message::SelectPage(PanelPage::AggregateMembers, 2),
        );
        send_escape(&mut state);

        assert_ne!(state.selection, stale_selection);
        assert_ne!(state.camera, Some(stale_camera));
        assert_eq!(state.camera, Some(latest_camera));
        assert_eq!(
            state.workbench.page(PanelPage::AggregateMembers),
            2,
            "Escape must not restore the cleared aggregate return"
        );
        assert!(state.temporary_returns.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn undo_and_redo_without_targets_preserve_temporary_returns() {
        for redo in [false, true] {
            let mut state = demo_state();
            assert!(!state.geometry_history.can_undo());
            assert!(!state.geometry_history.can_redo());
            let (stale_selection, stale_camera, stale_page) =
                push_stale_aggregate_return_stack(&mut state);
            let drilled_selection = state.selection.clone();
            let drilled_camera = state.camera;
            let drilled_page = state.workbench.page(PanelPage::AggregateMembers);

            let _ = update(
                &mut state,
                if redo {
                    Message::RedoGeometry
                } else {
                    Message::UndoGeometry
                },
            );

            assert_eq!(state.temporary_returns.len(), 4);
            assert_eq!(
                state.temporary_return_kind(),
                Some(TemporaryReturnKind::AggregateDrill)
            );
            assert_eq!(state.selection, drilled_selection);
            assert_eq!(state.camera, drilled_camera);
            assert_eq!(
                state.workbench.page(PanelPage::AggregateMembers),
                drilled_page
            );

            send_escape(&mut state);
            assert_eq!(state.temporary_returns.len(), 3);
            assert_eq!(state.selection, stale_selection);
            assert_eq!(state.camera, Some(stale_camera));
            assert_eq!(
                state.workbench.page(PanelPage::AggregateMembers),
                stale_page
            );
            state.tile_pool.cancel_all();
        }
    }

    #[test]
    fn undo_and_redo_without_package_preserve_temporary_returns() {
        for redo in [false, true] {
            let mut state = demo_state();
            let initial_positions = state
                .scene
                .as_ref()
                .expect("scene should exist")
                .positions()
                .to_vec();
            let initial_layout = state.layout_mode;
            let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
            let circular_positions = state
                .scene
                .as_ref()
                .expect("scene should exist")
                .positions()
                .to_vec();

            let (expected_layout, expected_positions) = if redo {
                state.undo_geometry();
                (initial_layout, initial_positions.clone())
            } else {
                (LayoutMode::Circular, circular_positions.clone())
            };

            let (stale_selection, stale_camera, stale_page) =
                push_stale_aggregate_return_stack(&mut state);
            let drilled_selection = state.selection.clone();
            let drilled_camera = state.camera;
            let _ = update(
                &mut state,
                Message::SelectPage(PanelPage::AggregateMembers, 2),
            );
            state.package = None;

            let _ = update(
                &mut state,
                if redo {
                    Message::RedoGeometry
                } else {
                    Message::UndoGeometry
                },
            );

            assert_eq!(state.layout_mode, expected_layout);
            assert_eq!(
                state
                    .scene
                    .as_ref()
                    .expect("scene should exist")
                    .positions(),
                expected_positions.as_slice()
            );
            assert_eq!(state.temporary_returns.len(), 4);
            assert_eq!(
                state.temporary_return_kind(),
                Some(TemporaryReturnKind::AggregateDrill)
            );
            assert_eq!(state.selection, drilled_selection);
            assert_eq!(state.camera, drilled_camera);
            assert_eq!(state.workbench.page(PanelPage::AggregateMembers), 2);
            assert_eq!(state.geometry_history.can_undo(), !redo);
            assert_eq!(state.geometry_history.can_redo(), redo);

            send_escape(&mut state);
            assert_eq!(state.temporary_returns.len(), 3);
            assert_eq!(state.selection, stale_selection);
            assert_eq!(state.camera, Some(stale_camera));
            assert_eq!(
                state.workbench.page(PanelPage::AggregateMembers),
                stale_page
            );
            assert_eq!(state.layout_mode, expected_layout);
            assert_eq!(state.geometry_history.can_undo(), !redo);
            assert_eq!(state.geometry_history.can_redo(), redo);
            state.tile_pool.cancel_all();
        }
    }

    #[test]
    #[ignore = "loads multi-megabyte D3 and D10 benchmark fixtures"]
    fn d3_and_d10_first_screen_aggregates_drill_in_app_state() {
        for (file, expected_nodes) in [("D3.topo.json", 3_000usize), ("D10.topo.json", 10_000usize)]
        {
            let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/bench")
                .join(file);
            let loaded =
                load_pipeline_cancellable(&fixture_path, &|| false).expect("bench fixture loads");
            assert_eq!(loaded.scene.snapshot().nodes.len(), expected_nodes);
            let mut state = app_state_for(loaded, Some(SceneOrigin::File));
            state.canvas_logical_size = Some(Size::new(904.0, 820.0));
            let camera = Camera::fit_all(
                state.scene.as_ref().expect("scene should exist").bounds(),
                topo_render::LogicalSize::new(904.0, 820.0),
                32.0,
            )
            .expect("first screen camera fits");
            state.camera = Some(camera);
            state.view_generation = state.view_generation.wrapping_add(1).max(1);
            state.rebuild_projection(state.base_projection_config(), None);
            state.tile_pool.cancel_all();
            assert!(
                state
                    .projection
                    .as_ref()
                    .expect("projection should exist")
                    .stats()
                    .visible_aggregates
                    > 0,
                "{file} first screen should expose aggregates"
            );
            let target = visible_aggregate_targets(&state, 1)
                .into_iter()
                .next()
                .unwrap_or_else(|| {
                    panic!("{file} should expose a pickable first-screen aggregate")
                });
            let before_zoom = camera.zoom;
            click(&mut state, target.point);
            click(&mut state, target.point);
            assert!(
                state.camera.expect("camera should exist").zoom > before_zoom,
                "{file} aggregate drill should magnify"
            );
            assert_eq!(
                selected_ids(&state.selection)
                    .into_iter()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
                target.member_ids
            );
            assert_eq!(state.temporary_returns.len(), 1);
            state.tile_pool.cancel_all();
        }
    }
}
