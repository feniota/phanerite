//! Conversion of backend events into owned, typed event payloads.

use super::{device, lifecycle, window};
use bevy_ecs::world::World;
use taao::tao::event::Event as TaoEvent;
use taao::tao::event::{DeviceEvent, WindowEvent};

pub fn route(world: &mut World, event: TaoEvent<taao::FuturePoll>) {
    match event {
        TaoEvent::WindowEvent {
            window_id,
            event:
                WindowEvent::ScaleFactorChanged {
                    scale_factor,
                    new_inner_size,
                    ..
                },
            ..
        } => world.trigger(window::ScaleFactorChanged {
            window_id,
            scale_factor,
            suggested_inner_size: *new_inner_size,
        }),

        TaoEvent::NewEvents(cause) => world.trigger(lifecycle::NewEvents { cause }),
        TaoEvent::WindowEvent {
            window_id, event, ..
        } => route_window(world, window_id, event),
        TaoEvent::DeviceEvent {
            device_id, event, ..
        } => route_device(world, device_id, event),
        TaoEvent::MainEventsCleared => world.trigger(lifecycle::MainEventsCleared),
        TaoEvent::RedrawRequested(window_id) => {
            world.trigger(lifecycle::RedrawRequested { window_id })
        }
        TaoEvent::RedrawEventsCleared => world.trigger(lifecycle::RedrawEventsCleared),
        TaoEvent::LoopDestroyed => world.trigger(lifecycle::LoopDestroyed),
        TaoEvent::Opened { urls } => world.trigger(lifecycle::Opened { urls }),
        TaoEvent::Reopen {
            has_visible_windows,
            ..
        } => world.trigger(lifecycle::Reopen {
            has_visible_windows,
        }),
        TaoEvent::UserEvent(_) => world.trigger(lifecycle::FuturePoll),

        other => tracing::warn!("Unsupported event: {:?}", other),
    }
    // Observer Commands (including nested Shutdown triggers) must finish before
    // returning to the platform loop, which may sleep until another event.
    world.flush();
}

fn route_window(world: &mut World, window_id: window::WindowId, event: WindowEvent<'_>) {
    use window::*;
    match event {
        WindowEvent::Resized(size) => world.trigger(Resized { window_id, size }),
        WindowEvent::Moved(position) => world.trigger(Moved {
            window_id,
            position,
        }),
        WindowEvent::CloseRequested => world.trigger(CloseRequested { window_id }),
        WindowEvent::Destroyed => world.trigger(Destroyed { window_id }),
        WindowEvent::Started => world.trigger(Started { window_id }),
        WindowEvent::Suspended => world.trigger(Suspended { window_id }),
        WindowEvent::Resumed => world.trigger(Resumed { window_id }),
        WindowEvent::Stopped => world.trigger(Stopped { window_id }),
        WindowEvent::DroppedFile(path) => world.trigger(DroppedFile { window_id, path }),
        WindowEvent::HoveredFile(path) => world.trigger(HoveredFile { window_id, path }),
        WindowEvent::HoveredFileCancelled => world.trigger(HoveredFileCancelled { window_id }),

        WindowEvent::ReceivedImeText(text) => world.trigger(ReceivedImeText { window_id, text }),
        WindowEvent::Focused(focused) => world.trigger(Focused { window_id, focused }),
        WindowEvent::KeyboardInput {
            device_id,
            event,
            is_synthetic,
            ..
        } => world.trigger(KeyboardInput {
            window_id,
            device_id,
            event,
            is_synthetic,
        }),
        WindowEvent::ModifiersChanged(modifiers) => world.trigger(ModifiersChanged {
            window_id,
            modifiers,
        }),
        WindowEvent::CursorMoved {
            device_id,
            position,
            ..
        } => world.trigger(CursorMoved {
            window_id,
            device_id,
            position,
        }),
        WindowEvent::CursorEntered { device_id } => world.trigger(CursorEntered {
            window_id,
            device_id,
        }),
        WindowEvent::CursorLeft { device_id } => world.trigger(CursorLeft {
            window_id,
            device_id,
        }),
        WindowEvent::MouseWheel {
            device_id,
            delta,
            phase,
            ..
        } => world.trigger(MouseWheel {
            window_id,
            device_id,
            delta,
            phase,
        }),
        WindowEvent::MouseInput {
            device_id,
            state,
            button,
            ..
        } => world.trigger(MouseInput {
            window_id,
            device_id,
            state,
            button,
        }),
        WindowEvent::TouchpadPressure {
            device_id,
            pressure,
            stage,
        } => world.trigger(TouchpadPressure {
            window_id,
            device_id,
            pressure,
            stage,
        }),
        WindowEvent::AxisMotion {
            device_id,
            axis,
            value,
        } => world.trigger(AxisMotion {
            window_id,
            device_id,
            axis,
            value,
        }),
        WindowEvent::Touch(touch) => world.trigger(Touch { window_id, touch }),
        WindowEvent::ScaleFactorChanged {
            scale_factor,
            new_inner_size,
        } => world.trigger(ScaleFactorChanged {
            window_id,
            scale_factor,
            suggested_inner_size: *new_inner_size,
        }),
        WindowEvent::ThemeChanged(theme) => world.trigger(ThemeChanged { window_id, theme }),
        WindowEvent::DecorationsClick => world.trigger(DecorationsClick { window_id }),
        other => tracing::warn!("Unsupported window event: {:?}", other),
    }
}

fn route_device(world: &mut World, device_id: taao::tao::event::DeviceId, event: DeviceEvent) {
    use device::*;
    match event {
        DeviceEvent::Added => world.trigger(Added { device_id }),
        DeviceEvent::Removed => world.trigger(Removed { device_id }),
        DeviceEvent::MouseMotion { delta, .. } => world.trigger(MouseMotion { device_id, delta }),
        DeviceEvent::MouseWheel { delta, .. } => world.trigger(MouseWheel { device_id, delta }),
        DeviceEvent::Motion { axis, value, .. } => world.trigger(Motion {
            device_id,
            axis,
            value,
        }),
        DeviceEvent::Button { button, state, .. } => world.trigger(Button {
            device_id,
            button,
            state,
        }),
        DeviceEvent::Key(event) => world.trigger(Key { device_id, event }),
        DeviceEvent::Text { codepoint, .. } => world.trigger(Text {
            device_id,
            codepoint,
        }),
        other => tracing::warn!("Unsupported device event: {:?}", other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Shutdown;
    use crate::utils::{ExitGuard, exit_guard};
    use bevy_ecs::prelude::*;

    #[test]
    fn platform_event_applies_observer_commands_before_returning() {
        let mut world = World::new();
        let (guard, exit) = exit_guard();
        world.insert_resource(guard);
        world.add_observer(
            |_: On<lifecycle::MainEventsCleared>, mut commands: Commands| {
                commands.trigger(Shutdown);
            },
        );
        world.add_observer(|_: On<Shutdown>, guard: Res<ExitGuard>| guard.shutdown());
        world.flush();

        route(&mut world, TaoEvent::MainEventsCleared);

        assert!(
            exit.is_exited(),
            "observer commands must not wait for an async command"
        );
    }
}
