use crate::async_world::command::{AsyncCommands, BoxedCommand};
use async_channel::{Receiver, Sender};
use bevy_ecs::prelude::Resource;

#[derive(Resource)]
pub struct AsyncWorld {
    tx: Sender<BoxedCommand>,
}

pub struct CommandReceiver {
    pub(crate) rx: Receiver<BoxedCommand>,
}

pub fn async_world() -> (AsyncWorld, CommandReceiver) {
    let (tx, rx) = async_channel::unbounded();
    (AsyncWorld { tx }, CommandReceiver { rx })
}

impl AsyncWorld {
    pub fn commands(&self) -> AsyncCommands {
        AsyncCommands {
            sender: self.tx.clone(),
        }
    }
}
