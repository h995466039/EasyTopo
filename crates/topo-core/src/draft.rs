//! Minimal graph draft compiler and standard-diagnostic pointer mapping.
//!
//! This module implements the draft -> standard v1.0 expansion rules defined in
//! `docs/design/open-parser/02-parser-design.md` §4. The draft is not a new file
//! format: callers pass raw draft JSON bytes to [`compile_draft`], which expands
//! and re-validates the result through the existing [`crate::validate_bytes`]
//! entry point. [`OriginIndex`] is an opaque library-internal provenance index
//! used by [`map_standard_diagnostic`] to map standard diagnostics back to the
//! original draft JSON Pointers.

use crate::diagnostics::{Diagnostic, DiagnosticCode, Diagnostics, DETAIL_RECORD_LIMIT};
use crate::model::{Direction, Layer};
use crate::parser::{json_to_value, ObjectMember, ParsedValue, Span};
use crate::validate::{
    array_member, cancel_diagnostic, check_unknown_fields, child_pointer, decode_json,
    emit_expected_object, find_member, read_direction, read_layer, required_member, DetailSink,
};
use crate::{validate_bytes, Limits, ValidatedPackage};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::{self, Write as _};

const DRAFT_VERSION: &str = "1.0";
const DRAFT_ENTITY_KEYS: [&str; 3] = ["devices", "endpoints", "links"];
const EVIDENCE_NAMESPACE: &str = "org.easytopo.evidence";

/// Outcome of compiling a draft.
///
/// On success `package` contains the expanded standard package that passed the
/// existing `validate_bytes` re-validation, and `diagnostics` contains draft
/// warnings plus standard diagnostics. On draft-layer or standard re-validation
/// failure `package` is `None`. When standard re-validation fails, `origin` is
/// still populated so callers can map the returned standard diagnostics back to
/// draft pointers with [`map_standard_diagnostic`].
#[derive(Clone, Debug)]
pub struct DraftCompileOutcome {
    /// Expanded standard package; present only when all validation passed.
    pub package: Option<ValidatedPackage>,
    /// Combined draft-layer and standard diagnostics.
    pub diagnostics: Diagnostics,
    /// Provenance from expanded standard entities and fields to draft pointers.
    pub origin: OriginIndex,
}

/// Opaque provenance index built while expanding a mutated draft.
///
/// The index retains the expanded (ID-sorted) index -> stable ID tables for
/// nodes, ports, and links, plus each entity's draft object pointer and the
/// actual draft field origins used for diagnostics mapping.
#[derive(Clone, Debug)]
pub struct OriginIndex {
    node_ids: Vec<String>,
    port_ids: Vec<String>,
    link_ids: Vec<String>,
    devices: HashMap<String, DeviceOrigin>,
    endpoints: HashMap<String, EndpointOrigin>,
    links: HashMap<String, LinkOrigin>,
}

impl OriginIndex {
    fn empty() -> Self {
        Self {
            node_ids: Vec::new(),
            port_ids: Vec::new(),
            link_ids: Vec::new(),
            devices: HashMap::new(),
            endpoints: HashMap::new(),
            links: HashMap::new(),
        }
    }

    /// Returns the stable node ID at a sorted expanded `/nodes/<index>` position.
    #[must_use]
    pub fn node_id_at(&self, expanded_index: usize) -> Option<&str> {
        self.node_ids.get(expanded_index).map(String::as_str)
    }

    /// Returns the stable port ID at a sorted expanded `/ports/<index>` position.
    #[must_use]
    pub fn port_id_at(&self, expanded_index: usize) -> Option<&str> {
        self.port_ids.get(expanded_index).map(String::as_str)
    }

    /// Returns the stable link ID at a sorted expanded `/links/<index>` position.
    #[must_use]
    pub fn link_id_at(&self, expanded_index: usize) -> Option<&str> {
        self.link_ids.get(expanded_index).map(String::as_str)
    }

    fn base_pointer_for_id(&self, id: &str) -> Option<String> {
        if let Some(device) = self.devices.get(id) {
            return Some(format!("/devices/{}", device.draft_index));
        }
        if let Some(endpoint) = self.endpoints.get(id) {
            return Some(format!("/endpoints/{}", endpoint.draft_index));
        }
        self.links
            .get(id)
            .map(|link| format!("/links/{}", link.draft_index))
    }
}

#[derive(Clone, Debug)]
struct DeviceOrigin {
    draft_index: usize,
    layer_sources: Vec<String>,
    layer_element_origins: BTreeMap<String, Vec<String>>,
    expanded_layer_values: Vec<Option<String>>,
}

#[derive(Clone, Debug)]
struct EndpointOrigin {
    draft_index: usize,
}

#[derive(Clone, Debug)]
struct LinkOrigin {
    draft_index: usize,
    source_field: LinkField,
    target_field: LinkField,
}

#[derive(Clone, Copy, Debug)]
enum LinkField {
    From,
    To,
}

/// Reason a standard diagnostic could not be mapped to a draft pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnmappedReason {
    /// The diagnostic targets a host default or host constant that the draft
    /// cannot express.
    HostDefault,
    /// The diagnostic has no pointer/entity_id, or points at an entity that is
    /// not present in this expansion.
    UnknownEntity,
    /// The diagnostic carries neither a pointer nor an entity_id.
    NoPointer,
}

impl UnmappedReason {
    /// Returns the stable contract string for this reason.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HostDefault => "host-default",
            Self::UnknownEntity => "unknown-entity",
            Self::NoPointer => "no-pointer",
        }
    }
}

impl fmt::Display for UnmappedReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Result of mapping one standard diagnostic back to draft pointers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticMapping {
    /// Ordered, deduplicated draft JSON Pointers; empty when unmapped.
    pub draft_pointers: Vec<String>,
    /// Populated only when `draft_pointers` is empty.
    pub unmapped_reason: Option<UnmappedReason>,
}

/// Compiles a minimal graph draft (raw UTF-8 JSON bytes) into a standard v1.0
/// package.
///
/// Decoding reuses the standard strict JSON parser (BOM/UTF-8, duplicate keys,
/// depth/entity limits, source locations). Draft structure, identifiers,
/// references, deterministic link ID derivation, layer derivation, and defaults
/// follow `02-parser-design.md` §4.3. The expanded package is always revalidated
/// through [`crate::validate_bytes`]; no second standard validator exists here.
#[must_use]
pub fn compile_draft(
    bytes: &[u8],
    limits: &Limits,
    cancel: &(dyn Fn() -> bool + Sync),
) -> DraftCompileOutcome {
    let root = match decode_json(bytes, limits, cancel, &DRAFT_ENTITY_KEYS) {
        Ok(root) => root,
        Err(diagnostics) => return failed(diagnostics, OriginIndex::empty()),
    };
    if cancel() {
        return failed(
            cancel_diagnostic("draft", Some(root.span)),
            OriginIndex::empty(),
        );
    }

    let mut sink = DetailSink::new();
    let parsed = match parse_draft(&root, &mut sink, cancel) {
        Ok(parsed) => parsed,
        Err(diagnostics) => return failed(diagnostics, OriginIndex::empty()),
    };
    if sink.has_errors() {
        return failed(sink.finish(), OriginIndex::empty());
    }
    let Some(parsed) = parsed else {
        return failed(sink.finish(), OriginIndex::empty());
    };

    let expansion = match expand_draft(&parsed, &mut sink, cancel) {
        Ok(expansion) => expansion,
        Err(diagnostics) => return failed(diagnostics, OriginIndex::empty()),
    };
    let draft_diagnostics = sink.finish();

    let expanded_bytes = match serde_json::to_vec(&expansion.expanded) {
        Ok(bytes) => bytes,
        Err(error) => {
            let diagnostic = Diagnostics::single(
                Diagnostic::error(
                    DiagnosticCode::Schema,
                    format!("failed to serialize expanded draft for validation: {error}"),
                )
                .with_entry("stage=draft-expansion"),
            );
            return failed(
                combine_diagnostics(draft_diagnostics, &diagnostic),
                expansion.origin,
            );
        }
    };

    match validate_bytes(&expanded_bytes, limits, cancel) {
        Ok(mut package) => {
            let diagnostics = combine_diagnostics(draft_diagnostics, &package.diagnostics);
            package.diagnostics = diagnostics.clone();
            DraftCompileOutcome {
                package: Some(package),
                diagnostics,
                origin: expansion.origin,
            }
        }
        Err(standard_diagnostics) => DraftCompileOutcome {
            diagnostics: combine_diagnostics(draft_diagnostics, &standard_diagnostics),
            package: None,
            origin: expansion.origin,
        },
    }
}

fn failed(diagnostics: Diagnostics, origin: OriginIndex) -> DraftCompileOutcome {
    DraftCompileOutcome {
        package: None,
        diagnostics,
        origin,
    }
}

fn combine_diagnostics(mut draft: Diagnostics, standard: &Diagnostics) -> Diagnostics {
    if draft.records.len() < DETAIL_RECORD_LIMIT {
        let remaining = DETAIL_RECORD_LIMIT - draft.records.len();
        draft
            .records
            .extend(standard.records.iter().take(remaining).cloned());
    }
    draft.total_count += standard.total_count;
    draft.error_count += standard.error_count;
    draft.warning_count += standard.warning_count;
    draft.info_count += standard.info_count;
    for (code, count) in &standard.counts_by_code {
        *draft.counts_by_code.entry(code.clone()).or_insert(0) += *count;
    }
    draft.omitted_count = draft.total_count.saturating_sub(draft.records.len());
    if draft.error_summary.is_none() {
        draft.error_summary = standard.error_summary.clone();
    }
    draft
}

/// Maps one standard package diagnostic back to original draft JSON Pointers.
///
/// Mapping uses the entity index in `pointer` to recover the entity stable ID
/// from [`OriginIndex`], then the actual recorded draft field origin for that
/// ID. It never rewrites the standard diagnostic's code/pointer/entry/message.
#[must_use]
pub fn map_standard_diagnostic(origin: &OriginIndex, diagnostic: &Diagnostic) -> DiagnosticMapping {
    let pointer = diagnostic.pointer.as_deref();
    if pointer.is_none() || matches!(pointer, Some("" | "/")) {
        return map_root_diagnostic(origin, diagnostic);
    }
    let Some(segments) = parse_pointer(pointer.unwrap_or_default()) else {
        return unmapped(UnmappedReason::UnknownEntity);
    };
    let Some(first) = segments.first() else {
        return map_root_diagnostic(origin, diagnostic);
    };
    match first.decoded.as_str() {
        "network_id" if segments.len() == 1 => mapped(vec!["/network_id".to_owned()]),
        "name" if segments.len() == 1 => mapped(vec!["/name".to_owned()]),
        "schema_version" => unmapped(UnmappedReason::HostDefault),
        "extensions" => map_root_extensions(pointer.unwrap_or_default(), &segments),
        "groups" => {
            if segments.len() == 1 {
                unmapped(UnmappedReason::HostDefault)
            } else {
                unmapped(UnmappedReason::UnknownEntity)
            }
        }
        "nodes" => map_entity(origin, EntityKind::Node, &segments),
        "ports" => map_entity(origin, EntityKind::Port, &segments),
        "links" => map_entity(origin, EntityKind::Link, &segments),
        _ => unmapped(UnmappedReason::UnknownEntity),
    }
}

fn map_root_diagnostic(origin: &OriginIndex, diagnostic: &Diagnostic) -> DiagnosticMapping {
    if let Some(entity_id) = diagnostic.entity_id.as_deref() {
        return origin.base_pointer_for_id(entity_id).map_or_else(
            || unmapped(UnmappedReason::UnknownEntity),
            |pointer| mapped(vec![pointer]),
        );
    }
    unmapped(UnmappedReason::NoPointer)
}

#[derive(Clone, Debug)]
struct PointerSegment {
    raw: String,
    decoded: String,
}

fn parse_pointer(pointer: &str) -> Option<Vec<PointerSegment>> {
    if !pointer.starts_with('/') {
        return None;
    }
    let mut segments = Vec::new();
    for raw in pointer[1..].split('/') {
        let decoded = decode_pointer_segment(raw)?;
        segments.push(PointerSegment {
            raw: raw.to_owned(),
            decoded,
        });
    }
    Some(segments)
}

fn decode_pointer_segment(raw: &str) -> Option<String> {
    let mut output = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(character) = chars.next() {
        if character == '~' {
            match chars.next()? {
                '0' => output.push('~'),
                '1' => output.push('/'),
                _ => return None,
            }
        } else {
            output.push(character);
        }
    }
    Some(output)
}

fn map_root_extensions(pointer: &str, segments: &[PointerSegment]) -> DiagnosticMapping {
    if segments.len() <= 1 {
        return mapped(vec!["/extensions".to_owned()]);
    }
    let namespace = segments[1].decoded.as_str();
    if namespace != EVIDENCE_NAMESPACE {
        return mapped(vec![pointer.to_owned()]);
    }
    let suffix = pointer_suffix(&segments[2..]);
    let original_tail = segments[1..]
        .iter()
        .map(|segment| segment.raw.as_str())
        .collect::<Vec<_>>()
        .join("/");
    mapped(vec![
        format!("/evidence{suffix}"),
        format!("/extensions/{original_tail}"),
    ])
}

fn pointer_suffix(segments: &[PointerSegment]) -> String {
    if segments.is_empty() {
        return String::new();
    }
    let joined = segments
        .iter()
        .map(|segment| segment.raw.as_str())
        .collect::<Vec<_>>()
        .join("/");
    format!("/{joined}")
}

fn append_raw_suffix(base: &str, segments: &[PointerSegment]) -> String {
    format!("{base}{}", pointer_suffix(segments))
}

#[derive(Clone, Copy, Debug)]
enum EntityKind {
    Node,
    Port,
    Link,
}

fn map_entity(
    origin: &OriginIndex,
    kind: EntityKind,
    segments: &[PointerSegment],
) -> DiagnosticMapping {
    let Some(expanded_index) = segments
        .get(1)
        .and_then(|segment| segment.decoded.parse::<usize>().ok())
    else {
        return unmapped(UnmappedReason::UnknownEntity);
    };
    match kind {
        EntityKind::Node => {
            let Some(id) = origin.node_ids.get(expanded_index) else {
                return unmapped(UnmappedReason::UnknownEntity);
            };
            let Some(entity) = origin.devices.get(id) else {
                return unmapped(UnmappedReason::UnknownEntity);
            };
            map_node(entity, segments)
        }
        EntityKind::Port => {
            let Some(id) = origin.port_ids.get(expanded_index) else {
                return unmapped(UnmappedReason::UnknownEntity);
            };
            let Some(entity) = origin.endpoints.get(id) else {
                return unmapped(UnmappedReason::UnknownEntity);
            };
            map_port(entity, segments)
        }
        EntityKind::Link => {
            let Some(id) = origin.link_ids.get(expanded_index) else {
                return unmapped(UnmappedReason::UnknownEntity);
            };
            let Some(entity) = origin.links.get(id) else {
                return unmapped(UnmappedReason::UnknownEntity);
            };
            map_link(entity, segments)
        }
    }
}

fn map_node(device: &DeviceOrigin, segments: &[PointerSegment]) -> DiagnosticMapping {
    let base = format!("/devices/{}", device.draft_index);
    if segments.len() == 2 {
        return mapped(vec![base]);
    }
    let field = segments[2].decoded.as_str();
    match field {
        "id" if segments.len() == 3 => mapped(vec![format!("{base}/id")]),
        "name" if segments.len() == 3 => mapped(vec![format!("{base}/name")]),
        "layers" => {
            if segments.len() == 3 {
                if device.layer_sources.is_empty() {
                    unmapped(UnmappedReason::HostDefault)
                } else {
                    mapped(device.layer_sources.clone())
                }
            } else if segments.len() == 4 {
                let Some(layer_index) = segments[3].decoded.parse::<usize>().ok() else {
                    return unmapped(UnmappedReason::HostDefault);
                };
                let Some(Some(value)) = device.expanded_layer_values.get(layer_index) else {
                    return unmapped(UnmappedReason::HostDefault);
                };
                device.layer_element_origins.get(value).map_or_else(
                    || unmapped(UnmappedReason::HostDefault),
                    |pointers| mapped(pointers.clone()),
                )
            } else {
                unmapped(UnmappedReason::HostDefault)
            }
        }
        _ => unmapped(UnmappedReason::HostDefault),
    }
}

fn map_port(endpoint: &EndpointOrigin, segments: &[PointerSegment]) -> DiagnosticMapping {
    let base = format!("/endpoints/{}", endpoint.draft_index);
    if segments.len() == 2 {
        return mapped(vec![base]);
    }
    if segments.len() != 3 {
        return unmapped(UnmappedReason::HostDefault);
    }
    let field = segments[2].decoded.as_str();
    let pointer = match field {
        "id" => format!("{base}/id"),
        "node_id" => format!("{base}/device"),
        "name" => format!("{base}/label"),
        "status" => format!("{base}/status"),
        _ => return unmapped(UnmappedReason::HostDefault),
    };
    mapped(vec![pointer])
}

fn map_link(link: &LinkOrigin, segments: &[PointerSegment]) -> DiagnosticMapping {
    let base = format!("/links/{}", link.draft_index);
    if segments.len() == 2 {
        return mapped(vec![base]);
    }
    let field = segments[2].decoded.as_str();
    match field {
        "id" if segments.len() == 3 => mapped(vec![format!("{base}/id")]),
        "layer" if segments.len() == 3 => mapped(vec![format!("{base}/layer")]),
        "direction" if segments.len() == 3 => mapped(vec![format!("{base}/direction")]),
        "status" if segments.len() == 3 => mapped(vec![format!("{base}/status")]),
        "source_port" if segments.len() == 3 => {
            mapped(vec![link_field_pointer(&base, link.source_field)])
        }
        "target_port" if segments.len() == 3 => {
            mapped(vec![link_field_pointer(&base, link.target_field)])
        }
        "supports" => mapped(vec![append_raw_suffix(
            &format!("{base}/supports"),
            &segments[3..],
        )]),
        "extensions" => mapped(vec![append_raw_suffix(
            &format!("{base}/extensions"),
            &segments[3..],
        )]),
        _ => unmapped(UnmappedReason::HostDefault),
    }
}

fn link_field_pointer(base: &str, field: LinkField) -> String {
    match field {
        LinkField::From => format!("{base}/from"),
        LinkField::To => format!("{base}/to"),
    }
}

fn mapped(pointers: Vec<String>) -> DiagnosticMapping {
    let ordered = pointers.into_iter().collect::<BTreeSet<_>>();
    DiagnosticMapping {
        draft_pointers: ordered.into_iter().collect(),
        unmapped_reason: None,
    }
}

fn unmapped(reason: UnmappedReason) -> DiagnosticMapping {
    DiagnosticMapping {
        draft_pointers: Vec::new(),
        unmapped_reason: Some(reason),
    }
}

// ---------------------------------------------------------------------------
// Draft parsing, validation, and expansion
// ---------------------------------------------------------------------------

struct RawDraft {
    network_id: Option<String>,
    name: Option<Value>,
    extensions: Option<Map<String, Value>>,
    evidence: Option<Map<String, Value>>,
    devices: Vec<RawDevice>,
    endpoints: Vec<RawEndpoint>,
    links: Vec<RawLink>,
}

struct RawDevice {
    index: usize,
    span: Span,
    id: String,
    id_span: Span,
    name: Option<Value>,
    layers: Option<Value>,
}

struct RawEndpoint {
    index: usize,
    span: Span,
    id: String,
    id_span: Span,
    device: Option<String>,
    device_span: Span,
    label: Option<Value>,
    status: Option<Value>,
}

struct RawLink {
    index: usize,
    span: Span,
    id_input: LinkIdInput,
    resolved_id: Option<String>,
    resolved_id_span: Span,
    from: Option<String>,
    from_span: Option<Span>,
    to: Option<String>,
    to_span: Option<Span>,
    layer: Option<Layer>,
    direction: Option<Direction>,
    status: Option<Value>,
    supports: Option<Value>,
    extensions: Option<Value>,
}

enum LinkIdInput {
    Absent,
    Invalid,
    Explicit { id: String, span: Span },
}

fn parse_draft(
    root: &ParsedValue,
    sink: &mut DetailSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<RawDraft>, Diagnostics> {
    let Some(members) = root.as_object() else {
        let diagnostic = Diagnostic::error(
            DiagnosticCode::Schema,
            "root value must be an object containing a minimal graph draft 1.0",
        )
        .with_pointer("")
        .with_entry("expected=object");
        sink.add(Some(root.span), diagnostic);
        return Ok(None);
    };

    if let Some(diagnostics) = draft_version_error(members) {
        return Err(diagnostics);
    }

    check_unknown_fields(
        members,
        &[
            "draft_version",
            "network_id",
            "name",
            "devices",
            "endpoints",
            "links",
            "extensions",
            "evidence",
        ],
        "",
        sink,
    );
    validate_draft_version_field(members, root.span, sink);

    let network_member = required_member(members, "network_id", "", root.span, sink);
    let network_id = network_member.and_then(|member| {
        expect_string(
            &member.value,
            &child_pointer("", "network_id"),
            "expected=string",
            sink,
        )
    });
    let name = find_member(members, "name").map(|member| json_to_value(&member.value));
    let extensions = optional_object(members, "extensions", sink);
    let evidence = optional_object(members, "evidence", sink);

    let device_values = array_member(members, "devices", true, "", root.span, sink).unwrap_or(&[]);
    let endpoint_values =
        array_member(members, "endpoints", true, "", root.span, sink).unwrap_or(&[]);
    let link_values = array_member(members, "links", true, "", root.span, sink).unwrap_or(&[]);

    let mut devices = Vec::new();
    for (index, value) in device_values.iter().enumerate() {
        if index % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("draft", Some(value.span)));
        }
        if let Some(device) = parse_device(value, index, sink) {
            devices.push(device);
        }
    }
    let mut endpoints = Vec::new();
    for (index, value) in endpoint_values.iter().enumerate() {
        if index % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("draft", Some(value.span)));
        }
        if let Some(endpoint) = parse_endpoint(value, index, sink) {
            endpoints.push(endpoint);
        }
    }
    let mut links = Vec::new();
    for (index, value) in link_values.iter().enumerate() {
        if index % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("draft", Some(value.span)));
        }
        if let Some(link) = parse_link(value, index, sink) {
            links.push(link);
        }
    }

    let mut draft = RawDraft {
        network_id,
        name,
        extensions,
        evidence,
        devices,
        endpoints,
        links,
    };
    validate_draft_ids_and_refs(&mut draft, sink, cancel)?;
    Ok(Some(draft))
}

fn draft_version_error(members: &[ObjectMember]) -> Option<Diagnostics> {
    let member = find_member(members, "draft_version")?;
    let value = member.value.as_str()?;
    if value == DRAFT_VERSION {
        return None;
    }
    let diagnostic = Diagnostic::error(
        DiagnosticCode::OutputVersion,
        format!("unsupported draft_version {value:?}; supported version is {DRAFT_VERSION:?}"),
    )
    .with_pointer("/draft_version")
    .with_entry(format!("encountered={value},supported={DRAFT_VERSION}"))
    .with_location(member.value.span.line, member.value.span.column);
    Some(Diagnostics::single(diagnostic))
}

fn validate_draft_version_field(members: &[ObjectMember], root_span: Span, sink: &mut DetailSink) {
    let member = required_member(members, "draft_version", "", root_span, sink);
    let Some(member) = member else {
        return;
    };
    if member.value.as_str().is_none() {
        sink.add(
            Some(member.value.span),
            Diagnostic::error(
                DiagnosticCode::Schema,
                format!("field `draft_version` must be the string {DRAFT_VERSION:?}"),
            )
            .with_pointer("/draft_version")
            .with_entry("expected=string,const=1.0"),
        );
    }
}

fn optional_object(
    members: &[ObjectMember],
    key: &str,
    sink: &mut DetailSink,
) -> Option<Map<String, Value>> {
    let member = find_member(members, key)?;
    if member.value.as_object().is_none() {
        emit_expected_object(&member.value, &child_pointer("", key), sink);
        return None;
    }
    match json_to_value(&member.value) {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn expect_string(
    value: &ParsedValue,
    pointer: &str,
    entry: &str,
    sink: &mut DetailSink,
) -> Option<String> {
    match value.as_str() {
        Some(text) => Some(text.to_owned()),
        None => {
            sink.add(
                Some(value.span),
                Diagnostic::error(DiagnosticCode::Schema, "field must be a string")
                    .with_pointer(pointer.to_owned())
                    .with_entry(entry.to_owned()),
            );
            None
        }
    }
}

fn parse_device(value: &ParsedValue, index: usize, sink: &mut DetailSink) -> Option<RawDevice> {
    let base = format!("/devices/{index}");
    let Some(members) = value.as_object() else {
        emit_expected_object(value, &base, sink);
        return None;
    };
    check_unknown_fields(members, &["id", "name", "layers"], &base, sink);
    let id_member = required_member(members, "id", &base, value.span, sink);
    let id = id_member.and_then(|member| {
        expect_string(
            &member.value,
            &child_pointer(&base, "id"),
            "expected=string",
            sink,
        )
    });
    let name = find_member(members, "name").map(|member| json_to_value(&member.value));
    let layers = find_member(members, "layers").map(|member| json_to_value(&member.value));
    let id = id?;
    Some(RawDevice {
        index,
        span: value.span,
        id_span: id_member.map_or(value.span, |member| member.value.span),
        id,
        name,
        layers,
    })
}

fn parse_endpoint(value: &ParsedValue, index: usize, sink: &mut DetailSink) -> Option<RawEndpoint> {
    let base = format!("/endpoints/{index}");
    let Some(members) = value.as_object() else {
        emit_expected_object(value, &base, sink);
        return None;
    };
    check_unknown_fields(members, &["id", "device", "label", "status"], &base, sink);
    let id_member = required_member(members, "id", &base, value.span, sink);
    let id = id_member.and_then(|member| {
        expect_string(
            &member.value,
            &child_pointer(&base, "id"),
            "expected=string",
            sink,
        )
    });
    let device_member = required_member(members, "device", &base, value.span, sink);
    let device = device_member.and_then(|member| {
        expect_string(
            &member.value,
            &child_pointer(&base, "device"),
            "expected=string",
            sink,
        )
    });
    let label = find_member(members, "label").map(|member| json_to_value(&member.value));
    let status = find_member(members, "status").map(|member| json_to_value(&member.value));
    let id = id?;
    Some(RawEndpoint {
        index,
        span: value.span,
        id_span: id_member.map_or(value.span, |member| member.value.span),
        id,
        device,
        device_span: device_member.map_or(value.span, |member| member.value.span),
        label,
        status,
    })
}

fn parse_link(value: &ParsedValue, index: usize, sink: &mut DetailSink) -> Option<RawLink> {
    let base = format!("/links/{index}");
    let Some(members) = value.as_object() else {
        emit_expected_object(value, &base, sink);
        return None;
    };
    check_unknown_fields(
        members,
        &[
            "id",
            "from",
            "to",
            "layer",
            "direction",
            "status",
            "supports",
            "extensions",
        ],
        &base,
        sink,
    );
    let id_input = match find_member(members, "id") {
        None => LinkIdInput::Absent,
        Some(member) => match member.value.as_str() {
            Some(id) => LinkIdInput::Explicit {
                id: id.to_owned(),
                span: member.value.span,
            },
            None => {
                sink.add(
                    Some(member.value.span),
                    Diagnostic::error(DiagnosticCode::Schema, "identifier must be a string")
                        .with_pointer(child_pointer(&base, "id"))
                        .with_entry("expected=string"),
                );
                LinkIdInput::Invalid
            }
        },
    };
    let from_member = required_member(members, "from", &base, value.span, sink);
    let from = from_member.and_then(|member| {
        expect_string(
            &member.value,
            &child_pointer(&base, "from"),
            "expected=string",
            sink,
        )
    });
    let to_member = required_member(members, "to", &base, value.span, sink);
    let to = to_member.and_then(|member| {
        expect_string(
            &member.value,
            &child_pointer(&base, "to"),
            "expected=string",
            sink,
        )
    });
    let layer = match find_member(members, "layer") {
        None => Some(Layer::Physical),
        Some(member) => read_layer(&member.value, &child_pointer(&base, "layer"), sink),
    };
    let direction = match find_member(members, "direction") {
        None => Some(Direction::Both),
        Some(member) => read_direction(&member.value, &child_pointer(&base, "direction"), sink),
    };
    let status = find_member(members, "status").map(|member| json_to_value(&member.value));
    let supports = find_member(members, "supports").map(|member| json_to_value(&member.value));
    let extensions = find_member(members, "extensions").map(|member| json_to_value(&member.value));
    Some(RawLink {
        index,
        span: value.span,
        id_input,
        resolved_id: None,
        resolved_id_span: value.span,
        from,
        from_span: from_member.map(|member| member.value.span),
        to,
        to_span: to_member.map(|member| member.value.span),
        layer,
        direction,
        status,
        supports,
        extensions,
    })
}

fn validate_draft_ids_and_refs(
    draft: &mut RawDraft,
    sink: &mut DetailSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), Diagnostics> {
    let mut first_devices: HashMap<String, usize> = HashMap::with_capacity(draft.devices.len());
    for (ordinal, device) in draft.devices.iter().enumerate() {
        if ordinal % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("draft", Some(device.span)));
        }
        if let Some(&first_index) = first_devices.get(&device.id) {
            emit_duplicate_id(
                "devices",
                device.index,
                first_index,
                &device.id,
                device.id_span,
                sink,
            );
        } else {
            first_devices.insert(device.id.clone(), device.index);
        }
    }
    let device_ids = first_devices.keys().cloned().collect::<HashSet<_>>();

    let mut first_endpoints: HashMap<String, usize> = HashMap::with_capacity(draft.endpoints.len());
    for (ordinal, endpoint) in draft.endpoints.iter().enumerate() {
        if ordinal % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("draft", Some(endpoint.span)));
        }
        if let Some(&first_index) = first_endpoints.get(&endpoint.id) {
            emit_duplicate_id(
                "endpoints",
                endpoint.index,
                first_index,
                &endpoint.id,
                endpoint.id_span,
                sink,
            );
        } else {
            first_endpoints.insert(endpoint.id.clone(), endpoint.index);
        }
    }
    let endpoint_ids = first_endpoints.keys().cloned().collect::<HashSet<_>>();

    for (ordinal, link) in draft.links.iter_mut().enumerate() {
        if ordinal % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("draft", Some(link.span)));
        }
        let resolved = match &link.id_input {
            LinkIdInput::Explicit { id, span } => Some((id.clone(), *span)),
            LinkIdInput::Invalid => None,
            LinkIdInput::Absent => match (
                link.from.as_deref(),
                link.to.as_deref(),
                link.layer,
                link.direction,
            ) {
                (Some(from), Some(to), Some(layer), Some(direction)) => {
                    Some((derive_draft_link_id(from, to, layer, direction), link.span))
                }
                _ => None,
            },
        };
        if let Some((id, span)) = resolved {
            link.resolved_id = Some(id);
            link.resolved_id_span = span;
        }
    }

    let mut first_links: HashMap<String, usize> = HashMap::with_capacity(draft.links.len());
    for (ordinal, link) in draft.links.iter().enumerate() {
        if ordinal % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("draft", Some(link.span)));
        }
        if let Some(id) = &link.resolved_id {
            if let Some(&first_index) = first_links.get(id) {
                emit_duplicate_id(
                    "links",
                    link.index,
                    first_index,
                    id,
                    link.resolved_id_span,
                    sink,
                );
            } else {
                first_links.insert(id.clone(), link.index);
            }
        }
    }

    for (ordinal, endpoint) in draft.endpoints.iter().enumerate() {
        if ordinal % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("draft", Some(endpoint.span)));
        }
        let Some(device_id) = endpoint.device.as_deref() else {
            continue;
        };
        if device_ids.contains(device_id) {
            continue;
        }
        let diagnostic = Diagnostic::error(
            DiagnosticCode::Reference,
            format!(
                "endpoint {:?} references missing device {device_id:?}",
                endpoint.id
            ),
        )
        .with_pointer(format!("/endpoints/{}/device", endpoint.index))
        .with_entry(device_id.to_owned())
        .with_entity_id(endpoint.id.clone());
        sink.add(Some(endpoint.device_span), diagnostic);
    }

    for (ordinal, link) in draft.links.iter().enumerate() {
        if ordinal % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("draft", Some(link.span)));
        }
        if let Some(from) = link.from.as_deref() {
            if !endpoint_ids.contains(from) {
                emit_missing_link_endpoint(
                    link,
                    "from",
                    from,
                    link.from_span.unwrap_or(link.span),
                    sink,
                );
            }
        }
        if let Some(to) = link.to.as_deref() {
            if !endpoint_ids.contains(to) {
                emit_missing_link_endpoint(link, "to", to, link.to_span.unwrap_or(link.span), sink);
            }
        }
    }

    Ok(())
}

fn emit_duplicate_id(
    collection: &str,
    index: usize,
    first_index: usize,
    id: &str,
    span: Span,
    sink: &mut DetailSink,
) {
    let pointer = format!("/{collection}/{index}/id");
    let entry = format!("/{collection}/{first_index}/id");
    sink.add(
        Some(span),
        Diagnostic::error(
            DiagnosticCode::Duplicate,
            format!("duplicate {collection} ID {id:?}; first declaration is at {entry}"),
        )
        .with_pointer(pointer)
        .with_entry(entry)
        .with_entity_id(id.to_owned()),
    );
}

fn emit_missing_link_endpoint(
    link: &RawLink,
    endpoint_name: &str,
    endpoint_id: &str,
    span: Span,
    sink: &mut DetailSink,
) {
    let label = link.resolved_id.as_deref().unwrap_or("<unknown>");
    let mut diagnostic = Diagnostic::error(
        DiagnosticCode::Reference,
        format!("link {label:?} references missing {endpoint_name} endpoint {endpoint_id:?}"),
    )
    .with_pointer(format!("/links/{}/{endpoint_name}", link.index))
    .with_entry(endpoint_id.to_owned());
    if let Some(id) = &link.resolved_id {
        diagnostic = diagnostic.with_entity_id(id.clone());
    }
    sink.add(Some(span), diagnostic);
}

fn derive_draft_link_id(from: &str, to: &str, layer: Layer, direction: Direction) -> String {
    let (u, v) = match direction {
        Direction::Forward => (from, to),
        Direction::Both => {
            if from.as_bytes() <= to.as_bytes() {
                (from, to)
            } else {
                (to, from)
            }
        }
    };
    let mut payload = String::from("easytopo.draft-link.v1\n");
    encode_length_prefixed(&mut payload, u);
    encode_length_prefixed(&mut payload, v);
    encode_length_prefixed(&mut payload, layer.as_str());
    encode_length_prefixed(&mut payload, direction.as_str());
    let digest = Sha256::digest(payload.as_bytes());
    let mut hex = String::with_capacity(16);
    for byte in digest.iter().take(8) {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    format!("draft-{hex}")
}

fn encode_length_prefixed(payload: &mut String, field: &str) {
    let _ = write!(payload, "{}:{field}", field.len());
}

struct DraftExpansion {
    expanded: Value,
    origin: OriginIndex,
}

struct NodeBuild {
    id: String,
    value: Value,
    origin: DeviceOrigin,
}

struct PortBuild {
    id: String,
    value: Value,
    origin: EndpointOrigin,
}

struct LinkBuild {
    id: String,
    value: Value,
    origin: LinkOrigin,
}

struct LayerDerivation {
    expanded_value: Value,
    expanded_layer_values: Vec<Option<String>>,
    layer_sources: Vec<String>,
    layer_element_origins: BTreeMap<String, Vec<String>>,
    defaulted: bool,
}

fn expand_draft(
    draft: &RawDraft,
    sink: &mut DetailSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<DraftExpansion, Diagnostics> {
    let network_id = draft
        .network_id
        .clone()
        .expect("draft validation guarantees a network_id");
    let mut endpoint_devices: HashMap<&str, &str> = HashMap::with_capacity(draft.endpoints.len());
    for endpoint in &draft.endpoints {
        let device = endpoint
            .device
            .as_deref()
            .expect("draft validation guarantees endpoint.device");
        endpoint_devices.insert(endpoint.id.as_str(), device);
    }

    let mut contributions: HashMap<String, BTreeMap<usize, Layer>> = HashMap::new();
    for (ordinal, link) in draft.links.iter().enumerate() {
        if ordinal % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("expansion", Some(link.span)));
        }
        let from = link
            .from
            .as_deref()
            .expect("draft validation guarantees link.from");
        let to = link
            .to
            .as_deref()
            .expect("draft validation guarantees link.to");
        let layer = link.layer.expect("draft validation guarantees link.layer");
        let from_device = endpoint_devices
            .get(from)
            .copied()
            .expect("draft validation guarantees link.from endpoint");
        let to_device = endpoint_devices
            .get(to)
            .copied()
            .expect("draft validation guarantees link.to endpoint");
        contributions
            .entry(from_device.to_owned())
            .or_default()
            .insert(link.index, layer);
        contributions
            .entry(to_device.to_owned())
            .or_default()
            .insert(link.index, layer);
    }

    let empty_contributions = BTreeMap::new();
    let mut node_builds = Vec::with_capacity(draft.devices.len());
    for device in &draft.devices {
        let device_contributions = contributions
            .get(&device.id)
            .unwrap_or(&empty_contributions);
        let layers = derive_device_layers(device, device_contributions);
        if layers.defaulted {
            sink.add(
                Some(device.span),
                Diagnostic::warning(
                    DiagnosticCode::DraftDefaultLayer,
                    format!(
                        "device {:?} has no explicit layers and no connected links; defaulting layers to [\"physical\"]",
                        device.id
                    ),
                )
                .with_pointer(format!("/devices/{}", device.index))
                .with_entry("layers=default")
                .with_entity_id(device.id.clone()),
            );
        }
        let mut node = Map::new();
        node.insert("id".to_owned(), Value::String(device.id.clone()));
        node.insert(
            "name".to_owned(),
            device
                .name
                .clone()
                .unwrap_or_else(|| Value::String(device.id.clone())),
        );
        node.insert("tier".to_owned(), Value::String("unknown".to_owned()));
        node.insert("status".to_owned(), Value::String("unknown".to_owned()));
        node.insert("layers".to_owned(), layers.expanded_value);
        node_builds.push(NodeBuild {
            id: device.id.clone(),
            value: Value::Object(node),
            origin: DeviceOrigin {
                draft_index: device.index,
                layer_sources: layers.layer_sources,
                layer_element_origins: layers.layer_element_origins,
                expanded_layer_values: layers.expanded_layer_values,
            },
        });
    }
    node_builds.sort_by(|left, right| left.id.cmp(&right.id));
    let mut node_ids = Vec::with_capacity(node_builds.len());
    let mut node_values = Vec::with_capacity(node_builds.len());
    let mut device_origins = HashMap::with_capacity(node_builds.len());
    for build in node_builds {
        node_ids.push(build.id.clone());
        node_values.push(build.value);
        device_origins.insert(build.id, build.origin);
    }

    let mut port_builds = Vec::with_capacity(draft.endpoints.len());
    for endpoint in &draft.endpoints {
        let node_id = endpoint
            .device
            .clone()
            .expect("draft validation guarantees endpoint.device");
        let mut port = Map::new();
        port.insert("id".to_owned(), Value::String(endpoint.id.clone()));
        port.insert("node_id".to_owned(), Value::String(node_id));
        port.insert(
            "name".to_owned(),
            endpoint
                .label
                .clone()
                .unwrap_or_else(|| Value::String(endpoint.id.clone())),
        );
        port.insert(
            "status".to_owned(),
            endpoint
                .status
                .clone()
                .unwrap_or_else(|| Value::String("unknown".to_owned())),
        );
        port_builds.push(PortBuild {
            id: endpoint.id.clone(),
            value: Value::Object(port),
            origin: EndpointOrigin {
                draft_index: endpoint.index,
            },
        });
    }
    port_builds.sort_by(|left, right| left.id.cmp(&right.id));
    let mut port_ids = Vec::with_capacity(port_builds.len());
    let mut port_values = Vec::with_capacity(port_builds.len());
    let mut endpoint_origins = HashMap::with_capacity(port_builds.len());
    for build in port_builds {
        port_ids.push(build.id.clone());
        port_values.push(build.value);
        endpoint_origins.insert(build.id, build.origin);
    }

    let mut link_builds = Vec::with_capacity(draft.links.len());
    for link in &draft.links {
        let id = link
            .resolved_id
            .clone()
            .expect("draft validation guarantees a resolved link ID");
        let from = link
            .from
            .clone()
            .expect("draft validation guarantees link.from");
        let to = link
            .to
            .clone()
            .expect("draft validation guarantees link.to");
        let layer = link.layer.expect("draft validation guarantees link.layer");
        let direction = link
            .direction
            .expect("draft validation guarantees link.direction");
        let (source_port, target_port, source_field, target_field) = match direction {
            Direction::Forward => (from, to, LinkField::From, LinkField::To),
            Direction::Both => {
                if from.as_bytes() <= to.as_bytes() {
                    (from, to, LinkField::From, LinkField::To)
                } else {
                    (to, from, LinkField::To, LinkField::From)
                }
            }
        };
        let mut expanded_link = Map::new();
        expanded_link.insert("id".to_owned(), Value::String(id.clone()));
        expanded_link.insert("layer".to_owned(), Value::String(layer.as_str().to_owned()));
        expanded_link.insert("source_port".to_owned(), Value::String(source_port));
        expanded_link.insert("target_port".to_owned(), Value::String(target_port));
        expanded_link.insert(
            "direction".to_owned(),
            Value::String(direction.as_str().to_owned()),
        );
        expanded_link.insert(
            "status".to_owned(),
            link.status
                .clone()
                .unwrap_or_else(|| Value::String("unknown".to_owned())),
        );
        expanded_link.insert(
            "supports".to_owned(),
            link.supports
                .clone()
                .unwrap_or_else(|| Value::Array(Vec::new())),
        );
        if let Some(extensions) = &link.extensions {
            expanded_link.insert("extensions".to_owned(), extensions.clone());
        }
        link_builds.push(LinkBuild {
            id: id.clone(),
            value: Value::Object(expanded_link),
            origin: LinkOrigin {
                draft_index: link.index,
                source_field,
                target_field,
            },
        });
    }
    link_builds.sort_by(|left, right| left.id.cmp(&right.id));
    let mut link_ids = Vec::with_capacity(link_builds.len());
    let mut link_values = Vec::with_capacity(link_builds.len());
    let mut link_origins = HashMap::with_capacity(link_builds.len());
    for build in link_builds {
        link_ids.push(build.id.clone());
        link_values.push(build.value);
        link_origins.insert(build.id, build.origin);
    }

    let mut root_extensions = draft.extensions.clone().unwrap_or_default();
    if let Some(evidence) = &draft.evidence {
        match root_extensions.get_mut(EVIDENCE_NAMESPACE) {
            Some(Value::Object(existing)) => {
                for (key, value) in evidence {
                    existing.insert(key.clone(), value.clone());
                }
            }
            Some(_) => {
                // Leave the invalid non-object namespace in place so the
                // standard re-validation reports it at its original location.
            }
            None => {
                root_extensions.insert(
                    EVIDENCE_NAMESPACE.to_owned(),
                    Value::Object(evidence.clone()),
                );
            }
        }
    }

    let network_name = draft
        .name
        .clone()
        .unwrap_or_else(|| Value::String(network_id.clone()));
    let mut root = Map::new();
    root.insert(
        "schema_version".to_owned(),
        Value::String(DRAFT_VERSION.to_owned()),
    );
    root.insert("network_id".to_owned(), Value::String(network_id));
    root.insert("name".to_owned(), network_name);
    root.insert("groups".to_owned(), Value::Array(Vec::new()));
    root.insert("nodes".to_owned(), Value::Array(node_values));
    root.insert("ports".to_owned(), Value::Array(port_values));
    root.insert("links".to_owned(), Value::Array(link_values));
    if !root_extensions.is_empty() {
        root.insert("extensions".to_owned(), Value::Object(root_extensions));
    }

    Ok(DraftExpansion {
        expanded: Value::Object(root),
        origin: OriginIndex {
            node_ids,
            port_ids,
            link_ids,
            devices: device_origins,
            endpoints: endpoint_origins,
            links: link_origins,
        },
    })
}

fn derive_device_layers(
    device: &RawDevice,
    contributions: &BTreeMap<usize, Layer>,
) -> LayerDerivation {
    match &device.layers {
        None => {
            let contributed_layers = contributions.values().copied().collect::<BTreeSet<_>>();
            if contributed_layers.is_empty() {
                return LayerDerivation {
                    expanded_value: Value::Array(vec![Value::String("physical".to_owned())]),
                    expanded_layer_values: vec![Some("physical".to_owned())],
                    layer_sources: Vec::new(),
                    layer_element_origins: BTreeMap::new(),
                    defaulted: true,
                };
            }
            let layers = contributed_layers
                .iter()
                .map(|layer| layer.as_str().to_owned())
                .collect::<Vec<_>>();
            let mut sources = BTreeSet::new();
            let mut elements: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for (link_index, layer) in contributions {
                let pointer = format!("/links/{link_index}/layer");
                sources.insert(pointer.clone());
                elements
                    .entry(layer.as_str().to_owned())
                    .or_default()
                    .insert(pointer);
            }
            LayerDerivation {
                expanded_value: Value::Array(layers.iter().cloned().map(Value::String).collect()),
                expanded_layer_values: layers.into_iter().map(Some).collect(),
                layer_sources: sources.into_iter().collect(),
                layer_element_origins: ordered_origin_map(elements),
                defaulted: false,
            }
        }
        Some(Value::Array(items)) => derive_explicit_layers(device, items, contributions),
        Some(other) => LayerDerivation {
            expanded_value: other.clone(),
            expanded_layer_values: Vec::new(),
            layer_sources: vec![format!("/devices/{}/layers", device.index)],
            layer_element_origins: BTreeMap::new(),
            defaulted: false,
        },
    }
}

fn derive_explicit_layers(
    device: &RawDevice,
    items: &[Value],
    contributions: &BTreeMap<usize, Layer>,
) -> LayerDerivation {
    let device_layers_pointer = format!("/devices/{}/layers", device.index);
    if items.is_empty() {
        return LayerDerivation {
            expanded_value: Value::Array(Vec::new()),
            expanded_layer_values: Vec::new(),
            layer_sources: vec![device_layers_pointer],
            layer_element_origins: BTreeMap::new(),
            defaulted: false,
        };
    }

    let mut explicit_layers = BTreeSet::new();
    let mut valid_unique = true;
    for item in items {
        let Some(layer) = item.as_str().and_then(Layer::parse) else {
            valid_unique = false;
            break;
        };
        if !explicit_layers.insert(layer) {
            valid_unique = false;
            break;
        }
    }

    if valid_unique {
        let mut all_layers = explicit_layers;
        all_layers.extend(contributions.values().copied());
        let layers = all_layers
            .iter()
            .map(|layer| layer.as_str().to_owned())
            .collect::<Vec<_>>();
        let mut sources = BTreeSet::new();
        sources.insert(device_layers_pointer);
        let mut elements: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (item_index, item) in items.iter().enumerate() {
            let value = item.as_str().unwrap_or_default().to_owned();
            elements
                .entry(value)
                .or_default()
                .insert(format!("/devices/{}/layers/{item_index}", device.index));
        }
        for (link_index, layer) in contributions {
            let pointer = format!("/links/{link_index}/layer");
            sources.insert(pointer.clone());
            elements
                .entry(layer.as_str().to_owned())
                .or_default()
                .insert(pointer);
        }
        return LayerDerivation {
            expanded_value: Value::Array(layers.iter().cloned().map(Value::String).collect()),
            expanded_layer_values: layers.into_iter().map(Some).collect(),
            layer_sources: sources.into_iter().collect(),
            layer_element_origins: ordered_origin_map(elements),
            defaulted: false,
        };
    }

    let mut elements: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (item_index, item) in items.iter().enumerate() {
        if let Some(value) = item.as_str() {
            elements
                .entry(value.to_owned())
                .or_default()
                .insert(format!("/devices/{}/layers/{item_index}", device.index));
        }
    }
    for (link_index, layer) in contributions {
        elements
            .entry(layer.as_str().to_owned())
            .or_default()
            .insert(format!("/links/{link_index}/layer"));
    }
    LayerDerivation {
        expanded_value: Value::Array(items.to_vec()),
        expanded_layer_values: items
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect(),
        layer_sources: vec![device_layers_pointer],
        layer_element_origins: ordered_origin_map(elements),
        defaulted: false,
    }
}

fn ordered_origin_map(
    entries: BTreeMap<String, BTreeSet<String>>,
) -> BTreeMap<String, Vec<String>> {
    entries
        .into_iter()
        .map(|(key, pointers)| (key, pointers.into_iter().collect()))
        .collect()
}
