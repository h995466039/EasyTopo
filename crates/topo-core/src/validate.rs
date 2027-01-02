use crate::datacom::Datacom;
use crate::diagnostics::{Diagnostic, DiagnosticCode, Diagnostics, Severity, DETAIL_RECORD_LIMIT};
use crate::index::NetworkIndex;
use crate::model::{
    Direction, Extensions, Group, Layer, LayerMask, Link, Node, Point, Port, Snapshot, Status,
    Tier, SCHEMA_VERSION,
};
use crate::parser::{
    json_to_value, parse_json_with_entity_keys, ObjectMember, ParsedValue, Span, ValueKind,
};
use crate::{Limits, ValidatedPackage};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

const MAX_GROUP_DEPTH: usize = 32;
const STANDARD_ENTITY_KEYS: [&str; 4] = ["groups", "nodes", "ports", "links"];

pub(crate) fn decode_json(
    bytes: &[u8],
    limits: &Limits,
    cancel: &(dyn Fn() -> bool + Sync),
    entity_keys: &[&str],
) -> Result<ParsedValue, Diagnostics> {
    if cancel() {
        return Err(cancel_diagnostic("start", None));
    }
    if bytes.len() > limits.max_bytes {
        return Err(bytes_limit_diagnostic(
            bytes.len(),
            limits.max_bytes,
            "read",
        ));
    }
    if let Some(bom_name) = detect_bom(bytes) {
        let diagnostic = Diagnostic::error(
            DiagnosticCode::Json,
            format!(
                "{bom_name} byte-order mark is forbidden; re-encode the package as UTF-8 without BOM"
            ),
        )
        .with_pointer("")
        .with_entry("stage=decode,byte_offset=0")
        .with_location(1, 1);
        return Err(Diagnostics::single(diagnostic));
    }
    let source = match std::str::from_utf8(bytes) {
        Ok(source) => source,
        Err(error) => {
            let valid = &bytes[..error.valid_up_to()];
            let (line, column) = locate_valid_prefix(valid);
            let diagnostic = Diagnostic::error(
                DiagnosticCode::Json,
                format!(
                    "input is not valid UTF-8 at byte {}; re-encode the package as UTF-8 and retry",
                    error.valid_up_to()
                ),
            )
            .with_pointer("")
            .with_entry(format!("stage=decode,byte_offset={}", error.valid_up_to()))
            .with_location(line, column);
            return Err(Diagnostics::single(diagnostic));
        }
    };

    parse_json_with_entity_keys(source, limits.max_entities, entity_keys, cancel)
        .map_err(|failure| Diagnostics::single(failure.into_diagnostic()))
}

pub(crate) fn validate_bytes(
    bytes: &[u8],
    limits: &Limits,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<ValidatedPackage, Diagnostics> {
    let root = decode_json(bytes, limits, cancel, &STANDARD_ENTITY_KEYS)?;
    if cancel() {
        return Err(cancel_diagnostic("validation", Some(root.span)));
    }

    let root_span = root.span;
    let Some(members) = root.as_object() else {
        let diagnostic = Diagnostic::error(
            DiagnosticCode::Schema,
            "root value must be an object containing an information package 1.0",
        )
        .with_pointer("")
        .with_entry("expected=object");
        let mut sink = DetailSink::new();
        sink.add(Some(root_span), diagnostic);
        return Err(sink.finish());
    };

    if let Some(version) = find_member(members, "schema_version") {
        if let ValueKind::String(version_text) = &version.value.kind {
            if version_text != SCHEMA_VERSION {
                let diagnostic = Diagnostic::error(
                    DiagnosticCode::Version,
                    format!(
                        "unsupported schema_version {version_text:?}; supported version is {SCHEMA_VERSION:?}"
                    ),
                )
                .with_pointer("/schema_version")
                .with_entry(format!(
                    "encountered={version_text},supported={SCHEMA_VERSION}"
                ));
                let mut diagnostics = Diagnostics::single(diagnostic);
                if let Some(record) = diagnostics.records.last_mut() {
                    record.line = Some(version.value.span.line);
                    record.column = Some(version.value.span.column);
                }
                return Err(diagnostics);
            }
        }
    }

    let mut sink = DetailSink::new();
    check_unknown_fields(
        members,
        &[
            "schema_version",
            "network_id",
            "name",
            "groups",
            "nodes",
            "ports",
            "links",
            "extensions",
        ],
        "",
        &mut sink,
    );

    validate_required_schema_version(members, root_span, &mut sink);
    let network_id = required_member(members, "network_id", "", root_span, &mut sink)
        .and_then(|member| read_id(&member.value, "/network_id", &mut sink));
    let network_name = required_member(members, "name", "", root_span, &mut sink)
        .and_then(|member| read_name(&member.value, "/name", &mut sink));

    let root_extensions = match find_member(members, "extensions") {
        Some(member) => validate_extensions(&member.value, "/extensions", &mut sink),
        None => Extensions::new(),
    };

    let group_values = array_member(members, "groups", false, "", root_span, &mut sink);
    let node_values = array_member(members, "nodes", true, "", root_span, &mut sink);
    let port_values = array_member(members, "ports", true, "", root_span, &mut sink);
    let link_values = array_member(members, "links", true, "", root_span, &mut sink);

    let groups = validate_group_array(group_values, &mut sink, cancel)?;
    let nodes = validate_node_array(node_values, &mut sink, cancel)?;
    let ports = validate_port_array(port_values, &mut sink, cancel)?;
    let links = validate_link_array(link_values, &mut sink, cancel)?;

    let group_map = build_group_id_map(&groups, &mut sink);
    let node_map = build_node_id_map(&nodes, &mut sink);
    let port_map = build_port_id_map(&ports, &mut sink);
    let link_map = build_link_id_map(&links, &mut sink);

    validate_groups(&groups, &group_map, &mut sink);
    validate_node_groups(&nodes, &group_map, &mut sink);
    let port_nodes = validate_ports(&ports, &node_map, &mut sink);
    validate_links(
        &nodes,
        &ports,
        &port_nodes,
        &links,
        &port_map,
        &link_map,
        &mut sink,
    );
    validate_node_warnings(&nodes, &mut sink);

    if cancel() {
        return Err(cancel_diagnostic("validation", Some(root_span)));
    }
    if sink.has_errors() {
        return Err(sink.finish());
    }

    let network_id = network_id.ok_or_else(|| invariant_error("network_id"))?;
    let network_name = network_name.ok_or_else(|| invariant_error("name"))?;
    let groups = build_groups(groups)?;
    let nodes = build_nodes(nodes)?;
    let ports = build_ports(ports)?;
    let links = build_links(links)?;
    let snapshot = Arc::new(Snapshot {
        schema_version: SCHEMA_VERSION.to_owned(),
        network_id,
        name: network_name,
        groups: Arc::from(groups),
        nodes: Arc::from(nodes),
        ports: Arc::from(ports),
        links: Arc::from(links),
        extensions: root_extensions,
    });

    let diagnostics = sink.finish();
    let Some(index) = NetworkIndex::from_snapshot_cancellable(&snapshot, cancel) else {
        return Err(cancel_diagnostic("index", None));
    };
    let datacom = match Datacom::from_snapshot_cancellable(&snapshot, &index, cancel) {
        Some(Some(datacom)) => Arc::new(datacom),
        Some(None) => crate::datacom::empty_shared(),
        None => return Err(cancel_diagnostic("datacom", None)),
    };
    if cancel() {
        return Err(cancel_diagnostic("commit", None));
    }

    Ok(ValidatedPackage {
        snapshot,
        index: Arc::new(index),
        datacom,
        diagnostics,
    })
}

pub(crate) fn validate_file(
    path: &Path,
    limits: &Limits,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<ValidatedPackage, Diagnostics> {
    if cancel() {
        return Err(cancel_diagnostic("file-open", None));
    }
    let mut file = File::open(path).map_err(|error| io_diagnostic(path, &error))?;
    let capacity = file
        .metadata()
        .ok()
        .map(|metadata| metadata.len())
        .unwrap_or(0)
        .min(limits.max_bytes as u64)
        .min(usize::MAX as u64) as usize;
    let mut bytes = Vec::with_capacity(capacity);
    let mut buffer = [0u8; 64 * 1024];
    loop {
        if cancel() {
            return Err(cancel_diagnostic("file-read", None));
        }
        let read = file
            .read(&mut buffer)
            .map_err(|error| io_diagnostic(path, &error))?;
        if read == 0 {
            break;
        }
        let new_len = bytes.len().saturating_add(read);
        if new_len > limits.max_bytes {
            return Err(bytes_limit_diagnostic(
                new_len,
                limits.max_bytes,
                "file-read",
            ));
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
    validate_bytes(&bytes, limits, cancel)
}

pub(crate) struct DetailSink {
    totals: Diagnostics,
    details: Vec<(usize, usize, Diagnostic)>,
    sequence: usize,
    earliest_error: Option<(usize, usize, Diagnostic)>,
}

impl DetailSink {
    pub(crate) fn new() -> Self {
        Self {
            totals: Diagnostics::default(),
            details: Vec::new(),
            sequence: 0,
            earliest_error: None,
        }
    }

    pub(crate) fn add(&mut self, span: Option<Span>, mut diagnostic: Diagnostic) {
        if let Some(span) = span {
            if diagnostic.line.is_none() {
                diagnostic.line = Some(span.line);
            }
            if diagnostic.column.is_none() {
                diagnostic.column = Some(span.column);
            }
        }
        let offset = span.map_or(usize::MAX, |span| span.offset);
        let sequence = self.sequence;
        self.sequence += 1;
        let key = (offset, sequence);
        self.totals.account(&diagnostic);

        if diagnostic.severity == Severity::Error {
            let replace = self.earliest_error.as_ref().is_none_or(
                |(existing_offset, existing_sequence, _)| {
                    key < (*existing_offset, *existing_sequence)
                },
            );
            if replace {
                self.earliest_error = Some((key.0, key.1, diagnostic.clone()));
            }
        }

        let should_keep = if self.details.len() < DETAIL_RECORD_LIMIT {
            true
        } else {
            self.details
                .last()
                .is_some_and(|(existing_offset, existing_sequence, _)| {
                    key < (*existing_offset, *existing_sequence)
                })
        };
        if should_keep {
            let position = self
                .details
                .partition_point(|(offset, sequence, _)| (*offset, *sequence) <= key);
            self.details.insert(position, (key.0, key.1, diagnostic));
            if self.details.len() > DETAIL_RECORD_LIMIT {
                self.details.pop();
            }
        }
    }

    pub(crate) fn has_errors(&self) -> bool {
        self.totals.error_count > 0
    }

    pub(crate) fn finish(mut self) -> Diagnostics {
        let records = self
            .details
            .into_iter()
            .map(|(_, _, diagnostic)| diagnostic)
            .collect();
        let first_error = self.earliest_error.map(|(_, _, diagnostic)| diagnostic);
        std::mem::take(&mut self.totals).finish_with_records(records, first_error)
    }
}

#[derive(Clone, Debug)]
struct RawGroup {
    loc: Span,
    id: Option<String>,
    id_loc: Span,
    name: Option<String>,
    parent_id: Option<String>,
    parent_loc: Option<Span>,
    extensions: Extensions,
}

#[derive(Clone, Debug)]
struct RawNode {
    loc: Span,
    id: Option<String>,
    id_loc: Span,
    name: Option<String>,
    tier: Tier,
    status: Status,
    layers: Option<LayerMask>,
    group_id: Option<String>,
    group_loc: Option<Span>,
    position: Option<Point>,
    position_loc: Option<Span>,
    extensions: Extensions,
}

#[derive(Clone, Debug)]
struct RawPort {
    loc: Span,
    id: Option<String>,
    id_loc: Span,
    node_id: Option<String>,
    node_loc: Option<Span>,
    name: Option<String>,
    status: Status,
    extensions: Extensions,
}

#[derive(Clone, Debug)]
struct RawSupport {
    id: String,
    span: Span,
    array_index: usize,
}

#[derive(Clone, Debug)]
struct RawLink {
    loc: Span,
    id: Option<String>,
    id_loc: Span,
    name: Option<String>,
    layer: Option<Layer>,
    source_port: Option<String>,
    source_loc: Option<Span>,
    target_port: Option<String>,
    target_loc: Option<Span>,
    direction: Option<Direction>,
    status: Status,
    supports: Vec<RawSupport>,
    extensions: Extensions,
}

fn validate_group_array(
    values: Option<&[ParsedValue]>,
    sink: &mut DetailSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<RawGroup>, Diagnostics> {
    let values = values.unwrap_or(&[]);
    let mut groups = Vec::with_capacity(values.len());
    for (index, value) in values.iter().enumerate() {
        if index % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("validation", Some(value.span)));
        }
        groups.push(validate_group(value, index, sink));
    }
    Ok(groups)
}

fn validate_node_array(
    values: Option<&[ParsedValue]>,
    sink: &mut DetailSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<RawNode>, Diagnostics> {
    let values = values.unwrap_or(&[]);
    let mut nodes = Vec::with_capacity(values.len());
    for (index, value) in values.iter().enumerate() {
        if index % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("validation", Some(value.span)));
        }
        nodes.push(validate_node(value, index, sink));
    }
    Ok(nodes)
}

fn validate_port_array(
    values: Option<&[ParsedValue]>,
    sink: &mut DetailSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<RawPort>, Diagnostics> {
    let values = values.unwrap_or(&[]);
    let mut ports = Vec::with_capacity(values.len());
    for (index, value) in values.iter().enumerate() {
        if index % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("validation", Some(value.span)));
        }
        ports.push(validate_port(value, index, sink));
    }
    Ok(ports)
}

fn validate_link_array(
    values: Option<&[ParsedValue]>,
    sink: &mut DetailSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<RawLink>, Diagnostics> {
    let values = values.unwrap_or(&[]);
    let mut links = Vec::with_capacity(values.len());
    for (index, value) in values.iter().enumerate() {
        if index % 1_024 == 0 && cancel() {
            return Err(cancel_diagnostic("validation", Some(value.span)));
        }
        links.push(validate_link(value, index, sink));
    }
    Ok(links)
}

fn validate_required_schema_version(
    members: &[ObjectMember],
    root_span: Span,
    sink: &mut DetailSink,
) {
    let Some(member) = required_member(members, "schema_version", "", root_span, sink) else {
        return;
    };
    match &member.value.kind {
        ValueKind::String(value) if value == SCHEMA_VERSION => {}
        ValueKind::String(_) => {}
        _ => {
            sink.add(
                Some(member.value.span),
                Diagnostic::error(
                    DiagnosticCode::Schema,
                    format!("field `schema_version` must be the string {SCHEMA_VERSION:?}"),
                )
                .with_pointer("/schema_version")
                .with_entry("expected=string,const=1.0"),
            );
        }
    }
}

fn validate_group(value: &ParsedValue, index: usize, sink: &mut DetailSink) -> RawGroup {
    let base = format!("/groups/{index}");
    let loc = value.span;
    let empty = RawGroup {
        loc,
        id: None,
        id_loc: loc,
        name: None,
        parent_id: None,
        parent_loc: None,
        extensions: Extensions::new(),
    };
    let Some(members) = value.as_object() else {
        emit_expected_object(value, &base, sink);
        return empty;
    };
    check_unknown_fields(
        members,
        &["id", "name", "parent_id", "extensions"],
        &base,
        sink,
    );

    let id_member = required_member(members, "id", &base, loc, sink);
    let id = id_member.and_then(|member| read_id(&member.value, &child_pointer(&base, "id"), sink));
    let name = required_member(members, "name", &base, loc, sink)
        .and_then(|member| read_name(&member.value, &child_pointer(&base, "name"), sink));
    let parent_member = find_member(members, "parent_id");
    let parent_id = parent_member
        .and_then(|member| read_id(&member.value, &child_pointer(&base, "parent_id"), sink));
    let extensions = find_member(members, "extensions").map_or_else(Extensions::new, |member| {
        validate_extensions(&member.value, &child_pointer(&base, "extensions"), sink)
    });
    RawGroup {
        loc,
        id,
        id_loc: id_member.map_or(loc, |member| member.value.span),
        name,
        parent_id,
        parent_loc: parent_member.map(|member| member.value.span),
        extensions,
    }
}

fn validate_node(value: &ParsedValue, index: usize, sink: &mut DetailSink) -> RawNode {
    let base = format!("/nodes/{index}");
    let loc = value.span;
    let empty = RawNode {
        loc,
        id: None,
        id_loc: loc,
        name: None,
        tier: Tier::Unknown,
        status: Status::Unknown,
        layers: None,
        group_id: None,
        group_loc: None,
        position: None,
        position_loc: None,
        extensions: Extensions::new(),
    };
    let Some(members) = value.as_object() else {
        emit_expected_object(value, &base, sink);
        return empty;
    };
    check_unknown_fields(
        members,
        &[
            "id",
            "name",
            "tier",
            "status",
            "layers",
            "group_id",
            "position",
            "extensions",
        ],
        &base,
        sink,
    );

    let id_member = required_member(members, "id", &base, loc, sink);
    let id = id_member.and_then(|member| read_id(&member.value, &child_pointer(&base, "id"), sink));
    let name = required_member(members, "name", &base, loc, sink)
        .and_then(|member| read_name(&member.value, &child_pointer(&base, "name"), sink));
    let tier = find_member(members, "tier").map_or(Tier::Unknown, |member| {
        read_tier(&member.value, &child_pointer(&base, "tier"), sink)
    });
    let status = find_member(members, "status").map_or(Status::Unknown, |member| {
        read_status(&member.value, &child_pointer(&base, "status"), sink)
    });
    let layers = required_member(members, "layers", &base, loc, sink)
        .and_then(|member| validate_layers(&member.value, &child_pointer(&base, "layers"), sink));
    let group_member = find_member(members, "group_id");
    let group_id = group_member
        .and_then(|member| read_id(&member.value, &child_pointer(&base, "group_id"), sink));
    let position_member = find_member(members, "position");
    let position = position_member.and_then(|member| {
        validate_position(&member.value, &child_pointer(&base, "position"), sink)
    });
    let extensions = find_member(members, "extensions").map_or_else(Extensions::new, |member| {
        validate_extensions(&member.value, &child_pointer(&base, "extensions"), sink)
    });
    RawNode {
        loc,
        id,
        id_loc: id_member.map_or(loc, |member| member.value.span),
        name,
        tier,
        status,
        layers,
        group_id,
        group_loc: group_member.map(|member| member.value.span),
        position,
        position_loc: position_member.map(|member| member.value.span),
        extensions,
    }
}

fn validate_port(value: &ParsedValue, index: usize, sink: &mut DetailSink) -> RawPort {
    let base = format!("/ports/{index}");
    let loc = value.span;
    let empty = RawPort {
        loc,
        id: None,
        id_loc: loc,
        node_id: None,
        node_loc: None,
        name: None,
        status: Status::Unknown,
        extensions: Extensions::new(),
    };
    let Some(members) = value.as_object() else {
        emit_expected_object(value, &base, sink);
        return empty;
    };
    check_unknown_fields(
        members,
        &["id", "node_id", "name", "status", "extensions"],
        &base,
        sink,
    );

    let id_member = required_member(members, "id", &base, loc, sink);
    let id = id_member.and_then(|member| read_id(&member.value, &child_pointer(&base, "id"), sink));
    let node_member = required_member(members, "node_id", &base, loc, sink);
    let node_id = node_member
        .and_then(|member| read_id(&member.value, &child_pointer(&base, "node_id"), sink));
    let name = required_member(members, "name", &base, loc, sink)
        .and_then(|member| read_name(&member.value, &child_pointer(&base, "name"), sink));
    let status = find_member(members, "status").map_or(Status::Unknown, |member| {
        read_status(&member.value, &child_pointer(&base, "status"), sink)
    });
    let extensions = find_member(members, "extensions").map_or_else(Extensions::new, |member| {
        validate_extensions(&member.value, &child_pointer(&base, "extensions"), sink)
    });
    RawPort {
        loc,
        id,
        id_loc: id_member.map_or(loc, |member| member.value.span),
        node_id,
        node_loc: node_member.map(|member| member.value.span),
        name,
        status,
        extensions,
    }
}

fn validate_link(value: &ParsedValue, index: usize, sink: &mut DetailSink) -> RawLink {
    let base = format!("/links/{index}");
    let loc = value.span;
    let empty = RawLink {
        loc,
        id: None,
        id_loc: loc,
        name: None,
        layer: None,
        source_port: None,
        source_loc: None,
        target_port: None,
        target_loc: None,
        direction: None,
        status: Status::Unknown,
        supports: Vec::new(),
        extensions: Extensions::new(),
    };
    let Some(members) = value.as_object() else {
        emit_expected_object(value, &base, sink);
        return empty;
    };
    check_unknown_fields(
        members,
        &[
            "id",
            "name",
            "layer",
            "source_port",
            "target_port",
            "direction",
            "status",
            "supports",
            "extensions",
        ],
        &base,
        sink,
    );

    let id_member = required_member(members, "id", &base, loc, sink);
    let id = id_member.and_then(|member| read_id(&member.value, &child_pointer(&base, "id"), sink));
    let name = find_member(members, "name")
        .and_then(|member| read_name(&member.value, &child_pointer(&base, "name"), sink));
    let layer = required_member(members, "layer", &base, loc, sink)
        .and_then(|member| read_layer(&member.value, &child_pointer(&base, "layer"), sink));
    let source_member = required_member(members, "source_port", &base, loc, sink);
    let source_port = source_member
        .and_then(|member| read_id(&member.value, &child_pointer(&base, "source_port"), sink));
    let target_member = required_member(members, "target_port", &base, loc, sink);
    let target_port = target_member
        .and_then(|member| read_id(&member.value, &child_pointer(&base, "target_port"), sink));
    let direction = required_member(members, "direction", &base, loc, sink)
        .and_then(|member| read_direction(&member.value, &child_pointer(&base, "direction"), sink));
    let status = find_member(members, "status").map_or(Status::Unknown, |member| {
        read_status(&member.value, &child_pointer(&base, "status"), sink)
    });
    let supports = find_member(members, "supports").map_or_else(Vec::new, |member| {
        validate_supports(&member.value, &child_pointer(&base, "supports"), sink)
    });
    let extensions = find_member(members, "extensions").map_or_else(Extensions::new, |member| {
        validate_extensions(&member.value, &child_pointer(&base, "extensions"), sink)
    });
    RawLink {
        loc,
        id,
        id_loc: id_member.map_or(loc, |member| member.value.span),
        name,
        layer,
        source_port,
        source_loc: source_member.map(|member| member.value.span),
        target_port,
        target_loc: target_member.map(|member| member.value.span),
        direction,
        status,
        supports,
        extensions,
    }
}

pub(crate) fn check_unknown_fields(
    members: &[ObjectMember],
    allowed: &[&str],
    base: &str,
    sink: &mut DetailSink,
) {
    for member in members {
        if !allowed.contains(&member.key.as_str()) {
            let pointer = child_pointer(base, &member.key);
            sink.add(
                Some(member.key_span),
                Diagnostic::error(
                    DiagnosticCode::Schema,
                    format!(
                        "unknown field {:?}; allowed fields are: {}",
                        member.key,
                        allowed.join(", ")
                    ),
                )
                .with_pointer(pointer)
                .with_entry(format!("unknown={}", member.key)),
            );
        }
    }
}

pub(crate) fn find_member<'a>(members: &'a [ObjectMember], key: &str) -> Option<&'a ObjectMember> {
    members.iter().find(|member| member.key == key)
}

pub(crate) fn required_member<'a>(
    members: &'a [ObjectMember],
    key: &str,
    base: &str,
    object_span: Span,
    sink: &mut DetailSink,
) -> Option<&'a ObjectMember> {
    let member = find_member(members, key);
    if member.is_none() {
        let pointer = child_pointer(base, key);
        sink.add(
            Some(object_span),
            Diagnostic::error(
                DiagnosticCode::Schema,
                format!("missing required field `{key}`"),
            )
            .with_pointer(pointer)
            .with_entry(format!("required={key}")),
        );
    }
    member
}

pub(crate) fn array_member<'a>(
    members: &'a [ObjectMember],
    key: &str,
    required: bool,
    base: &str,
    object_span: Span,
    sink: &mut DetailSink,
) -> Option<&'a [ParsedValue]> {
    let member = if required {
        required_member(members, key, base, object_span, sink)
    } else {
        find_member(members, key)
    };
    let Some(member) = member else {
        return Some(&[]);
    };
    let pointer = child_pointer(base, key);
    match member.value.as_array() {
        Some(values) => Some(values),
        None => {
            sink.add(
                Some(member.value.span),
                Diagnostic::error(
                    DiagnosticCode::Schema,
                    format!("field `{key}` must be an array"),
                )
                .with_pointer(pointer)
                .with_entry("expected=array"),
            );
            None
        }
    }
}

pub(crate) fn emit_expected_object(value: &ParsedValue, pointer: &str, sink: &mut DetailSink) {
    sink.add(
        Some(value.span),
        Diagnostic::error(DiagnosticCode::Schema, "expected an object")
            .with_pointer(pointer.to_owned())
            .with_entry("expected=object"),
    );
}

fn read_id(value: &ParsedValue, pointer: &str, sink: &mut DetailSink) -> Option<String> {
    let Some(text) = value.as_str() else {
        sink.add(
            Some(value.span),
            Diagnostic::error(DiagnosticCode::Schema, "identifier must be a string")
                .with_pointer(pointer.to_owned())
                .with_entry("expected=string,pattern=^[A-Za-z0-9][A-Za-z0-9._:-]*$"),
        );
        return None;
    };
    if !is_valid_id(text) {
        sink.add(
            Some(value.span),
            Diagnostic::error(
                DiagnosticCode::Schema,
                format!(
                    "invalid identifier {text:?}; expected 1..=128 ASCII bytes matching ^[A-Za-z0-9][A-Za-z0-9._:-]*$ (whitespace and trailing LF are forbidden)"
                ),
            )
            .with_pointer(pointer.to_owned())
            .with_entry("pattern=^[A-Za-z0-9][A-Za-z0-9._:-]*$,maxLength=128"),
        );
        return None;
    }
    Some(text.to_owned())
}

fn read_name(value: &ParsedValue, pointer: &str, sink: &mut DetailSink) -> Option<String> {
    let Some(text) = value.as_str() else {
        sink.add(
            Some(value.span),
            Diagnostic::error(DiagnosticCode::Schema, "name must be a string")
                .with_pointer(pointer.to_owned())
                .with_entry("expected=string"),
        );
        return None;
    };
    let length = text.chars().count();
    if text.trim().is_empty() {
        sink.add(
            Some(value.span),
            Diagnostic::error(
                DiagnosticCode::Schema,
                "name must contain non-whitespace content after trimming",
            )
            .with_pointer(pointer.to_owned())
            .with_entry("minLength=1,nonWhitespace=true"),
        );
        return None;
    }
    if length > 256 {
        sink.add(
            Some(value.span),
            Diagnostic::error(
                DiagnosticCode::Schema,
                format!("name has {length} characters; maximum is 256"),
            )
            .with_pointer(pointer.to_owned())
            .with_entry("maxLength=256"),
        );
        return None;
    }
    if text.chars().any(char::is_control) {
        sink.add(
            Some(value.span),
            Diagnostic::error(
                DiagnosticCode::Schema,
                "name must not contain control characters",
            )
            .with_pointer(pointer.to_owned())
            .with_entry("controlCharacters=forbidden"),
        );
        return None;
    }
    Some(text.to_owned())
}

fn validate_extensions(value: &ParsedValue, pointer: &str, sink: &mut DetailSink) -> Extensions {
    let Some(members) = value.as_object() else {
        emit_expected_object(value, pointer, sink);
        return Extensions::new();
    };
    let mut output = BTreeMap::new();
    for member in members {
        let namespace_pointer = child_pointer(pointer, &member.key);
        let namespace_valid = is_valid_extension_namespace(&member.key);
        if !namespace_valid {
            sink.add(
                Some(member.key_span),
                Diagnostic::error(
                    DiagnosticCode::Schema,
                    format!(
                        "invalid extension namespace {:?}; expected reverse-domain ASCII segments matching ^[a-z][a-z0-9-]*([.][a-z][a-z0-9-]*)+$ with no trailing LF",
                        member.key
                    ),
                )
                .with_pointer(namespace_pointer.clone())
                .with_entry("maxLength=128,pattern=reverse-domain"),
            );
        }
        let value_is_object = member.value.as_object().is_some();
        if !value_is_object {
            sink.add(
                Some(member.value.span),
                Diagnostic::error(
                    DiagnosticCode::Schema,
                    format!(
                        "extension namespace {:?} must map to a JSON object",
                        member.key
                    ),
                )
                .with_pointer(namespace_pointer)
                .with_entry("expected=object"),
            );
        }
        if namespace_valid && value_is_object {
            output.insert(member.key.clone(), json_to_value(&member.value));
        }
    }
    output
}

fn validate_position(value: &ParsedValue, pointer: &str, sink: &mut DetailSink) -> Option<Point> {
    let Some(members) = value.as_object() else {
        emit_expected_object(value, pointer, sink);
        return None;
    };
    check_unknown_fields(members, &["x", "y"], pointer, sink);
    let x_member = required_member(members, "x", pointer, value.span, sink);
    let y_member = required_member(members, "y", pointer, value.span, sink);
    let x = x_member
        .and_then(|member| read_coordinate(&member.value, &child_pointer(pointer, "x"), sink));
    let y = y_member
        .and_then(|member| read_coordinate(&member.value, &child_pointer(pointer, "y"), sink));
    Some(Point::new(x?, y?))
}

fn read_coordinate(value: &ParsedValue, pointer: &str, sink: &mut DetailSink) -> Option<f64> {
    let Some(number) = value.as_number() else {
        sink.add(
            Some(value.span),
            Diagnostic::error(DiagnosticCode::Schema, "coordinate must be a number")
                .with_pointer(pointer.to_owned())
                .with_entry("expected=number,minimum=-10000000,maximum=10000000"),
        );
        return None;
    };
    let coordinate = number.as_f64();
    if !coordinate.is_finite() || !(-10_000_000.0..=10_000_000.0).contains(&coordinate) {
        sink.add(
            Some(value.span),
            Diagnostic::error(
                DiagnosticCode::Schema,
                format!(
                    "coordinate {coordinate:?} must be a finite number within -10000000..=10000000"
                ),
            )
            .with_pointer(pointer.to_owned())
            .with_entry("expected=finite number,range=-10000000..=10000000"),
        );
        return None;
    }
    Some(coordinate)
}

fn validate_layers(value: &ParsedValue, pointer: &str, sink: &mut DetailSink) -> Option<LayerMask> {
    let Some(values) = value.as_array() else {
        sink.add(
            Some(value.span),
            Diagnostic::error(DiagnosticCode::Schema, "layers must be an array")
                .with_pointer(pointer.to_owned())
                .with_entry("expected=array"),
        );
        return None;
    };
    if values.is_empty() {
        sink.add(
            Some(value.span),
            Diagnostic::error(
                DiagnosticCode::Schema,
                "layers must contain at least one business layer",
            )
            .with_pointer(pointer.to_owned())
            .with_entry("minItems=1"),
        );
        return None;
    }
    let mut mask = LayerMask::empty();
    let mut valid = true;
    for (index, item) in values.iter().enumerate() {
        let item_pointer = child_pointer(pointer, &index.to_string());
        let Some(layer) = read_layer(item, &item_pointer, sink) else {
            valid = false;
            continue;
        };
        if mask.contains(layer) {
            sink.add(
                Some(item.span),
                Diagnostic::error(
                    DiagnosticCode::Schema,
                    format!("duplicate layer {:?}", layer.as_str()),
                )
                .with_pointer(item_pointer)
                .with_entry("uniqueItems=true"),
            );
            valid = false;
        } else {
            mask.insert(layer);
        }
    }
    valid.then_some(mask)
}

pub(crate) fn read_layer(
    value: &ParsedValue,
    pointer: &str,
    sink: &mut DetailSink,
) -> Option<Layer> {
    let layer = value.as_str().and_then(Layer::parse);
    if layer.is_none() {
        sink.add(
            Some(value.span),
            Diagnostic::error(
                DiagnosticCode::Schema,
                "invalid layer; expected \"physical\", \"l2\", or \"l3\"",
            )
            .with_pointer(pointer.to_owned())
            .with_entry("enum=physical,l2,l3"),
        );
    }
    layer
}

fn read_tier(value: &ParsedValue, pointer: &str, sink: &mut DetailSink) -> Tier {
    if let Some(tier) = value.as_str().and_then(Tier::parse) {
        return tier;
    }
    sink.add(
        Some(value.span),
        Diagnostic::error(
            DiagnosticCode::Schema,
            "invalid tier; expected \"core\", \"aggregation\", \"access\", or \"unknown\"",
        )
        .with_pointer(pointer.to_owned())
        .with_entry("enum=core,aggregation,access,unknown"),
    );
    Tier::Unknown
}

fn read_status(value: &ParsedValue, pointer: &str, sink: &mut DetailSink) -> Status {
    if let Some(status) = value.as_str().and_then(Status::parse) {
        return status;
    }
    sink.add(
        Some(value.span),
        Diagnostic::error(
            DiagnosticCode::Schema,
            "invalid status; expected \"up\", \"down\", \"degraded\", or \"unknown\"",
        )
        .with_pointer(pointer.to_owned())
        .with_entry("enum=up,down,degraded,unknown"),
    );
    Status::Unknown
}

pub(crate) fn read_direction(
    value: &ParsedValue,
    pointer: &str,
    sink: &mut DetailSink,
) -> Option<Direction> {
    let direction = value.as_str().and_then(Direction::parse);
    if direction.is_none() {
        sink.add(
            Some(value.span),
            Diagnostic::error(
                DiagnosticCode::Schema,
                "invalid direction; expected \"forward\" or \"both\"",
            )
            .with_pointer(pointer.to_owned())
            .with_entry("enum=forward,both"),
        );
    }
    direction
}

fn validate_supports(value: &ParsedValue, pointer: &str, sink: &mut DetailSink) -> Vec<RawSupport> {
    let Some(values) = value.as_array() else {
        sink.add(
            Some(value.span),
            Diagnostic::error(DiagnosticCode::Schema, "supports must be an array")
                .with_pointer(pointer.to_owned())
                .with_entry("expected=array"),
        );
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut output = Vec::new();
    for (array_index, item) in values.iter().enumerate() {
        let item_pointer = child_pointer(pointer, &array_index.to_string());
        let Some(id) = read_id(item, &item_pointer, sink) else {
            continue;
        };
        if !seen.insert(id.clone()) {
            sink.add(
                Some(item.span),
                Diagnostic::error(
                    DiagnosticCode::Schema,
                    format!("duplicate supports entry {id:?}"),
                )
                .with_pointer(item_pointer)
                .with_entry("uniqueItems=true"),
            );
        }
        output.push(RawSupport {
            id,
            span: item.span,
            array_index,
        });
    }
    output
}

fn is_valid_id(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() > 128 {
        return false;
    }
    let first = bytes[0];
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'))
}

fn is_valid_extension_namespace(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() > 128 || !text.is_ascii() {
        return false;
    }
    let mut segments = 0usize;
    for segment in text.split('.') {
        segments += 1;
        let bytes = segment.as_bytes();
        let Some((&first, rest)) = bytes.split_first() else {
            return false;
        };
        if !first.is_ascii_lowercase() {
            return false;
        }
        if !rest
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
        {
            return false;
        }
    }
    segments >= 2
}

fn build_group_id_map<'a>(
    groups: &'a [RawGroup],
    sink: &mut DetailSink,
) -> HashMap<&'a str, usize> {
    let mut map = HashMap::with_capacity(groups.len());
    for (index, group) in groups.iter().enumerate() {
        if let Some(id) = group.id.as_deref() {
            insert_unique_id(&mut map, "groups", index, id, group.id_loc, sink);
        }
    }
    map
}

fn build_node_id_map<'a>(nodes: &'a [RawNode], sink: &mut DetailSink) -> HashMap<&'a str, usize> {
    let mut map = HashMap::with_capacity(nodes.len());
    for (index, node) in nodes.iter().enumerate() {
        if let Some(id) = node.id.as_deref() {
            insert_unique_id(&mut map, "nodes", index, id, node.id_loc, sink);
        }
    }
    map
}

fn build_port_id_map<'a>(ports: &'a [RawPort], sink: &mut DetailSink) -> HashMap<&'a str, usize> {
    let mut map = HashMap::with_capacity(ports.len());
    for (index, port) in ports.iter().enumerate() {
        if let Some(id) = port.id.as_deref() {
            insert_unique_id(&mut map, "ports", index, id, port.id_loc, sink);
        }
    }
    map
}

fn build_link_id_map<'a>(links: &'a [RawLink], sink: &mut DetailSink) -> HashMap<&'a str, usize> {
    let mut map = HashMap::with_capacity(links.len());
    for (index, link) in links.iter().enumerate() {
        if let Some(id) = link.id.as_deref() {
            insert_unique_id(&mut map, "links", index, id, link.id_loc, sink);
        }
    }
    map
}

fn insert_unique_id<'a>(
    map: &mut HashMap<&'a str, usize>,
    collection: &str,
    index: usize,
    id: &'a str,
    span: Span,
    sink: &mut DetailSink,
) {
    if let Some(&first) = map.get(id) {
        let pointer = format!("/{collection}/{index}/id");
        let entry = format!("/{collection}/{first}/id");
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
    } else {
        map.insert(id, index);
    }
}

fn validate_groups(groups: &[RawGroup], group_map: &HashMap<&str, usize>, sink: &mut DetailSink) {
    let mut parent = vec![None; groups.len()];
    for (index, group) in groups.iter().enumerate() {
        let Some(parent_id) = group.parent_id.as_deref() else {
            continue;
        };
        if let Some(&parent_index) = group_map.get(parent_id) {
            parent[index] = Some(parent_index);
        } else {
            let mut diagnostic = Diagnostic::error(
                DiagnosticCode::Reference,
                format!(
                    "group {:?} references missing parent group {parent_id:?}",
                    group_label(groups, index)
                ),
            )
            .with_pointer(format!("/groups/{index}/parent_id"))
            .with_entry(parent_id.to_owned());
            if let Some(id) = &group.id {
                diagnostic = diagnostic.with_entity_id(id.clone());
            }
            sink.add(group.parent_loc.or(Some(group.loc)), diagnostic);
        }
    }

    let mut colors = vec![0u8; groups.len()];
    let mut in_cycle = vec![false; groups.len()];
    for start in 0..groups.len() {
        if colors[start] != 0 {
            continue;
        }
        let mut stack = Vec::new();
        let mut positions = HashMap::new();
        let mut cursor = Some(start);
        while let Some(index) = cursor {
            if colors[index] == 2 {
                break;
            }
            if colors[index] == 1 {
                if let Some(&cycle_start) = positions.get(&index) {
                    let cycle = &stack[cycle_start..];
                    for &member in cycle {
                        in_cycle[member] = true;
                    }
                    if let Some(&anchor) = cycle.iter().min() {
                        let mut labels: Vec<String> = cycle
                            .iter()
                            .map(|&member| group_label(groups, member))
                            .collect();
                        let first = labels[0].clone();
                        labels.push(first);
                        let description = labels.join(" -> ");
                        let mut diagnostic = Diagnostic::error(
                            DiagnosticCode::Group,
                            format!("group parent cycle detected: {description}"),
                        )
                        .with_pointer(format!("/groups/{anchor}/parent_id"))
                        .with_entry(format!("cycle={description}"));
                        if let Some(id) = &groups[anchor].id {
                            diagnostic = diagnostic.with_entity_id(id.clone());
                        }
                        sink.add(
                            groups[anchor].parent_loc.or(Some(groups[anchor].loc)),
                            diagnostic,
                        );
                    }
                }
                break;
            }
            colors[index] = 1;
            positions.insert(index, stack.len());
            stack.push(index);
            cursor = parent[index];
        }
        for index in stack {
            colors[index] = 2;
        }
    }

    let mut depths = vec![0usize; groups.len()];
    for start in 0..groups.len() {
        if depths[start] != 0 || in_cycle[start] {
            continue;
        }
        let mut path = Vec::new();
        let mut cursor = Some(start);
        let mut blocked_by_cycle = false;
        while let Some(index) = cursor {
            if in_cycle[index] {
                blocked_by_cycle = true;
                break;
            }
            if depths[index] != 0 {
                break;
            }
            path.push(index);
            cursor = parent[index];
        }
        if blocked_by_cycle {
            continue;
        }
        let mut depth = cursor.map_or(0, |index| depths[index]);
        for index in path.into_iter().rev() {
            depth += 1;
            depths[index] = depth;
            if depth > MAX_GROUP_DEPTH {
                let mut diagnostic = Diagnostic::error(
                    DiagnosticCode::Group,
                    format!(
                        "group {:?} is at depth {depth}, exceeding the maximum of {MAX_GROUP_DEPTH}",
                        group_label(groups, index)
                    ),
                )
                .with_pointer(format!("/groups/{index}/parent_id"))
                .with_entry(format!(
                    "depth={depth},limit={MAX_GROUP_DEPTH}"
                ));
                if let Some(id) = &groups[index].id {
                    diagnostic = diagnostic.with_entity_id(id.clone());
                }
                sink.add(
                    groups[index].parent_loc.or(Some(groups[index].loc)),
                    diagnostic,
                );
            }
        }
    }
}

fn validate_node_groups(
    nodes: &[RawNode],
    group_map: &HashMap<&str, usize>,
    sink: &mut DetailSink,
) {
    for (index, node) in nodes.iter().enumerate() {
        let Some(group_id) = node.group_id.as_deref() else {
            continue;
        };
        if group_map.contains_key(group_id) {
            continue;
        }
        let mut diagnostic = Diagnostic::error(
            DiagnosticCode::Reference,
            format!(
                "node {:?} references missing group {group_id:?}",
                node_label(nodes, index)
            ),
        )
        .with_pointer(format!("/nodes/{index}/group_id"))
        .with_entry(group_id.to_owned());
        if let Some(id) = &node.id {
            diagnostic = diagnostic.with_entity_id(id.clone());
        }
        sink.add(node.group_loc.or(Some(node.loc)), diagnostic);
    }
}

fn validate_ports(
    ports: &[RawPort],
    node_map: &HashMap<&str, usize>,
    sink: &mut DetailSink,
) -> Vec<Option<usize>> {
    let mut port_nodes = Vec::with_capacity(ports.len());
    for (index, port) in ports.iter().enumerate() {
        let node_index = port
            .node_id
            .as_deref()
            .and_then(|id| node_map.get(id).copied());
        if port.node_id.is_some() && node_index.is_none() {
            let missing = port.node_id.as_deref().unwrap_or_default();
            let mut diagnostic = Diagnostic::error(
                DiagnosticCode::Reference,
                format!(
                    "port {:?} references missing node {missing:?}",
                    port_label(ports, index)
                ),
            )
            .with_pointer(format!("/ports/{index}/node_id"))
            .with_entry(missing.to_owned());
            if let Some(id) = &port.id {
                diagnostic = diagnostic.with_entity_id(id.clone());
            }
            sink.add(port.node_loc.or(Some(port.loc)), diagnostic);
        }
        port_nodes.push(node_index);
    }
    port_nodes
}

#[allow(clippy::too_many_arguments)]
fn validate_links(
    nodes: &[RawNode],
    ports: &[RawPort],
    port_nodes: &[Option<usize>],
    links: &[RawLink],
    port_map: &HashMap<&str, usize>,
    link_map: &HashMap<&str, usize>,
    sink: &mut DetailSink,
) {
    let mut incident = vec![false; nodes.len()];
    for (index, link) in links.iter().enumerate() {
        let source_index = link
            .source_port
            .as_deref()
            .and_then(|id| port_map.get(id).copied());
        let target_index = link
            .target_port
            .as_deref()
            .and_then(|id| port_map.get(id).copied());

        if let Some(source_id) = link.source_port.as_deref() {
            if source_index.is_none() {
                emit_missing_link_port(
                    link,
                    index,
                    "source_port",
                    source_id,
                    link.source_loc,
                    sink,
                );
            }
        }
        if let Some(target_id) = link.target_port.as_deref() {
            if target_index.is_none() {
                emit_missing_link_port(
                    link,
                    index,
                    "target_port",
                    target_id,
                    link.target_loc,
                    sink,
                );
            }
        }

        if let Some(port) = source_index.and_then(|port| port_nodes.get(port).copied().flatten()) {
            incident[port] = true;
        }
        if let Some(port) = target_index.and_then(|port| port_nodes.get(port).copied().flatten()) {
            incident[port] = true;
        }

        if let (Some(source_port), Some(target_port)) = (source_index, target_index) {
            if source_port == target_port {
                let port_id = ports[source_port].id.as_deref().unwrap_or("<invalid>");
                let mut diagnostic = Diagnostic::error(
                    DiagnosticCode::Endpoint,
                    format!(
                        "link {:?} connects port {port_id:?} to itself; use two distinct ports",
                        link_label(links, index)
                    ),
                )
                .with_pointer(format!("/links/{index}/target_port"))
                .with_entry(port_id.to_owned());
                if let Some(id) = &link.id {
                    diagnostic = diagnostic.with_entity_id(id.clone());
                }
                sink.add(link.target_loc.or(Some(link.loc)), diagnostic);
            }

            let source_node = port_nodes[source_port];
            let target_node = port_nodes[target_port];
            if source_port != target_port {
                if let (Some(source_node), Some(target_node)) = (source_node, target_node) {
                    if source_node == target_node {
                        let source_id = ports[source_port].id.as_deref().unwrap_or("<invalid>");
                        let target_id = ports[target_port].id.as_deref().unwrap_or("<invalid>");
                        let mut diagnostic = Diagnostic::warning(
                            DiagnosticCode::Loop,
                            format!(
                                "link {:?} loops between ports {source_id:?} and {target_id:?} on node {:?}",
                                link_label(links, index),
                                node_label(nodes, source_node)
                            ),
                        )
                        .with_pointer(format!("/links/{index}/target_port"))
                        .with_entry(format!("{source_id}->{target_id}"));
                        if let Some(id) = &link.id {
                            diagnostic = diagnostic.with_entity_id(id.clone());
                        }
                        sink.add(link.target_loc.or(Some(link.loc)), diagnostic);
                    }
                }
            }
        }

        if let Some(layer) = link.layer {
            check_endpoint_layer(
                nodes,
                ports,
                port_nodes,
                link,
                index,
                "source_port",
                source_index,
                link.source_loc,
                layer,
                sink,
            );
            check_endpoint_layer(
                nodes,
                ports,
                port_nodes,
                link,
                index,
                "target_port",
                target_index,
                link.target_loc,
                layer,
                sink,
            );
        }

        for support in &link.supports {
            let pointer = format!("/links/{index}/supports/{}", support.array_index);
            let Some(&supported_index) = link_map.get(support.id.as_str()) else {
                let mut diagnostic = Diagnostic::error(
                    DiagnosticCode::Reference,
                    format!(
                        "link {:?} references missing support link {:?}",
                        link_label(links, index),
                        support.id
                    ),
                )
                .with_pointer(pointer)
                .with_entry(support.id.clone());
                if let Some(id) = &link.id {
                    diagnostic = diagnostic.with_entity_id(id.clone());
                }
                sink.add(Some(support.span), diagnostic);
                continue;
            };
            if let (Some(host_layer), Some(supported_layer)) =
                (link.layer, links[supported_index].layer)
            {
                if !support_layer_allowed(host_layer, supported_layer) {
                    let host_id = link.id.as_deref().unwrap_or("<invalid>");
                    let supported_id = links[supported_index].id.as_deref().unwrap_or("<invalid>");
                    let mut diagnostic = Diagnostic::error(
                        DiagnosticCode::Layer,
                        format!(
                            "link {host_id:?} ({}) cannot be supported by link {supported_id:?} ({}); supports must descend l3->l2/physical or l2->physical",
                            host_layer.as_str(),
                            supported_layer.as_str()
                        ),
                    )
                    .with_pointer(pointer)
                    .with_entry(format!(
                        "{host_id}({})->{supported_id}({})",
                        host_layer.as_str(),
                        supported_layer.as_str()
                    ));
                    if let Some(id) = &link.id {
                        diagnostic = diagnostic.with_entity_id(id.clone());
                    }
                    sink.add(Some(support.span), diagnostic);
                }
            }
        }
    }

    for (index, node) in nodes.iter().enumerate() {
        if !incident[index] {
            let mut diagnostic = Diagnostic::warning(
                DiagnosticCode::Isolated,
                format!(
                    "node {:?} has no links and will be placed in the isolated region",
                    node_label(nodes, index)
                ),
            )
            .with_pointer(format!("/nodes/{index}"))
            .with_entry("links=0");
            if let Some(id) = &node.id {
                diagnostic = diagnostic.with_entity_id(id.clone());
            }
            sink.add(Some(node.loc), diagnostic);
        }
    }
}

fn validate_node_warnings(nodes: &[RawNode], sink: &mut DetailSink) {
    let mut seen = HashMap::new();
    for (index, node) in nodes.iter().enumerate() {
        let Some(position) = node.position else {
            continue;
        };
        let key = PointKey::new(position);
        if let Some(&first) = seen.get(&key) {
            let mut diagnostic = Diagnostic::warning(
                DiagnosticCode::Coincident,
                format!(
                    "node {:?} shares position ({}, {}) with node {:?}",
                    node_label(nodes, index),
                    position.x,
                    position.y,
                    node_label(nodes, first)
                ),
            )
            .with_pointer(format!("/nodes/{index}/position"))
            .with_entry(format!("/nodes/{first}/position"));
            if let Some(id) = &node.id {
                diagnostic = diagnostic.with_entity_id(id.clone());
            }
            sink.add(node.position_loc.or(Some(node.loc)), diagnostic);
        } else {
            seen.insert(key, index);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn check_endpoint_layer(
    nodes: &[RawNode],
    ports: &[RawPort],
    port_nodes: &[Option<usize>],
    link: &RawLink,
    link_index: usize,
    endpoint_name: &str,
    port_index: Option<usize>,
    span: Option<Span>,
    layer: Layer,
    sink: &mut DetailSink,
) {
    let Some(port_index) = port_index else {
        return;
    };
    let Some(node_index) = port_nodes.get(port_index).copied().flatten() else {
        return;
    };
    let Some(mask) = nodes[node_index].layers else {
        return;
    };
    if mask.contains(layer) {
        return;
    }
    let port_id = ports[port_index].id.as_deref().unwrap_or("<invalid>");
    let mut diagnostic = Diagnostic::error(
        DiagnosticCode::Layer,
        format!(
            "link {:?} uses layer {} on port {port_id:?}, but its node {:?} does not contain that layer",
            link_label_for_layer(link),
            layer.as_str(),
            node_label(nodes, node_index)
        ),
    )
    .with_pointer(format!("/links/{link_index}/{endpoint_name}"))
    .with_entry(format!("{port_id}:missing_layer={}", layer.as_str()));
    if let Some(id) = &link.id {
        diagnostic = diagnostic.with_entity_id(id.clone());
    }
    sink.add(span.or(Some(link.loc)), diagnostic);
}

fn emit_missing_link_port(
    link: &RawLink,
    index: usize,
    endpoint: &str,
    missing_id: &str,
    span: Option<Span>,
    sink: &mut DetailSink,
) {
    let mut diagnostic = Diagnostic::error(
        DiagnosticCode::Reference,
        format!(
            "link {:?} references missing {endpoint} port {missing_id:?}",
            link_label_for_layer(link)
        ),
    )
    .with_pointer(format!("/links/{index}/{endpoint}"))
    .with_entry(missing_id.to_owned());
    if let Some(id) = &link.id {
        diagnostic = diagnostic.with_entity_id(id.clone());
    }
    sink.add(span.or(Some(link.loc)), diagnostic);
}

fn support_layer_allowed(host: Layer, supported: Layer) -> bool {
    matches!(
        (host, supported),
        (Layer::L3, Layer::L2 | Layer::Physical) | (Layer::L2, Layer::Physical)
    )
}

fn group_label(groups: &[RawGroup], index: usize) -> String {
    groups[index]
        .id
        .clone()
        .unwrap_or_else(|| format!("#{index}"))
}

fn node_label(nodes: &[RawNode], index: usize) -> String {
    nodes[index]
        .id
        .clone()
        .unwrap_or_else(|| format!("#{index}"))
}

fn port_label(ports: &[RawPort], index: usize) -> String {
    ports[index]
        .id
        .clone()
        .unwrap_or_else(|| format!("#{index}"))
}

fn link_label(links: &[RawLink], index: usize) -> String {
    links[index]
        .id
        .clone()
        .unwrap_or_else(|| format!("#{index}"))
}

fn link_label_for_layer(link: &RawLink) -> String {
    link.id.clone().unwrap_or_else(|| "<invalid>".to_owned())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PointKey(u64, u64);

impl PointKey {
    fn new(point: Point) -> Self {
        let x = if point.x == 0.0 { 0 } else { point.x.to_bits() };
        let y = if point.y == 0.0 { 0 } else { point.y.to_bits() };
        Self(x, y)
    }
}

fn build_groups(groups: Vec<RawGroup>) -> Result<Vec<Group>, Diagnostics> {
    let mut output = Vec::with_capacity(groups.len());
    for group in groups {
        let Some(id) = group.id else {
            return Err(invariant_error("group.id"));
        };
        let Some(name) = group.name else {
            return Err(invariant_error("group.name"));
        };
        output.push(Group {
            id,
            name,
            parent_id: group.parent_id,
            extensions: group.extensions,
        });
    }
    Ok(output)
}

fn build_nodes(nodes: Vec<RawNode>) -> Result<Vec<Node>, Diagnostics> {
    let mut output = Vec::with_capacity(nodes.len());
    for node in nodes {
        let Some(id) = node.id else {
            return Err(invariant_error("node.id"));
        };
        let Some(name) = node.name else {
            return Err(invariant_error("node.name"));
        };
        let Some(layers) = node.layers else {
            return Err(invariant_error("node.layers"));
        };
        output.push(Node {
            id,
            name,
            tier: node.tier,
            status: node.status,
            layers,
            group_id: node.group_id,
            position: node.position,
            extensions: node.extensions,
        });
    }
    Ok(output)
}

fn build_ports(ports: Vec<RawPort>) -> Result<Vec<Port>, Diagnostics> {
    let mut output = Vec::with_capacity(ports.len());
    for port in ports {
        let Some(id) = port.id else {
            return Err(invariant_error("port.id"));
        };
        let Some(node_id) = port.node_id else {
            return Err(invariant_error("port.node_id"));
        };
        let Some(name) = port.name else {
            return Err(invariant_error("port.name"));
        };
        output.push(Port {
            id,
            node_id,
            name,
            status: port.status,
            extensions: port.extensions,
        });
    }
    Ok(output)
}

fn build_links(links: Vec<RawLink>) -> Result<Vec<Link>, Diagnostics> {
    let mut output = Vec::with_capacity(links.len());
    for link in links {
        let Some(id) = link.id else {
            return Err(invariant_error("link.id"));
        };
        let Some(layer) = link.layer else {
            return Err(invariant_error("link.layer"));
        };
        let Some(source_port) = link.source_port else {
            return Err(invariant_error("link.source_port"));
        };
        let Some(target_port) = link.target_port else {
            return Err(invariant_error("link.target_port"));
        };
        let Some(direction) = link.direction else {
            return Err(invariant_error("link.direction"));
        };
        let name = link.name.unwrap_or_else(|| id.clone());
        output.push(Link {
            id,
            name,
            layer,
            source_port,
            target_port,
            direction,
            status: link.status,
            supports: link
                .supports
                .into_iter()
                .map(|support| support.id)
                .collect(),
            extensions: link.extensions,
        });
    }
    Ok(output)
}

pub(crate) fn child_pointer(base: &str, segment: &str) -> String {
    let mut pointer = String::with_capacity(base.len() + segment.len() + 1);
    pointer.push_str(base);
    pointer.push('/');
    for character in segment.chars() {
        match character {
            '~' => pointer.push_str("~0"),
            '/' => pointer.push_str("~1"),
            _ => pointer.push(character),
        }
    }
    pointer
}

fn invariant_error(field: &str) -> Diagnostics {
    Diagnostics::single(
        Diagnostic::error(
            DiagnosticCode::Schema,
            format!("internal validation invariant failed for `{field}`"),
        )
        .with_entry("stage=validation-internal"),
    )
}

fn detect_bom(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        Some("UTF-8")
    } else if bytes.starts_with(&[0xff, 0xfe]) {
        Some("UTF-16LE")
    } else if bytes.starts_with(&[0xfe, 0xff]) {
        Some("UTF-16BE")
    } else {
        None
    }
}

fn locate_valid_prefix(prefix: &[u8]) -> (u32, u32) {
    let text = std::str::from_utf8(prefix).unwrap_or_default();
    let line = text.bytes().filter(|byte| *byte == b'\n').count() as u32 + 1;
    let after_newline = text.rsplit('\n').next().unwrap_or_default();
    let column = after_newline.chars().count() as u32 + 1;
    (line, column)
}

pub(crate) fn cancel_diagnostic(stage: &str, span: Option<Span>) -> Diagnostics {
    let mut diagnostic = Diagnostic::error(
        DiagnosticCode::Cancel,
        format!(
            "operation cancelled during {stage}; discard this draft and retry after cancellation is cleared"
        ),
    )
    .with_entry(format!("stage={stage},retry=after-cancel-cleared"));
    if let Some(span) = span {
        diagnostic = diagnostic.with_location(span.line, span.column);
    }
    Diagnostics::single(diagnostic)
}

fn bytes_limit_diagnostic(actual: usize, limit: usize, stage: &str) -> Diagnostics {
    Diagnostics::single(
        Diagnostic::error(
            DiagnosticCode::Limit,
            format!(
                "input reached {actual} bytes, exceeding the configured limit of {limit} bytes during {stage}; reduce the package or raise the configured limit before retrying"
            ),
        )
        .with_entry(format!("stage={stage},bytes={actual},limit={limit}")),
    )
}

fn io_diagnostic(path: &Path, error: &std::io::Error) -> Diagnostics {
    Diagnostics::single(
        Diagnostic::error(
            DiagnosticCode::Io,
            format!(
                "failed to read {:?}: {error}; verify the path and permissions, then retry",
                path.display().to_string()
            ),
        )
        .with_entry(format!("stage=file-read,path={}", path.display())),
    )
}
