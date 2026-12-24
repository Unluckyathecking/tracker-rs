//! Learning when the graphics have drawn a picture.

use crate::ui::WhenDrawn;
use eframe::CreationContext;
use eframe::egui::{PaintCallback, Painter, Rect, Vec2};
use eframe::egui_glow::CallbackFn;
use std::sync::Arc;

/// The way for the graphics that opened the window.
pub fn by(cc: &CreationContext<'_>) -> WhenDrawn {
    #[cfg(windows)]
    if cc.wgpu_render_state.is_some() {
        return by_directx;
    }
    let _ = cc;
    by_opengl
}

/// Whether the processor has to do the work of the graphics.
pub fn is_slow(cc: &CreationContext<'_>) -> bool {
    #[cfg(windows)]
    if let Some(state) = &cc.wgpu_render_state {
        return state.adapter.get_info().device_type == wgpu::DeviceType::Cpu;
    }
    let _ = cc;
    false
}

/// OpenGL returns from drawing before it is done. Reading one pixel waits for all of
/// it.
fn by_opengl(painter: &Painter, done: Box<dyn Fn() + Send + Sync>) {
    let read = CallbackFn::new(move |_, painter| {
        painter.read_screen_rgba([1, 1]);
        done();
    });
    painter.add(PaintCallback {
        rect: corner(painter),
        callback: Arc::new(read),
    });
}

/// Somewhere inside the window, or the callback is left out.
fn corner(painter: &Painter) -> Rect {
    Rect::from_min_size(painter.clip_rect().min, Vec2::splat(1.0))
}

/// DirectX says when it is done, if it is asked now and then.
#[cfg(windows)]
fn by_directx(painter: &Painter, done: Box<dyn Fn() + Send + Sync>) {
    use eframe::egui::PaintCallbackInfo;
    use eframe::egui_wgpu::{Callback, CallbackResources, CallbackTrait, ScreenDescriptor};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    /// Longer than any picture takes. One that is left out is never done.
    const TRIES: u32 = 1000;

    struct Ask(Arc<dyn Fn() + Send + Sync>);

    impl CallbackTrait for Ask {
        fn prepare(
            &self,
            device: &wgpu::Device,
            _: &wgpu::Queue,
            _: &ScreenDescriptor,
            encoder: &mut wgpu::CommandEncoder,
            _: &mut CallbackResources,
        ) -> Vec<wgpu::CommandBuffer> {
            let is_done = Arc::new(AtomicBool::new(false));
            let (device, done, told) = (device.clone(), Arc::clone(&self.0), Arc::clone(&is_done));
            encoder.on_submitted_work_done(move || {
                done();
                told.store(true, Ordering::Relaxed);
            });
            std::thread::spawn(move || {
                // Waiting inside wgpu would hold up the next picture.
                for _ in 0..TRIES {
                    std::thread::sleep(Duration::from_millis(10));
                    if device.poll(wgpu::PollType::Poll).is_err() || is_done.load(Ordering::Relaxed)
                    {
                        break;
                    }
                }
            });
            Vec::new()
        }

        fn paint(
            &self,
            _: PaintCallbackInfo,
            _: &mut wgpu::RenderPass<'static>,
            _: &CallbackResources,
        ) {
        }
    }

    let ask = Ask(Arc::from(done));
    painter.add(Callback::new_paint_callback(corner(painter), ask));
}
