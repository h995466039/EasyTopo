//! Cumulative CPU renderer timing counters.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// Cumulative timing counters for the software renderer on the current thread.
///
/// Timings are monotonic nanoseconds accumulated since the thread was created.
/// They are never reset automatically. A caller that wants per-track timings
/// should snapshot this value before and after the track and subtract.
///
/// The stage counters include failed operations where the underlying stage was
/// actually attempted. Operations that are skipped, such as composition when
/// no damage needs to be drawn, do not increment their counters.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RendererTimings {
    /// Time spent acquiring a software presentation buffer.
    pub buffer_acquire_ns: u64,
    /// Number of software presentation buffer acquisition attempts.
    pub buffer_acquire_count: u64,
    /// Time spent converting image or screenshot pixels between formats.
    pub format_conversion_ns: u64,
    /// Number of image or screenshot pixel format conversions.
    pub format_conversion_count: u64,
    /// Time spent inside [`crate::Renderer::draw`].
    pub composite_ns: u64,
    /// Number of [`crate::Renderer::draw`] calls.
    pub composite_count: u64,
    /// Time spent in `on_pre_present` and `buffer.present`.
    pub present_ns: u64,
    /// Number of software presentation attempts.
    pub present_count: u64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Stage {
    BufferAcquire,
    FormatConversion,
    Composite,
    Present,
}

const ZERO: RendererTimings = RendererTimings {
    buffer_acquire_ns: 0,
    buffer_acquire_count: 0,
    format_conversion_ns: 0,
    format_conversion_count: 0,
    composite_ns: 0,
    composite_count: 0,
    present_ns: 0,
    present_count: 0,
};

thread_local! {
    static RENDERER_TIMINGS: Cell<RendererTimings> = const { Cell::new(ZERO) };
}

/// Returns a snapshot of the current thread's cumulative renderer timings.
pub fn renderer_timings() -> RendererTimings {
    RENDERER_TIMINGS.with(Cell::get)
}

pub(crate) fn start() -> Instant {
    Instant::now()
}

pub(crate) fn finish(stage: Stage, started_at: Instant) {
    record(stage, started_at.elapsed());
}

pub(crate) fn record(stage: Stage, duration: Duration) {
    let elapsed_ns = u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX);

    RENDERER_TIMINGS.with(|cell| {
        let mut timings = cell.get();

        let (total, count) = match stage {
            Stage::BufferAcquire => (
                &mut timings.buffer_acquire_ns,
                &mut timings.buffer_acquire_count,
            ),
            Stage::FormatConversion => (
                &mut timings.format_conversion_ns,
                &mut timings.format_conversion_count,
            ),
            Stage::Composite => {
                (&mut timings.composite_ns, &mut timings.composite_count)
            }
            Stage::Present => {
                (&mut timings.present_ns, &mut timings.present_count)
            }
        };

        *total = (*total).saturating_add(elapsed_ns);
        *count = (*count).saturating_add(1);
        cell.set(timings);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_accumulate_on_the_current_thread() {
        let before = renderer_timings();

        record(Stage::BufferAcquire, Duration::from_nanos(11));
        record(Stage::FormatConversion, Duration::from_nanos(22));
        record(Stage::Composite, Duration::from_nanos(33));
        record(Stage::Present, Duration::from_nanos(44));
        record(Stage::Present, Duration::from_nanos(55));

        let after = renderer_timings();

        assert_eq!(after.buffer_acquire_ns - before.buffer_acquire_ns, 11);
        assert_eq!(after.buffer_acquire_count - before.buffer_acquire_count, 1);
        assert_eq!(
            after.format_conversion_ns - before.format_conversion_ns,
            22
        );
        assert_eq!(
            after.format_conversion_count - before.format_conversion_count,
            1
        );
        assert_eq!(after.composite_ns - before.composite_ns, 33);
        assert_eq!(after.composite_count - before.composite_count, 1);
        assert_eq!(after.present_ns - before.present_ns, 99);
        assert_eq!(after.present_count - before.present_count, 2);
    }

    #[test]
    fn snapshots_are_isolated_per_thread() {
        let timings = std::thread::spawn(renderer_timings)
            .join()
            .expect("measure a fresh thread");

        assert_eq!(timings, ZERO);
    }
}
