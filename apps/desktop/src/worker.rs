use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use topo_render::{
    rasterize_tile_with_stats, Projection, RasterStats, RenderedTile, Scene, TileContentKey,
    TileCoord,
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

struct PoolState {
    queue: VecDeque<QueuedJob>,
    queued_keys: HashSet<TileContentKey>,
    running_keys: HashSet<TileContentKey>,
    running_jobs: HashSet<u64>,
    tokens: std::collections::HashMap<u64, Arc<AtomicBool>>,
    next_job_id: u64,
    shutdown: bool,
}

struct PoolShared {
    state: Mutex<PoolState>,
    ready: Condvar,
}

pub struct TilePool {
    shared: Arc<PoolShared>,
    result_rx: Receiver<TileResult>,
    workers: Vec<JoinHandle<()>>,
}

impl TilePool {
    pub fn new() -> Self {
        Self::with_worker_count(MAX_TILE_WORKERS)
    }

    fn with_worker_count(worker_count: usize) -> Self {
        let (result_tx, result_rx) = mpsc::channel();
        let shared = Arc::new(PoolShared {
            state: Mutex::new(PoolState {
                queue: VecDeque::new(),
                queued_keys: HashSet::new(),
                running_keys: HashSet::new(),
                running_jobs: HashSet::new(),
                tokens: std::collections::HashMap::new(),
                next_job_id: 1,
                shutdown: false,
            }),
            ready: Condvar::new(),
        });
        let workers = (0..worker_count)
            .map(|index| {
                let shared = Arc::clone(&shared);
                let result_tx = result_tx.clone();
                thread::Builder::new()
                    .name(format!("easytopo-tile-{index}"))
                    .spawn(move || worker_loop(shared, result_tx))
                    .expect("failed to spawn tile worker")
            })
            .collect();
        Self {
            shared,
            result_rx,
            workers,
        }
    }

    #[cfg(test)]
    pub(crate) fn without_workers() -> Self {
        Self::with_worker_count(0)
    }

    pub fn submit(&self, job: TileJob) -> bool {
        let mut state = lock_state(&self.shared);
        if state.shutdown
            || state.queued_keys.contains(&job.key)
            || state.running_keys.contains(&job.key)
            || state.queued_keys.len() + state.running_keys.len() >= MAX_INFLIGHT_TILES
        {
            return false;
        }
        let job_id = state.next_job_id;
        state.next_job_id = state.next_job_id.wrapping_add(1).max(1);
        state.queued_keys.insert(job.key.clone());
        state.tokens.insert(job_id, Arc::clone(&job.cancel));
        state.queue.push_back(QueuedJob { job_id, job });
        self.shared.ready.notify_one();
        true
    }

    pub fn is_inflight(&self, key: &TileContentKey) -> bool {
        let state = lock_state(&self.shared);
        state.queued_keys.contains(key) || state.running_keys.contains(key)
    }

    pub fn has_work(&self) -> bool {
        let state = lock_state(&self.shared);
        !state.queue.is_empty() || !state.running_keys.is_empty()
    }

    pub fn drain_results(&self) -> Vec<TileResult> {
        let mut results = Vec::new();
        while let Ok(result) = self.result_rx.try_recv() {
            results.push(result);
        }
        results
    }

    pub fn cancel_all(&self) {
        let mut state = lock_state(&self.shared);
        for token in state.tokens.values() {
            token.store(true, Ordering::Release);
        }
        state.queue.clear();
        state.queued_keys.clear();
        let running_jobs = state.running_jobs.clone();
        state
            .tokens
            .retain(|job_id, _| running_jobs.contains(job_id));
    }

    pub fn inflight_count(&self) -> usize {
        let state = lock_state(&self.shared);
        state.queued_keys.len() + state.running_keys.len()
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
        {
            let mut state = lock_state(&self.shared);
            state.shutdown = true;
            for token in state.tokens.values() {
                token.store(true, Ordering::Release);
            }
            state.queue.clear();
            state.queued_keys.clear();
        }
        self.shared.ready.notify_all();
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

fn worker_loop(shared: Arc<PoolShared>, result_tx: Sender<TileResult>) {
    loop {
        let (job_id, job) = {
            let mut state = lock_state(&shared);
            loop {
                if state.shutdown {
                    return;
                }
                if let Some(queued) = state.queue.pop_front() {
                    state.queued_keys.remove(&queued.job.key);
                    state.running_keys.insert(queued.job.key.clone());
                    state.running_jobs.insert(queued.job_id);
                    state
                        .tokens
                        .insert(queued.job_id, Arc::clone(&queued.job.cancel));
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

        {
            let mut state = lock_state(&shared);
            state.running_keys.remove(&job.key);
            state.running_jobs.remove(&job_id);
            state.tokens.remove(&job_id);
        }

        if let Ok(output) = result {
            if job.cancel.load(Ordering::Acquire) {
                continue;
            }
            let _ = result_tx.send(TileResult {
                session_id: job.session_id,
                projection_generation: job.projection_generation,
                key: job.key,
                coord: job.coord,
                tile: Arc::new(output.tile),
                stats: output.stats,
                elapsed_ms,
            });
        }
    }
}

fn lock_state(shared: &PoolShared) -> std::sync::MutexGuard<'_, PoolState> {
    shared
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
