//! Shared services available while the application is running.

use async_executor::Executor;
use bevy_ecs::resource::Resource;
use std::sync::Arc;
use taao::event::EventSubmitter;
use wgpu::Instance;

#[derive(Resource, Clone)]
pub struct TaaoSubmitter {
    pub submitter: EventSubmitter,
}

#[derive(Resource, Clone)]
pub struct GpuInstance {
    pub instance: Arc<Instance>,
}

#[derive(Resource, Clone)]
pub struct BackgroundExecutor {
    pub executor: Arc<Executor<'static>>,
}
