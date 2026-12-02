//! Commands sent to the world thread with an owned completion result.
//!
//! Mutation methods mirror Bevy 0.20 `Commands`. Their first await sends the
//! operation; `CommandOutput::recv` waits until its deferred commands are applied.
//! Entity builders become owned `Entity` IDs, and chainable methods return `()`.
//! `append` takes ownership of its queue so it can cross the thread boundary.
//! Borrow-based constructors (`new`, `new_from_entities`, `rebound_to`) belong
//! inside `with_commands`; async handles are supplied by `AsyncWorld::spawn`.

use async_channel::{Receiver, RecvError, Sender};
use bevy_ecs::{
    bundle::{Bundle, NoBundleEffect},
    entity::{Entity, EntityNotSpawnedError, InvalidEntityError},
    error::{BevyError, ErrorContext},
    event::Event,
    message::Message,
    observer::IntoObserver,
    query::{QueryData, QueryFilter},
    resource::Resource,
    schedule::ScheduleLabel,
    system::{BoxedSystem, Command, Commands, IntoSystem, SystemId, SystemInput},
    world::{CommandQueue, FromWorld, World},
};
use std::any::Any;
use std::marker::PhantomData;

/// A cloneable Resource for submitting owned operations to the World thread.
///
/// [`super::AsyncWorld::spawn`] passes a handle to each background task. Systems
/// may also clone it from `Res<AsyncCommands>` for use with another executor.
/// Await a command method to submit it, then await [`CommandOutput::recv`] to
/// obtain its result after application.
#[derive(Resource, Clone)]
pub struct AsyncCommands {
    pub(crate) tx: Sender<BoxedCommand>,
}

/// An owned command queue that can be sent to the world thread.
pub struct BoxedCommand {
    queue: CommandQueue,
}

impl Command for BoxedCommand {
    type Out = ();
    fn apply(mut self, world: &mut World) {
        self.queue.apply(world)
    }
}

/// The command was dropped before its completion result was delivered.
///
/// This can happen when the World stops before applying the queued command.
/// The underlying channel error is available through `std::error::Error::source`.
#[derive(Debug, thiserror::Error)]
#[error("World stopped before command completed")]
pub struct CommandOutputError(#[from] RecvError);

/// An operation's result. Dropping this receiver does not cancel the operation.
/// Do not wait for it on the world thread: that thread must apply the command.
pub struct CommandOutput<O: Send + 'static> {
    output: Receiver<Box<dyn Any + Send>>,
    _marker: PhantomData<O>,
}

impl<O: Send + 'static> CommandOutput<O> {
    /// Waits for command application, or returns an error if its result is lost.
    pub async fn recv(self) -> Result<Box<O>, CommandOutputError> {
        let out = self.output.recv().await?;
        Ok(out.downcast().unwrap())
    }
}

fn command<C, O>(command: C) -> (BoxedCommand, CommandOutput<O>)
where
    C: FnOnce(&mut World) -> O + Send + 'static,
    O: Send + 'static,
{
    let (tx, output) = async_channel::bounded(1);
    let mut queue = CommandQueue::default();
    queue.push(move |world: &mut World| {
        let out: Box<dyn Any + Send> = Box::new(command(world));
        let _ = tx.try_send(out);
    });
    (
        BoxedCommand { queue },
        CommandOutput {
            output,
            _marker: PhantomData,
        },
    )
}

impl AsyncCommands {
    pub async fn with_world<O: Send + 'static>(
        &mut self,
        operation: impl FnOnce(&mut World) -> O + Send + 'static,
    ) -> CommandOutput<O> {
        self.submit(move |world| {
            let mut queue = CommandQueue::default();
            let out = operation(world);
            queue.apply(world);
            out
        })
        .await
    }

    pub async fn cloned_resource<R: Resource + Clone>(
        &mut self,
    ) -> Result<Box<R>, CommandOutputError> {
        self.with_world(|world| world.resource::<R>().clone())
            .await
            .recv()
            .await
    }

    /// Returns another handle to the same command channel.
    pub fn reborrow(&mut self) -> Self {
        self.clone()
    }

    async fn submit<O: Send + 'static>(
        &mut self,
        operation: impl FnOnce(&mut World) -> O + Send + 'static,
    ) -> CommandOutput<O> {
        let (cmd, out) = command(operation);
        self.tx
            .send(cmd)
            .await
            .expect("Failed to send command: channel closed.");
        out
    }

    /// Runs a native Commands closure on the world thread, applies its queue,
    /// then returns its owned result. Borrowed entity builders cannot escape.
    pub async fn with_commands<O: Send + 'static>(
        &mut self,
        operation: impl FnOnce(&mut Commands<'_, '_>) -> O + Send + 'static,
    ) -> CommandOutput<O> {
        self.submit(move |world| {
            let mut queue = CommandQueue::default();
            let out = operation(&mut Commands::new(&mut queue, world));
            queue.apply(world);
            out
        })
        .await
    }

    pub async fn append(&mut self, mut other: CommandQueue) -> CommandOutput<()> {
        self.with_commands(move |commands| commands.append(&mut other))
            .await
    }

    pub async fn spawn_empty(&mut self) -> CommandOutput<Entity> {
        self.with_commands(|commands| commands.spawn_empty().id())
            .await
    }

    pub async fn spawn<T: Bundle>(&mut self, bundle: T) -> CommandOutput<Entity> {
        self.with_commands(move |commands| commands.spawn(bundle).id())
            .await
    }

    /// Returns the ID without checking existence, just like Commands::entity.
    /// Use with_commands to perform entity builder operations on the world thread.
    pub async fn entity(&mut self, entity: Entity) -> CommandOutput<Entity> {
        self.with_commands(move |commands| commands.entity(entity).id())
            .await
    }

    /// Checks validity when the operation is executed, not when it is sent.
    pub async fn get_entity(
        &mut self,
        entity: Entity,
    ) -> CommandOutput<Result<Entity, InvalidEntityError>> {
        self.with_commands(move |commands| commands.get_entity(entity).map(|entity| entity.id()))
            .await
    }

    pub async fn get_spawned_entity(
        &mut self,
        entity: Entity,
    ) -> CommandOutput<Result<Entity, EntityNotSpawnedError>> {
        self.with_commands(move |commands| {
            commands
                .get_spawned_entity(entity)
                .map(|entity| entity.id())
        })
        .await
    }

    pub async fn spawn_batch<I>(&mut self, batch: I) -> CommandOutput<()>
    where
        I: IntoIterator + Send + Sync + 'static,
        I::Item: Bundle<Effect: NoBundleEffect>,
    {
        self.with_commands(move |commands| commands.spawn_batch(batch))
            .await
    }

    pub async fn despawn_all<F: QueryFilter>(&mut self) -> CommandOutput<()> {
        self.with_commands(|commands| commands.despawn_all::<F>())
            .await
    }

    pub async fn despawn_all_where<D: QueryData, F: QueryFilter>(
        &mut self,
        cond: impl FnMut(D::Item<'_, '_>) -> bool + Send + 'static,
    ) -> CommandOutput<()> {
        self.with_commands(move |commands| commands.despawn_all_where::<D, F>(cond))
            .await
    }

    pub async fn queue(&mut self, command: impl Command) -> CommandOutput<()> {
        self.with_commands(move |commands| commands.queue(command))
            .await
    }

    pub async fn queue_handled(
        &mut self,
        command: impl Command,
        error_handler: impl FnOnce(BevyError, ErrorContext) + Send + 'static,
    ) -> CommandOutput<()> {
        self.with_commands(move |commands| commands.queue_handled(command, error_handler))
            .await
    }

    pub async fn queue_silenced(&mut self, command: impl Command) -> CommandOutput<()> {
        self.with_commands(move |commands| commands.queue_silenced(command))
            .await
    }

    pub async fn insert_batch<I, B>(&mut self, batch: I) -> CommandOutput<()>
    where
        I: IntoIterator<Item = (Entity, B)> + Send + Sync + 'static,
        B: Bundle<Effect: NoBundleEffect>,
    {
        self.with_commands(move |commands| commands.insert_batch(batch))
            .await
    }

    pub async fn insert_batch_if_new<I, B>(&mut self, batch: I) -> CommandOutput<()>
    where
        I: IntoIterator<Item = (Entity, B)> + Send + Sync + 'static,
        B: Bundle<Effect: NoBundleEffect>,
    {
        self.with_commands(move |commands| commands.insert_batch_if_new(batch))
            .await
    }

    pub async fn try_insert_batch<I, B>(&mut self, batch: I) -> CommandOutput<()>
    where
        I: IntoIterator<Item = (Entity, B)> + Send + Sync + 'static,
        B: Bundle<Effect: NoBundleEffect>,
    {
        self.with_commands(move |commands| commands.try_insert_batch(batch))
            .await
    }

    pub async fn try_insert_batch_if_new<I, B>(&mut self, batch: I) -> CommandOutput<()>
    where
        I: IntoIterator<Item = (Entity, B)> + Send + Sync + 'static,
        B: Bundle<Effect: NoBundleEffect>,
    {
        self.with_commands(move |commands| commands.try_insert_batch_if_new(batch))
            .await
    }

    pub async fn init_resource<R: Resource + FromWorld>(&mut self) -> CommandOutput<()> {
        self.with_commands(|commands| commands.init_resource::<R>())
            .await
    }

    pub async fn insert_resource<R: Resource>(&mut self, resource: R) -> CommandOutput<()> {
        self.with_commands(move |commands| commands.insert_resource(resource))
            .await
    }

    pub async fn insert_resource_if_neq<R: Resource + PartialEq>(
        &mut self,
        resource: R,
    ) -> CommandOutput<()> {
        self.with_commands(move |commands| commands.insert_resource_if_neq(resource))
            .await
    }

    pub async fn remove_resource<R: Resource>(&mut self) -> CommandOutput<()> {
        self.with_commands(|commands| commands.remove_resource::<R>())
            .await
    }

    pub async fn run_system(
        &mut self,
        id: impl Into<SystemId> + Send + 'static,
    ) -> CommandOutput<()> {
        self.with_commands(move |commands| commands.run_system(id))
            .await
    }

    pub async fn run_system_with<I>(
        &mut self,
        id: impl Into<SystemId<I>> + Send + 'static,
        input: I::Inner<'static>,
    ) -> CommandOutput<()>
    where
        I: SystemInput + 'static,
        I::Inner<'static>: Send,
    {
        self.with_commands(move |commands| commands.run_system_with::<I>(id, input))
            .await
    }

    pub async fn register_system<I, O, M>(
        &mut self,
        system: impl IntoSystem<I, O, M> + Send + 'static,
    ) -> CommandOutput<SystemId<I, O>>
    where
        I: SystemInput + Send + 'static,
        O: Send + 'static,
    {
        self.with_commands(move |commands| commands.register_system(system))
            .await
    }

    pub async fn register_boxed_system<I, O>(
        &mut self,
        system: BoxedSystem<I, O>,
    ) -> CommandOutput<SystemId<I, O>>
    where
        I: SystemInput + Send + 'static,
        O: Send + 'static,
    {
        self.with_commands(move |commands| commands.register_boxed_system(system))
            .await
    }

    pub async fn unregister_system<I, O>(&mut self, system_id: SystemId<I, O>) -> CommandOutput<()>
    where
        I: SystemInput + Send + 'static,
        O: Send + 'static,
    {
        self.with_commands(move |commands| commands.unregister_system(system_id))
            .await
    }

    pub async fn unregister_system_cached<I, O, M, S>(&mut self, system: S) -> CommandOutput<()>
    where
        I: SystemInput + Send + 'static,
        O: 'static,
        M: 'static,
        S: IntoSystem<I, O, M> + Send + 'static,
    {
        self.with_commands(move |commands| commands.unregister_system_cached(system))
            .await
    }

    pub async fn run_system_cached<M, S>(&mut self, system: S) -> CommandOutput<()>
    where
        M: 'static,
        S: IntoSystem<(), (), M> + Send + 'static,
    {
        self.with_commands(move |commands| commands.run_system_cached(system))
            .await
    }

    pub async fn run_system_cached_with<I, M, S>(
        &mut self,
        system: S,
        input: I::Inner<'static>,
    ) -> CommandOutput<()>
    where
        I: SystemInput + Send + 'static,
        I::Inner<'static>: Send,
        M: 'static,
        S: IntoSystem<I, (), M> + Send + 'static,
    {
        self.with_commands(move |commands| {
            commands.run_system_cached_with::<I, M, S>(system, input)
        })
        .await
    }

    pub async fn trigger<'a>(
        &mut self,
        event: impl Event<Trigger<'a>: Default>,
    ) -> CommandOutput<()> {
        self.with_commands(move |commands| commands.trigger(event))
            .await
    }

    pub async fn trigger_with<E>(
        &mut self,
        event: E,
        trigger: E::Trigger<'static>,
    ) -> CommandOutput<()>
    where
        E: Event,
        E::Trigger<'static>: Send + Sync,
    {
        self.with_commands(move |commands| commands.trigger_with(event, trigger))
            .await
    }

    pub async fn add_observer<M>(
        &mut self,
        observer: impl IntoObserver<M>,
    ) -> CommandOutput<Entity> {
        self.with_commands(move |commands| commands.add_observer(observer).id())
            .await
    }

    pub async fn write_message<M: Message>(&mut self, message: M) -> CommandOutput<()> {
        self.with_commands(move |commands| {
            commands.write_message(message);
        })
        .await
    }

    pub async fn run_schedule(&mut self, label: impl ScheduleLabel) -> CommandOutput<()> {
        self.with_commands(move |commands| commands.run_schedule(label))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::prelude::*;
    use futures_lite::future::block_on;

    #[derive(Resource, Default, PartialEq)]
    struct Count(u32);

    #[derive(Component)]
    struct Value(u32);

    fn setup() -> (AsyncCommands, Receiver<BoxedCommand>, World) {
        let (tx, receiver) = async_channel::unbounded();
        (AsyncCommands { tx }, receiver, World::new())
    }

    #[test]
    fn spawn_completes_only_after_queue_application() {
        block_on(async {
            let (mut commands, receiver, mut world) = setup();
            let output = commands.spawn(Value(7)).await;
            assert!(output.output.is_empty());
            receiver.recv().await.unwrap().apply(&mut world);
            let entity = *output.recv().await.unwrap();
            assert_eq!(world.get::<Value>(entity).unwrap().0, 7);
        });
    }

    #[test]
    fn native_entity_builder_and_append_apply_before_completion() {
        block_on(async {
            let (mut commands, receiver, mut world) = setup();
            let mut queue = CommandQueue::default();
            queue.push(|world: &mut World| world.insert_resource(Count(3)));
            let appended = commands.append(queue).await;
            let spawned = commands
                .with_commands(|commands| {
                    let mut entity = commands.spawn_empty();
                    entity.insert(Value(9));
                    entity.id()
                })
                .await;
            receiver.recv().await.unwrap().apply(&mut world);
            appended.recv().await.unwrap();
            assert_eq!(world.resource::<Count>().0, 3);
            receiver.recv().await.unwrap().apply(&mut world);
            let entity = *spawned.recv().await.unwrap();
            assert_eq!(world.get::<Value>(entity).unwrap().0, 9);
        });
    }

    #[test]
    fn registered_system_with_input_runs_and_unregisters() {
        block_on(async {
            let (mut commands, receiver, mut world) = setup();
            world.insert_resource(Count(0));
            let registered = commands
                .register_system(|In(value): In<u32>, mut count: ResMut<Count>| count.0 += value)
                .await;
            receiver.recv().await.unwrap().apply(&mut world);
            let id = *registered.recv().await.unwrap();
            let ran = commands.run_system_with(id, 5).await;
            receiver.recv().await.unwrap().apply(&mut world);
            ran.recv().await.unwrap();
            assert_eq!(world.resource::<Count>().0, 5);
            let removed = commands.unregister_system(id).await;
            receiver.recv().await.unwrap().apply(&mut world);
            removed.recv().await.unwrap();
            assert!(world.run_system_with(id, 1).is_err());
        });
    }

    #[test]
    fn observer_receives_trigger_and_errors_use_supplied_handler() {
        #[derive(Event)]
        struct Ping;
        block_on(async {
            let (mut commands, receiver, mut world) = setup();
            world.insert_resource(Count(0));
            let observer = commands
                .add_observer(|_: On<Ping>, mut count: ResMut<Count>| count.0 += 1)
                .await;
            receiver.recv().await.unwrap().apply(&mut world);
            assert!(world.get_entity(*observer.recv().await.unwrap()).is_ok());
            let triggered = commands.trigger(Ping).await;
            receiver.recv().await.unwrap().apply(&mut world);
            triggered.recv().await.unwrap();
            assert_eq!(world.resource::<Count>().0, 1);
            let (tx, rx) = async_channel::bounded(1);
            let handled = commands
                .queue_handled(
                    |_: &mut World| -> Result<(), BevyError> { Err("expected error".into()) },
                    move |error, _| {
                        tx.try_send(error.to_string()).unwrap();
                    },
                )
                .await;
            receiver.recv().await.unwrap().apply(&mut world);
            handled.recv().await.unwrap();
            assert!(rx.recv().await.unwrap().contains("expected error"));
        });
    }

    #[test]
    fn discarded_output_does_not_cancel_and_discarded_command_closes_output() {
        block_on(async {
            let (mut commands, receiver, mut world) = setup();
            drop(commands.insert_resource(Count(8)).await);
            receiver.recv().await.unwrap().apply(&mut world);
            assert_eq!(world.resource::<Count>().0, 8);
            let output = commands.spawn_empty().await;
            drop(receiver.recv().await.unwrap());
            let error = output.recv().await.unwrap_err();
            assert_eq!(error.to_string(), "World stopped before command completed");
            assert!(std::error::Error::source(&error).unwrap().is::<RecvError>());
        });
    }
}
