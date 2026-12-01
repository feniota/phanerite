//! Event registration and renderer lifetime management.

use super::WindowRender;
use crate::async_world::command::AsyncCommands;
use crate::tao_event::lifecycle::RedrawRequested;
use bevy_ecs::observer::On;
use bevy_ecs::system::Query;

impl WindowRender {
    /// Registers drawing for this window and removes both listeners on its close
    /// request. Registration consumes the renderer; it does not request a redraw.
    pub async fn register(self, cmd: &mut AsyncCommands) {
        cmd.spawn(self).await;
        cmd.add_observer(
            |event: On<RedrawRequested>, query: Query<&mut WindowRender>| {
                for mut render in query {
                    if event.window_id == render.window_id {
                        render.render_frame();
                    }
                }
            },
        )
        .await;
    }
}
