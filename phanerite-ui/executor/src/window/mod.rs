//! Native windows and their independently owned renderers.

mod builder;
pub mod render;

pub use builder::{WindowBuilder, WithoutRender};
pub use render::{
    RenderContent, RenderContentFactory, RenderContentImpl, SurfaceOptions, WindowRender,
    WindowRenderError, WindowRenderOptions,
};

use bevy_ecs::component::Component;
use std::sync::Arc;
use taao::tao::window::Window as TaoWindow;

/// Native window handle stored on the same entity as its optional renderer and content.
#[derive(Component)]
pub struct Window {
    /// Shared native handle; retaining a clone can keep the OS window alive.
    pub window: Arc<TaoWindow>,
}

impl Window {
    /// Starts a native window builder; opt into rendering with `with_default_render`.
    pub fn builder() -> WindowBuilder<WithoutRender> {
        Default::default()
    }
}
