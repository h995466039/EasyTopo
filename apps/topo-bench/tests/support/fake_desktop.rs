use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{self, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PRESENTATION_PROXY: &str =
    "iced_frame_observed_after_draw_and_present_call; not platform scanout";

fn main() {
    process::exit(run());
}

fn run() -> i32 {
    let arguments = env::args().skip(1).collect::<Vec<_>>();
    if let Err(error) = log_arguments(&arguments) {
        eprintln!("fake desktop argument log error: {error}");
        return 2;
    }
    let options = match parse_options(&arguments) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("fake desktop argument error: {error}");
            return 2;
        }
    };
    let scenario = env::var("FAKE_SCENARIO").unwrap_or_else(|_| "ok".to_owned());
    let sleep_ms = env::var("FAKE_SLEEP_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(120);
    let fixture_sha = env::var("FAKE_FIXTURE_SHA").unwrap_or_else(|_| "missing".to_owned());

    if scenario == "hang" {
        let mut descendant = spawn_descendant();
        if let Ok(mut file) = File::create(&options.output) {
            let _ = file.write_all(b"{\"partial\":true");
            let _ = file.flush();
        }
        std::thread::sleep(Duration::from_secs(60));
        stop_descendant(&mut descendant);
        return 0;
    }

    let mode_is_warm = options.mode == "warm";
    let runs = if mode_is_warm { options.runs } else { 1 };
    let mut output_file = match File::create(&options.output) {
        Ok(file) => file,
        Err(error) => {
            eprintln!("fake desktop cannot create output: {error}");
            return 3;
        }
    };

    if scenario == "warm_bad_lines_hang" {
        let mut descendant = spawn_descendant();
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until {
            if output_file
                .write_all(b"\n{\"partial\":\n{bad-json\n")
                .and_then(|()| output_file.flush())
                .is_err()
            {
                stop_descendant(&mut descendant);
                return 4;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        std::thread::sleep(Duration::from_secs(60));
        stop_descendant(&mut descendant);
        return 0;
    }

    for run_offset in 0..runs {
        let round_index = options.round_index + run_offset;
        let record_round = if scenario == "warm_duplicate_round" {
            0
        } else {
            round_index
        };
        let mut descendant = spawn_descendant();
        let started = unix_now_ms();
        std::thread::sleep(Duration::from_millis(sleep_ms));
        let finished = unix_now_ms();

        if scenario == "warm_incomplete" && run_offset == 1 {
            let _ = output_file.write_all(b"{\"schema_version\":\"m0-bench-1\"");
            let _ = output_file.flush();
            stop_descendant(&mut descendant);
            return 0;
        }
        if scenario == "warm_nonzero" && run_offset == 1 {
            stop_descendant(&mut descendant);
            return 7;
        }
        if scenario == "corrupt" {
            let _ = output_file.write_all(b"{not-json\n");
            let _ = output_file.flush();
            stop_descendant(&mut descendant);
            return 0;
        }
        if scenario == "incomplete" {
            let _ = output_file.write_all(b"{\"schema_version\":");
            let _ = output_file.flush();
            stop_descendant(&mut descendant);
            return 0;
        }

        let mut record = build_record(
            &options,
            &scenario,
            &fixture_sha,
            record_round,
            started,
            finished,
        );
        if scenario == "duplicate_key" {
            record = record.replacen(
                "\"hit_ok\":true",
                "\"hit_ok\":false,\"hit_ok\":true",
                1,
            );
        }
        if scenario == "trailing_data" {
            record.push_str(" trailing");
        }
        if let Err(error) = writeln!(output_file, "{record}").and_then(|()| output_file.flush()) {
            eprintln!("fake desktop cannot write record: {error}");
            stop_descendant(&mut descendant);
            return 4;
        }
        stop_descendant(&mut descendant);
        if scenario == "warm_nonzero" {
            return 7;
        }
    }

    if scenario == "nonzero" {
        7
    } else {
        0
    }
}

struct Options {
    file: String,
    mode: String,
    runs: usize,
    round_index: usize,
    set: String,
    output: PathBuf,
    tracks: Vec<String>,
    seconds: f64,
    capture_dir: Option<String>,
}

fn parse_options(arguments: &[String]) -> Result<Options, String> {
    let mut file = None;
    let mut mode = None;
    let mut runs = None;
    let mut round_index = None;
    let mut set = None;
    let mut output = None;
    let mut tracks = None;
    let mut seconds = None;
    let mut capture_dir = None;
    let mut index = 0;
    while index < arguments.len() {
        let flag = arguments[index].as_str();
        let value = arguments
            .get(index + 1)
            .ok_or_else(|| format!("{flag} requires a value"))?;
        match flag {
            "--file" => file = Some(value.clone()),
            "--bench-mode" => mode = Some(value.clone()),
            "--bench-runs" => {
                runs = Some(
                    value
                        .parse()
                        .map_err(|_| format!("invalid --bench-runs {value:?}"))?,
                );
            }
            "--bench-round-index" => {
                round_index = Some(
                    value
                        .parse()
                        .map_err(|_| format!("invalid --bench-round-index {value:?}"))?,
                );
            }
            "--bench-set" => set = Some(value.clone()),
            "--bench-output" => output = Some(PathBuf::from(value)),
            "--bench-tracks" => {
                tracks = Some(value.split(',').map(str::to_owned).collect::<Vec<_>>());
            }
            "--bench-seconds" => {
                seconds = Some(
                    value
                        .parse()
                        .map_err(|_| format!("invalid --bench-seconds {value:?}"))?,
                );
            }
            "--bench-capture-dir" => capture_dir = Some(value.clone()),
            other => return Err(format!("unknown argument {other:?}")),
        }
        index += 2;
    }
    Ok(Options {
        file: file.ok_or("missing --file")?,
        mode: mode.ok_or("missing --bench-mode")?,
        runs: runs.ok_or("missing --bench-runs")?,
        round_index: round_index.ok_or("missing --bench-round-index")?,
        set: set.ok_or("missing --bench-set")?,
        output: output.ok_or("missing --bench-output")?,
        tracks: tracks.ok_or("missing --bench-tracks")?,
        seconds: seconds.ok_or("missing --bench-seconds")?,
        capture_dir,
    })
}

fn build_record(
    options: &Options,
    scenario: &str,
    fixture_sha: &str,
    round_index: usize,
    started: u64,
    finished: u64,
) -> String {
    let samples_expected = (options.seconds * 60.0).round().max(0.0) as u64 + 1;
    let mut tracks = Vec::new();
    for (track_offset, track) in options.tracks.iter().enumerate() {
        if scenario == "missing_track" && track == "zoom" {
            continue;
        }
        tracks.push(build_track_json(
            options,
            scenario,
            track,
            track_offset,
            round_index,
            samples_expected,
        ));
    }

    let hash = if scenario == "bad_hash" {
        "0000000000000000000000000000000000000000000000000000000000000000"
    } else {
        fixture_sha
    };
    let capture = options.capture_dir.as_ref().map_or_else(String::new, |path| {
        format!(",\"capture_dir\":\"{}\"", json_escape(path))
    });
    let diagnostics = if scenario == "missing_diagnostics" {
        String::new()
    } else {
        ",\"diagnostics\":[]".to_owned()
    };
    let physical_x = if scenario == "bad_window" { 1000 } else { 2880 };
    let physical_y = if scenario == "bad_window" { 1000 } else { 1800 };

    format!(
        concat!(
            "{{",
            "\"schema_version\":\"m0-bench-1\",",
            "\"mode\":\"{}\",",
            "\"set\":\"{}\",",
            "\"round_index\":{},",
            "\"round_started_unix_ms\":{},",
            "\"round_finished_unix_ms\":{},",
            "\"fixture_path\":\"{}\",",
            "\"fixture_sha256\":\"{}\",",
            "\"window\":{{\"content_logical_px\":[1440.0,900.0],",
            "\"content_physical_px\":[{},{}],",
            "\"scale_factor\":2.0,",
            "\"canvas_logical_px\":[904.0,820.0]}},",
            "\"presentation_proxy\":\"{}\",",
            "\"startup\":{{",
            "\"open_command_to_first_interactive_ms\":{:.2},",
            "\"phases_ms\":{},",
            "\"probe\":{},",
            "\"projection\":{}",
            "}},",
            "\"tracks\":[{}]{}",
            "{}",
            "}}"
        ),
        json_escape(&options.mode),
        json_escape(&options.set),
        round_index,
        started,
        finished,
        json_escape(&options.file),
        hash,
        physical_x,
        physical_y,
        PRESENTATION_PROXY,
        12.5 + round_index as f64,
        build_phases_json(scenario),
        build_probe_json(scenario),
        build_startup_projection_json(scenario),
        tracks.join(","),
        capture,
        diagnostics,
    )
}

fn build_phases_json(scenario: &str) -> String {
    let mut phases = vec![
        "\"read\":1.0",
        "\"validate\":2.0",
        "\"layout\":3.0",
        "\"scene_build\":4.0",
        "\"first_projection\":5.0",
        "\"first_tiles\":6.0",
        "\"first_draw_and_submit_proxy\":7.0",
        "\"probe_click_to_frame_proxy\":8.0",
    ];
    if scenario == "missing_phase" {
        phases.retain(|phase| !phase.starts_with("\"layout\""));
    }
    format!("{{{}}}", phases.join(","))
}

fn build_probe_json(scenario: &str) -> String {
    if scenario == "forged_hit_ok" {
        return concat!(
            "{",
            "\"pointer_logical\":[452.0,410.0],",
            "\"expected_node_id\":\"n00001\",",
            "\"hit_kind\":\"none\",",
            "\"hit_sample_ids\":[],",
            "\"member_count\":0,",
            "\"contains_expected\":false,",
            "\"hit_ok\":true",
            "}"
        )
        .to_owned();
    }
    if scenario == "missing_probe_field" {
        return concat!(
            "{",
            "\"pointer_logical\":[452.0,410.0],",
            "\"expected_node_id\":\"n00001\",",
            "\"hit_kind\":\"aggregate\",",
            "\"hit_sample_ids\":[\"n00001\"],",
            "\"contains_expected\":true,",
            "\"hit_ok\":true",
            "}"
        )
        .to_owned();
    }
    concat!(
        "{",
        "\"pointer_logical\":[452.0,410.0],",
        "\"expected_node_id\":\"n00001\",",
        "\"hit_kind\":\"aggregate\",",
        "\"hit_sample_ids\":[\"n00001\"],",
        "\"member_count\":1,",
        "\"contains_expected\":true,",
        "\"hit_ok\":true",
        "}"
    )
    .to_owned()
}

fn build_startup_projection_json(scenario: &str) -> String {
    let zero = scenario == "empty_projection";
    let detail = if zero { "unknown" } else { "spatial_aggregate" };
    let true_nodes = if zero { 0 } else { 3000 };
    let true_links = if zero { 0 } else { 9000 };
    let visible_aggregates = if zero { 0 } else { 10 };
    let aggregate_members = if zero { 0 } else { 3000 };
    let aggregate_links = if zero { 0 } else { 20 };
    let visible_tiles = if zero { 0 } else { 4 };
    let cache_bytes = if zero { 0 } else { 4096 };
    let label_count = if zero { 0 } else { 12 };
    let aggregate_members_field = if scenario == "missing_projection_count" {
        String::new()
    } else {
        format!("\"aggregate_members\":{aggregate_members},")
    };
    format!(
        concat!(
            "{{",
            "\"detail_level\":\"{}\",",
            "\"true_nodes\":{},",
            "\"true_links\":{},",
            "\"visible_nodes\":0,",
            "\"visible_aggregates\":{},",
            "{}",
            "\"visible_links\":0,",
            "\"aggregate_links\":{},",
            "\"visible_tiles\":{},",
            "\"cache_bytes\":{},",
            "\"label_count\":{}",
            "}}"
        ),
        detail,
        true_nodes,
        true_links,
        visible_aggregates,
        aggregate_members_field,
        aggregate_links,
        visible_tiles,
        cache_bytes,
        label_count,
    )
}

fn build_track_json(
    options: &Options,
    scenario: &str,
    track: &str,
    track_offset: usize,
    round_index: usize,
    samples_expected: u64,
) -> String {
    let track_timeout = scenario == "track_timeout" && track == "pan";
    let missing_metric = scenario == "missing_metric" && track == "pan";
    let track_hit_false = scenario == "track_hit_false" && track == "pan";
    let duration_ms = if scenario == "duration_mismatch" {
        1.0
    } else {
        options.seconds * 1000.0
    };
    let no_change = u64::from(samples_expected > 1);
    let valid = samples_expected - no_change;
    let unresponsive = u64::from(track_timeout);
    let merged = if !track_timeout && valid >= 2 { 1 } else { 0 };
    let effective = valid - merged - unresponsive;
    let round = round_index as f64;
    let offset = track_offset as f64;

    let frame_observed = if scenario == "empty_frames" {
        Vec::new()
    } else {
        (0..effective)
            .map(|index| 16.0 + index as f64 * 16.0 + round)
            .collect::<Vec<_>>()
    };
    let frame_intervals = if scenario == "empty_frames" {
        Vec::new()
    } else {
        (0..effective.saturating_sub(1))
            .map(|index| 16.0 + index as f64 + offset)
            .collect::<Vec<_>>()
    };
    let input_latencies = if scenario == "empty_frames" {
        Vec::new()
    } else {
        (0..effective)
            .map(|index| 20.0 + index as f64 + offset)
            .collect::<Vec<_>>()
    };

    let clear_fields = if track_timeout {
        "\"clear_recovery_ms\":null,\"clear_timed_out\":true,".to_owned()
    } else if missing_metric {
        "\"clear_timed_out\":false,".to_owned()
    } else {
        format!(
            "\"clear_recovery_ms\":{:.2},\"clear_timed_out\":false,",
            100.0 + round * 2.0 + offset
        )
    };
    let moved_members = match track {
        "node_drag" => 1,
        "group_drag" => 100,
        _ => 0,
    };
    let hit_ok = !track_hit_false;

    format!(
        concat!(
            "{{",
            "\"name\":\"{}\",",
            "\"duration_ms\":{:.2},",
            "\"samples_expected\":{},",
            "\"inputs_total\":{},",
            "\"inputs_valid\":{},",
            "\"inputs_no_change\":{},",
            "\"inputs_merged\":{},",
            "\"inputs_unresponsive\":{},",
            "\"timeout_limit_ms\":5000.0,",
            "\"input_timeout_limit_ms\":2000.0,",
            "\"input_timeout_count\":0,",
            "\"frame_timeout_count\":0,",
            "\"frame_observed_ms\":[{}],",
            "\"frame_intervals_ms\":[{}],",
            "\"input_latencies_ms\":[{}],",
            "\"effective_frame_count\":{},",
            "{}",
            "\"hit_ok\":{},",
            "\"moved_members\":{},",
            "\"planned_members\":{},",
            "\"final_zoom\":1.0,",
            "\"cache_hits_delta\":{},",
            "\"cache_misses_delta\":2,",
            "\"cache_bytes_delta\":512,",
            "\"cache_bytes_start\":4096,",
            "\"cache_bytes_end\":4608,",
            "\"tile_rasters\":3,",
            "\"tile_raster_ms_total\":4.5,",
            "\"tile_raster_ms_p95\":2.0,",
            "\"dirty_tile_ratio_peak\":0.25,",
            "\"simplification\":\"none\",",
            "\"label_count\":{},",
            "\"initial_projection\":{},",
            "\"final_projection\":{},",
            "\"render_timing\":{{\"image_conversion_ms\":{:.2},",
            "\"window_composite_ms\":{:.2},",
            "\"whole_window_copy_ms\":{:.2}}}",
            "}}"
        ),
        json_escape(track),
        duration_ms,
        samples_expected,
        samples_expected,
        valid,
        no_change,
        merged,
        unresponsive,
        format_f64_array(&frame_observed),
        format_f64_array(&frame_intervals),
        format_f64_array(&input_latencies),
        effective,
        clear_fields,
        hit_ok,
        moved_members,
        moved_members,
        10 + round_index,
        25 + round_index,
        build_track_projection_json(scenario, false),
        build_track_projection_json(scenario, true),
        0.25 + round,
        0.5 + round,
        0.75 + round,
    )
}

fn build_track_projection_json(scenario: &str, final_phase: bool) -> String {
    let zero = scenario == "empty_projection";
    if zero {
        return concat!(
            "{",
            "\"snapshot_digest\":0,\"snapshot_generation\":0,",
            "\"scene_generation\":0,\"position_generation\":0,",
            "\"layout_generation\":0,\"view_generation\":0,",
            "\"projection_sequence\":0,",
            "\"detail_level\":\"unknown\",",
            "\"simplification_reasons\":[],",
            "\"zoom\":0.0,\"dpi_scale\":0.0,",
            "\"logical_width\":0.0,\"logical_height\":0.0,",
            "\"content_origin_px\":[0,0],",
            "\"visible_tiles\":0,",
            "\"filtered_real_nodes\":0,\"filtered_real_links\":0,",
            "\"visible_real_nodes\":0,\"visible_real_links\":0,",
            "\"visible_representations\":0,\"visible_aggregates\":0,",
            "\"visible_aggregate_members\":0,\"visible_aggregate_edges\":0,",
            "\"visible_draw_links\":0,",
            "\"aggregate_grid_tier\":null,\"aggregate_grid_world\":null,",
            "\"drag_excluded_nodes\":0,\"label_count\":0",
            "}"
        )
        .to_owned();
    }
    if final_phase {
        concat!(
            "{",
            "\"snapshot_digest\":1,\"snapshot_generation\":1,",
            "\"scene_generation\":1,\"position_generation\":1,",
            "\"layout_generation\":1,\"view_generation\":1,",
            "\"projection_sequence\":1,",
            "\"detail_level\":\"Detailed\",",
            "\"simplification_reasons\":[],",
            "\"zoom\":1.0,\"dpi_scale\":2.0,",
            "\"logical_width\":904.0,\"logical_height\":820.0,",
            "\"content_origin_px\":[0,0],",
            "\"visible_tiles\":4,",
            "\"filtered_real_nodes\":3000,\"filtered_real_links\":9000,",
            "\"visible_real_nodes\":100,\"visible_real_links\":150,",
            "\"visible_representations\":100,\"visible_aggregates\":0,",
            "\"visible_aggregate_members\":0,\"visible_aggregate_edges\":0,",
            "\"visible_draw_links\":150,",
            "\"aggregate_grid_tier\":null,\"aggregate_grid_world\":null,",
            "\"drag_excluded_nodes\":0,\"label_count\":25",
            "}"
        )
        .to_owned()
    } else {
        concat!(
            "{",
            "\"snapshot_digest\":1,\"snapshot_generation\":1,",
            "\"scene_generation\":1,\"position_generation\":1,",
            "\"layout_generation\":1,\"view_generation\":1,",
            "\"projection_sequence\":0,",
            "\"detail_level\":\"Overview\",",
            "\"simplification_reasons\":[\"OverviewSpatialAggregation\"],",
            "\"zoom\":0.25,\"dpi_scale\":2.0,",
            "\"logical_width\":904.0,\"logical_height\":820.0,",
            "\"content_origin_px\":[0,0],",
            "\"visible_tiles\":4,",
            "\"filtered_real_nodes\":3000,\"filtered_real_links\":9000,",
            "\"visible_real_nodes\":0,\"visible_real_links\":0,",
            "\"visible_representations\":10,\"visible_aggregates\":10,",
            "\"visible_aggregate_members\":3000,\"visible_aggregate_edges\":20,",
            "\"visible_draw_links\":20,",
            "\"aggregate_grid_tier\":0,\"aggregate_grid_world\":512.0,",
            "\"drag_excluded_nodes\":0,\"label_count\":12",
            "}"
        )
        .to_owned()
    }
}

fn format_f64_array(values: &[f64]) -> String {
    values
        .iter()
        .map(|value| format!("{value:.2}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn log_arguments(arguments: &[String]) -> io::Result<()> {
    let Some(path) = env::var_os("FAKE_ARGS_LOG").map(PathBuf::from) else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "--- invocation ---")?;
    for argument in arguments {
        writeln!(file, "{argument}")?;
    }
    file.flush()
}

fn spawn_descendant() -> Option<std::process::Child> {
    Command::new("/bin/sleep")
        .arg("2")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

fn stop_descendant(child: &mut Option<std::process::Child>) {
    if let Some(mut child) = child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as u64)
}

fn json_escape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            character if character.is_control() => {
                output.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => output.push(character),
        }
    }
    output
}
