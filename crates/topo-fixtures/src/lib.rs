//! Deterministic benchmark fixture generation for EasyTopo M0.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::str::FromStr;

/// Fixed generator contract version recorded in the benchmark manifest.
pub const GENERATOR_VERSION: &str = "1.0.0";

/// Supported deterministic fixture sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SetKind {
    D3,
    D10,
    D50,
}

impl SetKind {
    #[must_use]
    pub const fn node_count(self) -> usize {
        match self {
            Self::D3 => 3_000,
            Self::D10 => 10_000,
            Self::D50 => 50_000,
        }
    }

    #[must_use]
    pub const fn link_count(self) -> usize {
        self.node_count() * 3
    }

    #[must_use]
    pub const fn port_count(self) -> usize {
        self.link_count() * 2
    }

    #[must_use]
    pub const fn parent_group_count(self) -> usize {
        self.node_count() / 100
    }

    #[must_use]
    pub const fn child_group_count(self) -> usize {
        self.parent_group_count() * 5
    }

    #[must_use]
    pub const fn group_count(self) -> usize {
        self.parent_group_count() + self.child_group_count()
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::D3 => "D3",
            Self::D10 => "D10",
            Self::D50 => "D50",
        }
    }

    #[must_use]
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::D3 => "D3.topo.json",
            Self::D10 => "D10.topo.json",
            Self::D50 => "D50.topo.json",
        }
    }
}

impl FromStr for SetKind {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_uppercase().as_str() {
            "D3" => Ok(Self::D3),
            "D10" => Ok(Self::D10),
            "D50" => Ok(Self::D50),
            other => Err(format!(
                "unsupported set {other:?}; expected D3, D10, or D50"
            )),
        }
    }
}

/// Exact structural and rule statistics for a generated set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureStats {
    pub generator_version: String,
    pub seed: u64,
    pub set: SetKind,
    pub nodes: usize,
    pub ports: usize,
    pub links: usize,
    pub groups: usize,
    pub parent_groups: usize,
    pub child_groups: usize,
    pub physical_links: usize,
    pub l3_links: usize,
}

impl FixtureStats {
    fn for_set(seed: u64, set: SetKind) -> Self {
        Self {
            generator_version: GENERATOR_VERSION.to_owned(),
            seed,
            set,
            nodes: set.node_count(),
            ports: set.port_count(),
            links: set.link_count(),
            groups: set.group_count(),
            parent_groups: set.parent_group_count(),
            child_groups: set.child_group_count(),
            physical_links: set.link_count() * 2 / 3,
            l3_links: set.link_count() / 3,
        }
    }
}

/// In-memory fixture output together with exact digest and byte length.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedFixture {
    pub json: Vec<u8>,
    pub stats: FixtureStats,
    pub sha256: String,
    pub byte_len: usize,
}

impl GeneratedFixture {
    /// Writes the generated JSON bytes to `path`.
    pub fn write_to(&self, path: impl AsRef<std::path::Path>) -> io::Result<()> {
        std::fs::write(path, &self.json)
    }
}

/// One generated set entry in the benchmark manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestSet {
    pub file: String,
    #[serde(flatten)]
    pub stats: FixtureStats,
    pub byte_len: usize,
    pub sha256: String,
}

/// Stable manifest covering all generated benchmark sets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BenchmarkManifest {
    pub generator_version: String,
    pub seed: u64,
    pub sets: BTreeMap<String, ManifestSet>,
}

/// Generates a standard v1.0 package in memory.
#[must_use]
pub fn generate(seed: u64, set: SetKind) -> GeneratedFixture {
    let mut json = Vec::with_capacity(estimated_capacity(set));
    let stats = write_package(&mut json, seed, set)
        .expect("writing generated JSON into Vec<u8> cannot fail");
    let sha256 = sha256_hex(&json);
    let byte_len = json.len();
    GeneratedFixture {
        json,
        stats,
        sha256,
        byte_len,
    }
}

/// Streams a standard v1.0 package to any writer without building a JSON DOM.
///
/// The generated graph follows Spec section 6:
/// - IDs `n00001..`, three links per node, and two fresh ports per link.
/// - One core, nine aggregation, and ninety access nodes per 100-node block.
/// - Odd nodes use Chinese names, even nodes use English names.
/// - Five 20-node child groups `sg00001..` form each parent group `g00001..`.
/// - Edges are next-node ring, block-core attachment, and `+17 mod N`.
/// - The first two edges are bidirectional physical links; the third is a
///   forward L3 link. All nodes support `physical` and `l3`.
///
/// The generator emits no coordinates and no synthetic status anomalies; all
/// generated statuses are `up`. The seed is recorded in `network_id` and the
/// network display name, so different seeds produce different deterministic
/// digests without changing entity IDs or topology rules.
pub fn write_package<W: Write>(
    writer: &mut W,
    seed: u64,
    set: SetKind,
) -> io::Result<FixtureStats> {
    let total_nodes = set.node_count();
    let network_id = format!("bench-{}-s{seed}", set.label().to_ascii_lowercase());
    let network_name = format!("EasyTopo {} benchmark seed {seed}", set.label());
    write!(writer, "{{\"schema_version\":\"1.0\",\"network_id\":")?;
    write_json_string(writer, &network_id)?;
    writer.write_all(b",\"name\":")?;
    write_json_string(writer, &network_name)?;
    writer.write_all(b",\"groups\":[")?;

    let blocks = set.parent_group_count();
    let mut first_group = true;
    for block in 0..blocks {
        let parent_number = block + 1;
        let parent_id = format!("g{parent_number:05}");
        let parent_name = format!("Block {parent_id}");
        if !first_group {
            writer.write_all(b",")?;
        }
        first_group = false;
        writer.write_all(b"{\"id\":")?;
        write_json_string(writer, &parent_id)?;
        writer.write_all(b",\"name\":")?;
        write_json_string(writer, &parent_name)?;
        writer.write_all(b"}")?;

        for child_offset in 0..5 {
            let child_number = block * 5 + child_offset + 1;
            let child_id = format!("sg{child_number:05}");
            let child_name = format!("Subgroup {child_id}");
            writer.write_all(b",{\"id\":")?;
            write_json_string(writer, &child_id)?;
            writer.write_all(b",\"name\":")?;
            write_json_string(writer, &child_name)?;
            writer.write_all(b",\"parent_id\":")?;
            write_json_string(writer, &parent_id)?;
            writer.write_all(b"}")?;
        }
    }

    writer.write_all(b"],\"nodes\":[")?;
    for node_number in 1..=total_nodes {
        if node_number > 1 {
            writer.write_all(b",")?;
        }
        let local = (node_number - 1) % 100 + 1;
        let tier = if local == 1 {
            "core"
        } else if local <= 10 {
            "aggregation"
        } else {
            "access"
        };
        let node_id = format!("n{node_number:05}");
        let name = node_name(node_number, tier);
        let block = (node_number - 1) / 100;
        let child = (local - 1) / 20;
        let child_group = format!("sg{:05}", block * 5 + child + 1);
        writer.write_all(b"{\"id\":")?;
        write_json_string(writer, &node_id)?;
        writer.write_all(b",\"name\":")?;
        write_json_string(writer, &name)?;
        write!(
            writer,
            ",\"tier\":\"{tier}\",\"status\":\"up\",\"layers\":[\"physical\",\"l3\"],\"group_id\":"
        )?;
        write_json_string(writer, &child_group)?;
        writer.write_all(b"}")?;
    }

    writer.write_all(b"],\"ports\":[")?;
    let mut next_local = vec![0usize; total_nodes];
    let mut first_port = true;
    for source in 1..=total_nodes {
        for edge in 0..3 {
            let target = edge_target(source, edge, total_nodes);
            for node in [source, target] {
                if !first_port {
                    writer.write_all(b",")?;
                }
                first_port = false;
                let local = next_local[node - 1];
                next_local[node - 1] += 1;
                let port_id = port_id(node, local);
                let port_name = format!("GE0/0/{}", local + 1);
                let node_id = format!("n{node:05}");
                writer.write_all(b"{\"id\":")?;
                write_json_string(writer, &port_id)?;
                writer.write_all(b",\"node_id\":")?;
                write_json_string(writer, &node_id)?;
                writer.write_all(b",\"name\":")?;
                write_json_string(writer, &port_name)?;
                writer.write_all(b",\"status\":\"up\"}")?;
            }
        }
    }

    writer.write_all(b"],\"links\":[")?;
    next_local.fill(0);
    let mut first_link = true;
    for source in 1..=total_nodes {
        for edge in 0..3 {
            if !first_link {
                writer.write_all(b",")?;
            }
            first_link = false;
            let target = edge_target(source, edge, total_nodes);
            let source_local = next_local[source - 1];
            next_local[source - 1] += 1;
            let target_local = next_local[target - 1];
            next_local[target - 1] += 1;
            let source_port = port_id(source, source_local);
            let target_port = port_id(target, target_local);
            let link_number = (source - 1) * 3 + edge + 1;
            let link_id = format!("e{link_number:05}");
            writer.write_all(b"{\"id\":")?;
            write_json_string(writer, &link_id)?;
            if edge < 2 {
                writer.write_all(b",\"layer\":\"physical\",\"source_port\":")?;
                write_json_string(writer, &source_port)?;
                writer.write_all(b",\"target_port\":")?;
                write_json_string(writer, &target_port)?;
                writer.write_all(b",\"direction\":\"both\",\"status\":\"up\"}")?;
            } else {
                writer.write_all(b",\"layer\":\"l3\",\"source_port\":")?;
                write_json_string(writer, &source_port)?;
                writer.write_all(b",\"target_port\":")?;
                write_json_string(writer, &target_port)?;
                writer.write_all(b",\"direction\":\"forward\",\"status\":\"up\"}")?;
            }
        }
    }
    writer.write_all(b"]}\n")?;
    Ok(FixtureStats::for_set(seed, set))
}

/// Builds a manifest entry for an already generated fixture.
#[must_use]
pub fn manifest_entry(generated: &GeneratedFixture) -> ManifestSet {
    ManifestSet {
        file: generated.stats.set.file_name().to_owned(),
        stats: generated.stats.clone(),
        byte_len: generated.byte_len,
        sha256: generated.sha256.clone(),
    }
}

/// Builds a deterministic manifest from generated fixtures.
#[must_use]
pub fn build_manifest(seed: u64, generated: &[GeneratedFixture]) -> BenchmarkManifest {
    let mut sets = BTreeMap::new();
    for fixture in generated {
        sets.insert(
            fixture.stats.set.label().to_owned(),
            manifest_entry(fixture),
        );
    }
    BenchmarkManifest {
        generator_version: GENERATOR_VERSION.to_owned(),
        seed,
        sets,
    }
}

/// Computes a lowercase hexadecimal SHA-256 digest.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        write!(&mut output, "{byte:02x}").expect("writing to String cannot fail");
    }
    output
}

fn edge_target(source: usize, edge: usize, total_nodes: usize) -> usize {
    match edge {
        0 => source % total_nodes + 1,
        1 => {
            let block_start = (source - 1) / 100 * 100 + 1;
            if source == block_start {
                block_start + 1
            } else {
                block_start
            }
        }
        _ => (source - 1 + 17) % total_nodes + 1,
    }
}

fn port_id(node: usize, local: usize) -> String {
    format!("n{node:05}:p{:05}", local + 1)
}

fn node_name(node: usize, tier: &str) -> String {
    if node % 2 == 0 {
        let english_tier = match tier {
            "core" => "Core",
            "aggregation" => "Aggregation",
            _ => "Access",
        };
        format!("{english_tier} Node {node:05}")
    } else {
        let chinese_tier = match tier {
            "core" => "核心节点",
            "aggregation" => "汇聚节点",
            _ => "接入节点",
        };
        format!("{chinese_tier} {node:05}")
    }
}

fn write_json_string<W: Write>(writer: &mut W, value: &str) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, value).map_err(io::Error::other)
}

fn estimated_capacity(set: SetKind) -> usize {
    set.node_count() * 350
}
