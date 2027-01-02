use crate::{Diagnostic, DiagnosticCode, Severity, MAX_JSON_DEPTH};
use serde_json::{Map, Number, Value};
use std::collections::HashMap;

const CANCEL_POLL_INTERVAL: usize = 4_096;
const DIRECT_F64_PARSE_LIMIT: usize = 4_096;
// Every binary64 rounding boundary fits within 768 significant decimal digits.
const MAX_F64_SIGNIFICANT_DIGITS: usize = 768;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    pub offset: usize,
    pub line: u32,
    pub column: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct ParsedValue {
    pub kind: ValueKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum ValueKind {
    Null,
    Bool(bool),
    Number(JsonNumber),
    String(String),
    Array(Vec<ParsedValue>),
    Object(Vec<ObjectMember>),
}

#[derive(Clone, Debug)]
pub(crate) struct ObjectMember {
    pub key: String,
    pub key_span: Span,
    pub value: ParsedValue,
}

#[derive(Clone, Debug)]
pub(crate) struct JsonNumber {
    f64_value: f64,
    json: Number,
}

impl JsonNumber {
    #[must_use]
    pub fn as_f64(&self) -> f64 {
        self.f64_value
    }

    #[must_use]
    pub fn to_json(&self) -> Number {
        self.json.clone()
    }
}

impl ParsedValue {
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match &self.kind {
            ValueKind::String(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_array(&self) -> Option<&[ParsedValue]> {
        match &self.kind {
            ValueKind::Array(values) => Some(values),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_object(&self) -> Option<&[ObjectMember]> {
        match &self.kind {
            ValueKind::Object(members) => Some(members),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_number(&self) -> Option<&JsonNumber> {
        match &self.kind {
            ValueKind::Number(number) => Some(number),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ParseFailure {
    pub code: DiagnosticCode,
    pub message: String,
    pub pointer: Option<String>,
    pub entry: Option<String>,
    pub span: Option<Span>,
}

impl ParseFailure {
    pub fn into_diagnostic(self) -> Diagnostic {
        let mut diagnostic = Diagnostic::new(Severity::Error, self.code, self.message);
        diagnostic.pointer = self.pointer;
        diagnostic.entry = self.entry;
        if let Some(span) = self.span {
            diagnostic.line = Some(span.line);
            diagnostic.column = Some(span.column);
        }
        diagnostic
    }
}

#[derive(Clone, Debug)]
enum PathPart {
    Key(String),
    Index(usize),
}

pub(crate) fn parse_json_with_entity_keys<'keys>(
    source: &str,
    max_entities: usize,
    entity_keys: &'keys [&'keys str],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<ParsedValue, ParseFailure> {
    let mut parser = Parser {
        source,
        bytes: source.as_bytes(),
        pos: 0,
        line: 1,
        column: 1,
        work_units: 0,
        entities_seen: 0,
        max_entities,
        entity_keys,
        path: Vec::new(),
        cancel,
    };

    parser.skip_whitespace()?;
    if parser.pos == parser.bytes.len() {
        return Err(parser.json_error("expected a JSON value"));
    }

    let root = parser.parse_value(1, false)?;
    parser.skip_whitespace()?;
    if parser.pos != parser.bytes.len() {
        let span = parser.span();
        return Err(ParseFailure {
            code: DiagnosticCode::Json,
            message: "multiple root values or trailing data after the root value are not allowed"
                .to_owned(),
            pointer: Some(String::new()),
            entry: Some(parser.source[parser.pos..].chars().take(32).collect()),
            span: Some(span),
        });
    }
    Ok(root)
}

struct Parser<'a, 'keys> {
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: u32,
    column: u32,
    work_units: usize,
    entities_seen: usize,
    max_entities: usize,
    entity_keys: &'keys [&'keys str],
    path: Vec<PathPart>,
    cancel: &'a (dyn Fn() -> bool + Sync),
}

impl Parser<'_, '_> {
    fn span(&self) -> Span {
        Span {
            offset: self.pos,
            line: self.line,
            column: self.column,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) {
        let byte = self.bytes[self.pos];
        self.pos += 1;
        if byte == b'\n' {
            self.line += 1;
            self.column = 1;
        } else if byte & 0b1100_0000 != 0b1000_0000 {
            self.column += 1;
        }
    }

    fn bump_checked(&mut self) -> Result<(), ParseFailure> {
        self.bump();
        self.tick()
    }

    fn skip_whitespace(&mut self) -> Result<(), ParseFailure> {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.bump();
            self.tick()?;
        }
        Ok(())
    }

    fn tick(&mut self) -> Result<(), ParseFailure> {
        self.work_units = self.work_units.saturating_add(1);
        if self.work_units >= CANCEL_POLL_INTERVAL {
            self.work_units = 0;
            if (self.cancel)() {
                return Err(self.cancel_error("json"));
            }
        }
        Ok(())
    }

    fn parse_value(
        &mut self,
        depth: usize,
        count_entity_array: bool,
    ) -> Result<ParsedValue, ParseFailure> {
        self.tick()?;
        if depth > MAX_JSON_DEPTH {
            return Err(ParseFailure {
                code: DiagnosticCode::Limit,
                message: format!(
                    "JSON nesting depth {depth} exceeds the limit of {MAX_JSON_DEPTH}; reduce nesting before retrying"
                ),
                pointer: Some(self.pointer()),
                entry: Some(format!("stage=json,json_depth={depth},limit={MAX_JSON_DEPTH}")),
                span: Some(self.span()),
            });
        }

        let span = self.span();
        let kind = match self.peek() {
            Some(b'{') => ValueKind::Object(self.parse_object(depth)?),
            Some(b'[') => ValueKind::Array(self.parse_array(depth, count_entity_array)?),
            Some(b'"') => ValueKind::String(self.parse_string()?),
            Some(b't') => {
                self.consume_literal(b"true")?;
                ValueKind::Bool(true)
            }
            Some(b'f') => {
                self.consume_literal(b"false")?;
                ValueKind::Bool(false)
            }
            Some(b'n') => {
                self.consume_literal(b"null")?;
                ValueKind::Null
            }
            Some(b'-' | b'0'..=b'9') => ValueKind::Number(self.parse_number()?),
            Some(byte) => {
                return Err(self.json_error_at(
                    format!("unexpected byte 0x{byte:02x} while expecting a JSON value"),
                    span,
                ));
            }
            None => return Err(self.json_error_at("unexpected end of JSON input", span)),
        };
        Ok(ParsedValue { kind, span })
    }

    fn parse_object(&mut self, depth: usize) -> Result<Vec<ObjectMember>, ParseFailure> {
        self.bump();
        self.skip_whitespace()?;
        let mut members = Vec::new();
        let mut seen: HashMap<String, Span> = HashMap::new();
        if self.peek() == Some(b'}') {
            self.bump();
            return Ok(members);
        }

        loop {
            self.tick()?;
            self.skip_whitespace()?;
            if self.peek() != Some(b'"') {
                return Err(self.json_error("expected a string object key"));
            }
            let key_span = self.span();
            let key = self.parse_string()?;
            if let Some(&first_span) = seen.get(&key) {
                let mut pointer = self.pointer();
                append_pointer_segment(&mut pointer, &key);
                let mut first_pointer = self.pointer();
                append_pointer_segment(&mut first_pointer, &key);
                return Err(ParseFailure {
                    code: DiagnosticCode::Duplicate,
                    message: format!(
                        "duplicate object key {key:?}; first occurrence was at line {}, column {} ({first_pointer})",
                        first_span.line, first_span.column
                    ),
                    pointer: Some(pointer),
                    entry: Some(first_pointer),
                    span: Some(key_span),
                });
            }
            seen.insert(key.clone(), key_span);

            self.skip_whitespace()?;
            if self.peek() != Some(b':') {
                return Err(self.json_error("expected ':' after object key"));
            }
            self.bump();
            self.skip_whitespace()?;

            let count_entities = depth == 1 && self.entity_keys.contains(&key.as_str());
            self.path.push(PathPart::Key(key));
            let value = self.parse_value(depth + 1, count_entities)?;
            let key = match self.path.pop() {
                Some(PathPart::Key(key)) => key,
                _ => unreachable!("object key path frame must be present"),
            };
            members.push(ObjectMember {
                key,
                key_span,
                value,
            });

            self.skip_whitespace()?;
            match self.peek() {
                Some(b',') => {
                    self.bump();
                }
                Some(b'}') => {
                    self.bump();
                    break;
                }
                _ => return Err(self.json_error("expected ',' or '}' in object")),
            }
        }
        Ok(members)
    }

    fn parse_array(
        &mut self,
        depth: usize,
        count_entities: bool,
    ) -> Result<Vec<ParsedValue>, ParseFailure> {
        self.bump();
        self.skip_whitespace()?;
        let mut values = Vec::new();
        if self.peek() == Some(b']') {
            self.bump();
            return Ok(values);
        }

        loop {
            self.tick()?;
            self.skip_whitespace()?;
            let index = values.len();
            if count_entities {
                self.entities_seen += 1;
                if self.entities_seen > self.max_entities {
                    let mut pointer = self.pointer();
                    append_pointer_segment(&mut pointer, &index.to_string());
                    return Err(ParseFailure {
                        code: DiagnosticCode::Limit,
                        message: format!(
                            "entity count {} exceeds the configured limit of {}; reduce the package or raise the limit before retrying",
                            self.entities_seen, self.max_entities
                        ),
                        pointer: Some(pointer),
                        entry: Some(format!(
                            "stage=json,entities={},limit={}",
                            self.entities_seen, self.max_entities
                        )),
                        span: Some(self.span()),
                    });
                }
            }
            self.path.push(PathPart::Index(index));
            let value = self.parse_value(depth + 1, false)?;
            self.path.pop();
            values.push(value);

            self.skip_whitespace()?;
            match self.peek() {
                Some(b',') => {
                    self.bump();
                }
                Some(b']') => {
                    self.bump();
                    break;
                }
                _ => return Err(self.json_error("expected ',' or ']' in array")),
            }
        }
        Ok(values)
    }

    fn parse_string(&mut self) -> Result<String, ParseFailure> {
        self.bump();
        let mut output = String::new();
        let mut segment_start = self.pos;

        loop {
            let Some(byte) = self.peek() else {
                return Err(self.json_error("unterminated JSON string"));
            };
            match byte {
                b'"' => {
                    output.push_str(&self.source[segment_start..self.pos]);
                    self.bump();
                    return Ok(output);
                }
                b'\\' => {
                    output.push_str(&self.source[segment_start..self.pos]);
                    self.bump_checked()?;
                    let escaped = self.parse_escape()?;
                    output.push(escaped);
                    segment_start = self.pos;
                }
                0x00..=0x1f => {
                    return Err(self.json_error("unescaped control character in JSON string"));
                }
                _ => {
                    self.bump();
                    self.tick()?;
                }
            }
        }
    }

    fn parse_escape(&mut self) -> Result<char, ParseFailure> {
        let Some(byte) = self.peek() else {
            return Err(self.json_error("incomplete escape sequence in JSON string"));
        };
        self.bump_checked()?;
        match byte {
            b'"' => Ok('"'),
            b'\\' => Ok('\\'),
            b'/' => Ok('/'),
            b'b' => Ok('\u{0008}'),
            b'f' => Ok('\u{000c}'),
            b'n' => Ok('\n'),
            b'r' => Ok('\r'),
            b't' => Ok('\t'),
            b'u' => self.parse_unicode_escape(),
            _ => Err(self.json_error("invalid escape sequence in JSON string")),
        }
    }

    fn parse_unicode_escape(&mut self) -> Result<char, ParseFailure> {
        let first = self.parse_hex_quad()?;
        if (0xd800..=0xdbff).contains(&first) {
            if !self.bytes[self.pos..].starts_with(b"\\u") {
                return Err(self.json_error("high surrogate must be followed by a low surrogate"));
            }
            self.bump_checked()?;
            self.bump_checked()?;
            let second = self.parse_hex_quad()?;
            if !(0xdc00..=0xdfff).contains(&second) {
                return Err(self.json_error("invalid low surrogate in Unicode escape"));
            }
            let codepoint =
                0x1_0000 + ((u32::from(first) - 0xd800) << 10) + (u32::from(second) - 0xdc00);
            char::from_u32(codepoint).ok_or_else(|| self.json_error("invalid Unicode scalar value"))
        } else if (0xdc00..=0xdfff).contains(&first) {
            Err(self.json_error("unexpected low surrogate in Unicode escape"))
        } else {
            char::from_u32(u32::from(first))
                .ok_or_else(|| self.json_error("invalid Unicode scalar value"))
        }
    }

    fn parse_hex_quad(&mut self) -> Result<u16, ParseFailure> {
        let mut value = 0u16;
        for _ in 0..4 {
            let Some(byte) = self.peek() else {
                return Err(self.json_error("incomplete Unicode escape"));
            };
            let digit = match byte {
                b'0'..=b'9' => u16::from(byte - b'0'),
                b'a'..=b'f' => u16::from(byte - b'a' + 10),
                b'A'..=b'F' => u16::from(byte - b'A' + 10),
                _ => return Err(self.json_error("invalid hex digit in Unicode escape")),
            };
            self.bump_checked()?;
            value = (value << 4) | digit;
        }
        Ok(value)
    }

    fn consume_literal(&mut self, literal: &[u8]) -> Result<(), ParseFailure> {
        if !self.bytes[self.pos..].starts_with(literal) {
            return Err(self.json_error("invalid JSON literal"));
        }
        for _ in literal {
            self.bump();
        }
        Ok(())
    }

    fn parse_number(&mut self) -> Result<JsonNumber, ParseFailure> {
        let span = self.span();
        let start = self.pos;

        let negative = self.peek() == Some(b'-');
        if negative {
            self.bump();
            self.tick()?;
        }
        match self.peek() {
            Some(b'0') => {
                self.bump();
                self.tick()?;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(
                        self.json_error_at("leading zero is not allowed in a JSON number", span)
                    );
                }
            }
            Some(b'1'..=b'9') => {
                self.bump();
                self.tick()?;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.bump();
                    self.tick()?;
                }
            }
            _ => {
                return Err(self.json_error_at("expected a digit in JSON number", span));
            }
        }

        let mut integer_literal = true;
        if self.peek() == Some(b'.') {
            integer_literal = false;
            self.bump();
            self.tick()?;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.json_error_at("expected digits after decimal point", span));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.bump();
                self.tick()?;
            }
        }

        if matches!(self.peek(), Some(b'e' | b'E')) {
            integer_literal = false;
            self.bump();
            self.tick()?;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.bump();
                self.tick()?;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.json_error_at("expected digits in number exponent", span));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.bump();
                self.tick()?;
            }
        }

        if matches!(self.peek(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'.')) {
            return Err(self.json_error_at("invalid suffix on JSON number", span));
        }

        let end = self.pos;
        let f64_value = self.parse_f64_literal(start, end, span)?;

        let json = if integer_literal {
            let integer = if end - start <= 20 {
                let raw = &self.source[start..end];
                if negative {
                    raw.parse::<i64>().ok().map(Number::from)
                } else {
                    raw.parse::<u64>().ok().map(Number::from)
                }
            } else {
                None
            };
            match integer {
                Some(number) => number,
                None => Number::from_f64(f64_value).ok_or_else(|| {
                    self.json_error_at(
                        format!(
                            "number {} cannot be represented",
                            self.number_description(start, end)
                        ),
                        span,
                    )
                })?,
            }
        } else {
            Number::from_f64(f64_value).ok_or_else(|| {
                self.json_error_at(
                    format!(
                        "number {} is not a finite JSON number",
                        self.number_description(start, end)
                    ),
                    span,
                )
            })?
        };

        Ok(JsonNumber { f64_value, json })
    }

    fn parse_f64_literal(
        &mut self,
        start: usize,
        end: usize,
        span: Span,
    ) -> Result<f64, ParseFailure> {
        let value = if end - start <= DIRECT_F64_PARSE_LIMIT {
            self.source[start..end].parse::<f64>().map_err(|_| {
                self.json_error_at(
                    format!(
                        "number {} cannot be represented as a finite f64",
                        self.number_description(start, end)
                    ),
                    span,
                )
            })?
        } else {
            self.parse_long_f64(start, end, span)?
        };
        if !value.is_finite() {
            return Err(self.json_error_at(
                format!(
                    "number {} overflows finite f64",
                    self.number_description(start, end)
                ),
                span,
            ));
        }
        self.tick()?;
        Ok(value)
    }

    fn parse_long_f64(
        &mut self,
        start: usize,
        end: usize,
        span: Span,
    ) -> Result<f64, ParseFailure> {
        let mut index = start;
        let negative = self.bytes[index] == b'-';
        if negative {
            index += 1;
            self.tick()?;
        }

        let mut integer_digits = 0usize;
        let mut digit_position = 0usize;
        let mut first_nonzero = None;
        let mut significant = Vec::with_capacity(MAX_F64_SIGNIFICANT_DIGITS);
        let mut extra_nonzero = false;

        while index < end && self.bytes[index].is_ascii_digit() {
            let digit = self.bytes[index] - b'0';
            record_significant_digit(
                digit,
                digit_position,
                &mut first_nonzero,
                &mut significant,
                &mut extra_nonzero,
            );
            integer_digits += 1;
            digit_position += 1;
            index += 1;
            self.tick()?;
        }

        if index < end && self.bytes[index] == b'.' {
            index += 1;
            self.tick()?;
            while index < end && self.bytes[index].is_ascii_digit() {
                let digit = self.bytes[index] - b'0';
                record_significant_digit(
                    digit,
                    digit_position,
                    &mut first_nonzero,
                    &mut significant,
                    &mut extra_nonzero,
                );
                digit_position += 1;
                index += 1;
                self.tick()?;
            }
        }

        let mut exponent = 0i128;
        if index < end && matches!(self.bytes[index], b'e' | b'E') {
            index += 1;
            self.tick()?;
            let exponent_negative = self.bytes.get(index).is_some_and(|&byte| byte == b'-');
            if matches!(self.bytes.get(index).copied(), Some(b'+' | b'-')) {
                index += 1;
                self.tick()?;
            }
            let exponent_limit = (end - start) as i128 + 1_000;
            while index < end && self.bytes[index].is_ascii_digit() {
                let digit = i128::from(self.bytes[index] - b'0');
                exponent = exponent
                    .saturating_mul(10)
                    .saturating_add(digit)
                    .min(exponent_limit);
                index += 1;
                self.tick()?;
            }
            if exponent_negative {
                exponent = -exponent;
            }
        }

        let Some(first_nonzero) = first_nonzero else {
            return Ok(if negative { -0.0 } else { 0.0 });
        };
        let adjusted_exponent = exponent + integer_digits as i128 - first_nonzero as i128 - 1;
        if adjusted_exponent > 308 {
            return Err(self.json_error_at(
                format!(
                    "number {} overflows finite f64",
                    self.number_description(start, end)
                ),
                span,
            ));
        }
        if adjusted_exponent < -324 {
            return Ok(if negative { -0.0 } else { 0.0 });
        }

        let mut normalized = String::with_capacity(significant.len() + 16);
        if negative {
            normalized.push('-');
        }
        normalized.push(char::from(b'0' + significant[0]));
        if significant.len() > 1 || extra_nonzero {
            normalized.push('.');
            for &digit in &significant[1..] {
                normalized.push(char::from(b'0' + digit));
            }
            if extra_nonzero {
                normalized.push('1');
            }
        }
        normalized.push('e');
        normalized.push_str(&adjusted_exponent.to_string());

        let value = normalized.parse::<f64>().map_err(|_| {
            self.json_error_at(
                format!(
                    "number {} cannot be represented as a finite f64",
                    self.number_description(start, end)
                ),
                span,
            )
        })?;
        if !value.is_finite() {
            return Err(self.json_error_at(
                format!(
                    "number {} overflows finite f64",
                    self.number_description(start, end)
                ),
                span,
            ));
        }
        self.tick()?;
        Ok(value)
    }

    fn number_description(&self, start: usize, end: usize) -> String {
        let raw = &self.source[start..end];
        if raw.len() <= 64 {
            format!("{raw:?}")
        } else {
            let prefix = &raw[..32];
            let suffix = &raw[raw.len() - 16..];
            format!("{prefix:?}...{suffix:?} ({} bytes)", raw.len())
        }
    }

    fn json_error(&self, message: impl Into<String>) -> ParseFailure {
        self.json_error_at(message, self.span())
    }

    fn json_error_at(&self, message: impl Into<String>, span: Span) -> ParseFailure {
        ParseFailure {
            code: DiagnosticCode::Json,
            message: message.into(),
            pointer: Some(self.pointer()),
            entry: None,
            span: Some(span),
        }
    }

    fn cancel_error(&self, stage: &str) -> ParseFailure {
        ParseFailure {
            code: DiagnosticCode::Cancel,
            message: format!(
                "operation cancelled during {stage}; discard this draft and retry after cancellation is cleared"
            ),
            pointer: Some(self.pointer()),
            entry: Some(format!("stage={stage}")),
            span: Some(self.span()),
        }
    }

    fn pointer(&self) -> String {
        let mut pointer = String::new();
        for part in &self.path {
            match part {
                PathPart::Key(key) => append_pointer_segment(&mut pointer, key),
                PathPart::Index(index) => append_pointer_segment(&mut pointer, &index.to_string()),
            }
        }
        pointer
    }
}

fn record_significant_digit(
    digit: u8,
    position: usize,
    first_nonzero: &mut Option<usize>,
    significant: &mut Vec<u8>,
    extra_nonzero: &mut bool,
) {
    if first_nonzero.is_none() {
        if digit == 0 {
            return;
        }
        *first_nonzero = Some(position);
    }
    if significant.len() < MAX_F64_SIGNIFICANT_DIGITS {
        significant.push(digit);
    } else if digit != 0 {
        *extra_nonzero = true;
    }
}

fn append_pointer_segment(pointer: &mut String, segment: &str) {
    pointer.push('/');
    for character in segment.chars() {
        match character {
            '~' => pointer.push_str("~0"),
            '/' => pointer.push_str("~1"),
            _ => pointer.push(character),
        }
    }
}

pub(crate) fn json_to_value(value: &ParsedValue) -> Value {
    match &value.kind {
        ValueKind::Null => Value::Null,
        ValueKind::Bool(value) => Value::Bool(*value),
        ValueKind::Number(number) => Value::Number(number.to_json()),
        ValueKind::String(value) => Value::String(value.clone()),
        ValueKind::Array(values) => Value::Array(values.iter().map(json_to_value).collect()),
        ValueKind::Object(members) => {
            let mut map = Map::new();
            for member in members {
                map.insert(member.key.clone(), json_to_value(&member.value));
            }
            Value::Object(map)
        }
    }
}
