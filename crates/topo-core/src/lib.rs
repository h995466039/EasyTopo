//! Core contracts and deterministic indexing for EasyTopo information packages v1.0.

pub mod datacom;
mod diagnostics;
pub mod draft;
mod index;
mod model;
mod parser;
mod validate;

use std::sync::Arc;

pub use diagnostics::{Diagnostic, DiagnosticCode, Diagnostics, Severity, DETAIL_RECORD_LIMIT};
pub use index::{
    AdjacencyDirection, AdjacencyEntry, GroupIndex, LayerBitset, LayerBitsetIterator, LinkEdge,
    LinkIndex, NetworkIndex, NodeIndex, PortIndex,
};
pub use model::{
    Direction, Extensions, Group, Layer, LayerMask, Link, Node, Point, Port, Snapshot, Status,
    Tier, SCHEMA_VERSION,
};

/// Default byte limit for standard input and plugin output (256 MiB).
pub const DEFAULT_MAX_BYTES: usize = 256 * 1024 * 1024;

/// Default total entity limit across groups, nodes, ports, and links.
pub const DEFAULT_MAX_ENTITIES: usize = 2_000_000;

/// Maximum allowed JSON nesting depth. The root object counts as depth 1.
pub const MAX_JSON_DEPTH: usize = 64;

/// Configurable resource limits for decoding and validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Maximum input size in bytes.
    pub max_bytes: usize,
    /// Maximum sum of groups, nodes, ports, and links.
    pub max_entities: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_bytes: DEFAULT_MAX_BYTES,
            max_entities: DEFAULT_MAX_ENTITIES,
        }
    }
}

impl Limits {
    /// Creates explicit limits.
    #[must_use]
    pub const fn new(max_bytes: usize, max_entities: usize) -> Self {
        Self {
            max_bytes,
            max_entities,
        }
    }
}

/// A validated, immutable snapshot together with its dense network index.
#[derive(Clone, Debug)]
pub struct ValidatedPackage {
    /// Immutable normalized facts preserving source array order and stable IDs.
    pub snapshot: Arc<Snapshot>,
    /// Dense index derived from `snapshot`.
    pub index: Arc<NetworkIndex>,
    /// Sparse networking-domain facts extracted once from optional extensions.
    pub datacom: Arc<datacom::Datacom>,
    /// Warnings produced while validating the package.
    pub diagnostics: Diagnostics,
}

impl ValidatedPackage {
    /// Returns the network identifier shared by the snapshot and index.
    #[must_use]
    pub fn network_id(&self) -> &str {
        &self.snapshot.network_id
    }
}

/// Decodes and validates a v1.0 information package from bytes.
///
/// Rejections return [`Diagnostics`] containing at least one error. Successful
/// validation may still carry warnings in [`ValidatedPackage::diagnostics`].
///
/// The cancellation callback is polled at stage boundaries and continuously
/// during parsing, semantic validation, and index construction.
pub fn validate_bytes(
    bytes: &[u8],
    limits: &Limits,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<ValidatedPackage, Diagnostics> {
    validate::validate_bytes(bytes, limits, cancel)
}

/// Reads and validates a v1.0 information package from a file.
///
/// File I/O failures are returned as [`Diagnostics`] with code `E_IO`.
/// Decode, limit, cancellation, and schema failures use their corresponding
/// diagnostic codes.
pub fn validate_file(
    path: impl AsRef<std::path::Path>,
    limits: &Limits,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<ValidatedPackage, Diagnostics> {
    validate::validate_file(path.as_ref(), limits, cancel)
}
