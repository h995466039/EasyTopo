use serde::{Deserialize, Serialize};
use std::fmt;

/// Stable top-level failure codes returned by plugin validation and execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ErrorCode {
    #[serde(rename = "E_MANIFEST")]
    Manifest,
    #[serde(rename = "E_INPUT")]
    Input,
    #[serde(rename = "E_ABI")]
    Abi,
    #[serde(rename = "E_TRAP")]
    Trap,
    #[serde(rename = "E_TIMEOUT")]
    Timeout,
    #[serde(rename = "E_PROCESS")]
    Process,
    #[serde(rename = "E_LIMIT")]
    Limit,
    #[serde(rename = "E_CANCEL")]
    Cancel,
    #[serde(rename = "E_PLUGIN_DIAGNOSTIC")]
    PluginDiagnostic,
}

impl ErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manifest => "E_MANIFEST",
            Self::Input => "E_INPUT",
            Self::Abi => "E_ABI",
            Self::Trap => "E_TRAP",
            Self::Timeout => "E_TIMEOUT",
            Self::Process => "E_PROCESS",
            Self::Limit => "E_LIMIT",
            Self::Cancel => "E_CANCEL",
            Self::PluginDiagnostic => "E_PLUGIN_DIAGNOSTIC",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Diagnostic emitted by a parsing plugin through `et_v1.diagnostic`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginDiagnostic {
    pub severity: DiagnosticSeverity,
    pub code: String,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticSeverity {
    Info,
    Warning,
    Error,
}

impl DiagnosticSeverity {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// Structured failure with one of the stable plugin error codes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<PluginDiagnostic>,
}

impl PluginError {
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            diagnostics: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_diagnostics(mut self, diagnostics: Vec<PluginDiagnostic>) -> Self {
        self.diagnostics = diagnostics;
        self
    }

    #[must_use]
    pub fn manifest(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Manifest, message)
    }

    #[must_use]
    pub fn input(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Input, message)
    }

    #[must_use]
    pub fn abi(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Abi, message)
    }

    #[must_use]
    pub fn limit(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Limit, message)
    }

    #[must_use]
    pub fn process(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Process, message)
    }
}

impl fmt::Display for PluginError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for PluginError {}
