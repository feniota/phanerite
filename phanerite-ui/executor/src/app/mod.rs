//! Application initialization and runtime orchestration.

pub(crate) mod context;

use crate::async_world::{EventSource, world::async_world};
use crate::event::Shutdown;
use crate::utils::{ExitGuard, exit_guard};
use async_executor::LocalExecutor;
use bevy_ecs::observer::On;
use bevy_ecs::system::{IntoSystem, Res, RunSystemOnce};
use bevy_ecs::world::World;
use context::{BackgroundExecutor, GpuInstance};
use std::cell::RefCell;
use std::sync::Arc;
use taao::tao::event_loop::EventLoopBuilder;
use taao::{EventLoopBlockOn, FuturePoll};
use wgpu::{Instance, InstanceDescriptor};

const DEFAULT_SPAWN_THREAD: u8 = 2;
const BACKGROUND_STACK_SIZE: usize = 2 * 1024 * 1024;

/// Owns the ECS World, local executor, and platform event-loop configuration.
///
/// Running the application inserts shared resources and a shutdown observer,
/// invokes the initialization system once inside the Taao event loop, and flushes
/// initialization commands before processing platform input and async commands.
pub struct Application {
    event_loop: EventLoopBuilder<FuturePoll>,
    world: World,
    executor: LocalExecutor<'static>,
    instance_descriptor: InstanceDescriptor,
}

impl Default for Application {
    fn default() -> Self {
        Self {
            event_loop: Default::default(),
            world: Default::default(),
            executor: Default::default(),
            instance_descriptor: InstanceDescriptor {
                backends: Default::default(),
                flags: Default::default(),
                memory_budget_thresholds: Default::default(),
                backend_options: Default::default(),
                display: None,
            },
        }
    }
}

impl Application {
    pub fn new() -> Self {
        Self::default()
    }

    /// Configures the shared GPU instance before the application starts.
    pub fn configure_gpu(mut self, config: InstanceDescriptor) -> Self {
        self.instance_descriptor = config;
        self
    }

    /// Runs the initialization system and event loop with the given worker count.
    ///
    /// A count of zero drives the background executor on the local executor
    /// instead of creating background threads. Trigger [`Shutdown`] to exit;
    /// shutdown does not guarantee pending commands or background tasks complete.
    pub fn run_with_threads<F, M>(
        mut self,
        init: F,
        background_thread: u8,
    ) -> Result<(), taao::BlockOnError>
    where
        F: IntoSystem<(), (), M>,
    {
        // Shutdown Signal
        let (guard, exit) = exit_guard();
        self.world.insert_resource(guard);
        self.world
            .add_observer(|_event: On<Shutdown>, guard: Res<ExitGuard>| guard.shutdown());

        // GPU Instance
        let instance = Instance::new(self.instance_descriptor);
        let instance = Arc::new(instance);
        self.world.insert_resource(GpuInstance { instance });

        // Register render systems
        let redraw = self.world.register_system(crate::window::render::redraw);
        let resized = self.world.register_system(crate::window::render::resized);

        // Start Background Executor
        let executor = async_executor::Executor::new();
        let executor = Arc::new(executor);
        if background_thread == 0 {
            let ex = executor.clone();
            let exit = exit.clone();
            self.executor
                .spawn(async move { ex.run(exit).await })
                .detach();
        }
        for i in 0..background_thread {
            let ex = executor.clone();
            let exit = exit.clone();
            let runner = move || futures_lite::future::block_on(ex.run(exit));

            std::thread::Builder::new()
                .name(format!("PHAUI_BG_{i}"))
                .stack_size(BACKGROUND_STACK_SIZE)
                .spawn(runner)
                .expect("Failed to create background thread.");
        }
        self.world.insert_resource(BackgroundExecutor { executor });

        // Async World
        let (world, commands) = async_world();
        self.world.insert_resource(world);

        // Event Handle
        let mut event_loop = self.event_loop.build();
        let (submitter, receiver) = context::submitter(event_loop.create_proxy());
        self.world.insert_resource(submitter);
        let world = RefCell::new(self.world);
        let world = &world;

        event_loop.block_on_with_callback(
            async move {
                {
                    let mut world = world.borrow_mut();
                    world.run_system_once(init).expect("Failed to init world.");
                    world.flush();
                }

                let scheduler = EventSource::new()
                    .add_commands(commands)
                    .run(world, exit.clone());
                self.executor.run(exit.race(scheduler)).await;
            },
            move |event, e, c| {
                {
                    let mut world = world.borrow_mut();
                    match &event {
                        taao::tao::event::Event::RedrawRequested(window_id) => {
                            world
                                .run_system_with(redraw, *window_id)
                                .expect("Failed to redraw window.");
                        }
                        taao::tao::event::Event::WindowEvent {
                            window_id,
                            event: taao::tao::event::WindowEvent::Resized(_),
                            ..
                        } => {
                            world
                                .run_system_with(resized, *window_id)
                                .expect("Failed to resize window.");
                        }
                        _ => {}
                    }
                    crate::tao_event::route(&mut world, event);
                }
                while let Ok(op) = receiver.try_recv() {
                    op(e, c)
                }
            },
        )
    }

    /// Runs the application with two background worker threads.
    pub fn run<F, M>(self, init: F) -> Result<(), taao::BlockOnError>
    where
        F: IntoSystem<(), (), M>,
    {
        self.run_with_threads(init, DEFAULT_SPAWN_THREAD)
    }
}
