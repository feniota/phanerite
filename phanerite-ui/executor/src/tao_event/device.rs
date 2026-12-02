//! Raw hardware events, exposed through [`crate::event::device`].
//!
//! These events are independent of window focus and carry a device ID rather
//! than a window ID. Delivery depends on the platform. A single physical action
//! may generate both a device event and a window event; their device IDs are not
//! guaranteed to match. Do not count both notifications as separate UI actions.

use bevy_ecs::event::Event;
use taao::tao::event::{AxisId, ButtonId, DeviceId, ElementState, MouseScrollDelta, RawKeyEvent};

macro_rules! device_events {
    ($($(#[$meta:meta])* $name:ident { $($(#[$field_meta:meta])* $field:ident: $ty:ty),* $(,)? })*) => {
        $(
            $(#[$meta])*
            #[derive(Event, Clone, Debug, PartialEq)]
            pub struct $name {
                /// The raw input device that produced this event.
                pub device_id: DeviceId,
                $($(#[$field_meta])* pub $field: $ty,)*
            }
        )*
    };
}

device_events! {
    /// An input device was added.
    Added {}
    /// An input device was removed.
    Removed {}
    /// A mouse reported raw relative motion, independent of any window.
    ///
    /// This is not a client-area cursor position. Use
    /// [`crate::event::window::CursorMoved`] for window-relative coordinates.
    MouseMotion {
        /// Relative movement along the horizontal and vertical axes.
        delta: (f64, f64)
    }
    /// An input device reported raw scrolling input.
    ///
    /// Observe [`crate::event::window::MouseWheel`] separately for window input.
    MouseWheel {
        /// Scrolling in lines (`LineDelta`) or physical pixels (`PixelDelta`).
        delta: MouseScrollDelta
    }
    /// An input device reported motion along an axis.
    Motion {
        /// The axis that changed.
        axis: AxisId,
        /// The axis value reported by Tao.
        value: f64
    }
    /// An input device button was pressed or released.
    Button {
        /// The device-specific button identifier.
        button: ButtonId,
        /// Whether the button was pressed or released.
        state: ElementState
    }
    /// An input device reported raw keyboard input.
    Key {
        /// Tao's raw key data.
        event: RawKeyEvent
    }
    /// An input device reported a text character.
    Text {
        /// The Unicode character reported by Tao.
        codepoint: char
    }
}
