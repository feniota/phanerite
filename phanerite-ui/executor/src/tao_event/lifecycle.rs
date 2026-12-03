//! Event-loop notifications, exposed through [`crate::event::lifecycle`].
//!
//! Platform availability and ordering follow Tao. Taao 0.1.3 filters several
//! lifecycle notifications before they reach the router; see each event's docs.
//! Those types can still be triggered explicitly through Bevy commands.

use bevy_ecs::event::Event;
use taao::tao::{event::StartCause, window::WindowId};

/// A new batch of native events began.
///
/// Taao 0.1.3 filters this notification, so it does not arrive from that backend.
#[derive(Event, Clone, Debug, PartialEq)]
pub struct NewEvents {
    /// The reason Tao started processing a new batch of events.
    pub cause: StartCause,
}

/// Tao received a unit-valued user event.
///
/// Taao filters its internal wake-up notifications, so they do not naturally
/// trigger this event. Application-defined events should use their own Bevy type.
#[derive(Event, Clone, Debug, PartialEq)]
pub struct FuturePoll;

/// Tao finished processing the main events in a batch.
///
/// Taao 0.1.3 filters this notification, so it does not arrive from that backend.
#[derive(Event, Clone, Debug, PartialEq)]
pub struct MainEventsCleared;

/// A native window requested a redraw.
///
/// [`crate::Application`] runs a cached system in the callback, matching window IDs
/// against entities containing `Window`, `WindowRender`, and optional
/// `RenderContent`. Window builders wait for component insertion before requesting
/// the first redraw; per-window system registration is unnecessary.
///
/// Redraws skip zero-sized windows and reconfigure resized surfaces. They do not
/// automatically request the next frame; request redraws when content changes.
#[derive(Event, Clone, Debug, PartialEq)]
pub struct RedrawRequested {
    /// The native window to redraw.
    pub window_id: WindowId,
}

/// Tao finished processing redraw requests in a batch.
///
/// Taao 0.1.3 filters this notification, so it does not arrive from that backend.
#[derive(Event, Clone, Debug, PartialEq)]
pub struct RedrawEventsCleared;

/// The native event loop was destroyed.
///
/// Taao 0.1.3 filters this notification. Do not rely on it for shutdown cleanup;
/// complete required cleanup before triggering [`crate::event::Shutdown`].
#[derive(Event, Clone, Debug, PartialEq)]
pub struct LoopDestroyed;

/// External resources were passed to the application for opening.
///
/// Delivery depends on the platform's application-opening support.
#[derive(Event, Clone, Debug, PartialEq)]
pub struct Opened {
    /// The resource URLs supplied by the platform.
    pub urls: Vec<url::Url>,
}

/// The application was reopened; currently provided by Tao on macOS.
#[derive(Event, Clone, Debug, PartialEq)]
pub struct Reopen {
    /// Whether the application has any visible windows.
    pub has_visible_windows: bool,
}
