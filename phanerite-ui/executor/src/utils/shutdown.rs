use bevy_ecs::event::Event;
use bevy_ecs::prelude::Resource;
use futures_lite::Stream;
use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};

/// Requests application shutdown through the observer installed by
/// [`crate::Application`].
///
/// Trigger this event with Bevy `Commands::trigger`, or submit it from a background
/// task using [`crate::async_world::AsyncCommands::trigger`]. The exit signal stops
/// the main scheduler and the background executor runners. It does not guarantee
/// that queued commands are drained or background tasks finish; complete required
/// cleanup before triggering it.
///
/// A [`crate::event::window::CloseRequested`] notification does not trigger this
/// event automatically. Applications must choose their own close policy.
#[derive(Event, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shutdown;

#[derive(Resource)]
pub struct ExitGuard {
    tx: async_channel::Sender<()>,
}

impl ExitGuard {
    pub fn shutdown(&self) {
        self.tx.close();
    }
}

#[derive(Resource, Clone)]
pub struct Exit {
    rx: Pin<Box<async_channel::Receiver<()>>>,
}

impl Future for Exit {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        self.rx.as_mut().poll_next(cx).map(|_| ())
    }
}

pub fn exit_guard() -> (ExitGuard, Exit) {
    let (tx, rx) = async_channel::bounded(1);
    (ExitGuard { tx }, Exit { rx: Box::pin(rx) })
}

impl Exit {
    pub fn is_exited(&self) -> bool {
        self.rx.is_closed()
    }

    pub async fn race<F>(self, future: F)
    where
        F: Future,
    {
        futures_lite::future::race(self, async {
            future.await;
        })
        .await
    }

    // pub async fn race_with_return<F, R>(self, future: F) -> Option<R>
    // where
    //     F: Future<Output = R>,
    // {
    //     futures_lite::future::race(
    //         async {
    //             self.await;
    //             None
    //         },
    //         async { Some(future.await) },
    //     )
    //     .await
    // }
}
