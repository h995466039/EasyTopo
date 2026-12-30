use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::ffi::OsString;
use std::fmt::Debug;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use topo_core::{
    validate_bytes, DiagnosticCode, Layer, Limits, Snapshot, Status, Tier, ValidatedPackage,
};
use topo_fixtures::{
    generate, sha256_hex, BenchmarkManifest, FixtureStats, ManifestSet, SetKind, GENERATOR_VERSION,
};

type AppResult<T> = Result<T, Box<dyn std::error::Error>>;

const NODE_COUNT: usize = 3_000;
const LINK_COUNT: usize = 9_000;
const PORT_COUNT: usize = 18_000;
const PHYSICAL_LINK_COUNT: usize = 6_000;
const L3_LINK_COUNT: usize = 3_000;
const SEED: u64 = 42;
const FANOUT_COUNT: usize = 1_024;
const PARALLEL_COUNT: usize = 32;
const DENSE_CORE_SIZE: usize = 64;
const ISLAND_START: usize = 2_700;
const SECOND_ISLAND_START: usize = 2_800;
const ISOLATED_START: usize = 2_900;
static NEXT_TEMPORARY_FILE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    Fanout,
    Parallel32,
    LargeGroup,
    Islands,
    Dense,
}

const VARIANTS: [Variant; 5] = [
    Variant::Fanout,
    Variant::Parallel32,
    Variant::LargeGroup,
    Variant::Islands,
    Variant::Dense,
];

impl Variant {
    const fn slug(self) -> &'static str {
        match self {
            Self::Fanout => "fanout",
            Self::Parallel32 => "parallel32",
            Self::LargeGroup => "large-group",
            Self::Islands => "islands",
            Self::Dense => "dense",
        }
    }

    const fn display_name(self) -> &'static str {
        match self {
            Self::Fanout => "fanout",
            Self::Parallel32 => "parallel-32",
            Self::LargeGroup => "large-group",
            Self::Islands => "islands",
            Self::Dense => "dense-core",
        }
    }

    const fn network_id(self) -> &'static str {
        match self {
            Self::Fanout => "stress-d3-fanout-s42",
            Self::Parallel32 => "stress-d3-parallel32-s42",
            Self::LargeGroup => "stress-d3-large-group-s42",
            Self::Islands => "stress-d3-islands-s42",
            Self::Dense => "stress-d3-dense-s42",
        }
    }

    fn network_name(self) -> String {
        format!(
            "EasyTopo D3 {} stress fixture seed {SEED}",
            self.display_name()
        )
    }
}

#[derive(Clone, Copy, Debug)]
struct LinkSpec {
    source: usize,
    target: usize,
    layer: Layer,
}

#[derive(Debug)]
struct PreparedVariant {
    variant: Variant,
    json: Vec<u8>,
    manifest: Vec<u8>,
    stats: FixtureStats,
    sha256: String,
}

#[derive(Clone, Copy)]
struct AnalyzedEdge<'a> {
    source_node: usize,
    target_node: usize,
    source_port: &'a str,
    target_port: &'a str,
    layer: Layer,
}

struct PackageFacts<'a> {
    edges: Vec<AnalyzedEdge<'a>>,
    port_counts: Vec<usize>,
}

fn main() -> AppResult<()> {
    let Some(out_dir) = parse_args(env::args_os().skip(1))? else {
        println!("usage: generate_variants --out-dir <dir>");
        return Ok(());
    };

    let prepared = build_all_variants()?;
    let written = write_outputs(&out_dir, &prepared)?;
    for (variant, was_written) in prepared.iter().zip(written) {
        let action = if was_written {
            "wrote"
        } else {
            "verified existing"
        };
        println!(
            "{action} {}/D3.topo.json: {} bytes, sha256={}, nodes={}, links={} (physical={}, l3={}), ports={}, groups={} (parent={}, child={})",
            variant.variant.slug(),
            variant.json.len(),
            variant.sha256,
            variant.stats.nodes,
            variant.stats.links,
            variant.stats.physical_links,
            variant.stats.l3_links,
            variant.stats.ports,
            variant.stats.groups,
            variant.stats.parent_groups,
            variant.stats.child_groups,
        );
    }
    Ok(())
}

fn parse_args(arguments: impl Iterator<Item = OsString>) -> AppResult<Option<PathBuf>> {
    let arguments = arguments.collect::<Vec<_>>();
    if arguments.len() == 1 && matches!(arguments[0].to_str(), Some("--help" | "-h")) {
        return Ok(None);
    }
    if arguments.is_empty() {
        return Err(failure("missing required --out-dir <dir>"));
    }

    let mut out_dir = None;
    let mut index = 0;
    while index < arguments.len() {
        if arguments[index] != "--out-dir" {
            return Err(failure(format!(
                "unknown argument {:?}; expected --out-dir <dir>",
                arguments[index]
            )));
        }
        if out_dir.is_some() {
            return Err(failure("--out-dir may be specified only once"));
        }
        let Some(value) = arguments.get(index + 1) else {
            return Err(failure("--out-dir requires a path"));
        };
        if value.is_empty() {
            return Err(failure("--out-dir path must not be empty"));
        }
        out_dir = Some(PathBuf::from(value));
        index += 2;
    }
    out_dir
        .map(Some)
        .ok_or_else(|| failure("missing required --out-dir <dir>"))
}

fn build_all_variants() -> AppResult<Vec<PreparedVariant>> {
    let canonical = generate(SEED, SetKind::D3);
    let base: Value = serde_json::from_slice(&canonical.json)?;
    VARIANTS
        .into_iter()
        .map(|variant| build_variant(&base, variant))
        .collect()
}

fn build_variant(base: &Value, variant: Variant) -> AppResult<PreparedVariant> {
    let mut document = base.clone();
    document["network_id"] = Value::String(variant.network_id().to_owned());
    document["name"] = Value::String(variant.network_name());

    if variant == Variant::LargeGroup {
        apply_large_group(&mut document)?;
    } else {
        let specs = topology_specs(variant)?;
        let (ports, links) = materialize_topology(&specs)?;
        document["ports"] = Value::Array(ports);
        document["links"] = Value::Array(links);
    }

    let stats = stats_from_document(&document)?;
    let mut json = serde_json::to_vec(&document)?;
    json.push(b'\n');
    let cancel = || false;
    let package = validate_bytes(&json, &Limits::default(), &cancel).map_err(|diagnostics| {
        failure(format!(
            "{} failed topo-core validation: {diagnostics}",
            variant.slug()
        ))
    })?;
    verify_shape(variant, &package, &stats)?;

    let sha256 = sha256_hex(&json);
    let manifest = build_manifest(&stats, &sha256, json.len())?;
    Ok(PreparedVariant {
        variant,
        json,
        manifest,
        stats,
        sha256,
    })
}

fn apply_large_group(document: &mut Value) -> AppResult<()> {
    let groups = document
        .get("groups")
        .and_then(Value::as_array)
        .ok_or_else(|| failure("canonical D3 document has no groups array"))?;
    let mut large_group_layout = groups
        .iter()
        .filter(|group| {
            matches!(
                group.get("id").and_then(Value::as_str),
                Some("g00001")
                    | Some("sg00001")
                    | Some("sg00002")
                    | Some("sg00003")
                    | Some("sg00004")
                    | Some("sg00005")
            )
        })
        .cloned()
        .collect::<Vec<_>>();
    if large_group_layout.len() != 6 {
        return Err(failure(format!(
            "expected canonical g00001 plus five child groups, found {} groups",
            large_group_layout.len()
        )));
    }
    large_group_layout.push(json!({
        "id": "g00002",
        "name": "Large Stress Group (2900 nodes)"
    }));
    document["groups"] = Value::Array(large_group_layout);

    let nodes = document
        .get_mut("nodes")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| failure("canonical D3 document has no nodes array"))?;
    if nodes.len() != NODE_COUNT {
        return Err(failure(format!(
            "expected {NODE_COUNT} canonical nodes, found {}",
            nodes.len()
        )));
    }
    for node in nodes.iter_mut().skip(100) {
        node["group_id"] = Value::String("g00002".to_owned());
    }
    Ok(())
}

fn topology_specs(variant: Variant) -> AppResult<Vec<LinkSpec>> {
    let specs = match variant {
        Variant::Fanout => fanout_specs(),
        Variant::Parallel32 => parallel_specs(),
        Variant::LargeGroup => return Err(failure("large-group keeps canonical links")),
        Variant::Islands => island_specs(),
        Variant::Dense => dense_specs()?,
    };
    let physical = specs
        .iter()
        .filter(|spec| spec.layer == Layer::Physical)
        .count();
    let l3 = specs.iter().filter(|spec| spec.layer == Layer::L3).count();
    require_eq("total link specs", specs.len(), LINK_COUNT)?;
    require_eq("physical link specs", physical, PHYSICAL_LINK_COUNT)?;
    require_eq("L3 link specs", l3, L3_LINK_COUNT)?;
    Ok(specs)
}

fn fanout_specs() -> Vec<LinkSpec> {
    let mut specs = Vec::with_capacity(LINK_COUNT);
    for target in 1..=FANOUT_COUNT {
        specs.push(LinkSpec {
            source: 0,
            target,
            layer: Layer::Physical,
        });
    }
    append_cycle(&mut specs, 1, NODE_COUNT - 1, 1, Layer::Physical);
    append_chords(
        &mut specs,
        1,
        PHYSICAL_LINK_COUNT - FANOUT_COUNT - (NODE_COUNT - 1),
        17,
        Layer::Physical,
    );
    append_cycle(&mut specs, 0, NODE_COUNT, 17, Layer::L3);
    specs
}

fn parallel_specs() -> Vec<LinkSpec> {
    let mut specs = Vec::with_capacity(LINK_COUNT);
    for _ in 0..PARALLEL_COUNT {
        specs.push(LinkSpec {
            source: 0,
            target: 1,
            layer: Layer::Physical,
        });
    }
    append_cycle(&mut specs, 1, NODE_COUNT - 1, 1, Layer::Physical);
    append_chords(
        &mut specs,
        1,
        PHYSICAL_LINK_COUNT - PARALLEL_COUNT - (NODE_COUNT - 1),
        17,
        Layer::Physical,
    );
    append_cycle(&mut specs, 0, NODE_COUNT, 17, Layer::L3);
    specs
}

fn island_specs() -> Vec<LinkSpec> {
    let mut specs = Vec::with_capacity(LINK_COUNT);
    append_cycle(&mut specs, 0, ISLAND_START, 1, Layer::Physical);
    append_cycle(&mut specs, 0, ISLAND_START, 17, Layer::Physical);
    for start in [ISLAND_START, SECOND_ISLAND_START] {
        append_cycle(&mut specs, start, 100, 1, Layer::Physical);
        append_cycle(&mut specs, start, 100, 17, Layer::Physical);
        append_cycle(&mut specs, start, 100, 31, Layer::Physical);
    }

    append_cycle(&mut specs, 0, ISLAND_START, 17, Layer::L3);
    append_cycle(&mut specs, ISLAND_START, 100, 17, Layer::L3);
    append_cycle(&mut specs, ISLAND_START, 100, 31, Layer::L3);
    append_cycle(&mut specs, SECOND_ISLAND_START, 100, 17, Layer::L3);
    specs
}

fn dense_specs() -> AppResult<Vec<LinkSpec>> {
    let mut specs = Vec::with_capacity(LINK_COUNT);
    let mut used_pairs = HashSet::with_capacity(LINK_COUNT * 2);

    for source in 0..DENSE_CORE_SIZE {
        for target in source + 1..DENSE_CORE_SIZE {
            insert_unique_pair(&mut specs, &mut used_pairs, source, target, Layer::Physical);
        }
    }
    for target in DENSE_CORE_SIZE..NODE_COUNT {
        insert_unique_pair(
            &mut specs,
            &mut used_pairs,
            target - 1,
            target,
            Layer::Physical,
        );
    }
    insert_unique_pair(
        &mut specs,
        &mut used_pairs,
        NODE_COUNT - 1,
        0,
        Layer::Physical,
    );

    let mut offset = 1;
    while specs.len() < PHYSICAL_LINK_COUNT {
        for source in 0..NODE_COUNT {
            if specs.len() == PHYSICAL_LINK_COUNT {
                break;
            }
            let target = (source + offset) % NODE_COUNT;
            insert_unique_pair(&mut specs, &mut used_pairs, source, target, Layer::Physical);
        }
        offset += 1;
        if offset >= NODE_COUNT {
            return Err(failure("unable to complete the dense physical topology"));
        }
    }

    let mut all_used_pairs = used_pairs.clone();
    let mut l3_count = 0;
    let mut offset = 1;
    while l3_count < L3_LINK_COUNT {
        for source in 0..NODE_COUNT {
            if l3_count == L3_LINK_COUNT {
                break;
            }
            let target = (source + offset) % NODE_COUNT;
            if insert_unique_pair(&mut specs, &mut all_used_pairs, source, target, Layer::L3) {
                l3_count += 1;
            }
        }
        offset += 1;
        if offset >= NODE_COUNT {
            return Err(failure("unable to complete the dense L3 topology"));
        }
    }
    Ok(specs)
}

fn insert_unique_pair(
    specs: &mut Vec<LinkSpec>,
    used_pairs: &mut HashSet<(usize, usize)>,
    source: usize,
    target: usize,
    layer: Layer,
) -> bool {
    if source == target {
        return false;
    }
    let pair = if source < target {
        (source, target)
    } else {
        (target, source)
    };
    if !used_pairs.insert(pair) {
        return false;
    }
    specs.push(LinkSpec {
        source,
        target,
        layer,
    });
    true
}

fn append_cycle(
    specs: &mut Vec<LinkSpec>,
    start: usize,
    length: usize,
    offset: usize,
    layer: Layer,
) {
    for local in 0..length {
        specs.push(LinkSpec {
            source: start + local,
            target: start + (local + offset) % length,
            layer,
        });
    }
}

fn append_chords(
    specs: &mut Vec<LinkSpec>,
    source_start: usize,
    count: usize,
    offset: usize,
    layer: Layer,
) {
    for source in source_start..source_start + count {
        specs.push(LinkSpec {
            source,
            target: (source + offset) % NODE_COUNT,
            layer,
        });
    }
}

fn materialize_topology(specs: &[LinkSpec]) -> AppResult<(Vec<Value>, Vec<Value>)> {
    let mut next_port = vec![0usize; NODE_COUNT];
    let mut ports = Vec::with_capacity(PORT_COUNT);
    let mut links = Vec::with_capacity(LINK_COUNT);

    for (link_index, spec) in specs.iter().enumerate() {
        if spec.source >= NODE_COUNT || spec.target >= NODE_COUNT || spec.source == spec.target {
            return Err(failure(format!(
                "invalid endpoint for link {}: {} -> {}",
                link_index + 1,
                spec.source,
                spec.target
            )));
        }

        let source_port = next_port_id(spec.source, &mut next_port[spec.source]);
        let target_port = next_port_id(spec.target, &mut next_port[spec.target]);
        let source_port_name = port_name(&source_port)?;
        let target_port_name = port_name(&target_port)?;
        let source_node = node_id(spec.source);
        let target_node = node_id(spec.target);

        ports.push(json!({
            "id": source_port,
            "node_id": source_node,
            "name": source_port_name,
            "status": "up"
        }));
        ports.push(json!({
            "id": target_port,
            "node_id": target_node,
            "name": target_port_name,
            "status": "up"
        }));

        let (layer, direction) = match spec.layer {
            Layer::Physical => ("physical", "both"),
            Layer::L3 => ("l3", "forward"),
            Layer::L2 => return Err(failure("L2 links are not part of D3 stress variants")),
        };
        links.push(json!({
            "id": format!("e{:05}", link_index + 1),
            "layer": layer,
            "source_port": source_port,
            "target_port": target_port,
            "direction": direction,
            "status": "up"
        }));
    }
    Ok((ports, links))
}

fn next_port_id(node: usize, local: &mut usize) -> String {
    let port = format!("{}:p{:05}", node_id(node), *local + 1);
    *local += 1;
    port
}

fn port_name(port_id: &str) -> AppResult<String> {
    let Some(local) = port_id.rsplit_once(":p").map(|(_, value)| value) else {
        return Err(failure(format!("invalid generated port ID {port_id:?}")));
    };
    let number = local.parse::<usize>()?;
    Ok(format!("GE0/0/{number}"))
}

fn node_id(index: usize) -> String {
    format!("n{:05}", index + 1)
}

fn stats_from_document(document: &Value) -> AppResult<FixtureStats> {
    let groups = required_array(document, "groups")?;
    let nodes = required_array(document, "nodes")?;
    let ports = required_array(document, "ports")?;
    let links = required_array(document, "links")?;
    let parent_groups = groups
        .iter()
        .filter(|group| group.get("parent_id").is_none())
        .count();
    let child_groups = groups.len().saturating_sub(parent_groups);
    let physical_links = links
        .iter()
        .filter(|link| link.get("layer").and_then(Value::as_str) == Some("physical"))
        .count();
    let l3_links = links
        .iter()
        .filter(|link| link.get("layer").and_then(Value::as_str) == Some("l3"))
        .count();

    Ok(FixtureStats {
        generator_version: GENERATOR_VERSION.to_owned(),
        seed: SEED,
        set: SetKind::D3,
        nodes: nodes.len(),
        ports: ports.len(),
        links: links.len(),
        groups: groups.len(),
        parent_groups,
        child_groups,
        physical_links,
        l3_links,
    })
}

fn required_array<'a>(document: &'a Value, key: &str) -> AppResult<&'a Vec<Value>> {
    document
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| failure(format!("document field {key:?} is not an array")))
}

fn build_manifest(stats: &FixtureStats, sha256: &str, byte_len: usize) -> AppResult<Vec<u8>> {
    let mut sets = BTreeMap::new();
    sets.insert(
        stats.set.label().to_owned(),
        ManifestSet {
            file: stats.set.file_name().to_owned(),
            stats: stats.clone(),
            byte_len,
            sha256: sha256.to_owned(),
        },
    );
    let manifest = BenchmarkManifest {
        generator_version: stats.generator_version.clone(),
        seed: stats.seed,
        sets,
    };
    let mut bytes = serde_json::to_vec_pretty(&manifest)?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn write_outputs(out_dir: &Path, prepared: &[PreparedVariant]) -> AppResult<Vec<bool>> {
    preflight_outputs(out_dir, prepared)?;
    fs::create_dir_all(out_dir)?;

    let mut written = Vec::with_capacity(prepared.len());
    for variant in prepared {
        let directory = out_dir.join(variant.variant.slug());
        fs::create_dir_all(&directory)?;
        let topology = write_if_absent(&directory.join("D3.topo.json"), &variant.json)?;
        let manifest = write_if_absent(&directory.join("manifest.json"), &variant.manifest)?;
        written.push(topology || manifest);
    }
    Ok(written)
}

fn preflight_outputs(out_dir: &Path, prepared: &[PreparedVariant]) -> AppResult<()> {
    if out_dir.exists() && !out_dir.is_dir() {
        return Err(failure(format!(
            "output path {} exists and is not a directory",
            out_dir.display()
        )));
    }
    for variant in prepared {
        let directory = out_dir.join(variant.variant.slug());
        if directory.exists() && !directory.is_dir() {
            return Err(failure(format!(
                "variant path {} exists and is not a directory",
                directory.display()
            )));
        }
        for (name, expected) in [
            ("D3.topo.json", variant.json.as_slice()),
            ("manifest.json", variant.manifest.as_slice()),
        ] {
            let path = directory.join(name);
            if path.exists() {
                if !path.is_file() {
                    return Err(failure(format!(
                        "output file {} is not a regular file",
                        path.display()
                    )));
                }
                let existing = fs::read(&path)?;
                if existing != expected {
                    return Err(failure(format!(
                        "refusing to overwrite differing output {}",
                        path.display()
                    )));
                }
            }
        }
    }
    Ok(())
}

fn write_if_absent(path: &Path, expected: &[u8]) -> AppResult<bool> {
    write_if_absent_with(path, expected, |file| {
        file.write_all(expected)?;
        file.sync_all()
    })
}

fn write_if_absent_with(
    path: &Path,
    expected: &[u8],
    write_body: impl FnOnce(&mut File) -> io::Result<()>,
) -> AppResult<bool> {
    let (temporary_path, mut temporary_file) = create_private_temporary_file(path)?;
    let _cleanup = RemoveOnDrop(temporary_path.clone());
    write_body(&mut temporary_file)?;
    drop(temporary_file);

    match fs::hard_link(&temporary_path, path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            let existing = fs::read(path)?;
            if existing != expected {
                return Err(failure(format!(
                    "refusing to overwrite differing output {}",
                    path.display()
                )));
            }
            Ok(false)
        }
        Err(error) => Err(error.into()),
    }
}

fn create_private_temporary_file(path: &Path) -> io::Result<(PathBuf, File)> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path.file_name().ok_or_else(|| {
        io::Error::new(
            ErrorKind::InvalidInput,
            format!("output path {} has no file name", path.display()),
        )
    })?;

    for _ in 0..1_024 {
        let sequence = NEXT_TEMPORARY_FILE.fetch_add(1, Ordering::Relaxed);
        let mut temporary_name = OsString::from(".");
        temporary_name.push(file_name);
        temporary_name.push(format!(".tmp-{}-{sequence}", std::process::id()));
        let temporary_path = parent.join(temporary_name);

        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&temporary_path) {
            Ok(file) => return Ok((temporary_path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        ErrorKind::AlreadyExists,
        format!(
            "unable to allocate a private temporary file beside {}",
            path.display()
        ),
    ))
}

struct RemoveOnDrop(PathBuf);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn verify_shape(
    variant: Variant,
    package: &ValidatedPackage,
    stats: &FixtureStats,
) -> AppResult<()> {
    let snapshot = &package.snapshot;
    require_eq(
        "network_id",
        snapshot.network_id.as_str(),
        variant.network_id(),
    )?;
    require_eq(
        "network name",
        snapshot.name.as_str(),
        variant.network_name().as_str(),
    )?;
    require_eq("node count", snapshot.nodes.len(), NODE_COUNT)?;
    require_eq("port count", snapshot.ports.len(), PORT_COUNT)?;
    require_eq("link count", snapshot.links.len(), LINK_COUNT)?;
    require_eq("stats node count", stats.nodes, snapshot.nodes.len())?;
    require_eq("stats port count", stats.ports, snapshot.ports.len())?;
    require_eq("stats link count", stats.links, snapshot.links.len())?;
    require_eq("stats group count", stats.groups, snapshot.groups.len())?;
    let parent_groups = snapshot
        .groups
        .iter()
        .filter(|group| group.parent_id.is_none())
        .count();
    require_eq(
        "stats parent group count",
        stats.parent_groups,
        parent_groups,
    )?;
    require_eq(
        "stats child group count",
        stats.child_groups,
        snapshot.groups.len() - parent_groups,
    )?;

    for (index, node) in snapshot.nodes.iter().enumerate() {
        require_eq("node ID", node.id.as_str(), node_id(index).as_str())?;
        require("node status must be up", node.status == Status::Up)?;
        require(
            "node must support physical and L3 layers",
            node.layers.contains(Layer::Physical) && node.layers.contains(Layer::L3),
        )?;
    }
    require(
        "n00001 must be the first center",
        snapshot.nodes[0].tier == Tier::Core,
    )?;
    verify_group_layout(variant, snapshot)?;

    let expected_warnings = match variant {
        Variant::Islands => NODE_COUNT - ISOLATED_START,
        _ => 0,
    };
    require_eq(
        "validation warning count",
        package.diagnostics.warning_count,
        expected_warnings,
    )?;
    require_eq("validation error count", package.diagnostics.error_count, 0)?;
    if variant == Variant::Islands {
        require_eq(
            "isolated-node diagnostic count",
            package
                .diagnostics
                .counts_by_code
                .get(DiagnosticCode::Isolated.as_str())
                .copied()
                .unwrap_or_default(),
            expected_warnings,
        )?;
    } else {
        require(
            "non-island variants must validate without diagnostics",
            package.diagnostics.is_empty(),
        )?;
    }

    let facts = analyze_package(package)?;
    let physical_links = facts
        .edges
        .iter()
        .filter(|edge| edge.layer == Layer::Physical)
        .count();
    let l3_links = facts
        .edges
        .iter()
        .filter(|edge| edge.layer == Layer::L3)
        .count();
    require_eq(
        "stats physical link count",
        stats.physical_links,
        physical_links,
    )?;
    require_eq("stats L3 link count", stats.l3_links, l3_links)?;
    require_eq("physical link count", physical_links, PHYSICAL_LINK_COUNT)?;
    require_eq("L3 link count", l3_links, L3_LINK_COUNT)?;

    match variant {
        Variant::Fanout => verify_fanout(&facts),
        Variant::Parallel32 => verify_parallel32(&facts),
        Variant::LargeGroup => verify_large_group(snapshot),
        Variant::Islands => verify_islands(&facts),
        Variant::Dense => verify_dense(&facts),
    }
}

fn verify_group_layout(variant: Variant, snapshot: &Snapshot) -> AppResult<()> {
    let expected_first = (0..100).collect::<BTreeSet<_>>();
    let first_members = effective_group_members(snapshot, "g00001")?;
    if variant != Variant::LargeGroup {
        require_eq("effective g00001 members", first_members, expected_first)?;
        return Ok(());
    }

    let large_members = effective_group_members(snapshot, "g00002")?;
    let expected_large = (100..NODE_COUNT).collect::<BTreeSet<_>>();
    require(
        "large group must exceed 2500 nodes",
        large_members.len() > 2_500,
    )?;
    require(
        "first and large groups must not overlap",
        first_members.is_disjoint(&large_members),
    )?;
    require_eq("effective g00001 members", first_members, expected_first)?;
    require_eq("effective g00002 members", large_members, expected_large)?;
    Ok(())
}

fn effective_group_members(snapshot: &Snapshot, target_group: &str) -> AppResult<BTreeSet<usize>> {
    let parents = snapshot
        .groups
        .iter()
        .map(|group| (group.id.as_str(), group.parent_id.as_deref()))
        .collect::<HashMap<_, _>>();
    let mut members = BTreeSet::new();
    for (node_index, node) in snapshot.nodes.iter().enumerate() {
        let mut current = node.group_id.as_deref();
        let mut remaining = snapshot.groups.len();
        while let Some(group_id) = current {
            if group_id == target_group {
                members.insert(node_index);
                break;
            }
            let Some(parent) = parents.get(group_id) else {
                return Err(failure(format!(
                    "node {} references missing group {group_id:?}",
                    node.id
                )));
            };
            current = *parent;
            if current.is_some() {
                if remaining == 0 {
                    return Err(failure("group parent chain exceeds the group count"));
                }
                remaining -= 1;
            }
        }
    }
    Ok(members)
}

fn analyze_package<'a>(package: &'a ValidatedPackage) -> AppResult<PackageFacts<'a>> {
    let snapshot = &package.snapshot;
    let node_by_id = snapshot
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (node.id.as_str(), index))
        .collect::<HashMap<_, _>>();
    let port_by_id = snapshot
        .ports
        .iter()
        .enumerate()
        .map(|(index, port)| (port.id.as_str(), index))
        .collect::<HashMap<_, _>>();
    let mut port_counts = vec![0usize; NODE_COUNT];
    let mut used_ports = vec![0usize; snapshot.ports.len()];

    for port in snapshot.ports.iter() {
        require("port status must be up", port.status == Status::Up)?;
        let Some(&node_index) = node_by_id.get(port.node_id.as_str()) else {
            return Err(failure(format!(
                "port {} references missing node {}",
                port.id, port.node_id
            )));
        };
        port_counts[node_index] += 1;
    }

    let mut edges = Vec::with_capacity(snapshot.links.len());
    for (index, link) in snapshot.links.iter().enumerate() {
        require_eq(
            "link ID",
            link.id.as_str(),
            format!("e{:05}", index + 1).as_str(),
        )?;
        require("link status must be up", link.status == Status::Up)?;
        let Some(&source_port) = port_by_id.get(link.source_port.as_str()) else {
            return Err(failure(format!(
                "link {} references missing source port {}",
                link.id, link.source_port
            )));
        };
        let Some(&target_port) = port_by_id.get(link.target_port.as_str()) else {
            return Err(failure(format!(
                "link {} references missing target port {}",
                link.id, link.target_port
            )));
        };
        require(
            "link endpoints must use two distinct ports",
            source_port != target_port,
        )?;
        used_ports[source_port] += 1;
        used_ports[target_port] += 1;
        let source_node = node_by_id[snapshot.ports[source_port].node_id.as_str()];
        let target_node = node_by_id[snapshot.ports[target_port].node_id.as_str()];
        require(
            "link endpoints must use different nodes",
            source_node != target_node,
        )?;
        edges.push(AnalyzedEdge {
            source_node,
            target_node,
            source_port: snapshot.ports[source_port].id.as_str(),
            target_port: snapshot.ports[target_port].id.as_str(),
            layer: link.layer,
        });
    }
    for (index, count) in used_ports.iter().enumerate() {
        require_eq("port reference count", *count, 1).map_err(|error| {
            failure(format!(
                "port {} ({}) must be referenced exactly once: {error}",
                snapshot.ports[index].id, snapshot.ports[index].node_id
            ))
        })?;
    }
    Ok(PackageFacts { edges, port_counts })
}

fn verify_fanout(facts: &PackageFacts<'_>) -> AppResult<()> {
    let mut neighbors = BTreeSet::new();
    let mut center_ports = HashSet::new();
    for edge in &facts.edges {
        if edge.layer != Layer::Physical {
            continue;
        }
        let center_port = if edge.source_node == 0 {
            Some((edge.target_node, edge.source_port))
        } else if edge.target_node == 0 {
            Some((edge.source_node, edge.target_port))
        } else {
            None
        };
        if let Some((neighbor, port)) = center_port {
            neighbors.insert(neighbor);
            require(
                "first-center physical ports must be distinct",
                center_ports.insert(port),
            )?;
        }
    }
    let expected_neighbors = (1..=FANOUT_COUNT).collect::<BTreeSet<_>>();
    require_eq(
        "first-center physical fanout",
        neighbors,
        expected_neighbors,
    )?;
    require_eq(
        "first-center physical degree",
        center_ports.len(),
        FANOUT_COUNT,
    )?;
    Ok(())
}

fn verify_parallel32(facts: &PackageFacts<'_>) -> AppResult<()> {
    let mut endpoints_first = HashSet::new();
    let mut endpoints_second = HashSet::new();
    let mut link_count = 0;
    for edge in &facts.edges {
        if edge.layer != Layer::Physical {
            continue;
        }
        if edge.source_node == 0 && edge.target_node == 1 {
            link_count += 1;
            require(
                "parallel endpoint n00001 ports must be distinct",
                endpoints_first.insert(edge.source_port),
            )?;
            require(
                "parallel endpoint n00002 ports must be distinct",
                endpoints_second.insert(edge.target_port),
            )?;
        } else if edge.source_node == 1 && edge.target_node == 0 {
            link_count += 1;
            require(
                "parallel endpoint n00002 ports must be distinct",
                endpoints_second.insert(edge.source_port),
            )?;
            require(
                "parallel endpoint n00001 ports must be distinct",
                endpoints_first.insert(edge.target_port),
            )?;
        }
    }
    require_eq(
        "physical links between n00001 and n00002",
        link_count,
        PARALLEL_COUNT,
    )?;
    require_eq(
        "distinct ports at n00001",
        endpoints_first.len(),
        PARALLEL_COUNT,
    )?;
    require_eq(
        "distinct ports at n00002",
        endpoints_second.len(),
        PARALLEL_COUNT,
    )?;
    require(
        "the two parallel endpoint port sets must be disjoint",
        endpoints_first.is_disjoint(&endpoints_second),
    )?;
    Ok(())
}

fn verify_large_group(snapshot: &Snapshot) -> AppResult<()> {
    let large_members = effective_group_members(snapshot, "g00002")?;
    require_eq("large group membership count", large_members.len(), 2_900)?;
    Ok(())
}

fn verify_islands(facts: &PackageFacts<'_>) -> AppResult<()> {
    let components = connected_components(facts.edges.as_slice());
    let mut sizes = components.iter().map(Vec::len).collect::<Vec<_>>();
    sizes.sort_unstable();
    let mut expected_sizes = vec![1; NODE_COUNT - ISOLATED_START];
    expected_sizes.extend([100, 100, ISLAND_START]);
    expected_sizes.sort_unstable();
    require_eq("connected component sizes", sizes, expected_sizes)?;

    let mut ranges = components
        .iter()
        .map(|component| {
            let minimum = *component.iter().min().expect("component is non-empty");
            let maximum = *component.iter().max().expect("component is non-empty");
            (minimum, maximum)
        })
        .collect::<Vec<_>>();
    ranges.sort_unstable();
    let mut expected_ranges = vec![
        (0, ISLAND_START - 1),
        (ISLAND_START, SECOND_ISLAND_START - 1),
        (SECOND_ISLAND_START, ISOLATED_START - 1),
    ];
    expected_ranges.extend((ISOLATED_START..NODE_COUNT).map(|index| (index, index)));
    require_eq("disconnected component ranges", ranges, expected_ranges)?;

    for count in &facts.port_counts[ISOLATED_START..] {
        require_eq("isolated node port count", *count, 0)?;
    }
    Ok(())
}

fn connected_components(edges: &[AnalyzedEdge<'_>]) -> Vec<Vec<usize>> {
    let mut adjacency = vec![Vec::new(); NODE_COUNT];
    for edge in edges {
        adjacency[edge.source_node].push(edge.target_node);
        adjacency[edge.target_node].push(edge.source_node);
    }
    let mut visited = vec![false; NODE_COUNT];
    let mut components = Vec::new();
    for start in 0..NODE_COUNT {
        if visited[start] {
            continue;
        }
        let mut stack = vec![start];
        visited[start] = true;
        let mut component = Vec::new();
        while let Some(node) = stack.pop() {
            component.push(node);
            for &neighbor in &adjacency[node] {
                if !visited[neighbor] {
                    visited[neighbor] = true;
                    stack.push(neighbor);
                }
            }
        }
        component.sort_unstable();
        components.push(component);
    }
    components
}

fn verify_dense(facts: &PackageFacts<'_>) -> AppResult<()> {
    let mut all_pairs = HashSet::with_capacity(LINK_COUNT);
    let mut core_pairs = HashSet::with_capacity(DENSE_CORE_SIZE * DENSE_CORE_SIZE);
    let mut physical_core_pairs = HashSet::with_capacity(DENSE_CORE_SIZE * DENSE_CORE_SIZE);
    for edge in &facts.edges {
        let pair = ordered_pair(edge.source_node, edge.target_node);
        require("dense topology must be simple", all_pairs.insert(pair))?;
        if edge.source_node < DENSE_CORE_SIZE && edge.target_node < DENSE_CORE_SIZE {
            require("dense core must be simple", core_pairs.insert(pair))?;
            if edge.layer == Layer::Physical {
                require(
                    "dense core must have one physical link per pair",
                    physical_core_pairs.insert(pair),
                )?;
            }
        }
    }
    let expected_pairs = DENSE_CORE_SIZE * (DENSE_CORE_SIZE - 1) / 2;
    require_eq("dense core pair count", core_pairs.len(), expected_pairs)?;
    require_eq(
        "dense core physical pair count",
        physical_core_pairs.len(),
        expected_pairs,
    )?;
    require_eq(
        "dense core physical pair set",
        physical_core_pairs,
        core_pairs,
    )?;
    require_eq(
        "dense topology link pair count",
        all_pairs.len(),
        LINK_COUNT,
    )?;
    Ok(())
}

fn ordered_pair(first: usize, second: usize) -> (usize, usize) {
    if first < second {
        (first, second)
    } else {
        (second, first)
    }
}

fn require(label: &str, condition: bool) -> AppResult<()> {
    if condition {
        Ok(())
    } else {
        Err(failure(label.to_owned()))
    }
}

fn require_eq<T: Debug + PartialEq>(label: &str, actual: T, expected: T) -> AppResult<()> {
    if actual == expected {
        Ok(())
    } else {
        Err(failure(format!(
            "{label}: expected {expected:?}, found {actual:?}"
        )))
    }
}

fn failure(message: impl Into<String>) -> Box<dyn std::error::Error> {
    Box::new(io::Error::new(ErrorKind::InvalidData, message.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    #[test]
    fn all_five_variants_validate_and_meet_shape_invariants() {
        let prepared = build_all_variants().expect("all variants must build and validate");
        assert_eq!(prepared.len(), VARIANTS.len());
        assert_eq!(
            prepared
                .iter()
                .map(|variant| variant.variant)
                .collect::<Vec<_>>(),
            VARIANTS
        );
        for variant in &prepared {
            assert_eq!(variant.json.last(), Some(&b'\n'));
            assert_eq!(variant.stats.nodes, NODE_COUNT);
            assert_eq!(variant.stats.ports, PORT_COUNT);
            assert_eq!(variant.stats.links, LINK_COUNT);
        }
    }

    #[test]
    fn failed_write_cleans_private_temp_and_allows_retry() {
        let directory = TestDirectory::new("write-failure");
        let path = directory.path().join("artifact.txt");
        let expected = b"complete payload";

        let error = write_if_absent_with(&path, expected, |file| {
            file.write_all(b"partial")?;
            let entries = directory_entries(directory.path());
            assert_eq!(entries.len(), 1);
            let temporary_path = directory.path().join(&entries[0]);
            assert!(entries[0]
                .to_string_lossy()
                .starts_with(".artifact.txt.tmp-"));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(
                    fs::metadata(&temporary_path)
                        .expect("temporary file metadata")
                        .permissions()
                        .mode()
                        & 0o077,
                    0
                );
            }
            let _ = temporary_path;
            Err(io::Error::other("injected write failure"))
        })
        .expect_err("injected failure must fail the write");

        assert!(error.to_string().contains("injected write failure"));
        assert!(!path.exists());
        assert!(directory_entries(directory.path()).is_empty());

        assert!(write_if_absent(&path, expected).expect("retry must publish"));
        assert_eq!(fs::read(&path).expect("published payload"), expected);
        assert_eq!(
            directory_entries(directory.path()),
            vec![OsString::from("artifact.txt")]
        );
    }

    #[test]
    fn conflicting_file_is_preserved_and_temp_is_cleaned() {
        let directory = TestDirectory::new("write-conflict");
        let path = directory.path().join("artifact.txt");
        fs::write(&path, b"existing payload").expect("seed conflicting file");

        let error = write_if_absent(&path, b"replacement payload")
            .expect_err("conflicting content must be rejected");

        assert!(error
            .to_string()
            .contains("refusing to overwrite differing output"));
        assert_eq!(
            fs::read(&path).expect("preserved payload"),
            b"existing payload"
        );
        assert_eq!(
            directory_entries(directory.path()),
            vec![OsString::from("artifact.txt")]
        );
    }

    #[test]
    fn concurrent_same_content_is_idempotent() {
        let directory = TestDirectory::new("write-concurrent-same");
        let path = directory.path().join("artifact.bin");
        let expected = vec![0x5a; 64 * 1_024];
        let barrier = Barrier::new(2);

        let (left, right) = std::thread::scope(|scope| {
            let left = scope.spawn(|| {
                barrier.wait();
                write_if_absent(&path, &expected).map_err(|error| error.to_string())
            });
            let right = scope.spawn(|| {
                barrier.wait();
                write_if_absent(&path, &expected).map_err(|error| error.to_string())
            });
            (
                left.join().expect("left writer"),
                right.join().expect("right writer"),
            )
        });

        let left = left.expect("left publish must succeed");
        let right = right.expect("right publish must be idempotent");
        assert_eq!(usize::from(left) + usize::from(right), 1);
        assert_eq!(fs::read(&path).expect("published payload"), expected);
        assert_eq!(
            directory_entries(directory.path()),
            vec![OsString::from("artifact.bin")]
        );
    }

    #[test]
    fn concurrent_conflict_preserves_whole_winner() {
        let directory = TestDirectory::new("write-concurrent-conflict");
        let path = directory.path().join("artifact.bin");
        let first = vec![0x11; 32 * 1_024];
        let second = vec![0x22; 32 * 1_024];
        let barrier = Barrier::new(2);

        let (left, right) = std::thread::scope(|scope| {
            let left = scope.spawn(|| {
                barrier.wait();
                write_if_absent(&path, &first).map_err(|error| error.to_string())
            });
            let right = scope.spawn(|| {
                barrier.wait();
                write_if_absent(&path, &second).map_err(|error| error.to_string())
            });
            (
                left.join().expect("left writer"),
                right.join().expect("right writer"),
            )
        });

        assert_eq!(usize::from(left.is_ok()) + usize::from(right.is_ok()), 1);
        let loser = left.err().or_else(|| right.err()).expect("one conflict");
        assert!(loser.contains("refusing to overwrite differing output"));
        let published = fs::read(&path).expect("published payload");
        assert!(published == first || published == second);
        assert_eq!(
            directory_entries(directory.path()),
            vec![OsString::from("artifact.bin")]
        );
    }

    fn directory_entries(path: &Path) -> Vec<OsString> {
        let mut entries = fs::read_dir(path)
            .expect("read test directory")
            .map(|entry| entry.expect("directory entry").file_name())
            .collect::<Vec<_>>();
        entries.sort();
        entries
    }

    struct TestDirectory {
        path: PathBuf,
    }

    impl TestDirectory {
        fn new(label: &str) -> Self {
            for _ in 0..1_024 {
                let sequence = NEXT_TEMPORARY_FILE.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!(
                    "easy-topo-variants-{label}-{}-{sequence}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self { path },
                    Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                    Err(error) => panic!("failed to create {}: {error}", path.display()),
                }
            }
            panic!("unable to allocate a test directory for {label}");
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
