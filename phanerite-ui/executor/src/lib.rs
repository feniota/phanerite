//! Application runtime, generic event dispatch, and Tao platform integration.

pub mod app;
pub mod async_world;
pub mod tao_event;
pub(crate) mod utils;
pub mod window;

pub use app::Application;
pub use utils::shutdown::Shutdown;
