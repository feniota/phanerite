//! Application runtime, Bevy ECS observers, Tao platform input, and wgpu drawing.
//!
//! [`Application`] initializes shared services, runs a Bevy initialization system
//! once, then drives platform events and asynchronous World commands. [`context`]
//! exposes runtime resources, [`async_world`] provides background command handles,
//! [`event`] defines typed notifications, and [`window`] owns windows and renderers.
//!
//! # Create a window
//!
//! The `create_window` example creates a native window and renderer, waits for
//! observer registration before the first redraw, and exits on a close request.
//! Run it from the workspace root with
//! `cargo run -p phanerite-executor --example create_window`.
//!
//! ```no_run
#![doc = include_str!("../examples/create_window.rs")]
#![doc = "```"]

pub mod app;
pub mod async_world;
pub(crate) mod tao_event;
pub(crate) mod utils;
pub mod window;
pub use app::Application;

/// Runtime services available to initialization systems through Bevy `Res<T>`.
///
/// [`AsyncWorld`](crate::context::AsyncWorld) supplies command handles, [`BackgroundExecutor`](crate::context::BackgroundExecutor) runs background
/// tasks, [`GpuInstance`](crate::context::GpuInstance) shares GPU initialization, and [`TaaoSubmitter`](crate::context::TaaoSubmitter) creates
/// native windows on the platform event loop. [`Exit`](crate::context::Exit) is also exported, but
/// `Application` does not insert it as a public World resource; trigger
/// [`crate::event::Shutdown`] to request application exit.
pub mod context {
    pub use crate::app::context::*;
    pub use crate::async_world::world::AsyncWorld;
    pub use crate::utils::Exit;
}

/// Typed platform notifications and the application's [`Shutdown`](crate::event::Shutdown) request.
///
/// Register synchronous Bevy observers with `Commands::add_observer` and `On<E>`.
/// Observers may use `Res`, `ResMut`, `Query`, and `Commands`; do not depend on
/// observer execution order. Move lengthy work to the background executor and
/// submit results through [`crate::async_world::AsyncCommands`].
///
/// Native input triggers only the corresponding typed event. Manually triggering
/// an event does not route it through Tao again, and raw `EventKind` observation
/// is not exposed. Custom events use Bevy's `Event` derive and `Commands::trigger`.
/// Observers are entities and can be removed by despawning their entity IDs.
///
/// Taao 0.1.4 buffers 256 platform events and overwrites the oldest on overflow;
/// slow observers may therefore lose platform input. Platform availability and
/// ordering follow Tao. Unsupported window and device events log warnings, while
/// an uncovered top-level Tao event currently reaches a `todo!()` branch.
///
/// # Example
///
/// ```
/// use bevy_ecs::prelude::*;
/// use phanerite_executor::event::{Shutdown, window::CloseRequested};
///
/// fn init(mut commands: Commands) {
///     commands.add_observer(|_: On<CloseRequested>, mut commands: Commands| {
///         commands.trigger(Shutdown);
///     });
/// }
/// ```
pub mod event {
    pub use crate::tao_event::*;
    pub use crate::utils::Shutdown;
}
