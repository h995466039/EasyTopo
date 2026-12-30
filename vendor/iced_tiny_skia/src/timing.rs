//! Cumulative CPU renderer timing counters and an opt-in present probe.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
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

/// Maximum number of software-present records retained between drains.
///
/// Once the queue is full, newer records are discarded and counted in
/// [`PresentProbeBatch::overflowed_records`].
pub const PRESENT_PROBE_CAPACITY: usize = 4096;

/// One real software-window presentation attempt on the probed thread.
///
/// A record is produced for every enabled call to the software compositor's
/// `present` entry point, including attempts that fail. It is not produced for
/// direct [`crate::Renderer::draw`] calls or screenshots.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SoftwarePresentRecord {
    /// Monotonic per-thread sequence number.
    ///
    /// The counter persists across stop/begin cycles and drains. A record that
    /// overflows the bounded queue still consumes a sequence number.
    pub sequence: u64,
    /// Time immediately after buffer acquisition failed or
    /// `buffer.present()` returned.
    pub completed_at: Instant,
    /// Time spent acquiring the presentation buffer.
    pub buffer_acquire_ns: u64,
    /// Time spent in [`crate::Renderer::draw`].
    ///
    /// This is zero when damage composition was skipped or buffer acquisition
    /// failed.
    pub composite_ns: u64,
    /// Time spent converting image pixels inside [`crate::Renderer::draw`].
    pub format_conversion_ns: u64,
    /// Number of image pixel conversions performed inside
    /// [`crate::Renderer::draw`].
    pub format_conversion_count: u64,
    /// Time spent in `on_pre_present`, measured independently of
    /// `buffer.present()`.
    ///
    /// This is zero when buffer acquisition failed before the callback.
    pub pre_present_ns: u64,
    /// Time spent in `buffer.present()`, measured independently of
    /// `on_pre_present`.
    ///
    /// This is zero when buffer acquisition failed before submission.
    pub buffer_present_ns: u64,
    /// Whether non-empty damage entered the composition path and called
    /// [`crate::Renderer::draw`].
    pub damage_drawn: bool,
    /// Whether at least one damage rectangle passed to
    /// [`crate::Renderer::draw`], after damage grouping, covered the complete
    /// logical viewport.
    ///
    /// Partial damage composition never sets this flag, and separate partial
    /// rectangles are never summed into a full-window claim. The flag describes
    /// client-side composition only; it makes no claim about internal copies
    /// performed by the windowing system during presentation.
    pub full_window_composite: bool,
    /// Physical width of the presented window.
    pub physical_width: u32,
    /// Physical height of the presented window.
    pub physical_height: u32,
    /// Whether both buffer acquisition and `buffer.present()` succeeded.
    pub success: bool,
}

/// Wall-clock statistics for uncached glyph rasterization calls.
///
/// A call is counted only when `GlyphCache` actually misses and invokes
/// `SwashCache::get_image_uncached`. Cache hits are excluded. Calls made while
/// the probe is disabled are excluded.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GlyphRasterizationStats {
    /// Number of `get_image_uncached` calls.
    pub uncached_calls: u64,
    /// Total wall time from immediately before `get_image_uncached` through
    /// checking whether its result is `None` or has a zero width or height.
    pub uncached_ns: u64,
    /// Wall time of the first uncached call in this batch, covering both
    /// `get_image_uncached` and the `None`/zero-size result check.
    ///
    /// This is `None` when no uncached call occurred.
    pub first_uncached_ns: Option<u64>,
    /// Number of uncached calls that produced no drawable image.
    ///
    /// This includes `get_image_uncached` returning `None` and images with a
    /// zero width or height. Such calls do not populate the glyph cache, so a
    /// later attempt is another uncached call and is counted again.
    pub no_image_calls: u64,
}

/// Data removed from the current thread's software-render probe.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PresentProbeBatch {
    /// At most [`PRESENT_PROBE_CAPACITY`] software-present records.
    pub records: Vec<SoftwarePresentRecord>,
    /// Enabled presents discarded because `records` was already full when they
    /// completed.
    pub overflowed_records: u64,
    /// Uncached glyph calls accumulated since the previous drain or begin.
    pub glyphs: GlyphRasterizationStats,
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
    static PRESENT_PROBE_ENABLED: Cell<bool> = const { Cell::new(false) };
    static PRESENT_PROBE_STATE: RefCell<Option<PresentProbeState>> =
        const { RefCell::new(None) };
    static NEXT_PRESENT_SEQUENCE: Cell<u64> = const { Cell::new(0) };
}

/// Returns a snapshot of the current thread's cumulative renderer timings.
pub fn renderer_timings() -> RendererTimings {
    RENDERER_TIMINGS.with(Cell::get)
}

/// Enables per-present and uncached-glyph probing on the current thread.
///
/// Returns `true` when a new probe was started and `false` when the current
/// thread was already being probed. A new probe starts with empty records and
/// fresh glyph statistics; the present sequence counter is not reset. Only
/// presents begun after this call can join the new probe session.
pub fn begin_present_probe() -> bool {
    if PRESENT_PROBE_ENABLED.with(Cell::get) {
        return false;
    }

    let sequence_lower_bound =
        NEXT_PRESENT_SEQUENCE.with(|next| next.get().saturating_add(1));
    PRESENT_PROBE_STATE.with(|state| {
        *state.borrow_mut() =
            Some(PresentProbeState::new(sequence_lower_bound));
    });
    PRESENT_PROBE_ENABLED.with(|enabled| enabled.set(true));

    true
}

/// Drains records, overflow count, and glyph statistics without stopping.
///
/// The probe remains enabled and future records retain the bounded queue and
/// monotonic sequence. Draining does not start a new session, so an in-flight
/// present from the active session may finish into a later batch. Calling this
/// while inactive returns an empty batch.
pub fn drain_present_probe() -> PresentProbeBatch {
    if !PRESENT_PROBE_ENABLED.with(Cell::get) {
        return PresentProbeBatch::default();
    }

    PRESENT_PROBE_STATE.with(|state| {
        let mut state = state.borrow_mut();

        state
            .as_mut()
            .map(PresentProbeState::drain_batch)
            .unwrap_or_default()
    })
}

/// Disables probing on the current thread and returns all remaining data.
///
/// Calling this while inactive returns an empty batch. Sequence numbers for
/// later probes on this thread continue from the last assigned value. A
/// present still in flight when this function is called is abandoned, even if
/// probing is started again before that present completes.
pub fn stop_present_probe() -> PresentProbeBatch {
    PRESENT_PROBE_ENABLED.with(|enabled| enabled.set(false));

    PRESENT_PROBE_STATE.with(|state| {
        state
            .borrow_mut()
            .take()
            .map(PresentProbeState::into_batch)
            .unwrap_or_default()
    })
}

pub(crate) fn start() -> Instant {
    Instant::now()
}

pub(crate) fn finish(stage: Stage, started_at: Instant) {
    record(stage, started_at.elapsed());
}

pub(crate) fn record(stage: Stage, duration: Duration) {
    let elapsed_ns = duration_ns(duration);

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

#[derive(Debug)]
struct PresentProbeState {
    sequence_lower_bound: u64,
    records: VecDeque<SoftwarePresentRecord>,
    overflowed_records: u64,
    glyphs: GlyphRasterizationStats,
}

impl PresentProbeState {
    fn new(sequence_lower_bound: u64) -> Self {
        Self {
            sequence_lower_bound,
            records: VecDeque::with_capacity(PRESENT_PROBE_CAPACITY),
            overflowed_records: 0,
            glyphs: GlyphRasterizationStats::default(),
        }
    }

    fn drain_batch(&mut self) -> PresentProbeBatch {
        PresentProbeBatch {
            records: self.records.drain(..).collect(),
            overflowed_records: std::mem::take(&mut self.overflowed_records),
            glyphs: std::mem::take(&mut self.glyphs),
        }
    }

    fn into_batch(mut self) -> PresentProbeBatch {
        self.drain_batch()
    }
}

#[derive(Debug)]
pub(crate) struct PresentProbeFrame {
    sequence: u64,
    physical_width: u32,
    physical_height: u32,
    previous_timings: RendererTimings,
    buffer_acquire_ns: u64,
    composite_ns: u64,
    format_conversion_ns: u64,
    format_conversion_count: u64,
}

pub(crate) fn begin_present_frame(
    physical_width: u32,
    physical_height: u32,
) -> Option<PresentProbeFrame> {
    if !PRESENT_PROBE_ENABLED.with(Cell::get) {
        return None;
    }

    let sequence = NEXT_PRESENT_SEQUENCE.with(|next| {
        let sequence = next.get().saturating_add(1);
        next.set(sequence);
        sequence
    });

    Some(PresentProbeFrame {
        sequence,
        physical_width,
        physical_height,
        previous_timings: renderer_timings(),
        buffer_acquire_ns: 0,
        composite_ns: 0,
        format_conversion_ns: 0,
        format_conversion_count: 0,
    })
}

impl PresentProbeFrame {
    pub(crate) fn buffer_acquire_finished(&mut self) {
        let timings = renderer_timings();

        self.buffer_acquire_ns = timings
            .buffer_acquire_ns
            .saturating_sub(self.previous_timings.buffer_acquire_ns);
        self.previous_timings = timings;
    }

    pub(crate) fn composite_finished(&mut self) {
        let timings = renderer_timings();

        self.composite_ns = timings
            .composite_ns
            .saturating_sub(self.previous_timings.composite_ns);
        self.format_conversion_ns = timings
            .format_conversion_ns
            .saturating_sub(self.previous_timings.format_conversion_ns);
        self.format_conversion_count = timings
            .format_conversion_count
            .saturating_sub(self.previous_timings.format_conversion_count);
        self.previous_timings = timings;
    }
}

pub(crate) struct PresentProbeCompletion {
    pub(crate) completed_at: Instant,
    pub(crate) pre_present: Duration,
    pub(crate) buffer_present: Duration,
    pub(crate) damage_drawn: bool,
    pub(crate) full_window_composite: bool,
    pub(crate) success: bool,
}

pub(crate) fn finish_present_frame(
    frame: PresentProbeFrame,
    completion: PresentProbeCompletion,
) {
    let PresentProbeCompletion {
        completed_at,
        pre_present,
        buffer_present,
        damage_drawn,
        full_window_composite,
        success,
    } = completion;

    let record = SoftwarePresentRecord {
        sequence: frame.sequence,
        completed_at,
        buffer_acquire_ns: frame.buffer_acquire_ns,
        composite_ns: frame.composite_ns,
        format_conversion_ns: frame.format_conversion_ns,
        format_conversion_count: frame.format_conversion_count,
        pre_present_ns: duration_ns(pre_present),
        buffer_present_ns: duration_ns(buffer_present),
        damage_drawn,
        full_window_composite,
        physical_width: frame.physical_width,
        physical_height: frame.physical_height,
        success,
    };

    PRESENT_PROBE_STATE.with(|state| {
        let mut state = state.borrow_mut();
        let Some(state) = state.as_mut() else {
            return;
        };

        if frame.sequence < state.sequence_lower_bound {
            return;
        }

        if state.records.len() >= PRESENT_PROBE_CAPACITY {
            state.overflowed_records =
                state.overflowed_records.saturating_add(1);
        } else {
            state.records.push_back(record);
        }
    });
}

#[derive(Debug)]
pub(crate) struct GlyphProbeTimer {
    started_at: Instant,
}

pub(crate) fn begin_glyph_probe() -> Option<GlyphProbeTimer> {
    if !PRESENT_PROBE_ENABLED.with(Cell::get) {
        return None;
    }

    Some(GlyphProbeTimer {
        started_at: Instant::now(),
    })
}

impl GlyphProbeTimer {
    pub(crate) fn finish(self, no_image: bool) {
        let elapsed_ns = duration_ns(self.started_at.elapsed());

        PRESENT_PROBE_STATE.with(|state| {
            let mut state = state.borrow_mut();
            let Some(state) = state.as_mut() else {
                return;
            };

            state.glyphs.uncached_calls =
                state.glyphs.uncached_calls.saturating_add(1);
            state.glyphs.uncached_ns =
                state.glyphs.uncached_ns.saturating_add(elapsed_ns);

            if state.glyphs.first_uncached_ns.is_none() {
                state.glyphs.first_uncached_ns = Some(elapsed_ns);
            }

            if no_image {
                state.glyphs.no_image_calls =
                    state.glyphs.no_image_calls.saturating_add(1);
            }
        });
    }
}

fn duration_ns(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    struct TestFrame {
        width: u32,
        height: u32,
        acquire: Duration,
        conversion: Option<Duration>,
        composite: Duration,
        pre_present: Duration,
        buffer_present: Duration,
        damage_drawn: bool,
        full_window_composite: bool,
        success: bool,
    }

    impl TestFrame {
        fn succeeded() -> Self {
            Self {
                width: 640,
                height: 480,
                acquire: Duration::from_nanos(11),
                conversion: Some(Duration::from_nanos(7)),
                composite: Duration::from_nanos(23),
                pre_present: Duration::from_nanos(5),
                buffer_present: Duration::from_nanos(9),
                damage_drawn: true,
                full_window_composite: false,
                success: true,
            }
        }
    }

    fn record_test_frame(spec: TestFrame, completed_at: Instant) {
        let mut frame =
            begin_present_frame(spec.width, spec.height).expect("active probe");

        record(Stage::BufferAcquire, spec.acquire);
        frame.buffer_acquire_finished();

        if let Some(conversion) = spec.conversion {
            record(Stage::FormatConversion, conversion);
        }

        record(Stage::Composite, spec.composite);
        frame.composite_finished();
        record(Stage::Present, spec.pre_present + spec.buffer_present);
        finish_present_frame(
            frame,
            PresentProbeCompletion {
                completed_at,
                pre_present: spec.pre_present,
                buffer_present: spec.buffer_present,
                damage_drawn: spec.damage_drawn,
                full_window_composite: spec.full_window_composite,
                success: spec.success,
            },
        );
    }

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

    #[test]
    fn present_probe_is_opt_in_and_records_wall_clock_fields() {
        let _ = stop_present_probe();
        let timings_before = renderer_timings();

        assert!(begin_present_frame(100, 50).is_none());
        assert!(begin_glyph_probe().is_none());
        assert_eq!(renderer_timings(), timings_before);
        assert_eq!(drain_present_probe(), PresentProbeBatch::default());

        assert!(begin_present_probe());
        assert!(!begin_present_probe());

        let completed_at = Instant::now();
        let spec = TestFrame::succeeded();
        record_test_frame(spec, completed_at);

        let mut batch = drain_present_probe();
        assert_eq!(batch.overflowed_records, 0);
        assert_eq!(batch.records.len(), 1);

        let present_record = batch.records.pop().expect("one present record");
        assert!(present_record.sequence > 0);
        assert_eq!(present_record.completed_at, completed_at);
        assert_eq!(present_record.buffer_acquire_ns, 11);
        assert_eq!(present_record.composite_ns, 23);
        assert_eq!(present_record.format_conversion_ns, 7);
        assert_eq!(present_record.format_conversion_count, 1);
        assert_eq!(present_record.pre_present_ns, 5);
        assert_eq!(present_record.buffer_present_ns, 9);
        assert!(present_record.damage_drawn);
        assert!(!present_record.full_window_composite);
        assert_eq!(present_record.physical_width, 640);
        assert_eq!(present_record.physical_height, 480);
        assert!(present_record.success);

        let first_sequence = present_record.sequence;
        let glyph_probe = begin_glyph_probe().expect("probe still active");
        glyph_probe.finish(true);
        let glyph_batch = stop_present_probe();
        assert_eq!(glyph_batch.glyphs.uncached_calls, 1);
        assert_eq!(glyph_batch.glyphs.no_image_calls, 1);
        assert!(begin_present_frame(640, 480).is_none());

        assert!(begin_present_probe());
        record_test_frame(
            TestFrame {
                full_window_composite: true,
                ..spec
            },
            Instant::now(),
        );
        let restarted = stop_present_probe();
        assert_eq!(restarted.records.len(), 1);
        assert!(restarted.records[0].sequence > first_sequence);
        assert!(restarted.records[0].full_window_composite);

        assert!(begin_present_probe());
        let failed_at = Instant::now();
        let mut failed_frame =
            begin_present_frame(64, 64).expect("active probe");
        record(Stage::BufferAcquire, Duration::from_nanos(3));
        failed_frame.buffer_acquire_finished();
        finish_present_frame(
            failed_frame,
            PresentProbeCompletion {
                completed_at: failed_at,
                pre_present: Duration::ZERO,
                buffer_present: Duration::ZERO,
                damage_drawn: false,
                full_window_composite: false,
                success: false,
            },
        );

        let failed_batch = stop_present_probe();
        assert_eq!(failed_batch.records.len(), 1);
        let failed = failed_batch.records[0];
        assert_eq!(failed.completed_at, failed_at);
        assert_eq!(failed.buffer_acquire_ns, 3);
        assert_eq!(failed.composite_ns, 0);
        assert_eq!(failed.format_conversion_count, 0);
        assert_eq!(failed.pre_present_ns, 0);
        assert_eq!(failed.buffer_present_ns, 0);
        assert!(!failed.damage_drawn);
        assert!(!failed.full_window_composite);
        assert!(!failed.success);
    }

    #[test]
    fn present_probe_collects_stage_deltas_in_separate_drains() {
        let _ = stop_present_probe();
        let timings_before = renderer_timings();
        assert!(begin_present_probe());

        let first = TestFrame {
            acquire: Duration::from_nanos(12),
            conversion: Some(Duration::from_nanos(17)),
            composite: Duration::from_nanos(31),
            pre_present: Duration::from_nanos(40),
            buffer_present: Duration::from_nanos(50),
            ..TestFrame::succeeded()
        };
        record_test_frame(first, Instant::now());
        let first_batch = drain_present_probe();
        assert_eq!(first_batch.records.len(), 1);
        assert_eq!(first_batch.records[0].buffer_acquire_ns, 12);
        assert_eq!(first_batch.records[0].composite_ns, 31);
        assert_eq!(first_batch.records[0].format_conversion_ns, 17);
        assert_eq!(first_batch.records[0].format_conversion_count, 1);
        assert_eq!(first_batch.records[0].pre_present_ns, 40);
        assert_eq!(first_batch.records[0].buffer_present_ns, 50);

        let second = TestFrame {
            acquire: Duration::from_nanos(5),
            conversion: None,
            composite: Duration::from_nanos(19),
            pre_present: Duration::from_nanos(6),
            buffer_present: Duration::from_nanos(8),
            full_window_composite: true,
            ..TestFrame::succeeded()
        };
        record_test_frame(second, Instant::now());
        let second_batch = stop_present_probe();
        assert_eq!(second_batch.records.len(), 1);
        assert_eq!(
            second_batch.records[0].sequence,
            first_batch.records[0].sequence + 1
        );
        assert_eq!(second_batch.records[0].format_conversion_count, 0);
        assert_eq!(second_batch.records[0].pre_present_ns, 6);
        assert_eq!(second_batch.records[0].buffer_present_ns, 8);
        assert!(second_batch.records[0].full_window_composite);

        let timings_after = renderer_timings();
        assert_eq!(
            timings_after.buffer_acquire_ns - timings_before.buffer_acquire_ns,
            17
        );
        assert_eq!(
            timings_after.buffer_acquire_count
                - timings_before.buffer_acquire_count,
            2
        );
        assert_eq!(
            timings_after.format_conversion_ns
                - timings_before.format_conversion_ns,
            17
        );
        assert_eq!(
            timings_after.format_conversion_count
                - timings_before.format_conversion_count,
            1
        );
        assert_eq!(
            timings_after.composite_ns - timings_before.composite_ns,
            50
        );
        assert_eq!(
            timings_after.composite_count - timings_before.composite_count,
            2
        );
        assert_eq!(timings_after.present_ns - timings_before.present_ns, 104);
        assert_eq!(
            timings_after.present_count - timings_before.present_count,
            2
        );
    }

    #[test]
    fn present_probe_queue_is_bounded_and_counts_overflow() {
        let _ = stop_present_probe();
        assert!(begin_present_probe());

        let first_started_at = Instant::now();
        let mut spec = TestFrame::succeeded();
        spec.conversion = None;
        spec.composite = Duration::ZERO;

        for index in 0..PRESENT_PROBE_CAPACITY + 37 {
            record_test_frame(
                spec,
                first_started_at + Duration::from_nanos(index as u64),
            );
        }

        let first = drain_present_probe();
        assert_eq!(first.records.len(), PRESENT_PROBE_CAPACITY);
        assert_eq!(first.overflowed_records, 37);
        assert_eq!(
            first.records.last().expect("last retained record").sequence
                - first.records[0].sequence
                + 1,
            PRESENT_PROBE_CAPACITY as u64
        );
        let capacity_after_first_drain = PRESENT_PROBE_STATE.with(|state| {
            state
                .borrow()
                .as_ref()
                .expect("active state")
                .records
                .capacity()
        });

        let second_started_at = Instant::now();
        for index in 0..PRESENT_PROBE_CAPACITY + 37 {
            record_test_frame(
                spec,
                second_started_at + Duration::from_nanos(index as u64),
            );
        }

        let second = drain_present_probe();
        assert_eq!(second.records.len(), PRESENT_PROBE_CAPACITY);
        assert_eq!(second.overflowed_records, 37);
        assert_eq!(
            second.records[0].sequence,
            first.records.last().expect("last retained record").sequence + 38
        );
        let capacity_after_second_drain = PRESENT_PROBE_STATE.with(|state| {
            state
                .borrow()
                .as_ref()
                .expect("active state")
                .records
                .capacity()
        });
        assert_eq!(capacity_after_second_drain, capacity_after_first_drain);

        let final_record = Instant::now();
        record_test_frame(spec, final_record);
        let final_batch = stop_present_probe();
        assert_eq!(final_batch.records.len(), 1);
        assert_eq!(final_batch.overflowed_records, 0);
        assert_eq!(final_batch.records[0].completed_at, final_record);
        assert_eq!(
            final_batch.records[0].sequence,
            second
                .records
                .last()
                .expect("last retained record")
                .sequence
                + 38
        );
    }

    #[test]
    fn present_probe_is_isolated_per_thread() {
        let _ = stop_present_probe();
        assert!(begin_present_probe());

        let main_spec = TestFrame {
            width: 320,
            height: 200,
            ..TestFrame::succeeded()
        };
        record_test_frame(main_spec, Instant::now());

        let child_batch = std::thread::spawn(|| {
            assert!(begin_present_frame(1, 1).is_none());
            assert_eq!(drain_present_probe(), PresentProbeBatch::default());
            assert!(begin_present_probe());

            let child_spec = TestFrame {
                width: 800,
                height: 600,
                ..TestFrame::succeeded()
            };
            record_test_frame(child_spec, Instant::now());
            let glyph = begin_glyph_probe().expect("child probe active");
            glyph.finish(false);
            stop_present_probe()
        })
        .join()
        .expect("child thread");

        assert_eq!(child_batch.records.len(), 1);
        assert_eq!(child_batch.records[0].sequence, 1);
        assert_eq!(child_batch.records[0].physical_width, 800);
        assert_eq!(child_batch.records[0].physical_height, 600);
        assert_eq!(child_batch.glyphs.uncached_calls, 1);

        let main_batch = stop_present_probe();
        assert_eq!(main_batch.records.len(), 1);
        assert_eq!(main_batch.records[0].physical_width, 320);
        assert_eq!(main_batch.records[0].physical_height, 200);
        assert_eq!(main_batch.glyphs.uncached_calls, 0);
    }

    #[test]
    fn reentrant_stop_and_begin_abandons_inflight_present() {
        let _ = stop_present_probe();
        assert!(begin_present_probe());

        let old_frame = begin_present_frame(320, 200).expect("active probe");
        let old_sequence = old_frame.sequence;
        assert_eq!(stop_present_probe(), PresentProbeBatch::default());
        assert!(begin_present_probe());

        finish_present_frame(
            old_frame,
            PresentProbeCompletion {
                completed_at: Instant::now(),
                pre_present: Duration::ZERO,
                buffer_present: Duration::ZERO,
                damage_drawn: true,
                full_window_composite: true,
                success: true,
            },
        );
        let after_old_frame = drain_present_probe();
        assert!(after_old_frame.records.is_empty());
        assert_eq!(after_old_frame.overflowed_records, 0);

        let new_frame =
            begin_present_frame(640, 480).expect("new probe active");
        assert_eq!(new_frame.sequence, old_sequence + 1);
        finish_present_frame(
            new_frame,
            PresentProbeCompletion {
                completed_at: Instant::now(),
                pre_present: Duration::ZERO,
                buffer_present: Duration::ZERO,
                damage_drawn: true,
                full_window_composite: true,
                success: true,
            },
        );

        let new_session = stop_present_probe();
        assert_eq!(new_session.records.len(), 1);
        assert_eq!(new_session.records[0].sequence, old_sequence + 1);
        assert_eq!(new_session.records[0].physical_width, 640);
        assert_eq!(new_session.records[0].physical_height, 480);
    }

    #[test]
    fn drain_does_not_split_an_active_session() {
        let _ = stop_present_probe();
        assert!(begin_present_probe());

        let frame = begin_present_frame(640, 480).expect("active probe");
        let sequence = frame.sequence;
        let completed_at = Instant::now();

        assert_eq!(drain_present_probe(), PresentProbeBatch::default());

        finish_present_frame(
            frame,
            PresentProbeCompletion {
                completed_at,
                pre_present: Duration::ZERO,
                buffer_present: Duration::ZERO,
                damage_drawn: true,
                full_window_composite: false,
                success: true,
            },
        );

        let batch = stop_present_probe();
        assert_eq!(batch.records.len(), 1);
        assert_eq!(batch.records[0].sequence, sequence);
        assert_eq!(batch.records[0].completed_at, completed_at);
    }

    #[test]
    fn glyph_probe_tracks_first_total_and_no_image_calls() {
        let _ = stop_present_probe();
        assert!(begin_present_probe());

        begin_glyph_probe().expect("active probe").finish(false);
        begin_glyph_probe().expect("active probe").finish(true);

        let batch = drain_present_probe();
        assert_eq!(batch.glyphs.uncached_calls, 2);
        assert_eq!(batch.glyphs.no_image_calls, 1);
        let first =
            batch.glyphs.first_uncached_ns.expect("first call recorded");
        assert!(batch.glyphs.uncached_ns >= first);

        begin_glyph_probe().expect("active probe").finish(false);
        let final_batch = stop_present_probe();
        assert_eq!(final_batch.glyphs.uncached_calls, 1);
        assert_eq!(final_batch.glyphs.no_image_calls, 0);
        assert!(final_batch.glyphs.first_uncached_ns.is_some());
        assert!(begin_glyph_probe().is_none());
    }
}
