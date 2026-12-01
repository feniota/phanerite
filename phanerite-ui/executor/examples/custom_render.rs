use bevy_ecs::prelude::*;
use phanerite_executor::app::context::{BackgroundExecutor, GpuInstance, TaaoSubmitter};
use phanerite_executor::async_world::AsyncWorld;
use phanerite_executor::tao_event::window;
use phanerite_executor::tao_event::window::CloseRequested;
use phanerite_executor::window::{RenderContent, Window, WindowRender, WindowRenderOptions};
use phanerite_executor::{Application, Shutdown};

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

impl RenderContent for Triangle {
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

fn init(
    world: Res<AsyncWorld>,
    executor: Res<BackgroundExecutor>,
    submitter: Res<TaaoSubmitter>,
    instance: Res<GpuInstance>,
    mut commands: Commands,
) {
    commands.add_observer(|_: On<window::CloseRequested>, mut commands: Commands| {
        commands.trigger(Shutdown);
    });

    let submitter = submitter.submitter.clone();
    let instance = instance.instance.clone();
    let mut commands = world.commands();
    executor
        .executor
        .spawn(async move {
            let window = Window::builder()
                .build(&submitter)
                .await
                .expect("Failed to create window");
            let options = WindowRenderOptions::default()
                .with_content(|device, _queue, config| Triangle::new(device, config));
            let render = WindowRender::new_with_options(&window, &instance, options)
                .await
                .expect("Failed to initialize renderer");
            render.register(&mut commands).await;

            let native_window = window.window.clone();
            // Wait for all preceding registration commands before the first redraw.
            commands
                .add_observer(move |event: On<window::Resized>| {
                    if event.window_id == native_window.id() {
                        native_window.request_redraw();
                    }
                })
                .await
                .recv()
                .await
                .expect("World stopped before registration completed");
            commands
                .add_observer(move |_: On<CloseRequested>, mut cmd: Commands| {
                    cmd.trigger(Shutdown);
                })
                .await;
            window.window.request_redraw();
        })
        .detach();
}

fn main() {
    Application::new().run(init).expect("Application failed");
}
