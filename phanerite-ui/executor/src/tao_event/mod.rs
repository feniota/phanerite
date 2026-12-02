//! Typed routing of Taao/Tao events, exposed through the public `event` module.
//!
//! Register synchronous Bevy observers with `Commands::add_observer` and
//! `On<window::MouseInput>`, `On<window::Resized>`, or `On<device::MouseMotion>`.
//! The scheduler triggers only the corresponding typed event in the ECS World;
//! it does not dispatch the original `taao::event::EventKind`.
//! Manually triggered events are not routed again.

pub mod device;
pub mod lifecycle;
pub mod window;

mod routing;
pub(crate) use routing::route;
