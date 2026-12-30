use std::collections::{BTreeSet, HashMap};

use serde::Serialize;
use topo_core::{Point, Tier};

pub const NODE_WORLD_RADIUS: f64 = 16.0;
pub const NODE_WORLD_BOUNDS_RADIUS: f64 = 20.0;
pub const WORLD_GRID_CELL_SIZE: f64 = 128.0;
pub const NODE_GRID_MARGIN: f64 = 24.0;
pub const LINK_GRID_NEIGHBOR_CELLS: i64 = 1;
pub const TILE_SIZE_PX: u32 = 256;
pub const TILE_PADDING_PX: u32 = 2;
const MAX_BOUNDED_QUERY_BUCKETS: usize = 2_048;
const MAX_BOUNDED_QUERY_ENTRIES: usize = 4_096;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LogicalPoint {
    pub x: f64,
    pub y: f64,
}

impl LogicalPoint {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LogicalSize {
    pub width: f64,
    pub height: f64,
}

impl LogicalSize {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }

    pub fn is_valid(self) -> bool {
        self.width.is_finite() && self.height.is_finite() && self.width > 0.0 && self.height > 0.0
    }

    pub fn area(self) -> f64 {
        self.width * self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LogicalRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl LogicalRect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn min_x(self) -> f64 {
        self.x
    }

    pub fn min_y(self) -> f64 {
        self.y
    }

    pub fn max_x(self) -> f64 {
        self.x + self.width
    }

    pub fn max_y(self) -> f64 {
        self.y + self.height
    }

    pub fn center(self) -> LogicalPoint {
        LogicalPoint::new(self.x + self.width * 0.5, self.y + self.height * 0.5)
    }

    pub fn intersects(self, other: Self) -> bool {
        self.min_x() < other.max_x()
            && self.max_x() > other.min_x()
            && self.min_y() < other.max_y()
            && self.max_y() > other.min_y()
    }

    pub fn expand(self, delta: f64) -> Self {
        Self::new(
            self.x - delta,
            self.y - delta,
            self.width + delta * 2.0,
            self.height + delta * 2.0,
        )
    }

    pub fn contain_point(self, point: LogicalPoint) -> bool {
        point.x >= self.min_x()
            && point.x <= self.max_x()
            && point.y >= self.min_y()
            && point.y <= self.max_y()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct WorldRect {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl Default for WorldRect {
    fn default() -> Self {
        Self::empty()
    }
}

impl WorldRect {
    pub const fn new(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Self {
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    pub const fn empty() -> Self {
        Self::new(
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        )
    }

    pub fn point(point: Point) -> Self {
        Self::new(point.x, point.y, point.x, point.y)
    }

    pub fn from_points(points: &[Point]) -> Self {
        let mut bounds = Self::empty();
        for point in points {
            bounds = bounds.union(Self::point(*point));
        }
        bounds
    }

    pub fn is_empty(self) -> bool {
        self.min_x > self.max_x || self.min_y > self.max_y
    }

    pub fn width(self) -> f64 {
        if self.is_empty() {
            0.0
        } else {
            self.max_x - self.min_x
        }
    }

    pub fn height(self) -> f64 {
        if self.is_empty() {
            0.0
        } else {
            self.max_y - self.min_y
        }
    }

    pub fn center(self) -> Point {
        if self.is_empty() {
            Point::new(0.0, 0.0)
        } else {
            Point::new(
                self.min_x + (self.max_x - self.min_x) * 0.5,
                self.min_y + (self.max_y - self.min_y) * 0.5,
            )
        }
    }

    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self::new(
            self.min_x.min(other.min_x),
            self.min_y.min(other.min_y),
            self.max_x.max(other.max_x),
            self.max_y.max(other.max_y),
        )
    }

    pub fn expand(self, delta: f64) -> Self {
        if self.is_empty() {
            return self;
        }
        Self::new(
            self.min_x - delta,
            self.min_y - delta,
            self.max_x + delta,
            self.max_y + delta,
        )
    }

    pub fn intersects(self, other: Self) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.min_x <= other.max_x
            && self.max_x >= other.min_x
            && self.min_y <= other.max_y
            && self.max_y >= other.min_y
    }

    pub fn contains_point(self, point: Point) -> bool {
        !self.is_empty()
            && point.x >= self.min_x
            && point.x <= self.max_x
            && point.y >= self.min_y
            && point.y <= self.max_y
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct GridCell {
    pub x: i64,
    pub y: i64,
}

impl GridCell {
    pub fn new(x: i64, y: i64) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GridIndex {
    cell_size: f64,
    cells: HashMap<GridCell, Vec<u32>>,
    overflow: Vec<u32>,
}

impl GridIndex {
    pub fn new(cell_size: f64) -> Self {
        Self {
            cell_size,
            cells: HashMap::new(),
            overflow: Vec::new(),
        }
    }

    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }

    pub fn entry_count(&self) -> usize {
        self.cells.values().map(Vec::len).sum::<usize>() + self.overflow.len()
    }

    pub fn cell_for(&self, point: Point) -> GridCell {
        GridCell::new(
            (point.x / self.cell_size).floor() as i64,
            (point.y / self.cell_size).floor() as i64,
        )
    }

    pub fn cells_for_rect(&self, rect: WorldRect) -> Vec<GridCell> {
        if rect.is_empty() {
            return Vec::new();
        }
        let min_x = (rect.min_x / self.cell_size).floor() as i64;
        let max_x = (rect.max_x / self.cell_size).floor() as i64;
        let min_y = (rect.min_y / self.cell_size).floor() as i64;
        let max_y = (rect.max_y / self.cell_size).floor() as i64;
        let count_x = max_x.saturating_sub(min_x).saturating_add(1);
        let count_y = max_y.saturating_sub(min_y).saturating_add(1);
        if count_x <= 0 || count_y <= 0 {
            return Vec::new();
        }
        let mut result = Vec::with_capacity((count_x * count_y) as usize);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                result.push(GridCell::new(x, y));
            }
        }
        result
    }

    pub fn insert_cells(&mut self, index: u32, cells: &[GridCell]) {
        for &cell in cells {
            let bucket = self.cells.entry(cell).or_default();
            if !bucket.contains(&index) {
                bucket.push(index);
            }
        }
    }

    pub fn remove_cells(&mut self, index: u32, cells: &[GridCell]) {
        for cell in cells {
            let remove_bucket = if let Some(bucket) = self.cells.get_mut(cell) {
                bucket.retain(|entry| *entry != index);
                bucket.is_empty()
            } else {
                false
            };
            if remove_bucket {
                self.cells.remove(cell);
            }
        }
    }

    pub fn insert_rect(&mut self, index: u32, rect: WorldRect) {
        let cells = self.cells_for_rect(rect);
        self.insert_cells(index, &cells);
    }

    pub fn insert_polyline(&mut self, index: u32, points: &[Point], neighbor_radius: i64) {
        if self.polyline_overflows(points) {
            if !self.overflow.contains(&index) {
                self.overflow.push(index);
            }
        } else {
            let cells = self.polyline_cells(points, neighbor_radius);
            self.insert_cells(index, &cells);
        }
    }

    pub fn remove_polyline(&mut self, index: u32, points: &[Point], neighbor_radius: i64) {
        if self.polyline_overflows(points) {
            self.overflow.retain(|entry| *entry != index);
        } else {
            let cells = self.polyline_cells(points, neighbor_radius);
            self.remove_cells(index, &cells);
        }
    }

    fn polyline_overflows(&self, points: &[Point]) -> bool {
        const MAX_POLYLINE_CELLS: i64 = 2_048;
        if points.len() < 2 {
            return false;
        }
        let mut total = 0i64;
        for pair in points.windows(2) {
            let start = self.cell_for(pair[0]);
            let end = self.cell_for(pair[1]);
            let segment = start
                .x
                .abs_diff(end.x)
                .saturating_add(start.y.abs_diff(end.y))
                .saturating_add(1);
            let segment = i64::try_from(segment).unwrap_or(i64::MAX);
            total = total.saturating_add(segment);
            if total > MAX_POLYLINE_CELLS {
                return true;
            }
        }
        false
    }

    pub fn polyline_entry_count(&self, points: &[Point], neighbor_radius: i64) -> usize {
        if self.polyline_overflows(points) {
            1
        } else {
            self.polyline_cells(points, neighbor_radius).len()
        }
    }

    pub fn polyline_cells(&self, points: &[Point], neighbor_radius: i64) -> Vec<GridCell> {
        let mut cells = Vec::new();
        if points.is_empty() {
            return cells;
        }
        if points.len() == 1 {
            cells.push(self.cell_for(points[0]));
        } else {
            for pair in points.windows(2) {
                self.traverse_segment(pair[0], pair[1], &mut cells);
            }
        }
        if neighbor_radius > 0 {
            let expanded = self.expand_cells(&cells, neighbor_radius);
            cells = expanded;
        }
        cells.sort_unstable();
        cells.dedup();
        cells
    }

    fn traverse_segment(&self, start: Point, end: Point, output: &mut Vec<GridCell>) {
        let mut cell = self.cell_for(start);
        let end_cell = self.cell_for(end);
        output.push(cell);
        if cell == end_cell {
            return;
        }

        let dx = end.x - start.x;
        let dy = end.y - start.y;
        let step_x = dx.signum() as i64;
        let step_y = dy.signum() as i64;
        let delta_x = if dx == 0.0 {
            f64::INFINITY
        } else {
            self.cell_size / dx.abs()
        };
        let delta_y = if dy == 0.0 {
            f64::INFINITY
        } else {
            self.cell_size / dy.abs()
        };
        let next_x = if dx > 0.0 {
            (cell.x + 1) as f64 * self.cell_size
        } else {
            cell.x as f64 * self.cell_size
        };
        let next_y = if dy > 0.0 {
            (cell.y + 1) as f64 * self.cell_size
        } else {
            cell.y as f64 * self.cell_size
        };
        let mut max_x = if dx == 0.0 {
            f64::INFINITY
        } else {
            (next_x - start.x) / dx
        };
        let mut max_y = if dy == 0.0 {
            f64::INFINITY
        } else {
            (next_y - start.y) / dy
        };

        let guard = (end_cell.x - cell.x).unsigned_abs() + (end_cell.y - cell.y).unsigned_abs() + 4;
        for _ in 0..guard {
            if cell == end_cell {
                break;
            }
            if max_x < max_y {
                cell.x += step_x;
                max_x += delta_x;
            } else if max_y < max_x {
                cell.y += step_y;
                max_y += delta_y;
            } else {
                cell.x += step_x;
                cell.y += step_y;
                max_x += delta_x;
                max_y += delta_y;
            }
            output.push(cell);
        }
    }

    fn expand_cells(&self, cells: &[GridCell], radius: i64) -> Vec<GridCell> {
        let mut expanded = Vec::with_capacity(
            cells
                .len()
                .saturating_mul(((radius * 2 + 1) * (radius * 2 + 1)) as usize),
        );
        for cell in cells {
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    expanded.push(GridCell::new(cell.x + dx, cell.y + dy));
                }
            }
        }
        expanded
    }

    pub fn query_rect(&self, rect: WorldRect) -> Vec<u32> {
        let mut result = Vec::new();
        if rect.is_empty() {
            return result;
        }
        let min_x = (rect.min_x / self.cell_size).floor() as i64;
        let max_x = (rect.max_x / self.cell_size).floor() as i64;
        let min_y = (rect.min_y / self.cell_size).floor() as i64;
        let max_y = (rect.max_y / self.cell_size).floor() as i64;
        let count_x = max_x.saturating_sub(min_x).saturating_add(1);
        let count_y = max_y.saturating_sub(min_y).saturating_add(1);
        if count_x > 0 && count_y > 0 {
            let cell_span = count_x.saturating_mul(count_y);
            if cell_span > self.cells.len() as i64 {
                for (cell, bucket) in &self.cells {
                    if cell.x >= min_x && cell.x <= max_x && cell.y >= min_y && cell.y <= max_y {
                        result.extend_from_slice(bucket);
                    }
                }
            } else {
                for y in min_y..=max_y {
                    for x in min_x..=max_x {
                        if let Some(bucket) = self.cells.get(&GridCell::new(x, y)) {
                            result.extend_from_slice(bucket);
                        }
                    }
                }
            }
        }
        result.extend_from_slice(&self.overflow);
        result.sort_unstable();
        result.dedup();
        result
    }

    /// Returns indexed entries touching `rect`, or `None` when the scan or
    /// unique-result count exceeds `limit` or the fixed traversal budgets.
    pub fn query_rect_bounded(&self, rect: WorldRect, limit: usize) -> Option<Vec<u32>> {
        if rect.is_empty() {
            return Some(Vec::new());
        }
        if !rect.min_x.is_finite()
            || !rect.min_y.is_finite()
            || !rect.max_x.is_finite()
            || !rect.max_y.is_finite()
            || self.overflow.len() > limit
        {
            return None;
        }
        let min_x = (rect.min_x / self.cell_size).floor() as i64;
        let max_x = (rect.max_x / self.cell_size).floor() as i64;
        let min_y = (rect.min_y / self.cell_size).floor() as i64;
        let max_y = (rect.max_y / self.cell_size).floor() as i64;
        let count_x = max_x.saturating_sub(min_x).saturating_add(1);
        let count_y = max_y.saturating_sub(min_y).saturating_add(1);
        let cell_span = usize::try_from(count_x.checked_mul(count_y)?).ok()?;
        if cell_span == 0 {
            return Some(Vec::new());
        }

        let mut result = BTreeSet::new();
        let mut scanned_entries = self.overflow.len();
        if scanned_entries > MAX_BOUNDED_QUERY_ENTRIES {
            return None;
        }
        for &entry in &self.overflow {
            result.insert(entry);
        }

        let mut scanned_buckets = 0usize;
        let consume_bucket = |bucket: &[u32],
                              result: &mut BTreeSet<u32>,
                              scanned_entries: &mut usize|
         -> Option<()> {
            *scanned_entries = scanned_entries.checked_add(bucket.len())?;
            if *scanned_entries > MAX_BOUNDED_QUERY_ENTRIES {
                return None;
            }
            for &entry in bucket {
                result.insert(entry);
                if result.len() > limit {
                    return None;
                }
            }
            Some(())
        };

        if cell_span > self.cells.len() {
            for (cell, bucket) in &self.cells {
                scanned_buckets = scanned_buckets.checked_add(1)?;
                if scanned_buckets > MAX_BOUNDED_QUERY_BUCKETS {
                    return None;
                }
                if cell.x >= min_x && cell.x <= max_x && cell.y >= min_y && cell.y <= max_y {
                    consume_bucket(bucket, &mut result, &mut scanned_entries)?;
                }
            }
        } else {
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    scanned_buckets = scanned_buckets.checked_add(1)?;
                    if scanned_buckets > MAX_BOUNDED_QUERY_BUCKETS {
                        return None;
                    }
                    if let Some(bucket) = self.cells.get(&GridCell::new(x, y)) {
                        consume_bucket(bucket, &mut result, &mut scanned_entries)?;
                    }
                }
            }
        }
        Some(result.into_iter().collect())
    }
}

pub(crate) fn fnv1a_init() -> u64 {
    0xcbf2_9ce4_8422_2325
}

pub(crate) fn fnv1a_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub(crate) fn fnv1a_u64(hash: u64, value: u64) -> u64 {
    fnv1a_bytes(hash, &value.to_le_bytes())
}

pub(crate) fn fnv1a_str(hash: u64, value: &str) -> u64 {
    let hash = fnv1a_u64(hash, value.len() as u64);
    fnv1a_bytes(hash, value.as_bytes())
}

pub(crate) fn shape_unit_points(tier: Tier) -> &'static [(f64, f64)] {
    const HEXAGON: [(f64, f64); 6] = [
        (0.0, -1.0),
        (0.866_025_403_8, -0.5),
        (0.866_025_403_8, 0.5),
        (0.0, 1.0),
        (-0.866_025_403_8, 0.5),
        (-0.866_025_403_8, -0.5),
    ];
    const ROUNDED_SQUARE: [(f64, f64); 12] = [
        (0.68, -1.0),
        (0.93, -0.86),
        (1.0, -0.68),
        (1.0, 0.68),
        (0.93, 0.86),
        (0.68, 1.0),
        (-0.68, 1.0),
        (-0.93, 0.86),
        (-1.0, 0.68),
        (-1.0, -0.68),
        (-0.93, -0.86),
        (-0.68, -1.0),
    ];
    const DIAMOND: [(f64, f64); 4] = [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)];
    const FRAC_1_SQRT_2: f64 = std::f64::consts::FRAC_1_SQRT_2;
    const CIRCLE: [(f64, f64); 24] = [
        (0.0, -1.0),
        (0.258_819_045_1, -0.965_925_826_3),
        (0.5, -0.866_025_403_8),
        (FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
        (0.866_025_403_8, -0.5),
        (0.965_925_826_3, -0.258_819_045_1),
        (1.0, 0.0),
        (0.965_925_826_3, 0.258_819_045_1),
        (0.866_025_403_8, 0.5),
        (FRAC_1_SQRT_2, FRAC_1_SQRT_2),
        (0.5, 0.866_025_403_8),
        (0.258_819_045_1, 0.965_925_826_3),
        (0.0, 1.0),
        (-0.258_819_045_1, 0.965_925_826_3),
        (-0.5, 0.866_025_403_8),
        (-FRAC_1_SQRT_2, FRAC_1_SQRT_2),
        (-0.866_025_403_8, 0.5),
        (-0.965_925_826_3, 0.258_819_045_1),
        (-1.0, 0.0),
        (-0.965_925_826_3, -0.258_819_045_1),
        (-0.866_025_403_8, -0.5),
        (-FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
        (-0.5, -0.866_025_403_8),
        (-0.258_819_045_1, -0.965_925_826_3),
    ];
    match tier {
        Tier::Core => &HEXAGON,
        Tier::Aggregation => &ROUNDED_SQUARE,
        Tier::Access => &CIRCLE,
        Tier::Unknown => &DIAMOND,
    }
}

pub(crate) fn shape_points_logical(
    center: LogicalPoint,
    radius: f64,
    tier: Tier,
) -> Vec<LogicalPoint> {
    shape_unit_points(tier)
        .iter()
        .map(|(x, y)| LogicalPoint::new(center.x + x * radius, center.y + y * radius))
        .collect()
}

pub(crate) fn shape_radius_at_angle(tier: Tier, angle_radians: f64, radius: f64) -> f64 {
    let dir_x = angle_radians.cos();
    let dir_y = angle_radians.sin();
    let polygons = shape_unit_points(tier);
    let mut best = radius;
    let mut found = false;
    for pair in 0..polygons.len() {
        let (ax, ay) = polygons[pair];
        let (bx, by) = polygons[(pair + 1) % polygons.len()];
        let ex = bx - ax;
        let ey = by - ay;
        let denominator = dir_x * ey - dir_y * ex;
        if denominator.abs() < 1e-12 {
            continue;
        }
        let t = (ax * ey - ay * ex) / denominator;
        let u = (ax * dir_y - ay * dir_x) / denominator;
        if t >= 0.0 && (-1e-9..=1.0 + 1e-9).contains(&u) {
            let candidate = t * radius;
            if candidate >= 0.0 && (!found || candidate < best) {
                best = candidate;
                found = true;
            }
        }
    }
    best
}

pub(crate) fn point_in_polygon(point: LogicalPoint, polygon: &[LogicalPoint]) -> bool {
    if polygon.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut previous = polygon[polygon.len() - 1];
    for &current in polygon {
        let crosses = (current.y > point.y) != (previous.y > point.y);
        if crosses {
            let x_at_y = (previous.x - current.x) * (point.y - current.y)
                / (previous.y - current.y)
                + current.x;
            if point.x < x_at_y {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

pub(crate) fn distance_to_polygon(point: LogicalPoint, polygon: &[LogicalPoint]) -> f64 {
    if point_in_polygon(point, polygon) {
        return 0.0;
    }
    distance_to_polyline(point, polygon, true)
}

pub(crate) fn distance_to_polyline(
    point: LogicalPoint,
    polyline: &[LogicalPoint],
    closed: bool,
) -> f64 {
    if polyline.is_empty() {
        return f64::INFINITY;
    }
    if polyline.len() == 1 {
        return distance(point, polyline[0]);
    }
    let mut best = f64::INFINITY;
    for pair in polyline.windows(2) {
        best = best.min(distance_to_segment(point, pair[0], pair[1]));
    }
    if closed {
        best = best.min(distance_to_segment(
            point,
            polyline[polyline.len() - 1],
            polyline[0],
        ));
    }
    best
}

pub(crate) fn distance(a: LogicalPoint, b: LogicalPoint) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

pub(crate) fn distance_to_segment(
    point: LogicalPoint,
    start: LogicalPoint,
    end: LogicalPoint,
) -> f64 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let length_sq = dx * dx + dy * dy;
    if length_sq <= f64::EPSILON {
        return distance(point, start);
    }
    let t = (((point.x - start.x) * dx + (point.y - start.y) * dy) / length_sq).clamp(0.0, 1.0);
    let projected = LogicalPoint::new(start.x + dx * t, start.y + dy * t);
    distance(point, projected)
}

pub(crate) fn segment_intersects_rect(start: Point, end: Point, rect: WorldRect) -> bool {
    if rect.is_empty() {
        return false;
    }
    if rect.contains_point(start) || rect.contains_point(end) {
        return true;
    }
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let mut t_min = 0.0_f64;
    let mut t_max = 1.0_f64;
    for (origin, delta, min, max) in [
        (start.x, dx, rect.min_x, rect.max_x),
        (start.y, dy, rect.min_y, rect.max_y),
    ] {
        if delta.abs() <= f64::EPSILON {
            if origin < min || origin > max {
                return false;
            }
            continue;
        }
        let mut t_one = (min - origin) / delta;
        let mut t_two = (max - origin) / delta;
        if t_one > t_two {
            std::mem::swap(&mut t_one, &mut t_two);
        }
        t_min = t_min.max(t_one);
        t_max = t_max.min(t_two);
        if t_min > t_max {
            return false;
        }
    }
    true
}

pub(crate) fn polyline_intersects_rect(points: &[Point], rect: WorldRect) -> bool {
    if points.is_empty() {
        return false;
    }
    if points.len() == 1 {
        return rect.contains_point(points[0]);
    }
    points
        .windows(2)
        .any(|pair| segment_intersects_rect(pair[0], pair[1], rect))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_query_returns_none_when_results_or_work_exceed_budget() {
        let mut index = GridIndex::new(128.0);
        for entry in 0..4 {
            index.insert_cells(entry, &[GridCell::new(0, 0)]);
        }
        let rect = WorldRect::new(8.0, 8.0, 40.0, 40.0);
        assert_eq!(index.query_rect_bounded(rect, 4), Some(vec![0, 1, 2, 3]));
        assert_eq!(index.query_rect_bounded(rect, 3), None);

        let mut overflow = GridIndex::new(1.0);
        for entry in 0..2 {
            overflow.insert_polyline(entry, &[Point::new(0.0, 0.0), Point::new(3_000.0, 0.0)], 0);
        }
        assert_eq!(overflow.query_rect_bounded(rect, 1), None);
        assert_eq!(overflow.query_rect_bounded(rect, 2), Some(vec![0, 1]));

        let mut wide = GridIndex::new(1.0);
        for cell_x in 0..=MAX_BOUNDED_QUERY_BUCKETS {
            wide.insert_cells(cell_x as u32, &[GridCell::new(cell_x as i64, 0)]);
        }
        let wide_rect = WorldRect::new(0.0, 0.0, MAX_BOUNDED_QUERY_BUCKETS as f64, 0.0);
        assert_eq!(
            wide.query_rect_bounded(wide_rect, MAX_BOUNDED_QUERY_BUCKETS + 1),
            None
        );

        let mut dense = GridIndex::new(1.0);
        dense.cells.insert(
            GridCell::new(0, 0),
            (0..=MAX_BOUNDED_QUERY_ENTRIES as u32).collect(),
        );
        assert_eq!(
            dense.query_rect_bounded(WorldRect::point(Point::new(0.0, 0.0)), 5_000),
            None
        );
    }
}
