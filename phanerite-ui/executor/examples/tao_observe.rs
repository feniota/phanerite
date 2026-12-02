use bevy_ecs::prelude::*;
use phanerite_executor::Application;
use phanerite_executor::context::AsyncWorld;
use phanerite_executor::event::window::{MouseInput, Resized};
use phanerite_executor::event::{Shutdown, window::CloseRequested};
use phanerite_executor::window::Window;

fn init(world: AsyncWorld, mut commands: Commands) {
    commands.add_observer(|_: On<CloseRequested>, mut commands: Commands| {
        commands.trigger(Shutdown);
    });

    commands.add_observer(|event: On<MouseInput>| {
        println!(
            "window {:?}: {:?} {:?}",
            event.window_id, event.button, event.state
        );
    });
    commands.add_observer(|event: On<Resized>| {
        println!("window {:?}: {:?}", event.window_id, event.size);
    });

    world
        .spawn(async |mut commands| {
            let entity = Window::builder()
                .with_default_render()
                .build(&mut commands)
                .await
                .expect("Failed to create window");
            // Window and WindowRender now share this entity. Despawn it to release them.
            println!("Created window entity {entity:?}");
        })
        .detach();
}

fn main() {
    Application::new().run(init).expect("Application failed");
}
