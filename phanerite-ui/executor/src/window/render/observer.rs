//! Systems called by the platform callback for redraws and resize notifications.

use super::{RenderContent, WindowRender, render_frame};
use crate::window::Window;
use bevy_ecs::system::{In, Query};
use taao::tao::window::WindowId;

pub(crate) fn redraw(
    In(window_id): In<WindowId>,
    mut query: Query<(&Window, &mut WindowRender, Option<&mut RenderContent>)>,
) {
    for (window, mut render, content) in &mut query {
        if window.window.id() == window_id {
            render_frame(
                window,
                &mut render,
                content.map(|content| content.into_inner()),
            );
        }
    }
}

pub(crate) fn resized(In(window_id): In<WindowId>, query: Query<(&Window, &WindowRender)>) {
    for (window, _) in &query {
        if window.window.id() == window_id {
            window.window.request_redraw();
        }
    }
}
