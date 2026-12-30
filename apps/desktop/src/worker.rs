use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use topo_render::{
    rasterize_tile_with_stats, Projection, RasterStats, RenderError, RenderedTile, Scene,
    TileContentKey, TileCoord, TileRasterOutput,
};

pub const MAX_TILE_WORKERS: usize = 4;
pub const MAX_INFLIGHT_TILES: usize = 96;

#[derive(Clone)]
pub struct TileJob {
    pub session_id: u64,
    pub projection_generation: u64,
    pub key: TileContentKey,
    pub coord: TileCoord,
    pub scene: Arc<Scene>,
    pub projection: Arc<Projection>,
    pub cancel: Arc<AtomicBool>,
}

pub struct TileResult {
    pub session_id: u64,
    pub projection_generation: u64,
    pub key: TileContentKey,
    pub coord: TileCoord,
    pub tile: Arc<RenderedTile>,
    pub stats: RasterStats,
    pub elapsed_ms: f64,
}

struct QueuedJob {
    job_id: u64,
    job: TileJob,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum JobStage {
    Queued,
    Running,
    Completed,
}

struct ActiveJob {
    job_id: u64,
    cancel: Arc<AtomicBool>,
    stage: JobStage,
}

struct CompletedJob {
    job_id: u64,
    result: TileResult,
}

struct PoolState {
    queue: VecDeque<QueuedJob>,
    active_jobs: HashMap<TileContentKey, ActiveJob>,
    completed: VecDeque<CompletedJob>,
    next_job_id: u64,
    shutdown: bool,
}

struct PoolShared {
    state: Mutex<PoolState>,
    ready: Condvar,
}

pub struct TilePool {
    shared: Arc<PoolShared>,
    workers: Vec<JoinHandle<()>>,
}

impl TilePool {
    pub fn new() -> Self {
        Self::with_worker_count(MAX_TILE_WORKERS)
    }

    fn with_worker_count(worker_count: usize) -> Self {
        let shared = Arc::new(PoolShared {
            state: Mutex::new(PoolState {
                queue: VecDeque::new(),
                active_jobs: HashMap::new(),
                completed: VecDeque::new(),
                next_job_id: 1,
                shutdown: false,
            }),
            ready: Condvar::new(),
        });
        let workers = (0..worker_count)
            .map(|index| {
                let shared = Arc::clone(&shared);
                thread::Builder::new()
                    .name(format!("easytopo-tile-{index}"))
                    .spawn(move || worker_loop(shared))
                    .expect("failed to spawn tile worker")
            })
            .collect();
        Self { shared, workers }
    }

    #[cfg(test)]
    pub(crate) fn without_workers() -> Self {
        Self::with_worker_count(0)
    }

    pub fn submit(&self, job: TileJob) -> bool {
        let mut state = lock_state(&self.shared);
        if state.shutdown
            || state.active_jobs.contains_key(&job.key)
            || state.active_jobs.len() >= MAX_INFLIGHT_TILES
        {
            return false;
        }
        let job_id = state.next_job_id;
        state.next_job_id = state.next_job_id.wrapping_add(1).max(1);
        state.active_jobs.insert(
            job.key.clone(),
            ActiveJob {
                job_id,
                cancel: Arc::clone(&job.cancel),
                stage: JobStage::Queued,
            },
        );
        state.queue.push_back(QueuedJob { job_id, job });
        self.shared.ready.notify_one();
        true
    }

    pub fn is_inflight(&self, key: &TileContentKey) -> bool {
        let state = lock_state(&self.shared);
        state.active_jobs.contains_key(key)
    }

    pub fn has_work(&self) -> bool {
        let state = lock_state(&self.shared);
        !state.active_jobs.is_empty()
    }

    pub fn drain_results(&self) -> Vec<TileResult> {
        let mut state = lock_state(&self.shared);
        let mut results = Vec::with_capacity(state.completed.len());
        while let Some(completed) = state.completed.pop_front() {
            let owned = state
                .active_jobs
                .get(&completed.result.key)
                .is_some_and(|active| {
                    active.job_id == completed.job_id && active.stage == JobStage::Completed
                });
            if !owned {
                continue;
            }
            state.active_jobs.remove(&completed.result.key);
            results.push(completed.result);
        }
        results
    }

    pub fn cancel_all(&self) {
        let (queue, active_jobs, completed) = {
            let mut state = lock_state(&self.shared);
            for active in state.active_jobs.values() {
                active.cancel.store(true, Ordering::Release);
            }
            (
                std::mem::take(&mut state.queue),
                std::mem::take(&mut state.active_jobs),
                std::mem::take(&mut state.completed),
            )
        };
        drop((queue, active_jobs, completed));
    }

    pub fn inflight_count(&self) -> usize {
        let state = lock_state(&self.shared);
        state.active_jobs.len()
    }

    #[cfg(test)]
    pub(crate) fn queued_jobs(&self) -> Vec<(u64, TileContentKey)> {
        let state = lock_state(&self.shared);
        state
            .queue
            .iter()
            .map(|queued| (queued.job.projection_generation, queued.job.key.clone()))
            .collect()
    }
}

impl Default for TilePool {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TilePool {
    fn drop(&mut self) {
        let (queue, active_jobs, completed) = {
            let mut state = lock_state(&self.shared);
            state.shutdown = true;
            for active in state.active_jobs.values() {
                active.cancel.store(true, Ordering::Release);
            }
            (
                std::mem::take(&mut state.queue),
                std::mem::take(&mut state.active_jobs),
                std::mem::take(&mut state.completed),
            )
        };
        drop((queue, active_jobs, completed));
        self.shared.ready.notify_all();
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

fn worker_loop(shared: Arc<PoolShared>) {
    loop {
        let (job_id, job) = {
            let mut state = lock_state(&shared);
            loop {
                if state.shutdown {
                    return;
                }
                if let Some(queued) = pop_ready_job(&mut state) {
                    break (queued.job_id, queued.job);
                }
                state = shared
                    .ready
                    .wait(state)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
        };

        let cancelled = job.cancel.load(Ordering::Acquire);
        let started = Instant::now();
        let result = if cancelled {
            Err(topo_render::RenderError::Cancelled)
        } else {
            rasterize_tile_with_stats(&job.scene, &job.projection, job.coord, &|| {
                job.cancel.load(Ordering::Acquire)
            })
        };
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;

        complete_job(&shared, job_id, job, result, elapsed_ms);
    }
}

fn pop_ready_job(state: &mut PoolState) -> Option<QueuedJob> {
    while let Some(queued) = state.queue.pop_front() {
        let Some(active) = state.active_jobs.get_mut(&queued.job.key) else {
            continue;
        };
        if active.job_id != queued.job_id || active.stage != JobStage::Queued {
            continue;
        }
        active.stage = JobStage::Running;
        return Some(queued);
    }
    None
}

fn complete_job(
    shared: &PoolShared,
    job_id: u64,
    job: TileJob,
    result: Result<TileRasterOutput, RenderError>,
    elapsed_ms: f64,
) {
    let mut state = lock_state(shared);
    let owned = state
        .active_jobs
        .get(&job.key)
        .is_some_and(|active| active.job_id == job_id && active.stage == JobStage::Running);
    if !owned {
        return;
    }
    if job.cancel.load(Ordering::Acquire) {
        state.active_jobs.remove(&job.key);
        return;
    }
    match result {
        Ok(output) => {
            let active = state
                .active_jobs
                .get_mut(&job.key)
                .expect("owned tile job must remain active");
            active.stage = JobStage::Completed;
            state.completed.push_back(CompletedJob {
                job_id,
                result: TileResult {
                    session_id: job.session_id,
                    projection_generation: job.projection_generation,
                    key: job.key,
                    coord: job.coord,
                    tile: Arc::new(output.tile),
                    stats: output.stats,
                    elapsed_ms,
                },
            });
        }
        Err(_) => {
            state.active_jobs.remove(&job.key);
        }
    }
}

fn lock_state(shared: &PoolShared) -> std::sync::MutexGuard<'_, PoolState> {
    shared
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{load_builtin, BuiltinNetwork};
    use topo_render::{
        Camera, LogicalSize, ProjectionConfig, RenderedTile, TileRasterOutput, Viewport, TILE_BYTES,
    };

    struct Fixture {
        scene: Arc<Scene>,
        projection: Arc<Projection>,
        base_key: TileContentKey,
    }

    impl Fixture {
        fn new() -> Self {
            let loaded =
                load_builtin(BuiltinNetwork::BranchHa).expect("builtin fixture should load");
            let scene = Arc::new(loaded.scene);
            let camera = Camera::fit_all(scene.bounds(), LogicalSize::new(904.0, 820.0), 32.0)
                .expect("fixture camera");
            let viewport = Viewport::new(904.0, 820.0, 2.0).expect("fixture viewport");
            let projection = Arc::new(
                Projection::new(
                    &scene,
                    camera,
                    viewport,
                    ProjectionConfig::default(),
                    &|| false,
                )
                .expect("fixture projection"),
            );
            let base_key = projection.tile_key(&scene, TileCoord::new(0, 0));
            Self {
                scene,
                projection,
                base_key,
            }
        }

        fn key(&self, x: i32) -> TileContentKey {
            let mut key = self.base_key.clone();
            key.coord = TileCoord::new(x, 0);
            key
        }

        fn job(&self, key: &TileContentKey, session_id: u64) -> TileJob {
            self.job_with_cancel(key, session_id, Arc::new(AtomicBool::new(false)))
        }

        fn job_with_cancel(
            &self,
            key: &TileContentKey,
            session_id: u64,
            cancel: Arc<AtomicBool>,
        ) -> TileJob {
            TileJob {
                session_id,
                projection_generation: 1,
                key: key.clone(),
                coord: key.coord,
                scene: Arc::clone(&self.scene),
                projection: Arc::clone(&self.projection),
                cancel,
            }
        }
    }

    fn start_next(pool: &TilePool) -> QueuedJob {
        let mut state = lock_state(&pool.shared);
        pop_ready_job(&mut state).expect("fixture should have a queued job")
    }

    fn finish_success(pool: &TilePool, queued: QueuedJob) {
        let coord = queued.job.coord;
        let output = TileRasterOutput {
            tile: RenderedTile::new(coord, vec![0; TILE_BYTES]).expect("tile allocation"),
            stats: RasterStats::default(),
        };
        complete_job(&pool.shared, queued.job_id, queued.job, Ok(output), 0.0);
    }

    #[test]
    fn completed_result_holds_key_until_drained_then_allows_retry() {
        let fixture = Fixture::new();
        let pool = TilePool::without_workers();
        let key = fixture.key(0);

        assert!(pool.submit(fixture.job(&key, 1)));
        assert!(!pool.submit(fixture.job(&key, 1)));
        let queued = start_next(&pool);
        assert!(!pool.submit(fixture.job(&key, 1)));
        finish_success(&pool, queued);

        assert!(pool.is_inflight(&key));
        assert!(pool.has_work());
        assert_eq!(pool.inflight_count(), 1);
        assert!(!pool.submit(fixture.job(&key, 1)));

        let results = pool.drain_results();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].key, key);
        assert!(!pool.is_inflight(&key));
        assert!(!pool.has_work());
        assert_eq!(pool.inflight_count(), 0);
        assert!(pool.submit(fixture.job(&key, 1)));
    }

    #[test]
    fn cancelled_and_failed_jobs_release_their_keys() {
        let fixture = Fixture::new();
        let pool = TilePool::without_workers();
        let key = fixture.key(0);
        let cancel = Arc::new(AtomicBool::new(false));
        assert!(pool.submit(fixture.job_with_cancel(&key, 1, Arc::clone(&cancel))));
        let queued = start_next(&pool);
        cancel.store(true, Ordering::Release);
        finish_success(&pool, queued);
        assert!(!pool.is_inflight(&key));
        assert!(pool.drain_results().is_empty());

        assert!(pool.submit(fixture.job(&key, 1)));
        let queued = start_next(&pool);
        complete_job(
            &pool.shared,
            queued.job_id,
            queued.job,
            Err(RenderError::AllocationFailed {
                width: 1,
                height: 1,
            }),
            0.0,
        );
        assert!(!pool.is_inflight(&key));
        assert!(!pool.has_work());
        assert!(pool.drain_results().is_empty());
        assert!(pool.submit(fixture.job(&key, 1)));
    }

    #[test]
    fn cancel_all_clears_work_and_isolates_late_old_completions() {
        let fixture = Fixture::new();
        let pool = TilePool::without_workers();

        let completed_key = fixture.key(0);
        assert!(pool.submit(fixture.job(&completed_key, 1)));
        finish_success(&pool, start_next(&pool));

        let replaced_key = fixture.key(1);
        assert!(pool.submit(fixture.job(&replaced_key, 1)));
        let old_replaced = start_next(&pool);

        let late_key = fixture.key(2);
        assert!(pool.submit(fixture.job(&late_key, 1)));
        let old_late = start_next(&pool);

        let queued_key = fixture.key(3);
        let queued_cancel = Arc::new(AtomicBool::new(false));
        assert!(pool.submit(fixture.job_with_cancel(&queued_key, 1, Arc::clone(&queued_cancel))));
        assert_eq!(pool.inflight_count(), 4);

        pool.cancel_all();
        assert!(queued_cancel.load(Ordering::Acquire));
        assert!(old_replaced.job.cancel.load(Ordering::Acquire));
        assert!(old_late.job.cancel.load(Ordering::Acquire));
        assert_eq!(pool.inflight_count(), 0);
        assert!(!pool.has_work());
        assert!(pool.drain_results().is_empty());

        finish_success(&pool, old_late);
        assert_eq!(pool.inflight_count(), 0);
        assert!(!pool.is_inflight(&late_key));
        assert!(pool.drain_results().is_empty());

        assert!(pool.submit(fixture.job(&replaced_key, 2)));
        finish_success(&pool, old_replaced);
        assert_eq!(pool.inflight_count(), 1);
        assert!(pool.is_inflight(&replaced_key));
        assert!(pool.drain_results().is_empty());

        let replacement = start_next(&pool);
        finish_success(&pool, replacement);
        let results = pool.drain_results();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].session_id, 2);
        assert_eq!(results[0].key, replaced_key);
        assert_eq!(pool.inflight_count(), 0);
    }

    #[test]
    fn inflight_limit_counts_completed_results_until_drained() {
        let fixture = Fixture::new();
        let pool = TilePool::without_workers();
        for offset in 0..MAX_INFLIGHT_TILES {
            let key = fixture.key(i32::try_from(offset).expect("small tile coordinate"));
            assert!(pool.submit(fixture.job(&key, 1)));
        }
        assert_eq!(pool.inflight_count(), MAX_INFLIGHT_TILES);

        let overflow_key =
            fixture.key(i32::try_from(MAX_INFLIGHT_TILES).expect("small tile coordinate"));
        assert!(!pool.submit(fixture.job(&overflow_key, 1)));
        finish_success(&pool, start_next(&pool));
        assert_eq!(pool.inflight_count(), MAX_INFLIGHT_TILES);
        assert!(!pool.submit(fixture.job(&overflow_key, 1)));

        let drained = pool.drain_results();
        assert_eq!(drained.len(), 1);
        assert_eq!(pool.inflight_count(), MAX_INFLIGHT_TILES - 1);
        assert!(pool.submit(fixture.job(&overflow_key, 1)));
        assert_eq!(pool.inflight_count(), MAX_INFLIGHT_TILES);
    }
}
