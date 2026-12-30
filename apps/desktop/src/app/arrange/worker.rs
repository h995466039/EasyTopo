use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use topo_core::{Point as WorldPoint, ValidatedPackage};
use topo_render::Scene;

use crate::analysis::{circular_positions, hierarchical_positions, original_positions, LayoutMode};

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
                    let fallback = hierarchical_positions(&package.snapshot, &initial_positions);
                    if should_cancel() {
                        return LayoutTaskResult::Cancelled;
                    }
                    fallback
                }
                Err(_) if should_cancel() => return LayoutTaskResult::Cancelled,
                Err(error) => return LayoutTaskResult::Failed(error.to_string()),
            }
        }
        LayoutOperation::Mode(LayoutMode::Circular) => circular_positions(&package.snapshot),
        LayoutOperation::Mode(LayoutMode::Original) => {
            original_positions(&package.snapshot, &initial_positions)
        }
        LayoutOperation::Solution => {
            match crate::pipeline::rearrange_solution_positions(&package, &should_cancel) {
                Ok(Some(positions)) => positions,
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
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use crate::analysis::{circular_positions, LayoutMode};
    use crate::pipeline::{load_builtin, BuiltinNetwork};

    use super::{requires_async_layout, run_layout_job};
    use crate::app::arrange::{LayoutOperation, LayoutTaskResult};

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
}
