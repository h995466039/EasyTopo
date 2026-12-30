use serde::{ser::SerializeSeq, Serialize, Serializer};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Information package schema/version implemented by this crate.
pub const SCHEMA_VERSION: &str = "1.0";

/// Reverse-domain vendor extension namespaces mapped to opaque JSON objects.
pub type Extensions = BTreeMap<String, serde_json::Value>;

/// Business layer carried by a node or link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    Physical,
    L2,
    L3,
}

impl Layer {
    /// Parses a schema layer literal.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "physical" => Some(Self::Physical),
            "l2" => Some(Self::L2),
            "l3" => Some(Self::L3),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Physical => "physical",
            Self::L2 => "l2",
            Self::L3 => "l3",
        }
    }

    #[must_use]
    pub const fn bit(self) -> u8 {
        match self {
            Self::Physical => LayerMask::PHYSICAL_BIT,
            Self::L2 => LayerMask::L2_BIT,
            Self::L3 => LayerMask::L3_BIT,
        }
    }

    #[must_use]
    pub const fn slot(self) -> usize {
        match self {
            Self::Physical => 0,
            Self::L2 => 1,
            Self::L3 => 2,
        }
    }
}

/// Compact set of business layers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LayerMask(u8);

impl LayerMask {
    pub const PHYSICAL_BIT: u8 = 1 << 0;
    pub const L2_BIT: u8 = 1 << 1;
    pub const L3_BIT: u8 = 1 << 2;

    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & 0b111)
    }

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn contains(self, layer: Layer) -> bool {
        self.0 & layer.bit() != 0
    }

    pub fn insert(&mut self, layer: Layer) {
        self.0 |= layer.bit();
    }

    #[must_use]
    pub const fn count(self) -> usize {
        self.0.count_ones() as usize
    }

    pub fn iter(self) -> impl Iterator<Item = Layer> {
        [Layer::Physical, Layer::L2, Layer::L3]
            .into_iter()
            .filter(move |layer| self.contains(*layer))
    }
}

impl Serialize for LayerMask {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut sequence = serializer.serialize_seq(Some(self.count()))?;
        for layer in self.iter() {
            sequence.serialize_element(&layer)?;
        }
        sequence.end()
    }
}

/// A world-space position in logical points at 100% zoom.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Device role used for deterministic layered placement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Core,
    Aggregation,
    Access,
    #[default]
    Unknown,
}

impl Tier {
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "core" => Some(Self::Core),
            "aggregation" => Some(Self::Aggregation),
            "access" => Some(Self::Access),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Aggregation => "aggregation",
            Self::Access => "access",
            Self::Unknown => "unknown",
        }
    }

    /// Layer row for known tiers; unknown devices have no fixed row.
    #[must_use]
    pub const fn layer_row(self) -> Option<usize> {
        match self {
            Self::Core => Some(0),
            Self::Aggregation => Some(1),
            Self::Access => Some(2),
            Self::Unknown => None,
        }
    }
}

/// Operational status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Up,
    Down,
    Degraded,
    #[default]
    Unknown,
}

impl Status {
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "degraded" => Some(Self::Degraded),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Degraded => "degraded",
            Self::Unknown => "unknown",
        }
    }
}

/// Link reachability direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Forward,
    Both,
}

impl Direction {
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "forward" => Some(Self::Forward),
            "both" => Some(Self::Both),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Forward => "forward",
            Self::Both => "both",
        }
    }
}

/// Source group record.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Group {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub extensions: Extensions,
}

/// Network device record.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub tier: Tier,
    pub status: Status,
    pub layers: LayerMask,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<Point>,
    pub extensions: Extensions,
}

/// Device port record.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Port {
    pub id: String,
    pub node_id: String,
    pub name: String,
    pub status: Status,
    pub extensions: Extensions,
}

/// Link record connecting two ports.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Link {
    pub id: String,
    /// Normalized display name. When omitted in source JSON, this equals `id`.
    pub name: String,
    pub layer: Layer,
    pub source_port: String,
    pub target_port: String,
    pub direction: Direction,
    pub status: Status,
    pub supports: Vec<String>,
    pub extensions: Extensions,
}

/// Immutable, normalized fact snapshot preserving source array order.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Snapshot {
    pub schema_version: String,
    pub network_id: String,
    pub name: String,
    pub groups: Arc<[Group]>,
    pub nodes: Arc<[Node]>,
    pub ports: Arc<[Port]>,
    pub links: Arc<[Link]>,
    pub extensions: Extensions,
}

impl Snapshot {
    /// Creates a valid zero-entity snapshot with all optional collections empty.
    #[must_use]
    pub fn empty(network_id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            network_id: network_id.into(),
            name: name.into(),
            groups: Arc::from([]),
            nodes: Arc::from([]),
            ports: Arc::from([]),
            links: Arc::from([]),
            extensions: Extensions::new(),
        }
    }
}
