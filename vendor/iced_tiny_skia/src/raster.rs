use crate::core::image as raster;
use crate::core::{Rectangle, Size};
use crate::graphics;
use crate::timing;

use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;
use std::collections::hash_map;

const EXACT_RASTER_COORD_LIMIT: f32 = 4_194_304.0;
const MAX_DRAW_TILER_DIMENSION: u32 = 8_191;
const PATH_NEARLY_ZERO: f32 = 1.0 / 4096.0;

#[derive(Debug)]
pub struct Pipeline {
    cache: RefCell<Cache>,
}

impl Pipeline {
    pub fn new() -> Self {
        Self {
            cache: RefCell::new(Cache::default()),
        }
    }

    pub fn load(
        &self,
        handle: &raster::Handle,
    ) -> Result<raster::Allocation, raster::Error> {
        let mut cache = self.cache.borrow_mut();
        let image = cache.allocate(handle)?;
        let size = Size::new(image.pixmap.width(), image.pixmap.height());

        #[allow(unsafe_code)]
        Ok(unsafe { raster::allocate(handle, size) })
    }

    pub fn dimensions(&self, handle: &raster::Handle) -> Option<Size<u32>> {
        let mut cache = self.cache.borrow_mut();
        let image = cache.allocate(handle).ok()?;

        Some(Size::new(image.pixmap.width(), image.pixmap.height()))
    }

    pub fn draw(
        &mut self,
        image: &raster::Image,
        bounds: Rectangle,
        pixels: &mut tiny_skia::PixmapMut<'_>,
        transform: tiny_skia::Transform,
        clip_mask: Option<&tiny_skia::Mask>,
        clip_bounds: Rectangle,
    ) {
        let mut cache = self.cache.borrow_mut();

        let Ok(allocation) = cache.allocate(&image.handle) else {
            return;
        };

        if image.snap
            && allocation.opaque
            && image.opacity == 1.0
            && image.filter_method == raster::FilterMethod::Nearest
            && try_draw_snapped_nearest_opaque(
                allocation.pixmap,
                pixels,
                bounds,
                transform,
                clip_mask,
                clip_bounds,
            )
        {
            return;
        }

        let width_scale = bounds.width / allocation.pixmap.width() as f32;
        let height_scale = bounds.height / allocation.pixmap.height() as f32;

        let transform = transform.pre_scale(width_scale, height_scale);
        let origin_x = bounds.x / width_scale;
        let origin_y = bounds.y / height_scale;
        let x = origin_x as i32;
        let y = origin_y as i32;

        if allocation.opaque && image.opacity == 1.0 {
            if try_copy_opaque(
                allocation.pixmap,
                pixels,
                origin_x,
                origin_y,
                transform,
                clip_mask,
                clip_bounds,
            ) {
                return;
            }

            if image.filter_method == raster::FilterMethod::Nearest
                && try_scale_nearest_opaque(
                    allocation.pixmap,
                    pixels,
                    x,
                    y,
                    transform,
                    clip_mask,
                    clip_bounds,
                )
            {
                return;
            }
        }

        let quality = match image.filter_method {
            raster::FilterMethod::Linear => tiny_skia::FilterQuality::Bilinear,
            raster::FilterMethod::Nearest => tiny_skia::FilterQuality::Nearest,
        };

        pixels.draw_pixmap(
            x,
            y,
            allocation.pixmap,
            &tiny_skia::PixmapPaint {
                quality,
                opacity: image.opacity,
                ..Default::default()
            },
            transform,
            clip_mask,
        );
    }

    pub fn trim_cache(&mut self) {
        self.cache.borrow_mut().trim();
    }
}

#[derive(Debug, Default)]
struct Cache {
    entries: FxHashMap<raster::Id, Option<Entry>>,
    hits: FxHashSet<raster::Id>,
}

impl Cache {
    pub fn allocate(
        &mut self,
        handle: &raster::Handle,
    ) -> Result<Allocated<'_>, raster::Error> {
        let id = handle.id();

        if let hash_map::Entry::Vacant(entry) = self.entries.entry(id) {
            let image = match graphics::image::load(handle) {
                Ok(image) => image,
                Err(error) => {
                    let _ = entry.insert(None);

                    return Err(error);
                }
            };

            if image.width() == 0 || image.height() == 0 {
                return Err(raster::Error::Empty);
            }

            let conversion_started_at = timing::start();
            let mut buffer =
                vec![0u32; image.width() as usize * image.height() as usize];
            let mut opaque = true;

            for (i, pixel) in image.pixels().enumerate() {
                let [r, g, b, a] = pixel.0;
                opaque &= a == u8::MAX;

                buffer[i] = bytemuck::cast(
                    tiny_skia::ColorU8::from_rgba(b, g, r, a).premultiply(),
                );
            }
            timing::finish(
                timing::Stage::FormatConversion,
                conversion_started_at,
            );

            let _ = entry.insert(Some(Entry {
                width: image.width(),
                height: image.height(),
                pixels: buffer,
                opaque,
            }));
        }

        let _ = self.hits.insert(id);

        let entry = self
            .entries
            .get(&id)
            .unwrap()
            .as_ref()
            .expect("Image should be allocated");
        let pixmap = tiny_skia::PixmapRef::from_bytes(
            bytemuck::cast_slice(&entry.pixels),
            entry.width,
            entry.height,
        )
        .expect("Build pixmap from image bytes");

        Ok(Allocated {
            pixmap,
            opaque: entry.opaque,
        })
    }

    fn trim(&mut self) {
        self.entries.retain(|key, _| self.hits.contains(key));
        self.hits.clear();
    }
}

#[derive(Clone, Copy)]
struct Allocated<'a> {
    pixmap: tiny_skia::PixmapRef<'a>,
    opaque: bool,
}

#[derive(Debug)]
struct Entry {
    width: u32,
    height: u32,
    pixels: Vec<u32>,
    opaque: bool,
}

fn try_draw_snapped_nearest_opaque(
    source: tiny_skia::PixmapRef<'_>,
    pixels: &mut tiny_skia::PixmapMut<'_>,
    bounds: Rectangle,
    transform: tiny_skia::Transform,
    clip_mask: Option<&tiny_skia::Mask>,
    clip_bounds: Rectangle,
) -> bool {
    let Some((left, top, right, bottom)) =
        snapped_device_bounds(bounds, transform)
    else {
        return false;
    };

    let Some(target_width) = right.checked_sub(left) else {
        return false;
    };
    let Some(target_height) = bottom.checked_sub(top) else {
        return false;
    };

    if target_width <= 0 || target_height <= 0 {
        return true;
    }

    if clip_mask.is_none()
        && !snapped_bounds_within_clip(left, top, right, bottom, clip_bounds)
    {
        return false;
    }

    if target_width == source.width() as i32
        && target_height == source.height() as i32
    {
        return try_copy_opaque(
            source,
            pixels,
            0.0,
            0.0,
            tiny_skia::Transform::from_translate(left as f32, top as f32),
            clip_mask,
            clip_bounds,
        );
    }

    try_scale_snapped_nearest_opaque(
        source,
        pixels,
        left,
        top,
        target_width,
        target_height,
        clip_mask,
        clip_bounds,
    )
}

fn try_scale_snapped_nearest_opaque(
    source: tiny_skia::PixmapRef<'_>,
    pixels: &mut tiny_skia::PixmapMut<'_>,
    left: i32,
    top: i32,
    target_width: i32,
    target_height: i32,
    clip_mask: Option<&tiny_skia::Mask>,
    clip_bounds: Rectangle,
) -> bool {
    // tiny-skia tiles larger destinations and shifts both the path and pattern
    // coordinates per tile, which can change their floating-point rounding.
    if pixels.width() > MAX_DRAW_TILER_DIMENSION
        || pixels.height() > MAX_DRAW_TILER_DIMENSION
    {
        return false;
    }

    let clip = match clip_mask {
        None => None,
        Some(mask) => {
            if mask.width() != pixels.width()
                || mask.height() != pixels.height()
            {
                return false;
            }

            let Some(clip) = integer_clip_rect(mask, clip_bounds) else {
                return false;
            };

            Some(clip)
        }
    };

    let original_left = i64::from(left);
    let original_top = i64::from(top);
    let original_right = original_left + i64::from(target_width);
    let original_bottom = original_top + i64::from(target_height);
    let mut render_left = original_left.max(0);
    let mut render_top = original_top.max(0);
    let mut render_right = original_right.min(i64::from(pixels.width()));
    let mut render_bottom = original_bottom.min(i64::from(pixels.height()));

    if let Some((clip_left, clip_top, clip_right, clip_bottom)) = clip {
        render_left = render_left.max(clip_left);
        render_top = render_top.max(clip_top);
        render_right = render_right.min(clip_right);
        render_bottom = render_bottom.min(clip_bottom);
    }

    if render_left >= render_right || render_top >= render_bottom {
        return true;
    }

    let render_left = render_left as usize;
    let render_top = render_top as usize;
    let render_right = render_right as usize;
    let render_bottom = render_bottom as usize;
    let column_map =
        nearest_column_map(render_left, render_right, |destination_x| {
            snapped_nearest_index(
                destination_x,
                left,
                target_width,
                source.width(),
            )
        });

    draw_nearest_pixels(
        source,
        pixels,
        render_left,
        render_top,
        render_bottom,
        &column_map,
        |destination_y| {
            snapped_nearest_index(
                destination_y,
                top,
                target_height,
                source.height(),
            )
        },
    );

    true
}

fn snapped_nearest_index(
    destination: usize,
    target_start: i32,
    target_size: i32,
    source_size: u32,
) -> usize {
    let offset = (destination as i64 - i64::from(target_start)) as u64;
    let numerator = (2 * offset + 1) * u64::from(source_size);
    (numerator / (2 * target_size as u64)) as usize
}

fn snapped_device_bounds(
    bounds: Rectangle,
    transform: tiny_skia::Transform,
) -> Option<(i32, i32, i32, i32)> {
    if !bounds.x.is_finite()
        || !bounds.y.is_finite()
        || !bounds.width.is_finite()
        || !bounds.height.is_finite()
        || bounds.width <= 0.0
        || bounds.height <= 0.0
        || !transform.is_finite()
        || transform.sx <= 0.0
        || transform.sy <= 0.0
        || transform.kx != 0.0
        || transform.ky != 0.0
    {
        return None;
    }

    let mut top_left = tiny_skia::Point::from_xy(bounds.x, bounds.y);
    let mut bottom_right = tiny_skia::Point::from_xy(
        bounds.x + bounds.width,
        bounds.y + bounds.height,
    );
    transform.map_point(&mut top_left);
    transform.map_point(&mut bottom_right);

    Some((
        snapped_device_edge(top_left.x)?,
        snapped_device_edge(top_left.y)?,
        snapped_device_edge(bottom_right.x)?,
        snapped_device_edge(bottom_right.y)?,
    ))
}

fn snapped_device_edge(value: f32) -> Option<i32> {
    if !value.is_finite() || value.abs() > EXACT_RASTER_COORD_LIMIT {
        return None;
    }

    Some(value.round() as i32)
}

fn snapped_bounds_within_clip(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    clip_bounds: Rectangle,
) -> bool {
    if clip_bounds == Rectangle::INFINITE {
        return true;
    }

    let clip_right = clip_bounds.x + clip_bounds.width;
    let clip_bottom = clip_bounds.y + clip_bounds.height;

    left as f32 >= clip_bounds.x
        && top as f32 >= clip_bounds.y
        && right as f32 <= clip_right
        && bottom as f32 <= clip_bottom
}

fn try_copy_opaque(
    source: tiny_skia::PixmapRef<'_>,
    pixels: &mut tiny_skia::PixmapMut<'_>,
    x: f32,
    y: f32,
    transform: tiny_skia::Transform,
    clip_mask: Option<&tiny_skia::Mask>,
    clip_bounds: Rectangle,
) -> bool {
    if !transform.is_finite()
        || transform.sx != 1.0
        || transform.sy != 1.0
        || transform.kx != 0.0
        || transform.ky != 0.0
    {
        return false;
    }

    let Some(translation_x) = exact_integer(transform.tx) else {
        return false;
    };
    let Some(translation_y) = exact_integer(transform.ty) else {
        return false;
    };
    // Check the uncast source origin so fractional bounds cannot be
    // truncated into this exact-integer path.
    let Some(x) = exact_integer(x) else {
        return false;
    };
    let Some(y) = exact_integer(y) else {
        return false;
    };
    let Some(destination_left) = x.checked_add(translation_x) else {
        return false;
    };
    let Some(destination_top) = y.checked_add(translation_y) else {
        return false;
    };

    let destination_left = i64::from(destination_left);
    let destination_top = i64::from(destination_top);
    let destination_right = destination_left + i64::from(source.width());
    let destination_bottom = destination_top + i64::from(source.height());
    let coordinate_limit = EXACT_RASTER_COORD_LIMIT as i64;

    if destination_left.abs() > coordinate_limit
        || destination_top.abs() > coordinate_limit
        || destination_right.abs() > coordinate_limit
        || destination_bottom.abs() > coordinate_limit
    {
        return false;
    }

    let clip = match clip_mask {
        None => None,
        Some(mask) => {
            if mask.width() != pixels.width()
                || mask.height() != pixels.height()
            {
                return false;
            }

            let Some(clip) = integer_clip_rect(mask, clip_bounds) else {
                return false;
            };

            Some(clip)
        }
    };

    // Intersect the source, destination, and clip as half-open rectangles.
    let mut left = destination_left.max(0);
    let mut top = destination_top.max(0);
    let mut right = destination_right.min(i64::from(pixels.width()));
    let mut bottom = destination_bottom.min(i64::from(pixels.height()));

    if let Some((clip_left, clip_top, clip_right, clip_bottom)) = clip {
        left = left.max(clip_left);
        top = top.max(clip_top);
        right = right.min(clip_right);
        bottom = bottom.min(clip_bottom);
    }

    if left >= right || top >= bottom {
        return true;
    }

    let source_width = source.width() as usize;
    let destination_width = pixels.width() as usize;
    let copy_width = (right - left) as usize;
    let copy_height = (bottom - top) as usize;
    let source_x = (left - destination_left) as usize;
    let source_y = (top - destination_top) as usize;
    let destination_x = left as usize;
    let destination_y = top as usize;
    let row_bytes = copy_width * 4;
    let source_stride = source_width * 4;
    let destination_stride = destination_width * 4;
    let source_data = source.data();
    let destination_data = pixels.data_mut();

    for row in 0..copy_height {
        let source_start = (source_y + row) * source_stride + source_x * 4;
        let destination_start =
            (destination_y + row) * destination_stride + destination_x * 4;

        destination_data[destination_start..destination_start + row_bytes]
            .copy_from_slice(
                &source_data[source_start..source_start + row_bytes],
            );
    }

    true
}

fn try_scale_nearest_opaque(
    source: tiny_skia::PixmapRef<'_>,
    pixels: &mut tiny_skia::PixmapMut<'_>,
    x: i32,
    y: i32,
    transform: tiny_skia::Transform,
    clip_mask: Option<&tiny_skia::Mask>,
    clip_bounds: Rectangle,
) -> bool {
    // tiny-skia tiles larger destinations and shifts both the path and pattern
    // coordinates per tile, which can change their floating-point rounding.
    if pixels.width() > MAX_DRAW_TILER_DIMENSION
        || pixels.height() > MAX_DRAW_TILER_DIMENSION
    {
        return false;
    }

    // An identity transform takes tiny-skia's dedicated rectangle fill path,
    // whose rounding differs from its transformed-path scanner.
    if transform.is_identity()
        || !transform.is_finite()
        || transform.sx <= 0.0
        || transform.sy <= 0.0
        || transform.kx != 0.0
        || transform.ky != 0.0
    {
        return false;
    }

    let coordinate_limit = EXACT_RASTER_COORD_LIMIT as i64;
    let source_right = i64::from(x) + i64::from(source.width());
    let source_bottom = i64::from(y) + i64::from(source.height());

    if i64::from(x).abs() > coordinate_limit
        || i64::from(y).abs() > coordinate_limit
        || source_right.abs() > coordinate_limit
        || source_bottom.abs() > coordinate_limit
    {
        return false;
    }

    let mut top_left = tiny_skia::Point::from_xy(x as f32, y as f32);
    let mut bottom_right = tiny_skia::Point::from_xy(
        x as f32 + source.width() as f32,
        y as f32 + source.height() as f32,
    );
    transform.map_point(&mut top_left);
    transform.map_point(&mut bottom_right);

    if !top_left.is_finite() || !bottom_right.is_finite() {
        return false;
    }

    let device_width = bottom_right.x - top_left.x;
    let device_height = bottom_right.y - top_left.y;

    if !device_width.is_finite()
        || !device_height.is_finite()
        || device_width <= PATH_NEARLY_ZERO
        || device_height <= PATH_NEARLY_ZERO
    {
        return false;
    }

    let Some(left) = raster_edge_coordinate(top_left.x) else {
        return false;
    };
    let Some(top) = raster_edge_coordinate(top_left.y) else {
        return false;
    };
    let Some(right) = raster_edge_coordinate(bottom_right.x) else {
        return false;
    };
    let Some(bottom) = raster_edge_coordinate(bottom_right.y) else {
        return false;
    };

    let clip = match clip_mask {
        None => None,
        Some(mask) => {
            if mask.width() != pixels.width()
                || mask.height() != pixels.height()
            {
                return false;
            }

            let Some(clip) = integer_clip_rect(mask, clip_bounds) else {
                return false;
            };

            Some(clip)
        }
    };

    let mut left = i64::from(left).max(0);
    let mut top = i64::from(top).max(0);
    let mut right = i64::from(right).min(i64::from(pixels.width()));
    let mut bottom = i64::from(bottom).min(i64::from(pixels.height()));

    if let Some((clip_left, clip_top, clip_right, clip_bottom)) = clip {
        left = left.max(clip_left);
        top = top.max(clip_top);
        right = right.min(clip_right);
        bottom = bottom.min(clip_bottom);
    }

    if left >= right || top >= bottom {
        return true;
    }

    // Match Pattern::push_stages: the source translation is post-concatenated
    // before the inverse is evaluated at destination pixel centers.
    let pattern_transform =
        tiny_skia::Transform::from_translate(x as f32, y as f32)
            .post_concat(transform);
    let Some(inverse) = pattern_transform.invert() else {
        return false;
    };

    if !inverse.is_finite() {
        return false;
    }

    let source_max_x = previous_f32(source.width() as f32);
    let source_max_y = previous_f32(source.height() as f32);
    let left = left as usize;
    let top = top as usize;
    let right = right as usize;
    let bottom = bottom as usize;
    let column_map = nearest_column_map(left, right, |destination_x| {
        let seed_x = destination_x as f32 + 0.5;
        let seed_y = top as f32 + 0.5;
        let source_x = seed_x * inverse.sx + (seed_y * inverse.kx + inverse.tx);
        let source_x = source_x.max(0.0).min(source_max_x).trunc() as u32;
        source_x as usize
    });

    draw_nearest_pixels(
        source,
        pixels,
        left,
        top,
        bottom,
        &column_map,
        |destination_y| {
            let seed_x = left as f32 + 0.5;
            let seed_y = destination_y as f32 + 0.5;
            let source_y =
                seed_x * inverse.ky + (seed_y * inverse.sy + inverse.ty);
            let source_y = source_y.max(0.0).min(source_max_y).trunc() as u32;
            source_y as usize
        },
    );

    true
}

fn nearest_column_map(
    left: usize,
    right: usize,
    source_x: impl FnMut(usize) -> usize,
) -> Vec<usize> {
    let mut column_map = Vec::with_capacity(right - left);
    column_map.extend((left..right).map(source_x));
    column_map
}

fn draw_nearest_pixels(
    source: tiny_skia::PixmapRef<'_>,
    pixels: &mut tiny_skia::PixmapMut<'_>,
    left: usize,
    top: usize,
    bottom: usize,
    column_map: &[usize],
    mut source_y_for_destination: impl FnMut(usize) -> usize,
) {
    let destination_width = pixels.width() as usize;
    let source_width = source.width() as usize;
    let source_pixels = source.pixels();
    let destination_pixels = pixels.pixels_mut();
    let mut previous_source_y = None;
    let mut previous_destination_row = 0;

    for destination_y in top..bottom {
        let source_y = source_y_for_destination(destination_y);
        let destination_start = destination_y * destination_width + left;

        if previous_source_y == Some(source_y) {
            destination_pixels.copy_within(
                previous_destination_row
                    ..previous_destination_row + column_map.len(),
                destination_start,
            );
        } else {
            let destination_row = &mut destination_pixels
                [destination_start..destination_start + column_map.len()];
            let source_row = &source_pixels
                [source_y * source_width..(source_y + 1) * source_width];

            for (destination_pixel, source_x) in
                destination_row.iter_mut().zip(column_map)
            {
                *destination_pixel = source_row[*source_x];
            }

            previous_source_y = Some(source_y);
            previous_destination_row = destination_start;
        }
    }
}

fn raster_edge_coordinate(value: f32) -> Option<i32> {
    // The non-AA path scanner truncates coordinates to 26.6 fixed point and
    // rounds each vertical or horizontal edge with `(value + 32) >> 6`.
    // Reject values that cannot also survive its conversion to 16.16.
    let scaled = value * 64.0;

    if !scaled.is_finite()
        || scaled < i32::MIN as f32
        || scaled > i32::MAX as f32
    {
        return None;
    }

    let quantized = scaled as i32;

    if quantized.wrapping_shl(10) >> 10 != quantized {
        return None;
    }

    quantized.checked_add(32).map(|value| value >> 6)
}

fn previous_f32(value: f32) -> f32 {
    // Gather clamps to the last f32 below the image dimension.
    f32::from_bits(value.to_bits() - 1)
}

fn exact_integer(value: f32) -> Option<i32> {
    if value.is_finite()
        && value.fract() == 0.0
        && value.abs() <= EXACT_RASTER_COORD_LIMIT
    {
        Some(value as i32)
    } else {
        None
    }
}

fn integer_clip_rect(
    mask: &tiny_skia::Mask,
    bounds: Rectangle,
) -> Option<(i64, i64, i64, i64)> {
    let left = bounds.x;
    let top = bounds.y;
    let right = bounds.x + bounds.width;
    let bottom = bounds.y + bounds.height;

    if !is_exact_integer_edge(left)
        || !is_exact_integer_edge(top)
        || !is_exact_integer_edge(right)
        || !is_exact_integer_edge(bottom)
        || right <= left
        || bottom <= top
        || left < 0.0
        || top < 0.0
        || f64::from(right) > f64::from(mask.width())
        || f64::from(bottom) > f64::from(mask.height())
    {
        return None;
    }

    Some((left as i64, top as i64, right as i64, bottom as i64))
}

fn is_exact_integer_edge(value: f32) -> bool {
    value.is_finite()
        && value.fract() == 0.0
        && value.abs() <= EXACT_RASTER_COORD_LIMIT
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Point, image};

    fn opaque_source(width: u32, height: u32) -> Vec<u8> {
        let mut source = Vec::with_capacity((width * height * 4) as usize);

        for pixel in 0..(width * height) {
            source.extend([
                ((pixel * 29 + 17) % 256) as u8,
                ((pixel * 71 + 43) % 256) as u8,
                ((pixel * 113 + 91) % 256) as u8,
                u8::MAX,
            ]);
        }

        source
    }

    fn coordinate_source_pixel(x: u32, y: u32) -> [u8; 4] {
        [x as u8, y as u8, x as u8, u8::MAX]
    }

    fn coordinate_source(width: u32, height: u32) -> Vec<u8> {
        assert!(width <= 256 && height <= 256);

        let mut source = Vec::with_capacity((width * height * 4) as usize);

        for y in 0..height {
            for x in 0..width {
                source.extend(coordinate_source_pixel(x, y));
            }
        }

        source
    }

    fn translucent_source(width: u32, height: u32) -> Vec<u8> {
        let mut source = Vec::with_capacity((width * height * 4) as usize);

        for pixel in 0..(width * height) {
            source.extend([
                ((pixel * 29 + 17) % 256) as u8,
                ((pixel * 71 + 43) % 256) as u8,
                ((pixel * 113 + 91) % 256) as u8,
                32 + ((pixel * 19) % 224) as u8,
            ]);
        }

        source
    }

    fn destination(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Vec::with_capacity((width * height * 4) as usize);

        for pixel in 0..(width * height) {
            let alpha = 32 + ((pixel * 37) % 192) as u8;
            let limit = u32::from(alpha) + 1;
            bytes.extend([
                ((pixel * 53 + 11) % limit) as u8,
                ((pixel * 97 + 23) % limit) as u8,
                ((pixel * 151 + 31) % limit) as u8,
                alpha,
            ]);
        }

        bytes
    }

    fn pixel_at(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let offset = ((y * width + x) * 4) as usize;
        pixels[offset..offset + 4].try_into().unwrap()
    }

    fn premultiplied_source(source: &[u8]) -> Vec<u32> {
        source
            .chunks_exact(4)
            .map(|pixel| {
                bytemuck::cast(
                    tiny_skia::ColorU8::from_rgba(
                        pixel[2], pixel[1], pixel[0], pixel[3],
                    )
                    .premultiply(),
                )
            })
            .collect()
    }

    fn reference_mask(
        width: u32,
        height: u32,
        bounds: Rectangle,
    ) -> tiny_skia::Mask {
        let mut mask = tiny_skia::Mask::new(width, height).unwrap();
        crate::engine::adjust_clip_mask(&mut mask, bounds);
        mask
    }

    fn reference_draw(
        source: &[u8],
        source_width: u32,
        source_height: u32,
        destination_width: u32,
        destination_height: u32,
        bounds: Rectangle,
        opacity: f32,
        transform: tiny_skia::Transform,
        clip_mask: Option<&tiny_skia::Mask>,
        filter_method: raster::FilterMethod,
    ) -> Vec<u8> {
        let premultiplied = premultiplied_source(source);
        let source = tiny_skia::PixmapRef::from_bytes(
            bytemuck::cast_slice(&premultiplied),
            source_width,
            source_height,
        )
        .unwrap();
        let width_scale = bounds.width / source_width as f32;
        let height_scale = bounds.height / source_height as f32;
        let transform = transform.pre_scale(width_scale, height_scale);
        let quality = match filter_method {
            raster::FilterMethod::Linear => tiny_skia::FilterQuality::Bilinear,
            raster::FilterMethod::Nearest => tiny_skia::FilterQuality::Nearest,
        };
        let mut pixels = destination(destination_width, destination_height);
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut pixels),
            destination_width,
            destination_height,
        )
        .unwrap();

        target.draw_pixmap(
            (bounds.x / width_scale) as i32,
            (bounds.y / height_scale) as i32,
            source,
            &tiny_skia::PixmapPaint {
                quality,
                opacity,
                ..Default::default()
            },
            transform,
            clip_mask,
        );

        pixels
    }

    fn assert_pipeline_matches_reference(
        source_width: u32,
        source_height: u32,
        source: &[u8],
        destination_width: u32,
        destination_height: u32,
        bounds: Rectangle,
        opacity: f32,
        transform: tiny_skia::Transform,
        clip: Option<(&tiny_skia::Mask, Rectangle)>,
        filter_method: raster::FilterMethod,
    ) {
        let expected = reference_draw(
            source,
            source_width,
            source_height,
            destination_width,
            destination_height,
            bounds,
            opacity,
            transform,
            clip.map(|(mask, _)| mask),
            filter_method,
        );
        let handle = image::Handle::from_rgba(
            source_width,
            source_height,
            source.to_vec(),
        );
        let mut pipeline = Pipeline::new();
        let mut actual = destination(destination_width, destination_height);
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut actual),
            destination_width,
            destination_height,
        )
        .unwrap();

        let image = raster::Image::new(handle)
            .filter_method(filter_method)
            .opacity(opacity);
        pipeline.draw(
            &image,
            bounds,
            &mut target,
            transform,
            clip.map(|(mask, _)| mask),
            clip.map(|(_, bounds)| bounds)
                .unwrap_or(Rectangle::INFINITE),
        );

        assert_eq!(actual, expected);
    }

    fn assert_scaled_nearest_matches_reference(
        source_width: u32,
        source_height: u32,
        source: &[u8],
        destination_width: u32,
        destination_height: u32,
        bounds: Rectangle,
        transform: tiny_skia::Transform,
        clip: Option<(&tiny_skia::Mask, Rectangle)>,
    ) {
        let expected = reference_draw(
            source,
            source_width,
            source_height,
            destination_width,
            destination_height,
            bounds,
            1.0,
            transform,
            clip.map(|(mask, _)| mask),
            raster::FilterMethod::Nearest,
        );
        let width_scale = bounds.width / source_width as f32;
        let height_scale = bounds.height / source_height as f32;
        let draw_transform = transform.pre_scale(width_scale, height_scale);
        let x = (bounds.x / width_scale) as i32;
        let y = (bounds.y / height_scale) as i32;
        let premultiplied = premultiplied_source(source);
        let source_ref = tiny_skia::PixmapRef::from_bytes(
            bytemuck::cast_slice(&premultiplied),
            source_width,
            source_height,
        )
        .unwrap();
        let mut actual = destination(destination_width, destination_height);
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut actual),
            destination_width,
            destination_height,
        )
        .unwrap();

        assert!(try_scale_nearest_opaque(
            source_ref,
            &mut target,
            x,
            y,
            draw_transform,
            clip.map(|(mask, _)| mask),
            clip.map(|(_, bounds)| bounds)
                .unwrap_or(Rectangle::INFINITE),
        ));
        assert_eq!(actual, expected);

        assert_pipeline_matches_reference(
            source_width,
            source_height,
            source,
            destination_width,
            destination_height,
            bounds,
            1.0,
            transform,
            clip,
            raster::FilterMethod::Nearest,
        );
    }

    #[test]
    fn opaque_one_to_one_copy_matches_tiny_skia() {
        let source = opaque_source(3, 2);
        let bounds = Rectangle::new(Point::new(1.0, 2.0), Size::new(3.0, 2.0));
        let premultiplied = premultiplied_source(&source);
        let source_ref = tiny_skia::PixmapRef::from_bytes(
            bytemuck::cast_slice(&premultiplied),
            3,
            2,
        )
        .unwrap();
        let expected = reference_draw(
            &source,
            3,
            2,
            6,
            6,
            bounds,
            1.0,
            tiny_skia::Transform::identity(),
            None,
            raster::FilterMethod::Nearest,
        );
        let mut actual = destination(6, 6);
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut actual),
            6,
            6,
        )
        .unwrap();

        assert!(try_copy_opaque(
            source_ref,
            &mut target,
            1.0,
            2.0,
            tiny_skia::Transform::identity(),
            None,
            Rectangle::INFINITE,
        ));
        assert_eq!(actual, expected);

        let handle = image::Handle::from_rgba(3, 2, source);
        let pipeline = Pipeline::new();
        assert!(
            pipeline
                .cache
                .borrow_mut()
                .allocate(&handle)
                .unwrap()
                .opaque
        );
    }

    #[test]
    fn opaque_integral_translation_matches_tiny_skia() {
        let source = opaque_source(2, 3);
        let bounds = Rectangle::new(Point::new(1.0, 1.0), Size::new(2.0, 3.0));
        let transform = tiny_skia::Transform::from_translate(2.0, 3.0);

        assert_pipeline_matches_reference(
            2,
            3,
            &source,
            7,
            8,
            bounds,
            1.0,
            transform,
            None,
            raster::FilterMethod::Linear,
        );
    }

    #[test]
    fn opaque_negative_integer_origin_uses_half_open_copy() {
        let source = opaque_source(3, 2);
        let bounds =
            Rectangle::new(Point::new(-1.0, -1.0), Size::new(3.0, 2.0));
        let source_pixels = premultiplied_source(&source);
        let source_bytes: &[u8] = bytemuck::cast_slice(&source_pixels);
        let mut expected = destination(5, 5);

        for y in 0..1 {
            for x in 0..2 {
                let source_start = ((y + 1) * 3 + (x + 1)) * 4;
                let destination_start = (y * 5 + x) * 4;
                expected[destination_start..destination_start + 4]
                    .copy_from_slice(
                        &source_bytes[source_start..source_start + 4],
                    );
            }
        }

        let handle = image::Handle::from_rgba(3, 2, source);
        let mut pipeline = Pipeline::new();
        let mut actual = destination(5, 5);
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut actual),
            5,
            5,
        )
        .unwrap();

        let image = raster::Image::new(handle)
            .filter_method(raster::FilterMethod::Nearest);
        pipeline.draw(
            &image,
            bounds,
            &mut target,
            tiny_skia::Transform::identity(),
            None,
            Rectangle::INFINITE,
        );

        assert_eq!(actual, expected);
    }

    #[test]
    fn opaque_negative_origin_keeps_exclusive_bottom_edge() {
        let source = opaque_source(256, 256);
        let destination_width = 904;
        let destination_height = 820;
        let bounds =
            Rectangle::new(Point::new(428.0, -50.0), Size::new(256.0, 256.0));
        let clip_bounds =
            Rectangle::new(Point::new(232.0, 52.0), Size::new(672.0, 768.0));
        let clip_mask =
            reference_mask(destination_width, destination_height, clip_bounds);
        let before = destination(destination_width, destination_height);
        let handle = image::Handle::from_rgba(256, 256, source.clone());
        let mut pipeline = Pipeline::new();
        let mut actual = before.clone();
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut actual),
            destination_width,
            destination_height,
        )
        .unwrap();

        let image = raster::Image::new(handle)
            .filter_method(raster::FilterMethod::Linear);
        pipeline.draw(
            &image,
            bounds,
            &mut target,
            tiny_skia::Transform::identity(),
            Some(&clip_mask),
            clip_bounds,
        );

        let source_pixels = premultiplied_source(&source);
        let source_bytes: &[u8] = bytemuck::cast_slice(&source_pixels);
        let row_start = |row: u32| (row * destination_width * 4) as usize;
        let source_row_start = |row: u32| (row * 256 * 4) as usize;
        let column_start = 428 * 4;
        let row_width = 256 * 4;

        let above_clip = row_start(51) + column_start;
        assert!(
            actual[above_clip..above_clip + row_width]
                == before[above_clip..above_clip + row_width],
            "pixels above the clip must remain unchanged"
        );

        let first_visible = row_start(52) + column_start;
        let source_first_visible = source_row_start(102);
        assert!(
            actual[first_visible..first_visible + row_width]
                == source_bytes
                    [source_first_visible..source_first_visible + row_width],
            "the first clipped row must sample source row 102"
        );

        let last_visible = row_start(205) + column_start;
        let source_last_visible = source_row_start(255);
        assert!(
            actual[last_visible..last_visible + row_width]
                == source_bytes
                    [source_last_visible..source_last_visible + row_width],
            "the last visible row must sample source row 255"
        );

        let exclusive_bottom = row_start(206) + column_start;
        assert!(
            actual[exclusive_bottom..exclusive_bottom + row_width]
                == before[exclusive_bottom..exclusive_bottom + row_width],
            "the half-open bottom edge must not overwrite y = 206"
        );
    }

    #[test]
    fn opaque_integer_translation_allows_negative_destination() {
        let source = opaque_source(4, 4);
        let premultiplied = premultiplied_source(&source);
        let source_bytes: &[u8] = bytemuck::cast_slice(&premultiplied);
        let source_ref =
            tiny_skia::PixmapRef::from_bytes(source_bytes, 4, 4).unwrap();
        let before = destination(6, 6);
        let mut actual = before.clone();
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut actual),
            6,
            6,
        )
        .unwrap();

        assert!(try_copy_opaque(
            source_ref,
            &mut target,
            2.0,
            2.0,
            tiny_skia::Transform::from_translate(-4.0, -3.0),
            None,
            Rectangle::INFINITE,
        ));

        for row in 0..3 {
            let destination_start = (row * 6) * 4;
            let source_start = ((row + 1) * 4 + 2) * 4;
            assert!(
                actual[destination_start..destination_start + 8]
                    == source_bytes[source_start..source_start + 8],
                "translated pixels must match the source"
            );
        }

        for row in 0..3 {
            let right_edge = (row * 6 + 2) * 4;
            assert!(
                actual[right_edge..right_edge + 4]
                    == before[right_edge..right_edge + 4],
                "the half-open right edge must remain unchanged"
            );
        }

        for column in 0..2 {
            let bottom_edge = (3 * 6 + column) * 4;
            assert!(
                actual[bottom_edge..bottom_edge + 4]
                    == before[bottom_edge..bottom_edge + 4],
                "the half-open bottom edge must remain unchanged"
            );
        }
    }

    #[test]
    fn opaque_copy_clips_to_mask_and_destination() {
        let source = opaque_source(4, 4);
        let bounds = Rectangle::new(Point::new(1.0, 1.0), Size::new(4.0, 4.0));
        let clip_bounds =
            Rectangle::new(Point::new(2.0, 2.0), Size::new(3.0, 3.0));
        let clip_mask = reference_mask(7, 7, clip_bounds);

        assert_pipeline_matches_reference(
            4,
            4,
            &source,
            7,
            7,
            bounds,
            1.0,
            tiny_skia::Transform::identity(),
            Some((&clip_mask, clip_bounds)),
            raster::FilterMethod::Nearest,
        );

        let offscreen_bounds =
            Rectangle::new(Point::new(3.0, 4.0), Size::new(3.0, 2.0));
        assert_pipeline_matches_reference(
            3,
            2,
            &opaque_source(3, 2),
            5,
            5,
            offscreen_bounds,
            1.0,
            tiny_skia::Transform::identity(),
            None,
            raster::FilterMethod::Linear,
        );
    }

    #[test]
    fn scaled_nearest_matches_tiny_skia_across_fractional_scales() {
        let source = opaque_source(17, 11);
        let scales = [
            0.177,
            0.25,
            0.333_333_34,
            0.5,
            0.731,
            1.25,
            1.5,
            2.0,
            2.73,
            3.333,
            5.657,
        ];

        for scale in scales {
            let bounds = Rectangle::new(
                Point::new(2.0 * scale, 1.5 * scale),
                Size::new(17.0 * scale, 11.0 * scale),
            );

            assert_scaled_nearest_matches_reference(
                17,
                11,
                &source,
                128,
                90,
                bounds,
                tiny_skia::Transform::identity(),
                None,
            );

            let transformed_bounds = Rectangle::new(
                Point::new(1.25 * scale, 0.75 * scale),
                Size::new(17.0 * scale, 11.0 * scale),
            );
            let transform =
                tiny_skia::Transform::from_row(1.25, 0.0, 0.0, 1.25, 2.3, -1.7);

            assert_scaled_nearest_matches_reference(
                17,
                11,
                &source,
                160,
                112,
                transformed_bounds,
                transform,
                None,
            );
        }

        let fractional_translation =
            tiny_skia::Transform::from_translate(0.37, 0.61);
        let bounds =
            Rectangle::new(Point::new(3.0, 2.0), Size::new(17.0, 11.0));
        assert_scaled_nearest_matches_reference(
            17,
            11,
            &source,
            24,
            18,
            bounds,
            fractional_translation,
            None,
        );

        let clipped_bounds =
            Rectangle::new(Point::new(4.0, 3.0), Size::new(31.0, 24.0));
        let clipped_mask = reference_mask(80, 70, clipped_bounds);
        assert_scaled_nearest_matches_reference(
            17,
            11,
            &source,
            80,
            70,
            Rectangle::new(Point::new(-9.0, -6.0), Size::new(34.0, 22.0)),
            tiny_skia::Transform::identity(),
            Some((&clipped_mask, clipped_bounds)),
        );
    }

    #[test]
    fn scaled_nearest_matches_tiny_skia_at_edges_and_offscreen() {
        let source = opaque_source(7, 5);
        let destination_width = 48;
        let destination_height = 40;
        let clip_bounds =
            Rectangle::new(Point::new(4.0, 3.0), Size::new(31.0, 23.0));
        let clip_mask =
            reference_mask(destination_width, destination_height, clip_bounds);

        for scale in [0.177, 0.5, 1.0, 2.0, 5.657] {
            let width = 7.0 * scale;
            let height = 5.0 * scale;
            let transform = if scale == 1.0 {
                tiny_skia::Transform::from_translate(0.37, -0.29)
            } else {
                tiny_skia::Transform::identity()
            };

            for (x, y) in [
                (-23.1, -17.6),
                (-1.5, -0.25),
                (0.0, 0.0),
                (2.4, 1.3),
                (17.3, 11.9),
                (40.0, 33.0),
            ] {
                assert_scaled_nearest_matches_reference(
                    7,
                    5,
                    &source,
                    destination_width,
                    destination_height,
                    Rectangle::new(Point::new(x, y), Size::new(width, height)),
                    transform,
                    None,
                );
            }

            assert_scaled_nearest_matches_reference(
                7,
                5,
                &source,
                destination_width,
                destination_height,
                Rectangle::new(
                    Point::new(-2.3, -1.7),
                    Size::new(width, height),
                ),
                transform,
                Some((&clip_mask, clip_bounds)),
            );
        }
    }

    #[test]
    fn inexact_modes_fall_back_to_tiny_skia() {
        let opaque = opaque_source(3, 3);
        let bounds = Rectangle::new(Point::new(1.0, 2.0), Size::new(3.0, 3.0));
        let translucent = translucent_source(3, 3);

        assert_pipeline_matches_reference(
            3,
            3,
            &translucent,
            7,
            7,
            bounds,
            1.0,
            tiny_skia::Transform::identity(),
            None,
            raster::FilterMethod::Nearest,
        );
        assert_pipeline_matches_reference(
            3,
            3,
            &translucent,
            9,
            8,
            Rectangle::new(Point::new(1.0, 2.0), Size::new(6.0, 5.0)),
            1.0,
            tiny_skia::Transform::identity(),
            None,
            raster::FilterMethod::Nearest,
        );
        assert_pipeline_matches_reference(
            3,
            3,
            &opaque,
            9,
            8,
            bounds,
            0.5,
            tiny_skia::Transform::from_scale(2.0, 2.0),
            None,
            raster::FilterMethod::Nearest,
        );
        assert_pipeline_matches_reference(
            3,
            3,
            &opaque,
            7,
            7,
            bounds,
            0.5,
            tiny_skia::Transform::identity(),
            None,
            raster::FilterMethod::Nearest,
        );
        assert_pipeline_matches_reference(
            3,
            3,
            &opaque,
            7,
            7,
            bounds,
            1.0,
            tiny_skia::Transform::from_rotate_at(17.0, 2.5, 3.5),
            None,
            raster::FilterMethod::Nearest,
        );
        assert_pipeline_matches_reference(
            3,
            3,
            &opaque,
            7,
            7,
            bounds,
            1.0,
            tiny_skia::Transform::from_skew(0.25, 0.0),
            None,
            raster::FilterMethod::Nearest,
        );
        assert_pipeline_matches_reference(
            3,
            3,
            &opaque,
            7,
            7,
            Rectangle::new(Point::new(1.0, 2.0), Size::new(6.0, 5.0)),
            1.0,
            tiny_skia::Transform::identity(),
            None,
            raster::FilterMethod::Linear,
        );
        assert_pipeline_matches_reference(
            3,
            3,
            &opaque,
            7,
            7,
            bounds,
            1.0,
            tiny_skia::Transform::from_rotate_at(17.0, 2.5, 3.5),
            None,
            raster::FilterMethod::Linear,
        );
        assert_pipeline_matches_reference(
            3,
            2,
            &opaque_source(3, 2),
            5,
            5,
            Rectangle::new(Point::new(-1.5, -0.5), Size::new(3.0, 2.0)),
            1.0,
            tiny_skia::Transform::identity(),
            None,
            raster::FilterMethod::Nearest,
        );

        let fractional_clip_bounds =
            Rectangle::new(Point::new(1.5, 1.25), Size::new(3.25, 2.5));
        let fractional_clip = reference_mask(7, 7, fractional_clip_bounds);
        assert_pipeline_matches_reference(
            3,
            3,
            &opaque,
            7,
            7,
            bounds,
            1.0,
            tiny_skia::Transform::identity(),
            Some((&fractional_clip, fractional_clip_bounds)),
            raster::FilterMethod::Nearest,
        );
    }

    #[test]
    fn scaled_nearest_predicate_rejects_unsafe_conditions() {
        let source_values = premultiplied_source(&opaque_source(2, 2));
        let source = tiny_skia::PixmapRef::from_bytes(
            bytemuck::cast_slice(&source_values),
            2,
            2,
        )
        .unwrap();
        let transforms = [
            tiny_skia::Transform::identity(),
            tiny_skia::Transform::from_scale(0.0, 1.0),
            tiny_skia::Transform::from_scale(-1.0, 1.0),
            tiny_skia::Transform::from_scale(20_000.0, 1.0),
            tiny_skia::Transform::from_translate(f32::NAN, 0.0),
            tiny_skia::Transform::from_skew(0.1, 0.0),
            tiny_skia::Transform::from_rotate(10.0),
        ];

        for transform in transforms {
            let mut pixels = destination(5, 5);
            let mut target = tiny_skia::PixmapMut::from_bytes(
                bytemuck::cast_slice_mut(&mut pixels),
                5,
                5,
            )
            .unwrap();

            assert!(!try_scale_nearest_opaque(
                source,
                &mut target,
                0,
                0,
                transform,
                None,
                Rectangle::INFINITE,
            ));
        }

        let fractional_bounds =
            Rectangle::new(Point::new(1.25, 1.0), Size::new(2.0, 2.0));
        let fractional_mask = reference_mask(5, 5, fractional_bounds);
        let wrong_size_mask = tiny_skia::Mask::new(4, 4).unwrap();
        let scale = tiny_skia::Transform::from_scale(2.0, 2.0);

        for mask in [&fractional_mask, &wrong_size_mask] {
            let mut pixels = destination(5, 5);
            let mut target = tiny_skia::PixmapMut::from_bytes(
                bytemuck::cast_slice_mut(&mut pixels),
                5,
                5,
            )
            .unwrap();

            assert!(!try_scale_nearest_opaque(
                source,
                &mut target,
                0,
                0,
                scale,
                Some(mask),
                fractional_bounds,
            ));
        }

        let mut pixels = destination(5, 5);
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut pixels),
            5,
            5,
        )
        .unwrap();
        assert!(!try_scale_nearest_opaque(
            source,
            &mut target,
            EXACT_RASTER_COORD_LIMIT as i32,
            0,
            scale,
            None,
            Rectangle::INFINITE,
        ));

        let mut pixels = destination(MAX_DRAW_TILER_DIMENSION + 1, 1);
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut pixels),
            MAX_DRAW_TILER_DIMENSION + 1,
            1,
        )
        .unwrap();
        assert!(!try_scale_nearest_opaque(
            source,
            &mut target,
            0,
            0,
            scale,
            None,
            Rectangle::INFINITE,
        ));
    }

    #[test]
    fn fast_copy_predicate_rejects_inexact_conditions() {
        let source = premultiplied_source(&opaque_source(2, 2));
        let source = tiny_skia::PixmapRef::from_bytes(
            bytemuck::cast_slice(&source),
            2,
            2,
        )
        .unwrap();
        let transforms = [
            tiny_skia::Transform::from_scale(0.0, 1.0),
            tiny_skia::Transform::from_scale(-1.0, 1.0),
            tiny_skia::Transform::from_scale(1.01, 1.0),
            tiny_skia::Transform::from_translate(0.5, 0.0),
            tiny_skia::Transform::from_translate(f32::NAN, 0.0),
            tiny_skia::Transform::from_translate(
                EXACT_RASTER_COORD_LIMIT + 1.0,
                0.0,
            ),
            tiny_skia::Transform::from_skew(0.1, 0.0),
            tiny_skia::Transform::from_rotate(10.0),
        ];

        for transform in transforms {
            let mut pixels = destination(5, 5);
            let mut target = tiny_skia::PixmapMut::from_bytes(
                bytemuck::cast_slice_mut(&mut pixels),
                5,
                5,
            )
            .unwrap();

            assert!(!try_copy_opaque(
                source,
                &mut target,
                0.0,
                0.0,
                transform,
                None,
                Rectangle::INFINITE,
            ));
        }

        for (x, y) in [
            (-0.5, 0.0),
            (0.5, 0.0),
            (0.0, -0.5),
            (0.0, 0.5),
            (EXACT_RASTER_COORD_LIMIT + 1.0, 0.0),
            (0.0, -(EXACT_RASTER_COORD_LIMIT + 1.0)),
        ] {
            let mut pixels = destination(5, 5);
            let mut target = tiny_skia::PixmapMut::from_bytes(
                bytemuck::cast_slice_mut(&mut pixels),
                5,
                5,
            )
            .unwrap();

            assert!(!try_copy_opaque(
                source,
                &mut target,
                x,
                y,
                tiny_skia::Transform::identity(),
                None,
                Rectangle::INFINITE,
            ));
        }

        for (x, y) in [
            (-EXACT_RASTER_COORD_LIMIT, 0.0),
            (EXACT_RASTER_COORD_LIMIT - 2.0, 0.0),
            (0.0, -EXACT_RASTER_COORD_LIMIT),
            (0.0, EXACT_RASTER_COORD_LIMIT - 2.0),
        ] {
            let before = destination(5, 5);
            let mut pixels = before.clone();
            let mut target = tiny_skia::PixmapMut::from_bytes(
                bytemuck::cast_slice_mut(&mut pixels),
                5,
                5,
            )
            .unwrap();

            assert!(try_copy_opaque(
                source,
                &mut target,
                x,
                y,
                tiny_skia::Transform::identity(),
                None,
                Rectangle::INFINITE,
            ));
            assert_eq!(pixels, before);
        }

        for (x, transform) in [
            (
                EXACT_RASTER_COORD_LIMIT - 1.0,
                tiny_skia::Transform::identity(),
            ),
            (
                -EXACT_RASTER_COORD_LIMIT,
                tiny_skia::Transform::from_translate(-1.0, 0.0),
            ),
            (
                EXACT_RASTER_COORD_LIMIT,
                tiny_skia::Transform::from_translate(
                    EXACT_RASTER_COORD_LIMIT,
                    0.0,
                ),
            ),
        ] {
            let mut pixels = destination(5, 5);
            let mut target = tiny_skia::PixmapMut::from_bytes(
                bytemuck::cast_slice_mut(&mut pixels),
                5,
                5,
            )
            .unwrap();

            assert!(!try_copy_opaque(
                source,
                &mut target,
                x,
                0.0,
                transform,
                None,
                Rectangle::INFINITE,
            ));
        }

        let fractional_bounds =
            Rectangle::new(Point::new(1.25, 1.0), Size::new(2.0, 2.0));
        let fractional_mask = reference_mask(5, 5, fractional_bounds);
        let mut pixels = destination(5, 5);
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut pixels),
            5,
            5,
        )
        .unwrap();
        assert!(!try_copy_opaque(
            source,
            &mut target,
            0.0,
            0.0,
            tiny_skia::Transform::identity(),
            Some(&fractional_mask),
            fractional_bounds,
        ));

        let wrong_size_mask = tiny_skia::Mask::new(4, 4).unwrap();
        let mut pixels = destination(5, 5);
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut pixels),
            5,
            5,
        )
        .unwrap();
        assert!(!try_copy_opaque(
            source,
            &mut target,
            0.0,
            0.0,
            tiny_skia::Transform::identity(),
            Some(&wrong_size_mask),
            fractional_bounds,
        ));
    }

    fn run_pipeline(
        source_width: u32,
        source_height: u32,
        source: &[u8],
        destination_width: u32,
        destination_height: u32,
        bounds: Rectangle,
        opacity: f32,
        transform: tiny_skia::Transform,
        clip: Option<(&tiny_skia::Mask, Rectangle)>,
        filter_method: raster::FilterMethod,
        snap: bool,
    ) -> Vec<u8> {
        let handle = image::Handle::from_rgba(
            source_width,
            source_height,
            source.to_vec(),
        );
        let mut pipeline = Pipeline::new();
        let mut pixels = destination(destination_width, destination_height);
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut pixels),
            destination_width,
            destination_height,
        )
        .unwrap();

        let image = raster::Image::new(handle)
            .filter_method(filter_method)
            .opacity(opacity)
            .snap(snap);
        pipeline.draw(
            &image,
            bounds,
            &mut target,
            transform,
            clip.map(|(mask, _)| mask),
            clip.map(|(_, bounds)| bounds)
                .unwrap_or(Rectangle::INFINITE),
        );

        pixels
    }

    fn snapped_reference_draw(
        source: &[u8],
        source_width: u32,
        source_height: u32,
        destination_width: u32,
        destination_height: u32,
        bounds: (i32, i32, i32, i32),
        clip: Option<(i32, i32, i32, i32)>,
    ) -> Vec<u8> {
        let (left, top, right, bottom) = bounds;
        let mut pixels = destination(destination_width, destination_height);
        let source_pixels = premultiplied_source(source);
        let source_bytes: &[u8] = bytemuck::cast_slice(&source_pixels);
        let mut visible_left = left.max(0);
        let mut visible_top = top.max(0);
        let mut visible_right = right.min(destination_width as i32);
        let mut visible_bottom = bottom.min(destination_height as i32);

        if let Some((clip_left, clip_top, clip_right, clip_bottom)) = clip {
            visible_left = visible_left.max(clip_left);
            visible_top = visible_top.max(clip_top);
            visible_right = visible_right.min(clip_right);
            visible_bottom = visible_bottom.min(clip_bottom);
        }

        let target_width = f64::from(right - left);
        let target_height = f64::from(bottom - top);

        for y in visible_top..visible_bottom {
            let source_y = (((f64::from(y) + 0.5 - f64::from(top))
                * f64::from(source_height)
                / target_height)
                .floor() as usize)
                .min(source_height as usize - 1);

            for x in visible_left..visible_right {
                let source_x = (((f64::from(x) + 0.5 - f64::from(left))
                    * f64::from(source_width)
                    / target_width)
                    .floor() as usize)
                    .min(source_width as usize - 1);
                let source_start =
                    (source_y * source_width as usize + source_x) * 4;
                let destination_start =
                    (y as usize * destination_width as usize + x as usize) * 4;
                pixels[destination_start..destination_start + 4]
                    .copy_from_slice(
                        &source_bytes[source_start..source_start + 4],
                    );
            }
        }

        pixels
    }

    fn assert_snap_fallback_matches(
        source_width: u32,
        source_height: u32,
        source: &[u8],
        destination_width: u32,
        destination_height: u32,
        bounds: Rectangle,
        opacity: f32,
        transform: tiny_skia::Transform,
        clip: Option<(&tiny_skia::Mask, Rectangle)>,
        filter_method: raster::FilterMethod,
    ) {
        let generic = run_pipeline(
            source_width,
            source_height,
            source,
            destination_width,
            destination_height,
            bounds,
            opacity,
            transform,
            clip,
            filter_method,
            false,
        );
        let snapped = run_pipeline(
            source_width,
            source_height,
            source,
            destination_width,
            destination_height,
            bounds,
            opacity,
            transform,
            clip,
            filter_method,
            true,
        );

        assert_eq!(snapped, generic);
    }

    #[test]
    fn snapped_nearest_matches_half_open_oracle_across_dpi_and_scales() {
        let source_width = 13;
        let source_height = 9;
        let source = opaque_source(source_width, source_height);
        let destination_width = 22;
        let destination_height = 16;
        let cases = [
            ((-3, -2, 4, 3), (1, 0, 4, 2)),
            ((2, -3, 9, 2), (3, 0, 6, 2)),
            ((1, 1, 18, 12), (3, 2, 22, 16)),
            ((-2, -1, 11, 8), (0, 0, 22, 16)),
        ];

        for dpi in [1.0_f32, 2.0_f32] {
            for (bounds, clip) in cases {
                let (left, top, right, bottom) = bounds;
                let logical = Rectangle::new(
                    Point::new(left as f32 / dpi, top as f32 / dpi),
                    Size::new(
                        (right - left) as f32 / dpi,
                        (bottom - top) as f32 / dpi,
                    ),
                );
                let clip_bounds = Rectangle::new(
                    Point::new(clip.0 as f32, clip.1 as f32),
                    Size::new(
                        (clip.2 - clip.0) as f32,
                        (clip.3 - clip.1) as f32,
                    ),
                );
                let clip_mask = reference_mask(
                    destination_width,
                    destination_height,
                    clip_bounds,
                );
                let expected = snapped_reference_draw(
                    &source,
                    source_width,
                    source_height,
                    destination_width,
                    destination_height,
                    bounds,
                    Some(clip),
                );
                let actual = run_pipeline(
                    source_width,
                    source_height,
                    &source,
                    destination_width,
                    destination_height,
                    logical,
                    1.0,
                    tiny_skia::Transform::from_scale(dpi, dpi),
                    Some((&clip_mask, clip_bounds)),
                    raster::FilterMethod::Nearest,
                    true,
                );

                assert_eq!(
                    actual, expected,
                    "snapped draw mismatch at {dpi}x for {bounds:?}"
                );
            }
        }
    }

    #[test]
    fn snapped_nearest_samples_real_preview_scales_at_pixel_centers() {
        let source = coordinate_source(256, 256);

        let scaled_1p37 = run_pipeline(
            256,
            256,
            &source,
            1035,
            462,
            Rectangle::new(Point::new(684.0, 111.0), Size::new(351.0, 351.0)),
            1.0,
            tiny_skia::Transform::identity(),
            None,
            raster::FilterMethod::Nearest,
            true,
        );
        assert_eq!(
            pixel_at(&scaled_1p37, 1035, 859, 125),
            coordinate_source_pixel(128, 10)
        );
        assert_eq!(
            pixel_at(&scaled_1p37, 1035, 721, 286),
            coordinate_source_pixel(27, 128)
        );

        let scaled_1p17 = run_pipeline(
            256,
            256,
            &source,
            684,
            762,
            Rectangle::new(Point::new(384.0, 462.0), Size::new(300.0, 300.0)),
            1.0,
            tiny_skia::Transform::identity(),
            None,
            raster::FilterMethod::Nearest,
            true,
        );
        assert_eq!(
            pixel_at(&scaled_1p17, 684, 666, 649),
            coordinate_source_pixel(241, 160)
        );
    }

    #[test]
    fn snapped_nearest_clipping_keeps_original_target_origin() {
        let source = coordinate_source(256, 256);
        let destination_width = 900;
        let destination_height = 300;
        let clip_bounds =
            Rectangle::new(Point::new(700.0, 115.0), Size::new(200.0, 185.0));
        let clip_mask =
            reference_mask(destination_width, destination_height, clip_bounds);
        let actual = run_pipeline(
            256,
            256,
            &source,
            destination_width,
            destination_height,
            Rectangle::new(Point::new(684.0, 111.0), Size::new(351.0, 351.0)),
            1.0,
            tiny_skia::Transform::identity(),
            Some((&clip_mask, clip_bounds)),
            raster::FilterMethod::Nearest,
            true,
        );

        assert_eq!(
            pixel_at(&actual, destination_width, 859, 125),
            coordinate_source_pixel(128, 10)
        );
        assert_eq!(
            pixel_at(&actual, destination_width, 721, 286),
            coordinate_source_pixel(27, 128)
        );
    }

    #[test]
    fn snapped_nearest_eliminates_real_two_row_preview_overlap_in_any_order() {
        let destination_width = 904;
        let destination_height = 820;
        let background = [10_u8, 20, 30, 255];
        let clip_bounds =
            Rectangle::new(Point::new(232.0, 52.0), Size::new(672.0, 768.0));
        let physical_bounds = [(44.0_f32, -178.0_f32), (44.0, 142.0)];

        let render = |dpi: f32, snap: bool, reverse: bool| {
            let images = [
                image::Handle::from_rgba(
                    256,
                    256,
                    [255_u8, 0, 0, 255].repeat(256 * 256),
                ),
                image::Handle::from_rgba(
                    256,
                    256,
                    [0_u8, 0, 255, 255].repeat(256 * 256),
                ),
            ]
            .map(|handle| {
                raster::Image::new(handle)
                    .filter_method(raster::FilterMethod::Nearest)
                    .snap(snap)
            });
            let clip_mask = reference_mask(
                destination_width,
                destination_height,
                clip_bounds,
            );
            let mut pixels = background
                .repeat((destination_width * destination_height) as usize);
            let mut target = tiny_skia::PixmapMut::from_bytes(
                bytemuck::cast_slice_mut(&mut pixels),
                destination_width,
                destination_height,
            )
            .unwrap();
            let mut pipeline = Pipeline::new();
            let order = if reverse { [1, 0] } else { [0, 1] };
            let transform = tiny_skia::Transform::from_scale(dpi, dpi);

            for index in order {
                let (x, y) = physical_bounds[index];
                let bounds = Rectangle::new(
                    Point::new(x / dpi, y / dpi),
                    Size::new(320.0 / dpi, 320.0 / dpi),
                );

                pipeline.draw(
                    &images[index],
                    bounds,
                    &mut target,
                    transform,
                    Some(&clip_mask),
                    clip_bounds,
                );
            }

            pixels
        };

        for dpi in [1.0_f32, 2.0_f32] {
            let legacy_forward = render(dpi, false, false);
            let legacy_reverse = render(dpi, false, true);
            let mut changed = Vec::new();

            for y in 0..destination_height {
                for x in 0..destination_width {
                    let offset = ((y * destination_width + x) * 4) as usize;
                    if legacy_forward[offset..offset + 4]
                        != legacy_reverse[offset..offset + 4]
                    {
                        changed.push((x, y));
                    }
                }
            }

            assert_eq!(changed.len(), 264);
            assert!(changed.iter().all(|&(x, y)| {
                (232..364).contains(&x) && (141..143).contains(&y)
            }));

            let forward = render(dpi, true, false);
            let reverse = render(dpi, true, true);
            assert_eq!(forward, reverse);

            let pixel = |x: u32, y: u32| {
                let offset = ((y * destination_width + x) * 4) as usize;
                &forward[offset..offset + 4]
            };
            assert_eq!(pixel(300, 51), background);
            assert_eq!(pixel(300, 52), pixel(300, 140));
            assert_eq!(pixel(300, 141), pixel(300, 140));
            assert_eq!(pixel(300, 142), pixel(300, 461));
            assert_ne!(pixel(300, 141), pixel(300, 142));
            assert_eq!(pixel(300, 462), background);
            assert_eq!(pixel(231, 100), background);
            assert_eq!(pixel(232, 100), pixel(300, 100));
            assert_eq!(pixel(363, 100), pixel(300, 100));
            assert_eq!(pixel(364, 100), background);
        }
    }

    #[test]
    fn snapped_edges_round_shared_boundaries_and_collapse_empty_tiles() {
        let identity = tiny_skia::Transform::identity();
        let bounds = |x, y, width, height| {
            Rectangle::new(Point::new(x, y), Size::new(width, height))
        };

        assert_eq!(
            snapped_device_bounds(bounds(0.49, -1.5, 1.02, 2.0), identity),
            Some((0, -2, 2, 1))
        );
        assert_eq!(
            snapped_device_bounds(bounds(-0.51, 0.49, 1.02, 0.02), identity),
            Some((-1, 0, 1, 1))
        );
        assert_eq!(
            snapped_device_bounds(bounds(-2.5, -1.5, 4.0, 2.0), identity),
            Some((-3, -2, 2, 1))
        );
        assert_eq!(snapped_device_edge(-0.5), Some(-1));
        assert_eq!(snapped_device_edge(0.49), Some(0));
        assert_eq!(snapped_device_edge(0.5), Some(1));
        assert_eq!(
            snapped_device_bounds(
                bounds(0.0, 0.0, 2.0, 2.0),
                tiny_skia::Transform::from_rotate(10.0),
            ),
            None
        );
        assert_eq!(
            snapped_device_bounds(
                bounds(0.0, 0.0, 2.0, 2.0),
                tiny_skia::Transform::from_scale(0.0, 1.0),
            ),
            None
        );
        assert!(snapped_bounds_within_clip(0, 0, 10, 7, Rectangle::INFINITE));
        assert!(snapped_bounds_within_clip(
            0,
            0,
            10,
            7,
            bounds(0.0, 0.0, 12.0, 8.0)
        ));
        assert!(!snapped_bounds_within_clip(
            0,
            0,
            10,
            7,
            bounds(0.0, 0.0, 9.75, 6.75)
        ));

        let background = destination(5, 5);
        let source = opaque_source(2, 2);
        let mut actual = background.clone();
        let mut target = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut actual),
            5,
            5,
        )
        .unwrap();
        let mut pipeline = Pipeline::new();
        let image = raster::Image::new(image::Handle::from_rgba(2, 2, source))
            .filter_method(raster::FilterMethod::Nearest)
            .snap(true);
        pipeline.draw(
            &image,
            bounds(0.6, 0.6, 0.2, 0.2),
            &mut target,
            identity,
            None,
            Rectangle::INFINITE,
        );

        assert_eq!(actual, background);
    }

    #[test]
    fn snapped_nearest_falls_back_for_unsupported_paths_and_extremes() {
        let opaque = opaque_source(5, 4);
        let translucent = translucent_source(5, 4);
        let bounds =
            Rectangle::new(Point::new(1.25, -1.5), Size::new(12.5, 10.0));
        let identity = tiny_skia::Transform::identity();
        let fractional_clip_bounds =
            Rectangle::new(Point::new(1.5, 1.25), Size::new(8.25, 6.5));
        let fractional_clip = reference_mask(24, 20, fractional_clip_bounds);

        assert_snap_fallback_matches(
            5,
            4,
            &opaque,
            24,
            20,
            bounds,
            1.0,
            identity,
            None,
            raster::FilterMethod::Linear,
        );
        assert_snap_fallback_matches(
            5,
            4,
            &opaque,
            24,
            20,
            bounds,
            0.5,
            identity,
            None,
            raster::FilterMethod::Nearest,
        );
        assert_snap_fallback_matches(
            5,
            4,
            &opaque,
            24,
            20,
            bounds,
            1.0,
            tiny_skia::Transform::from_rotate_at(17.0, 2.5, 3.5),
            None,
            raster::FilterMethod::Nearest,
        );
        assert_snap_fallback_matches(
            5,
            4,
            &translucent,
            24,
            20,
            bounds,
            1.0,
            identity,
            None,
            raster::FilterMethod::Nearest,
        );
        assert_snap_fallback_matches(
            5,
            4,
            &opaque,
            24,
            20,
            bounds,
            1.0,
            identity,
            Some((&fractional_clip, fractional_clip_bounds)),
            raster::FilterMethod::Nearest,
        );
        assert_snap_fallback_matches(
            5,
            4,
            &opaque,
            24,
            20,
            Rectangle::new(
                Point::new(EXACT_RASTER_COORD_LIMIT + 1.0, 0.0),
                Size::new(5.0, 4.0),
            ),
            1.0,
            identity,
            None,
            raster::FilterMethod::Nearest,
        );

        let wide_destination = MAX_DRAW_TILER_DIMENSION + 1;
        assert_snap_fallback_matches(
            2,
            2,
            &opaque_source(2, 2),
            wide_destination,
            1,
            Rectangle::new(Point::new(1.0, 0.0), Size::new(4.0, 1.0)),
            1.0,
            identity,
            None,
            raster::FilterMethod::Nearest,
        );
    }
}
