//! Asynchronous access to the ECS World through owned commands.
//!
//! Use [`AsyncWorld`] directly as a Bevy system parameter and call
//! [`AsyncWorld::spawn`] to start a background task with an [`AsyncCommands`]
//! handle. Await the returned task or detach it to keep it running. The handle
//! is also a cloneable Resource, accessible through `Res<AsyncCommands>`.
//! Commands use an unbounded channel; they do not borrow the World across threads.
//!
//! Awaiting a command method sends the operation. Awaiting the returned
//! [`CommandOutput::recv`] waits for application and yields `Result<Box<O>, CommandOutputError>`.
//! Dropping the output does not cancel the command. Sending after the command
//! channel closes panics; an unapplied command that is dropped closes its output.
//! Never synchronously wait for a result on the World thread, which must apply it.
//!
//! Use [`AsyncCommands::with_commands`] for native entity builders or related
//! operations. Its closure and result must be `Send + 'static`; return owned
//! entity IDs rather than builders or values borrowing the World.

mod dispatcher;
pub(crate) use dispatcher::EventSource;

mod command;
pub use command::{AsyncCommands, CommandOutput, CommandOutputError};

pub(crate) mod world;
pub use world::AsyncWorld;
