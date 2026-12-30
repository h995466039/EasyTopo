use crate::core::{Color, Rectangle, Size};
use crate::graphics::compositor::{self, Information};
use crate::graphics::damage;
use crate::graphics::error::{self, Error};
use crate::graphics::{self, Shell, Viewport};
use crate::timing;
use crate::{Layer, Renderer, Settings};

use std::collections::VecDeque;
use std::num::NonZeroU32;
use std::time::{Duration, Instant};

pub struct Compositor {
    context: softbuffer::Context<Box<dyn compositor::Display>>,
    settings: Settings,
}

pub struct Surface {
    window: softbuffer::Surface<
        Box<dyn compositor::Display>,
        Box<dyn compositor::Window>,
    >,
    clip_mask: tiny_skia::Mask,
    layer_stack: VecDeque<Vec<Layer>>,
    background_color: Color,
    max_age: u8,
}

impl crate::graphics::Compositor for Compositor {
    type Renderer = Renderer;
    type Surface = Surface;

    async fn with_backend(
        settings: graphics::Settings,
        display: impl compositor::Display,
        _compatible_window: impl compositor::Window,
        _shell: Shell,
        backend: Option<&str>,
    ) -> Result<Self, Error> {
        match backend {
            None | Some("tiny-skia") | Some("tiny_skia") => {
                Ok(new(settings.into(), display))
            }
            Some(backend) => Err(Error::GraphicsAdapterNotFound {
                backend: "tiny-skia",
                reason: error::Reason::DidNotMatch {
                    preferred_backend: backend.to_owned(),
                },
            }),
        }
    }

    fn create_renderer(&self) -> Self::Renderer {
        Renderer::new(
            self.settings.default_font,
            self.settings.default_text_size,
        )
    }

    fn create_surface<W: compositor::Window + Clone>(
        &mut self,
        window: W,
        width: u32,
        height: u32,
    ) -> Self::Surface {
        let window = softbuffer::Surface::new(
            &self.context,
            Box::new(window.clone()) as _,
        )
        .expect("Create softbuffer surface for window");

        let mut surface = Surface {
            window,
            clip_mask: tiny_skia::Mask::new(1, 1).expect("Create clip mask"),
            layer_stack: VecDeque::new(),
            background_color: Color::BLACK,
            max_age: 0,
        };

        if width > 0 && height > 0 {
            self.configure_surface(&mut surface, width, height);
        }

        surface
    }

    fn configure_surface(
        &mut self,
        surface: &mut Self::Surface,
        width: u32,
        height: u32,
    ) {
        surface
            .window
            .resize(
                NonZeroU32::new(width).expect("Non-zero width"),
                NonZeroU32::new(height).expect("Non-zero height"),
            )
            .expect("Resize surface");

        surface.clip_mask =
            tiny_skia::Mask::new(width, height).expect("Create clip mask");
        surface.layer_stack.clear();
    }

    fn information(&self) -> Information {
        Information {
            adapter: String::from("CPU"),
            backend: String::from("tiny-skia"),
        }
    }

    fn present(
        &mut self,
        renderer: &mut Self::Renderer,
        surface: &mut Self::Surface,
        viewport: &Viewport,
        background_color: Color,
        on_pre_present: impl FnOnce(),
    ) -> Result<(), compositor::SurfaceError> {
        present(
            renderer,
            surface,
            viewport,
            background_color,
            on_pre_present,
        )
    }

    fn screenshot(
        &mut self,
        renderer: &mut Self::Renderer,
        viewport: &Viewport,
        background_color: Color,
    ) -> Vec<u8> {
        screenshot(renderer, viewport, background_color)
    }
}

pub fn new(
    settings: Settings,
    display: impl compositor::Display,
) -> Compositor {
    #[allow(unsafe_code)]
    let context = softbuffer::Context::new(Box::new(display) as _)
        .expect("Create softbuffer context");

    Compositor { context, settings }
}

pub fn present(
    renderer: &mut Renderer,
    surface: &mut Surface,
    viewport: &Viewport,
    background_color: Color,
    on_pre_present: impl FnOnce(),
) -> Result<(), compositor::SurfaceError> {
    let physical_size = viewport.physical_size();
    let mut present_record =
        timing::begin_present_frame(physical_size.width, physical_size.height);

    let acquire_started_at = timing::start();
    let buffer = surface.window.buffer_mut();
    timing::finish(timing::Stage::BufferAcquire, acquire_started_at);
    if let Some(record) = present_record.as_mut() {
        record.buffer_acquire_finished();
    }
    let mut buffer = match buffer {
        Ok(buffer) => buffer,
        Err(_) => {
            if let Some(record) = present_record {
                timing::finish_present_frame(
                    record,
                    timing::PresentProbeCompletion {
                        completed_at: Instant::now(),
                        pre_present: Duration::ZERO,
                        buffer_present: Duration::ZERO,
                        damage_drawn: false,
                        full_window_composite: false,
                        success: false,
                    },
                );
            }

            return Err(compositor::SurfaceError::Lost);
        }
    };

    let last_layers = {
        let age = buffer.age();

        surface.max_age = surface.max_age.max(age);
        surface.layer_stack.truncate(surface.max_age as usize);

        if age > 0 {
            surface.layer_stack.get(age as usize - 1)
        } else {
            None
        }
    };

    let damage = last_layers
        .and_then(|last_layers| {
            (surface.background_color == background_color).then(|| {
                damage::diff(
                    last_layers,
                    renderer.layers(),
                    |layer| vec![layer.bounds],
                    Layer::damage,
                )
            })
        })
        .unwrap_or_else(|| vec![Rectangle::with_size(viewport.logical_size())]);

    let mut damage_drawn = false;
    let mut full_window_composite = false;

    if damage.is_empty() {
        if let Some(last_layers) = last_layers {
            surface.layer_stack.push_front(last_layers.clone());
        }
    } else {
        damage_drawn = true;
        surface.layer_stack.push_front(renderer.layers().to_vec());
        surface.background_color = background_color;

        let damage = damage::group(
            damage,
            Rectangle::with_size(viewport.logical_size()),
        );
        full_window_composite = present_record.is_some()
            && damage_covers_full_window(&damage, viewport.logical_size());

        let mut pixels = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut buffer),
            physical_size.width,
            physical_size.height,
        )
        .expect("Create pixel map");

        renderer.draw(
            &mut pixels,
            &mut surface.clip_mask,
            viewport,
            &damage,
            background_color,
        );

        if let Some(record) = present_record.as_mut() {
            record.composite_finished();
        }
    }

    let present_started_at = timing::start();
    on_pre_present();
    let pre_present_completed_at = present_record.is_some().then(Instant::now);
    let result = buffer.present();

    if let Some(record) = present_record {
        let pre_present_completed_at =
            pre_present_completed_at.expect("record pre-present boundary");
        let completed_at = Instant::now();
        let pre_present = pre_present_completed_at
            .saturating_duration_since(present_started_at);
        let buffer_present =
            completed_at.saturating_duration_since(pre_present_completed_at);

        timing::record(
            timing::Stage::Present,
            completed_at.saturating_duration_since(present_started_at),
        );
        timing::finish_present_frame(
            record,
            timing::PresentProbeCompletion {
                completed_at,
                pre_present,
                buffer_present,
                damage_drawn,
                full_window_composite,
                success: result.is_ok(),
            },
        );
    } else {
        timing::finish(timing::Stage::Present, present_started_at);
    }

    result.map_err(|_| compositor::SurfaceError::Lost)
}

fn damage_covers_full_window(damage: &[Rectangle], window: Size<f32>) -> bool {
    damage.iter().any(|region| {
        region.x <= 0.0
            && region.y <= 0.0
            && region.x + region.width >= window.width
            && region.y + region.height >= window.height
    })
}

pub fn screenshot(
    renderer: &mut Renderer,
    viewport: &Viewport,
    background_color: Color,
) -> Vec<u8> {
    let size = viewport.physical_size();

    let mut offscreen_buffer: Vec<u32> =
        vec![0; size.width as usize * size.height as usize];

    let mut clip_mask = tiny_skia::Mask::new(size.width, size.height)
        .expect("Create clip mask");

    renderer.draw(
        &mut tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut offscreen_buffer),
            size.width,
            size.height,
        )
        .expect("Create offscreen pixel map"),
        &mut clip_mask,
        viewport,
        &[Rectangle::with_size(Size::new(
            size.width as f32,
            size.height as f32,
        ))],
        background_color,
    );

    let conversion_started_at = timing::start();
    let rgba = offscreen_buffer.iter().fold(
        Vec::with_capacity(offscreen_buffer.len() * 4),
        |mut acc, pixel| {
            const A_MASK: u32 = 0xFF_00_00_00;
            const R_MASK: u32 = 0x00_FF_00_00;
            const G_MASK: u32 = 0x00_00_FF_00;
            const B_MASK: u32 = 0x00_00_00_FF;

            let a = ((A_MASK & pixel) >> 24) as u8;
            let r = ((R_MASK & pixel) >> 16) as u8;
            let g = ((G_MASK & pixel) >> 8) as u8;
            let b = (B_MASK & pixel) as u8;

            acc.extend([r, g, b, a]);
            acc
        },
    );
    timing::finish(timing::Stage::FormatConversion, conversion_started_at);

    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_damage_is_not_marked_as_full_window() {
        let window = Size::new(100.0, 80.0);

        assert!(damage_covers_full_window(
            &[Rectangle {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 80.0,
            }],
            window,
        ));
        assert!(!damage_covers_full_window(
            &[Rectangle {
                x: 10.0,
                y: 10.0,
                width: 80.0,
                height: 60.0,
            }],
            window,
        ));
        assert!(!damage_covers_full_window(
            &[
                Rectangle {
                    x: 0.0,
                    y: 0.0,
                    width: 50.0,
                    height: 80.0,
                },
                Rectangle {
                    x: 60.0,
                    y: 0.0,
                    width: 40.0,
                    height: 80.0,
                },
            ],
            window,
        ));
    }
}
