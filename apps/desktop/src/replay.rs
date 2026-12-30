use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::TAU;

use iced_tiny_skia::RendererTimings;
use serde::Serialize;
use topo_core::{Diagnostic, Point};
use topo_render::{Camera, DetailLevel, LogicalSize, ProjectionStats};

pub const PRESENTATION_PROXY: &str =
    "iced_frame_observed_after_draw_and_present_call; not platform scanout";
pub const INPUT_TIMEOUT_MS: f64 = 2_000.0;
pub const CLEAR_TIMEOUT_MS: f64 = 5_000.0;
pub const DEFAULT_TRACK_SECONDS: f64 = 15.0;
pub const DEFAULT_SAMPLE_RATE: f64 = 60.0;
pub const GESTURE_PAN_SIMPLIFICATION: &str = "normal_labels_hidden+group_boxes_hidden";
pub const GESTURE_DRAG_SIMPLIFICATION: &str =
    "normal_labels_hidden+group_boxes_hidden+drag_exclusion+dynamic_straight_links";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrackKind {
    Pan,
    Zoom,
    NodeDrag,
    GroupDrag,
}

impl TrackKind {
    pub fn all() -> Vec<Self> {
        vec![Self::Pan, Self::Zoom, Self::NodeDrag, Self::GroupDrag]
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pan => "pan",
            Self::Zoom => "zoom",
            Self::NodeDrag => "node_drag",
            Self::GroupDrag => "group_drag",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pan" => Some(Self::Pan),
            "zoom" => Some(Self::Zoom),
            "node_drag" => Some(Self::NodeDrag),
            "group_drag" => Some(Self::GroupDrag),
            _ => None,
        }
    }

    pub const fn centers_on_group_title(self) -> bool {
        matches!(self, Self::GroupDrag)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackSample {
    pub k: usize,
    pub t_s: f64,
    pub s: f64,
}

pub fn samples_expected(seconds: f64) -> usize {
    (seconds * DEFAULT_SAMPLE_RATE).round().max(0.0) as usize + 1
}

pub fn track_sample(k: usize) -> TrackSample {
    let t_s = k as f64 / DEFAULT_SAMPLE_RATE;
    let s = (TAU * t_s / 5.0).sin();
    TrackSample { k, t_s, s }
}

pub fn sample_time_ms(k: usize) -> f64 {
    k as f64 / DEFAULT_SAMPLE_RATE * 1000.0
}

pub fn target_zoom_for_s(s: f64) -> f64 {
    2.0_f64.powf(2.5 * s)
}

pub fn clamp_zoom(zoom: f64) -> f64 {
    zoom.clamp(0.001, 8.0)
}

pub fn anchor_zoom_center(
    base_center: Point,
    base_zoom: f64,
    new_zoom: f64,
    viewport: LogicalSize,
    anchor_logical: Point,
) -> Point {
    let dx = anchor_logical.x - viewport.width * 0.5;
    let dy = anchor_logical.y - viewport.height * 0.5;
    let world_x = base_center.x + dx / base_zoom;
    let world_y = base_center.y + dy / base_zoom;
    Point::new(world_x - dx / new_zoom, world_y - dy / new_zoom)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewTransform {
    pub scale: f64,
    pub translate_x: f64,
    pub translate_y: f64,
}

impl PreviewTransform {
    pub fn apply(self, x: f64, y: f64) -> (f64, f64) {
        (
            self.scale * x + self.translate_x,
            self.scale * y + self.translate_y,
        )
    }
}

pub fn preview_transform(
    base_camera: Camera,
    current_camera: Camera,
    viewport: LogicalSize,
) -> PreviewTransform {
    let scale = current_camera.zoom / base_camera.zoom;
    let translate_x = scale
        * (base_camera.center_world.x * base_camera.zoom - viewport.width * 0.5)
        - current_camera.center_world.x * current_camera.zoom
        + viewport.width * 0.5;
    let translate_y = scale
        * (base_camera.center_world.y * base_camera.zoom - viewport.height * 0.5)
        - current_camera.center_world.y * current_camera.zoom
        + viewport.height * 0.5;
    PreviewTransform {
        scale,
        translate_x,
        translate_y,
    }
}

pub fn track_displacement(track: TrackKind, s: f64) -> (f64, f64) {
    match track {
        TrackKind::Pan => (240.0 * s, 120.0 * s),
        TrackKind::Zoom => (0.0, 0.0),
        TrackKind::NodeDrag | TrackKind::GroupDrag => (160.0 * s, 80.0 * s),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct PendingInput {
    sequence: usize,
    time_ms: f64,
    target_revision: u64,
    timed_out: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EffectiveFrameCoverage {
    pub frame: usize,
    pub observed_ms: f64,
    pub drawn_revision: u64,
    pub first_input_sequence: usize,
    pub last_input_sequence: usize,
    pub consumed_inputs: usize,
    pub merged_inputs: usize,
}

#[derive(Clone, Debug, Default)]
pub struct InputFrameTracker {
    pending: VecDeque<PendingInput>,
    pub inputs_valid: usize,
    pub inputs_no_change: usize,
    pub inputs_merged: usize,
    pub inputs_unresponsive: usize,
    pub input_timeout_count: usize,
    pub frame_timeout_count: usize,
    pub effective_frame_count: usize,
    pub frame_observed_ms: Vec<f64>,
    pub frame_intervals_ms: Vec<f64>,
    pub input_latencies_ms: Vec<f64>,
    pub effective_frames: Vec<EffectiveFrameCoverage>,
    pub input_times_ms: Vec<f64>,
    last_effective_frame_ms: Option<f64>,
}

impl InputFrameTracker {
    pub fn record_no_change(&mut self) {
        self.inputs_no_change += 1;
    }

    pub fn record_valid(&mut self, time_ms: f64, target_revision: u64) {
        self.inputs_valid += 1;
        self.input_times_ms.push(time_ms);
        self.pending.push_back(PendingInput {
            sequence: self.inputs_valid,
            time_ms,
            target_revision,
            timed_out: false,
        });
    }

    pub fn observe_frame(
        &mut self,
        observed_ms: f64,
        drawn_revision: u64,
        timeout_limit_ms: f64,
    ) -> bool {
        let covered = self
            .pending
            .iter()
            .take_while(|input| input.target_revision <= drawn_revision)
            .count();
        if covered == 0 {
            return false;
        }
        let first_input_sequence = self
            .pending
            .front()
            .map(|input| input.sequence)
            .unwrap_or_default();
        let last_input_sequence = self
            .pending
            .iter()
            .take(covered)
            .next_back()
            .map(|input| input.sequence)
            .unwrap_or(first_input_sequence);
        let merged_inputs = covered.saturating_sub(1);
        let earliest = self
            .pending
            .front()
            .map(|input| input.time_ms)
            .unwrap_or(observed_ms);
        let latency = (observed_ms - earliest).max(0.0);
        self.input_latencies_ms.push(latency);
        self.effective_frame_count += 1;
        self.frame_observed_ms.push(observed_ms);
        if let Some(previous) = self.last_effective_frame_ms {
            let interval = (observed_ms - previous).max(0.0);
            self.frame_intervals_ms.push(interval);
            if interval > timeout_limit_ms {
                self.frame_timeout_count += 1;
            }
        }
        self.last_effective_frame_ms = Some(observed_ms);
        self.inputs_merged += merged_inputs;
        self.effective_frames.push(EffectiveFrameCoverage {
            frame: self.effective_frame_count,
            observed_ms,
            drawn_revision,
            first_input_sequence,
            last_input_sequence,
            consumed_inputs: covered,
            merged_inputs,
        });
        for _ in 0..covered {
            let _ = self.pending.pop_front();
        }
        true
    }

    pub fn tick_timeouts(&mut self, now_ms: f64, timeout_limit_ms: f64) {
        for input in &mut self.pending {
            if !input.timed_out && now_ms - input.time_ms > timeout_limit_ms {
                input.timed_out = true;
                self.input_timeout_count += 1;
            }
        }
    }

    pub fn finalize_unresponsive(&mut self, now_ms: f64, timeout_limit_ms: f64) {
        for input in self.pending.drain(..) {
            if !input.timed_out && now_ms - input.time_ms >= timeout_limit_ms {
                self.input_timeout_count += 1;
            }
            self.inputs_unresponsive += 1;
        }
    }

    pub fn inputs_total(&self) -> usize {
        self.inputs_valid + self.inputs_no_change
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    pub fn has_pending_timeout(&self, now_ms: f64, timeout_limit_ms: f64) -> bool {
        self.pending
            .iter()
            .any(|input| now_ms - input.time_ms > timeout_limit_ms)
    }
}

pub fn p95_ms(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect::<Vec<_>>();
    if sorted.is_empty() {
        return 0.0;
    }
    sorted.sort_by(f64::total_cmp);
    let rank = ((0.95 * sorted.len() as f64).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[rank]
}

pub fn detail_level_label(level: DetailLevel) -> &'static str {
    match level {
        DetailLevel::Overview => "spatial_aggregate",
        DetailLevel::Reduced => "reduced",
        DetailLevel::Detailed => "detailed",
        DetailLevel::Inspection => "inspection",
    }
}

pub fn simplification_label(projection: &ProjectionStats) -> String {
    if projection.simplification_reasons.is_empty() {
        return "none".to_owned();
    }
    projection
        .simplification_reasons
        .iter()
        .map(|reason| match reason {
            topo_render::SimplificationReason::OverviewSpatialAggregation => {
                "overview_spatial_aggregation"
            }
            topo_render::SimplificationReason::OverviewManualFold => "overview_manual_fold",
            topo_render::SimplificationReason::ReducedNodeOutline => "reduced_node_outline",
            topo_render::SimplificationReason::ReducedStraightLinks => "reduced_straight_links",
            topo_render::SimplificationReason::ReducedParallelMerge => "reduced_parallel_merge",
            topo_render::SimplificationReason::DragExclusion => "drag_exclusion",
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub fn gesture_simplification_label(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Pan | TrackKind::Zoom => GESTURE_PAN_SIMPLIFICATION,
        TrackKind::NodeDrag | TrackKind::GroupDrag => GESTURE_DRAG_SIMPLIFICATION,
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct WindowRecord {
    pub content_logical_px: [f64; 2],
    pub content_physical_px: [u32; 2],
    pub scale_factor: f64,
    pub canvas_logical_px: [f64; 2],
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct StartupPhasesMs {
    pub read: f64,
    pub validate: f64,
    pub layout: f64,
    pub scene_build: f64,
    pub first_projection: f64,
    pub first_tiles: f64,
    pub first_draw_and_submit_proxy: f64,
    pub probe_click_to_frame_proxy: f64,
}

impl StartupPhasesMs {
    pub fn sum(&self) -> f64 {
        self.read
            + self.validate
            + self.layout
            + self.scene_build
            + self.first_projection
            + self.first_tiles
            + self.first_draw_and_submit_proxy
            + self.probe_click_to_frame_proxy
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ProbeRecord {
    pub pointer_logical: [f64; 2],
    pub expected_node_id: String,
    pub hit_kind: String,
    pub hit_sample_ids: Vec<String>,
    pub member_count: usize,
    pub contains_expected: bool,
    pub hit_ok: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct StartupProjectionRecord {
    pub detail_level: String,
    pub true_nodes: usize,
    pub true_links: usize,
    pub visible_nodes: usize,
    pub visible_aggregates: usize,
    pub aggregate_members: usize,
    pub visible_links: usize,
    pub aggregate_links: usize,
    pub visible_tiles: usize,
    pub cache_bytes: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct StartupRecord {
    pub open_command_to_first_interactive_ms: f64,
    pub phases_ms: StartupPhasesMs,
    pub probe: ProbeRecord,
    pub projection: StartupProjectionRecord,
}

#[derive(Clone, Debug, Serialize)]
pub struct TrackRecord {
    pub name: String,
    pub duration_ms: f64,
    pub samples_expected: usize,
    pub inputs_total: usize,
    pub inputs_valid: usize,
    pub inputs_no_change: usize,
    pub inputs_merged: usize,
    pub inputs_unresponsive: usize,
    pub timeout_limit_ms: f64,
    pub input_timeout_limit_ms: f64,
    pub input_timeout_count: usize,
    pub frame_timeout_count: usize,
    pub frame_observed_ms: Vec<f64>,
    pub frame_intervals_ms: Vec<f64>,
    pub input_latencies_ms: Vec<f64>,
    pub effective_frame_count: usize,
    pub effective_frames: Vec<EffectiveFrameCoverage>,
    pub clear_recovery_ms: Option<f64>,
    pub clear_timed_out: bool,
    pub hit_ok: bool,
    pub moved_members: usize,
    pub planned_members: usize,
    pub final_zoom: f64,
    pub cache_hits_delta: usize,
    pub cache_misses_delta: usize,
    pub cache_bytes_delta: i64,
    pub cache_bytes_start: usize,
    pub cache_bytes_end: usize,
    pub tile_rasters: usize,
    pub tile_raster_ms_total: f64,
    pub tile_raster_ms_p95: f64,
    pub dirty_tile_ratio_peak: f64,
    pub simplification: String,
    pub gesture_simplification: String,
    pub initial_projection: serde_json::Value,
    pub final_projection: serde_json::Value,
    pub input_times_ms: Vec<f64>,
    pub input_pointer_logical: Vec<[f64; 2]>,
    pub input_s: Vec<f64>,
    pub input_changed: Vec<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub render_timing: Option<BTreeMap<String, f64>>,
}

pub fn render_timing_delta(start: RendererTimings, end: RendererTimings) -> BTreeMap<String, f64> {
    let mut values = BTreeMap::new();
    insert_render_timing_stage(
        &mut values,
        "buffer_acquire",
        end.buffer_acquire_ns
            .saturating_sub(start.buffer_acquire_ns),
        end.buffer_acquire_count
            .saturating_sub(start.buffer_acquire_count),
    );
    insert_render_timing_stage(
        &mut values,
        "format_conversion",
        end.format_conversion_ns
            .saturating_sub(start.format_conversion_ns),
        end.format_conversion_count
            .saturating_sub(start.format_conversion_count),
    );
    // `Renderer::draw` can perform image pixel conversion internally, so its
    // cumulative duration already includes any nested format conversion time.
    // Emit both vendor counters directly rather than adding conversion into
    // composite a second time.
    insert_render_timing_stage(
        &mut values,
        "composite",
        end.composite_ns.saturating_sub(start.composite_ns),
        end.composite_count.saturating_sub(start.composite_count),
    );
    insert_render_timing_stage(
        &mut values,
        "present",
        end.present_ns.saturating_sub(start.present_ns),
        end.present_count.saturating_sub(start.present_count),
    );
    values
}

fn insert_render_timing_stage(
    values: &mut BTreeMap<String, f64>,
    stage: &str,
    total_ns: u64,
    count: u64,
) {
    let total_ms = total_ns as f64 / 1_000_000.0;
    insert_nonnegative_finite(values, format!("{stage}_ms_total"), total_ms);
    insert_nonnegative_finite(values, format!("{stage}_count"), count as f64);
    if count > 0 {
        insert_nonnegative_finite(
            values,
            format!("{stage}_ms_per_call"),
            total_ms / count as f64,
        );
    }
}

fn insert_nonnegative_finite(values: &mut BTreeMap<String, f64>, key: String, value: f64) {
    if value.is_finite() && value >= 0.0 {
        values.insert(key, value);
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct BenchRecord {
    pub schema_version: String,
    pub mode: String,
    pub set: String,
    pub round_index: usize,
    pub round_started_unix_ms: u64,
    pub round_finished_unix_ms: u64,
    pub fixture_path: String,
    pub fixture_sha256: String,
    pub window: WindowRecord,
    pub presentation_proxy: String,
    pub startup: StartupRecord,
    pub tracks: Vec<TrackRecord>,
    pub diagnostics: Vec<Diagnostic>,
    pub standard_protocol: bool,
    pub capture: Option<serde_json::Value>,
}

pub fn is_standard_protocol(mode: &str, runs: usize, tracks: &[TrackKind], seconds: f64) -> bool {
    let _ = mode;
    runs == 20
        && tracks.len() == 4
        && TrackKind::all()
            .iter()
            .all(|expected| tracks.contains(expected))
        && (seconds - DEFAULT_TRACK_SECONDS).abs() < 1.0e-9
}

#[cfg(test)]
mod tests {
    use super::{
        anchor_zoom_center, gesture_simplification_label, p95_ms, preview_transform,
        render_timing_delta, samples_expected, simplification_label, target_zoom_for_s,
        track_sample, BenchRecord, EffectiveFrameCoverage, InputFrameTracker, StartupPhasesMs,
        TrackKind, PRESENTATION_PROXY,
    };
    use iced_tiny_skia::RendererTimings;
    use topo_core::Point;
    use topo_render::{Camera, DetailLevel, LogicalSize, ProjectionStats};

    #[test]
    fn default_trajectory_has_901_samples_and_periodic_sine() {
        assert_eq!(samples_expected(15.0), 901);
        let first = track_sample(0);
        assert_eq!(first.k, 0);
        assert_eq!(first.t_s, 0.0);
        assert!(first.s.abs() < 1e-15);
        let peak = track_sample(75);
        assert!((peak.t_s - 1.25).abs() < 1e-12);
        assert!((peak.s - 1.0).abs() < 1e-12);
        let trough = track_sample(225);
        assert!((trough.s + 1.0).abs() < 1e-12);
        let last = track_sample(900);
        assert!((last.t_s - 15.0).abs() < 1e-12);
        assert!(last.s.abs() < 1e-12);
    }

    #[test]
    fn zoom_mapping_preserves_anchor_world_point() {
        let viewport = LogicalSize::new(904.0, 820.0);
        let base_center = Point::new(10.0, -20.0);
        let anchor = Point::new(250.0, 360.0);
        let base_zoom = 1.0;
        let new_zoom = target_zoom_for_s(0.75);
        let new_center = anchor_zoom_center(base_center, base_zoom, new_zoom, viewport, anchor);
        let world_x = base_center.x + (anchor.x - viewport.width * 0.5) / base_zoom;
        let world_y = base_center.y + (anchor.y - viewport.height * 0.5) / base_zoom;
        let screen_x = (world_x - new_center.x) * new_zoom + viewport.width * 0.5;
        let screen_y = (world_y - new_center.y) * new_zoom + viewport.height * 0.5;
        assert!((screen_x - anchor.x).abs() < 1e-10);
        assert!((screen_y - anchor.y).abs() < 1e-10);

        let base = Camera::new(base_center, base_zoom).unwrap();
        let current = Camera::new(new_center, new_zoom).unwrap();
        let transform = preview_transform(base, current, viewport);
        let (mapped_x, mapped_y) = transform.apply(anchor.x, anchor.y);
        assert!((mapped_x - anchor.x).abs() < 1e-10);
        assert!((mapped_y - anchor.y).abs() < 1e-10);
    }

    #[test]
    fn frame_tracker_merges_inputs_and_uses_earliest_latency() {
        let mut tracker = InputFrameTracker::default();
        tracker.record_no_change();
        tracker.record_valid(0.0, 10);
        tracker.record_valid(16.7, 11);
        assert!(!tracker.observe_frame(33.3, 9, 2000.0));
        assert!(tracker.observe_frame(33.3, 11, 2000.0));
        assert_eq!(tracker.inputs_valid, 2);
        assert_eq!(tracker.inputs_no_change, 1);
        assert_eq!(tracker.inputs_merged, 1);
        assert_eq!(tracker.effective_frame_count, 1);
        assert_eq!(tracker.input_latencies_ms, vec![33.3]);
        assert!(!tracker.observe_frame(50.0, 11, 2000.0));
        assert_eq!(tracker.effective_frame_count, 1);
    }

    #[test]
    fn frame_tracker_records_raw_effective_frame_coverage() {
        let mut tracker = InputFrameTracker::default();
        tracker.record_valid(0.0, 10);
        tracker.record_valid(16.7, 11);
        assert!(!tracker.observe_frame(33.3, 9, 2000.0));
        assert!(tracker.observe_frame(33.3, 11, 2000.0));
        assert_eq!(tracker.input_latencies_ms, vec![33.3]);
        assert_eq!(
            tracker.effective_frames,
            vec![EffectiveFrameCoverage {
                frame: 1,
                observed_ms: 33.3,
                drawn_revision: 11,
                first_input_sequence: 1,
                last_input_sequence: 2,
                consumed_inputs: 2,
                merged_inputs: 1,
            }]
        );
        assert!(!tracker.observe_frame(50.0, 11, 2000.0));
        assert_eq!(tracker.effective_frames.len(), 1);
    }

    #[test]
    fn renderer_timing_delta_reports_each_stage_without_double_counting() {
        let start = RendererTimings {
            buffer_acquire_ns: 100,
            buffer_acquire_count: 1,
            format_conversion_ns: 200,
            format_conversion_count: 1,
            composite_ns: 1_000,
            composite_count: 1,
            present_ns: 300,
            present_count: 1,
        };
        let end = RendererTimings {
            buffer_acquire_ns: 1_100_100,
            buffer_acquire_count: 3,
            format_conversion_ns: 4_200,
            format_conversion_count: 3,
            composite_ns: 3_001_000,
            composite_count: 3,
            present_ns: 2_000_300,
            present_count: 3,
        };
        let timing = render_timing_delta(start, end);

        assert_eq!(timing["buffer_acquire_ms_total"], 1.1);
        assert_eq!(timing["buffer_acquire_count"], 2.0);
        assert_eq!(timing["buffer_acquire_ms_per_call"], 0.55);
        assert_eq!(timing["format_conversion_ms_total"], 0.004);
        assert_eq!(timing["format_conversion_count"], 2.0);
        assert_eq!(timing["format_conversion_ms_per_call"], 0.002);
        assert_eq!(timing["composite_ms_total"], 3.0);
        assert_eq!(timing["composite_count"], 2.0);
        assert_eq!(timing["composite_ms_per_call"], 1.5);
        assert_eq!(timing["present_ms_total"], 2.0);
        assert_eq!(timing["present_count"], 2.0);
        assert_eq!(timing["present_ms_per_call"], 1.0);
        assert!(timing
            .values()
            .all(|value| value.is_finite() && *value >= 0.0));
        assert!(!timing.contains_key("total_ms"));
    }

    #[test]
    fn renderer_timing_delta_omits_rates_without_calls() {
        let timing = render_timing_delta(RendererTimings::default(), RendererTimings::default());

        assert_eq!(timing["composite_ms_total"], 0.0);
        assert_eq!(timing["composite_count"], 0.0);
        assert!(!timing.contains_key("composite_ms_per_call"));
    }

    #[test]
    fn frame_tracker_marks_unresponsive_and_timeouts() {
        let mut tracker = InputFrameTracker::default();
        tracker.record_valid(100.0, 1);
        tracker.tick_timeouts(2201.0, 2000.0);
        assert_eq!(tracker.input_timeout_count, 1);
        tracker.finalize_unresponsive(2500.0, 2000.0);
        assert_eq!(tracker.inputs_unresponsive, 1);
        assert_eq!(tracker.pending_count(), 0);
    }

    #[test]
    fn p95_uses_ceiling_rank() {
        let values = (1..=20).map(f64::from).collect::<Vec<_>>();
        assert_eq!(p95_ms(&values), 19.0);
        let values = (1..=21).map(f64::from).collect::<Vec<_>>();
        assert_eq!(p95_ms(&values), 20.0);
        assert_eq!(p95_ms(&[]), 0.0);
    }

    #[test]
    fn startup_phase_and_record_schema_fields_exist() {
        let phases = StartupPhasesMs {
            read: 1.0,
            validate: 2.0,
            layout: 3.0,
            scene_build: 4.0,
            first_projection: 5.0,
            first_tiles: 6.0,
            first_draw_and_submit_proxy: 7.0,
            probe_click_to_frame_proxy: 8.0,
        };
        assert_eq!(phases.sum(), 36.0);
        let value = serde_json::to_value(phases).unwrap();
        for key in [
            "read",
            "validate",
            "layout",
            "scene_build",
            "first_projection",
            "first_tiles",
            "first_draw_and_submit_proxy",
            "probe_click_to_frame_proxy",
        ] {
            assert!(value.get(key).is_some(), "missing {key}");
        }
        assert_eq!(
            PRESENTATION_PROXY,
            "iced_frame_observed_after_draw_and_present_call; not platform scanout"
        );
        let _type_check = std::mem::size_of::<BenchRecord>();
    }

    #[test]
    fn simplification_labels_are_stable() {
        let mut stats = ProjectionStats {
            snapshot_digest: 0,
            snapshot_generation: 0,
            scene_generation: 0,
            position_generation: 0,
            layout_generation: 0,
            view_generation: 0,
            projection_sequence: 0,
            detail_level: DetailLevel::Detailed,
            simplification_reasons: vec![],
            zoom: 1.0,
            dpi_scale: 1.0,
            logical_width: 904.0,
            logical_height: 820.0,
            content_origin_px: [0, 0],
            visible_tiles: 0,
            filtered_real_nodes: 0,
            filtered_real_links: 0,
            visible_real_nodes: 0,
            visible_real_links: 0,
            visible_representations: 0,
            visible_aggregates: 0,
            visible_aggregate_members: 0,
            visible_aggregate_edges: 0,
            visible_draw_links: 0,
            aggregate_grid_tier: None,
            aggregate_grid_world: None,
            drag_excluded_nodes: 0,
        };
        assert_eq!(simplification_label(&stats), "none");
        stats.simplification_reasons = vec![
            topo_render::SimplificationReason::ReducedNodeOutline,
            topo_render::SimplificationReason::ReducedParallelMerge,
        ];
        assert_eq!(
            simplification_label(&stats),
            "reduced_node_outline+reduced_parallel_merge"
        );
        assert_eq!(
            gesture_simplification_label(TrackKind::Pan),
            "normal_labels_hidden+group_boxes_hidden"
        );
        assert_eq!(
            gesture_simplification_label(TrackKind::NodeDrag),
            "normal_labels_hidden+group_boxes_hidden+drag_exclusion+dynamic_straight_links"
        );
    }
}
