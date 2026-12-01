//! Asynchronous forwarding from Taao into the generic event queue.

use crate::async_world::command::BoxedCommand;
use crate::async_world::world::CommandReceiver;
use crate::utils::select_stream::SelectStream;
use crate::utils::shutdown::Exit;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use futures_lite::{Stream, StreamExt};
use pin_project_lite::pin_project;
use std::pin::Pin;
use std::task::Poll;
use taao::event::{Event, EventKind};

pub enum WorldEvent {
    TaaoEvent(EventKind),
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
