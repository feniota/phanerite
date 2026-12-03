//! GPU lifecycle, frame submission, and pluggable window drawing.

mod content;
mod error;
mod observer;
pub(crate) use observer::{redraw, resized};
mod options;

pub use content::{RenderContent, RenderContentFactory, RenderContentImpl};
pub use error::WindowRenderError;
pub use options::{SurfaceOptions, WindowRenderOptions};

use super::Window;
use bevy_ecs::component::Component;
use taao::tao::{dpi::PhysicalSize, window::Window as TaoWindow};
use wgpu::{
    Adapter, Color, CommandEncoder, CommandEncoderDescriptor, CurrentSurfaceTexture, Device,
    Instance, LoadOp, Operations, Queue, RenderPassColorAttachment, RenderPassDescriptor,
    RequestAdapterOptions, StoreOp, SubmissionIndex, Surface, SurfaceConfiguration, TextureView,
};

/// GPU and surface state attached to the same entity as [`Window`].
///
/// The platform callback runs a shared redraw system. Optional custom drawing
/// lives in a separate [`RenderContent`] component; no per-window registration is
/// needed. Despawning the entity releases all three components.
#[derive(Component)]
pub struct WindowRender {
    pub surface: Surface<'static>,
    pub adapter: Adapter,
    pub device: Device,
    pub queue: Queue,
    pub surface_config: SurfaceConfiguration,
    pub surface_options: SurfaceOptions,
    pub clear_color: Color,
}

impl WindowRender {
    pub(super) async fn new_with_options(
        window: &Window,
        instance: &Instance,
        options: WindowRenderOptions,
    ) -> Result<(Self, Option<RenderContent>), WindowRenderError> {
        let surface = instance.create_surface(window.window.clone())?;
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                power_preference: options.adapter.power_preference,
                force_fallback_adapter: options.adapter.force_fallback_adapter,
                compatible_surface: Some(&surface),
                apply_limit_buckets: options.adapter.apply_limit_buckets,
            })
            .await?;
        let (device, queue) = adapter.request_device(&options.device).await?;
        let surface_config =
            initial_configuration(&surface, &adapter, &window.window, &options.surface);
        surface.configure(&device, &surface_config);
        let content_factory = options.content;
        let render = Self {
            surface,
            adapter,
            device,
            queue,
            surface_config,
            surface_options: options.surface,
            clear_color: options.clear_color,
        };
        let content = content_factory.map(|factory| {
            RenderContent::from_boxed(factory(
                &render.device,
                &render.queue,
                &render.surface_config,
            ))
        });
        Ok((render, content))
    }

    /// Changes the background color; request a redraw to display it.
    pub fn set_clear_color(&mut self, color: Color) {
        self.clear_color = color;
    }

    /// Encodes drawing without submitting, allowing other drawing in the same frame.
    ///
    /// The encoder and target must belong to this renderer's device. The target
    /// texture must have `TextureUsages::RENDER_ATTACHMENT` usage.
    pub fn encode(
        &self,
        encoder: &mut CommandEncoder,
        target: &TextureView,
        content: Option<&mut RenderContent>,
    ) {
        let color_attachments = [Some(RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(self.clear_color),
                store: StoreOp::Store,
            },
        })];

        let pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("PhaneriteUI window render pass"),
            color_attachments: &color_attachments,
            ..Default::default()
        });
        drop(pass);
        if let Some(content) = content {
            content.configure_if_needed(&self.device, &self.queue, &self.surface_config);
            content.render(&self.device, &self.queue, target, encoder);
        }
    }

    /// Encodes and submits one frame without acquiring or presenting a surface.
    ///
    /// The target must belong to this renderer's device and have render attachment
    /// usage. Returns after submission without waiting for GPU completion.
    pub fn render(
        &self,
        target: &TextureView,
        content: Option<&mut RenderContent>,
    ) -> SubmissionIndex {
        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor {
                label: Some("PhaneriteUI window command encoder"),
            });
        self.encode(&mut encoder, target, content);
        self.queue.submit([encoder.finish()])
    }
}

/// Reconfigures one window's surface and its optional drawing content.
///
/// Zero-sized windows are left unconfigured until they become drawable again.
pub fn configure(window: &Window, render: &mut WindowRender, content: Option<&mut RenderContent>) {
    let size = window.window.inner_size();
    if size.width == 0 || size.height == 0 {
        return;
    }
    let config = &mut render.surface_config;
    let options = &render.surface_options;
    config.usage = options.usage;
    config.color_space = options.color_space;
    config.present_mode = options.present_mode;
    config.view_formats.clone_from(&options.view_formats);
    config.desired_maximum_frame_latency = options.desired_maximum_frame_latency;
    configure_surface(size, render, content);
}

/// Reuses the selected format and options when only the surface size changes.
fn configure_surface(
    size: PhysicalSize<u32>,
    render: &mut WindowRender,
    content: Option<&mut RenderContent>,
) {
    let config = &mut render.surface_config;
    config.width = size.width;
    config.height = size.height;
    render.surface.configure(&render.device, config);
    if let Some(content) = content {
        content.configure(&render.device, &render.queue, config);
    }
}

fn render_frame(
    window: &Window,
    render: &mut WindowRender,
    mut content: Option<&mut RenderContent>,
) {
    let size = window.window.inner_size();
    if size.width == 0 || size.height == 0 {
        return;
    }
    if render.surface_config.width != size.width || render.surface_config.height != size.height {
        configure_surface(size, render, content.as_deref_mut());
    }

    let (frame, suboptimal) = match render.surface.get_current_texture() {
        CurrentSurfaceTexture::Success(frame) => (frame, false),
        CurrentSurfaceTexture::Suboptimal(frame) => (frame, true),
        CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return,
        CurrentSurfaceTexture::Outdated => {
            configure_surface(size, render, content.as_deref_mut());
            window.window.request_redraw();
            return;
        }
        CurrentSurfaceTexture::Lost => {
            tracing::error!(window_id = ?window.window.id(), "render surface lost; recreation required");
            return;
        }
        CurrentSurfaceTexture::Validation => {
            tracing::error!(window_id = ?window.window.id(), "surface frame acquisition failed validation");
            return;
        }
    };
    let view = frame.texture.create_view(&Default::default());
    render.render(&view, content.as_deref_mut());
    drop(view);
    render.queue.present(frame);

    if suboptimal {
        configure_surface(size, render, content);
        window.window.request_redraw();
    }
}

fn initial_configuration(
    surface: &Surface<'_>,
    adapter: &Adapter,
    window: &TaoWindow,
    options: &SurfaceOptions,
) -> SurfaceConfiguration {
    let caps = surface.get_capabilities(adapter);
    let size = window.inner_size();
    SurfaceConfiguration {
        usage: options.usage,
        format: caps.formats[0],
        color_space: options.color_space,
        width: size.width.max(1),
        height: size.height.max(1),
        present_mode: options.present_mode,
        alpha_mode: caps.alpha_modes[0],
        view_formats: options.view_formats.clone(),
        desired_maximum_frame_latency: options.desired_maximum_frame_latency,
    }
}
