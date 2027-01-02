use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Number of detailed diagnostic records retained while total counts remain exact.
pub const DETAIL_RECORD_LIMIT: usize = 1_000;

/// Diagnostic severity defined by the information package contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

impl Severity {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// Stable diagnostic codes from the v1.0 contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DiagnosticCode {
    #[serde(rename = "E_JSON")]
    Json,
    #[serde(rename = "E_VERSION")]
    Version,
    #[serde(rename = "E_SCHEMA")]
    Schema,
    #[serde(rename = "E_DUP")]
    Duplicate,
    #[serde(rename = "E_REF")]
    Reference,
    #[serde(rename = "E_GROUP")]
    Group,
    #[serde(rename = "E_LAYER")]
    Layer,
    #[serde(rename = "E_ENDPOINT")]
    Endpoint,
    #[serde(rename = "E_LIMIT")]
    Limit,
    #[serde(rename = "E_IO")]
    Io,
    #[serde(rename = "E_CANCEL")]
    Cancel,
    #[serde(rename = "W_LOOP")]
    Loop,
    #[serde(rename = "W_ISOLATED")]
    Isolated,
    #[serde(rename = "W_COINCIDENT")]
    Coincident,
    #[serde(rename = "P_OUTPUT_VERSION")]
    OutputVersion,
    #[serde(rename = "W_DRAFT_DEFAULT_LAYER")]
    DraftDefaultLayer,
}

impl DiagnosticCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Json => "E_JSON",
            Self::Version => "E_VERSION",
            Self::Schema => "E_SCHEMA",
            Self::Duplicate => "E_DUP",
            Self::Reference => "E_REF",
            Self::Group => "E_GROUP",
            Self::Layer => "E_LAYER",
            Self::Endpoint => "E_ENDPOINT",
            Self::Limit => "E_LIMIT",
            Self::Io => "E_IO",
            Self::Cancel => "E_CANCEL",
            Self::Loop => "W_LOOP",
            Self::Isolated => "W_ISOLATED",
            Self::Coincident => "W_COINCIDENT",
            Self::OutputVersion => "P_OUTPUT_VERSION",
            Self::DraftDefaultLayer => "W_DRAFT_DEFAULT_LAYER",
        }
    }
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// One structured validation or decoding diagnostic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: DiagnosticCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pointer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<String>,
}

impl Diagnostic {
    /// Creates a diagnostic without optional source coordinates.
    #[must_use]
    pub fn new(severity: Severity, code: DiagnosticCode, message: impl Into<String>) -> Self {
        Self {
            severity,
            code,
            message: message.into(),
            pointer: None,
            entry: None,
            line: None,
            column: None,
            entity_id: None,
        }
    }

    /// Creates an error diagnostic.
    #[must_use]
    pub fn error(code: DiagnosticCode, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, code, message)
    }

    /// Creates a warning diagnostic.
    #[must_use]
    pub fn warning(code: DiagnosticCode, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, code, message)
    }

    #[must_use]
    pub fn with_pointer(mut self, pointer: impl Into<String>) -> Self {
        self.pointer = Some(pointer.into());
        self
    }

    #[must_use]
    pub fn with_entry(mut self, entry: impl Into<String>) -> Self {
        self.entry = Some(entry.into());
        self
    }

    #[must_use]
    pub fn with_location(mut self, line: u32, column: u32) -> Self {
        self.line = Some(line);
        self.column = Some(column);
        self
    }

    #[must_use]
    pub fn with_entity_id(mut self, entity_id: impl Into<String>) -> Self {
        self.entity_id = Some(entity_id.into());
        self
    }
}

/// Diagnostics retain at most 1,000 detailed records, exact totals by code,
/// omitted counts, and an error summary independent of detail truncation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostics {
    /// First 1,000 detailed records in source order.
    pub records: Vec<Diagnostic>,
    /// Exact count of all diagnostics, including omitted records.
    pub total_count: usize,
    /// Number of records omitted by the 1,000-record detail cap.
    pub omitted_count: usize,
    pub error_count: usize,
    pub warning_count: usize,
    pub info_count: usize,
    /// Exact counts keyed by stable diagnostic code.
    pub counts_by_code: BTreeMap<String, usize>,
    /// Compact summary that survives detail truncation.
    pub error_summary: Option<String>,
}

impl Diagnostics {
    /// Creates a diagnostics collection with a single record.
    #[must_use]
    pub fn single(record: Diagnostic) -> Self {
        let mut diagnostics = Self::default();
        diagnostics.push(record);
        diagnostics.finalize();
        diagnostics
    }

    /// Appends a detailed record while retaining exact aggregate counts.
    pub fn push(&mut self, record: Diagnostic) {
        self.account(&record);
        if self.records.len() < DETAIL_RECORD_LIMIT {
            self.records.push(record);
            self.omitted_count = self.total_count.saturating_sub(self.records.len());
        }
    }

    pub(crate) fn account(&mut self, record: &Diagnostic) {
        self.total_count += 1;
        self.omitted_count = self.total_count.saturating_sub(self.records.len());
        match record.severity {
            Severity::Info => self.info_count += 1,
            Severity::Warning => self.warning_count += 1,
            Severity::Error => self.error_count += 1,
        }
        *self
            .counts_by_code
            .entry(record.code.as_str().to_owned())
            .or_insert(0) += 1;
    }

    /// Recomputes omitted counts and the independent error summary.
    pub fn finalize(&mut self) {
        self.omitted_count = self.total_count.saturating_sub(self.records.len());
        self.error_summary = if self.error_count == 0 {
            None
        } else if let Some(first) = self
            .records
            .iter()
            .find(|record| record.severity == Severity::Error)
        {
            let location = first
                .pointer
                .as_deref()
                .or(first.entry.as_deref())
                .unwrap_or("<input>");
            Some(format!(
                "{} error(s); first {} at {}: {}",
                self.error_count, first.code, location, first.message
            ))
        } else {
            Some(format!(
                "{} error(s); detailed error record omitted by the diagnostic cap",
                self.error_count
            ))
        };
    }

    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.error_count > 0
    }

    #[must_use]
    pub fn has_warnings(&self) -> bool {
        self.warning_count > 0
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.total_count == 0
    }

    pub(crate) fn finish_with_records(
        mut self,
        records: Vec<Diagnostic>,
        first_error: Option<Diagnostic>,
    ) -> Self {
        self.records = records;
        self.omitted_count = self.total_count.saturating_sub(self.records.len());
        self.error_summary = if self.error_count == 0 {
            None
        } else {
            let first = first_error.or_else(|| {
                self.records
                    .iter()
                    .find(|record| record.severity == Severity::Error)
                    .cloned()
            });
            first.map(|record| {
                let location = record
                    .pointer
                    .as_deref()
                    .or(record.entry.as_deref())
                    .unwrap_or("<input>");
                format!(
                    "{} error(s); first {} at {}: {}",
                    self.error_count, record.code, location, record.message
                )
            })
        };
        self
    }
}

impl fmt::Display for Diagnostics {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(summary) = &self.error_summary {
            formatter.write_str(summary)
        } else if let Some(first) = self.records.first() {
            write!(
                formatter,
                "{} diagnostic(s); first {}: {}",
                self.total_count, first.code, first.message
            )
        } else {
            write!(formatter, "{} diagnostic(s)", self.total_count)
        }
    }
}

impl std::error::Error for Diagnostics {}
