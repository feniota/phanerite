use crate::async_world::command::{AsyncCommands, BoxedCommand};
use crate::context::BackgroundExecutor;
use async_channel::Receiver;
use bevy_ecs::system::{Res, SystemParam};

/// A system parameter for spawning background tasks with access to ECS commands.
///
/// Use `AsyncWorld` directly in initialization systems or observers. Each call to
/// [`spawn`](Self::spawn) supplies a cloned [`AsyncCommands`] handle to its closure;
/// the task submits owned operations to the World thread instead of borrowing it.
///
/// # Example
///
/// ```no_run
/// use phanerite_executor::context::AsyncWorld;
///
/// fn init(world: AsyncWorld) {
///     world
///         .spawn(async |mut commands| {
///             let entity = commands
///                 .spawn_empty()
///                 .await
///                 .recv()
///                 .await
///                 .expect("World stopped before entity creation");
///             println!("Created entity {entity:?}");
///         })
///         .detach();
/// }
/// ```
#[derive(SystemParam)]
pub struct AsyncWorld<'w> {
    commands: Res<'w, AsyncCommands>,
    executor: Res<'w, BackgroundExecutor>,
}

pub struct CommandReceiver {
    pub(crate) rx: Receiver<BoxedCommand>,
}

pub fn async_world() -> (AsyncCommands, CommandReceiver) {
    let (tx, rx) = async_channel::unbounded();
    (AsyncCommands { tx }, CommandReceiver { rx })
}

impl AsyncWorld<'_> {
    /// Creates a future with a cloned command handle and spawns it on the background executor.
    ///
    /// The closure runs immediately on the calling thread to construct the future;
    /// the future runs on the executor and must be `Send + 'static`, as must its output.
    /// Await the returned task to obtain its output, or call `detach()` to let it
    /// continue independently. Dropping the task without detaching cancels it.
    /// Application shutdown does not guarantee detached tasks will finish.
    pub fn spawn<F, Fut, O>(&self, future: F) -> async_executor::Task<O>
    where
        F: FnOnce(AsyncCommands) -> Fut,
        Fut: Future<Output = O> + Send + 'static,
        O: Send + 'static,
    {
        let command = self.commands.clone();
        self.executor.spawn(future(command))
    }
}
