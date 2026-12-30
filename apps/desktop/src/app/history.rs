use topo_core::Point as WorldPoint;

use crate::analysis::LayoutMode;

use super::AppState;

pub(super) const GEOMETRY_HISTORY_LIMIT: usize = 12;

#[derive(Clone)]
pub(super) struct GeometrySnapshot {
    pub(super) positions: Vec<WorldPoint>,
    pub(super) layout_mode: LayoutMode,
}

#[derive(Default)]
pub(super) struct GeometryHistory {
    undo: Vec<GeometrySnapshot>,
    redo: Vec<GeometrySnapshot>,
}

impl GeometryHistory {
    pub(super) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub(super) fn record(&mut self, snapshot: GeometrySnapshot) {
        push_bounded(&mut self.undo, snapshot);
        self.redo.clear();
    }

    pub(super) fn undo_target(&self) -> Option<&GeometrySnapshot> {
        self.undo.last()
    }

    pub(super) fn redo_target(&self) -> Option<&GeometrySnapshot> {
        self.redo.last()
    }

    pub(super) fn commit_undo(&mut self, current: GeometrySnapshot) -> GeometrySnapshot {
        let target = self.undo.pop().expect("undo candidate checked");
        push_bounded(&mut self.redo, current);
        target
    }

    pub(super) fn commit_redo(&mut self, current: GeometrySnapshot) -> GeometrySnapshot {
        let target = self.redo.pop().expect("redo candidate checked");
        push_bounded(&mut self.undo, current);
        target
    }

    #[cfg(test)]
    pub(super) fn undo_len(&self) -> usize {
        self.undo.len()
    }
}

fn push_bounded(stack: &mut Vec<GeometrySnapshot>, snapshot: GeometrySnapshot) {
    if stack.len() >= GEOMETRY_HISTORY_LIMIT {
        stack.remove(0);
    }
    stack.push(snapshot);
}

impl AppState {
    pub(super) fn geometry_snapshot(&self) -> Option<GeometrySnapshot> {
        Some(GeometrySnapshot {
            positions: self.scene.as_ref()?.positions().to_vec(),
            layout_mode: self.layout_mode,
        })
    }

    pub(super) fn record_geometry_snapshot(&mut self, snapshot: GeometrySnapshot) {
        self.geometry_history.record(snapshot);
        self.clear_temporary_returns();
        self.cancel_aggregate_click();
    }

    pub(super) fn undo_geometry(&mut self) {
        let Some(snapshot) = self.geometry_history.undo_target() else {
            self.notice = Some(super::WorkbenchNotice {
                text: "没有可撤销的布局更改".to_owned(),
                tone: super::NoticeTone::Neutral,
            });
            return;
        };
        let Some(package) = self.package.clone() else {
            return;
        };
        let layout_mode = snapshot.layout_mode;
        let positions = snapshot.positions.clone();
        let Ok(scene) = topo_render::Scene::from_validated(&package, &positions, &|| false) else {
            self.notice = Some(super::WorkbenchNotice {
                text: "无法撤销上一次布局更改".to_owned(),
                tone: super::NoticeTone::Danger,
            });
            return;
        };
        let Some(current) = self.geometry_snapshot() else {
            return;
        };
        let _ = self.geometry_history.commit_undo(current);
        self.apply_geometry_snapshot(scene, layout_mode);
        self.notice = Some(super::WorkbenchNotice {
            text: "已撤销布局更改".to_owned(),
            tone: super::NoticeTone::Success,
        });
    }

    pub(super) fn redo_geometry(&mut self) {
        let Some(snapshot) = self.geometry_history.redo_target() else {
            self.notice = Some(super::WorkbenchNotice {
                text: "没有可重做的布局更改".to_owned(),
                tone: super::NoticeTone::Neutral,
            });
            return;
        };
        let Some(package) = self.package.clone() else {
            return;
        };
        let layout_mode = snapshot.layout_mode;
        let positions = snapshot.positions.clone();
        let Ok(scene) = topo_render::Scene::from_validated(&package, &positions, &|| false) else {
            self.notice = Some(super::WorkbenchNotice {
                text: "无法重做上一次布局更改".to_owned(),
                tone: super::NoticeTone::Danger,
            });
            return;
        };
        let Some(current) = self.geometry_snapshot() else {
            return;
        };
        let _ = self.geometry_history.commit_redo(current);
        self.apply_geometry_snapshot(scene, layout_mode);
        self.notice = Some(super::WorkbenchNotice {
            text: "已重做布局更改".to_owned(),
            tone: super::NoticeTone::Success,
        });
    }

    fn apply_geometry_snapshot(&mut self, scene: topo_render::Scene, layout_mode: LayoutMode) {
        self.tile_pool.cancel_all();
        self.tile_cache.clear();
        self.handle_cache.clear();
        self.tiles.clear();
        self.visible_tile_keys = None;
        self.session_id = self.session_id.wrapping_add(1).max(1);
        self.zoom_preview = None;
        let _ = self.discard_pointer_interaction();
        self.clear_temporary_returns();
        self.hover = crate::canvas::Hover::None;
        if matches!(self.selection, crate::canvas::Selection::Aggregate { .. }) {
            self.clear_selection();
        }
        self.scene = Some(std::sync::Arc::new(scene));
        self.layout_mode = layout_mode;
        self.rebuild_groups();
        self.edit_version = self.edit_version.wrapping_add(1).max(1);
        self.refresh_modified();
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        if self.camera.is_some() && self.canvas_logical_size.is_some() {
            self.rebuild_projection(self.base_projection_config(), None);
        } else {
            self.fit_all();
            self.rebuild_labels();
            self.bump_revision();
            self.sync_model();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{GeometryHistory, GeometrySnapshot, GEOMETRY_HISTORY_LIMIT};
    use crate::analysis::LayoutMode;
    use topo_core::Point as WorldPoint;

    fn snapshot(x: f64) -> GeometrySnapshot {
        GeometrySnapshot {
            positions: vec![WorldPoint::new(x, 0.0)],
            layout_mode: LayoutMode::Auto,
        }
    }

    #[test]
    fn history_is_bounded_and_records_undo_redo_targets() {
        let mut history = GeometryHistory::default();
        assert!(!history.can_undo());
        assert!(!history.can_redo());

        for index in 0..GEOMETRY_HISTORY_LIMIT + 3 {
            history.record(snapshot(index as f64));
        }
        assert_eq!(history.undo_len(), GEOMETRY_HISTORY_LIMIT);
        assert_eq!(
            history.undo_target().unwrap().positions[0].x,
            (GEOMETRY_HISTORY_LIMIT + 2) as f64
        );

        let undone = history.commit_undo(snapshot(100.0));
        assert_eq!(undone.positions[0].x, (GEOMETRY_HISTORY_LIMIT + 2) as f64);
        assert!(history.can_redo());

        let redone = history.commit_redo(snapshot(101.0));
        assert_eq!(redone.positions[0].x, 100.0);
    }

    #[test]
    fn a_new_record_clears_redo_history() {
        let mut history = GeometryHistory::default();
        history.record(snapshot(1.0));
        let undone = history.commit_undo(snapshot(2.0));
        assert_eq!(undone.positions[0].x, 1.0);
        assert!(history.can_redo());

        history.record(snapshot(3.0));
        assert!(history.can_undo());
        assert!(!history.can_redo());
    }
}
