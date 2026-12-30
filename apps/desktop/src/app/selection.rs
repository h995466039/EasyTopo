use std::collections::HashSet;
use std::sync::Arc;

use topo_core::{LayerMask, NodeIndex};
use topo_render::{Camera, DetailLevel, LogicalPoint, Projection, Scene, WorldRect};

use crate::canvas::{MarqueeMode, Selection, SelectionMarquee};
use crate::pipeline::{group_descendant_node_indices, GroupBox};

use super::AppState;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SelectionCounts {
    pub(super) total: usize,
    pub(super) hidden: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct SelectionSources {
    whole_group_ids: Vec<String>,
}

impl SelectionSources {
    pub(super) fn clear(&mut self) {
        self.whole_group_ids.clear();
    }

    fn replace(&mut self, group_ids: Vec<String>) {
        self.whole_group_ids.clear();
        for group_id in group_ids {
            if !self.whole_group_ids.contains(&group_id) {
                self.whole_group_ids.push(group_id);
            }
        }
    }
}

pub(super) fn selection_node_ids(selection: &Selection) -> Vec<&str> {
    match selection {
        Selection::Node { id } => vec![id.as_str()],
        Selection::Nodes { ids } => ids.iter().map(String::as_str).collect(),
        Selection::Group { member_ids, .. } | Selection::Aggregate { member_ids, .. } => {
            member_ids.iter().map(String::as_str).collect()
        }
        Selection::None | Selection::Link { .. } | Selection::Port { .. } => Vec::new(),
    }
}

pub(super) fn selection_counts(
    scene: &Scene,
    layers: LayerMask,
    selection: &Selection,
) -> SelectionCounts {
    let snapshot = scene.snapshot();
    let mut counts = SelectionCounts::default();
    for id in selection_node_ids(selection) {
        let Some(index) = scene.node_index(id) else {
            continue;
        };
        let Some(node) = snapshot.nodes.get(index as usize) else {
            continue;
        };
        counts.total += 1;
        if node.layers.bits() & layers.bits() == 0 {
            counts.hidden += 1;
        }
    }
    counts
}

pub(super) fn selection_from_node_ids(ids: Vec<String>) -> Selection {
    let mut seen = HashSet::with_capacity(ids.len());
    let ids = ids
        .into_iter()
        .filter(|id| seen.insert(id.clone()))
        .collect::<Vec<_>>();
    match ids.len() {
        0 => Selection::None,
        1 => Selection::Node {
            id: ids.into_iter().next().expect("length checked"),
        },
        _ => Selection::Nodes {
            ids: Arc::from(ids),
        },
    }
}

pub(super) fn apply_selection_hits(
    selection: &Selection,
    hits: &[String],
    mode: MarqueeMode,
    object_toggle: bool,
) -> Selection {
    let mut selected = selection_node_ids(selection)
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut present = selected.iter().cloned().collect::<HashSet<_>>();
    match mode {
        MarqueeMode::Replace => {
            selected.clear();
            present.clear();
            for hit in hits {
                if present.insert(hit.clone()) {
                    selected.push(hit.clone());
                }
            }
        }
        MarqueeMode::Add => {
            for hit in hits {
                if present.insert(hit.clone()) {
                    selected.push(hit.clone());
                }
            }
        }
        MarqueeMode::Toggle if object_toggle => {
            let all_selected =
                !hits.is_empty() && hits.iter().all(|hit| present.contains(hit.as_str()));
            if all_selected {
                let toggle = hits.iter().map(String::as_str).collect::<HashSet<_>>();
                selected.retain(|id| !toggle.contains(id.as_str()));
            } else {
                for hit in hits {
                    if present.insert(hit.clone()) {
                        selected.push(hit.clone());
                    }
                }
            }
        }
        MarqueeMode::Toggle => {
            let toggle = hits.iter().map(String::as_str).collect::<HashSet<_>>();
            selected.retain(|id| !toggle.contains(id.as_str()));
            for hit in hits {
                if present.remove(hit) {
                    continue;
                }
                present.insert(hit.clone());
                selected.push(hit.clone());
            }
        }
    }
    selection_from_node_ids(selected)
}

pub(super) fn marquee_node_indices(
    scene: &Scene,
    projection: &Projection,
    start: LogicalPoint,
    end: LogicalPoint,
) -> Vec<NodeIndex> {
    let min_x = start.x.min(end.x);
    let min_y = start.y.min(end.y);
    let max_x = start.x.max(end.x);
    let max_y = start.y.max(end.y);
    if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
        return Vec::new();
    }

    let mut indices = Vec::new();
    if projection.detail_level() == DetailLevel::Overview {
        let Ok(Some(view)) = projection.aggregate_view(scene, &|| false) else {
            return indices;
        };
        for representation in &view.representations {
            let center = projection.world_to_logical(representation.center_world);
            if !logical_point_in_rect(center, min_x, min_y, max_x, max_y) {
                continue;
            }
            for &index in &representation.member_indices {
                if projection.node_draw_visible(index)
                    && scene.snapshot().nodes.get(index as usize).is_some()
                {
                    indices.push(index);
                }
            }
        }
    } else {
        let first = projection.logical_to_world(LogicalPoint::new(min_x, min_y));
        let second = projection.logical_to_world(LogicalPoint::new(max_x, max_y));
        let world_rect = WorldRect::new(
            first.x.min(second.x),
            first.y.min(second.y),
            first.x.max(second.x),
            first.y.max(second.y),
        );
        for index in scene.nodes_in_world_rect(world_rect) {
            if !projection.node_draw_visible(index) {
                continue;
            }
            let Some(position) = scene.node_position(index) else {
                continue;
            };
            if position.x >= world_rect.min_x
                && position.x <= world_rect.max_x
                && position.y >= world_rect.min_y
                && position.y <= world_rect.max_y
            {
                indices.push(index);
            }
        }
    }
    indices.sort_unstable();
    indices.dedup();
    indices
}

fn logical_point_in_rect(
    point: LogicalPoint,
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
) -> bool {
    point.x >= min_x && point.x <= max_x && point.y >= min_y && point.y <= max_y
}

impl AppState {
    pub(super) fn discard_pointer_interaction(&mut self) -> bool {
        self.cancel_aggregate_click();
        let had_drag = self.drag.take().is_some();
        self.drag_candidate = None;
        self.marquee = None;
        self.pan_gesture = None;
        self.pointer = None;
        self.space_down = false;
        had_drag
    }

    pub(super) fn selection_counts(&self) -> SelectionCounts {
        self.scene
            .as_deref()
            .map_or_else(SelectionCounts::default, |scene| {
                selection_counts(scene, self.layers, &self.selection)
            })
    }

    pub(super) fn clear_selection(&mut self) {
        if self.selection != Selection::None {
            self.workbench.reset_selection_pages();
        }
        self.selection = Selection::None;
        self.selection_sources.clear();
    }

    pub(super) fn replace_selection(&mut self, selection: Selection) {
        if self.selection != selection {
            self.workbench.reset_selection_pages();
        }
        let group_ids = match &selection {
            Selection::Group { id, .. } => vec![id.clone()],
            _ => Vec::new(),
        };
        self.selection = selection;
        self.selection_sources.replace(group_ids);
    }

    pub(super) fn effective_selected_group_ids(&self) -> Vec<String> {
        let mut group_ids = match &self.selection {
            Selection::Group { id, .. } => vec![id.clone()],
            _ => Vec::new(),
        };
        for group_id in &self.selection_sources.whole_group_ids {
            if !group_ids.contains(group_id) {
                group_ids.push(group_id.clone());
            }
        }
        group_ids
    }

    fn install_node_selection(&mut self, selection: Selection, mut group_ids: Vec<String>) {
        let selected = selection_node_ids(&selection)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let selected_set = selected.iter().map(String::as_str).collect::<HashSet<_>>();
        let scene = self.scene.clone();

        group_ids.retain(|group_id| {
            if selected_set.is_empty() {
                return false;
            }
            let Some(scene) = scene.as_deref() else {
                return false;
            };
            if !scene
                .snapshot()
                .groups
                .iter()
                .any(|group| group.id == *group_id)
            {
                return false;
            }
            group_descendant_node_indices(scene.snapshot(), group_id)
                .into_iter()
                .all(|index| {
                    scene
                        .snapshot()
                        .nodes
                        .get(index)
                        .is_some_and(|node| selected_set.contains(node.id.as_str()))
                })
        });

        let mut unique_group_ids = Vec::new();
        for group_id in group_ids {
            if !unique_group_ids.contains(&group_id) {
                unique_group_ids.push(group_id);
            }
        }
        let canonical_group = unique_group_ids.first().and_then(|group_id| {
            if unique_group_ids.len() != 1 {
                return None;
            }
            let scene = scene.as_deref()?;
            let group = scene
                .snapshot()
                .groups
                .iter()
                .find(|group| group.id == *group_id)?;
            let member_ids = group_descendant_node_indices(scene.snapshot(), group_id)
                .into_iter()
                .map(|index| scene.snapshot().nodes[index].id.clone())
                .collect::<Vec<_>>();
            let same_members = member_ids.len() == selected.len()
                && member_ids
                    .iter()
                    .all(|id| selected_set.contains(id.as_str()));
            same_members.then(|| Selection::Group {
                id: group.id.clone(),
                name: group.name.clone(),
                member_ids,
            })
        });

        let next_selection = canonical_group.unwrap_or_else(|| selection_from_node_ids(selected));
        if self.selection != next_selection {
            self.workbench.reset_selection_pages();
        }
        self.selection = next_selection;
        if self.selection.is_none() {
            unique_group_ids.clear();
        }
        self.selection_sources.replace(unique_group_ids);
    }

    pub(super) fn apply_node_selection_hits(
        &mut self,
        hits: &[String],
        mode: MarqueeMode,
        object_toggle: bool,
    ) {
        let group_ids = self.effective_selected_group_ids();
        let selection = apply_selection_hits(&self.selection, hits, mode, object_toggle);
        self.install_node_selection(selection, group_ids);
    }

    pub(super) fn apply_group_selection_hits(&mut self, group: &GroupBox, mode: MarqueeMode) {
        let group_ids = self.effective_selected_group_ids();
        if mode == MarqueeMode::Add && group_ids.iter().any(|group_id| group_id == &group.id) {
            return;
        }
        let selected = selection_node_ids(&self.selection)
            .into_iter()
            .map(str::to_owned)
            .collect::<HashSet<_>>();
        let all_selected = !group.member_ids.is_empty()
            && group
                .member_ids
                .iter()
                .all(|member_id| selected.contains(member_id));
        let selection = apply_selection_hits(&self.selection, &group.member_ids, mode, true);
        let next_group_ids = match mode {
            MarqueeMode::Replace => vec![group.id.clone()],
            MarqueeMode::Add => {
                let mut group_ids = group_ids;
                if !group_ids.iter().any(|group_id| group_id == &group.id) {
                    group_ids.push(group.id.clone());
                }
                group_ids
            }
            MarqueeMode::Toggle => {
                let mut group_ids = group_ids;
                if !all_selected
                    && !group.member_ids.is_empty()
                    && !group_ids.iter().any(|group_id| group_id == &group.id)
                {
                    group_ids.push(group.id.clone());
                }
                group_ids
            }
        };
        self.install_node_selection(selection, next_group_ids);
    }

    pub(super) fn apply_marquee_selection(&mut self, marquee: SelectionMarquee) {
        let Some(scene) = self.scene.as_ref() else {
            self.clear_selection();
            return;
        };
        let Some(projection) = self.projection.as_ref() else {
            return;
        };
        let hits = marquee_node_indices(scene, projection, marquee.start, marquee.current)
            .into_iter()
            .filter_map(|index| scene.snapshot().nodes.get(index as usize))
            .map(|node| node.id.clone())
            .collect::<Vec<_>>();
        self.apply_node_selection_hits(&hits, marquee.mode, false);
    }

    pub(super) fn select_all_visible_nodes(&mut self) -> bool {
        let (Some(scene), Some(projection)) = (self.scene.as_ref(), self.projection.as_ref())
        else {
            return false;
        };
        let size = projection.viewport().logical_size();
        let hits = marquee_node_indices(
            scene,
            projection,
            LogicalPoint::new(0.0, 0.0),
            LogicalPoint::new(size.width, size.height),
        )
        .into_iter()
        .filter_map(|index| scene.snapshot().nodes.get(index as usize))
        .map(|node| node.id.clone())
        .collect::<Vec<_>>();
        self.replace_selection(selection_from_node_ids(hits));
        self.rebuild_labels();
        self.bump_revision();
        self.sync_model();
        true
    }

    pub(super) fn selected_start_positions(
        &self,
        preferred_node_id: Option<&str>,
    ) -> Vec<(NodeIndex, topo_core::Point)> {
        let (Some(scene), Some(projection)) = (self.scene.as_ref(), self.projection.as_ref())
        else {
            return Vec::new();
        };
        let selected_ids = selection_node_ids(&self.selection);
        let selected_indices = selected_ids
            .iter()
            .filter_map(|id| scene.node_index(id))
            .collect::<HashSet<_>>();
        let mut moving_indices = HashSet::new();
        for id in &selected_ids {
            let Some(index) = scene.node_index(id) else {
                continue;
            };
            if projection.node_draw_visible(index) {
                moving_indices.insert(index);
            }
        }
        for group_id in self.effective_selected_group_ids() {
            let member_indices = group_descendant_node_indices(scene.snapshot(), &group_id)
                .into_iter()
                .map(|index| index as NodeIndex)
                .collect::<Vec<_>>();
            if !member_indices.is_empty()
                && member_indices
                    .iter()
                    .all(|index| selected_indices.contains(index))
            {
                moving_indices.extend(member_indices);
            }
        }
        if let Some(preferred) = preferred_node_id {
            if let Some(index) = scene.node_index(preferred) {
                if selected_indices.contains(&index) && projection.node_draw_visible(index) {
                    moving_indices.insert(index);
                }
            }
        }
        let mut positions = moving_indices
            .into_iter()
            .filter_map(|index| scene.node_position(index).map(|position| (index, position)))
            .collect::<Vec<_>>();
        positions.sort_by_key(|(index, _)| *index);
        positions
    }

    pub(super) fn selected_hidden_counts(&self) -> (usize, usize) {
        let Some(scene) = self.scene.as_ref() else {
            return (0, 0);
        };
        let selected_indices = selection_node_ids(&self.selection)
            .into_iter()
            .filter_map(|id| scene.node_index(id))
            .collect::<HashSet<_>>();
        let selected_hidden = selected_indices
            .iter()
            .copied()
            .filter(|index| {
                scene
                    .snapshot()
                    .nodes
                    .get(*index as usize)
                    .is_some_and(|node| node.layers.bits() & self.layers.bits() == 0)
            })
            .collect::<Vec<_>>();
        let mut moving_hidden = HashSet::new();
        for group_id in self.effective_selected_group_ids() {
            let members = group_descendant_node_indices(scene.snapshot(), &group_id);
            if !members.is_empty()
                && members
                    .iter()
                    .all(|index| selected_indices.contains(&(*index as NodeIndex)))
            {
                moving_hidden.extend(members.into_iter().map(|index| index as NodeIndex).filter(
                    |index| {
                        scene
                            .snapshot()
                            .nodes
                            .get(*index as usize)
                            .is_some_and(|node| node.layers.bits() & self.layers.bits() == 0)
                    },
                ));
            }
        }
        if matches!(self.selection, Selection::Group { .. }) {
            moving_hidden.extend(selected_hidden.iter().copied());
        }
        (moving_hidden.len(), selected_hidden.len())
    }

    #[cfg(test)]
    pub(super) fn selected_group_source_ids(&self) -> Vec<String> {
        self.effective_selected_group_ids()
    }

    pub(super) fn hidden_selection_status_suffix(&self) -> &'static str {
        let (moving, total) = self.selected_hidden_counts();
        match moving {
            0 if total == 0 => "",
            0 => " · 拖动跳过",
            moving if moving == total => " · 随整组移动",
            _ => " · 部分随整组移动",
        }
    }

    pub(super) fn fit_selection_or_all(&mut self) -> bool {
        if self.selection.is_none() {
            self.fit_all();
            return true;
        }
        self.fit_selection()
    }

    pub(super) fn fit_selection(&mut self) -> bool {
        if matches!(self.selection, Selection::Aggregate { .. }) {
            return self.zoom_selected_aggregate();
        }
        let Some(camera) = self.selection_fit_camera() else {
            return false;
        };
        self.apply_selection_fit_camera(camera);
        true
    }

    pub(super) fn apply_selection_fit_camera(&mut self, camera: Camera) {
        self.zoom_preview = None;
        let _ = self.discard_pointer_interaction();
        self.camera = Some(camera);
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        self.rebuild_projection(self.base_projection_config(), None);
    }

    pub(super) fn selection_fit_camera(&self) -> Option<Camera> {
        let (Some(scene), Some(size)) = (self.scene.as_ref(), self.canvas_logical_size) else {
            return None;
        };
        let bounds = selection_bounds(scene, &self.selection)?;
        Camera::fit_all(
            bounds,
            topo_render::LogicalSize::new(f64::from(size.width), f64::from(size.height)),
            72.0,
        )
        .ok()
    }
}

pub(super) fn selection_bounds(scene: &Scene, selection: &Selection) -> Option<WorldRect> {
    let mut bounds = WorldRect::empty();
    match selection {
        Selection::None => return None,
        Selection::Node { id } => {
            bounds = bounds.union(scene.node_bounds(scene.node_index(id)?)?);
        }
        Selection::Nodes { ids } => {
            for id in ids.iter() {
                if let Some(index) = scene.node_index(id) {
                    if let Some(node_bounds) = scene.node_bounds(index) {
                        bounds = bounds.union(node_bounds);
                    }
                }
            }
        }
        Selection::Aggregate { member_ids, .. } | Selection::Group { member_ids, .. } => {
            for id in member_ids {
                if let Some(index) = scene.node_index(id) {
                    if let Some(node_bounds) = scene.node_bounds(index) {
                        bounds = bounds.union(node_bounds);
                    }
                }
            }
        }
        Selection::Link { id } => {
            bounds = scene.link_geometry_by_id(id)?.bounds;
        }
        Selection::Port { node_id, .. } => {
            bounds = scene.node_bounds(scene.node_index(node_id)?)?;
        }
    }
    (!bounds.is_empty()).then_some(bounds)
}

#[cfg(test)]
mod tests {
    use super::{apply_selection_hits, selection_counts};
    use crate::analysis::ViewMode;
    use crate::canvas::{MarqueeMode, Selection};
    use crate::pipeline::load_demo;

    fn node_ids(selection: &Selection) -> Vec<&str> {
        match selection {
            Selection::Node { id } => vec![id.as_str()],
            Selection::Nodes { ids } => ids.iter().map(String::as_str).collect(),
            _ => panic!("selection should contain nodes"),
        }
    }

    #[test]
    fn replace_and_add_deduplicate_hits_and_normalize_selection_shape() {
        let previous = Selection::Node { id: "a".to_owned() };
        let replaced = apply_selection_hits(
            &previous,
            &["b".to_owned(), "b".to_owned()],
            MarqueeMode::Replace,
            false,
        );
        assert_eq!(replaced, Selection::Node { id: "b".to_owned() });

        let added = apply_selection_hits(
            &previous,
            &["b".to_owned(), "c".to_owned(), "b".to_owned()],
            MarqueeMode::Add,
            false,
        );
        assert_eq!(node_ids(&added), vec!["a", "b", "c"]);

        let cleared = apply_selection_hits(&added, &[], MarqueeMode::Replace, false);
        assert_eq!(cleared, Selection::None);
    }

    #[test]
    fn toggle_mode_distinguishes_individual_hits_from_whole_objects() {
        let selected = Selection::Nodes {
            ids: vec!["a".to_owned(), "b".to_owned()].into(),
        };
        let individual = apply_selection_hits(
            &selected,
            &["b".to_owned(), "c".to_owned(), "c".to_owned()],
            MarqueeMode::Toggle,
            false,
        );
        assert_eq!(node_ids(&individual), vec!["a", "c"]);

        let partial = Selection::Node { id: "a".to_owned() };
        let added_whole = apply_selection_hits(
            &partial,
            &["a".to_owned(), "b".to_owned(), "b".to_owned()],
            MarqueeMode::Toggle,
            true,
        );
        assert_eq!(node_ids(&added_whole), vec!["a", "b"]);

        let removed_whole = apply_selection_hits(
            &added_whole,
            &["a".to_owned(), "b".to_owned(), "b".to_owned()],
            MarqueeMode::Toggle,
            true,
        );
        assert_eq!(removed_whole, Selection::None);
    }

    #[test]
    fn selection_counts_report_members_hidden_by_the_current_layers() {
        let loaded = load_demo().unwrap();
        let selection = Selection::Nodes {
            ids: vec!["pe-01".to_owned(), "ag-01".to_owned(), "as-07".to_owned()].into(),
        };
        let counts = selection_counts(&loaded.scene, ViewMode::L3.layer_mask(), &selection);
        assert_eq!(counts.total, 3);
        assert_eq!(counts.hidden, 1);
    }
}
