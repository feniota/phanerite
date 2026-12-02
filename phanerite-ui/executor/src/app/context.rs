//! Shared services available while the application is running.

use async_executor::Executor;
use bevy_ecs::resource::Resource;
use std::ops::Deref;
use std::sync::Arc;
use taao::event::EventSubmitter;
use wgpu::Instance;

#[derive(Resource, Clone)]
pub struct TaaoSubmitter {
    pub submitter: EventSubmitter,
}

impl AsRef<EventSubmitter> for TaaoSubmitter {
    fn as_ref(&self) -> &EventSubmitter {
        &self.submitter
    }
}

impl Deref for TaaoSubmitter {
    type Target = EventSubmitter;
    fn deref(&self) -> &Self::Target {
        self.as_ref()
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
