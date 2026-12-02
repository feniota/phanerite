//! Persistent custom drawing stored separately from window and GPU components.

use bevy_ecs::component::Component;
use wgpu::{CommandEncoder, Device, Queue, SurfaceConfiguration, TextureView};

/// Custom drawing resources attached to the same entity as `WindowRender`.
///
/// Removing this component leaves a window that only clears its background.
/// Insert a new component to replace its content, then request a redraw. The new
/// content is configured before its first frame using that renderer's GPU state.
#[derive(Component)]
pub struct RenderContent {
    content: Box<dyn RenderContentImpl>,
    needs_configure: bool,
}

impl RenderContent {
    /// Wraps resources created for the target renderer's device and surface format.
    /// GPU resources cannot be moved between unrelated renderer devices.
    pub fn new(content: impl RenderContentImpl) -> Self {
        Self::from_boxed(Box::new(content))
    }

    pub(crate) fn from_boxed(content: Box<dyn RenderContentImpl>) -> Self {
        Self {
            content,
            needs_configure: true,
        }
    }

    pub(crate) fn configure(
        &mut self,
        device: &Device,
        queue: &Queue,
        config: &SurfaceConfiguration,
    ) {
        self.content.configure(device, queue, config);
        self.needs_configure = false;
    }

    pub(crate) fn configure_if_needed(
        &mut self,
        device: &Device,
        queue: &Queue,
        config: &SurfaceConfiguration,
    ) {
        if self.needs_configure {
            self.configure(device, queue, config);
        }
    }

    pub(crate) fn render(
        &mut self,
        device: &Device,
        queue: &Queue,
        target: &TextureView,
        encoder: &mut CommandEncoder,
    ) {
        self.content.render(device, queue, target, encoder);
    }
}

/// Persistent drawing resources used by a [`RenderContent`] component.
///
/// The frame driver clears the target before invoking `render`. Additional passes
/// should use `LoadOp::Load` to preserve the background. The driver handles
/// command submission and presentation after custom drawing finishes.
pub trait RenderContentImpl: Send + Sync + 'static {
    /// Updates resources before the first frame and after surface reconfiguration.
    fn configure(&mut self, _device: &Device, _queue: &Queue, _config: &SurfaceConfiguration) {}

    /// Adds drawing commands to the current frame without submitting them.
    fn render(
        &mut self,
        device: &Device,
        queue: &Queue,
        target: &TextureView,
        encoder: &mut CommandEncoder,
    );
}

/// Creates drawing resources after the device and initial surface format are known.
pub type RenderContentFactory = Box<
    dyn FnOnce(&Device, &Queue, &SurfaceConfiguration) -> Box<dyn RenderContentImpl>
        + Send
        + 'static,
>;
