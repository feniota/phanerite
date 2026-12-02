//! Global observers for window redraws and resize notifications.

use super::{RenderContent, WindowRender, render_frame};
use crate::event::{lifecycle::RedrawRequested, window::Resized};
use crate::window::Window;
use bevy_ecs::observer::On;
use bevy_ecs::system::Query;

pub(crate) fn redraw(
    event: On<RedrawRequested>,
    mut query: Query<(&Window, &mut WindowRender, Option<&mut RenderContent>)>,
) {
    for (window, mut render, content) in &mut query {
        if window.window.id() == event.window_id {
            render_frame(
                window,
                &mut render,
                content.map(|content| content.into_inner()),
            );
        }
    }
}

pub(crate) fn resized(event: On<Resized>, query: Query<(&Window, &WindowRender)>) {
    for (window, _) in &query {
        if window.window.id() == event.window_id {
            window.window.request_redraw();
        }
    }
}
