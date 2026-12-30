use crate::{Direction, Layer, Snapshot};
use std::collections::HashMap;

pub type GroupIndex = u32;
pub type NodeIndex = u32;
pub type PortIndex = u32;
pub type LinkIndex = u32;

/// Direction of an adjacency entry relative to the node that owns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AdjacencyDirection {
    Both,
    Forward,
    Reverse,
}

/// One endpoint of the compact undirected/plus-direction adjacency table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AdjacencyEntry {
    pub neighbor: NodeIndex,
    pub link: LinkIndex,
    pub direction: AdjacencyDirection,
}

/// A link edge resolved to dense node and port indexes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkEdge {
    pub link: LinkIndex,
    pub source_port: PortIndex,
    pub target_port: PortIndex,
    pub source_node: NodeIndex,
    pub target_node: NodeIndex,
    pub layer: Layer,
    pub direction: Direction,
}

/// Layer-indexed node bitset.
#[derive(Clone, Debug, Default)]
pub struct LayerBitset {
    len: usize,
    words: [Vec<u64>; 3],
}

impl LayerBitset {
    #[must_use]
    pub fn new(len: usize) -> Self {
        let word_count = len.div_ceil(64);
        Self {
            len,
            words: std::array::from_fn(|_| vec![0; word_count]),
        }
    }

    fn insert(&mut self, layer: Layer, index: usize) {
        if index < self.len {
            self.words[layer.slot()][index / 64] |= 1u64 << (index % 64);
        }
    }

    #[must_use]
    pub fn contains(&self, layer: Layer, index: usize) -> bool {
        index < self.len && (self.words[layer.slot()][index / 64] & (1u64 << (index % 64))) != 0
    }

    #[must_use]
    pub fn count(&self, layer: Layer) -> usize {
        self.words[layer.slot()]
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn iter_indices(&self, layer: Layer) -> LayerBitsetIterator<'_> {
        let words = &self.words[layer.slot()];
        LayerBitsetIterator {
            words,
            word_index: 0,
            current: words.first().copied().unwrap_or(0),
            len: self.len,
        }
    }

    /// Returns the raw 64-bit word for a layer and word index.
    #[must_use]
    pub fn word(&self, layer: Layer, word_index: usize) -> Option<u64> {
        self.words[layer.slot()].get(word_index).copied()
    }
}

/// Iterator over set indexes in a [`LayerBitset`].
#[derive(Clone, Debug)]
pub struct LayerBitsetIterator<'a> {
    words: &'a [u64],
    word_index: usize,
    current: u64,
    len: usize,
}

impl Iterator for LayerBitsetIterator<'_> {
    type Item = NodeIndex;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.current != 0 {
                let bit = self.current.trailing_zeros();
                self.current &= self.current - 1;
                let index = self.word_index * 64 + bit as usize;
                if index < self.len {
                    return Some(index as NodeIndex);
                }
                return None;
            }
            self.word_index += 1;
            self.current = *self.words.get(self.word_index)?;
        }
    }
}

/// Dense indexes and adjacency tables derived from an immutable [`Snapshot`].
#[derive(Clone, Debug, Default)]
pub struct NetworkIndex {
    pub network_id: String,
    pub groups_by_id: HashMap<String, GroupIndex>,
    pub nodes_by_id: HashMap<String, NodeIndex>,
    pub ports_by_id: HashMap<String, PortIndex>,
    pub links_by_id: HashMap<String, LinkIndex>,
    /// Port indexes grouped by node, preserving source port order.
    pub ports_by_node: Vec<Vec<PortIndex>>,
    /// Link indexes grouped by port, preserving source link order.
    pub links_by_port: Vec<Vec<LinkIndex>>,
    /// Resolved link endpoints in source link order.
    pub link_edges: Vec<LinkEdge>,
    /// Link indexes partitioned by business layer.
    pub links_by_layer: [Vec<LinkIndex>; 3],
    /// Node membership bitsets per business layer.
    pub node_layers: LayerBitset,
    /// CSR offsets into [`NetworkIndex::adjacency`].
    pub adjacency_offsets: Vec<u32>,
    /// CSR adjacency entries sorted by link source order within each node.
    pub adjacency: Vec<AdjacencyEntry>,
    /// Direct support link indexes in source `supports` order.
    pub supports_by_link: Vec<Vec<LinkIndex>>,
    /// Reverse support references in source link order.
    pub supported_by: Vec<Vec<LinkIndex>>,
}

impl NetworkIndex {
    /// Builds the dense index from a normalized snapshot.
    ///
    /// Snapshots returned by [`crate::validate_bytes`] are normalized, so all
    /// references resolve. Manually assembled malformed snapshots are expected
    /// to be validated before indexing.
    #[must_use]
    pub fn from_snapshot(snapshot: &Snapshot) -> Self {
        Self::build_internal(snapshot, None).unwrap_or_default()
    }

    pub(crate) fn from_snapshot_cancellable(
        snapshot: &Snapshot,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Option<Self> {
        Self::build_internal(snapshot, Some(cancel)).ok()
    }

    fn build_internal(
        snapshot: &Snapshot,
        cancel: Option<&(dyn Fn() -> bool + Sync)>,
    ) -> Result<Self, ()> {
        check_cancel(cancel)?;
        let mut index = Self {
            network_id: snapshot.network_id.clone(),
            groups_by_id: HashMap::with_capacity(snapshot.groups.len()),
            nodes_by_id: HashMap::with_capacity(snapshot.nodes.len()),
            ports_by_id: HashMap::with_capacity(snapshot.ports.len()),
            links_by_id: HashMap::with_capacity(snapshot.links.len()),
            ports_by_node: vec![Vec::new(); snapshot.nodes.len()],
            links_by_port: vec![Vec::new(); snapshot.ports.len()],
            link_edges: Vec::with_capacity(snapshot.links.len()),
            links_by_layer: std::array::from_fn(|_| Vec::new()),
            node_layers: LayerBitset::new(snapshot.nodes.len()),
            adjacency_offsets: Vec::new(),
            adjacency: Vec::new(),
            supports_by_link: Vec::with_capacity(snapshot.links.len()),
            supported_by: vec![Vec::new(); snapshot.links.len()],
        };

        for (position, group) in snapshot.groups.iter().enumerate() {
            if position % 4_096 == 0 {
                check_cancel(cancel)?;
            }
            index
                .groups_by_id
                .insert(group.id.clone(), position as GroupIndex);
        }
        for (position, node) in snapshot.nodes.iter().enumerate() {
            if position % 4_096 == 0 {
                check_cancel(cancel)?;
            }
            index
                .nodes_by_id
                .insert(node.id.clone(), position as NodeIndex);
            for layer in node.layers.iter() {
                index.node_layers.insert(layer, position);
            }
        }
        index.build_ports_and_links(snapshot, cancel)?;
        index.build_adjacency(snapshot.nodes.len(), cancel)?;
        check_cancel(cancel)?;
        Ok(index)
    }

    #[must_use]
    pub fn group_index(&self, id: &str) -> Option<GroupIndex> {
        self.groups_by_id.get(id).copied()
    }

    #[must_use]
    pub fn node_index(&self, id: &str) -> Option<NodeIndex> {
        self.nodes_by_id.get(id).copied()
    }

    #[must_use]
    pub fn port_index(&self, id: &str) -> Option<PortIndex> {
        self.ports_by_id.get(id).copied()
    }

    #[must_use]
    pub fn link_index(&self, id: &str) -> Option<LinkIndex> {
        self.links_by_id.get(id).copied()
    }

    #[must_use]
    pub fn ports_for_node(&self, node: NodeIndex) -> &[PortIndex] {
        self.ports_by_node
            .get(node as usize)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    #[must_use]
    pub fn links_for_port(&self, port: PortIndex) -> &[LinkIndex] {
        self.links_by_port
            .get(port as usize)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    #[must_use]
    pub fn links_for_layer(&self, layer: Layer) -> &[LinkIndex] {
        &self.links_by_layer[layer.slot()]
    }

    #[must_use]
    pub fn supports_of(&self, link: LinkIndex) -> &[LinkIndex] {
        self.supports_by_link
            .get(link as usize)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    #[must_use]
    pub fn supported_by(&self, link: LinkIndex) -> &[LinkIndex] {
        self.supported_by
            .get(link as usize)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    #[must_use]
    pub fn adjacency_for_node(&self, node: NodeIndex) -> &[AdjacencyEntry] {
        let node = node as usize;
        let Some(&start) = self.adjacency_offsets.get(node) else {
            return &[];
        };
        let Some(&end) = self.adjacency_offsets.get(node + 1) else {
            return &[];
        };
        &self.adjacency[start as usize..end as usize]
    }

    fn build_ports_and_links(
        &mut self,
        snapshot: &Snapshot,
        cancel: Option<&(dyn Fn() -> bool + Sync)>,
    ) -> Result<(), ()> {
        let mut port_nodes = Vec::with_capacity(snapshot.ports.len());
        for (position, port) in snapshot.ports.iter().enumerate() {
            if position % 4_096 == 0 {
                check_cancel(cancel)?;
            }
            self.ports_by_id
                .insert(port.id.clone(), position as PortIndex);
            let node = self.node_index(&port.node_id);
            if let Some(node) = node {
                self.ports_by_node[node as usize].push(position as PortIndex);
            }
            port_nodes.push(node);
        }

        for (position, link) in snapshot.links.iter().enumerate() {
            if position % 4_096 == 0 {
                check_cancel(cancel)?;
            }
            let link_index = position as LinkIndex;
            self.links_by_id.insert(link.id.clone(), link_index);
            self.links_by_layer[link.layer.slot()].push(link_index);
            self.supports_by_link.push(Vec::new());

            let source_port = self.port_index(&link.source_port);
            let target_port = self.port_index(&link.target_port);
            if let Some(port) = source_port {
                self.links_by_port[port as usize].push(link_index);
            }
            if let Some(port) = target_port {
                self.links_by_port[port as usize].push(link_index);
            }

            let (Some(source_port), Some(target_port)) = (source_port, target_port) else {
                continue;
            };
            let (Some(source_node), Some(target_node)) = (
                port_nodes[source_port as usize],
                port_nodes[target_port as usize],
            ) else {
                continue;
            };
            self.link_edges.push(LinkEdge {
                link: link_index,
                source_port,
                target_port,
                source_node,
                target_node,
                layer: link.layer,
                direction: link.direction,
            });
        }

        for (position, link) in snapshot.links.iter().enumerate() {
            if position % 4_096 == 0 {
                check_cancel(cancel)?;
            }
            let link_index = position as LinkIndex;
            for support in &link.supports {
                if let Some(&supported) = self.links_by_id.get(support) {
                    self.supports_by_link[position].push(supported);
                    self.supported_by[supported as usize].push(link_index);
                }
            }
        }
        Ok(())
    }

    fn build_adjacency(
        &mut self,
        node_count: usize,
        cancel: Option<&(dyn Fn() -> bool + Sync)>,
    ) -> Result<(), ()> {
        let mut offsets = vec![0u32; node_count + 1];
        for edge in &self.link_edges {
            offsets[edge.source_node as usize + 1] += 1;
            offsets[edge.target_node as usize + 1] += 1;
        }
        for node in 0..node_count {
            offsets[node + 1] += offsets[node];
        }

        let total = offsets[node_count] as usize;
        let mut entries = vec![
            AdjacencyEntry {
                neighbor: 0,
                link: 0,
                direction: AdjacencyDirection::Both,
            };
            total
        ];
        let mut cursors = offsets[..node_count].to_vec();
        for (position, edge) in self.link_edges.iter().enumerate() {
            if position % 4_096 == 0 {
                check_cancel(cancel)?;
            }
            let (source_direction, target_direction) = match edge.direction {
                Direction::Both => (AdjacencyDirection::Both, AdjacencyDirection::Both),
                Direction::Forward => (AdjacencyDirection::Forward, AdjacencyDirection::Reverse),
            };
            let source_cursor = &mut cursors[edge.source_node as usize];
            entries[*source_cursor as usize] = AdjacencyEntry {
                neighbor: edge.target_node,
                link: edge.link,
                direction: source_direction,
            };
            *source_cursor += 1;

            let target_cursor = &mut cursors[edge.target_node as usize];
            entries[*target_cursor as usize] = AdjacencyEntry {
                neighbor: edge.source_node,
                link: edge.link,
                direction: target_direction,
            };
            *target_cursor += 1;
        }

        self.adjacency_offsets = offsets;
        self.adjacency = entries;
        Ok(())
    }
}

fn check_cancel(cancel: Option<&(dyn Fn() -> bool + Sync)>) -> Result<(), ()> {
    if cancel.is_some_and(|cancel| cancel()) {
        Err(())
    } else {
        Ok(())
    }
}
