use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use topo_core::{Point as WorldPoint, ValidatedPackage};
use topo_render::Scene;

use crate::analysis::{
    circular_positions_cancellable, hierarchical_positions_cancellable,
    original_positions_cancellable, LayoutMode,
};

use super::{LayoutOperation, LayoutTaskResult, PreparedLayout};

pub(super) const LARGE_LAYOUT_NODE_THRESHOLD: usize = 2_000;
pub(super) const LARGE_LAYOUT_LINK_THRESHOLD: usize = 6_000;

pub(super) const fn requires_async_layout(node_count: usize, link_count: usize) -> bool {
    node_count >= LARGE_LAYOUT_NODE_THRESHOLD || link_count >= LARGE_LAYOUT_LINK_THRESHOLD
}

pub(super) fn run_layout_job(
    package: Arc<ValidatedPackage>,
    initial_positions: Vec<WorldPoint>,
    operation: LayoutOperation,
    cancel: Arc<AtomicBool>,
) -> LayoutTaskResult {
    let should_cancel = || cancel.load(Ordering::Relaxed);
    if should_cancel() {
        return LayoutTaskResult::Cancelled;
    }
    let positions = match operation {
        LayoutOperation::Mode(LayoutMode::Auto) => initial_positions.clone(),
        LayoutOperation::Mode(LayoutMode::Hierarchical) => {
            match crate::pipeline::rearrange_layered_positions(&package, &should_cancel) {
                Ok(Some(positions)) => positions,
                Ok(None) if should_cancel() => return LayoutTaskResult::Cancelled,
                Ok(None) => {
                    let Some(positions) = hierarchical_positions_cancellable(
                        &package.snapshot,
                        &initial_positions,
                        &should_cancel,
                    ) else {
                        return LayoutTaskResult::Cancelled;
                    };
                    positions
                }
                Err(_) if should_cancel() => return LayoutTaskResult::Cancelled,
                Err(error) => return LayoutTaskResult::Failed(error.to_string()),
            }
        }
        LayoutOperation::Mode(LayoutMode::Circular) => {
            let Some(positions) = circular_positions_cancellable(&package.snapshot, &should_cancel)
            else {
                return LayoutTaskResult::Cancelled;
            };
            positions
        }
        LayoutOperation::Mode(LayoutMode::Original) => {
            let Some(positions) = original_positions_cancellable(
                &package.snapshot,
                &initial_positions,
                &should_cancel,
            ) else {
                return LayoutTaskResult::Cancelled;
            };
            positions
        }
        LayoutOperation::Solution => {
            match crate::pipeline::rearrange_solution_positions(&package, &should_cancel) {
                Ok(Some(positions)) => positions,
                Ok(None) if should_cancel() => return LayoutTaskResult::Cancelled,
                Ok(None) => return LayoutTaskResult::Unavailable,
                Err(_) if should_cancel() => return LayoutTaskResult::Cancelled,
                Err(error) => return LayoutTaskResult::Failed(error.to_string()),
            }
        }
    };
    if should_cancel() {
        return LayoutTaskResult::Cancelled;
    }
    let scene = match Scene::from_validated(&package, &positions, &should_cancel) {
        Ok(scene) => scene,
        Err(_) if should_cancel() => return LayoutTaskResult::Cancelled,
        Err(error) => return LayoutTaskResult::Failed(error.to_string()),
    };
    if should_cancel() {
        return LayoutTaskResult::Cancelled;
    }
    LayoutTaskResult::Ready(Box::new(PreparedLayout {
        mode: operation.target_mode(),
        positions,
        scene,
    }))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    use crate::analysis::{
        circular_positions, circular_positions_cancellable, hierarchical_positions_cancellable,
        original_positions_cancellable, LayoutMode,
    };
    use crate::pipeline::{load_builtin, BuiltinNetwork};

    use super::{requires_async_layout, run_layout_job};
    use crate::app::arrange::{LayoutOperation, LayoutTaskResult};
    use topo_core::Point as WorldPoint;

    fn d3_package() -> Arc<topo_core::ValidatedPackage> {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/bench/D3.topo.json");
        let bytes = fs::read(&path).expect("D3 benchmark fixture should be readable");
        Arc::new(
            topo_core::validate_bytes(&bytes, &topo_core::Limits::default(), &|| false)
                .expect("D3 benchmark fixture should validate"),
        )
    }

    #[test]
    fn large_layout_thresholds_require_either_bound() {
        assert!(!requires_async_layout(1_999, 5_999));
        assert!(requires_async_layout(2_000, 0));
        assert!(requires_async_layout(0, 6_000));
    }

    #[test]
    fn worker_runs_layout_and_scene_build_and_honors_cancellation() {
        let loaded = load_builtin(BuiltinNetwork::BranchHa).unwrap();
        let package = Arc::new(loaded.package);
        let expected = circular_positions(&package.snapshot);
        let result = run_layout_job(
            Arc::clone(&package),
            loaded.layout.positions.clone(),
            LayoutOperation::Mode(LayoutMode::Circular),
            Arc::new(AtomicBool::new(false)),
        );
        let LayoutTaskResult::Ready(prepared) = result else {
            panic!("layout worker should return a prepared scene");
        };
        assert_eq!(prepared.mode, LayoutMode::Circular);
        assert_eq!(prepared.positions, expected);
        assert_eq!(prepared.scene.positions(), expected.as_slice());

        let cancel = Arc::new(AtomicBool::new(true));
        let result = run_layout_job(
            package,
            loaded.layout.positions,
            LayoutOperation::Mode(LayoutMode::Circular),
            Arc::clone(&cancel),
        );
        assert!(cancel.load(Ordering::Acquire));
        assert!(matches!(result, LayoutTaskResult::Cancelled));
    }

    #[test]
    fn position_layouts_poll_cancellation_without_hierarchical_fallback() {
        let package = d3_package();
        assert_eq!(package.snapshot.nodes.len(), 3_000);
        assert_eq!(package.snapshot.links.len(), 9_000);
        let fallback = vec![WorldPoint::new(0.0, 0.0); package.snapshot.nodes.len()];
        let polls = AtomicUsize::new(0);
        let cancel = || polls.fetch_add(1, Ordering::Relaxed) >= 1;

        assert!(original_positions_cancellable(&package.snapshot, &fallback, &cancel).is_none());
        assert_eq!(polls.load(Ordering::Relaxed), 2);

        polls.store(0, Ordering::Relaxed);
        assert!(circular_positions_cancellable(&package.snapshot, &cancel).is_none());
        assert_eq!(polls.load(Ordering::Relaxed), 2);

        polls.store(0, Ordering::Relaxed);
        assert!(
            hierarchical_positions_cancellable(&package.snapshot, &fallback, &cancel).is_none()
        );
        assert_eq!(polls.load(Ordering::Relaxed), 2);

        let empty = topo_core::Snapshot::empty("cancelled-hierarchical", "Cancelled hierarchical");
        polls.store(0, Ordering::Relaxed);
        assert!(hierarchical_positions_cancellable(&empty, &[], &cancel).is_none());
        assert_eq!(
            polls.load(Ordering::Relaxed),
            2,
            "cancellation delivered to topo_layout::place must not become a fallback layout"
        );
    }
}
