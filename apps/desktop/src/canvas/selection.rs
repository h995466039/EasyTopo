use std::sync::Arc;

use iced::keyboard;
use topo_render::LogicalPoint;

#[derive(Clone, Debug, PartialEq)]
pub enum Selection {
    None,
    Node {
        id: String,
    },
    Nodes {
        ids: Arc<[String]>,
    },
    Aggregate {
        key: String,
        member_ids: Vec<String>,
        center_world: topo_core::Point,
    },
    Link {
        id: String,
    },
    Port {
        id: String,
        node_id: String,
        world_position: topo_core::Point,
    },
    Group {
        id: String,
        name: String,
        member_ids: Vec<String>,
    },
}

impl Selection {
    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    pub fn node_member_ids(&self) -> Option<&[String]> {
        match self {
            Self::Nodes { ids } => Some(ids),
            Self::Aggregate { member_ids, .. } | Self::Group { member_ids, .. } => Some(member_ids),
            Self::None | Self::Node { .. } | Self::Link { .. } | Self::Port { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarqueeMode {
    Replace,
    Add,
    Toggle,
}

impl MarqueeMode {
    pub fn from_modifiers(modifiers: keyboard::Modifiers) -> Self {
        if modifiers.command() || modifiers.control() {
            Self::Toggle
        } else if modifiers.shift() {
            Self::Add
        } else {
            Self::Replace
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectionMarquee {
    pub start: LogicalPoint,
    pub current: LogicalPoint,
    pub active: bool,
    pub mode: MarqueeMode,
}

impl SelectionMarquee {
    pub fn update(&mut self, pointer: LogicalPoint) {
        self.current = pointer;
        if !self.active
            && ((pointer.x - self.start.x).powi(2) + (pointer.y - self.start.y).powi(2))
                > 4.0_f64.powi(2)
        {
            self.active = true;
        }
    }

    pub fn bounds(&self) -> [f64; 4] {
        [
            self.start.x.min(self.current.x),
            self.start.y.min(self.current.y),
            self.start.x.max(self.current.x),
            self.start.y.max(self.current.y),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::{MarqueeMode, SelectionMarquee};
    use iced::keyboard;
    use topo_render::LogicalPoint;

    #[test]
    fn marquee_threshold_and_reverse_bounds_are_stable() {
        let mut marquee = SelectionMarquee {
            start: LogicalPoint::new(40.0, 80.0),
            current: LogicalPoint::new(40.0, 80.0),
            active: false,
            mode: MarqueeMode::Replace,
        };

        marquee.update(LogicalPoint::new(44.0, 80.0));
        assert!(!marquee.active);
        marquee.update(LogicalPoint::new(44.01, 80.0));
        assert!(marquee.active);

        marquee.current = LogicalPoint::new(10.0, 20.0);
        assert_eq!(marquee.bounds(), [10.0, 20.0, 40.0, 80.0]);
        marquee.current = LogicalPoint::new(90.0, 130.0);
        assert_eq!(marquee.bounds(), [40.0, 80.0, 90.0, 130.0]);
    }

    #[test]
    fn marquee_modifiers_support_shift_command_and_control() {
        assert_eq!(
            MarqueeMode::from_modifiers(keyboard::Modifiers::empty()),
            MarqueeMode::Replace
        );
        assert_eq!(
            MarqueeMode::from_modifiers(keyboard::Modifiers::SHIFT),
            MarqueeMode::Add
        );
        assert_eq!(
            MarqueeMode::from_modifiers(keyboard::Modifiers::COMMAND),
            MarqueeMode::Toggle
        );
        assert_eq!(
            MarqueeMode::from_modifiers(keyboard::Modifiers::CTRL),
            MarqueeMode::Toggle
        );
        assert_eq!(
            MarqueeMode::from_modifiers(keyboard::Modifiers::SHIFT | keyboard::Modifiers::CTRL),
            MarqueeMode::Toggle
        );
    }
}
