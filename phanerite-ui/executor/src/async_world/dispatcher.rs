//! Merges Taao input and asynchronous commands, applying each to the ECS World.

use crate::async_world::command::BoxedCommand;
use crate::async_world::world::CommandReceiver;
use crate::utils::Exit;
use crate::utils::SelectStream;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use futures_lite::{Stream, StreamExt};
use pin_project_lite::pin_project;
use std::pin::Pin;
use std::task::Poll;
use taao::event::{Event, EventKind};

/// An owned input applied to the ECS World by [`StreamScheduler`].
///
/// Platform input and asynchronous commands share a merged stream, without a
/// global submission order between sources. The scheduler handles one input at
/// a time and flushes the World after routing it.
pub enum WorldEvent {
    /// Native input routed into its corresponding typed Bevy event.
    ///
    /// The original `EventKind` is not also triggered as an observer event.
    TaaoEvent(EventKind),
    /// An owned command queue submitted from an asynchronous task.
    ///
    /// The queue is applied on the World thread. Command completion receivers
    /// obtain their results after the corresponding operations are applied.
    AsyncCommand(BoxedCommand),
}

impl From<EventKind> for WorldEvent {
    fn from(value: EventKind) -> Self {
        Self::TaaoEvent(value)
    }
}

impl From<BoxedCommand> for WorldEvent {
    fn from(value: BoxedCommand) -> Self {
        Self::AsyncCommand(value)
    }
}

impl WorldEvent {
    fn route(self, world: &mut World) {
        match self {
            WorldEvent::TaaoEvent(e) => crate::tao_event::route(world, e),
            WorldEvent::AsyncCommand(c) => c.apply(world),
        }
    }
}

/// Combines platform input, asynchronous commands, and custom World event streams.
///
/// Merging alternates which source is polled first and continues consuming one
/// source after the other ends. Use [`Self::run`] to create the scheduler.
pub struct EventSource<S: Stream<Item = WorldEvent>> {
    source: S,
}

impl EventSource<futures_lite::stream::Empty<WorldEvent>> {
    pub fn new() -> Self {
        Self {
            source: futures_lite::stream::empty(),
        }
    }
}

impl Default for EventSource<futures_lite::stream::Empty<WorldEvent>> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Stream<Item = WorldEvent>> EventSource<S> {
    pub fn add_source<T: Stream<Item = WorldEvent>>(
        self,
        source: T,
    ) -> EventSource<SelectStream<S, T>> {
        EventSource {
            source: SelectStream::new(self.source, source),
        }
    }
    pub fn add_taao(self, taao: Event) -> EventSource<impl Stream<Item = WorldEvent>> {
        self.add_source(taao.map(|x| x.into()))
    }
    pub fn add_commands(
        self,
        commands: CommandReceiver,
    ) -> EventSource<impl Stream<Item = WorldEvent>> {
        self.add_source(commands.rx.map(|x| x.into()))
    }
    pub fn run(self, world: &mut World, exit: Exit) -> StreamScheduler<'_, S> {
        StreamScheduler {
            source: self.source,
            world,
            exit,
        }
    }
}

pin_project! {
    /// Applies stream inputs serially to the World and flushes after each input.
    ///
    /// Completes when the stream ends or the exit signal is observed. Exit is
    /// checked before each input and does not guarantee queued commands are drained.
    /// Schedules are not run automatically; submit `run_schedule` when needed.
    pub struct StreamScheduler<'world, S: Stream<Item = WorldEvent>> {
        #[pin]
        source: S,
        world: &'world mut World,
        exit: Exit,
    }
}

impl<S: Stream<Item = WorldEvent>> Future for StreamScheduler<'_, S> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<()> {
        let mut this = self.project();

        loop {
            if Pin::new(&mut *this.exit).poll(cx).is_ready() {
                return Poll::Ready(());
            }

            match this.source.as_mut().poll_next(cx) {
                Poll::Ready(Some(event)) => {
                    event.route(this.world);
                    this.world.flush();
                }
                Poll::Ready(None) => return Poll::Ready(()),
                Poll::Pending => return Poll::Pending,
            }
        }
    }
}
