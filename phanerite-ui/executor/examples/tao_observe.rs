use bevy_ecs::prelude::*;
use phanerite_executor::Application;
use phanerite_executor::app::{
    Shutdown,
    context::{BackgroundExecutor, GpuInstance, TaaoSubmitter},
};
use phanerite_executor::async_world::AsyncWorld;
use phanerite_executor::tao_event::window;
use phanerite_executor::window::{Window, WindowRender};

fn init(
    world: Res<AsyncWorld>,
    executor: Res<BackgroundExecutor>,
    submitter: Res<TaaoSubmitter>,
    instance: Res<GpuInstance>,
    mut commands: Commands,
) {
    // Application forwards native Tao events into these typed observers.
    commands.add_observer(|event: On<window::MouseInput>| {
        println!(
            "window {:?}: {:?} {:?}",
            event.window_id, event.button, event.state
        );
    });
    commands.add_observer(|event: On<window::Resized>| {
        println!("window {:?}: {:?}", event.window_id, event.size);
    });
    commands.add_observer(|_: On<window::CloseRequested>, mut commands: Commands| {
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
            commands
                .add_observer(move |event: On<window::Resized>| {
                    if event.window_id == native_window.id() {
                        native_window.request_redraw();
                    }
                })
                .await
                .recv()
                .await
                .expect("World stopped before registration completed");
            window.window.request_redraw();
        })
        .detach();
}

fn main() {
    Application::new().run(init).expect("Application failed");
}
