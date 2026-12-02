//! Application runtime, generic event dispatch, and Tao platform integration.

pub mod app;
pub mod async_world;
pub(crate) mod tao_event;
pub(crate) mod utils;
pub mod window;
pub use app::Application;

pub mod context {
    pub use crate::app::context::*;
    pub use crate::async_world::world::AsyncWorld;
    pub use crate::utils::Exit;
}

pub mod event {
    pub use crate::tao_event::*;
    pub use crate::utils::Shutdown;
}
