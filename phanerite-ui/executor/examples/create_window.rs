use bevy_ecs::prelude::*;
use phanerite_executor::Application;
use phanerite_executor::context::{AsyncWorld, BackgroundExecutor, GpuInstance, TaaoSubmitter};
use phanerite_executor::event::Shutdown;
use phanerite_executor::event::window::{CloseRequested, Resized};
use phanerite_executor::window::{Window, WindowRender};

fn init(
    world: Res<AsyncWorld>,
    executor: Res<BackgroundExecutor>,
    submitter: Res<TaaoSubmitter>,
    instance: Res<GpuInstance>,
    mut commands: Commands,
) {
    commands.add_observer(|_: On<CloseRequested>, mut commands: Commands| {
        commands.trigger(Shutdown);
    });

    let submitter = submitter.submitter.clone();
    let instance = instance.instance.clone();
    let mut commands = world.commands();
    executor
        .executor
        .spawn(async move {
            let window = Window::builder()
                .build(&submitter)
                .await
                .expect("Failed to create window");
            let render = WindowRender::new(&window, &instance)
                .await
                .expect("Failed to initialize renderer");
            render.register(&mut commands).await;

            let native_window = window.window.clone();
            // Wait for all preceding registration commands before the first redraw.
            commands
                .add_observer(move |event: On<Resized>| {
                    if event.window_id == native_window.id() {
                        native_window.request_redraw();
                    }
                })
                .await
                .recv()
                .await
                .expect("World stopped before registration completed");
            commands
                .add_observer(move |_: On<CloseRequested>, mut cmd: Commands| {
                    cmd.trigger(Shutdown);
                })
                .await;
            window.window.request_redraw();
        })
        .detach();
}

fn main() {
    Application::new().run(init).expect("Application failed");
}
