//! Shared services available while the application is running.

use async_channel::{Receiver, Sender};
use async_executor::Executor;
use bevy_ecs::resource::Resource;
use std::ops::Deref;
use std::sync::Arc;
use taao::FuturePoll;
use taao::tao::event_loop::{ControlFlow, EventLoopProxy, EventLoopWindowTarget};
use wgpu::Instance;

type TaaoOperation = Box<dyn FnOnce(&EventLoopWindowTarget<FuturePoll>, &mut ControlFlow) + Send>;
#[derive(Debug, thiserror::Error)]
#[error("World stopped before operation completed")]
pub struct SubmitError;

#[derive(Resource, Clone)]
pub struct TaaoSubmitter {
    pub submitter: Sender<TaaoOperation>,
    proxy: EventLoopProxy<FuturePoll>,
}

pub(crate) fn submitter(
    proxy: EventLoopProxy<FuturePoll>,
) -> (TaaoSubmitter, Receiver<TaaoOperation>) {
    let (submitter, rx) = async_channel::unbounded();
    (TaaoSubmitter { submitter, proxy }, rx)
}

impl TaaoSubmitter {
    pub async fn submit<R: Send + 'static>(
        &self,
        operation: impl FnOnce(&EventLoopWindowTarget<FuturePoll>, &mut ControlFlow) -> R
        + Send
        + 'static,
    ) -> Result<R, SubmitError> {
        let (tx, rx) = async_channel::bounded(1);
        let operation = move |e: &EventLoopWindowTarget<FuturePoll>, c: &mut ControlFlow| {
            tx.try_send(operation(e, c))
                .expect("Channel unexpected full.");
        };
        self.submitter
            .send(Box::new(operation))
            .await
            .map_err(|_| SubmitError)?;
        self.proxy.send_event(FuturePoll).map_err(|_| SubmitError)?;
        rx.recv().await.map_err(|_| SubmitError)
    }
}

#[derive(Resource, Clone)]
pub struct GpuInstance {
    pub instance: Arc<Instance>,
}

impl AsRef<Instance> for GpuInstance {
    fn as_ref(&self) -> &Instance {
        &self.instance
    }
}

impl Deref for GpuInstance {
    type Target = Instance;
    fn deref(&self) -> &Self::Target {
        self.as_ref()
    }
}

#[derive(Resource, Clone)]
pub struct BackgroundExecutor {
    pub executor: Arc<Executor<'static>>,
}

impl AsRef<Executor<'static>> for BackgroundExecutor {
    fn as_ref(&self) -> &Executor<'static> {
        &self.executor
    }
}

impl Deref for BackgroundExecutor {
    type Target = Executor<'static>;
    fn deref(&self) -> &Self::Target {
        self.as_ref()
    }
}
