use topo_core::{Layer, LayerMask};

use crate::analysis::ViewMode;

use super::AppState;

impl AppState {
    pub(super) fn link_filter_active(&self) -> bool {
        self.link_plane.is_some() || self.layers != ViewMode::Comprehensive.layer_mask()
    }

    pub(super) fn filter_empty_intersection(&self) -> bool {
        self.link_plane.is_some()
            && self.projection.as_ref().is_some_and(|projection| {
                let stats = projection.stats();
                stats.filtered_real_nodes > 0 && stats.filtered_real_links == 0
            })
    }

    pub(super) fn available_plane_count(&self) -> usize {
        self.summary
            .as_ref()
            .map_or(0, |summary| summary.datacom.planes.len())
    }

    pub(super) fn move_plane_page(&mut self, delta: isize) {
        let total = self.available_plane_count();
        self.workbench.move_plane_page(delta, total);
    }

    pub(super) fn set_view(&mut self, view: ViewMode) {
        let link_plane = if view == ViewMode::Comprehensive {
            None
        } else {
            self.link_plane.clone()
        };
        if self.view_mode == view
            && self.layers == view.layer_mask()
            && self.link_plane == link_plane
        {
            return;
        }
        self.apply_link_filter(view.layer_mask(), link_plane, view);
    }

    pub(super) fn select_layer(&mut self, layer: Layer) {
        let layers = LayerMask::from_bits(layer.bit());
        let view =
            ViewMode::from_layer_mask(layers).expect("a single layer always maps to a view mode");
        self.apply_link_filter(layers, self.link_plane.clone(), view);
    }

    pub(super) fn toggle_layer(&mut self, layer: Layer) {
        let mut layers = self.layers;
        if layers.contains(layer) {
            if layers.count() <= 1 {
                return;
            }
            layers = LayerMask::from_bits(layers.bits() & !layer.bit());
        } else {
            layers = LayerMask::from_bits(layers.bits() | layer.bit());
        }
        let view = ViewMode::from_layer_mask(layers)
            .expect("link filters always retain at least one layer");
        self.apply_link_filter(layers, self.link_plane.clone(), view);
    }

    pub(super) fn set_link_plane(&mut self, link_plane: Option<String>) {
        if let Some(plane) = link_plane.as_deref() {
            let declared = self
                .summary
                .as_ref()
                .is_some_and(|summary| summary.datacom.plane(plane).is_some());
            if !declared {
                return;
            }
        }
        if self.link_plane == link_plane {
            return;
        }
        self.apply_link_filter(self.layers, link_plane, self.view_mode);
    }

    pub(super) fn clear_link_filters(&mut self) {
        self.apply_link_filter(
            ViewMode::Comprehensive.layer_mask(),
            None,
            ViewMode::Comprehensive,
        );
    }

    fn apply_link_filter(
        &mut self,
        layers: LayerMask,
        link_plane: Option<String>,
        view_mode: ViewMode,
    ) {
        if self.layers == layers && self.link_plane == link_plane && self.view_mode == view_mode {
            return;
        }
        self.zoom_preview = None;
        let _ = self.discard_pointer_interaction();
        self.tile_pool.cancel_all();
        self.reveal_return = None;
        self.clear_aggregate_drill_returns();
        self.layers = layers;
        self.link_plane = link_plane;
        self.view_mode = view_mode;
        self.hover = crate::canvas::Hover::None;
        self.reconcile_incident_with_filters();
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        if self.scene.is_some() && self.canvas_logical_size.is_some() {
            self.rebuild_projection(self.base_projection_config(), None);
        } else {
            self.rebuild_labels();
            self.bump_revision();
            self.sync_model();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{boot, update, AppState, Message, PanelPage, SceneOrigin};
    use crate::analysis::{FocusTarget, IncidentDirection, ViewMode};
    use crate::cli::CliOptions;
    use crate::pipeline::{load_builtin, BuiltinNetwork};
    use crate::worker::{TileJob, TilePool, MAX_INFLIGHT_TILES};
    use iced::Size;
    use std::collections::HashSet;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    use topo_core::{Layer, LayerMask};
    use topo_render::TileCoord;

    fn state_for(entry: BuiltinNetwork) -> AppState {
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        state.canvas_logical_size = Some(Size::new(800.0, 600.0));
        state.content_logical_size = Size::new(1_440.0, 900.0);
        state.dpi_scale = 1.0;
        state.accept_normal_loaded(
            load_builtin(entry).expect("builtin fixture should load"),
            Some(SceneOrigin::Builtin(entry)),
        );
        state.loading = false;
        state.tile_pool.cancel_all();
        state
    }

    #[test]
    fn layer_and_plane_filters_combine_without_losing_the_camera() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        let camera = state.camera;

        state.set_link_plane(Some("underlay".to_owned()));
        assert_eq!(state.link_plane.as_deref(), Some("underlay"));
        assert_eq!(state.view_mode, ViewMode::Comprehensive);
        assert_eq!(
            state
                .projection
                .as_ref()
                .unwrap()
                .config()
                .link_plane
                .as_deref(),
            Some("underlay")
        );
        assert_eq!(state.camera, camera);

        let generation = state.view_generation;
        state.set_link_plane(Some("not-declared".to_owned()));
        assert_eq!(state.link_plane.as_deref(), Some("underlay"));
        assert_eq!(state.view_generation, generation);

        state.select_layer(Layer::L2);
        assert_eq!(state.layers, LayerMask::from_bits(LayerMask::L2_BIT));
        assert_eq!(state.view_mode, ViewMode::L2);
        assert_eq!(state.link_plane.as_deref(), Some("underlay"));
        let expected_l2 = state
            .summary
            .as_ref()
            .unwrap()
            .datacom
            .plane("underlay")
            .unwrap()
            .count_for_layers(state.layers);
        assert_eq!(
            state
                .projection
                .as_ref()
                .unwrap()
                .stats()
                .filtered_real_links,
            expected_l2
        );

        state.toggle_layer(Layer::Physical);
        assert_eq!(state.view_mode, ViewMode::PhysicalL2);
        assert_eq!(
            state.layers.bits(),
            LayerMask::PHYSICAL_BIT | LayerMask::L2_BIT
        );
        let expected_physical_l2 = state
            .summary
            .as_ref()
            .unwrap()
            .datacom
            .plane("underlay")
            .unwrap()
            .count_for_layers(state.layers);
        assert_eq!(
            state
                .projection
                .as_ref()
                .unwrap()
                .stats()
                .filtered_real_links,
            expected_physical_l2
        );

        state.toggle_layer(Layer::L2);
        assert_eq!(state.view_mode, ViewMode::Physical);
        state.toggle_layer(Layer::L3);
        assert_eq!(state.view_mode, ViewMode::PhysicalL3);
        assert_eq!(
            state.layers.bits(),
            LayerMask::PHYSICAL_BIT | LayerMask::L3_BIT
        );

        state.select_layer(Layer::Physical);
        assert_eq!(state.layers.bits(), LayerMask::PHYSICAL_BIT);
        let generation = state.view_generation;
        state.toggle_layer(Layer::Physical);
        assert_eq!(
            state.layers.bits(),
            LayerMask::PHYSICAL_BIT,
            "at least one layer must remain checked"
        );
        assert_eq!(state.view_generation, generation);
        assert_eq!(state.camera, camera);
    }

    #[test]
    fn comprehensive_preset_clears_plane_while_other_presets_keep_it() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        state.set_link_plane(Some("control".to_owned()));
        state.set_view(ViewMode::L3);
        assert_eq!(state.link_plane.as_deref(), Some("control"));

        state.set_view(ViewMode::Comprehensive);
        assert_eq!(state.layers, ViewMode::Comprehensive.layer_mask());
        assert_eq!(state.link_plane, None);
        assert_eq!(state.view_mode, ViewMode::Comprehensive);
    }

    #[test]
    fn plane_filter_reconciles_incident_sources_controls_and_supports() {
        let mut state = state_for(BuiltinNetwork::ProviderWan);
        let (lsp, vpn, bgp) = {
            let links = &state.scene.as_ref().unwrap().snapshot().links;
            let index_for_port = |port: &str| {
                links
                    .iter()
                    .position(|link| link.source_port == port)
                    .unwrap() as u32
            };
            (
                index_for_port("w01:mpls0"),
                index_for_port("w03:vpn0"),
                index_for_port("w01:bgp0"),
            )
        };

        let physical_source = FocusTarget::Link("wan-phy-p1-p2".to_owned());
        let _ = update(&mut state, Message::SetIncidentSource(physical_source));
        let _ = update(&mut state, Message::SetIncidentRadius(1));
        let _ = update(
            &mut state,
            Message::SetIncidentDirection(IncidentDirection::Upstream),
        );
        state.workbench.set_page(PanelPage::IncidentLinks, 2);
        let old_analysis = Arc::clone(&state.incident.as_ref().unwrap().analysis);

        state.set_link_plane(Some("underlay".to_owned()));
        let incident = state
            .incident
            .as_ref()
            .expect("visible source stays active");
        assert!(!Arc::ptr_eq(&old_analysis, &incident.analysis));
        assert_eq!(incident.radius, 1);
        assert_eq!(incident.direction, IncidentDirection::Upstream);
        assert!(!incident.analysis.source_control_only);
        assert!(incident.analysis.support_links.contains(&lsp));
        assert!(incident.analysis.support_links.contains(&vpn));
        assert!(!incident.analysis.support_links.contains(&bgp));
        assert_eq!(incident.analysis.support_depths[lsp as usize], Some(1));
        assert_eq!(incident.analysis.support_depths[vpn as usize], Some(1));

        state.set_link_plane(Some("control".to_owned()));
        assert!(state.incident.is_none());
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 0);

        let control_source = FocusTarget::Link("wan-bgp-pe".to_owned());
        let _ = update(&mut state, Message::SetIncidentSource(control_source));
        let incident = state.incident.as_ref().expect("visible control source");
        assert!(incident.analysis.source_control_only);
        assert!(incident.analysis.support_links.is_empty());
        assert_eq!(incident.analysis.affected_links, vec![bgp]);
        state.workbench.set_page(PanelPage::IncidentLinks, 2);

        state.set_link_plane(Some("underlay".to_owned()));
        assert!(state.incident.is_none());
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 0);
        state.tile_pool.cancel_all();
    }

    #[test]
    fn changing_filters_cancels_old_render_jobs_and_keeps_the_camera() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        state.tile_pool = TilePool::without_workers();
        let camera = state.camera;
        let scene = Arc::clone(state.scene.as_ref().unwrap());
        let projection = Arc::clone(state.projection.as_ref().unwrap());
        let mut old_jobs = Vec::with_capacity(MAX_INFLIGHT_TILES);
        for offset in 0..MAX_INFLIGHT_TILES {
            let coord = TileCoord::new(offset as i32, 0);
            let key = projection.tile_key(&scene, coord);
            let cancel = Arc::new(AtomicBool::new(false));
            assert!(state.tile_pool.submit(TileJob {
                session_id: state.session_id,
                projection_generation: state.projection_generation,
                key: key.clone(),
                coord,
                scene: Arc::clone(&scene),
                projection: Arc::clone(&projection),
                cancel: Arc::clone(&cancel),
            }));
            old_jobs.push((key, cancel));
        }
        assert_eq!(state.tile_pool.inflight_count(), MAX_INFLIGHT_TILES);

        let overflow_coord = TileCoord::new(MAX_INFLIGHT_TILES as i32, 0);
        let overflow_key = projection.tile_key(&scene, overflow_coord);
        assert!(!state.tile_pool.is_inflight(&overflow_key));
        assert!(!state.tile_pool.submit(TileJob {
            session_id: state.session_id,
            projection_generation: state.projection_generation,
            key: overflow_key,
            coord: overflow_coord,
            scene: Arc::clone(&scene),
            projection: Arc::clone(&projection),
            cancel: Arc::new(AtomicBool::new(false)),
        }));
        assert_eq!(state.tile_pool.inflight_count(), MAX_INFLIGHT_TILES);

        state.select_layer(Layer::Physical);
        for (key, cancel) in &old_jobs {
            assert!(
                cancel.load(Ordering::Acquire),
                "filtering must cancel every queued old tile job"
            );
            assert!(!state.tile_pool.is_inflight(key));
        }

        let new_projection = state.projection.as_ref().unwrap();
        let expected_keys = new_projection
            .visible_tiles()
            .iter()
            .map(|&coord| new_projection.tile_key(&scene, coord))
            .collect::<HashSet<_>>();
        let queued = state.tile_pool.queued_jobs();
        assert!(!queued.is_empty());
        assert!(queued.iter().all(|(generation, key)| {
            *generation == state.projection_generation && expected_keys.contains(key)
        }));
        assert_eq!(state.camera, camera);
        assert_eq!(
            new_projection.config().layers,
            ViewMode::Physical.layer_mask()
        );
        state.tile_pool.cancel_all();
        assert_eq!(state.tile_pool.inflight_count(), 0);
    }

    #[test]
    fn empty_intersection_reports_its_context_and_clear_restores_everything() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        state.set_view(ViewMode::L2);
        state.set_link_plane(Some("control".to_owned()));

        assert!(state.filter_empty_intersection());
        assert_eq!(
            state
                .projection
                .as_ref()
                .unwrap()
                .stats()
                .filtered_real_links,
            0
        );
        let generation = state.view_generation;
        let _ = update(&mut state, Message::ClearFilters);
        assert!(!state.filter_empty_intersection());
        assert_eq!(state.layers, ViewMode::Comprehensive.layer_mask());
        assert_eq!(state.link_plane, None);
        assert_eq!(state.view_mode, ViewMode::Comprehensive);
        assert!(state.view_generation > generation);
    }
}
