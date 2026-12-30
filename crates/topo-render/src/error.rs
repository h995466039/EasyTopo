use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum RenderError {
    Cancelled,
    InvalidPositionCount {
        expected: usize,
        actual: usize,
    },
    NonFinitePosition {
        node_index: usize,
    },
    NonFiniteCamera,
    InvalidZoom(f64),
    InvalidViewport,
    InvalidPadding(f64),
    InvalidTileRegion,
    InvalidDpi(f64),
    InvalidCoordinate,
    AllocationFailed {
        width: u32,
        height: u32,
    },
    NodeIndexOutOfRange {
        node_index: usize,
        node_count: usize,
    },
    DuplicateNodeIndex(u32),
    CacheKeyMismatch,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("rendering cancelled"),
            Self::InvalidPositionCount { expected, actual } => {
                write!(f, "expected {expected} node positions, got {actual}")
            }
            Self::NonFinitePosition { node_index } => {
                write!(f, "node {node_index} has a non-finite position")
            }
            Self::NonFiniteCamera => f.write_str("camera contains a non-finite value"),
            Self::InvalidZoom(zoom) => write!(f, "invalid zoom {zoom}"),
            Self::InvalidViewport => f.write_str("viewport dimensions must be positive and finite"),
            Self::InvalidPadding(padding) => {
                write!(f, "logical padding must be at least 32, got {padding}")
            }
            Self::InvalidTileRegion => f.write_str("tile region is empty or too large"),
            Self::InvalidDpi(dpi) => write!(f, "DPI scale must be positive and finite, got {dpi}"),
            Self::InvalidCoordinate => f.write_str("coordinate is outside the supported range"),
            Self::AllocationFailed { width, height } => {
                write!(f, "could not allocate {width} x {height} pixel surface")
            }
            Self::NodeIndexOutOfRange {
                node_index,
                node_count,
            } => write!(
                f,
                "node index {node_index} is outside the scene node count {node_count}"
            ),
            Self::DuplicateNodeIndex(index) => {
                write!(
                    f,
                    "position update contains node index {index} more than once"
                )
            }
            Self::CacheKeyMismatch => f.write_str("tile cache key and tile coordinate differ"),
        }
    }
}

impl std::error::Error for RenderError {}
