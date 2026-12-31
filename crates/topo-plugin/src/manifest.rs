use crate::PluginError;
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashSet;
use std::fmt;
use unicode_normalization::UnicodeNormalization;

pub const MANIFEST_VERSION: &str = "1.0";
pub const ABI_VERSION: &str = "1.0";
pub const OUTPUT_VERSION: &str = "1.0";
pub const MANIFEST_FILE: &str = "manifest.json";
pub const MODULE_FILE: &str = "parser.wasm";
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
pub const MAX_MATCH_GROUPS: usize = 16;
pub const MAX_MATCH_NAMES: usize = 16;
pub const MAX_MATCH_NAME_BYTES: usize = 255;

/// Three-part plugin version with numeric ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PluginVersion {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
}

impl PluginVersion {
    pub const fn new(major: u16, minor: u16, patch: u16) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    pub fn parse(text: &str) -> Result<Self, PluginError> {
        let mut parts = text.split('.');
        let major = parse_version_part(parts.next(), text)?;
        let minor = parse_version_part(parts.next(), text)?;
        let patch = parse_version_part(parts.next(), text)?;
        if parts.next().is_some() {
            return Err(PluginError::manifest(format!(
                "invalid plugin version {text:?}; expected exactly three components"
            )));
        }
        Ok(Self {
            major,
            minor,
            patch,
        })
    }
}

fn parse_version_part(part: Option<&str>, full: &str) -> Result<u16, PluginError> {
    let Some(part) = part else {
        return Err(PluginError::manifest(format!(
            "invalid plugin version {full:?}; expected three components"
        )));
    };
    if part.is_empty()
        || (part.len() > 1 && part.starts_with('0'))
        || !part.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(PluginError::manifest(format!(
            "invalid plugin version {full:?}; components must be decimal without leading zeroes"
        )));
    }
    part.parse::<u16>().map_err(|_| {
        PluginError::manifest(format!(
            "invalid plugin version {full:?}; each component must be at most 65535"
        ))
    })
}

impl fmt::Display for PluginVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl Serialize for PluginVersion {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for PluginVersion {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(de::Error::custom)
    }
}

/// Strict v1.0 `.etplugin` manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Manifest {
    pub manifest_version: String,
    pub id: String,
    pub name: String,
    pub version: PluginVersion,
    pub abi_version: String,
    pub output_version: String,
    pub module: String,
    pub match_any: Vec<Vec<String>>,
}

impl Manifest {
    pub fn parse(bytes: &[u8]) -> Result<Self, PluginError> {
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(PluginError::manifest(format!(
                "manifest is {} bytes; maximum is {MAX_MANIFEST_BYTES}",
                bytes.len()
            )));
        }
        let manifest: Self = serde_json::from_slice(bytes)
            .map_err(|error| PluginError::manifest(format!("invalid manifest.json: {error}")))?;
        manifest.validate()?;
        Ok(manifest.normalized())
    }

    pub fn from_file(path: &std::path::Path) -> Result<Self, PluginError> {
        let metadata = std::fs::metadata(path).map_err(|error| {
            PluginError::manifest(format!("cannot read manifest {}: {error}", path.display()))
        })?;
        if metadata.len() > MAX_MANIFEST_BYTES as u64 {
            return Err(PluginError::manifest(format!(
                "manifest is {} bytes; maximum is {MAX_MANIFEST_BYTES}",
                metadata.len()
            )));
        }
        let bytes = std::fs::read(path).map_err(|error| {
            PluginError::manifest(format!("cannot read manifest {}: {error}", path.display()))
        })?;
        Self::parse(&bytes)
    }

    pub fn validate(&self) -> Result<(), PluginError> {
        if self.manifest_version != MANIFEST_VERSION {
            return Err(PluginError::manifest(format!(
                "unsupported manifest_version {:?}; expected {MANIFEST_VERSION:?}",
                self.manifest_version
            )));
        }
        if !is_valid_plugin_id(&self.id) {
            return Err(PluginError::manifest(format!(
                "invalid plugin id {:?}; expected a lowercase reverse-domain ASCII identifier",
                self.id
            )));
        }
        validate_name(&self.name)?;
        if self.abi_version != ABI_VERSION {
            return Err(PluginError::manifest(format!(
                "unsupported abi_version {:?}; expected {ABI_VERSION:?}",
                self.abi_version
            )));
        }
        if self.output_version != OUTPUT_VERSION {
            return Err(PluginError::manifest(format!(
                "unsupported output_version {:?}; expected {OUTPUT_VERSION:?}",
                self.output_version
            )));
        }
        if self.module != MODULE_FILE {
            return Err(PluginError::manifest(format!(
                "invalid module {:?}; expected {MODULE_FILE:?}",
                self.module
            )));
        }
        if self.match_any.is_empty() || self.match_any.len() > MAX_MATCH_GROUPS {
            return Err(PluginError::manifest(format!(
                "match_any must contain 1 to {MAX_MATCH_GROUPS} groups"
            )));
        }
        for (group_index, group) in self.match_any.iter().enumerate() {
            if group.is_empty() || group.len() > MAX_MATCH_NAMES {
                return Err(PluginError::manifest(format!(
                    "match_any[{group_index}] must contain 1 to {MAX_MATCH_NAMES} names"
                )));
            }
            let mut seen = HashSet::new();
            for name in group {
                validate_match_name(name, group_index)?;
                let normalized: String = name.nfc().collect();
                validate_match_name(&normalized, group_index)?;
                if !seen.insert(normalized) {
                    return Err(PluginError::manifest(format!(
                        "match_any[{group_index}] contains duplicate normalized name {name:?}"
                    )));
                }
            }
        }
        Ok(())
    }

    /// Returns a copy whose match names and manifest text fields are NFC-normalized.
    #[must_use]
    pub fn normalized(&self) -> Self {
        let mut normalized = self.clone();
        normalized.name = self.name.nfc().collect();
        normalized.match_any = self
            .match_any
            .iter()
            .map(|group| group.iter().map(|name| name.nfc().collect()).collect())
            .collect();
        normalized
    }

    #[must_use]
    pub fn matches_names(&self, basenames: &HashSet<&str>) -> bool {
        self.match_any.iter().any(|group| {
            group
                .iter()
                .all(|expected| basenames.contains(expected.as_str()))
        })
    }
}

pub(crate) fn is_valid_plugin_id(text: &str) -> bool {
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

fn validate_name(name: &str) -> Result<(), PluginError> {
    if name.trim().is_empty() {
        return Err(PluginError::manifest(
            "manifest name must contain non-whitespace content",
        ));
    }
    if name.chars().count() > 256 {
        return Err(PluginError::manifest(
            "manifest name exceeds 256 characters",
        ));
    }
    if name.chars().any(char::is_control) {
        return Err(PluginError::manifest(
            "manifest name must not contain control characters",
        ));
    }
    Ok(())
}

fn validate_match_name(name: &str, group_index: usize) -> Result<(), PluginError> {
    if name.is_empty() || name == "." || name == ".." {
        return Err(PluginError::manifest(format!(
            "match_any[{group_index}] contains invalid basename {name:?}"
        )));
    }
    if name.len() > MAX_MATCH_NAME_BYTES {
        return Err(PluginError::manifest(format!(
            "match_any[{group_index}] basename {name:?} exceeds {MAX_MATCH_NAME_BYTES} bytes"
        )));
    }
    if name.contains(['/', '\\', '\0']) {
        return Err(PluginError::manifest(format!(
            "match_any[{group_index}] basename {name:?} must not contain path separators or NUL"
        )));
    }
    Ok(())
}

impl<'de> Deserialize<'de> for Manifest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ManifestVisitor;

        impl<'de> Visitor<'de> for ManifestVisitor {
            type Value = Manifest;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an .etplugin manifest object with exactly eight fields")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut manifest_version = None;
                let mut id = None;
                let mut name = None;
                let mut version = None;
                let mut abi_version = None;
                let mut output_version = None;
                let mut module = None;
                let mut match_any = None;
                let mut seen = HashSet::new();

                while let Some(key) = map.next_key::<String>()? {
                    if !seen.insert(key.clone()) {
                        return Err(de::Error::custom(format!(
                            "duplicate manifest field {key:?}"
                        )));
                    }
                    match key.as_str() {
                        "manifest_version" => manifest_version = Some(map.next_value()?),
                        "id" => id = Some(map.next_value()?),
                        "name" => name = Some(map.next_value()?),
                        "version" => version = Some(map.next_value()?),
                        "abi_version" => abi_version = Some(map.next_value()?),
                        "output_version" => output_version = Some(map.next_value()?),
                        "module" => module = Some(map.next_value()?),
                        "match_any" => match_any = Some(map.next_value()?),
                        other => {
                            return Err(de::Error::custom(format!(
                                "unknown manifest field {other:?}"
                            )));
                        }
                    }
                }

                let manifest = Manifest {
                    manifest_version: manifest_version
                        .ok_or_else(|| de::Error::missing_field("manifest_version"))?,
                    id: id.ok_or_else(|| de::Error::missing_field("id"))?,
                    name: name.ok_or_else(|| de::Error::missing_field("name"))?,
                    version: version.ok_or_else(|| de::Error::missing_field("version"))?,
                    abi_version: abi_version
                        .ok_or_else(|| de::Error::missing_field("abi_version"))?,
                    output_version: output_version
                        .ok_or_else(|| de::Error::missing_field("output_version"))?,
                    module: module.ok_or_else(|| de::Error::missing_field("module"))?,
                    match_any: match_any.ok_or_else(|| de::Error::missing_field("match_any"))?,
                };
                manifest.validate().map_err(de::Error::custom)?;
                Ok(manifest.normalized())
            }
        }

        deserializer.deserialize_map(ManifestVisitor)
    }
}
