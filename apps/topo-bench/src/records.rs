use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::fmt;

pub const PRESENTATION_PROXY: &str =
    "iced_frame_observed_after_draw_and_present_call; not platform scanout";
pub const STANDARD_TRACKS: [&str; 4] = ["pan", "zoom", "node_drag", "group_drag"];
pub const MAX_TRACK_SECONDS: f64 = 600.0;
pub const STARTUP_PHASES: [&str; 8] = [
    "read",
    "validate",
    "layout",
    "scene_build",
    "first_projection",
    "first_tiles",
    "first_draw_and_submit_proxy",
    "probe_click_to_frame_proxy",
];

const EXPECTED_CONTENT_LOGICAL: [f64; 2] = [1440.0, 900.0];
const EXPECTED_CANVAS_LOGICAL: [f64; 2] = [904.0, 820.0];
const WINDOW_LOGICAL_TOLERANCE: f64 = 8.0;
const PHYSICAL_SCALE_TOLERANCE: f64 = 1.0;
const DURATION_RELATIVE_TOLERANCE: f64 = 0.01;
const DURATION_ABSOLUTE_TOLERANCE_MS: f64 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct ExpectedTrackTiming {
    duration_ms: f64,
    samples_expected: u64,
}

#[derive(Clone, Debug)]
pub struct RecordExpectation<'a> {
    pub set: &'a str,
    pub mode: &'a str,
    pub fixture_sha256: &'a str,
    pub tracks: &'a [String],
    pub seconds: f64,
    pub expected_round_index: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct ProjectionMetrics {
    pub detail_level: Option<String>,
    pub true_nodes: Option<f64>,
    pub true_links: Option<f64>,
    pub visible_nodes: Option<f64>,
    pub visible_aggregates: Option<f64>,
    pub aggregate_members: Option<f64>,
    pub visible_links: Option<f64>,
    pub aggregate_links: Option<f64>,
    pub visible_tiles: Option<f64>,
    pub cache_bytes: Option<f64>,
    pub visible_representations: Option<f64>,
    pub visible_draw_links: Option<f64>,
    pub drag_excluded_nodes: Option<f64>,
    pub label_count: Option<f64>,
    pub simplification: Option<String>,
    pub zoom: Option<f64>,
    pub dpi_scale: Option<f64>,
    pub logical_width: Option<f64>,
    pub logical_height: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct StartupMetrics {
    pub first_interactive_ms: Option<f64>,
    pub phases_ms: BTreeMap<String, Option<f64>>,
    pub probe_hit_ok: Option<bool>,
    pub contains_expected: Option<bool>,
    pub projection: Option<ProjectionMetrics>,
}

#[derive(Clone, Debug, Default)]
pub struct TrackMetrics {
    pub duration_ms: Option<f64>,
    pub samples_expected: Option<f64>,
    pub inputs_total: Option<f64>,
    pub inputs_valid: Option<f64>,
    pub inputs_no_change: Option<f64>,
    pub inputs_merged: Option<f64>,
    pub inputs_unresponsive: Option<f64>,
    pub timeout_limit_ms: Option<f64>,
    pub input_timeout_limit_ms: Option<f64>,
    pub input_timeout_count: Option<f64>,
    pub frame_timeout_count: Option<f64>,
    pub frame_observed_ms: Option<Vec<f64>>,
    pub frame_intervals_ms: Option<Vec<f64>>,
    pub input_latencies_ms: Option<Vec<f64>>,
    pub effective_frame_count: Option<f64>,
    pub clear_recovery_ms: Option<f64>,
    pub clear_timed_out: Option<bool>,
    pub hit_ok: Option<bool>,
    pub moved_members: Option<f64>,
    pub planned_members: Option<f64>,
    pub final_zoom: Option<f64>,
    pub cache_hits_delta: Option<f64>,
    pub cache_misses_delta: Option<f64>,
    pub cache_bytes_delta: Option<f64>,
    pub cache_bytes_start: Option<f64>,
    pub cache_bytes_end: Option<f64>,
    pub tile_rasters: Option<f64>,
    pub tile_raster_ms: Option<Vec<f64>>,
    pub tile_raster_ms_total: Option<f64>,
    pub tile_raster_ms_p95: Option<f64>,
    pub dirty_tile_ratio_peak: Option<f64>,
    pub simplification: Option<String>,
    pub label_count: Option<f64>,
    pub initial_projection: Option<ProjectionMetrics>,
    pub final_projection: Option<ProjectionMetrics>,
    pub render_timing: BTreeMap<String, f64>,
    pub missing_fields: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ValidatedRecord {
    pub value: Value,
    pub round_started_unix_ms: u64,
    pub round_finished_unix_ms: u64,
    pub startup: StartupMetrics,
    pub tracks: BTreeMap<String, TrackMetrics>,
    pub failures: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum JsonlEntry {
    Complete {
        line_number: usize,
        value: Value,
    },
    Invalid {
        line_number: usize,
        raw_excerpt: String,
        error: String,
    },
}

#[derive(Clone, Debug)]
pub struct JsonlIssue {
    pub line_number: usize,
    pub raw_excerpt: String,
    pub error: String,
}

#[derive(Clone, Debug, Default)]
pub struct ParsedJsonl {
    pub entries: Vec<JsonlEntry>,
    pub incomplete_tail: Option<JsonlIssue>,
}

pub fn validate_record(
    value: Value,
    expectation: &RecordExpectation<'_>,
) -> Result<ValidatedRecord, String> {
    let expected_timing = expected_track_timing(expectation.seconds)?;
    let object = value
        .as_object()
        .ok_or_else(|| "record must be a JSON object".to_owned())?;

    let schema = required_string(object, "schema_version")?;
    if schema != "m0-bench-1" {
        return Err(format!(
            "schema_version mismatch: expected m0-bench-1, got {schema:?}"
        ));
    }
    let set = required_string(object, "set")?;
    if set != expectation.set {
        return Err(format!(
            "set mismatch: expected {:?}, got {set:?}",
            expectation.set
        ));
    }
    let mode = required_string(object, "mode")?;
    if mode != expectation.mode {
        return Err(format!(
            "mode mismatch: expected {:?}, got {mode:?}",
            expectation.mode
        ));
    }
    let round_index = required_u64(object, "round_index")?;
    let round_index =
        usize::try_from(round_index).map_err(|_| "round_index does not fit in usize".to_owned())?;
    if let Some(expected) = expectation.expected_round_index {
        if round_index != expected {
            return Err(format!(
                "round_index mismatch: expected {expected}, got {round_index}"
            ));
        }
    }

    let fixture_path = required_string(object, "fixture_path")?;
    if fixture_path.is_empty() {
        return Err("fixture_path must not be empty".to_owned());
    }
    let fixture_sha256 = required_string(object, "fixture_sha256")?;
    if !fixture_sha256.eq_ignore_ascii_case(expectation.fixture_sha256) {
        return Err(format!(
            "fixture_sha256 mismatch: expected {}, got {fixture_sha256}",
            expectation.fixture_sha256
        ));
    }

    let round_started_unix_ms = required_u64(object, "round_started_unix_ms")?;
    let round_finished_unix_ms = required_u64(object, "round_finished_unix_ms")?;
    if round_finished_unix_ms < round_started_unix_ms {
        return Err(format!(
            "round_finished_unix_ms ({round_finished_unix_ms}) precedes round_started_unix_ms ({round_started_unix_ms})"
        ));
    }

    let mut failures = Vec::new();
    match object.get("presentation_proxy").and_then(Value::as_str) {
        Some(PRESENTATION_PROXY) => {}
        Some(other) => push_unique(
            &mut failures,
            format!("presentation_proxy_mismatch: {other:?}"),
        ),
        None => push_unique(
            &mut failures,
            "missing_metric:presentation_proxy".to_owned(),
        ),
    }

    validate_window(object.get("window"), &mut failures);
    let startup = parse_startup(object.get("startup"), &mut failures);

    let track_values = object
        .get("tracks")
        .and_then(Value::as_array)
        .ok_or_else(|| "tracks must be an array".to_owned())?;
    let mut tracks_by_name = BTreeMap::new();
    for (position, track_value) in track_values.iter().enumerate() {
        let track_object = track_value
            .as_object()
            .ok_or_else(|| format!("tracks[{position}] must be an object"))?;
        let name = required_string(track_object, "name")
            .map_err(|error| format!("tracks[{position}]: {error}"))?;
        if tracks_by_name
            .insert(name.to_owned(), track_object)
            .is_some()
        {
            return Err(format!("duplicate track record for {name:?}"));
        }
    }
    let mut requested_seen = HashSet::new();
    let mut tracks = BTreeMap::new();
    for requested in expectation.tracks {
        if !requested_seen.insert(requested.as_str()) {
            return Err(format!("duplicate requested track {requested:?}"));
        }
        let track_object = tracks_by_name.get(requested.as_str()).ok_or_else(|| {
            format!(
                "missing requested track {requested:?}; present tracks: {}",
                tracks_by_name.keys().cloned().collect::<Vec<_>>().join(",")
            )
        })?;
        let metrics = parse_track(requested, track_object, expected_timing, &mut failures);
        tracks.insert(requested.clone(), metrics);
    }
    for name in tracks_by_name.keys() {
        if !requested_seen.contains(name.as_str()) {
            push_unique(&mut failures, format!("unexpected_track:{name}"));
        }
    }

    validate_diagnostics(object.get("diagnostics"), &mut failures);

    Ok(ValidatedRecord {
        value,
        round_started_unix_ms,
        round_finished_unix_ms,
        startup,
        tracks,
        failures,
    })
}

pub fn claimed_round_index(value: &Value) -> Option<usize> {
    value
        .get("round_index")
        .and_then(Value::as_u64)
        .and_then(|index| usize::try_from(index).ok())
}

pub fn parse_jsonl(bytes: &[u8]) -> ParsedJsonl {
    let mut parsed = ParsedJsonl::default();
    if bytes.is_empty() {
        return parsed;
    }
    let mut line_number = 0_usize;
    let mut start = 0_usize;
    for (index, byte) in bytes.iter().enumerate() {
        if *byte != b'\n' {
            continue;
        }
        line_number += 1;
        let mut line = &bytes[start..index];
        if line.last() == Some(&b'\r') {
            line = &line[..line.len() - 1];
        }
        parsed.entries.push(parse_jsonl_line(line_number, line));
        start = index + 1;
    }
    if start < bytes.len() {
        let tail = &bytes[start..];
        parsed.incomplete_tail = Some(JsonlIssue {
            line_number: line_number + 1,
            raw_excerpt: raw_excerpt(tail),
            error: "incomplete final line: missing newline".to_owned(),
        });
    }
    parsed
}

pub fn parse_jsonl_line(line_number: usize, line: &[u8]) -> JsonlEntry {
    if line.iter().all(u8::is_ascii_whitespace) {
        return JsonlEntry::Invalid {
            line_number,
            raw_excerpt: raw_excerpt(line),
            error: "empty JSONL line".to_owned(),
        };
    }
    match parse_strict_json_bytes(line) {
        Ok(value) => JsonlEntry::Complete { line_number, value },
        Err(error) => JsonlEntry::Invalid {
            line_number,
            raw_excerpt: raw_excerpt(line),
            error,
        },
    }
}

pub fn parse_strict_json_bytes(bytes: &[u8]) -> Result<Value, String> {
    let text = std::str::from_utf8(bytes).map_err(|error| format!("invalid UTF-8: {error}"))?;
    parse_strict_json(text)
}

pub fn parse_strict_json(text: &str) -> Result<Value, String> {
    if text.as_bytes().starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err("UTF-8 BOM is not permitted".to_owned());
    }
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let value = StrictJsonValue::deserialize(&mut deserializer)
        .map_err(|error| format!("invalid JSON: {error}"))?;
    deserializer
        .end()
        .map_err(|error| format!("trailing data after JSON value: {error}"))?;
    Ok(value.0)
}

fn validate_window(value: Option<&Value>, failures: &mut Vec<String>) {
    let Some(object) = value.and_then(Value::as_object) else {
        push_unique(
            failures,
            if value.is_some_and(Value::is_null) || value.is_none() {
                "missing_metric:window".to_owned()
            } else {
                "invalid_metric:window".to_owned()
            },
        );
        return;
    };
    let content_logical = match parse_number_pair(object.get("content_logical_px"), true) {
        Some(pair) => Some(pair),
        None => {
            push_unique(
                failures,
                "invalid_metric:window.content_logical_px".to_owned(),
            );
            None
        }
    };
    let scale_factor = match object.get("scale_factor") {
        Some(value) => value
            .as_f64()
            .filter(|number| number.is_finite() && *number > 0.0),
        None => None,
    };
    if scale_factor.is_none() {
        push_unique(failures, "invalid_metric:window.scale_factor".to_owned());
    }
    let content_physical = match object.get("content_physical_px") {
        Some(Value::Array(items)) if items.len() == 2 => {
            let parsed = items
                .iter()
                .map(|item| item.as_u64().map(|number| number as f64))
                .collect::<Option<Vec<_>>>();
            match parsed {
                Some(pair) if pair.iter().all(|number| *number > 0.0) => Some([pair[0], pair[1]]),
                _ => None,
            }
        }
        _ => None,
    };
    if content_physical.is_none() {
        push_unique(
            failures,
            "invalid_metric:window.content_physical_px".to_owned(),
        );
    }
    let canvas_logical = match parse_number_pair(object.get("canvas_logical_px"), true) {
        Some(pair) => Some(pair),
        None => {
            push_unique(
                failures,
                "invalid_metric:window.canvas_logical_px".to_owned(),
            );
            None
        }
    };

    if let Some(content) = content_logical {
        if !pair_close(content, EXPECTED_CONTENT_LOGICAL, WINDOW_LOGICAL_TOLERANCE) {
            push_unique(
                failures,
                format!(
                    "window_content_logical_mismatch: expected {}x{}, got {}x{}",
                    EXPECTED_CONTENT_LOGICAL[0],
                    EXPECTED_CONTENT_LOGICAL[1],
                    content[0],
                    content[1]
                ),
            );
        }
        if let (Some(physical), Some(scale)) = (content_physical, scale_factor) {
            for axis in 0..2 {
                let expected_physical = content[axis] * scale;
                if (physical[axis] - expected_physical).abs() > PHYSICAL_SCALE_TOLERANCE {
                    push_unique(
                        failures,
                        format!(
                            "window_physical_scale_mismatch: axis={axis} logical={} scale={scale} physical={} expected={expected_physical}",
                            content[axis], physical[axis]
                        ),
                    );
                }
            }
        }
    }
    if let Some(canvas) = canvas_logical {
        if !pair_close(canvas, EXPECTED_CANVAS_LOGICAL, WINDOW_LOGICAL_TOLERANCE) {
            push_unique(
                failures,
                format!(
                    "window_canvas_logical_mismatch: expected {}x{}, got {}x{}",
                    EXPECTED_CANVAS_LOGICAL[0], EXPECTED_CANVAS_LOGICAL[1], canvas[0], canvas[1]
                ),
            );
        }
    }
}

fn parse_startup(value: Option<&Value>, failures: &mut Vec<String>) -> StartupMetrics {
    let Some(object) = value.and_then(Value::as_object) else {
        push_unique(
            failures,
            if value.is_some_and(Value::is_null) || value.is_none() {
                "missing_metric:startup".to_owned()
            } else {
                "invalid_metric:startup".to_owned()
            },
        );
        let phases_ms = STARTUP_PHASES
            .iter()
            .map(|phase| ((*phase).to_owned(), None))
            .collect();
        return StartupMetrics {
            first_interactive_ms: None,
            phases_ms,
            probe_hit_ok: None,
            contains_expected: None,
            projection: None,
        };
    };

    let mut context = MetricContext::new("startup");
    let first_interactive_ms = context.scalar(object, "open_command_to_first_interactive_ms", true);
    if first_interactive_ms == Some(0.0) {
        context.fail("nonpositive_first_interactive");
    }

    let mut phases_ms = BTreeMap::new();
    let phase_object = object.get("phases_ms").and_then(Value::as_object);
    if phase_object.is_none() {
        if object.get("phases_ms").is_some_and(Value::is_null) || object.get("phases_ms").is_none()
        {
            context.missing("phases_ms");
        } else {
            context.invalid("phases_ms");
        }
    }
    for phase in STARTUP_PHASES {
        let phase_value = phase_object.and_then(|phases| phases.get(phase));
        match parse_optional_number(phase_value, true) {
            ParsedNumber::Value(number) => {
                phases_ms.insert(phase.to_owned(), Some(number));
            }
            ParsedNumber::Null => {
                context.missing(&format!("phases_ms.{phase}"));
                phases_ms.insert(phase.to_owned(), None);
            }
            ParsedNumber::Invalid => {
                context.invalid(&format!("phases_ms.{phase}"));
                phases_ms.insert(phase.to_owned(), None);
            }
        }
    }
    if let Some(phases) = phase_object {
        for (phase, value) in phases {
            if STARTUP_PHASES.contains(&phase.as_str()) {
                continue;
            }
            match parse_optional_number(Some(value), true) {
                ParsedNumber::Value(number) => {
                    phases_ms.insert(phase.clone(), Some(number));
                }
                ParsedNumber::Null => {
                    context.missing(&format!("phases_ms.{phase}"));
                    phases_ms.insert(phase.clone(), None);
                }
                ParsedNumber::Invalid => {
                    context.invalid(&format!("phases_ms.{phase}"));
                    phases_ms.insert(phase.clone(), None);
                }
            }
        }
    }

    let (probe_hit_ok, contains_expected) = parse_probe(object.get("probe"), &mut context);
    let projection = parse_startup_projection(object.get("projection"), &mut context);

    failures.extend(context.failures);
    StartupMetrics {
        first_interactive_ms,
        phases_ms,
        probe_hit_ok,
        contains_expected,
        projection,
    }
}

fn parse_probe(value: Option<&Value>, context: &mut MetricContext) -> (Option<bool>, Option<bool>) {
    let Some(object) = value.and_then(Value::as_object) else {
        if value.is_some_and(Value::is_null) || value.is_none() {
            context.missing("probe");
        } else {
            context.invalid("probe");
        }
        return (None, None);
    };
    let mut probe_context = MetricContext::new("startup.probe");
    let pointer = probe_context.number_pair(object, "pointer_logical", true);
    let expected_node_id = probe_context.required_nonempty_string(object, "expected_node_id");
    let hit_kind = probe_context.required_nonempty_string(object, "hit_kind");
    let hit_sample_ids = probe_context.string_array(object, "hit_sample_ids");
    let member_count = probe_context.count(object, "member_count");
    let contains_expected = probe_context.boolean(object, "contains_expected");
    let hit_ok = probe_context.boolean(object, "hit_ok");

    if pointer.is_none() || expected_node_id.is_none() || hit_kind.is_none() {
        // Specific missing/invalid failures were already recorded by the helpers.
    }
    if let Some(kind) = &hit_kind {
        if kind == "none" {
            probe_context.fail("probe_hit_kind_none");
        }
    }
    if hit_ok == Some(false) || contains_expected == Some(false) {
        probe_context.fail("probe_failed");
    }
    if let (Some(ids), Some(expected)) = (&hit_sample_ids, &expected_node_id) {
        if ids.is_empty() {
            probe_context.fail("probe_empty_sample_ids");
        }
        if contains_expected == Some(true) && !ids.iter().any(|id| id == expected) {
            probe_context.fail("probe_hit_inconsistent");
        }
    }
    if let (Some(member_count), Some(ids)) = (member_count, &hit_sample_ids) {
        if member_count < ids.len() as f64 {
            probe_context.fail("probe_member_count_inconsistent");
        }
        if hit_ok == Some(true) && member_count == 0.0 {
            probe_context.fail("probe_hit_inconsistent");
        }
    }
    if hit_ok == Some(true) && contains_expected != Some(true) {
        probe_context.fail("probe_hit_inconsistent");
    }

    context.failures.extend(probe_context.failures);
    (hit_ok, contains_expected)
}

fn parse_startup_projection(
    value: Option<&Value>,
    parent: &mut MetricContext,
) -> Option<ProjectionMetrics> {
    let Some(object) = value.and_then(Value::as_object) else {
        if value.is_some_and(Value::is_null) || value.is_none() {
            parent.missing("projection");
        } else {
            parent.invalid("projection");
        }
        return None;
    };
    let mut context = MetricContext::new("startup.projection");
    let detail_level = context.required_nonempty_string(object, "detail_level");
    let true_nodes = context.count(object, "true_nodes");
    let true_links = context.count(object, "true_links");
    let visible_nodes = context.count(object, "visible_nodes");
    let visible_aggregates = context.count(object, "visible_aggregates");
    let aggregate_members = context.count(object, "aggregate_members");
    let visible_links = context.count(object, "visible_links");
    let aggregate_links = context.count(object, "aggregate_links");
    let visible_tiles = context.count(object, "visible_tiles");
    let cache_bytes = context.count(object, "cache_bytes");
    let label_count = parse_optional_label_count(object, &mut context);
    let simplification = parse_optional_simplification(object, &mut context);

    let projection = ProjectionMetrics {
        detail_level,
        true_nodes,
        true_links,
        visible_nodes,
        visible_aggregates,
        aggregate_members,
        visible_links,
        aggregate_links,
        visible_tiles,
        cache_bytes,
        label_count,
        simplification,
        ..ProjectionMetrics::default()
    };
    validate_projection_invariants(&projection, &mut context);
    parent.failures.extend(context.failures);
    Some(projection)
}

fn parse_track_projection(
    value: Option<&Value>,
    context: &mut MetricContext,
    field: &str,
) -> Option<ProjectionMetrics> {
    let Some(object) = value.and_then(Value::as_object) else {
        if value.is_some_and(Value::is_null) || value.is_none() {
            context.missing(field);
        } else {
            context.invalid(field);
        }
        return None;
    };
    let mut projection_context = MetricContext::new(&format!("{}.{field}", context.prefix));
    let detail_level = projection_context.required_nonempty_string(object, "detail_level");
    let true_nodes = projection_context.count(object, "filtered_real_nodes");
    let true_links = projection_context.count(object, "filtered_real_links");
    let visible_nodes = projection_context.count(object, "visible_real_nodes");
    let visible_aggregates = projection_context.count(object, "visible_aggregates");
    let aggregate_members = projection_context.count(object, "visible_aggregate_members");
    let visible_links = projection_context.count(object, "visible_real_links");
    let aggregate_links = projection_context.count(object, "visible_aggregate_edges");
    let visible_tiles = projection_context.count(object, "visible_tiles");
    let visible_representations = projection_context.count(object, "visible_representations");
    let visible_draw_links = projection_context.count(object, "visible_draw_links");
    let drag_excluded_nodes = projection_context.count(object, "drag_excluded_nodes");
    let zoom = projection_context.scalar(object, "zoom", true);
    let dpi_scale = projection_context.scalar(object, "dpi_scale", true);
    let logical_width = projection_context.scalar(object, "logical_width", true);
    let logical_height = projection_context.scalar(object, "logical_height", true);
    if zoom == Some(0.0) {
        projection_context.fail("nonpositive_projection_zoom");
    }
    if dpi_scale == Some(0.0) {
        projection_context.fail("nonpositive_projection_dpi_scale");
    }
    if logical_width == Some(0.0) || logical_height == Some(0.0) {
        projection_context.fail("nonpositive_projection_logical_size");
    }
    let simplification = projection_context
        .string_array(object, "simplification_reasons")
        .map(|reasons| normalize_simplification_reasons(&reasons));
    let label_count = parse_optional_label_count(object, &mut projection_context);

    let projection = ProjectionMetrics {
        detail_level,
        true_nodes,
        true_links,
        visible_nodes,
        visible_aggregates,
        aggregate_members,
        visible_links,
        aggregate_links,
        visible_tiles,
        visible_representations,
        visible_draw_links,
        drag_excluded_nodes,
        label_count,
        simplification,
        zoom,
        dpi_scale,
        logical_width,
        logical_height,
        ..ProjectionMetrics::default()
    };
    validate_projection_invariants(&projection, &mut projection_context);
    context.failures.extend(projection_context.failures);
    Some(projection)
}

fn validate_projection_invariants(projection: &ProjectionMetrics, context: &mut MetricContext) {
    if projection.true_nodes == Some(0.0) || projection.true_links == Some(0.0) {
        context.fail("projection_empty_scene");
    }
    if let (Some(nodes), Some(aggregates), Some(members)) = (
        projection.visible_nodes,
        projection.visible_aggregates,
        projection.aggregate_members,
    ) {
        if nodes + members == 0.0 {
            context.fail("projection_no_visible_nodes");
        }
        if aggregates > 0.0 && members < aggregates {
            context.fail("projection_aggregate_member_inconsistent");
        }
        if let Some(true_nodes) = projection.true_nodes {
            if nodes > true_nodes || members > true_nodes {
                context.fail("projection_visible_nodes_exceed_true_nodes");
            }
        }
    }
    if let (Some(links), Some(aggregate_links)) =
        (projection.visible_links, projection.aggregate_links)
    {
        if links + aggregate_links == 0.0 {
            context.fail("projection_no_visible_links");
        }
        if let Some(true_links) = projection.true_links {
            if links > true_links || aggregate_links > true_links {
                context.fail("projection_visible_links_exceed_true_links");
            }
        }
    }
    if projection.visible_tiles == Some(0.0) {
        context.fail("projection_no_visible_tiles");
    }
    if let (Some(representations), Some(aggregates)) = (
        projection.visible_representations,
        projection.visible_aggregates,
    ) {
        if aggregates > representations {
            context.fail("projection_aggregates_exceed_representations");
        }
    }
}

fn parse_track(
    name: &str,
    object: &Map<String, Value>,
    expected_timing: ExpectedTrackTiming,
    failures: &mut Vec<String>,
) -> TrackMetrics {
    let mut context = MetricContext::new(name);
    let duration_ms = context.scalar(object, "duration_ms", true);
    if duration_ms == Some(0.0) {
        context.fail("nonpositive_duration");
    }
    if let Some(duration_ms) = duration_ms {
        if !duration_within_tolerance(duration_ms, expected_timing.duration_ms) {
            context.fail("duration_mismatch");
        }
    }
    let samples_expected = context.count(object, "samples_expected");
    let inputs_total = context.count(object, "inputs_total");
    let inputs_valid = context.count(object, "inputs_valid");
    let inputs_no_change = context.count(object, "inputs_no_change");
    let inputs_merged = context.count(object, "inputs_merged");
    let inputs_unresponsive = context.count(object, "inputs_unresponsive");
    let timeout_limit_ms = context.scalar(object, "timeout_limit_ms", true);
    if timeout_limit_ms == Some(0.0) {
        context.fail("nonpositive_timeout_limit");
    }
    let input_timeout_limit_ms = context.optional_scalar(object, "input_timeout_limit_ms", true);
    if input_timeout_limit_ms == Some(0.0) {
        context.fail("nonpositive_input_timeout_limit");
    }
    let input_timeout_count = context.count(object, "input_timeout_count");
    let frame_timeout_count = context.count(object, "frame_timeout_count");
    let frame_observed_ms = context.number_array(object, "frame_observed_ms");
    let frame_intervals_ms = context.number_array(object, "frame_intervals_ms");
    let input_latencies_ms = context.number_array(object, "input_latencies_ms");
    let effective_frame_count = context.count(object, "effective_frame_count");
    let clear_recovery_ms = context.nullable_scalar(object, "clear_recovery_ms", true);
    let clear_timed_out = context.boolean(object, "clear_timed_out");
    if clear_recovery_ms.is_none() && clear_timed_out != Some(true) {
        context.missing("clear_recovery_ms");
    }
    let hit_ok = context.boolean(object, "hit_ok");
    let moved_members = context.count(object, "moved_members");
    let planned_members = context.optional_count(object, "planned_members");
    let final_zoom = context.scalar(object, "final_zoom", true);
    if final_zoom == Some(0.0) {
        context.fail("nonpositive_final_zoom");
    }
    let cache_hits_delta = context.count(object, "cache_hits_delta");
    let cache_misses_delta = context.count(object, "cache_misses_delta");
    let cache_bytes_delta = context.optional_scalar(object, "cache_bytes_delta", false);
    let cache_bytes_start = context.optional_count(object, "cache_bytes_start");
    let cache_bytes_end = context.optional_count(object, "cache_bytes_end");
    let tile_rasters = context.count(object, "tile_rasters");
    let tile_raster_ms = context.optional_number_array(object, "tile_raster_ms");
    let tile_raster_ms_total = context.scalar(object, "tile_raster_ms_total", true);
    let tile_raster_ms_p95 = context.scalar(object, "tile_raster_ms_p95", true);
    let dirty_tile_ratio_peak = context.scalar(object, "dirty_tile_ratio_peak", true);
    let simplification = context.required_nonempty_string(object, "simplification");
    let label_count = parse_optional_label_count(object, &mut context);
    let initial_projection = parse_track_projection(
        object.get("initial_projection"),
        &mut context,
        "initial_projection",
    );
    let final_projection = parse_track_projection(
        object.get("final_projection"),
        &mut context,
        "final_projection",
    );
    let render_timing = parse_render_timing(object.get("render_timing"), &mut context);

    if samples_expected.is_some_and(|value| value != expected_timing.samples_expected as f64) {
        context.fail("samples_expected_mismatch");
    }
    if let (Some(total), Some(expected)) = (inputs_total, samples_expected) {
        if total != expected {
            context.fail("inputs_total_mismatch");
        }
    }
    if let (Some(total), Some(valid), Some(no_change)) =
        (inputs_total, inputs_valid, inputs_no_change)
    {
        if valid + no_change != total {
            context.fail("input_count_mismatch");
        }
    }
    if let (Some(valid), Some(merged), Some(effective), Some(unresponsive)) = (
        inputs_valid,
        inputs_merged,
        effective_frame_count,
        inputs_unresponsive,
    ) {
        if effective + merged + unresponsive != valid {
            context.fail("input_frame_accounting_mismatch");
        }
    }
    if let (Some(effective), Some(observed)) = (effective_frame_count, frame_observed_ms.as_ref()) {
        if observed.len() as f64 != effective {
            context.fail("frame_observed_count_mismatch");
        }
        if observed.windows(2).any(|window| window[1] < window[0]) {
            context.fail("non_monotonic_frame_observed_ms");
        }
    }
    if let (Some(effective), Some(intervals)) = (effective_frame_count, frame_intervals_ms.as_ref())
    {
        if intervals.len() as f64 != (effective - 1.0).max(0.0) {
            context.fail("frame_interval_count_mismatch");
        }
    }
    if let (Some(effective), Some(latencies)) = (effective_frame_count, input_latencies_ms.as_ref())
    {
        if latencies.len() as f64 != effective {
            context.fail("input_latency_count_mismatch");
        }
    }
    if let (Some(timeouts), Some(valid)) = (input_timeout_count, inputs_valid) {
        if timeouts > valid {
            context.fail("input_timeout_count_exceeds_valid");
        }
    }
    if let (Some(timeouts), Some(intervals)) = (frame_timeout_count, frame_intervals_ms.as_ref()) {
        if timeouts > intervals.len() as f64 {
            context.fail("frame_timeout_count_exceeds_intervals");
        }
    }
    if let (Some(rasters), Some(total), Some(p95)) =
        (tile_rasters, tile_raster_ms_total, tile_raster_ms_p95)
    {
        if rasters == 0.0 && (total != 0.0 || p95 != 0.0) {
            context.fail("tile_raster_timing_without_rasters");
        }
        if p95 > total {
            context.fail("tile_raster_p95_exceeds_total");
        }
    }
    if dirty_tile_ratio_peak.is_some_and(|ratio| ratio > 1.0) {
        context.fail("dirty_tile_ratio_out_of_range");
    }
    if clear_timed_out == Some(true) {
        context.fail("clear_recovery_timeout");
    }
    if hit_ok == Some(false) {
        context.fail("track_hit_failed");
    }
    if inputs_unresponsive.is_some_and(|value| value > 0.0) {
        context.fail("unresponsive_inputs");
    }
    if input_timeout_count.is_some_and(|value| value > 0.0) {
        context.fail("input_timeout");
    }
    if frame_timeout_count.is_some_and(|value| value > 0.0) {
        context.fail("frame_timeout");
    }
    if effective_frame_count == Some(0.0) && inputs_valid.is_some_and(|value| value > 0.0) {
        context.fail("no_effective_frames");
    }
    if let (Some(moved), Some(planned)) = (moved_members, planned_members) {
        if moved != planned {
            context.fail("member_movement_mismatch");
        }
    }
    if name == "group_drag" && moved_members.is_some_and(|moved| moved < 100.0) {
        context.fail("member_movement_mismatch");
    }
    if name == "node_drag" && moved_members == Some(0.0) && hit_ok == Some(true) {
        context.fail("member_movement_mismatch");
    }
    if let (Some(final_zoom), Some(final_projection)) = (final_zoom, final_projection.as_ref()) {
        if let Some(projection_zoom) = final_projection.zoom {
            if (final_zoom - projection_zoom).abs() > 1.0e-9 {
                context.fail("final_zoom_projection_mismatch");
            }
        }
    }
    if let (Some(simplification), Some(final_projection)) =
        (simplification.as_deref(), final_projection.as_ref())
    {
        if let Some(projection_simplification) = final_projection.simplification.as_deref() {
            if simplification != projection_simplification {
                context.fail("final_simplification_projection_mismatch");
            }
        }
    }

    failures.extend(context.failures);
    TrackMetrics {
        duration_ms,
        samples_expected,
        inputs_total,
        inputs_valid,
        inputs_no_change,
        inputs_merged,
        inputs_unresponsive,
        timeout_limit_ms,
        input_timeout_limit_ms,
        input_timeout_count,
        frame_timeout_count,
        frame_observed_ms,
        frame_intervals_ms,
        input_latencies_ms,
        effective_frame_count,
        clear_recovery_ms,
        clear_timed_out,
        hit_ok,
        moved_members,
        planned_members,
        final_zoom,
        cache_hits_delta,
        cache_misses_delta,
        cache_bytes_delta,
        cache_bytes_start,
        cache_bytes_end,
        tile_rasters,
        tile_raster_ms,
        tile_raster_ms_total,
        tile_raster_ms_p95,
        dirty_tile_ratio_peak,
        simplification,
        label_count,
        initial_projection,
        final_projection,
        render_timing,
        missing_fields: context.missing_fields,
    }
}

fn expected_track_timing(seconds: f64) -> Result<ExpectedTrackTiming, String> {
    if !seconds.is_finite() || seconds <= 0.0 || seconds > MAX_TRACK_SECONDS {
        return Err(format!(
            "requested seconds must be finite and in (0, {MAX_TRACK_SECONDS}], got {seconds}"
        ));
    }
    let duration_ms = seconds * 1_000.0;
    let sample_intervals = (seconds * 60.0).round();
    if !duration_ms.is_finite() {
        return Err(format!(
            "requested seconds {seconds} cannot be represented safely"
        ));
    }
    let sample_intervals = checked_f64_to_u64(sample_intervals)
        .ok_or_else(|| format!("requested seconds {seconds} exceed the sample counter range"))?;
    let samples_expected = sample_intervals
        .checked_add(1)
        .ok_or_else(|| format!("requested seconds {seconds} overflow samples_expected"))?;
    Ok(ExpectedTrackTiming {
        duration_ms,
        samples_expected,
    })
}

fn duration_within_tolerance(actual_ms: f64, expected_ms: f64) -> bool {
    if !actual_ms.is_finite() || !expected_ms.is_finite() || actual_ms < 0.0 || expected_ms <= 0.0 {
        return false;
    }
    let tolerance_ms =
        (expected_ms * DURATION_RELATIVE_TOLERANCE).max(DURATION_ABSOLUTE_TOLERANCE_MS);
    (actual_ms - expected_ms).abs() <= tolerance_ms
}

pub(crate) fn checked_f64_to_u64(value: f64) -> Option<u64> {
    const U64_UPPER_EXCLUSIVE: f64 = 18_446_744_073_709_551_616.0;
    if !value.is_finite() || value < 0.0 || value.fract() != 0.0 || value >= U64_UPPER_EXCLUSIVE {
        return None;
    }
    Some(value as u64)
}

fn validate_diagnostics(value: Option<&Value>, failures: &mut Vec<String>) {
    match value {
        None => push_unique(failures, "missing_metric:diagnostics".to_owned()),
        Some(Value::Array(items)) => {
            if let Some(index) = items.iter().position(|item| !item.is_object()) {
                push_unique(
                    failures,
                    format!("invalid_metric:diagnostics[{index}] must be an object"),
                );
            }
        }
        Some(Value::Null) => push_unique(failures, "missing_metric:diagnostics".to_owned()),
        Some(_) => push_unique(failures, "invalid_metric:diagnostics".to_owned()),
    }
}

fn parse_optional_label_count(
    object: &Map<String, Value>,
    context: &mut MetricContext,
) -> Option<f64> {
    for field in ["label_count", "visible_labels"] {
        if let Some(value) = object.get(field) {
            if value.is_null() {
                return None;
            }
            return match value.as_u64() {
                Some(number) => Some(number as f64),
                None => {
                    context.invalid(field);
                    None
                }
            };
        }
    }
    if let Some(value) = object.get("labels") {
        if value.is_null() {
            return None;
        }
        if let Some(number) = value.as_u64() {
            return Some(number as f64);
        }
        if let Some(items) = value.as_array() {
            return Some(items.len() as f64);
        }
        context.invalid("labels");
    }
    None
}

fn parse_optional_simplification(
    object: &Map<String, Value>,
    context: &mut MetricContext,
) -> Option<String> {
    if let Some(value) = object.get("simplification") {
        if value.is_null() {
            return None;
        }
        return match value.as_str() {
            Some(text) if !text.is_empty() => Some(text.to_owned()),
            _ => {
                context.invalid("simplification");
                None
            }
        };
    }
    object
        .get("simplification_reasons")
        .and_then(Value::as_array)
        .map(|items| {
            let reasons = items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>();
            normalize_simplification_reasons(&reasons)
        })
}

fn parse_render_timing(
    value: Option<&Value>,
    context: &mut MetricContext,
) -> BTreeMap<String, f64> {
    let Some(value) = value else {
        return BTreeMap::new();
    };
    if value.is_null() {
        return BTreeMap::new();
    }
    let Some(object) = value.as_object() else {
        context.invalid("render_timing");
        return BTreeMap::new();
    };
    let mut timings = BTreeMap::new();
    for (field, value) in object {
        if value.is_null() {
            continue;
        }
        match value
            .as_f64()
            .filter(|number| number.is_finite() && *number >= 0.0)
        {
            Some(number) => {
                timings.insert(field.clone(), number);
            }
            None => context.invalid(&format!("render_timing.{field}")),
        }
    }
    timings
}

fn normalize_simplification_reasons(reasons: &[String]) -> String {
    if reasons.is_empty() {
        return "none".to_owned();
    }
    reasons
        .iter()
        .map(|reason| match reason.as_str() {
            "OverviewSpatialAggregation" => "overview_spatial_aggregation".to_owned(),
            "OverviewManualFold" => "overview_manual_fold".to_owned(),
            "ReducedNodeOutline" => "reduced_node_outline".to_owned(),
            "ReducedStraightLinks" => "reduced_straight_links".to_owned(),
            "ReducedParallelMerge" => "reduced_parallel_merge".to_owned(),
            "DragExclusion" => "drag_exclusion".to_owned(),
            other => other.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

struct MetricContext {
    prefix: String,
    missing_fields: Vec<String>,
    failures: Vec<String>,
}

impl MetricContext {
    fn new(prefix: &str) -> Self {
        Self {
            prefix: prefix.to_owned(),
            missing_fields: Vec::new(),
            failures: Vec::new(),
        }
    }

    fn scalar(
        &mut self,
        object: &Map<String, Value>,
        field: &str,
        nonnegative: bool,
    ) -> Option<f64> {
        match parse_optional_number(object.get(field), nonnegative) {
            ParsedNumber::Value(number) => Some(number),
            ParsedNumber::Null => {
                self.missing(field);
                None
            }
            ParsedNumber::Invalid => {
                self.invalid(field);
                None
            }
        }
    }

    fn optional_scalar(
        &mut self,
        object: &Map<String, Value>,
        field: &str,
        nonnegative: bool,
    ) -> Option<f64> {
        let value = object.get(field)?;
        if value.is_null() {
            return None;
        }
        match parse_optional_number(Some(value), nonnegative) {
            ParsedNumber::Value(number) => Some(number),
            ParsedNumber::Null => None,
            ParsedNumber::Invalid => {
                self.invalid(field);
                None
            }
        }
    }

    fn nullable_scalar(
        &mut self,
        object: &Map<String, Value>,
        field: &str,
        nonnegative: bool,
    ) -> Option<f64> {
        match parse_optional_number(object.get(field), nonnegative) {
            ParsedNumber::Value(number) => Some(number),
            ParsedNumber::Null => None,
            ParsedNumber::Invalid => {
                self.invalid(field);
                None
            }
        }
    }

    fn count(&mut self, object: &Map<String, Value>, field: &str) -> Option<f64> {
        match object.get(field) {
            Some(value) => match value.as_u64() {
                Some(number) => Some(number as f64),
                None => {
                    self.invalid(field);
                    None
                }
            },
            None => {
                self.missing(field);
                None
            }
        }
    }

    fn optional_count(&mut self, object: &Map<String, Value>, field: &str) -> Option<f64> {
        let value = object.get(field)?;
        if value.is_null() {
            return None;
        }
        match value.as_u64() {
            Some(number) => Some(number as f64),
            None => {
                self.invalid(field);
                None
            }
        }
    }

    fn number_array(&mut self, object: &Map<String, Value>, field: &str) -> Option<Vec<f64>> {
        let Some(value) = object.get(field) else {
            self.missing(field);
            return None;
        };
        if value.is_null() {
            self.missing(field);
            return None;
        }
        self.parse_number_array(value, field)
    }

    fn optional_number_array(
        &mut self,
        object: &Map<String, Value>,
        field: &str,
    ) -> Option<Vec<f64>> {
        let value = object.get(field)?;
        if value.is_null() {
            return None;
        }
        self.parse_number_array(value, field)
    }

    fn parse_number_array(&mut self, value: &Value, field: &str) -> Option<Vec<f64>> {
        let Some(array) = value.as_array() else {
            self.invalid(field);
            return None;
        };
        let mut numbers = Vec::with_capacity(array.len());
        for item in array {
            let Some(number) = item
                .as_f64()
                .filter(|number| number.is_finite() && *number >= 0.0)
            else {
                self.invalid(field);
                return None;
            };
            numbers.push(number);
        }
        Some(numbers)
    }

    fn number_pair(
        &mut self,
        object: &Map<String, Value>,
        field: &str,
        nonnegative: bool,
    ) -> Option<[f64; 2]> {
        match parse_number_pair(object.get(field), nonnegative) {
            Some(pair) => Some(pair),
            None => {
                if object.get(field).is_none() || object.get(field).is_some_and(Value::is_null) {
                    self.missing(field);
                } else {
                    self.invalid(field);
                }
                None
            }
        }
    }

    fn string_array(&mut self, object: &Map<String, Value>, field: &str) -> Option<Vec<String>> {
        let Some(value) = object.get(field) else {
            self.missing(field);
            return None;
        };
        if value.is_null() {
            self.missing(field);
            return None;
        }
        let Some(array) = value.as_array() else {
            self.invalid(field);
            return None;
        };
        let mut strings = Vec::with_capacity(array.len());
        for item in array {
            let Some(text) = item.as_str().filter(|text| !text.is_empty()) else {
                self.invalid(field);
                return None;
            };
            strings.push(text.to_owned());
        }
        Some(strings)
    }

    fn boolean(&mut self, object: &Map<String, Value>, field: &str) -> Option<bool> {
        match object.get(field).and_then(Value::as_bool) {
            Some(value) => Some(value),
            None => {
                if object.get(field).is_some_and(Value::is_null) || object.get(field).is_none() {
                    self.missing(field);
                } else {
                    self.invalid(field);
                }
                None
            }
        }
    }

    fn string(&mut self, object: &Map<String, Value>, field: &str) -> Option<String> {
        match object.get(field).and_then(Value::as_str) {
            Some(value) => Some(value.to_owned()),
            None => {
                if object.get(field).is_some_and(Value::is_null) || object.get(field).is_none() {
                    self.missing(field);
                } else {
                    self.invalid(field);
                }
                None
            }
        }
    }

    fn required_nonempty_string(
        &mut self,
        object: &Map<String, Value>,
        field: &str,
    ) -> Option<String> {
        match self.string(object, field) {
            Some(value) if !value.is_empty() => Some(value),
            Some(_) => {
                self.invalid(field);
                None
            }
            None => None,
        }
    }

    fn missing(&mut self, field: &str) {
        self.missing_fields.push(field.to_owned());
        push_unique(
            &mut self.failures,
            format!("missing_metric:{}.{field}", self.prefix),
        );
    }

    fn invalid(&mut self, field: &str) {
        push_unique(
            &mut self.failures,
            format!("invalid_metric:{}.{field}", self.prefix),
        );
    }

    fn fail(&mut self, reason: &str) {
        push_unique(&mut self.failures, format!("{reason}:{}", self.prefix));
    }
}

enum ParsedNumber {
    Value(f64),
    Null,
    Invalid,
}

fn parse_optional_number(value: Option<&Value>, nonnegative: bool) -> ParsedNumber {
    let Some(value) = value else {
        return ParsedNumber::Null;
    };
    if value.is_null() {
        return ParsedNumber::Null;
    }
    match value.as_f64() {
        Some(number) if number.is_finite() && (!nonnegative || number >= 0.0) => {
            ParsedNumber::Value(number)
        }
        _ => ParsedNumber::Invalid,
    }
}

fn parse_number_pair(value: Option<&Value>, nonnegative: bool) -> Option<[f64; 2]> {
    let array = value?.as_array()?;
    if array.len() != 2 {
        return None;
    }
    let first = array[0]
        .as_f64()
        .filter(|number| number.is_finite() && (!nonnegative || *number >= 0.0))?;
    let second = array[1]
        .as_f64()
        .filter(|number| number.is_finite() && (!nonnegative || *number >= 0.0))?;
    Some([first, second])
}

fn pair_close(actual: [f64; 2], expected: [f64; 2], tolerance: f64) -> bool {
    (actual[0] - expected[0]).abs() <= tolerance && (actual[1] - expected[1]).abs() <= tolerance
}

fn required_string<'a>(object: &'a Map<String, Value>, field: &str) -> Result<&'a str, String> {
    object
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{field} must be a string"))
}

fn required_u64(object: &Map<String, Value>, field: &str) -> Result<u64, String> {
    object
        .get(field)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{field} must be an unsigned integer"))
}

fn push_unique(values: &mut Vec<String>, value: String) {
    if !values.contains(&value) {
        values.push(value);
    }
}

fn raw_excerpt(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut excerpt = text.chars().take(200).collect::<String>();
    if text.chars().count() > 200 {
        excerpt.push('…');
    }
    excerpt
}

struct StrictJsonValue(Value);

impl<'de> Deserialize<'de> for StrictJsonValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(StrictJsonVisitor)
    }
}

struct StrictJsonVisitor;

impl<'de> Visitor<'de> for StrictJsonVisitor {
    type Value = StrictJsonValue;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a finite JSON value without duplicate object keys")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
        Ok(StrictJsonValue(Value::Bool(value)))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
        Ok(StrictJsonValue(Value::Number(value.into())))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
        Ok(StrictJsonValue(Value::Number(value.into())))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        let number = serde_json::Number::from_f64(value)
            .ok_or_else(|| E::custom("non-finite JSON number"))?;
        Ok(StrictJsonValue(Value::Number(number)))
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E> {
        Ok(StrictJsonValue(Value::String(value.to_owned())))
    }

    fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
        Ok(StrictJsonValue(Value::String(value)))
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(StrictJsonValue(Value::Null))
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(StrictJsonValue(Value::Null))
    }

    fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut values = Vec::with_capacity(sequence.size_hint().unwrap_or(0));
        while let Some(value) = sequence.next_element::<StrictJsonValue>()? {
            values.push(value.0);
        }
        Ok(StrictJsonValue(Value::Array(values)))
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut values = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if values.contains_key(&key) {
                return Err(de::Error::custom(format!("duplicate object key {key:?}")));
            }
            let value = map.next_value::<StrictJsonValue>()?;
            values.insert(key, value.0);
        }
        Ok(StrictJsonValue(Value::Object(values)))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        checked_f64_to_u64, duration_within_tolerance, expected_track_timing, parse_jsonl,
        parse_strict_json_bytes, validate_record, JsonlEntry, RecordExpectation, MAX_TRACK_SECONDS,
        PRESENTATION_PROXY, STANDARD_TRACKS, STARTUP_PHASES,
    };
    use serde_json::{json, Value};

    fn valid_record(round: usize) -> Value {
        let tracks = STANDARD_TRACKS
            .iter()
            .map(|name| {
                let moved = match *name {
                    "node_drag" => 1,
                    "group_drag" => 100,
                    _ => 0,
                };
                json!({
                    "name": name,
                    "duration_ms": 15000.0,
                    "samples_expected": 901,
                    "inputs_total": 901,
                    "inputs_valid": 900,
                    "inputs_no_change": 1,
                    "inputs_merged": 899,
                    "inputs_unresponsive": 0,
                    "timeout_limit_ms": 5000.0,
                    "input_timeout_limit_ms": 2000.0,
                    "input_timeout_count": 0,
                    "frame_timeout_count": 0,
                    "frame_observed_ms": [16.0],
                    "frame_intervals_ms": [],
                    "input_latencies_ms": [20.0],
                    "effective_frame_count": 1,
                    "clear_recovery_ms": 100.0,
                    "clear_timed_out": false,
                    "hit_ok": true,
                    "moved_members": moved,
                    "planned_members": moved,
                    "final_zoom": 1.0,
                    "cache_hits_delta": 4,
                    "cache_misses_delta": 1,
                    "cache_bytes_delta": 512,
                    "cache_bytes_start": 4096,
                    "cache_bytes_end": 4608,
                    "tile_rasters": 1,
                    "tile_raster_ms_total": 2.5,
                    "tile_raster_ms_p95": 2.5,
                    "dirty_tile_ratio_peak": 0.25,
                    "simplification": "none",
                    "label_count": 12,
                    "initial_projection": {
                        "detail_level": "Overview",
                        "simplification_reasons": ["OverviewSpatialAggregation"],
                        "zoom": 0.25,
                        "dpi_scale": 2.0,
                        "logical_width": 904.0,
                        "logical_height": 820.0,
                        "filtered_real_nodes": 3000,
                        "filtered_real_links": 9000,
                        "visible_real_nodes": 0,
                        "visible_real_links": 0,
                        "visible_representations": 10,
                        "visible_aggregates": 10,
                        "visible_aggregate_members": 3000,
                        "visible_aggregate_edges": 20,
                        "visible_draw_links": 20,
                        "visible_tiles": 4,
                        "drag_excluded_nodes": 0,
                        "label_count": 12
                    },
                    "final_projection": {
                        "detail_level": "Detailed",
                        "simplification_reasons": [],
                        "zoom": 1.0,
                        "dpi_scale": 2.0,
                        "logical_width": 904.0,
                        "logical_height": 820.0,
                        "filtered_real_nodes": 3000,
                        "filtered_real_links": 9000,
                        "visible_real_nodes": 100,
                        "visible_real_links": 150,
                        "visible_representations": 100,
                        "visible_aggregates": 0,
                        "visible_aggregate_members": 0,
                        "visible_aggregate_edges": 0,
                        "visible_draw_links": 150,
                        "visible_tiles": 4,
                        "drag_excluded_nodes": 0,
                        "label_count": 25
                    },
                    "render_timing": {
                        "image_conversion_ms": 0.25,
                        "window_composite_ms": 0.5,
                        "whole_window_copy_ms": 0.75
                    }
                })
            })
            .collect::<Vec<_>>();
        let mut phases = serde_json::Map::new();
        for phase in STARTUP_PHASES {
            phases.insert(phase.to_owned(), json!(1.0));
        }
        json!({
            "schema_version": "m0-bench-1",
            "mode": "cold",
            "set": "D3",
            "round_index": round,
            "round_started_unix_ms": 1000,
            "round_finished_unix_ms": 2000,
            "fixture_path": "/tmp/D3.topo.json",
            "fixture_sha256": "abc123",
            "window": {
                "content_logical_px": [1440.0, 900.0],
                "content_physical_px": [2880, 1800],
                "scale_factor": 2.0,
                "canvas_logical_px": [904.0, 820.0]
            },
            "presentation_proxy": PRESENTATION_PROXY,
            "startup": {
                "open_command_to_first_interactive_ms": 12.5,
                "phases_ms": phases,
                "probe": {
                    "pointer_logical": [452.0, 410.0],
                    "expected_node_id": "n00001",
                    "hit_kind": "aggregate",
                    "hit_sample_ids": ["n00001"],
                    "member_count": 1,
                    "contains_expected": true,
                    "hit_ok": true
                },
                "projection": {
                    "detail_level": "spatial_aggregate",
                    "true_nodes": 3000,
                    "true_links": 9000,
                    "visible_nodes": 0,
                    "visible_aggregates": 10,
                    "aggregate_members": 3000,
                    "visible_links": 0,
                    "aggregate_links": 20,
                    "visible_tiles": 4,
                    "cache_bytes": 4096,
                    "label_count": 12
                }
            },
            "tracks": tracks,
            "diagnostics": []
        })
    }

    fn expectation(tracks: &[String]) -> RecordExpectation<'_> {
        RecordExpectation {
            set: "D3",
            mode: "cold",
            fixture_sha256: "abc123",
            tracks,
            seconds: 15.0,
            expected_round_index: Some(0),
        }
    }

    fn standard_tracks() -> Vec<String> {
        STANDARD_TRACKS
            .iter()
            .map(|track| (*track).to_owned())
            .collect()
    }

    #[test]
    fn validates_complete_record_and_preserves_extra_fields() {
        let tracks = standard_tracks();
        let mut value = valid_record(0);
        value["extra"] = json!({"preserved": true});
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert!(record.failures.is_empty(), "{:?}", record.failures);
        assert_eq!(record.value["extra"]["preserved"], true);
        assert_eq!(record.tracks["pan"].cache_hits_delta, Some(4.0));
        assert_eq!(
            record.tracks["pan"].frame_observed_ms.as_deref(),
            Some(&[16.0][..])
        );
        assert_eq!(
            record
                .startup
                .projection
                .as_ref()
                .unwrap()
                .aggregate_members,
            Some(3000.0)
        );
    }

    #[test]
    fn rejects_fixture_hash_mismatch() {
        let tracks = standard_tracks();
        let mut value = valid_record(0);
        value["fixture_sha256"] = json!("wrong");
        let error = validate_record(value, &expectation(&tracks)).unwrap_err();
        assert!(error.contains("fixture_sha256 mismatch"));
    }

    #[test]
    fn rejects_missing_requested_track() {
        let tracks = vec!["pan".to_owned(), "zoom".to_owned()];
        let mut value = valid_record(0);
        value["tracks"]
            .as_array_mut()
            .unwrap()
            .retain(|track| track["name"] != "zoom");
        let error = validate_record(value, &expectation(&tracks)).unwrap_err();
        assert!(error.contains("missing requested track \"zoom\""));
    }

    #[test]
    fn rejects_invalid_window_and_missing_contract_sections() {
        let tracks = standard_tracks();
        let mut value = valid_record(0);
        value["window"]["content_physical_px"] = json!([100, 100]);
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert!(record
            .failures
            .iter()
            .any(|reason| reason.starts_with("window_physical_scale_mismatch")));

        let mut value = valid_record(0);
        value.as_object_mut().unwrap().remove("window");
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert!(record
            .failures
            .iter()
            .any(|reason| reason == "missing_metric:window"));

        let mut value = valid_record(0);
        value["startup"]["phases_ms"]
            .as_object_mut()
            .unwrap()
            .remove("layout");
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert!(record
            .failures
            .iter()
            .any(|reason| reason == "missing_metric:startup.phases_ms.layout"));

        let mut value = valid_record(0);
        value.as_object_mut().unwrap().remove("diagnostics");
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert!(record
            .failures
            .iter()
            .any(|reason| reason == "missing_metric:diagnostics"));
    }

    #[test]
    fn rejects_forged_probe_and_all_zero_projection() {
        let tracks = standard_tracks();
        let mut value = valid_record(0);
        value["startup"]["probe"]["hit_ok"] = json!(true);
        value["startup"]["probe"]["contains_expected"] = json!(false);
        value["startup"]["probe"]["hit_sample_ids"] = json!([]);
        value["startup"]["probe"]["member_count"] = json!(0);
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert!(record
            .failures
            .iter()
            .any(|reason| reason == "probe_hit_inconsistent:startup.probe"));
        assert!(record
            .failures
            .iter()
            .any(|reason| reason == "probe_failed:startup.probe"));

        let mut value = valid_record(0);
        for field in [
            "true_nodes",
            "true_links",
            "visible_nodes",
            "visible_aggregates",
            "aggregate_members",
            "visible_links",
            "aggregate_links",
            "visible_tiles",
            "cache_bytes",
        ] {
            value["startup"]["projection"][field] = json!(0);
        }
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert!(record
            .failures
            .iter()
            .any(|reason| reason.contains("projection_empty_scene")));
        assert!(record
            .failures
            .iter()
            .any(|reason| reason.contains("projection_no_visible_nodes")));
    }

    #[test]
    fn rejects_empty_frame_arrays_and_bad_input_accounting() {
        let tracks = standard_tracks();
        let mut value = valid_record(0);
        value["tracks"][0]["frame_observed_ms"] = json!([]);
        value["tracks"][0]["frame_intervals_ms"] = json!([]);
        value["tracks"][0]["input_latencies_ms"] = json!([]);
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert!(record
            .failures
            .iter()
            .any(|reason| reason.contains("frame_observed_count_mismatch")));
        assert!(record
            .failures
            .iter()
            .any(|reason| reason.contains("input_latency_count_mismatch")));

        let mut value = valid_record(0);
        value["tracks"][0]["inputs_valid"] = json!(899);
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert!(record
            .failures
            .iter()
            .any(|reason| reason.contains("input_count_mismatch")));
        assert!(record
            .failures
            .iter()
            .any(|reason| reason.contains("input_frame_accounting_mismatch")));
    }

    #[test]
    fn rejects_missing_metric_and_missing_track_projection_fields() {
        let tracks = vec!["pan".to_owned()];
        let mut value = valid_record(0);
        value["tracks"][0]
            .as_object_mut()
            .unwrap()
            .remove("clear_recovery_ms");
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert_eq!(record.tracks["pan"].clear_recovery_ms, None);
        assert!(record
            .failures
            .iter()
            .any(|reason| reason == "missing_metric:pan.clear_recovery_ms"));

        let mut value = valid_record(0);
        value["tracks"][0]["final_projection"]
            .as_object_mut()
            .unwrap()
            .remove("visible_aggregate_members");
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert!(record.failures.iter().any(|reason| {
            reason == "missing_metric:pan.final_projection.visible_aggregate_members"
        }));
    }

    #[test]
    fn duration_tolerance_is_explicit_and_mismatch_is_a_protocol_failure() {
        assert!(duration_within_tolerance(100.0, 100.0));
        assert!(duration_within_tolerance(50.0, 100.0));
        assert!(duration_within_tolerance(150.0, 100.0));
        assert!(!duration_within_tolerance(1.0, 100.0));
        assert!(!duration_within_tolerance(151.0, 100.0));
        assert!(duration_within_tolerance(15_150.0, 15_000.0));
        assert!(!duration_within_tolerance(15_151.0, 15_000.0));

        let tracks = standard_tracks();
        let mut value = valid_record(0);
        value["tracks"][0]["duration_ms"] = json!(1.0);
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert!(record
            .failures
            .iter()
            .any(|reason| reason == "duration_mismatch:pan"));

        let mut value = valid_record(0);
        value["tracks"][0]["samples_expected"] = json!(900);
        let record = validate_record(value, &expectation(&tracks)).unwrap();
        assert!(record
            .failures
            .iter()
            .any(|reason| reason == "samples_expected_mismatch:pan"));
    }

    #[test]
    fn requested_seconds_bounds_and_checked_sample_conversion_reject_overflow() {
        let fractional = expected_track_timing(0.1).unwrap();
        assert_eq!(fractional.duration_ms, 100.0);
        assert_eq!(fractional.samples_expected, 7);

        let maximum = expected_track_timing(MAX_TRACK_SECONDS).unwrap();
        assert_eq!(maximum.duration_ms, 600_000.0);
        assert_eq!(maximum.samples_expected, 36_001);
        assert_eq!(checked_f64_to_u64(36_000.0), Some(36_000));
        assert_eq!(checked_f64_to_u64(18_446_744_073_709_551_616.0), None);
        assert_eq!(checked_f64_to_u64(1.5), None);

        for invalid in [
            0.0,
            -0.1,
            MAX_TRACK_SECONDS + 0.001,
            f64::NAN,
            f64::INFINITY,
            f64::MAX,
        ] {
            assert!(
                expected_track_timing(invalid).is_err(),
                "seconds {invalid} should be rejected"
            );
        }

        let tracks = standard_tracks();
        let mut invalid_expectation = expectation(&tracks);
        invalid_expectation.seconds = f64::MAX;
        let error = validate_record(valid_record(0), &invalid_expectation).unwrap_err();
        assert!(error.contains("requested seconds"));
    }

    #[test]
    fn strict_json_parser_rejects_duplicate_keys_trailing_data_bom_nonfinite_and_bad_utf8() {
        let duplicate = parse_strict_json_bytes(br#"{"hit_ok":false,"hit_ok":true}"#).unwrap_err();
        assert!(duplicate.contains("duplicate object key"));
        let trailing = parse_strict_json_bytes(br#"{"ok":true} {"extra":1}"#).unwrap_err();
        assert!(trailing.contains("trailing data"));
        let bom = parse_strict_json_bytes(b"\xEF\xBB\xBF{\"ok\":true}").unwrap_err();
        assert!(bom.contains("BOM"));
        let nonfinite = parse_strict_json_bytes(br#"{"x":1e400}"#).unwrap_err();
        assert!(nonfinite.contains("number out of range") || nonfinite.contains("invalid JSON"));
        let invalid_utf8 = parse_strict_json_bytes(b"{\"x\":\"\xFF\"}").unwrap_err();
        assert!(invalid_utf8.contains("invalid UTF-8"));
    }

    #[test]
    fn jsonl_parser_keeps_empty_corrupt_and_incomplete_lines() {
        let parsed = parse_jsonl(b"{\"round_index\":0}\n\nnot-json\n{\"round_index\":2}");
        assert_eq!(parsed.entries.len(), 3);
        assert!(matches!(
            parsed.entries[0],
            JsonlEntry::Complete { line_number: 1, .. }
        ));
        assert!(matches!(
            &parsed.entries[1],
            JsonlEntry::Invalid { line_number: 2, error, .. }
                if error.contains("empty JSONL line")
        ));
        assert!(matches!(
            &parsed.entries[2],
            JsonlEntry::Invalid { line_number: 3, error, .. }
                if error.contains("invalid JSON")
        ));
        let tail = parsed.incomplete_tail.unwrap();
        assert_eq!(tail.line_number, 4);
        assert!(tail.error.contains("missing newline"));
    }
}
