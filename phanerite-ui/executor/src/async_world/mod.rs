//! Asynchronous access to the ECS World through owned commands.
//!
//! Obtain [`AsyncCommands`] from [`crate::context::AsyncWorld::commands`] and move
//! it into a task spawned on [`crate::context::BackgroundExecutor`]. Commands use
//! an unbounded channel; they do not borrow the World across threads.
//!
//! Awaiting a command method sends the operation. Awaiting the returned
//! [`CommandOutput::recv`] waits for application and yields `Result<Box<O>, _>`.
//! Dropping the output does not cancel the command. Sending after the command
//! channel closes panics; an unapplied command that is dropped closes its output.
//! Never synchronously wait for a result on the World thread, which must apply it.
//!
//! Use [`AsyncCommands::with_commands`] for native entity builders or related
//! operations. Its closure and result must be `Send + 'static`; return owned
//! entity IDs rather than builders or values borrowing the World.

mod dispatcher;
pub use dispatcher::{EventSource, StreamScheduler, WorldEvent};

mod command;
pub use command::{AsyncCommands, CommandOutput};

pub(crate) mod world;
