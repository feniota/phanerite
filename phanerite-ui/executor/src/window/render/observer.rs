//! Event registration and renderer lifetime management.

use super::WindowRender;
use crate::async_world::AsyncCommands;
use crate::tao_event::lifecycle::RedrawRequested;
use bevy_ecs::observer::On;
use bevy_ecs::system::Query;

impl WindowRender {
    /// Submits this renderer as an entity and adds a redraw observer that queries
    /// all renderers. Consumes the renderer without waiting for command application
    /// or requesting a redraw. Window closure and entity cleanup are caller-owned.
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
