#![no_std]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::fmt::Write as _;
use core::mem;
use core::panic::PanicInfo;
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

const HEAP_SIZE: usize = 8 * 1024 * 1024;
const READ_CHUNK: usize = 64 * 1024;
const EMIT_CHUNK: usize = 64 * 1024;
const MAX_PLUGIN_FILE_BYTES: u64 = 8 * 1024 * 1024;

#[repr(align(16))]
struct Heap(UnsafeCell<[u8; HEAP_SIZE]>);

unsafe impl Sync for Heap {}

static HEAP: Heap = Heap(UnsafeCell::new([0; HEAP_SIZE]));
static NEXT_ALLOCATION: AtomicUsize = AtomicUsize::new(0);

struct BumpAllocator;

unsafe impl GlobalAlloc for BumpAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let mut current = NEXT_ALLOCATION.load(Ordering::Relaxed);
        loop {
            let mask = layout.align().saturating_sub(1);
            let aligned = match current.checked_add(mask) {
                Some(value) => value & !mask,
                None => return ptr::null_mut(),
            };
            let end = match aligned.checked_add(layout.size()) {
                Some(value) if value <= HEAP_SIZE => value,
                _ => return ptr::null_mut(),
            };
            match NEXT_ALLOCATION.compare_exchange_weak(
                current,
                end,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    return (*HEAP.0.get()).as_mut_ptr().add(aligned);
                }
                Err(actual) => current = actual,
            }
        }
    }

    unsafe fn dealloc(&self, _ptr: *mut u8, _layout: Layout) {}
}

#[global_allocator]
static ALLOCATOR: BumpAllocator = BumpAllocator;

#[panic_handler]
fn panic(_info: &PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}

#[link(wasm_import_module = "et_v1")]
extern "C" {
    fn entry_count() -> i32;
    fn entry_meta(index: i32, dst: *mut u8, cap: i32) -> i32;
    fn read_at(index: i32, offset: i64, dst: *mut u8, cap: i32) -> i32;
    fn emit(src: *const u8, len: i32) -> i32;
    fn progress(permille: i32) -> i32;
    fn diagnostic(src: *const u8, len: i32) -> i32;
    fn cancelled() -> i32;
}

#[derive(Clone)]
struct Entry {
    index: i32,
    path: String,
    basename: String,
    size: u64,
}

struct Device {
    id: String,
    name: String,
    tier: &'static str,
    physical: bool,
}

struct Port {
    id: String,
    node_id: String,
    name: String,
    status: &'static str,
}

struct Link {
    id: String,
    name: String,
    layer: &'static str,
    source_port: String,
    target_port: String,
    direction: &'static str,
    status: &'static str,
}

struct Model {
    network_id: String,
    name: String,
    devices: BTreeMap<String, Device>,
    ports: BTreeMap<String, Port>,
    links: BTreeMap<String, Link>,
}

struct CsvRecord {
    fields: Vec<String>,
    line: u32,
}

struct Problem {
    code: &'static str,
    message: String,
    entry: Option<String>,
    line: Option<u32>,
}

impl Problem {
    fn invalid(message: impl Into<String>, entry: &Entry, line: Option<u32>) -> Self {
        Self {
            code: "P_INVALID",
            message: message.into(),
            entry: Some(entry.path.clone()),
            line,
        }
    }

    fn unmatched(message: impl Into<String>, entry: Option<&Entry>, line: Option<u32>) -> Self {
        Self {
            code: "P_UNMATCHED",
            message: message.into(),
            entry: entry.map(|entry| entry.path.clone()),
            line,
        }
    }
}

enum HostFailure {
    Cancel,
    Internal,
}

#[no_mangle]
pub extern "C" fn parse() -> i32 {
    if is_cancelled() {
        return 3;
    }
    if set_progress(0) < 0 {
        return 3;
    }
    let entries = match list_entries() {
        Ok(entries) => entries,
        Err(HostFailure::Cancel) => return 3,
        Err(HostFailure::Internal) => return 4,
    };
    let mut model = Model {
        network_id: String::new(),
        name: String::new(),
        devices: BTreeMap::new(),
        ports: BTreeMap::new(),
        links: BTreeMap::new(),
    };
    let result = parse_inputs(&entries, &mut model);
    let failure = match result {
        Ok(()) => None,
        Err(Failure::Problem(problem)) => Some(problem),
        Err(Failure::Host(HostFailure::Cancel)) => return 3,
        Err(Failure::Host(HostFailure::Internal)) => return 4,
    };
    if let Some(problem) = failure {
        if emit_diagnostic(&problem) < 0 {
            return 3;
        }
        return 2;
    }
    if set_progress(900) < 0 {
        return 3;
    }
    let output = render_json(&model);
    let emit_result = emit_chunked(output.as_bytes());
    if emit_result < 0 {
        return map_host_return(emit_result);
    }
    let progress_result = set_progress(1000);
    if progress_result < 0 {
        return map_host_return(progress_result);
    }
    0
}

enum Failure {
    Problem(Problem),
    Host(HostFailure),
}

impl From<HostFailure> for Failure {
    fn from(value: HostFailure) -> Self {
        Self::Host(value)
    }
}

fn parse_inputs(entries: &[Entry], model: &mut Model) -> Result<(), Failure> {
    let mut dumps = Vec::new();
    let mut inventories = Vec::new();
    let mut circuits = Vec::new();
    for entry in entries {
        match entry.basename.as_str() {
            "campus.dump" => dumps.push(entry),
            "inventory.csv" => inventories.push(entry),
            "circuits.csv" => circuits.push(entry),
            _ => {}
        }
    }
    if dumps.len() > 1 || inventories.len() > 1 || circuits.len() > 1 {
        let duplicate = dumps
            .get(1)
            .or_else(|| inventories.get(1))
            .or_else(|| circuits.get(1))
            .expect("a duplicate collection is non-empty");
        return Err(Failure::Problem(Problem::invalid(
            "multiple entries share a required input basename",
            duplicate,
            None,
        )));
    }
    if let Some(dump) = dumps.first() {
        let bytes = read_entry(dump)?;
        let (inventory, circuit_data) = split_dump(&bytes, dump)?;
        parse_inventory_csv(&inventory, dump, model)?;
        if set_progress(600) < 0 {
            return Err(Failure::Host(HostFailure::Cancel));
        }
        parse_circuits_csv(&circuit_data, dump, model)?;
        return Ok(());
    }
    let Some(inventory) = inventories.first() else {
        return Err(Failure::Problem(Problem::unmatched(
            "no campus.dump or inventory.csv entry was found",
            None,
            None,
        )));
    };
    let Some(circuit) = circuits.first() else {
        return Err(Failure::Problem(Problem::unmatched(
            "no campus.dump or circuits.csv entry was found",
            None,
            None,
        )));
    };
    let inventory_bytes = read_entry(inventory)?;
    let circuit_bytes = read_entry(circuit)?;
    parse_inventory_csv(&inventory_bytes, inventory, model)?;
    if set_progress(600) < 0 {
        return Err(Failure::Host(HostFailure::Cancel));
    }
    parse_circuits_csv(&circuit_bytes, circuit, model)
}

fn split_dump(bytes: &[u8], entry: &Entry) -> Result<(Vec<u8>, Vec<u8>), Failure> {
    let text = core::str::from_utf8(bytes).map_err(|_| {
        Failure::Problem(Problem::invalid(
            "campus.dump is not valid UTF-8",
            entry,
            None,
        ))
    })?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut inventory = Vec::new();
    let mut circuits = Vec::new();
    let mut section = 0u8;
    let mut saw_inventory = false;
    let mut saw_circuits = false;
    let mut in_quotes = false;
    for line in text.split_inclusive('\n') {
        let bare = line.strip_suffix('\n').unwrap_or(line);
        let bare = bare.strip_suffix('\r').unwrap_or(bare);
        if !in_quotes && bare == "[inventory]" {
            if saw_inventory {
                return Err(Failure::Problem(Problem::invalid(
                    "duplicate [inventory] section",
                    entry,
                    None,
                )));
            }
            saw_inventory = true;
            section = 1;
            continue;
        }
        if !in_quotes && bare == "[circuits]" {
            if saw_circuits {
                return Err(Failure::Problem(Problem::invalid(
                    "duplicate [circuits] section",
                    entry,
                    None,
                )));
            }
            saw_circuits = true;
            section = 2;
            continue;
        }
        if section == 0 {
            if bare.trim().is_empty() {
                continue;
            }
            return Err(Failure::Problem(Problem::invalid(
                "content appears before the first campus.dump section",
                entry,
                None,
            )));
        }
        match section {
            1 => inventory.extend_from_slice(line.as_bytes()),
            2 => circuits.extend_from_slice(line.as_bytes()),
            _ => {}
        }
        update_quote_state(line.as_bytes(), &mut in_quotes);
    }
    if !saw_inventory || !saw_circuits {
        return Err(Failure::Problem(Problem::invalid(
            "campus.dump must contain both [inventory] and [circuits]",
            entry,
            None,
        )));
    }
    Ok((inventory, circuits))
}

fn update_quote_state(bytes: &[u8], in_quotes: &mut bool) {
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'"' {
            if *in_quotes && index + 1 < bytes.len() && bytes[index + 1] == b'"' {
                index += 2;
                continue;
            }
            *in_quotes = !*in_quotes;
        }
        index += 1;
    }
}

fn parse_inventory_csv(bytes: &[u8], entry: &Entry, model: &mut Model) -> Result<(), Failure> {
    let records = parse_csv(bytes, entry)?;
    let Some(header) = records.first() else {
        return Err(Failure::Problem(Problem::invalid(
            "inventory CSV is empty",
            entry,
            None,
        )));
    };
    let network_col = column(header, "network", entry)?;
    let device_col = column(header, "device_id", entry)?;
    let display_col = column(header, "display", entry)?;
    let role_col = column(header, "role", entry)?;
    let key_col = column(header, "port_key", entry)?;
    let name_col = column(header, "if_name", entry)?;
    let state_col = column(header, "state", entry)?;

    let mut first_network: Option<String> = None;
    for record in records.iter().skip(1) {
        if is_cancelled() {
            return Err(Failure::Host(HostFailure::Cancel));
        }
        if record.fields.len() != header.fields.len() {
            return Err(Failure::Problem(Problem::invalid(
                "inventory row has a different column count than its header",
                entry,
                Some(record.line),
            )));
        }
        let network = record.fields[network_col].as_str();
        let device_id = record.fields[device_col].as_str();
        let display = record.fields[display_col].as_str();
        let role = record.fields[role_col].as_str();
        let port_key = record.fields[key_col].as_str();
        let interface = record.fields[name_col].as_str();
        let state = record.fields[state_col].as_str();

        if !valid_topology_id(network) {
            return Err(Failure::Problem(Problem::invalid(
                format!("invalid network id {network:?}"),
                entry,
                Some(record.line),
            )));
        }
        match &first_network {
            None => {
                first_network = Some(network.to_string());
                model.network_id = network.to_string();
                model.name = network.to_string();
            }
            Some(expected) if expected != network => {
                return Err(Failure::Problem(Problem::invalid(
                    "inventory rows contain more than one network",
                    entry,
                    Some(record.line),
                )));
            }
            _ => {}
        }
        if !valid_device_key(device_id) {
            return Err(Failure::Problem(Problem::invalid(
                format!("invalid device_id {device_id:?}"),
                entry,
                Some(record.line),
            )));
        }
        if !valid_port_key(port_key) {
            return Err(Failure::Problem(Problem::invalid(
                format!("invalid port_key {port_key:?}"),
                entry,
                Some(record.line),
            )));
        }
        if !valid_display(display) || !valid_display(interface) {
            return Err(Failure::Problem(Problem::invalid(
                "display and if_name must be non-empty names without control characters",
                entry,
                Some(record.line),
            )));
        }
        let Some(tier) = role_tier(role) else {
            return Err(Failure::Problem(Problem::invalid(
                format!("unsupported role {role:?}"),
                entry,
                Some(record.line),
            )));
        };
        let Some(status) = state_status(state) else {
            return Err(Failure::Problem(Problem::invalid(
                format!("unsupported port state {state:?}"),
                entry,
                Some(record.line),
            )));
        };
        if let Some(device) = model.devices.get(device_id) {
            if device.name != display || device.tier != tier {
                return Err(Failure::Problem(Problem::invalid(
                    format!("device {device_id:?} has conflicting rows"),
                    entry,
                    Some(record.line),
                )));
            }
        } else {
            model.devices.insert(
                device_id.to_string(),
                Device {
                    id: device_id.to_string(),
                    name: display.to_string(),
                    tier,
                    physical: true,
                },
            );
        }
        let port_id = format!("{device_id}:{port_key}");
        if model.ports.contains_key(&port_id) {
            return Err(Failure::Problem(Problem::invalid(
                format!("duplicate port {port_id:?}"),
                entry,
                Some(record.line),
            )));
        }
        model.ports.insert(
            port_id.clone(),
            Port {
                id: port_id,
                node_id: device_id.to_string(),
                name: interface.to_string(),
                status,
            },
        );
    }
    if first_network.is_none() {
        return Err(Failure::Problem(Problem::invalid(
            "inventory CSV has no device rows",
            entry,
            None,
        )));
    }
    Ok(())
}

fn parse_circuits_csv(bytes: &[u8], entry: &Entry, model: &mut Model) -> Result<(), Failure> {
    let records = parse_csv(bytes, entry)?;
    let Some(header) = records.first() else {
        return Err(Failure::Problem(Problem::invalid(
            "circuits CSV is empty",
            entry,
            None,
        )));
    };
    let id_col = column(header, "circuit_id", entry)?;
    let left_device_col = column(header, "left_device", entry)?;
    let left_key_col = column(header, "left_key", entry)?;
    let right_device_col = column(header, "right_device", entry)?;
    let right_key_col = column(header, "right_key", entry)?;
    let type_col = column(header, "type", entry)?;
    let state_col = column(header, "state", entry)?;

    for record in records.iter().skip(1) {
        if is_cancelled() {
            return Err(Failure::Host(HostFailure::Cancel));
        }
        if record.fields.len() != header.fields.len() {
            return Err(Failure::Problem(Problem::invalid(
                "circuits row has a different column count than its header",
                entry,
                Some(record.line),
            )));
        }
        let circuit_id = record.fields[id_col].as_str();
        let left_device = record.fields[left_device_col].as_str();
        let left_key = record.fields[left_key_col].as_str();
        let right_device = record.fields[right_device_col].as_str();
        let right_key = record.fields[right_key_col].as_str();
        let circuit_type = record.fields[type_col].as_str();
        let state = record.fields[state_col].as_str();

        if !valid_topology_id(circuit_id) {
            return Err(Failure::Problem(Problem::invalid(
                format!("invalid circuit_id {circuit_id:?}"),
                entry,
                Some(record.line),
            )));
        }
        if model.links.contains_key(circuit_id) {
            return Err(Failure::Problem(Problem::invalid(
                format!("duplicate circuit {circuit_id:?}"),
                entry,
                Some(record.line),
            )));
        }
        let source_port = format!("{left_device}:{left_key}");
        let target_port = format!("{right_device}:{right_key}");
        if !model.ports.contains_key(&source_port) {
            return Err(Failure::Problem(Problem::unmatched(
                format!("circuit {circuit_id:?} references missing left endpoint {source_port:?}"),
                Some(entry),
                Some(record.line),
            )));
        }
        if !model.ports.contains_key(&target_port) {
            return Err(Failure::Problem(Problem::unmatched(
                format!("circuit {circuit_id:?} references missing right endpoint {target_port:?}"),
                Some(entry),
                Some(record.line),
            )));
        }
        if source_port == target_port {
            return Err(Failure::Problem(Problem::invalid(
                format!("circuit {circuit_id:?} connects a port to itself"),
                entry,
                Some(record.line),
            )));
        }
        let (layer, direction) = match circuit_type {
            "PHY" => ("physical", "both"),
            _ => {
                return Err(Failure::Problem(Problem::invalid(
                    format!("unsupported circuit type {circuit_type:?}"),
                    entry,
                    Some(record.line),
                )));
            }
        };
        let Some(status) = state_status(state) else {
            return Err(Failure::Problem(Problem::invalid(
                format!("unsupported circuit state {state:?}"),
                entry,
                Some(record.line),
            )));
        };
        if let Some(device) = model.devices.get_mut(left_device) {
            device.physical = true;
        }
        if let Some(device) = model.devices.get_mut(right_device) {
            device.physical = true;
        }
        model.links.insert(
            circuit_id.to_string(),
            Link {
                id: circuit_id.to_string(),
                name: circuit_id.to_string(),
                layer,
                source_port,
                target_port,
                direction,
                status,
            },
        );
    }
    Ok(())
}

fn column(header: &CsvRecord, name: &str, entry: &Entry) -> Result<usize, Failure> {
    header
        .fields
        .iter()
        .position(|candidate| candidate == name)
        .ok_or_else(|| {
            Failure::Problem(Problem::invalid(
                format!("CSV header is missing required column {name:?}"),
                entry,
                Some(header.line),
            ))
        })
}

fn parse_csv(bytes: &[u8], entry: &Entry) -> Result<Vec<CsvRecord>, Failure> {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let text = core::str::from_utf8(bytes).map_err(|_| {
        Failure::Problem(Problem::invalid(
            "CSV input is not valid UTF-8",
            entry,
            None,
        ))
    })?;
    let mut records = Vec::new();
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut in_quotes = false;
    let mut just_closed = false;
    let mut field_started = false;
    let mut record_started = false;
    let mut line = 1u32;
    let mut record_line = 1u32;

    while let Some(character) = chars.next() {
        if in_quotes {
            if character == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                    just_closed = true;
                }
            } else {
                if character == '\n' {
                    line = line.saturating_add(1);
                }
                field.push(character);
            }
            continue;
        }
        match character {
            '"' if field.is_empty() && !field_started && !just_closed => {
                in_quotes = true;
                field_started = true;
                record_started = true;
            }
            ',' => {
                fields.push(mem::take(&mut field));
                field_started = false;
                just_closed = false;
                record_started = true;
            }
            '\r' | '\n' => {
                if character == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                line = line.saturating_add(1);
                if record_started || field_started || just_closed || !fields.is_empty() {
                    fields.push(mem::take(&mut field));
                    records.push(CsvRecord {
                        fields: mem::take(&mut fields),
                        line: record_line,
                    });
                }
                record_line = line;
                field_started = false;
                just_closed = false;
                record_started = false;
            }
            _ if just_closed => {
                return Err(Failure::Problem(Problem::invalid(
                    "unexpected character after a quoted CSV field",
                    entry,
                    Some(line),
                )));
            }
            _ => {
                field.push(character);
                field_started = true;
                record_started = true;
            }
        }
    }
    if in_quotes {
        return Err(Failure::Problem(Problem::invalid(
            "unterminated quoted CSV field",
            entry,
            Some(line),
        )));
    }
    if record_started || field_started || just_closed || !fields.is_empty() {
        fields.push(field);
        records.push(CsvRecord {
            fields,
            line: record_line,
        });
    }
    Ok(records)
}

fn list_entries() -> Result<Vec<Entry>, HostFailure> {
    if is_cancelled() {
        return Err(HostFailure::Cancel);
    }
    let count = unsafe { entry_count() };
    if count < 0 || count > 10_000 {
        return Err(HostFailure::Internal);
    }
    let mut entries = Vec::with_capacity(count as usize);
    for index in 0..count {
        if is_cancelled() {
            return Err(HostFailure::Cancel);
        }
        let required = unsafe { entry_meta(index, ptr::null_mut(), 0) };
        if required == -5 {
            return Err(HostFailure::Cancel);
        }
        if required <= 0 || required > 8192 {
            return Err(HostFailure::Internal);
        }
        let mut meta = vec![0u8; required as usize];
        let written = unsafe { entry_meta(index, meta.as_mut_ptr(), required) };
        if written < 0 {
            return Err(if written == -5 {
                HostFailure::Cancel
            } else {
                HostFailure::Internal
            });
        }
        if written != required {
            return Err(HostFailure::Internal);
        }
        let (path, size) = parse_entry_meta(&meta).ok_or(HostFailure::Internal)?;
        let basename = path
            .rsplit_once('/')
            .map_or_else(|| path.clone(), |(_, name)| name.to_string());
        entries.push(Entry {
            index,
            path,
            basename,
            size,
        });
    }
    Ok(entries)
}

fn read_entry(entry: &Entry) -> Result<Vec<u8>, Failure> {
    if entry.size > MAX_PLUGIN_FILE_BYTES {
        return Err(Failure::Problem(Problem::invalid(
            format!(
                "input entry {} exceeds this example plugin's 8 MiB limit",
                entry.path
            ),
            entry,
            None,
        )));
    }
    let size = entry.size as usize;
    let mut bytes = vec![0u8; size];
    let mut offset = 0usize;
    while offset < size {
        if is_cancelled() {
            return Err(Failure::Host(HostFailure::Cancel));
        }
        let remaining = size - offset;
        let chunk = remaining.min(READ_CHUNK);
        let read = unsafe {
            read_at(
                entry.index,
                offset as i64,
                bytes.as_mut_ptr().add(offset),
                chunk as i32,
            )
        };
        if read < 0 {
            return Err(Failure::Host(if read == -5 {
                HostFailure::Cancel
            } else {
                HostFailure::Internal
            }));
        }
        if read == 0 || read as usize > chunk {
            return Err(Failure::Host(HostFailure::Internal));
        }
        offset += read as usize;
    }
    Ok(bytes)
}

fn parse_entry_meta(bytes: &[u8]) -> Option<(String, u64)> {
    let text = core::str::from_utf8(bytes).ok()?;
    let bytes = text.as_bytes();
    let mut index = 0usize;
    skip_ws(bytes, &mut index);
    if bytes.get(index) != Some(&b'{') {
        return None;
    }
    index += 1;
    let mut path = None;
    let mut size = None;
    loop {
        skip_ws(bytes, &mut index);
        if bytes.get(index) == Some(&b'}') {
            index += 1;
            break;
        }
        let key = parse_json_string(text, &mut index)?;
        skip_ws(bytes, &mut index);
        if bytes.get(index) != Some(&b':') {
            return None;
        }
        index += 1;
        skip_ws(bytes, &mut index);
        match key.as_str() {
            "path" => path = Some(parse_json_string(text, &mut index)?),
            "size" => size = Some(parse_u64(text, &mut index)?),
            _ => return None,
        }
        skip_ws(bytes, &mut index);
        match bytes.get(index) {
            Some(b',') => index += 1,
            Some(b'}') => {
                index += 1;
                break;
            }
            _ => return None,
        }
    }
    skip_ws(bytes, &mut index);
    if index != bytes.len() {
        return None;
    }
    Some((path?, size?))
}

fn parse_json_string(text: &str, index: &mut usize) -> Option<String> {
    let bytes = text.as_bytes();
    if bytes.get(*index) != Some(&b'"') {
        return None;
    }
    *index += 1;
    let mut output = String::new();
    while *index < bytes.len() {
        match bytes[*index] {
            b'"' => {
                *index += 1;
                return Some(output);
            }
            b'\\' => {
                *index += 1;
                let escaped = *bytes.get(*index)?;
                *index += 1;
                match escaped {
                    b'"' => output.push('"'),
                    b'\\' => output.push('\\'),
                    b'/' => output.push('/'),
                    b'b' => output.push('\u{0008}'),
                    b'f' => output.push('\u{000c}'),
                    b'n' => output.push('\n'),
                    b'r' => output.push('\r'),
                    b't' => output.push('\t'),
                    b'u' => {
                        let value = parse_hex4(bytes, index)?;
                        output.push(char::from_u32(value)?);
                    }
                    _ => return None,
                }
            }
            _ => {
                let character = text.get(*index..)?.chars().next()?;
                output.push(character);
                *index += character.len_utf8();
            }
        }
    }
    None
}

fn parse_hex4(bytes: &[u8], index: &mut usize) -> Option<u32> {
    let end = index.checked_add(4)?;
    let digits = bytes.get(*index..end)?;
    let mut value = 0u32;
    for digit in digits {
        value = value.checked_mul(16)?;
        value += match digit {
            b'0'..=b'9' => u32::from(*digit - b'0'),
            b'a'..=b'f' => u32::from(*digit - b'a' + 10),
            b'A'..=b'F' => u32::from(*digit - b'A' + 10),
            _ => return None,
        };
    }
    *index = end;
    Some(value)
}

fn parse_u64(text: &str, index: &mut usize) -> Option<u64> {
    let bytes = text.as_bytes();
    let start = *index;
    let mut value = 0u64;
    while let Some(byte) = bytes.get(*index) {
        if !byte.is_ascii_digit() {
            break;
        }
        value = value
            .checked_mul(10)?
            .checked_add(u64::from(*byte - b'0'))?;
        *index += 1;
    }
    (*index > start).then_some(value)
}

fn skip_ws(bytes: &[u8], index: &mut usize) {
    while matches!(bytes.get(*index), Some(b' ' | b'\n' | b'\r' | b'\t')) {
        *index += 1;
    }
}

fn render_json(model: &Model) -> String {
    let mut output = String::new();
    output.push_str("{\"schema_version\":\"1.0\",\"network_id\":");
    push_json_string(&mut output, &model.network_id);
    output.push_str(",\"name\":");
    push_json_string(&mut output, &model.name);
    output.push_str(",\"groups\":[],\"nodes\":[");
    let mut first = true;
    for device in model.devices.values() {
        if !first {
            output.push(',');
        }
        first = false;
        output.push_str("{\"id\":");
        push_json_string(&mut output, &device.id);
        output.push_str(",\"name\":");
        push_json_string(&mut output, &device.name);
        output.push_str(",\"tier\":");
        push_json_string(&mut output, device.tier);
        output.push_str(",\"status\":\"unknown\",\"layers\":[");
        if device.physical {
            output.push_str("\"physical\"");
        }
        output.push_str("]}");
    }
    output.push_str("],\"ports\":[");
    first = true;
    for port in model.ports.values() {
        if !first {
            output.push(',');
        }
        first = false;
        output.push_str("{\"id\":");
        push_json_string(&mut output, &port.id);
        output.push_str(",\"node_id\":");
        push_json_string(&mut output, &port.node_id);
        output.push_str(",\"name\":");
        push_json_string(&mut output, &port.name);
        output.push_str(",\"status\":");
        push_json_string(&mut output, port.status);
        output.push('}');
    }
    output.push_str("],\"links\":[");
    first = true;
    for link in model.links.values() {
        if !first {
            output.push(',');
        }
        first = false;
        output.push_str("{\"id\":");
        push_json_string(&mut output, &link.id);
        output.push_str(",\"name\":");
        push_json_string(&mut output, &link.name);
        output.push_str(",\"layer\":");
        push_json_string(&mut output, link.layer);
        output.push_str(",\"source_port\":");
        push_json_string(&mut output, &link.source_port);
        output.push_str(",\"target_port\":");
        push_json_string(&mut output, &link.target_port);
        output.push_str(",\"direction\":");
        push_json_string(&mut output, link.direction);
        output.push_str(",\"status\":");
        push_json_string(&mut output, link.status);
        output.push('}');
    }
    output.push_str("]}");
    output
}

fn push_json_string(output: &mut String, value: &str) {
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{0008}' => output.push_str("\\b"),
            '\u{000c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            character if character < '\u{0020}' => {
                let _ = write!(output, "\\u{:04x}", character as u32);
            }
            character => output.push(character),
        }
    }
    output.push('"');
}

fn emit_diagnostic(problem: &Problem) -> i32 {
    let mut json = String::new();
    json.push_str("{\"severity\":\"error\",\"code\":");
    push_json_string(&mut json, problem.code);
    json.push_str(",\"message\":");
    push_json_string(&mut json, &problem.message);
    if let Some(entry) = &problem.entry {
        json.push_str(",\"entry\":");
        push_json_string(&mut json, entry);
    }
    if let Some(line) = problem.line {
        let _ = write!(json, ",\"line\":{line}");
    }
    json.push('}');
    let bytes = json.as_bytes();
    if bytes.len() > 8192 {
        return -6;
    }
    unsafe { diagnostic(bytes.as_ptr(), bytes.len() as i32) }
}

fn emit_chunked(bytes: &[u8]) -> i32 {
    let mut offset = 0usize;
    while offset < bytes.len() {
        if is_cancelled() {
            return -5;
        }
        let chunk = (bytes.len() - offset).min(EMIT_CHUNK);
        let result = unsafe { emit(bytes.as_ptr().add(offset), chunk as i32) };
        if result < 0 {
            return result;
        }
        offset += chunk;
    }
    0
}

fn set_progress(permille: i32) -> i32 {
    unsafe { progress(permille) }
}

fn is_cancelled() -> bool {
    unsafe { cancelled() != 0 }
}

fn map_host_return(result: i32) -> i32 {
    if result == -5 {
        3
    } else {
        4
    }
}

fn valid_topology_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > 128 || !value.is_ascii() {
        return false;
    }
    bytes[0].is_ascii_alphanumeric()
        && bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'))
}

fn valid_device_key(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

fn valid_port_key(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn valid_display(value: &str) -> bool {
    !value.trim().is_empty() && value.chars().count() <= 256 && !value.chars().any(char::is_control)
}

fn role_tier(role: &str) -> Option<&'static str> {
    match role {
        "C" => Some("core"),
        "A" => Some("aggregation"),
        "S" => Some("access"),
        _ => None,
    }
}

fn state_status(state: &str) -> Option<&'static str> {
    match state {
        "D" => Some("down"),
        "U" => Some("up"),
        _ => None,
    }
}
