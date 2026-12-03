// Debug builds write dhat-heap.json on normal shutdown.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

use bevy_ecs::prelude::*;
use phanerite_executor::Application;
use phanerite_executor::context::AsyncWorld;
use phanerite_executor::event::Shutdown;
use phanerite_executor::event::window::CloseRequested;
use phanerite_executor::window::{RenderContentImpl, Window, WindowRenderOptions};

struct Triangle {
    pipeline: wgpu::RenderPipeline,
    format: wgpu::TextureFormat,
}

impl Triangle {
    fn new(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Triangle shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("triangle.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Triangle pipeline"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(config.format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            format: config.format,
        }
    }
}

impl RenderContentImpl for Triangle {
    fn configure(
        &mut self,
        device: &wgpu::Device,
        _: &wgpu::Queue,
        config: &wgpu::SurfaceConfiguration,
    ) {
        if self.format != config.format {
            *self = Self::new(device, config);
        }
    }

    fn render(
        &mut self,
        _: &wgpu::Device,
        _: &wgpu::Queue,
        target: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        let attachments = [Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })];
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Triangle pass"),
            color_attachments: &attachments,
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.draw(0..3, 0..1);
    }
}

fn init(world: AsyncWorld, mut commands: Commands) {
    commands.add_observer(|_: On<CloseRequested>, mut commands: Commands| {
        commands.trigger(Shutdown);
    });

    let options = WindowRenderOptions::default()
        .with_content(|device, _queue, config| Triangle::new(device, config));
    let builder = Window::builder().with_render(options);

    world
        .spawn(async |mut commands| {
            builder
                .build(&mut commands)
                .await
                .expect("Failed to create window and triangle content");
        })
        .detach();
}

fn main() {
    #[cfg(debug_assertions)]
    let _profiler = dhat::Profiler::new_heap();

    Application::new().run(init).expect("Application failed");
}
