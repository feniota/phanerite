//! Window-scoped Tao events, exposed through [`crate::event::window`].
//!
//! Observe these ordinary Bevy events with `Commands::add_observer` and `On<E>`.
//! Observers receive events for all windows; compare `window_id` to select one.
//! Coordinates and sizes retain Tao's physical units. Use the window's scale
//! factor to convert them to logical units.
//!
//! These notifications do not implement UI hit testing, capture, bubbling, or
//! propagation control. Higher layers must derive clicks, dragging, double clicks,
//! and other UI interactions from input and application state.

use bevy_ecs::event::Event;
use std::path::PathBuf;
pub(crate) use taao::tao::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::{AxisId, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, TouchPhase},
    keyboard::ModifiersState,
    window::{Theme, WindowId},
};

macro_rules! window_events {
    ($($(#[$meta:meta])* $name:ident { $($(#[$field_meta:meta])* $field:ident: $ty:ty),* $(,)? })*) => {
        $(
            $(#[$meta])*
            #[derive(Event, Clone, Debug, PartialEq)]
            pub struct $name {
                /// The native window that received this event.
                pub window_id: WindowId,
                $($(#[$field_meta])* pub $field: $ty,)*
            }
        )*
    };
}

window_events! {
    /// The window's client area changed size.
    ///
    /// The application's resize observer requests a redraw for matching entities
    /// with Window and WindowRender components. The next redraw reconfigures the
    /// surface if needed and skips zero-sized windows.
    Resized {
        /// The new client-area size in physical pixels.
        size: PhysicalSize<u32>
    }
    /// The native window moved, retaining Tao's physical coordinates.
    Moved {
        /// The new position in physical pixels.
        position: PhysicalPosition<i32>
    }
    /// The user or platform requested that the window close.
    ///
    /// Routing this notification does not close the window or stop the application.
    /// Trigger [`crate::event::Shutdown`] to exit the application, or release the
    /// window's renderer entity and retained native handles to close it separately.
    /// The application does not install a close or cleanup observer automatically.
    CloseRequested {}
    /// The native window has been destroyed.
    Destroyed {}
    /// The window entered the started lifecycle state, primarily on Android.
    Started {}
    /// The window's lifecycle was suspended, as provided by Tao on Android and iOS.
    Suspended {}
    /// The window's lifecycle resumed, as provided by Tao on Android and iOS.
    Resumed {}
    /// The window entered the stopped lifecycle state, primarily on Android.
    Stopped {}
    /// A file was dropped onto the window.
    ///
    /// Dropping multiple files may produce multiple events.
    DroppedFile {
        /// The dropped file's path.
        path: PathBuf
    }
    /// A file is being dragged over the window.
    HoveredFile {
        /// The hovered file's path.
        path: PathBuf
    }
    /// A file drag left the window or was cancelled.
    HoveredFileCancelled {}
    /// The window received text input from the input method.
    ReceivedImeText {
        /// The received text, owned by this notification.
        text: String
    }
    /// The window gained or lost keyboard focus.
    Focused {
        /// Whether the window now has focus.
        focused: bool
    }
    /// The window received keyboard input.
    KeyboardInput {
        /// The input device reported by Tao.
        device_id: DeviceId,
        /// Tao's key event, including key identity and state.
        event: KeyEvent,
        /// Whether Tao generated this event synthetically.
        is_synthetic: bool
    }
    /// The state of modifier keys such as Shift or Control changed.
    ///
    /// Track this event when interpreting mouse input; the mouse notifications
    /// do not include a modifier-state snapshot.
    ModifiersChanged {
        /// The updated modifier-key state.
        modifiers: ModifiersState
    }
    /// The cursor moved within the window's client area.
    ///
    /// Save this position per window when handling button events that need a
    /// click position. This is distinct from raw device mouse motion.
    CursorMoved {
        /// The input device reported by Tao.
        device_id: DeviceId,
        /// The cursor position in physical pixels relative to the client area.
        position: PhysicalPosition<f64>
    }
    /// The cursor entered the window.
    CursorEntered {
        /// The input device reported by Tao.
        device_id: DeviceId
    }
    /// The cursor left the window.
    CursorLeft {
        /// The input device reported by Tao.
        device_id: DeviceId
    }
    /// The window received mouse-wheel or touchpad scrolling input.
    ///
    /// This is distinct from [`crate::event::device::MouseWheel`]; one physical
    /// action can generate both notifications and should not count as two UI actions.
    MouseWheel {
        /// The input device reported by Tao.
        device_id: DeviceId,
        /// Scrolling in lines (`LineDelta`) or physical pixels (`PixelDelta`).
        delta: MouseScrollDelta,
        /// The phase of the scrolling gesture.
        phase: TouchPhase
    }
    /// A mouse button was pressed or released in the window.
    ///
    /// This notification contains no cursor position. Combine it with the latest
    /// [`CursorMoved`] for the same window when deriving clicks or drag gestures.
    /// Modifier state is supplied separately by [`ModifiersChanged`].
    MouseInput {
        /// The input device reported by Tao.
        device_id: DeviceId,
        /// Whether the button was pressed or released.
        state: ElementState,
        /// The button whose state changed.
        button: MouseButton
    }
    /// The window received a touchpad pressure update.
    TouchpadPressure {
        /// The input device reported by Tao.
        device_id: DeviceId,
        /// The pressure value reported by Tao.
        pressure: f32,
        /// The pressure stage reported by Tao.
        stage: i64
    }
    /// The window received motion along a device axis.
    AxisMotion {
        /// The input device reported by Tao.
        device_id: DeviceId,
        /// The axis that changed.
        axis: AxisId,
        /// The axis value reported by Tao.
        value: f64
    }
    /// The window received a touch-point update.
    Touch {
        /// Tao's touch data, including phase, position, and touch identity.
        touch: taao::tao::event::Touch
    }
    /// The window's DPI scale factor and suggested client-area size changed.
    ///
    /// Taao wraps this input in `EventKind::TaoScaleFactorChanged`. This event owns
    /// a copy of the suggested size; changing it cannot alter the operating
    /// system callback's size as a synchronous Tao callback could.
    ScaleFactorChanged {
        /// The new ratio of physical pixels to logical units.
        scale_factor: f64,
        /// The suggested client-area size in physical pixels, copied from Tao.
        suggested_inner_size: PhysicalSize<u32>
    }
    /// The system theme associated with the window changed.
    ThemeChanged {
        /// The updated native theme.
        theme: Theme
    }
    /// The window decorations were clicked; currently provided by Tao on Windows.
    DecorationsClick {}
}
