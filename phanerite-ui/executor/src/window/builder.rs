//! Asynchronous native-window and GPU initialization before ECS insertion.

use super::{Window, WindowRender, WindowRenderOptions};
use crate::async_world::AsyncCommands;
use crate::context::{GpuInstance, TaaoSubmitter};
use bevy_ecs::entity::Entity;
use std::sync::Arc;
use taao::event::Submitter;
use taao::tao::window::WindowBuilder as TaoWindowBuilder;

/// Builder state for a window without GPU rendering.
pub struct WithoutRender;

/// Builds one window entity, optionally including GPU and custom-content components.
pub struct WindowBuilder<R = WithoutRender> {
    window: TaoWindowBuilder,
    render: R,
}

impl Default for WindowBuilder<WithoutRender> {
    fn default() -> Self {
        Self {
            window: TaoWindowBuilder::default().with_title("PhaneriteUI"),
            render: WithoutRender,
        }
    }
}

impl<R> WindowBuilder<R> {
    /// Customizes Tao's native window builder.
    pub fn configure_window_builder<F>(mut self, op: F) -> Self
    where
        F: FnOnce(TaoWindowBuilder) -> TaoWindowBuilder,
    {
        self.window = op(self.window);
        self
    }
}

impl WindowBuilder<WithoutRender> {
    /// Starts a builder for a native window without rendering.
    pub fn new() -> Self {
        Default::default()
    }

    /// Adds GPU rendering with a white background and no custom content.
    pub fn with_default_render(self) -> WindowBuilder<WindowRenderOptions> {
        self.with_render(WindowRenderOptions::default())
    }

    /// Adds GPU rendering and optional custom-content initialization.
    pub fn with_render(self, options: WindowRenderOptions) -> WindowBuilder<WindowRenderOptions> {
        WindowBuilder {
            window: self.window,
            render: options,
        }
    }

    /// Creates the native window and waits for its Window component to be inserted.
    /// Call from an async task, not by blocking the World thread.
    ///
    /// # Panics
    /// Panics if the operating system fails to create the native window.
    pub async fn build(self, commands: &mut AsyncCommands) -> anyhow::Result<Entity> {
        let submitter = commands.cloned_resource::<TaaoSubmitter>().await?;
        let window = submitter
            .submit(|event, _| self.window.build(event))
            .await?
            .expect("OS Error: failed to create window");
        let window = Window {
            window: Arc::new(window),
        };
        Ok(*commands.spawn(window).await.recv().await?)
    }
}

impl WindowBuilder<WindowRenderOptions> {
    /// Initializes the native window, GPU, and optional content outside the World.
    ///
    /// Inserts all components on one entity, waits for insertion to complete, and
    /// requests the first redraw. Submission and GPU initialization errors propagate.
    /// The application already owns the global redraw and resize observers.
    ///
    /// # Panics
    /// Panics if the operating system fails to create the native window.
    pub async fn build(self, commands: &mut AsyncCommands) -> anyhow::Result<Entity> {
        let submitter = commands.cloned_resource::<TaaoSubmitter>().await?;
        let instance = commands.cloned_resource::<GpuInstance>().await?;
        let window = submitter
            .submit(|event, _| self.window.build(event))
            .await?
            .expect("OS Error: failed to create window");
        let window = Window {
            window: Arc::new(window),
        };
        let (render, content) =
            WindowRender::new_with_options(&window, &instance, self.render).await?;
        let native = window.window.clone();
        let entity = commands
            .with_commands(move |commands| {
                let mut entity = commands.spawn((window, render));
                if let Some(content) = content {
                    entity.insert(content);
                }
                entity.id()
            })
            .await
            .recv()
            .await?;
        native.request_redraw();
        Ok(*entity)
    }
}
