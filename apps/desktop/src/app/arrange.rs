use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use iced::Task;
use topo_core::{NodeIndex, Point as WorldPoint};
use topo_render::Scene;

use crate::analysis::{circular_positions, hierarchical_positions, original_positions, LayoutMode};
use crate::canvas::Selection;
use crate::ui;

use super::{AlignmentAction, AppState, Message, NoticeTone, WorkbenchNotice};

mod worker;

const LAYOUT_TASK_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LayoutOperation {
    Mode(LayoutMode),
    Solution,
}

impl LayoutOperation {
    const fn target_mode(self) -> LayoutMode {
        match self {
            Self::Mode(mode) => mode,
            Self::Solution => LayoutMode::Auto,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Mode(mode) => mode.label(),
            Self::Solution => "按方案重排",
        }
    }
}

#[derive(Clone, Debug)]
pub struct PreparedLayout {
    pub mode: LayoutMode,
    pub positions: Vec<WorldPoint>,
    pub scene: Scene,
}

#[derive(Clone, Debug)]
pub enum LayoutTaskResult {
    Ready(Box<PreparedLayout>),
    Unavailable,
    Cancelled,
    Failed(String),
}

pub(super) struct PendingLayout {
    request_id: u64,
    document_generation: u64,
    edit_version: u64,
    scene: Weak<Scene>,
    operation: LayoutOperation,
    cancel: Arc<AtomicBool>,
    deadline: Instant,
}

impl PendingLayout {
    pub(super) const fn label(&self) -> &'static str {
        self.operation.label()
    }
}

fn layout_notices(operation: LayoutOperation) -> (String, String) {
    match operation {
        LayoutOperation::Mode(mode) => (
            format!(
                "已切换为{}布局 · {}",
                mode.label(),
                ui::shortcut_labels().undo_hint
            ),
            format!("{}布局结果与当前布局一致", mode.label()),
        ),
        LayoutOperation::Solution => (
            format!(
                "已按方案重排为自动布局（忽略原坐标） · {}",
                ui::shortcut_labels().undo_hint
            ),
            "方案重排结果与当前布局一致".to_owned(),
        ),
    }
}

fn layout_failure_message(operation: LayoutOperation, error: impl AsRef<str>) -> String {
    match operation {
        LayoutOperation::Mode(mode) => format!("{}布局失败：{}", mode.label(), error.as_ref()),
        LayoutOperation::Solution => format!("按方案重排失败：{}", error.as_ref()),
    }
}

impl AppState {
    fn layout_blocker(&self) -> Option<&'static str> {
        if self.pending_layout.is_some() {
            Some("正在重排，请等待或按 Esc 取消")
        } else if self.loading {
            Some("正在加载信息包，请稍后再重排")
        } else if self.load_error.is_some() {
            Some("请先关闭加载错误后再重排")
        } else if self.pending_replacement.is_some() {
            Some("请先处理当前的更换或关闭确认")
        } else if self.save_in_flight.is_some() {
            Some("正在保存布局，请稍后再重排")
        } else if self.bench.is_some() {
            Some("基准模式运行中，不能重排布局")
        } else if self.drag.is_some()
            || self.drag_candidate.is_some()
            || self.pan_gesture.is_some()
            || self.marquee.is_some()
        {
            Some("当前画布操作尚未提交，请先结束后再重排")
        } else {
            None
        }
    }

    fn cached_positions_for_layout(&self, mode: LayoutMode) -> Option<Vec<WorldPoint>> {
        match mode {
            LayoutMode::Auto => self.scene.as_ref().map(|_| self.initial_positions.clone()),
            LayoutMode::Hierarchical => self.hierarchical_positions.clone(),
            LayoutMode::Circular => self.circular_positions.clone(),
            LayoutMode::Original => self.original_positions.clone(),
        }
    }

    fn cache_layout_positions(&mut self, mode: LayoutMode, positions: &[WorldPoint]) {
        match mode {
            LayoutMode::Auto => {}
            LayoutMode::Hierarchical => self.hierarchical_positions = Some(positions.to_vec()),
            LayoutMode::Circular => self.circular_positions = Some(positions.to_vec()),
            LayoutMode::Original => self.original_positions = Some(positions.to_vec()),
        }
    }

    fn layout_should_run_async(&self) -> bool {
        #[cfg(test)]
        if self.layout_force_async {
            return true;
        }
        self.scene.as_ref().is_some_and(|scene| {
            let snapshot = scene.snapshot();
            worker::requires_async_layout(snapshot.nodes.len(), snapshot.links.len())
        })
    }

    pub(super) fn positions_for_layout(&mut self, mode: LayoutMode) -> Option<Vec<WorldPoint>> {
        let snapshot = self.scene.as_ref()?.snapshot().clone();
        match mode {
            LayoutMode::Auto => Some(self.initial_positions.clone()),
            LayoutMode::Hierarchical => {
                if self.hierarchical_positions.is_none() {
                    self.hierarchical_positions =
                        Some(hierarchical_positions(&snapshot, &self.initial_positions));
                }
                self.hierarchical_positions.clone()
            }
            LayoutMode::Circular => {
                if self.circular_positions.is_none() {
                    self.circular_positions = Some(circular_positions(&snapshot));
                }
                self.circular_positions.clone()
            }
            LayoutMode::Original => {
                if self.original_positions.is_none() {
                    self.original_positions =
                        Some(original_positions(&snapshot, &self.initial_positions));
                }
                self.original_positions.clone()
            }
        }
    }

    pub(super) fn set_layout(&mut self, mode: LayoutMode) -> Task<Message> {
        let Some(package) = self.package.clone() else {
            self.layout_mode = mode;
            return Task::none();
        };
        if let Some(blocker) = self.layout_blocker() {
            self.set_arrange_notice(blocker.to_owned(), NoticeTone::Neutral);
            return Task::none();
        }
        if let Some(positions) = self.cached_positions_for_layout(mode) {
            let (_, unchanged_notice) = layout_notices(LayoutOperation::Mode(mode));
            if self.finish_unchanged_layout(mode, &positions, unchanged_notice) {
                return Task::none();
            }
        }
        if self.layout_should_run_async() {
            return self.begin_async_layout(LayoutOperation::Mode(mode));
        }
        let positions = if mode == LayoutMode::Hierarchical {
            if let Some(positions) = self.hierarchical_positions.clone() {
                positions
            } else {
                match crate::pipeline::rearrange_layered_positions(&package, &|| false) {
                    Ok(Some(positions)) => {
                        self.hierarchical_positions = Some(positions.clone());
                        positions
                    }
                    Ok(None) => {
                        let Some(positions) = self.positions_for_layout(mode) else {
                            return Task::none();
                        };
                        positions
                    }
                    Err(error) => {
                        self.set_arrange_error(format!("分层布局失败：{error}"));
                        return Task::none();
                    }
                }
            }
        } else {
            let Some(positions) = self.positions_for_layout(mode) else {
                return Task::none();
            };
            positions
        };
        let (changed_notice, unchanged_notice) = layout_notices(LayoutOperation::Mode(mode));
        self.apply_layout_positions(mode, positions, changed_notice, unchanged_notice);
        Task::none()
    }

    pub(super) fn rearrange_solution_layout(&mut self) -> Task<Message> {
        let Some(package) = self.package.clone() else {
            self.set_arrange_notice("当前没有可重排的信息包".to_owned(), NoticeTone::Neutral);
            return Task::none();
        };
        if let Some(blocker) = self.layout_blocker() {
            self.set_arrange_notice(blocker.to_owned(), NoticeTone::Neutral);
            return Task::none();
        }
        if let Some(positions) = self.solution_positions.clone() {
            let (_, unchanged_notice) = layout_notices(LayoutOperation::Solution);
            if self.finish_unchanged_layout(LayoutMode::Auto, &positions, unchanged_notice) {
                return Task::none();
            }
            if self.layout_should_run_async() {
                return self.begin_async_layout(LayoutOperation::Solution);
            }
            let (changed_notice, unchanged_notice) = layout_notices(LayoutOperation::Solution);
            self.apply_layout_positions(
                LayoutMode::Auto,
                positions,
                changed_notice,
                unchanged_notice,
            );
            return Task::none();
        }
        if self.layout_should_run_async() {
            return self.begin_async_layout(LayoutOperation::Solution);
        }
        match crate::pipeline::rearrange_solution_positions(&package, &|| false) {
            Ok(Some(positions)) => {
                self.solution_positions = Some(positions.clone());
                let (changed_notice, unchanged_notice) = layout_notices(LayoutOperation::Solution);
                self.apply_layout_positions(
                    LayoutMode::Auto,
                    positions,
                    changed_notice,
                    unchanged_notice,
                );
            }
            Ok(None) => self.set_arrange_notice(
                "当前信息包没有可用的方案语义，已保留现有布局".to_owned(),
                NoticeTone::Neutral,
            ),
            Err(error) => {
                self.set_arrange_error(format!("按方案重排失败：{error}"));
            }
        }
        Task::none()
    }

    fn begin_async_layout(&mut self, operation: LayoutOperation) -> Task<Message> {
        let Some(package) = self.package.clone() else {
            return Task::none();
        };
        let Some(scene) = self.scene.clone() else {
            return Task::none();
        };
        let _ = self.finish_current_zoom_preview();
        self.layout_request_seq = self.layout_request_seq.wrapping_add(1).max(1);
        let request_id = self.layout_request_seq;
        let cancel = Arc::new(AtomicBool::new(false));
        self.pending_layout = Some(PendingLayout {
            request_id,
            document_generation: self.document_generation,
            edit_version: self.edit_version,
            scene: Arc::downgrade(&scene),
            operation,
            cancel: Arc::clone(&cancel),
            deadline: Instant::now() + LAYOUT_TASK_TIMEOUT,
        });
        self.notice = Some(WorkbenchNotice {
            text: format!("正在重排 · {}（Esc 可取消）", operation.label()),
            tone: NoticeTone::Neutral,
        });
        self.sync_model();
        let initial_positions = self.initial_positions.clone();
        Task::perform(
            async move {
                let result = worker::run_layout_job(package, initial_positions, operation, cancel);
                Message::LayoutReady {
                    request_id,
                    result: Box::new(result),
                }
            },
            |message| message,
        )
    }

    pub(super) fn cancel_pending_layout(&mut self) {
        let Some(pending) = self.pending_layout.take() else {
            return;
        };
        pending.cancel.store(true, Ordering::Release);
        self.notice = Some(WorkbenchNotice {
            text: "已取消重排，当前图保持不变".to_owned(),
            tone: NoticeTone::Neutral,
        });
        self.sync_model();
    }

    pub(super) fn abandon_pending_layout(&mut self) {
        if let Some(pending) = self.pending_layout.take() {
            pending.cancel.store(true, Ordering::Release);
        }
    }

    pub(super) fn expire_layout_task_if_due(&mut self, now: Instant) {
        if !self
            .pending_layout
            .as_ref()
            .is_some_and(|pending| now >= pending.deadline)
        {
            return;
        }
        if let Some(pending) = self.pending_layout.take() {
            pending.cancel.store(true, Ordering::Release);
        }
        self.notice = Some(WorkbenchNotice {
            text: "重排超时，当前图保持不变".to_owned(),
            tone: NoticeTone::Neutral,
        });
        self.sync_model();
    }

    pub(super) fn pending_layout_label(&self) -> Option<&'static str> {
        self.pending_layout.as_ref().map(PendingLayout::label)
    }

    pub(super) fn handle_layout_ready(&mut self, request_id: u64, result: LayoutTaskResult) {
        let Some(pending) = self.pending_layout.as_ref() else {
            return;
        };
        if pending.request_id != request_id {
            return;
        }
        if Instant::now() >= pending.deadline {
            self.expire_layout_task_if_due(Instant::now());
            return;
        }
        let qualified = pending.document_generation == self.document_generation
            && pending.edit_version == self.edit_version
            && pending.scene.upgrade().is_some_and(|scene| {
                self.scene
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(&scene, current))
            });
        if !qualified {
            self.abandon_pending_layout();
            self.notice = Some(WorkbenchNotice {
                text: "当前图已变化，已丢弃过期重排结果".to_owned(),
                tone: NoticeTone::Neutral,
            });
            self.sync_model();
            return;
        }
        let Some(pending) = self.pending_layout.take() else {
            return;
        };
        let operation = pending.operation;
        if pending.cancel.load(Ordering::Acquire) {
            self.notice = Some(WorkbenchNotice {
                text: "已取消重排，当前图保持不变".to_owned(),
                tone: NoticeTone::Neutral,
            });
            self.sync_model();
            return;
        }
        match result {
            LayoutTaskResult::Ready(prepared) => {
                let prepared = *prepared;
                if matches!(operation, LayoutOperation::Solution) {
                    self.solution_positions = Some(prepared.positions.clone());
                }
                let (changed_notice, unchanged_notice) = layout_notices(operation);
                self.apply_prepared_layout(
                    prepared.mode,
                    prepared.positions,
                    prepared.scene,
                    changed_notice,
                    unchanged_notice,
                );
            }
            LayoutTaskResult::Unavailable => self.set_arrange_notice(
                "当前信息包没有可用的方案语义，已保留现有布局".to_owned(),
                NoticeTone::Neutral,
            ),
            LayoutTaskResult::Cancelled => self
                .set_arrange_notice("已取消重排，当前图保持不变".to_owned(), NoticeTone::Neutral),
            LayoutTaskResult::Failed(error) => {
                self.set_arrange_error(layout_failure_message(operation, error));
            }
        }
    }

    fn apply_layout_positions(
        &mut self,
        mode: LayoutMode,
        positions: Vec<WorldPoint>,
        changed_notice: String,
        unchanged_notice: String,
    ) {
        if self.finish_unchanged_layout(mode, &positions, unchanged_notice) {
            return;
        }
        let Some(package) = self.package.clone() else {
            return;
        };
        let scene = match Scene::from_validated(&package, &positions, &|| false) {
            Ok(scene) => scene,
            Err(error) => {
                self.set_arrange_error(format!("{}布局应用失败：{error}", mode.label()));
                return;
            }
        };
        self.install_layout_positions(mode, positions, scene, changed_notice);
    }

    fn apply_prepared_layout(
        &mut self,
        mode: LayoutMode,
        positions: Vec<WorldPoint>,
        scene: Scene,
        changed_notice: String,
        unchanged_notice: String,
    ) {
        if self.finish_unchanged_layout(mode, &positions, unchanged_notice) {
            return;
        }
        self.install_layout_positions(mode, positions, scene, changed_notice);
    }

    fn finish_unchanged_layout(
        &mut self,
        mode: LayoutMode,
        positions: &[WorldPoint],
        unchanged_notice: String,
    ) -> bool {
        if !self
            .scene
            .as_ref()
            .is_some_and(|current| current.positions() == positions)
        {
            return false;
        }
        let switched_mode = self.layout_mode != mode;
        let _ = self.finish_current_zoom_preview();
        self.layout_mode = mode;
        self.cache_layout_positions(mode, positions);
        self.notice = Some(WorkbenchNotice {
            text: if switched_mode {
                format!("已切换为{}布局 · 坐标未变化", mode.label())
            } else {
                unchanged_notice
            },
            tone: NoticeTone::Neutral,
        });
        self.sync_model();
        true
    }

    fn install_layout_positions(
        &mut self,
        mode: LayoutMode,
        positions: Vec<WorldPoint>,
        scene: Scene,
        changed_notice: String,
    ) {
        let before_snapshot = self.geometry_snapshot();
        self.cache_layout_positions(mode, &positions);
        self.tile_pool.cancel_all();
        self.tile_cache.clear();
        self.handle_cache.clear();
        self.tiles.clear();
        self.visible_tile_keys = None;
        self.session_id = self.session_id.wrapping_add(1).max(1);
        self.projection = None;
        self.labels = None;
        self.zoom_preview = None;
        let _ = self.discard_pointer_interaction();
        self.hover = crate::canvas::Hover::None;
        self.scene = Some(Arc::new(scene));
        self.layout_mode = mode;
        if let Some(snapshot) = before_snapshot {
            self.record_geometry_snapshot(snapshot);
        }
        self.edit_version = self.edit_version.wrapping_add(1).max(1);
        self.refresh_modified();
        self.notice = Some(WorkbenchNotice {
            text: changed_notice,
            tone: NoticeTone::Success,
        });
        self.rebuild_groups();
        self.fit_all();
        if self.projection.is_none() {
            self.rebuild_labels();
            self.bump_revision();
            self.sync_model();
        }
    }

    pub(super) fn align_selection(&mut self, action: AlignmentAction) {
        let Some(scene) = self.scene.as_ref() else {
            self.set_arrange_notice("当前没有可对齐的网元".to_owned(), NoticeTone::Neutral);
            return;
        };
        if self.drag.is_some()
            || self.drag_candidate.is_some()
            || self.pan_gesture.is_some()
            || self.marquee.is_some()
        {
            self.set_arrange_notice(
                "当前画布操作尚未提交，请先结束拖动后再对齐".to_owned(),
                NoticeTone::Neutral,
            );
            return;
        }
        let selected_ids = match &self.selection {
            Selection::Nodes { ids } => ids.iter().cloned().collect::<Vec<_>>(),
            _ => {
                self.set_arrange_notice(
                    "对齐与等距仅支持明确多选网元".to_owned(),
                    NoticeTone::Neutral,
                );
                return;
            }
        };

        let projection = self.projection.as_ref();
        let mut visible = Vec::new();
        let mut seen = HashSet::new();
        for id in &selected_ids {
            let Some(index) = scene.node_index(id) else {
                continue;
            };
            if !seen.insert(index) {
                continue;
            }
            let visible_in_layers = scene
                .snapshot()
                .nodes
                .get(index as usize)
                .is_some_and(|node| node.layers.bits() & self.layers.bits() != 0);
            let is_visible = projection.map_or(visible_in_layers, |projection| {
                projection.node_draw_visible(index)
            });
            if !is_visible {
                continue;
            }
            let Some(position) = scene.node_position(index) else {
                continue;
            };
            let Some(center) = scene.node_bounds(index).map(|bounds| bounds.center()) else {
                continue;
            };
            visible.push(VisibleNode {
                index,
                position,
                center,
            });
        }
        let hidden = selected_ids.len().saturating_sub(visible.len());
        let hidden_note = if hidden == 0 {
            String::new()
        } else {
            format!("（另有 {hidden} 个隐藏成员未移动）")
        };
        let min_visible = match action {
            AlignmentAction::DistributeHorizontally | AlignmentAction::DistributeVertically => 3,
            AlignmentAction::Left | AlignmentAction::Top => 2,
        };
        if visible.len() < min_visible {
            let requirement = if min_visible == 3 {
                "等距至少需要 3 个当前可见的已选网元"
            } else {
                "对齐至少需要 2 个当前可见的已选网元"
            };
            self.set_arrange_notice(format!("{requirement}{hidden_note}"), NoticeTone::Neutral);
            return;
        }

        let finals = match selected_final_positions(&visible, action) {
            Ok(finals) => finals,
            Err(message) => {
                self.set_arrange_notice(format!("{message}{hidden_note}"), NoticeTone::Neutral);
                return;
            }
        };
        let updates = finals
            .iter()
            .copied()
            .filter(|(index, next)| {
                scene
                    .node_position(*index)
                    .is_some_and(|previous| previous != *next)
            })
            .collect::<Vec<_>>();
        if updates.is_empty() {
            self.set_arrange_notice(
                format!("所选可见网元已完成{}{hidden_note}", alignment_label(action)),
                NoticeTone::Neutral,
            );
            return;
        }
        if creates_full_overlap(scene, projection.map(Arc::as_ref), self.layers, &updates) {
            self.set_arrange_notice(
                format!(
                    "{}会让不同网元完全重合，已保留原布局{hidden_note}",
                    alignment_label(action)
                ),
                NoticeTone::Danger,
            );
            return;
        }

        let before_snapshot = self.geometry_snapshot();
        self.tile_pool.cancel_all();
        let report = if let Some(scene) = self.scene.as_mut() {
            match Arc::make_mut(scene).update_positions(&updates) {
                Ok(report) => report,
                Err(error) => {
                    self.set_arrange_error(format!("{}失败：{error}", alignment_label(action)));
                    return;
                }
            }
        } else {
            return;
        };
        if let Some(snapshot) = before_snapshot {
            self.record_geometry_snapshot(snapshot);
        }
        self.edit_version = self.edit_version.wrapping_add(1).max(1);
        self.refresh_modified();
        if let Some(projection) = self.projection.as_deref() {
            self.tile_cache
                .invalidate_world_rects(projection, &report.dirty_world_bounds);
        }
        self.handle_cache.clear();
        self.tiles.clear();
        self.visible_tile_keys = None;
        self.session_id = self.session_id.wrapping_add(1).max(1);
        self.projection = None;
        self.labels = None;
        self.zoom_preview = None;
        self.drag_candidate = None;
        self.marquee = None;
        self.pointer = None;
        self.space_down = false;
        self.hover = crate::canvas::Hover::None;
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        self.rebuild_groups();
        if self.camera.is_some() && self.canvas_logical_size.is_some() {
            self.rebuild_projection(self.base_projection_config(), None);
        } else {
            self.rebuild_labels();
            self.bump_revision();
            self.sync_model();
        }
        self.notice = Some(WorkbenchNotice {
            text: format!(
                "已{} {} 个网元{hidden_note} · {}",
                alignment_label(action),
                updates.len(),
                ui::shortcut_labels().undo_hint
            ),
            tone: NoticeTone::Success,
        });
        self.sync_model();
    }

    fn set_arrange_notice(&mut self, text: String, tone: NoticeTone) {
        self.notice = Some(WorkbenchNotice { text, tone });
        self.sync_model();
    }

    fn set_arrange_error(&mut self, text: String) {
        self.set_arrange_notice(text, NoticeTone::Danger);
    }
}

#[derive(Clone, Copy)]
struct VisibleNode {
    index: NodeIndex,
    position: WorldPoint,
    center: WorldPoint,
}

fn selected_final_positions(
    visible: &[VisibleNode],
    action: AlignmentAction,
) -> Result<Vec<(NodeIndex, WorldPoint)>, &'static str> {
    match action {
        AlignmentAction::Left => {
            let base_x = visible.first().expect("two visible nodes checked").center.x;
            Ok(visible
                .iter()
                .map(|node| {
                    (
                        node.index,
                        WorldPoint::new(
                            node.position.x + (base_x - node.center.x),
                            node.position.y,
                        ),
                    )
                })
                .collect())
        }
        AlignmentAction::Top => {
            let base_y = visible.first().expect("two visible nodes checked").center.y;
            Ok(visible
                .iter()
                .map(|node| {
                    (
                        node.index,
                        WorldPoint::new(
                            node.position.x,
                            node.position.y + (base_y - node.center.y),
                        ),
                    )
                })
                .collect())
        }
        AlignmentAction::DistributeHorizontally => {
            let mut ordered = visible.to_vec();
            ordered.sort_by(|left, right| {
                left.center
                    .x
                    .total_cmp(&right.center.x)
                    .then_with(|| left.center.y.total_cmp(&right.center.y))
                    .then_with(|| left.index.cmp(&right.index))
            });
            let first = ordered.first().expect("three visible nodes checked");
            let last = ordered.last().expect("three visible nodes checked");
            let span = last.center.x - first.center.x;
            if !span.is_finite() || span == 0.0 {
                return Err("两端网元横向中心重合，无法水平等距");
            }
            let step = span / (ordered.len() - 1) as f64;
            Ok(ordered
                .iter()
                .enumerate()
                .map(|(position_index, node)| {
                    if position_index == 0 || position_index + 1 == ordered.len() {
                        (node.index, node.position)
                    } else {
                        let target_center_x = first.center.x + step * position_index as f64;
                        (
                            node.index,
                            WorldPoint::new(
                                node.position.x + (target_center_x - node.center.x),
                                node.position.y,
                            ),
                        )
                    }
                })
                .collect())
        }
        AlignmentAction::DistributeVertically => {
            let mut ordered = visible.to_vec();
            ordered.sort_by(|left, right| {
                left.center
                    .y
                    .total_cmp(&right.center.y)
                    .then_with(|| left.center.x.total_cmp(&right.center.x))
                    .then_with(|| left.index.cmp(&right.index))
            });
            let first = ordered.first().expect("three visible nodes checked");
            let last = ordered.last().expect("three visible nodes checked");
            let span = last.center.y - first.center.y;
            if !span.is_finite() || span == 0.0 {
                return Err("两端网元纵向中心重合，无法垂直等距");
            }
            let step = span / (ordered.len() - 1) as f64;
            Ok(ordered
                .iter()
                .enumerate()
                .map(|(position_index, node)| {
                    if position_index == 0 || position_index + 1 == ordered.len() {
                        (node.index, node.position)
                    } else {
                        let target_center_y = first.center.y + step * position_index as f64;
                        (
                            node.index,
                            WorldPoint::new(
                                node.position.x,
                                node.position.y + (target_center_y - node.center.y),
                            ),
                        )
                    }
                })
                .collect())
        }
    }
}

fn creates_full_overlap(
    scene: &Scene,
    projection: Option<&topo_render::Projection>,
    layers: topo_core::LayerMask,
    updates: &[(NodeIndex, WorldPoint)],
) -> bool {
    let moved = updates
        .iter()
        .map(|(index, _)| *index)
        .collect::<HashSet<_>>();
    let mut occupied = HashSet::new();
    for (position, node) in scene.snapshot().nodes.iter().enumerate() {
        let index = position as NodeIndex;
        if moved.contains(&index) {
            continue;
        }
        let visible = projection.map_or(node.layers.bits() & layers.bits() != 0, |projection| {
            projection.node_draw_visible(index)
        });
        if !visible {
            continue;
        }
        if let Some(position) = scene.node_position(index) {
            occupied.insert(point_key(position));
        }
    }
    for (_, position) in updates {
        if !occupied.insert(point_key(*position)) {
            return true;
        }
    }
    false
}

fn point_key(point: WorldPoint) -> (u64, u64) {
    let normalize = |value: f64| {
        if value == 0.0 {
            0.0
        } else {
            value
        }
    };
    (normalize(point.x).to_bits(), normalize(point.y).to_bits())
}

const fn alignment_label(action: AlignmentAction) -> &'static str {
    match action {
        AlignmentAction::Left => "左对齐",
        AlignmentAction::Top => "上对齐",
        AlignmentAction::DistributeHorizontally => "水平等距",
        AlignmentAction::DistributeVertically => "垂直等距",
    }
}

#[cfg(test)]
mod tests {
    use super::{alignment_label, worker, LayoutTaskResult};
    use crate::analysis::{hierarchical_positions, LayoutMode, ViewMode};
    use crate::app::selection::selection_node_ids;
    use crate::app::{
        assert_representative_geometry_returns, boot, seed_representative_geometry_returns, update,
        AlignmentAction, AppState, DragState, Message, NavigationCategory, NoticeTone, RightTab,
        SceneOrigin, TemporaryReturnKind,
    };
    use crate::canvas::Selection;
    use crate::cli::CliOptions;
    use crate::pipeline::{
        load_builtin, load_pipeline, rearrange_layered_positions, rearrange_solution_positions,
        save_layout_copy, BuiltinNetwork, LoadedScene,
    };
    use iced::Size;
    use std::collections::HashSet;
    use std::fs;
    use std::path::PathBuf;
    use std::process;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
    use topo_core::Point as WorldPoint;
    use topo_render::{Camera, LogicalPoint, LogicalSize, Scene};

    fn state_from_loaded(loaded: LoadedScene, origin: Option<SceneOrigin>) -> AppState {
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

    fn state_for(entry: BuiltinNetwork) -> AppState {
        state_from_loaded(
            load_builtin(entry).expect("builtin fixture should load"),
            Some(SceneOrigin::Builtin(entry)),
        )
    }

    fn d3_state() -> AppState {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/bench/D3.topo.json");
        state_from_loaded(
            load_pipeline(&path).expect("D3 benchmark fixture should load"),
            None,
        )
    }

    fn branch_state(overrides: &[(&str, WorldPoint)]) -> AppState {
        let mut loaded = load_builtin(BuiltinNetwork::BranchHa).unwrap();
        let mut positions = loaded.layout.positions.clone();
        for (id, position) in overrides {
            let index = loaded.scene.node_index(id).unwrap() as usize;
            positions[index] = *position;
        }
        loaded.layout.positions = positions.clone();
        loaded.scene = Scene::from_validated(&loaded.package, &positions, &|| false).unwrap();
        state_from_loaded(loaded, Some(SceneOrigin::Builtin(BuiltinNetwork::BranchHa)))
    }

    fn alignment_state(positions: &[WorldPoint], layers: &[&[&str]]) -> AppState {
        assert_eq!(positions.len(), layers.len());
        let nodes = layers
            .iter()
            .enumerate()
            .map(|(offset, node_layers)| {
                serde_json::json!({
                    "id": format!("n{}", offset + 1),
                    "name": format!("N{}", offset + 1),
                    "tier": "unknown",
                    "status": "up",
                    "layers": node_layers,
                })
            })
            .collect::<Vec<_>>();
        let bytes = serde_json::to_vec(&serde_json::json!({
            "schema_version": "1.0",
            "network_id": "alignment",
            "name": "Alignment",
            "nodes": nodes,
            "ports": [],
            "links": [],
        }))
        .unwrap();
        let package =
            topo_core::validate_bytes(&bytes, &topo_core::Limits::default(), &|| false).unwrap();
        let mut layout = topo_layout::place(
            &package.snapshot,
            &topo_layout::LayoutOptions::default(),
            &|| false,
        )
        .unwrap();
        layout.positions = positions.to_vec();
        let scene = Scene::from_validated(&package, positions, &|| false).unwrap();
        state_from_loaded(
            LoadedScene {
                path: PathBuf::from("alignment.topo.json"),
                fixture_sha256: String::new(),
                package,
                layout,
                scene,
                phases: Default::default(),
            },
            None,
        )
    }

    fn node_position(state: &AppState, id: &str) -> WorldPoint {
        let scene = state.scene.as_ref().unwrap();
        let index = scene.node_index(id).unwrap();
        scene.node_position(index).unwrap()
    }

    fn positions(state: &AppState) -> Vec<WorldPoint> {
        state.scene.as_ref().unwrap().positions().to_vec()
    }

    fn select_nodes(state: &mut AppState, ids: &[&str]) {
        state.selection = Selection::Nodes {
            ids: ids
                .iter()
                .map(|id| (*id).to_owned())
                .collect::<Vec<_>>()
                .into(),
        };
        state.selection_sources.clear();
    }

    fn temp_layout_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "easy-topo-{label}-{}-{nanos}.topo.json",
            process::id()
        ))
    }

    fn pending_job(state: &AppState) -> (u64, LayoutTaskResult) {
        let pending = state
            .pending_layout
            .as_ref()
            .expect("async layout should be pending");
        let cancel = Arc::clone(&pending.cancel);
        let result = worker::run_layout_job(
            state.package.clone().unwrap(),
            state.initial_positions.clone(),
            pending.operation,
            cancel,
        );
        (pending.request_id, result)
    }

    fn finish_pending_layout(state: &mut AppState) -> LayoutTaskResult {
        let (request_id, result) = pending_job(state);
        let _ = update(
            state,
            Message::LayoutReady {
                request_id,
                result: Box::new(result.clone()),
            },
        );
        result
    }

    #[derive(Debug, PartialEq)]
    struct PreservedLayoutState {
        scene_ptr: usize,
        projection_ptr: Option<usize>,
        labels_ptr: Option<usize>,
        camera: Option<Camera>,
        selection: Selection,
        reveal_kind: Option<TemporaryReturnKind>,
        reveal_category: Option<NavigationCategory>,
        reveal_right_tab: Option<RightTab>,
        view_mode: ViewMode,
        undo_len: usize,
        can_redo: bool,
        edit_version: u64,
        modified: bool,
        session_id: u64,
        projection_generation: u64,
    }

    fn preserve_layout_state(state: &AppState) -> PreservedLayoutState {
        PreservedLayoutState {
            scene_ptr: Arc::as_ptr(state.scene.as_ref().expect("scene")) as usize,
            projection_ptr: state
                .projection
                .as_ref()
                .map(|projection| Arc::as_ptr(projection) as usize),
            labels_ptr: state
                .labels
                .as_ref()
                .map(|labels| Arc::as_ptr(labels) as usize),
            camera: state.camera,
            selection: state.selection.clone(),
            reveal_kind: state.temporary_returns.back().map(|previous| previous.kind),
            reveal_category: state
                .temporary_returns
                .back()
                .map(|previous| previous.navigation_category),
            reveal_right_tab: state
                .temporary_returns
                .back()
                .map(|previous| previous.right_tab),
            view_mode: state.view_mode,
            undo_len: state.geometry_history.undo_len(),
            can_redo: state.geometry_history.can_redo(),
            edit_version: state.edit_version,
            modified: state.modified,
            session_id: state.session_id,
            projection_generation: state.projection_generation,
        }
    }

    #[test]
    fn solution_rearrange_updates_history_dirty_redo_and_fit_through_update() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        let initial = positions(&state);
        let package = state.package.clone().unwrap();
        let expected = rearrange_solution_positions(&package, &|| false)
            .unwrap()
            .expect("branch HA has a semantic solution layout");

        let _ = state.set_layout(LayoutMode::Circular);
        let circular = positions(&state);
        assert_eq!(state.geometry_history.undo_len(), 1);
        state.camera = Some(Camera::new(WorldPoint::new(-900.0, 700.0), 0.2).unwrap());
        let _ = update(&mut state, Message::RearrangeSolution);

        assert_eq!(positions(&state), expected);
        assert_eq!(state.layout_mode, LayoutMode::Auto);
        assert_eq!(
            state.camera,
            Camera::fit_all(
                state.scene.as_ref().unwrap().bounds(),
                LogicalSize::new(800.0, 600.0),
                72.0,
            )
            .ok()
        );
        assert_eq!(state.geometry_history.undo_len(), 2);
        assert_eq!(state.notice.as_ref().unwrap().tone, NoticeTone::Success);
        assert!(state.notice.as_ref().unwrap().text.contains("忽略原坐标"));
        assert!(state.notice.as_ref().unwrap().text.contains("可撤销"));
        let rearranged_camera = state.camera.unwrap();
        let rearranged_version = state.edit_version;
        let rearranged_modified = state.modified;
        assert_eq!(state.modified, expected != state.saved_positions);

        let _ = update(&mut state, Message::UndoGeometry);
        assert_eq!(positions(&state), circular);
        assert_eq!(state.layout_mode, LayoutMode::Circular);
        assert_eq!(state.camera, Some(rearranged_camera));
        assert!(state.geometry_history.can_redo());
        let undo_len_after_undo = state.geometry_history.undo_len();
        let version_after_undo = state.edit_version;

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        assert_eq!(positions(&state), circular);
        assert_eq!(state.geometry_history.undo_len(), undo_len_after_undo);
        assert!(state.geometry_history.can_redo());
        assert_eq!(state.edit_version, version_after_undo);
        assert_eq!(state.notice.as_ref().unwrap().tone, NoticeTone::Neutral);

        let _ = update(&mut state, Message::RedoGeometry);
        assert_eq!(positions(&state), expected);
        assert_eq!(state.layout_mode, LayoutMode::Auto);

        let undo_len = state.geometry_history.undo_len();
        let version = state.edit_version;
        let modified = state.modified;
        let _ = state.rearrange_solution_layout();
        assert_eq!(positions(&state), expected);
        assert_eq!(state.geometry_history.undo_len(), undo_len);
        assert_eq!(state.edit_version, version);
        assert_eq!(state.modified, modified);
        assert!(!state.geometry_history.can_redo());
        assert_eq!(state.notice.as_ref().unwrap().tone, NoticeTone::Neutral);
        assert_eq!(
            rearranged_version + 2,
            version,
            "undo and redo bump once each"
        );
        assert!(rearranged_modified || expected == initial);
    }

    #[test]
    fn unchanged_layout_and_solution_rearrange_preserve_scene_caches_view_and_redo() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        let _ = update(&mut state, Message::UndoGeometry);
        assert!(state.geometry_history.can_redo());
        state
            .workbench
            .set_navigation_category(NavigationCategory::Redundancy);
        let _ = update(&mut state, Message::SelectNavigationBucket(0));
        let before = preserve_layout_state(&state);
        assert_eq!(before.reveal_kind, Some(TemporaryReturnKind::Navigation));

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Auto));

        assert_eq!(preserve_layout_state(&state), before);
        assert_eq!(state.layout_mode, LayoutMode::Auto);
        assert_eq!(state.notice.as_ref().unwrap().tone, NoticeTone::Neutral);
        assert!(state.notice.as_ref().unwrap().text.contains("一致"));

        let mut switched = state_for(BuiltinNetwork::BranchHa);
        let _ = update(&mut switched, Message::SetLayout(LayoutMode::Circular));
        let _ = update(&mut switched, Message::UndoGeometry);
        assert!(switched.geometry_history.can_redo());
        switched
            .workbench
            .set_navigation_category(NavigationCategory::Roles);
        let _ = update(&mut switched, Message::SelectNavigationBucket(0));
        let before_switch = preserve_layout_state(&switched);

        let _ = update(&mut switched, Message::SetLayout(LayoutMode::Original));

        assert_eq!(preserve_layout_state(&switched), before_switch);
        assert_eq!(switched.layout_mode, LayoutMode::Original);
        assert_eq!(switched.notice.as_ref().unwrap().tone, NoticeTone::Neutral);
        assert!(switched
            .notice
            .as_ref()
            .unwrap()
            .text
            .contains("坐标未变化"));

        let mut solution = state_for(BuiltinNetwork::BranchHa);
        let _ = update(&mut solution, Message::RearrangeSolution);
        let solution_positions = positions(&solution);
        let _ = update(&mut solution, Message::SetLayout(LayoutMode::Circular));
        assert_ne!(positions(&solution), solution_positions);
        let _ = update(&mut solution, Message::UndoGeometry);
        assert_eq!(positions(&solution), solution_positions);
        assert!(solution.geometry_history.can_redo());
        solution
            .workbench
            .set_navigation_category(NavigationCategory::Redundancy);
        let _ = update(&mut solution, Message::SelectNavigationBucket(0));
        let before_solution = preserve_layout_state(&solution);

        let _ = update(&mut solution, Message::RearrangeSolution);

        assert_eq!(preserve_layout_state(&solution), before_solution);
        assert_eq!(solution.notice.as_ref().unwrap().tone, NoticeTone::Neutral);
        assert!(solution.notice.as_ref().unwrap().text.contains("一致"));
    }

    #[test]
    fn only_applied_layout_geometry_clears_temporary_returns() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        state.solution_positions = Some(positions(&state));
        state.layout_force_async = true;
        seed_representative_geometry_returns(&mut state);

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Auto));
        assert_representative_geometry_returns(&state);
        let _ = update(&mut state, Message::RearrangeSolution);
        assert_representative_geometry_returns(&state);
        let original_positions = positions(&state);

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        assert_representative_geometry_returns(&state);
        let (first_request, first_result) = pending_job(&state);
        let _ = update(&mut state, Message::CancelLayout);
        assert_representative_geometry_returns(&state);
        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id: first_request,
                result: Box::new(first_result),
            },
        );
        assert_representative_geometry_returns(&state);

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        let (second_request, second_result) = pending_job(&state);
        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id: first_request,
                result: Box::new(LayoutTaskResult::Failed("stale".to_owned())),
            },
        );
        assert_eq!(
            state
                .pending_layout
                .as_ref()
                .map(|pending| pending.request_id),
            Some(second_request)
        );
        assert_representative_geometry_returns(&state);

        state.pending_layout.as_mut().unwrap().deadline = Instant::now() - Duration::from_millis(1);
        let _ = update(&mut state, Message::Tick(Instant::now()));
        assert!(state.pending_layout.is_none());
        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id: second_request,
                result: Box::new(second_result),
            },
        );
        assert_representative_geometry_returns(&state);

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        let failed_request = state
            .pending_layout
            .as_ref()
            .expect("async layout should be pending")
            .request_id;
        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id: failed_request,
                result: Box::new(LayoutTaskResult::Failed("boom".to_owned())),
            },
        );
        assert_representative_geometry_returns(&state);

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        let (ready_request, ready_result) = pending_job(&state);
        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id: ready_request,
                result: Box::new(ready_result),
            },
        );
        assert_ne!(positions(&state), original_positions);
        assert!(state.temporary_returns.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn unchanged_layout_click_commits_active_zoom_preview_into_projection() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        let _ = update(&mut state, Message::UndoGeometry);
        assert!(state.geometry_history.can_redo());
        let scene_ptr = Arc::as_ptr(state.scene.as_ref().unwrap()) as usize;
        let undo_len = state.geometry_history.undo_len();
        let edit_version = state.edit_version;
        let modified = state.modified;
        let selection = state.selection.clone();
        let initial_camera = state.camera.expect("loaded scene has a camera");

        state.update_zoom_preview(1.5, LogicalPoint::new(420.0, 310.0), true);
        let zoomed_camera = state.camera.expect("zoom preview updates the camera");
        assert_ne!(zoomed_camera, initial_camera);
        assert!(state.zoom_preview.is_some());
        let preview_projection_ptr = Arc::as_ptr(state.projection.as_ref().unwrap()) as usize;
        let projection_generation = state.projection_generation;

        let task = update(&mut state, Message::SetLayout(LayoutMode::Auto));

        assert_eq!(task.units(), 0);
        assert!(state.zoom_preview.is_none());
        assert_eq!(state.camera, Some(zoomed_camera));
        assert_eq!(state.projection.as_ref().unwrap().camera(), zoomed_camera);
        assert_ne!(
            Arc::as_ptr(state.projection.as_ref().unwrap()) as usize,
            preview_projection_ptr
        );
        assert_eq!(
            state.projection_generation,
            projection_generation.wrapping_add(1).max(1)
        );
        assert_eq!(state.layout_mode, LayoutMode::Auto);
        assert_eq!(
            Arc::as_ptr(state.scene.as_ref().unwrap()) as usize,
            scene_ptr
        );
        assert_eq!(state.geometry_history.undo_len(), undo_len);
        assert!(state.geometry_history.can_redo());
        assert_eq!(state.edit_version, edit_version);
        assert_eq!(state.modified, modified);
        assert_eq!(state.selection, selection);
    }

    #[test]
    fn d3_benchmark_uses_natural_async_task_and_rejects_cancelled_late_result() {
        let mut state = d3_state();
        assert!(!state.layout_force_async);
        let scene = state.scene.as_ref().expect("D3 scene loaded");
        assert_eq!(scene.node_count(), 3_000);
        assert_eq!(scene.link_count(), 9_000);
        assert!(state.layout_should_run_async());
        let before_positions = positions(&state);

        let first_task = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        assert_eq!(first_task.units(), 1);
        let (first_request, late_result) = pending_job(&state);
        assert!(matches!(
            late_result,
            LayoutTaskResult::Ready(ref prepared) if prepared.mode == LayoutMode::Circular
        ));

        let cancel_task = update(&mut state, Message::CancelLayout);
        assert_eq!(cancel_task.units(), 0);
        assert!(state.pending_layout.is_none());

        let second_task = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        assert_eq!(second_task.units(), 1);
        let second_request = state
            .pending_layout
            .as_ref()
            .expect("rearrange after cancel should create a new pending request")
            .request_id;
        assert_ne!(second_request, first_request);

        let late_task = update(
            &mut state,
            Message::LayoutReady {
                request_id: first_request,
                result: Box::new(late_result),
            },
        );
        assert_eq!(late_task.units(), 0);
        assert_eq!(
            state
                .pending_layout
                .as_ref()
                .map(|pending| pending.request_id),
            Some(second_request)
        );
        assert_eq!(positions(&state), before_positions);

        let (receipt_request, second_result) = pending_job(&state);
        assert_eq!(receipt_request, second_request);
        let expected_positions = match &second_result {
            LayoutTaskResult::Ready(prepared) => prepared.positions.clone(),
            result => panic!("D3 circular worker should finish, got {result:?}"),
        };
        let receipt_task = update(
            &mut state,
            Message::LayoutReady {
                request_id: second_request,
                result: Box::new(second_result),
            },
        );

        assert_eq!(receipt_task.units(), 0);
        assert!(state.pending_layout.is_none());
        assert_eq!(state.layout_mode, LayoutMode::Circular);
        assert_ne!(expected_positions, before_positions);
        assert_eq!(positions(&state), expected_positions);
        assert_eq!(state.geometry_history.undo_len(), 1);
        assert!(state.notice.as_ref().unwrap().text.contains("可撤销"));
    }

    #[test]
    fn hierarchical_first_uses_forced_semantic_layout_then_legacy_fallback() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        let _ = state.set_layout(LayoutMode::Circular);
        let package = state.package.clone().unwrap();
        let semantic = rearrange_layered_positions(&package, &|| false)
            .unwrap()
            .expect("branch HA supports forced layered placement");
        let _ = state.set_layout(LayoutMode::Hierarchical);
        assert_eq!(positions(&state), semantic);
        assert_eq!(state.layout_mode, LayoutMode::Hierarchical);

        let mut legacy = state_for(BuiltinNetwork::Sample);
        let legacy_package = legacy.package.clone().unwrap();
        assert!(matches!(
            rearrange_layered_positions(&legacy_package, &|| false),
            Ok(None)
        ));
        let legacy_snapshot = legacy.scene.as_ref().unwrap().snapshot().clone();
        let expected = hierarchical_positions(&legacy_snapshot, &legacy.initial_positions);
        let _ = legacy.set_layout(LayoutMode::Hierarchical);
        assert_eq!(positions(&legacy), expected);
        assert_eq!(legacy.layout_mode, LayoutMode::Hierarchical);
    }

    #[test]
    fn async_layout_message_entry_handles_all_modes_and_solution_results() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        state.layout_force_async = true;

        for (message, expected_mode, expected_label) in [
            (
                Message::SetLayout(LayoutMode::Circular),
                LayoutMode::Circular,
                "环形",
            ),
            (
                Message::SetLayout(LayoutMode::Original),
                LayoutMode::Original,
                "原始坐标",
            ),
            (
                Message::SetLayout(LayoutMode::Hierarchical),
                LayoutMode::Hierarchical,
                "分层",
            ),
            (
                Message::SetLayout(LayoutMode::Circular),
                LayoutMode::Circular,
                "环形",
            ),
            (
                Message::SetLayout(LayoutMode::Auto),
                LayoutMode::Auto,
                "自动",
            ),
        ] {
            let before_positions = positions(&state);
            let _ = update(&mut state, message);
            let pending = state
                .pending_layout
                .as_ref()
                .expect("large layout request should enter the async path");
            assert_eq!(pending.label(), expected_label);
            assert!(state.notice.as_ref().unwrap().text.contains("正在重排"));
            let result = finish_pending_layout(&mut state);
            assert!(matches!(
                result,
                LayoutTaskResult::Ready(ref prepared) if prepared.mode == expected_mode
            ));
            assert!(state.pending_layout.is_none());
            assert_eq!(state.layout_mode, expected_mode);
            if positions(&state) != before_positions {
                assert!(state.notice.as_ref().unwrap().text.contains("可撤销"));
            } else {
                assert_eq!(state.notice.as_ref().unwrap().tone, NoticeTone::Neutral);
            }
        }

        let _ = update(&mut state, Message::RearrangeSolution);
        let pending = state
            .pending_layout
            .as_ref()
            .expect("solution rearrange should enter the async path");
        assert_eq!(pending.label(), "按方案重排");
        let result = finish_pending_layout(&mut state);
        assert!(matches!(
            result,
            LayoutTaskResult::Ready(ref prepared) if prepared.mode == LayoutMode::Auto
        ));
        assert!(state.pending_layout.is_none());
        assert_eq!(state.layout_mode, LayoutMode::Auto);
    }

    #[test]
    fn async_layout_cancel_blocks_reentry_and_discards_late_ready_without_retry() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        state.layout_force_async = true;
        state.load_request = None;
        state.retry_request = None;
        state.load_error = None;
        state.load_cancel = None;
        let before = preserve_layout_state(&state);
        let scene_origin = state.scene_origin;

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        let pending = state.pending_layout.as_ref().expect("pending layout");
        let request_id = pending.request_id;
        let cancel = Arc::clone(&pending.cancel);
        let (_, late_result) = pending_job(&state);

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Hierarchical));
        let _ = update(&mut state, Message::RearrangeSolution);
        let _ = update(&mut state, Message::AlignSelection(AlignmentAction::Left));
        let _ = update(&mut state, Message::UndoGeometry);
        let _ = update(&mut state, Message::RedoGeometry);
        let _ = update(&mut state, Message::SaveAndContinue);
        let _ = update(&mut state, Message::RetryLoad);
        let _ = update(
            &mut state,
            Message::OpenBuiltin(BuiltinNetwork::ProviderWan),
        );

        assert_eq!(
            state
                .pending_layout
                .as_ref()
                .map(|pending| pending.request_id),
            Some(request_id)
        );
        assert_eq!(preserve_layout_state(&state), before);
        assert_eq!(state.scene_origin, scene_origin);
        assert!(state.notice.as_ref().unwrap().text.contains("正在重排"));
        assert!(!state.loading);
        assert!(state.load_request.is_none());
        assert!(state.retry_request.is_none());
        assert!(state.load_error.is_none());

        let escape = iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            modified_key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Escape),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        };
        let _ = update(&mut state, Message::Keyboard(escape));

        assert!(state.pending_layout.is_none());
        assert!(cancel.load(Ordering::Acquire));
        assert_eq!(preserve_layout_state(&state), before);
        assert_eq!(state.scene_origin, scene_origin);
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.text.as_str()),
            Some("已取消重排，当前图保持不变")
        );
        assert!(state.load_request.is_none());
        assert!(state.retry_request.is_none());
        assert!(state.load_error.is_none());

        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id,
                result: Box::new(late_result),
            },
        );

        assert_eq!(preserve_layout_state(&state), before);
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.text.as_str()),
            Some("已取消重排，当前图保持不变")
        );
    }

    #[test]
    fn delayed_async_layout_results_cannot_cross_requests_packages_or_epochs() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        state.layout_force_async = true;
        let original = preserve_layout_state(&state);

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        let (old_request, old_result) = pending_job(&state);
        let _ = update(&mut state, Message::CancelLayout);

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Hierarchical));
        let pending = state.pending_layout.as_ref().expect("new pending layout");
        let new_request = pending.request_id;
        assert_ne!(new_request, old_request);
        let stale_cancel = Arc::clone(&pending.cancel);

        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id: old_request,
                result: Box::new(old_result.clone()),
            },
        );
        assert_eq!(
            state
                .pending_layout
                .as_ref()
                .map(|pending| pending.request_id),
            Some(new_request)
        );
        assert_eq!(preserve_layout_state(&state), original);

        state.accept_normal_loaded(
            load_builtin(BuiltinNetwork::ProviderWan).unwrap(),
            Some(SceneOrigin::Builtin(BuiltinNetwork::ProviderWan)),
        );
        assert!(state.pending_layout.is_none());
        assert!(stale_cancel.load(Ordering::Acquire));
        let provider_scene = Arc::clone(state.scene.as_ref().unwrap());
        let provider_positions = provider_scene.positions().to_vec();
        assert_eq!(
            provider_scene.snapshot().network_id,
            "provider-wan-datacom-demo"
        );

        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id: old_request,
                result: Box::new(old_result),
            },
        );
        assert!(Arc::ptr_eq(state.scene.as_ref().unwrap(), &provider_scene));
        assert_eq!(
            positions(&state),
            provider_positions,
            "old package callback must not replace the newly loaded scene"
        );
        assert!(!state.geometry_history.can_undo());
        assert!(!state.modified);

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        let pending = state
            .pending_layout
            .as_ref()
            .expect("provider pending layout");
        let provider_request = pending.request_id;
        assert_ne!(provider_request, old_request);
        assert_eq!(
            pending.label(),
            "环形",
            "new package should have an independent async request"
        );

        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id: old_request,
                result: Box::new(LayoutTaskResult::Failed("late old scene".to_owned())),
            },
        );
        assert_eq!(
            state
                .pending_layout
                .as_ref()
                .map(|pending| pending.request_id),
            Some(provider_request)
        );
        assert!(Arc::ptr_eq(state.scene.as_ref().unwrap(), &provider_scene));

        let (same_request, provider_result) = pending_job(&state);
        assert_eq!(same_request, provider_request);
        state.edit_version = state.edit_version.wrapping_add(1).max(1);
        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id: same_request,
                result: Box::new(provider_result),
            },
        );

        assert!(state.pending_layout.is_none());
        assert!(Arc::ptr_eq(state.scene.as_ref().unwrap(), &provider_scene));
        assert_eq!(positions(&state), provider_positions);
        assert!(!state.geometry_history.can_undo());
        assert!(!state.modified);
        assert!(state.notice.as_ref().unwrap().text.contains("过期"));
    }

    #[test]
    fn async_layout_timeout_failure_and_late_results_keep_graph_and_history_clean() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        state.layout_force_async = true;
        let before = preserve_layout_state(&state);

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        let (request_id, ready_result) = pending_job(&state);
        state.pending_layout.as_mut().unwrap().deadline = Instant::now() - Duration::from_millis(1);
        let _ = update(&mut state, Message::Tick(Instant::now()));

        assert!(state.pending_layout.is_none());
        assert_eq!(preserve_layout_state(&state), before);
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.text.as_str()),
            Some("重排超时，当前图保持不变")
        );

        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id,
                result: Box::new(ready_result),
            },
        );
        assert_eq!(preserve_layout_state(&state), before);
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.text.as_str()),
            Some("重排超时，当前图保持不变")
        );

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        let (request_id, ready_result) = pending_job(&state);
        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id,
                result: Box::new(LayoutTaskResult::Failed("boom".to_owned())),
            },
        );

        assert!(state.pending_layout.is_none());
        assert_eq!(preserve_layout_state(&state), before);
        let failure_notice = state.notice.as_ref().unwrap();
        assert_eq!(failure_notice.tone, NoticeTone::Danger);
        assert!(failure_notice.text.contains("环形布局失败"));
        assert!(failure_notice.text.contains("boom"));

        let _ = update(
            &mut state,
            Message::LayoutReady {
                request_id,
                result: Box::new(ready_result),
            },
        );
        assert_eq!(preserve_layout_state(&state), before);
        assert_eq!(state.notice.as_ref().unwrap().tone, NoticeTone::Danger);
    }

    #[test]
    fn legacy_package_rearrange_is_a_clean_noop_and_all_four_modes_remain_available() {
        let mut state = state_for(BuiltinNetwork::Sample);
        let before_positions = positions(&state);
        let before_camera = state.camera;
        let before_version = state.edit_version;
        let before_modified = state.modified;
        let package = state.package.clone().unwrap();
        assert!(matches!(
            rearrange_solution_positions(&package, &|| false),
            Ok(None)
        ));

        let _ = state.rearrange_solution_layout();
        assert_eq!(positions(&state), before_positions);
        assert_eq!(state.layout_mode, LayoutMode::Auto);
        assert_eq!(state.camera, before_camera);
        assert_eq!(state.edit_version, before_version);
        assert_eq!(state.modified, before_modified);
        assert!(!state.geometry_history.can_undo());
        assert!(state.notice.as_ref().unwrap().text.contains("没有可用"));

        for mode in LayoutMode::ALL {
            let _ = state.set_layout(mode);
            assert_eq!(state.layout_mode, mode);
            let history_len = state.geometry_history.undo_len();
            let version = state.edit_version;
            let _ = state.set_layout(mode);
            assert_eq!(state.geometry_history.undo_len(), history_len);
            assert_eq!(state.edit_version, version);
        }
    }

    #[test]
    fn alignment_uses_first_selected_visible_center_and_preserves_camera_selection_history() {
        let mut state = alignment_state(
            &[
                WorldPoint::new(0.0, 0.0),
                WorldPoint::new(100.0, 40.0),
                WorldPoint::new(50.0, 80.0),
                WorldPoint::new(200.0, 120.0),
            ],
            &[&["physical"], &["physical"], &["physical"], &["physical"]],
        );
        select_nodes(&mut state, &["n2", "n1", "n3"]);
        let camera = state.camera.unwrap();
        let version = state.edit_version;

        let _ = update(&mut state, Message::AlignSelection(AlignmentAction::Left));

        assert_eq!(node_position(&state, "n2"), WorldPoint::new(100.0, 40.0));
        assert_eq!(node_position(&state, "n1"), WorldPoint::new(100.0, 0.0));
        assert_eq!(node_position(&state, "n3"), WorldPoint::new(100.0, 80.0));
        assert_eq!(node_position(&state, "n4"), WorldPoint::new(200.0, 120.0));
        assert_eq!(state.camera, Some(camera));
        assert_eq!(selection_node_ids(&state.selection), vec!["n2", "n1", "n3"]);
        assert_eq!(state.edit_version, version.wrapping_add(1));
        assert_eq!(state.geometry_history.undo_len(), 1);
        assert!(state.modified);
        assert!(state
            .notice
            .as_ref()
            .unwrap()
            .text
            .contains(alignment_label(AlignmentAction::Left)));

        let history_len = state.geometry_history.undo_len();
        let version = state.edit_version;
        state.align_selection(AlignmentAction::Left);
        assert_eq!(state.geometry_history.undo_len(), history_len);
        assert_eq!(state.edit_version, version);
        assert_eq!(state.notice.as_ref().unwrap().tone, NoticeTone::Neutral);

        state.undo_geometry();
        assert_eq!(node_position(&state, "n1"), WorldPoint::new(0.0, 0.0));
        assert_eq!(state.camera, Some(camera));
        state.redo_geometry();
        assert_eq!(node_position(&state, "n1"), WorldPoint::new(100.0, 0.0));
        assert_eq!(state.camera, Some(camera));
    }

    #[test]
    fn top_align_and_both_distributions_use_stable_coordinate_order_and_keep_endpoints() {
        let mut top_state = alignment_state(
            &[
                WorldPoint::new(0.0, 0.0),
                WorldPoint::new(100.0, 40.0),
                WorldPoint::new(50.0, 80.0),
            ],
            &[&["physical"], &["physical"], &["physical"]],
        );
        select_nodes(&mut top_state, &["n3", "n2", "n1"]);
        top_state.align_selection(AlignmentAction::Top);
        assert_eq!(node_position(&top_state, "n3"), WorldPoint::new(50.0, 80.0));
        assert_eq!(
            node_position(&top_state, "n2"),
            WorldPoint::new(100.0, 80.0)
        );
        assert_eq!(node_position(&top_state, "n1"), WorldPoint::new(0.0, 80.0));

        let mut horizontal = alignment_state(
            &[
                WorldPoint::new(0.0, 0.0),
                WorldPoint::new(10.0, 30.0),
                WorldPoint::new(10.0, 10.0),
                WorldPoint::new(100.0, 20.0),
            ],
            &[&["physical"], &["physical"], &["physical"], &["physical"]],
        );
        select_nodes(&mut horizontal, &["n1", "n2", "n3", "n4"]);
        horizontal.align_selection(AlignmentAction::DistributeHorizontally);
        assert_eq!(node_position(&horizontal, "n1"), WorldPoint::new(0.0, 0.0));
        assert_eq!(node_position(&horizontal, "n3").y, 10.0);
        assert!((node_position(&horizontal, "n3").x - 100.0 / 3.0).abs() < 1.0e-9);
        assert_eq!(node_position(&horizontal, "n2").y, 30.0);
        assert!((node_position(&horizontal, "n2").x - 200.0 / 3.0).abs() < 1.0e-9);
        assert_eq!(
            node_position(&horizontal, "n4"),
            WorldPoint::new(100.0, 20.0)
        );

        let mut vertical = alignment_state(
            &[
                WorldPoint::new(0.0, 0.0),
                WorldPoint::new(30.0, 10.0),
                WorldPoint::new(10.0, 10.0),
                WorldPoint::new(20.0, 100.0),
            ],
            &[&["physical"], &["physical"], &["physical"], &["physical"]],
        );
        select_nodes(&mut vertical, &["n1", "n2", "n3", "n4"]);
        vertical.align_selection(AlignmentAction::DistributeVertically);
        assert_eq!(node_position(&vertical, "n1"), WorldPoint::new(0.0, 0.0));
        assert_eq!(node_position(&vertical, "n3").x, 10.0);
        assert!((node_position(&vertical, "n3").y - 100.0 / 3.0).abs() < 1.0e-9);
        assert_eq!(node_position(&vertical, "n2").x, 30.0);
        assert!((node_position(&vertical, "n2").y - 200.0 / 3.0).abs() < 1.0e-9);
        assert_eq!(node_position(&vertical, "n4"), WorldPoint::new(20.0, 100.0));
    }

    #[test]
    fn alignment_reports_insufficient_nodes_overlap_and_active_drag_without_history() {
        let mut two = alignment_state(
            &[WorldPoint::new(0.0, 0.0), WorldPoint::new(100.0, 0.0)],
            &[&["physical"], &["physical"]],
        );
        select_nodes(&mut two, &["n1", "n2"]);
        two.align_selection(AlignmentAction::DistributeHorizontally);
        assert!(two.notice.as_ref().unwrap().text.contains("至少需要 3 个"));
        assert_eq!(node_position(&two, "n1"), WorldPoint::new(0.0, 0.0));
        assert!(!two.geometry_history.can_undo());

        let version = two.edit_version;
        two.align_selection(AlignmentAction::Left);
        assert_eq!(node_position(&two, "n1"), WorldPoint::new(0.0, 0.0));
        assert_eq!(node_position(&two, "n2"), WorldPoint::new(100.0, 0.0));
        assert_eq!(two.edit_version, version);
        assert!(!two.geometry_history.can_undo());
        assert!(two.notice.as_ref().unwrap().text.contains("完全重合"));

        let mut same_axis = alignment_state(
            &[
                WorldPoint::new(10.0, 0.0),
                WorldPoint::new(10.0, 30.0),
                WorldPoint::new(10.0, 80.0),
            ],
            &[&["physical"], &["physical"], &["physical"]],
        );
        select_nodes(&mut same_axis, &["n1", "n2", "n3"]);
        same_axis.align_selection(AlignmentAction::DistributeHorizontally);
        assert!(same_axis.notice.as_ref().unwrap().text.contains("中心重合"));
        assert!(!same_axis.geometry_history.can_undo());

        let mut dragging = alignment_state(
            &[WorldPoint::new(0.0, 0.0), WorldPoint::new(100.0, 40.0)],
            &[&["physical"], &["physical"]],
        );
        select_nodes(&mut dragging, &["n1", "n2"]);
        let positions_before = positions(&dragging);
        dragging.drag = Some(DragState {
            group_id: None,
            start_pointer: LogicalPoint::new(0.0, 0.0),
            start_positions: Vec::new(),
            moving_nodes: Vec::new(),
            moving_links: Vec::new(),
            delta_world: WorldPoint::new(0.0, 0.0),
        });
        dragging.align_selection(AlignmentAction::Left);
        assert!(dragging.drag.is_some());
        assert_eq!(positions(&dragging), positions_before);
        assert!(!dragging.geometry_history.can_undo());
        assert!(dragging.notice.as_ref().unwrap().text.contains("尚未提交"));
    }

    #[test]
    fn alignment_moves_only_visible_members_and_keeps_hidden_selection_members() {
        let mut state = alignment_state(
            &[
                WorldPoint::new(0.0, 0.0),
                WorldPoint::new(10.0, 20.0),
                WorldPoint::new(50.0, 40.0),
            ],
            &[&["physical"], &["l3"], &["physical"]],
        );
        state.set_view(ViewMode::Physical);
        select_nodes(&mut state, &["n1", "n2", "n3"]);
        let hidden_before = node_position(&state, "n2");
        state.align_selection(AlignmentAction::Left);
        assert_eq!(node_position(&state, "n1"), WorldPoint::new(0.0, 0.0));
        assert_eq!(node_position(&state, "n2"), hidden_before);
        assert_eq!(node_position(&state, "n3"), WorldPoint::new(0.0, 40.0));
        assert_eq!(selection_node_ids(&state.selection), vec!["n1", "n2", "n3"]);
        assert_eq!(state.selection_counts().hidden, 1);
        assert!(state
            .notice
            .as_ref()
            .unwrap()
            .text
            .contains("另有 1 个隐藏成员未移动"));
        assert_eq!(state.geometry_history.undo_len(), 1);
    }

    #[test]
    fn aligned_layout_saves_and_reopens_with_exact_coordinates_and_clean_history() {
        let mut state = branch_state(&[
            ("n01", WorldPoint::new(-120.0, -40.0)),
            ("n02", WorldPoint::new(80.0, 20.0)),
            ("n03", WorldPoint::new(160.0, 120.0)),
        ]);
        select_nodes(&mut state, &["n02", "n01", "n03"]);
        state.align_selection(AlignmentAction::Left);
        let expected = positions(&state);
        let path = temp_layout_path("aligned");

        save_layout_copy(&path, state.scene.as_ref().unwrap()).unwrap();
        let reopened = load_pipeline(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert_eq!(reopened.scene.positions(), expected.as_slice());

        let reopened_state = state_from_loaded(reopened, None);
        assert_eq!(positions(&reopened_state), expected);
        assert_eq!(reopened_state.layout_mode, LayoutMode::Auto);
        assert!(!reopened_state.modified);
        assert!(!reopened_state.geometry_history.can_undo());
        assert_eq!(
            positions(&reopened_state)
                .iter()
                .map(|point| (point.x.to_bits(), point.y.to_bits()))
                .collect::<HashSet<_>>(),
            expected
                .iter()
                .map(|point| (point.x.to_bits(), point.y.to_bits()))
                .collect()
        );
    }
}
