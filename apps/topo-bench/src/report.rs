use crate::records::{ProjectionMetrics, ValidatedRecord, STARTUP_PHASES};
use crate::sampling::SampleWindowSummary;
use crate::stats::{summarize, SummaryStats};
use crate::util::format_utc;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

pub const REPORT_SCHEMA_VERSION: &str = "m0-report-1";
pub const FAILURE_POLICY: &str = "Rounds are never retried or dropped. Expected rounds are the denominator, and completed plus failed rounds equals expected rounds.";
pub const AGGREGATION_POLICY: &str = "Metrics aggregate every validated raw record, including rounds failed for process or track reasons. Missing or null fields are omitted and never imputed. The count field is the number of actual values.";
pub const PRESENTATION_PROXY_NOTE: &str = "提交侧代理、非平台扫描输出。本报告只使用 desktop 记录的 Iced 提交侧代理指标，不能替代平台扫描输出确认，也不代表平台呈现达标。";
pub const FILESYSTEM_CACHE_POLICY: &str = "系统管理；topo-bench 未主动清理";

#[derive(Clone, Debug)]
pub(crate) struct RoundOutcome {
    pub round_index: usize,
    pub record: Option<ValidatedRecord>,
    pub raw_line: Option<usize>,
    pub reasons: Vec<String>,
    pub process_summary: SampleWindowSummary,
    pub cpu_sample_count: usize,
    pub exit_code: Option<i32>,
    pub termination_signal: Option<i32>,
    pub timed_out: bool,
    pub desktop_output: String,
    pub stdout_log: String,
    pub stderr_log: String,
    pub desktop_output_bytes: Option<u64>,
    pub desktop_output_sha256: Option<String>,
    pub stderr_excerpt: Option<String>,
}

impl RoundOutcome {
    #[must_use]
    pub fn succeeded(&self) -> bool {
        self.reasons.is_empty()
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub schema_version: &'static str,
    pub generated_at_unix_ms: u64,
    pub generated_at_utc: String,
    pub environment: EnvironmentReport,
    pub protocol: ProtocolReport,
    pub scenarios: Vec<ScenarioReport>,
    pub totals: TotalsReport,
    pub failure_policy: &'static str,
    pub aggregation_policy: &'static str,
    pub presentation_proxy_note: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct EnvironmentReport {
    pub cpu_model: String,
    pub logical_cpus: usize,
    pub total_memory_bytes: u64,
    pub os: String,
    pub arch: String,
    pub system_load_1m: Option<f64>,
    pub thermal_state: Option<String>,
    pub power_source_at_start: String,
    pub power_source_at_end: String,
    pub filesystem_cache_policy: &'static str,
    pub font_candidates: Vec<FontCandidateReport>,
    pub desktop_bin: String,
    pub desktop_bin_sha256: String,
    pub desktop_bin_size_bytes: u64,
    pub fixture_manifest_path: String,
    pub fixture_manifest_sha256: String,
    pub fixture_manifest_generator_version: String,
    pub fixture_manifest_seed: u64,
    pub fixture_manifest_standard: bool,
    pub fixtures: BTreeMap<String, FixtureEnvironmentReport>,
    pub cargo_lock_path: Option<String>,
    pub cargo_lock_sha256: Option<String>,
    pub rust_version: String,
    pub cargo_version: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct FontCandidateReport {
    pub path: String,
    pub exists: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct FixtureEnvironmentReport {
    pub path: String,
    pub sha256: String,
    pub byte_len: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProtocolReport {
    pub runs: usize,
    pub sets: Vec<String>,
    pub modes: Vec<String>,
    pub tracks: Vec<String>,
    pub seconds: f64,
    pub standard_protocol: bool,
    pub standard_protocol_reasons: Vec<String>,
    pub round_timeout_ms: u64,
    pub round_timeout_source: String,
    pub sampling_interval_ms: u64,
    pub cpu_percent_basis: &'static str,
    pub cpu_refresh_interval_ms: u64,
    pub presentation_proxy: &'static str,
    pub bench_capture_dir: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ScenarioReport {
    pub set: String,
    pub mode: String,
    pub expected_rounds: usize,
    pub raw_record_count: usize,
    pub completed_rounds: usize,
    pub failed_rounds: usize,
    pub all_rounds_succeeded: bool,
    pub raw_file: String,
    pub process_samples_file: String,
    pub failures_file: String,
    pub failure_code_counts: BTreeMap<String, usize>,
    pub failures: Vec<FailureDetail>,
    pub rounds: Vec<RoundSummary>,
    pub summary: ScenarioSummary,
}

#[derive(Clone, Debug, Serialize)]
pub struct FailureDetail {
    pub round_index: usize,
    pub reasons: Vec<String>,
    pub exit_code: Option<i32>,
    pub termination_signal: Option<i32>,
    pub timed_out: bool,
    pub raw_line: Option<usize>,
    pub desktop_output: String,
    pub stdout_log: String,
    pub stderr_log: String,
    pub desktop_output_bytes: Option<u64>,
    pub desktop_output_sha256: Option<String>,
    pub stderr_excerpt: Option<String>,
    pub process_rss_bytes_peak: Option<u64>,
    pub process_cpu_percent_peak: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RoundSummary {
    pub round_index: usize,
    pub status: &'static str,
    pub reasons: Vec<String>,
    pub raw_line: Option<usize>,
    pub round_started_unix_ms: Option<u64>,
    pub round_finished_unix_ms: Option<u64>,
    pub first_interactive_ms: Option<f64>,
    pub rss_bytes_peak: Option<u64>,
    pub cpu_percent_peak: Option<f64>,
    pub exit_code: Option<i32>,
    pub termination_signal: Option<i32>,
    pub timed_out: bool,
    pub desktop_output: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ScenarioSummary {
    pub first_interactive_ms: SummaryStats,
    pub first_interactive_missing_count: usize,
    pub startup_phases_ms: BTreeMap<String, SummaryStats>,
    pub startup_phase_missing_counts: BTreeMap<String, usize>,
    pub probe: ProbeSummary,
    pub startup_projection: ProjectionSummary,
    pub tracks: BTreeMap<String, TrackSummary>,
    pub process: ProcessSummary,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProbeSummary {
    pub hit_failed_count: usize,
    pub contains_expected_failed_count: usize,
    pub missing_count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct TrackSummary {
    pub records_with_track: usize,
    pub frame_observed_ms: SummaryStats,
    pub frame_intervals_ms: SummaryStats,
    pub input_latencies_ms: SummaryStats,
    pub clear_recovery_ms: SummaryStats,
    pub duration_ms: SummaryStats,
    pub samples_expected: SummaryStats,
    pub inputs_total: SummaryStats,
    pub inputs_valid: SummaryStats,
    pub inputs_no_change: SummaryStats,
    pub inputs_merged: SummaryStats,
    pub inputs_unresponsive: SummaryStats,
    pub timeout_limit_ms: SummaryStats,
    pub input_timeout_limit_ms: SummaryStats,
    pub input_timeout_count: SummaryStats,
    pub frame_timeout_count: SummaryStats,
    pub effective_frame_count: SummaryStats,
    pub moved_members: SummaryStats,
    pub planned_members: SummaryStats,
    pub final_zoom: SummaryStats,
    pub cache_hits_delta: SummaryStats,
    pub cache_misses_delta: SummaryStats,
    pub cache_bytes_delta: SummaryStats,
    pub cache_bytes_start: SummaryStats,
    pub cache_bytes_end: SummaryStats,
    pub tile_rasters: SummaryStats,
    pub tile_raster_ms: SummaryStats,
    pub tile_raster_ms_total: SummaryStats,
    pub tile_raster_ms_p95: SummaryStats,
    pub dirty_tile_ratio_peak: SummaryStats,
    pub labels: SummaryStats,
    pub initial_projection: ProjectionSummary,
    pub final_projection: ProjectionSummary,
    pub render_timing: BTreeMap<String, SummaryStats>,
    pub render_timing_missing_count: usize,
    pub clear_timed_out_count: usize,
    pub hit_failed_count: usize,
    pub missing_field_counts: BTreeMap<String, usize>,
    pub simplification_counts: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProjectionSummary {
    pub true_nodes: SummaryStats,
    pub true_links: SummaryStats,
    pub visible_nodes: SummaryStats,
    pub visible_aggregates: SummaryStats,
    pub aggregate_members: SummaryStats,
    pub visible_links: SummaryStats,
    pub aggregate_links: SummaryStats,
    pub visible_tiles: SummaryStats,
    pub cache_bytes: SummaryStats,
    pub visible_representations: SummaryStats,
    pub visible_draw_links: SummaryStats,
    pub drag_excluded_nodes: SummaryStats,
    pub labels: SummaryStats,
    pub zoom: SummaryStats,
    pub dpi_scale: SummaryStats,
    pub logical_width: SummaryStats,
    pub logical_height: SummaryStats,
    pub detail_level_counts: BTreeMap<String, usize>,
    pub simplification_counts: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProcessSummary {
    pub rss_bytes_peak: SummaryStats,
    pub cpu_percent_peak: SummaryStats,
    pub cpu_percent_single_core_equivalent_peak: SummaryStats,
    pub matched_sample_count: SummaryStats,
    pub matched_cpu_sample_count: SummaryStats,
    pub missing_sample_rounds: usize,
    pub missing_cpu_rounds: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct TotalsReport {
    pub scenario_count: usize,
    pub expected_rounds: usize,
    pub raw_record_count: usize,
    pub completed_rounds: usize,
    pub failed_rounds: usize,
    pub failure_rate: Option<f64>,
    pub all_rounds_succeeded: bool,
}

pub(crate) fn build_scenario_report(
    set: &str,
    mode: &str,
    requested_tracks: &[String],
    raw_file: String,
    process_samples_file: String,
    failures_file: String,
    outcomes: &[RoundOutcome],
) -> ScenarioReport {
    let expected_rounds = outcomes.len();
    let raw_record_count = outcomes
        .iter()
        .filter(|outcome| outcome.record.is_some())
        .count();
    let completed_rounds = outcomes
        .iter()
        .filter(|outcome| outcome.succeeded())
        .count();
    let failed_rounds = expected_rounds - completed_rounds;
    let failures = outcomes
        .iter()
        .filter(|outcome| !outcome.succeeded())
        .map(|outcome| FailureDetail {
            round_index: outcome.round_index,
            reasons: outcome.reasons.clone(),
            exit_code: outcome.exit_code,
            termination_signal: outcome.termination_signal,
            timed_out: outcome.timed_out,
            raw_line: outcome.raw_line,
            desktop_output: outcome.desktop_output.clone(),
            stdout_log: outcome.stdout_log.clone(),
            stderr_log: outcome.stderr_log.clone(),
            desktop_output_bytes: outcome.desktop_output_bytes,
            desktop_output_sha256: outcome.desktop_output_sha256.clone(),
            stderr_excerpt: outcome.stderr_excerpt.clone(),
            process_rss_bytes_peak: outcome.process_summary.rss_bytes_peak,
            process_cpu_percent_peak: outcome.process_summary.cpu_percent_peak,
        })
        .collect::<Vec<_>>();
    let mut failure_code_counts = BTreeMap::new();
    for outcome in outcomes.iter().filter(|outcome| !outcome.succeeded()) {
        for reason in &outcome.reasons {
            let code = reason
                .split_once(':')
                .map_or(reason.as_str(), |(code, _)| code);
            *failure_code_counts.entry(code.to_owned()).or_insert(0) += 1;
        }
    }
    let rounds = outcomes
        .iter()
        .map(|outcome| {
            let record = outcome.record.as_ref();
            RoundSummary {
                round_index: outcome.round_index,
                status: if outcome.succeeded() { "ok" } else { "failed" },
                reasons: outcome.reasons.clone(),
                raw_line: outcome.raw_line,
                round_started_unix_ms: record.map(|record| record.round_started_unix_ms),
                round_finished_unix_ms: record.map(|record| record.round_finished_unix_ms),
                first_interactive_ms: record.and_then(|record| record.startup.first_interactive_ms),
                rss_bytes_peak: outcome.process_summary.rss_bytes_peak,
                cpu_percent_peak: outcome.process_summary.cpu_percent_peak,
                exit_code: outcome.exit_code,
                termination_signal: outcome.termination_signal,
                timed_out: outcome.timed_out,
                desktop_output: outcome.desktop_output.clone(),
            }
        })
        .collect();
    ScenarioReport {
        set: set.to_owned(),
        mode: mode.to_owned(),
        expected_rounds,
        raw_record_count,
        completed_rounds,
        failed_rounds,
        all_rounds_succeeded: failed_rounds == 0,
        raw_file,
        process_samples_file,
        failures_file,
        failure_code_counts,
        failures,
        rounds,
        summary: build_scenario_summary(outcomes, requested_tracks),
    }
}

pub(crate) fn build_report(
    environment: EnvironmentReport,
    protocol: ProtocolReport,
    scenarios: Vec<ScenarioReport>,
    generated_at_unix_ms: u64,
) -> Report {
    let expected_rounds = scenarios
        .iter()
        .map(|scenario| scenario.expected_rounds)
        .sum();
    let raw_record_count = scenarios
        .iter()
        .map(|scenario| scenario.raw_record_count)
        .sum();
    let completed_rounds = scenarios
        .iter()
        .map(|scenario| scenario.completed_rounds)
        .sum();
    let failed_rounds = scenarios
        .iter()
        .map(|scenario| scenario.failed_rounds)
        .sum();
    let failure_rate = if expected_rounds == 0 {
        None
    } else {
        Some(failed_rounds as f64 / expected_rounds as f64)
    };
    Report {
        schema_version: REPORT_SCHEMA_VERSION,
        generated_at_unix_ms,
        generated_at_utc: format_utc(generated_at_unix_ms),
        environment,
        protocol,
        totals: TotalsReport {
            scenario_count: scenarios.len(),
            expected_rounds,
            raw_record_count,
            completed_rounds,
            failed_rounds,
            failure_rate,
            all_rounds_succeeded: failed_rounds == 0,
        },
        scenarios,
        failure_policy: FAILURE_POLICY,
        aggregation_policy: AGGREGATION_POLICY,
        presentation_proxy_note: PRESENTATION_PROXY_NOTE,
    }
}

pub(crate) fn write_reports(out_dir: &Path, report: &Report) -> io::Result<()> {
    fs::create_dir_all(out_dir)?;
    let mut json = serde_json::to_vec_pretty(report).map_err(io::Error::other)?;
    json.push(b'\n');
    fs::write(out_dir.join("report.json"), json)?;
    fs::write(out_dir.join("report.md"), render_markdown(report))?;
    Ok(())
}

fn build_scenario_summary(
    outcomes: &[RoundOutcome],
    requested_tracks: &[String],
) -> ScenarioSummary {
    let records = outcomes
        .iter()
        .filter_map(|outcome| outcome.record.as_ref())
        .collect::<Vec<_>>();

    let mut first_interactive = Vec::new();
    let mut first_interactive_missing = 0_usize;
    let mut phase_values = STARTUP_PHASES
        .iter()
        .map(|phase| ((*phase).to_owned(), Vec::<f64>::new()))
        .collect::<BTreeMap<_, _>>();
    let mut phase_missing = STARTUP_PHASES
        .iter()
        .map(|phase| ((*phase).to_owned(), 0_usize))
        .collect::<BTreeMap<_, _>>();
    let mut probe = ProbeSummary {
        hit_failed_count: 0,
        contains_expected_failed_count: 0,
        missing_count: 0,
    };

    for record in &records {
        match record.startup.first_interactive_ms {
            Some(value) => first_interactive.push(value),
            None => first_interactive_missing += 1,
        }
        for (phase, value) in &record.startup.phases_ms {
            phase_values.entry(phase.clone()).or_default();
            phase_missing.entry(phase.clone()).or_insert(0);
            match value {
                Some(number) => phase_values
                    .get_mut(phase)
                    .expect("phase accumulator was inserted")
                    .push(*number),
                None => {
                    *phase_missing
                        .get_mut(phase)
                        .expect("phase missing counter was inserted") += 1;
                }
            }
        }
        if record.startup.probe_hit_ok == Some(false) {
            probe.hit_failed_count += 1;
        }
        if record.startup.contains_expected == Some(false) {
            probe.contains_expected_failed_count += 1;
        }
        if record.startup.probe_hit_ok.is_none() || record.startup.contains_expected.is_none() {
            probe.missing_count += 1;
        }
    }

    let startup_phases_ms = phase_values
        .into_iter()
        .map(|(phase, values)| (phase, summarize(&values)))
        .collect();
    let startup_projections = records
        .iter()
        .filter_map(|record| record.startup.projection.as_ref())
        .collect::<Vec<_>>();
    let startup_projection = summarize_projections(&startup_projections);

    let mut tracks = BTreeMap::new();
    for name in requested_tracks {
        tracks.insert(name.clone(), summarize_track(&records, name));
    }

    ScenarioSummary {
        first_interactive_ms: summarize(&first_interactive),
        first_interactive_missing_count: first_interactive_missing,
        startup_phases_ms,
        startup_phase_missing_counts: phase_missing,
        probe,
        startup_projection,
        tracks,
        process: summarize_process(outcomes),
    }
}

fn summarize_track(records: &[&ValidatedRecord], name: &str) -> TrackSummary {
    let metrics = records
        .iter()
        .filter_map(|record| record.tracks.get(name))
        .collect::<Vec<_>>();

    let (frame_observed_ms, _) = array_stats(&metrics, |track| track.frame_observed_ms.as_deref());
    let (frame_intervals_ms, _) =
        array_stats(&metrics, |track| track.frame_intervals_ms.as_deref());
    let (input_latencies_ms, _) =
        array_stats(&metrics, |track| track.input_latencies_ms.as_deref());
    let (tile_raster_ms, _) = array_stats(&metrics, |track| track.tile_raster_ms.as_deref());
    let initial_projections = metrics
        .iter()
        .filter_map(|track| track.initial_projection.as_ref())
        .collect::<Vec<_>>();
    let final_projections = metrics
        .iter()
        .filter_map(|track| track.final_projection.as_ref())
        .collect::<Vec<_>>();
    let initial_projection = summarize_projections(&initial_projections);
    let final_projection = summarize_projections(&final_projections);

    let mut missing_field_counts = BTreeMap::new();
    let mut simplification_counts = BTreeMap::new();
    let mut render_timing_values = BTreeMap::<String, Vec<f64>>::new();
    let mut render_timing_missing_count = 0_usize;
    let mut label_values = Vec::new();
    let mut clear_timed_out_count = 0;
    let mut hit_failed_count = 0;
    for track in &metrics {
        for field in &track.missing_fields {
            *missing_field_counts.entry(field.clone()).or_insert(0) += 1;
        }
        if let Some(simplification) = &track.simplification {
            *simplification_counts
                .entry(simplification.clone())
                .or_insert(0) += 1;
        }
        if track.clear_timed_out == Some(true) {
            clear_timed_out_count += 1;
        }
        if track.hit_ok == Some(false) {
            hit_failed_count += 1;
        }
        if track.render_timing.is_empty() {
            render_timing_missing_count += 1;
        } else {
            for (field, value) in &track.render_timing {
                render_timing_values
                    .entry(field.clone())
                    .or_default()
                    .push(*value);
            }
        }
        if let Some(labels) = track.label_count.or_else(|| {
            track
                .final_projection
                .as_ref()
                .and_then(|projection| projection.label_count)
                .or_else(|| {
                    track
                        .initial_projection
                        .as_ref()
                        .and_then(|projection| projection.label_count)
                })
        }) {
            label_values.push(labels);
        }
    }
    let render_timing = render_timing_values
        .into_iter()
        .map(|(field, values)| (field, summarize(&values)))
        .collect();

    TrackSummary {
        records_with_track: metrics.len(),
        frame_observed_ms,
        frame_intervals_ms,
        input_latencies_ms,
        clear_recovery_ms: scalar_stats(&metrics, |track| track.clear_recovery_ms).0,
        duration_ms: scalar_stats(&metrics, |track| track.duration_ms).0,
        samples_expected: scalar_stats(&metrics, |track| track.samples_expected).0,
        inputs_total: scalar_stats(&metrics, |track| track.inputs_total).0,
        inputs_valid: scalar_stats(&metrics, |track| track.inputs_valid).0,
        inputs_no_change: scalar_stats(&metrics, |track| track.inputs_no_change).0,
        inputs_merged: scalar_stats(&metrics, |track| track.inputs_merged).0,
        inputs_unresponsive: scalar_stats(&metrics, |track| track.inputs_unresponsive).0,
        timeout_limit_ms: scalar_stats(&metrics, |track| track.timeout_limit_ms).0,
        input_timeout_limit_ms: scalar_stats(&metrics, |track| track.input_timeout_limit_ms).0,
        input_timeout_count: scalar_stats(&metrics, |track| track.input_timeout_count).0,
        frame_timeout_count: scalar_stats(&metrics, |track| track.frame_timeout_count).0,
        effective_frame_count: scalar_stats(&metrics, |track| track.effective_frame_count).0,
        moved_members: scalar_stats(&metrics, |track| track.moved_members).0,
        planned_members: scalar_stats(&metrics, |track| track.planned_members).0,
        final_zoom: scalar_stats(&metrics, |track| track.final_zoom).0,
        cache_hits_delta: scalar_stats(&metrics, |track| track.cache_hits_delta).0,
        cache_misses_delta: scalar_stats(&metrics, |track| track.cache_misses_delta).0,
        cache_bytes_delta: scalar_stats(&metrics, |track| track.cache_bytes_delta).0,
        cache_bytes_start: scalar_stats(&metrics, |track| track.cache_bytes_start).0,
        cache_bytes_end: scalar_stats(&metrics, |track| track.cache_bytes_end).0,
        tile_rasters: scalar_stats(&metrics, |track| track.tile_rasters).0,
        tile_raster_ms,
        tile_raster_ms_total: scalar_stats(&metrics, |track| track.tile_raster_ms_total).0,
        tile_raster_ms_p95: scalar_stats(&metrics, |track| track.tile_raster_ms_p95).0,
        dirty_tile_ratio_peak: scalar_stats(&metrics, |track| track.dirty_tile_ratio_peak).0,
        labels: summarize(&label_values),
        initial_projection,
        final_projection,
        render_timing,
        render_timing_missing_count,
        clear_timed_out_count,
        hit_failed_count,
        missing_field_counts,
        simplification_counts,
    }
}

fn summarize_projections(projections: &[&ProjectionMetrics]) -> ProjectionSummary {
    let mut detail_level_counts = BTreeMap::new();
    let mut simplification_counts = BTreeMap::new();
    for projection in projections {
        if let Some(detail_level) = &projection.detail_level {
            *detail_level_counts.entry(detail_level.clone()).or_insert(0) += 1;
        }
        if let Some(simplification) = &projection.simplification {
            *simplification_counts
                .entry(simplification.clone())
                .or_insert(0) += 1;
        }
    }
    ProjectionSummary {
        true_nodes: projection_stats(projections, |projection| projection.true_nodes),
        true_links: projection_stats(projections, |projection| projection.true_links),
        visible_nodes: projection_stats(projections, |projection| projection.visible_nodes),
        visible_aggregates: projection_stats(projections, |projection| {
            projection.visible_aggregates
        }),
        aggregate_members: projection_stats(projections, |projection| projection.aggregate_members),
        visible_links: projection_stats(projections, |projection| projection.visible_links),
        aggregate_links: projection_stats(projections, |projection| projection.aggregate_links),
        visible_tiles: projection_stats(projections, |projection| projection.visible_tiles),
        cache_bytes: projection_stats(projections, |projection| projection.cache_bytes),
        visible_representations: projection_stats(projections, |projection| {
            projection.visible_representations
        }),
        visible_draw_links: projection_stats(projections, |projection| {
            projection.visible_draw_links
        }),
        drag_excluded_nodes: projection_stats(projections, |projection| {
            projection.drag_excluded_nodes
        }),
        labels: projection_stats(projections, |projection| projection.label_count),
        zoom: projection_stats(projections, |projection| projection.zoom),
        dpi_scale: projection_stats(projections, |projection| projection.dpi_scale),
        logical_width: projection_stats(projections, |projection| projection.logical_width),
        logical_height: projection_stats(projections, |projection| projection.logical_height),
        detail_level_counts,
        simplification_counts,
    }
}

fn projection_stats<F>(projections: &[&ProjectionMetrics], getter: F) -> SummaryStats
where
    F: Fn(&ProjectionMetrics) -> Option<f64>,
{
    let values = projections
        .iter()
        .filter_map(|projection| getter(projection))
        .collect::<Vec<_>>();
    summarize(&values)
}

fn summarize_process(outcomes: &[RoundOutcome]) -> ProcessSummary {
    let mut rss = Vec::new();
    let mut cpu = Vec::new();
    let mut cpu_single = Vec::new();
    let mut sample_counts = Vec::new();
    let mut cpu_sample_counts = Vec::new();
    let mut missing_sample_rounds = 0;
    let mut missing_cpu_rounds = 0;
    for outcome in outcomes {
        if let Some(value) = outcome.process_summary.rss_bytes_peak {
            rss.push(value as f64);
        }
        if let Some(value) = outcome.process_summary.cpu_percent_peak {
            cpu.push(value);
        }
        if let Some(value) = outcome
            .process_summary
            .cpu_percent_single_core_equivalent_peak
        {
            cpu_single.push(value);
        }
        if outcome.record.is_some() {
            sample_counts.push(outcome.process_summary.sample_count as f64);
            cpu_sample_counts.push(outcome.cpu_sample_count as f64);
            if outcome.process_summary.sample_count == 0 {
                missing_sample_rounds += 1;
            }
            if outcome.cpu_sample_count == 0 {
                missing_cpu_rounds += 1;
            }
        }
    }
    ProcessSummary {
        rss_bytes_peak: summarize(&rss),
        cpu_percent_peak: summarize(&cpu),
        cpu_percent_single_core_equivalent_peak: summarize(&cpu_single),
        matched_sample_count: summarize(&sample_counts),
        matched_cpu_sample_count: summarize(&cpu_sample_counts),
        missing_sample_rounds,
        missing_cpu_rounds,
    }
}

fn scalar_stats<F>(metrics: &[&crate::records::TrackMetrics], getter: F) -> (SummaryStats, usize)
where
    F: Fn(&crate::records::TrackMetrics) -> Option<f64>,
{
    let mut values = Vec::new();
    let mut missing = 0;
    for track in metrics {
        match getter(track) {
            Some(value) => values.push(value),
            None => missing += 1,
        }
    }
    (summarize(&values), missing)
}

fn array_stats<F>(metrics: &[&crate::records::TrackMetrics], getter: F) -> (SummaryStats, usize)
where
    F: Fn(&crate::records::TrackMetrics) -> Option<&[f64]>,
{
    let mut values = Vec::new();
    let mut missing = 0;
    for track in metrics {
        match getter(track) {
            Some(items) => values.extend_from_slice(items),
            None => missing += 1,
        }
    }
    (summarize(&values), missing)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RenderTimingKind {
    Count,
    StageTotalMs,
    PerCallMs,
    Milliseconds,
    Unknown,
}

impl RenderTimingKind {
    fn description(self) -> &'static str {
        match self {
            Self::Count => "调用次数（次）",
            Self::StageTotalMs => "阶段总耗时（ms）",
            Self::PerCallMs => "每次耗时（ms）",
            Self::Milliseconds => "耗时（ms）",
            Self::Unknown => "单位未识别（保留原值）",
        }
    }

    fn unit(self) -> Option<&'static str> {
        match self {
            Self::Count => Some("次"),
            Self::StageTotalMs | Self::PerCallMs | Self::Milliseconds => Some("ms"),
            Self::Unknown => None,
        }
    }
}

fn render_markdown(report: &Report) -> String {
    let mut output = String::new();
    output.push_str("# EasyTopo M0 基准报告\n\n");
    output.push_str(&format!(
        "生成时间：`{}`（Unix ms: `{}`）\n\n",
        report.generated_at_utc, report.generated_at_unix_ms
    ));
    output.push_str(&format!(
        "> **口径：** {}\n\n",
        report.presentation_proxy_note
    ));

    output.push_str("## 关键结果\n\n");
    output.push_str(&format!(
        "- 本次协议：`runs={}`，{}；共 {} 个场景、应跑 {} 轮，完成 {} 轮、失败 {} 轮。场景轮次号从 `round 0` 开始。\n",
        report.protocol.runs,
        format_protocol_status(report),
        report.totals.scenario_count,
        report.totals.expected_rounds,
        report.totals.completed_rounds,
        report.totals.failed_rounds
    ));
    if report.protocol.runs == 1 {
        output.push_str(
            "- 本次为单轮试跑，结果只描述当前提交侧代理样本，不能替代多轮稳定性或平台扫描结论。\n",
        );
    } else {
        output
            .push_str("- 以下结果仍只描述当前提交侧代理样本，不代表平台扫描输出或平台呈现达标。\n");
    }
    output.push_str(
        "- 下表按场景显示实际结果。帧间隔逐轨列出 p95；输入延迟和清晰恢复的“最慢项”分别取各轨自身 p95 的最大值，不混合样本重算。\n",
    );
    output.push_str(
        "- `n` 是实际参与汇总的样本数；“缺测”表示没有可用汇总值（JSON 中为 `null`），不按 0 处理，失败轮次也不会因已有指标而改记为完成。\n\n",
    );
    output.push_str(
        "- 进程 RSS 按轮窗内采样峰值汇总；CPU 峰值只取前后成功样本均完整落在同一暖轮闭区间内的差分，冷启沿用整进程生命周期。无基线样本仍计 RSS，缺测由 `sample_count` / `cpu_sample_count` / `missing_cpu_rounds` 留证，不填零，也不额外判失败。\n\n",
    );
    output.push_str(
        "| 场景（规模 / 模式） | 完成 / 应跑 | 失败轮数 | 启动 p95（ms） | 帧间隔 p95（各轨，ms） | 输入 p95 最慢（ms） | 清晰恢复 p95 最慢（ms） | 峰值 RSS max（MiB） | 摘要缺测 |\n",
    );
    output.push_str("|---|---:|---:|---:|---|---|---|---:|---|\n");
    for scenario in &report.scenarios {
        let input_slowest = fmt_slowest_track_p95(
            scenario
                .summary
                .tracks
                .iter()
                .map(|(name, track)| (name.as_str(), &track.input_latencies_ms)),
        );
        let clear_slowest = fmt_slowest_track_p95(
            scenario
                .summary
                .tracks
                .iter()
                .map(|(name, track)| (name.as_str(), &track.clear_recovery_ms)),
        );
        output.push_str(&format!(
            "| {} / {} | {}/{} | {} | {} | {} | {} | {} | {} | {} 项 |\n",
            escape_markdown(&scenario.set),
            escape_markdown(&scenario.mode),
            scenario.completed_rounds,
            scenario.expected_rounds,
            fmt_failed_rounds(scenario.failed_rounds),
            fmt_round_metric(
                scenario.summary.first_interactive_ms.p95,
                scenario.summary.first_interactive_ms.count,
                scenario.expected_rounds,
                2,
                "ms"
            ),
            fmt_p95_by_track(
                scenario
                    .summary
                    .tracks
                    .iter()
                    .map(|(name, track)| (name.as_str(), &track.frame_intervals_ms)),
            ),
            input_slowest,
            clear_slowest,
            fmt_round_metric(
                scenario.summary.process.rss_bytes_peak.max,
                scenario.summary.process.rss_bytes_peak.count,
                scenario.expected_rounds,
                2,
                "MiB"
            ),
            scenario_summary_missing_count(scenario)
        ));
    }
    output.push_str(&format!(
        "\n> 失败策略（原文）：{}\n\n> 聚合口径（原文）：{}\n\n",
        report.failure_policy, report.aggregation_policy
    ));

    output.push_str("## 环境\n\n");
    output.push_str(&format!(
        "- CPU：{}，{} 逻辑核，总内存 {} MiB\n",
        report.environment.cpu_model,
        report.environment.logical_cpus,
        format_bytes_mib(report.environment.total_memory_bytes)
    ));
    output.push_str(&format!(
        "- 系统：{}，架构 {}\n",
        report.environment.os, report.environment.arch
    ));
    output.push_str(&format!(
        "- 系统负载 1m：{}，热状态：{}\n",
        fmt_value(report.environment.system_load_1m, 3),
        report
            .environment
            .thermal_state
            .as_deref()
            .map_or_else(|| "unknown".to_owned(), escape_markdown)
    ));
    output.push_str(&format!(
        "- 供电：开始 {}，结束 {}；文件系统缓存：{}。\n",
        escape_markdown(&report.environment.power_source_at_start),
        escape_markdown(&report.environment.power_source_at_end),
        escape_markdown(report.environment.filesystem_cache_policy)
    ));
    let font_present = report
        .environment
        .font_candidates
        .iter()
        .filter(|candidate| candidate.exists)
        .count();
    let font_missing = report.environment.font_candidates.len() - font_present;
    let font_summary = if report.environment.font_candidates.is_empty() {
        "unknown".to_owned()
    } else {
        format!(
            "共 {} 项（存在 {} 项，缺失 {} 项），完整路径见折叠明细",
            report.environment.font_candidates.len(),
            font_present,
            font_missing
        )
    };
    output.push_str(&format!("- 字体候选：{font_summary}\n"));
    output.push_str(&format!(
        "- Desktop 二进制：`{}`，{} bytes，SHA-256 `{}`\n",
        report.environment.desktop_bin,
        report.environment.desktop_bin_size_bytes,
        report.environment.desktop_bin_sha256
    ));
    output.push_str(&format!(
        "- Fixture manifest：`{}`，SHA-256 `{}`，generator `{}`，seed `{}`，standard `{}`\n",
        report.environment.fixture_manifest_path,
        report.environment.fixture_manifest_sha256,
        report.environment.fixture_manifest_generator_version,
        report.environment.fixture_manifest_seed,
        report.environment.fixture_manifest_standard
    ));
    for (set, fixture) in &report.environment.fixtures {
        output.push_str(&format!(
            "- Fixture {set}：`{}`，{} bytes，SHA-256 `{}`\n",
            fixture.path, fixture.byte_len, fixture.sha256
        ));
    }
    output.push_str(&format!(
        "- Rust：`{}`，Cargo：`{}`，Cargo.lock SHA-256：`{}`\n",
        report.environment.rust_version,
        report.environment.cargo_version,
        report
            .environment
            .cargo_lock_sha256
            .as_deref()
            .unwrap_or("unknown")
    ));
    if !report.environment.font_candidates.is_empty() {
        output.push_str(&format!(
            "\n<details>\n<summary>字体候选完整清单（{} 项）</summary>\n\n",
            report.environment.font_candidates.len()
        ));
        output.push_str("| 状态 | 路径 |\n|---|---|\n");
        for candidate in &report.environment.font_candidates {
            output.push_str(&format!(
                "| {} | `{}` |\n",
                if candidate.exists { "存在" } else { "缺失" },
                escape_markdown(&candidate.path)
            ));
        }
        output.push_str("\n</details>\n");
    }
    output.push('\n');

    output.push_str("## 协议\n\n");
    output.push_str(&format!(
        "- sets：{}，modes：{}，runs：{}，tracks：{}，seconds：{}\n",
        report.protocol.sets.join(","),
        report.protocol.modes.join(","),
        report.protocol.runs,
        report.protocol.tracks.join(","),
        report.protocol.seconds
    ));
    output.push_str(&format!(
        "- standard_protocol：`{}`，round timeout：{} ms（{}），采样间隔：{} ms\n",
        report.protocol.standard_protocol,
        report.protocol.round_timeout_ms,
        report.protocol.round_timeout_source,
        report.protocol.sampling_interval_ms
    ));
    if !report.protocol.standard_protocol_reasons.is_empty() {
        output.push_str(&format!(
            "- 非标准原因：{}\n",
            report
                .protocol
                .standard_protocol_reasons
                .iter()
                .map(|reason| escape_markdown(reason))
                .collect::<Vec<_>>()
                .join("；")
        ));
    }
    output.push_str(&format!(
        "- CPU 口径：{}；进程累计 CPU 时间按每 {} ms 刷新重算\n",
        report.protocol.cpu_percent_basis, report.protocol.cpu_refresh_interval_ms
    ));
    if let Some(capture) = &report.protocol.bench_capture_dir {
        output.push_str(&format!("- bench capture dir：`{capture}`\n"));
    }
    output.push_str(&format!(
        "- presentation_proxy：`{}`\n\n",
        report.protocol.presentation_proxy
    ));

    output.push_str("## 场景总览\n\n");
    output.push_str("| Set | Mode | Expected | Raw | Completed | Failed | First interactive ms p50/p95/max | Peak RSS MiB (max) | Peak CPU % all cores p50/p95/max (n; 缺测轮) | All OK |\n");
    output.push_str("|---|---|---:|---:|---:|---:|---|---:|---:|---|\n");
    for scenario in &report.scenarios {
        output.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            scenario.set,
            scenario.mode,
            scenario.expected_rounds,
            scenario.raw_record_count,
            scenario.completed_rounds,
            scenario.failed_rounds,
            fmt_triplet(&scenario.summary.first_interactive_ms, 2),
            fmt_rss_mib(&scenario.summary.process.rss_bytes_peak),
            fmt_triplet_with_coverage(
                &scenario.summary.process.cpu_percent_peak,
                scenario.expected_rounds,
                2
            ),
            scenario.all_rounds_succeeded
        ));
    }

    output.push_str("\n## 轨迹延迟\n\n");
    output.push_str("| Set | Mode | Track | Records | Frame observed ms p50/p95/max | Frame intervals ms p50/p95/max | Input latency ms p50/p95/max | Clear recovery ms p50/p95/max | Effective frames p50/p95/max |\n");
    output.push_str("|---|---|---|---:|---|---|---|---|---|\n");
    for scenario in &report.scenarios {
        for (track_name, track) in &scenario.summary.tracks {
            output.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
                scenario.set,
                scenario.mode,
                track_name,
                track.records_with_track,
                fmt_triplet(&track.frame_observed_ms, 2),
                fmt_triplet(&track.frame_intervals_ms, 2),
                fmt_triplet(&track.input_latencies_ms, 2),
                fmt_triplet(&track.clear_recovery_ms, 2),
                fmt_triplet(&track.effective_frame_count, 2)
            ));
        }
    }

    output.push_str("\n## 输入、缓存与简化\n\n");
    output.push_str("| Set | Mode | Track | Valid inputs p50/p95/max | Merged p50/p95/max | No change p50/p95/max | Unresponsive p50/p95/max | Cache hits p50/p95/max | Cache misses p50/p95/max | Cache bytes end p50/p95/max | Tile rasters p50/p95/max | Tile raster ms p50/p95/max | Dirty ratio peak p50/p95/max | Labels p50/p95/max | Simplification |\n");
    output.push_str("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n");
    for scenario in &report.scenarios {
        for (track_name, track) in &scenario.summary.tracks {
            output.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
                scenario.set,
                scenario.mode,
                track_name,
                fmt_triplet(&track.inputs_valid, 0),
                fmt_triplet(&track.inputs_merged, 0),
                fmt_triplet(&track.inputs_no_change, 0),
                fmt_triplet(&track.inputs_unresponsive, 0),
                fmt_triplet(&track.cache_hits_delta, 0),
                fmt_triplet(&track.cache_misses_delta, 0),
                fmt_triplet(&track.cache_bytes_end, 0),
                fmt_triplet(&track.tile_rasters, 0),
                fmt_triplet(&track.tile_raster_ms, 2),
                fmt_triplet(&track.dirty_tile_ratio_peak, 3),
                fmt_triplet(&track.labels, 0),
                fmt_counts(&track.simplification_counts)
            ));
        }
    }

    output.push_str("\n## 启动阶段\n\n");
    output.push_str("| Set | Mode | Phase | 样本数 n | p50（ms） | p95（ms） | max（ms） |\n");
    output.push_str("|---|---|---|---:|---:|---:|---:|\n");
    for scenario in &report.scenarios {
        let first = &scenario.summary.first_interactive_ms;
        output.push_str(&format!(
            "| {} | {} | open_command_to_first_interactive_ms | {} | {} | {} | {} |\n",
            scenario.set,
            scenario.mode,
            first.count,
            fmt_value(first.p50, 2),
            fmt_value(first.p95, 2),
            fmt_value(first.max, 2)
        ));
        for (phase, stats) in &scenario.summary.startup_phases_ms {
            output.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} |\n",
                scenario.set,
                scenario.mode,
                phase,
                stats.count,
                fmt_value(stats.p50, 2),
                fmt_value(stats.p95, 2),
                fmt_value(stats.max, 2)
            ));
        }
    }

    output.push_str("\n## 投影观测\n\n");
    output.push_str("| Set | Mode | Scope | Visible nodes p50/p95/max | Aggregates p50/p95/max | Aggregate members p50/p95/max | Visible links p50/p95/max | Labels p50/p95/max | Detail levels | Simplification |\n");
    output.push_str("|---|---|---|---|---|---|---|---|---|---|\n");
    for scenario in &report.scenarios {
        let startup = &scenario.summary.startup_projection;
        output.push_str(&format!(
            "| {} | {} | startup | {} | {} | {} | {} | {} | {} | {} |\n",
            scenario.set,
            scenario.mode,
            fmt_triplet(&startup.visible_nodes, 0),
            fmt_triplet(&startup.visible_aggregates, 0),
            fmt_triplet(&startup.aggregate_members, 0),
            fmt_triplet(&startup.visible_links, 0),
            fmt_triplet(&startup.labels, 0),
            fmt_counts(&startup.detail_level_counts),
            fmt_counts(&startup.simplification_counts)
        ));
        for (track_name, track) in &scenario.summary.tracks {
            for (phase, projection) in [
                ("initial", &track.initial_projection),
                ("final", &track.final_projection),
            ] {
                output.push_str(&format!(
                    "| {} | {} | {}/{} | {} | {} | {} | {} | {} | {} | {} |\n",
                    scenario.set,
                    scenario.mode,
                    track_name,
                    phase,
                    fmt_triplet(&projection.visible_nodes, 0),
                    fmt_triplet(&projection.visible_aggregates, 0),
                    fmt_triplet(&projection.aggregate_members, 0),
                    fmt_triplet(&projection.visible_links, 0),
                    fmt_triplet(&projection.labels, 0),
                    fmt_counts(&projection.detail_level_counts),
                    fmt_counts(&projection.simplification_counts)
                ));
            }
        }
    }

    output.push_str("\n## 渲染计时\n\n");
    output.push_str(
        "- 单位规则：`*_count` 为调用次数（次）；`*_ms_total` 为阶段总耗时（ms）；`*_ms_per_call` 为每次耗时（ms）；`*_ms` 为耗时（ms）。\n",
    );
    output.push_str(
        "- `p50/p95/max` 汇总有效原始轨迹值；“有效样本 / 轨迹记录”表示该字段实际有值的记录数与应有轨迹记录数。逐轮原始证据和完整 JSON 字段见同目录 `report.json`。\n",
    );
    let mut render_timing_row_count = 0_usize;
    let mut render_timing_missing = Vec::new();
    for scenario in &report.scenarios {
        for (track_name, track) in &scenario.summary.tracks {
            render_timing_row_count += track.render_timing.len();
            if track.render_timing_missing_count > 0 {
                render_timing_missing.push(format!(
                    "{} {} / {}（{}/{}）",
                    escape_markdown(&scenario.set),
                    escape_markdown(&scenario.mode),
                    escape_markdown(track_name),
                    track.render_timing_missing_count,
                    track.records_with_track
                ));
            }
        }
    }
    if !render_timing_missing.is_empty() {
        output.push_str(&format!(
            "- 整段 `render_timing` 为空或缺失的轨迹记录：{}。\n",
            render_timing_missing.join("；")
        ));
    }
    if render_timing_row_count == 0 {
        output.push_str(
            "desktop 未提供 `render_timing`；JSON 中对应轨迹的 `render_timing` 是空对象 `{}`，缺失记录数量由 `render_timing_missing_count` 记录。\n",
        );
    } else {
        output.push_str(&format!(
            "\n<details>\n<summary>展开渲染计时明细（{} 条）</summary>\n\n",
            render_timing_row_count
        ));
        output.push_str(
            "| Set | Mode | Track | 字段 | 指标 | p50 | p95 | max | 有效样本 / 轨迹记录 |\n",
        );
        output.push_str("|---|---|---|---|---|---:|---:|---:|---:|\n");
        for scenario in &report.scenarios {
            for (track_name, track) in &scenario.summary.tracks {
                for (field, stats) in &track.render_timing {
                    let kind = render_timing_kind(field);
                    output.push_str(&format!(
                        "| {} | {} | {} | `{}` | {} | {} | {} | {} | {}/{} |\n",
                        escape_markdown(&scenario.set),
                        escape_markdown(&scenario.mode),
                        escape_markdown(track_name),
                        escape_markdown(field),
                        kind.description(),
                        fmt_render_timing_value(stats.p50, kind),
                        fmt_render_timing_value(stats.p95, kind),
                        fmt_render_timing_value(stats.max, kind),
                        stats.count,
                        track.records_with_track
                    ));
                }
            }
        }
        output.push_str("\n</details>\n");
    }

    output.push_str("\n## 失败轮次\n\n");
    let mut any_failures = false;
    for scenario in &report.scenarios {
        for failure in &scenario.failures {
            any_failures = true;
            output.push_str(&format!(
                "- {} {} round {}：{}，exit_code={}，timed_out={}，raw_line={}，desktop_output=`{}`，stderr=`{}`\n",
                scenario.set,
                scenario.mode,
                failure.round_index,
                failure.reasons.join(", "),
                fmt_option_i32(failure.exit_code),
                failure.timed_out,
                failure
                    .raw_line
                    .map_or_else(|| "null".to_owned(), |line| line.to_string()),
                failure.desktop_output,
                failure.stderr_log
            ));
        }
    }
    if !any_failures {
        output.push_str("无失败轮次。\n");
    }

    output.push_str("\n## 总计\n\n");
    output.push_str(&format!(
        "- scenarios：{}，expected rounds：{}，raw records：{}，completed：{}，failed：{}，failure_rate：{}\n",
        report.totals.scenario_count,
        report.totals.expected_rounds,
        report.totals.raw_record_count,
        report.totals.completed_rounds,
        report.totals.failed_rounds,
        fmt_value(report.totals.failure_rate, 4)
    ));
    output.push_str("- 缺失或失败字段在 JSON 中为 `null`，不填零，不重跑补齐。\n");
    output
}

fn format_protocol_status(report: &Report) -> String {
    if report.protocol.standard_protocol {
        return "`standard_protocol=true`".to_owned();
    }
    if report.protocol.standard_protocol_reasons.is_empty() {
        return "`standard_protocol=false`".to_owned();
    }
    format!(
        "`standard_protocol=false`（{}）",
        report
            .protocol
            .standard_protocol_reasons
            .iter()
            .map(|reason| escape_markdown(reason))
            .collect::<Vec<_>>()
            .join("；")
    )
}

fn fmt_failed_rounds(failed: usize) -> String {
    if failed == 0 {
        "0".to_owned()
    } else {
        format!("{failed}（见详情）")
    }
}

fn fmt_round_metric(
    value: Option<f64>,
    count: usize,
    expected: usize,
    decimals: usize,
    unit: &str,
) -> String {
    let missing = expected.saturating_sub(count);
    match value {
        Some(number) if missing > 0 => format!(
            "{} {unit}（n={count}；缺 {missing} 轮）",
            fmt_value(Some(number), decimals)
        ),
        Some(number) => format!("{} {unit}（n={count}）", fmt_value(Some(number), decimals)),
        None if missing > 0 => format!("缺测（n={count}；缺 {missing} 轮）"),
        None => format!("缺测（n={count}）"),
    }
}

fn fmt_p95_by_track<'a, I>(tracks: I) -> String
where
    I: IntoIterator<Item = (&'a str, &'a SummaryStats)>,
{
    let rendered = tracks
        .into_iter()
        .map(|(name, stats)| fmt_track_p95(name, stats))
        .collect::<Vec<_>>();
    if rendered.is_empty() {
        "缺测（无轨迹）".to_owned()
    } else {
        rendered.join("<br>")
    }
}

fn fmt_slowest_track_p95<'a, I>(tracks: I) -> String
where
    I: IntoIterator<Item = (&'a str, &'a SummaryStats)>,
{
    let mut best: Option<f64> = None;
    let mut winners: Vec<(&str, &SummaryStats)> = Vec::new();
    let mut missing: Vec<(&str, &SummaryStats)> = Vec::new();
    let mut saw_track = false;
    for (name, stats) in tracks {
        saw_track = true;
        let Some(value) = stats.p95 else {
            missing.push((name, stats));
            continue;
        };
        match best {
            None => {
                best = Some(value);
                winners.clear();
                winners.push((name, stats));
            }
            Some(current) => match value.total_cmp(&current) {
                std::cmp::Ordering::Greater => {
                    best = Some(value);
                    winners.clear();
                    winners.push((name, stats));
                }
                std::cmp::Ordering::Equal => winners.push((name, stats)),
                std::cmp::Ordering::Less => {}
            },
        }
    }

    if !saw_track {
        return "缺测（无轨迹）".to_owned();
    }
    let present = winners
        .into_iter()
        .map(|(name, stats)| fmt_track_p95(name, stats))
        .collect::<Vec<_>>()
        .join("、");
    let missing = missing
        .into_iter()
        .map(|(name, stats)| format!("{}（n={}）", escape_markdown(name), stats.count))
        .collect::<Vec<_>>()
        .join("、");
    match (present.is_empty(), missing.is_empty()) {
        (true, true) => "缺测（无轨迹）".to_owned(),
        (true, false) => format!("缺测：{missing}"),
        (false, true) => present,
        (false, false) => format!("{present}；缺测：{missing}"),
    }
}

fn fmt_track_p95(name: &str, stats: &SummaryStats) -> String {
    match stats.p95 {
        Some(value) => format!(
            "{} {} ms（n={}）",
            escape_markdown(name),
            fmt_value(Some(value), 2),
            stats.count
        ),
        None => format!("{} 缺测（n={}）", escape_markdown(name), stats.count),
    }
}

fn scenario_summary_missing_count(scenario: &ScenarioReport) -> usize {
    let mut missing = usize::from(scenario.summary.first_interactive_ms.p95.is_none())
        + usize::from(scenario.summary.process.rss_bytes_peak.max.is_none());
    if scenario.summary.tracks.is_empty() {
        missing += 3;
    } else {
        for track in scenario.summary.tracks.values() {
            missing += usize::from(track.frame_intervals_ms.p95.is_none());
            missing += usize::from(track.input_latencies_ms.p95.is_none());
            missing += usize::from(track.clear_recovery_ms.p95.is_none());
        }
    }
    missing
}

fn render_timing_kind(field: &str) -> RenderTimingKind {
    if field.ends_with("_count") {
        RenderTimingKind::Count
    } else if field.ends_with("_ms_total") {
        RenderTimingKind::StageTotalMs
    } else if field.ends_with("_ms_per_call") {
        RenderTimingKind::PerCallMs
    } else if field.ends_with("_ms") {
        RenderTimingKind::Milliseconds
    } else {
        RenderTimingKind::Unknown
    }
}

fn fmt_render_timing_value(value: Option<f64>, kind: RenderTimingKind) -> String {
    let Some(value) = value else {
        return "null".to_owned();
    };
    let number = if kind == RenderTimingKind::Count && value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.3}")
    };
    if let Some(unit) = kind.unit() {
        format!("{number} {unit}")
    } else {
        number
    }
}

fn fmt_triplet(stats: &SummaryStats, decimals: usize) -> String {
    format!(
        "{} / {} / {}",
        fmt_value(stats.p50, decimals),
        fmt_value(stats.p95, decimals),
        fmt_value(stats.max, decimals)
    )
}

fn fmt_triplet_with_coverage(stats: &SummaryStats, expected: usize, decimals: usize) -> String {
    let missing = expected.saturating_sub(stats.count);
    if missing == 0 {
        format!("{} (n={})", fmt_triplet(stats, decimals), stats.count)
    } else {
        format!(
            "{} (n={}; 缺 {missing} 轮)",
            fmt_triplet(stats, decimals),
            stats.count
        )
    }
}

fn fmt_value(value: Option<f64>, decimals: usize) -> String {
    value.map_or_else(
        || "null".to_owned(),
        |number| format!("{number:.precision$}", precision = decimals),
    )
}

fn fmt_rss_mib(stats: &SummaryStats) -> String {
    stats.max.map_or_else(
        || "null".to_owned(),
        |bytes| format!("{:.2}", bytes / (1024.0 * 1024.0)),
    )
}

fn format_bytes_mib(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / (1024.0 * 1024.0))
}

fn fmt_counts(counts: &BTreeMap<String, usize>) -> String {
    if counts.is_empty() {
        return "null".to_owned();
    }
    counts
        .iter()
        .map(|(key, value)| format!("{}={}", escape_markdown(key), value))
        .collect::<Vec<_>>()
        .join(", ")
}

fn fmt_option_i32(value: Option<i32>) -> String {
    value.map_or_else(|| "null".to_owned(), |value| value.to_string())
}

fn escape_markdown(value: &str) -> String {
    value.replace('|', "\\|").replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::{
        build_report, build_scenario_report, fmt_p95_by_track, fmt_slowest_track_p95,
        render_markdown, FILESYSTEM_CACHE_POLICY,
    };
    use crate::records::{StartupMetrics, TrackMetrics, ValidatedRecord, PRESENTATION_PROXY};
    use crate::report::{
        EnvironmentReport, FontCandidateReport, ProtocolReport, Report, RoundOutcome,
        ScenarioReport,
    };
    use crate::sampling::SampleWindowSummary;
    use crate::stats::{summarize, SummaryStats};
    use std::collections::BTreeMap;

    #[test]
    fn report_marks_missing_values_as_null_in_markdown() {
        let scenario = build_scenario_report(
            "D3",
            "cold",
            &["pan".to_owned()],
            "raw/D3-cold.jsonl".to_owned(),
            "process/D3-cold.jsonl".to_owned(),
            "failures/D3-cold.jsonl".to_owned(),
            &[RoundOutcome {
                round_index: 0,
                record: None,
                raw_line: None,
                reasons: vec!["timeout".to_owned()],
                process_summary: SampleWindowSummary::default(),
                cpu_sample_count: 0,
                exit_code: None,
                termination_signal: Some(9),
                timed_out: true,
                desktop_output: "desktop/D3-cold/round-00000.jsonl".to_owned(),
                stdout_log: "logs/out.log".to_owned(),
                stderr_log: "logs/err.log".to_owned(),
                desktop_output_bytes: Some(0),
                desktop_output_sha256: None,
                stderr_excerpt: None,
            }],
        );
        let report = test_report(
            vec![scenario],
            1,
            vec![
                FontCandidateReport {
                    path: "/Library/Fonts/NotoSansCJK-Regular.ttc".to_owned(),
                    exists: false,
                },
                FontCandidateReport {
                    path: "/System/Library/Fonts/Supplemental/NotoSansAdlam-Regular.ttf".to_owned(),
                    exists: true,
                },
            ],
        );
        let markdown = render_markdown(&report);
        assert!(markdown.contains("提交侧代理、非平台扫描输出"));
        assert!(markdown.contains("## 关键结果"));
        assert!(markdown.contains("本次为单轮试跑"));
        assert!(markdown.contains("| D3 / cold | 0/1 | 1（见详情） | 缺测（n=0；缺 1 轮）"));
        assert!(markdown.contains("| D3 | cold | 1 | 0 | 0 | 1 | null / null / null |"));
        assert!(markdown.contains("timeout"));
        assert!(markdown.contains(
            "desktop 未提供 `render_timing`；JSON 中对应轨迹的 `render_timing` 是空对象 `{}`，缺失记录数量由 `render_timing_missing_count` 记录。"
        ));
        assert!(!markdown.contains("对应聚合为 null"));
        assert!(
            markdown.find("## 关键结果").expect("summary heading")
                < markdown.find("## 环境").expect("environment heading")
        );
        assert!(markdown.contains("字体候选：共 2 项（存在 1 项，缺失 1 项）"));
        assert!(markdown.contains(
            "- 供电：开始 AC，结束 Battery；文件系统缓存：系统管理；topo-bench 未主动清理。"
        ));
        assert!(markdown.contains("<details>\n<summary>字体候选完整清单（2 项）</summary>"));
        let font_details_start = markdown.find("<details>").expect("font details");
        let font_details_end = markdown[font_details_start..]
            .find("</details>")
            .map(|offset| font_details_start + offset)
            .expect("font details end");
        let font_details = &markdown[font_details_start..font_details_end];
        assert!(font_details.contains("`/Library/Fonts/NotoSansCJK-Regular.ttc`"));
        assert!(font_details.contains("NotoSansAdlam-Regular.ttf"));
    }

    #[test]
    fn render_timing_uses_per_field_units_and_keeps_sample_counts() {
        let render_timing = BTreeMap::from([
            ("buffer_acquire_count".to_owned(), 611.0),
            ("buffer_acquire_ms_per_call".to_owned(), 0.218),
            ("buffer_acquire_ms_total".to_owned(), 133.364),
        ]);
        let outcomes = [
            RoundOutcome {
                round_index: 0,
                record: Some(validated_record(render_timing)),
                raw_line: Some(1),
                reasons: Vec::new(),
                process_summary: SampleWindowSummary::default(),
                cpu_sample_count: 0,
                exit_code: Some(0),
                termination_signal: None,
                timed_out: false,
                desktop_output: "desktop/D3-cold/round-00000.jsonl".to_owned(),
                stdout_log: "logs/out-0.log".to_owned(),
                stderr_log: "logs/err-0.log".to_owned(),
                desktop_output_bytes: Some(1),
                desktop_output_sha256: Some("00".to_owned()),
                stderr_excerpt: None,
            },
            RoundOutcome {
                round_index: 1,
                record: Some(validated_record(BTreeMap::new())),
                raw_line: Some(2),
                reasons: Vec::new(),
                process_summary: SampleWindowSummary::default(),
                cpu_sample_count: 0,
                exit_code: Some(0),
                termination_signal: None,
                timed_out: false,
                desktop_output: "desktop/D3-cold/round-00001.jsonl".to_owned(),
                stdout_log: "logs/out-1.log".to_owned(),
                stderr_log: "logs/err-1.log".to_owned(),
                desktop_output_bytes: Some(1),
                desktop_output_sha256: Some("00".to_owned()),
                stderr_excerpt: None,
            },
        ];
        let scenario = build_scenario_report(
            "D3",
            "cold",
            &["pan".to_owned()],
            "raw/D3-cold.jsonl".to_owned(),
            "process/D3-cold.jsonl".to_owned(),
            "failures/D3-cold.jsonl".to_owned(),
            &outcomes,
        );
        let markdown = render_markdown(&test_report(vec![scenario], 2, Vec::new()));

        let count_row = markdown
            .lines()
            .find(|line| line.contains("`buffer_acquire_count`"))
            .expect("count render timing row");
        assert!(count_row.contains("| 调用次数（次） | 611 次 | 611 次 | 611 次 | 1/2 |"));
        assert!(!count_row.contains(" ms"));

        let total_row = markdown
            .lines()
            .find(|line| line.contains("`buffer_acquire_ms_total`"))
            .expect("total render timing row");
        assert!(
            total_row.contains("| 阶段总耗时（ms） | 133.364 ms | 133.364 ms | 133.364 ms | 1/2 |")
        );

        let per_call_row = markdown
            .lines()
            .find(|line| line.contains("`buffer_acquire_ms_per_call`"))
            .expect("per-call render timing row");
        assert!(per_call_row.contains("| 每次耗时（ms） | 0.218 ms | 0.218 ms | 0.218 ms | 1/2 |"));
        assert!(markdown
            .contains("- 整段 `render_timing` 为空或缺失的轨迹记录：D3 cold / pan（1/2）。"));
        assert!(markdown.contains("<summary>展开渲染计时明细（3 条）</summary>"));
    }

    #[test]
    fn markdown_and_summary_record_missing_cpu_baseline_evidence() {
        let outcome = RoundOutcome {
            round_index: 0,
            record: Some(validated_record(BTreeMap::new())),
            raw_line: Some(1),
            reasons: Vec::new(),
            process_summary: SampleWindowSummary {
                sample_count: 1,
                rss_bytes_peak: Some(1_024),
                cpu_percent_peak: None,
                cpu_percent_single_core_equivalent_peak: None,
            },
            cpu_sample_count: 0,
            exit_code: Some(0),
            termination_signal: None,
            timed_out: false,
            desktop_output: "desktop/D3-cold/round-00000.jsonl".to_owned(),
            stdout_log: "logs/out.log".to_owned(),
            stderr_log: "logs/err.log".to_owned(),
            desktop_output_bytes: Some(1),
            desktop_output_sha256: Some("00".to_owned()),
            stderr_excerpt: None,
        };
        let scenario = build_scenario_report(
            "D3",
            "warm",
            &["pan".to_owned()],
            "raw/D3-warm.jsonl".to_owned(),
            "process/D3-warm.jsonl".to_owned(),
            "failures/D3-warm.jsonl".to_owned(),
            &[outcome],
        );
        let process = &scenario.summary.process;
        assert_eq!(process.cpu_percent_peak.count, 0);
        assert_eq!(process.matched_sample_count.count, 1);
        assert_eq!(process.matched_cpu_sample_count.count, 1);
        assert_eq!(process.missing_sample_rounds, 0);
        assert_eq!(process.missing_cpu_rounds, 1);

        let markdown = render_markdown(&test_report(vec![scenario], 1, Vec::new()));
        assert!(markdown.contains("`sample_count` / `cpu_sample_count` / `missing_cpu_rounds`"));
        assert!(markdown.contains("null / null / null (n=0; 缺 1 轮)"));
    }

    #[test]
    fn slowest_track_p95_is_max_of_each_track_p95_and_keeps_missing_tracks() {
        let pan = summarize(&[10.0, 20.0, 30.0]);
        let zoom = summarize(&[40.0, 50.0, 60.0]);
        let missing = SummaryStats::empty();
        assert_eq!(
            fmt_slowest_track_p95([("pan", &pan), ("zoom", &zoom), ("node_drag", &missing),]),
            "zoom 60.00 ms（n=3）；缺测：node_drag（n=0）"
        );
        assert_eq!(
            fmt_p95_by_track([("pan", &pan), ("zoom", &zoom)]),
            "pan 30.00 ms（n=3）<br>zoom 60.00 ms（n=3）"
        );
        assert_eq!(
            fmt_slowest_track_p95([("pan", &missing)]),
            "缺测：pan（n=0）"
        );
    }

    fn test_report(
        scenarios: Vec<ScenarioReport>,
        runs: usize,
        font_candidates: Vec<FontCandidateReport>,
    ) -> Report {
        build_report(
            EnvironmentReport {
                cpu_model: "test".to_owned(),
                logical_cpus: 1,
                total_memory_bytes: 1,
                os: "test".to_owned(),
                arch: "test".to_owned(),
                system_load_1m: None,
                thermal_state: None,
                power_source_at_start: "AC".to_owned(),
                power_source_at_end: "Battery".to_owned(),
                filesystem_cache_policy: FILESYSTEM_CACHE_POLICY,
                font_candidates,
                desktop_bin: "desktop".to_owned(),
                desktop_bin_sha256: "00".to_owned(),
                desktop_bin_size_bytes: 1,
                fixture_manifest_path: "manifest.json".to_owned(),
                fixture_manifest_sha256: "00".to_owned(),
                fixture_manifest_generator_version: "1.0.0".to_owned(),
                fixture_manifest_seed: 42,
                fixture_manifest_standard: false,
                fixtures: BTreeMap::new(),
                cargo_lock_path: None,
                cargo_lock_sha256: None,
                rust_version: "rustc".to_owned(),
                cargo_version: "cargo".to_owned(),
            },
            ProtocolReport {
                runs,
                sets: vec!["D3".to_owned()],
                modes: vec!["cold".to_owned()],
                tracks: vec!["pan".to_owned()],
                seconds: 15.0,
                standard_protocol: false,
                standard_protocol_reasons: vec!["test".to_owned()],
                round_timeout_ms: 105_000,
                round_timeout_source: "default".to_owned(),
                sampling_interval_ms: 50,
                cpu_percent_basis: "basis",
                cpu_refresh_interval_ms: 50,
                presentation_proxy: PRESENTATION_PROXY,
                bench_capture_dir: None,
            },
            scenarios,
            0,
        )
    }

    fn validated_record(render_timing: BTreeMap<String, f64>) -> ValidatedRecord {
        ValidatedRecord {
            value: serde_json::json!({}),
            round_started_unix_ms: 1_000,
            round_finished_unix_ms: 2_000,
            startup: StartupMetrics::default(),
            tracks: BTreeMap::from([(
                "pan".to_owned(),
                TrackMetrics {
                    render_timing,
                    ..TrackMetrics::default()
                },
            )]),
            failures: Vec::new(),
        }
    }
}
