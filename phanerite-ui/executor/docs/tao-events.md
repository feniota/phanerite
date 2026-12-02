# Tao 事件使用说明

本文对应当前 `phanerite-executor` 的 ECS 事件接口，基于 Taao 0.1。内部 `tao_event` 模块将平台输入转换成
`bevy_ecs::event::Event`，通过公共 `phanerite_executor::event::{window, device, lifecycle}` 导出。Tao 类型通过 `taao::tao`
引用。

## 快速开始

`Application::run(init)` 接收 Bevy 初始化系统，在其中使用 `Commands::add_observer` 注册同步 observer。`On<E>` 来自 Bevy
ECS：

```rust
use bevy_ecs::prelude::*;
use phanerite_executor::{Application, event::{Shutdown, window::{CloseRequested, MouseInput, Resized}}};
use taao::tao::event::{ElementState, MouseButton};

fn init(mut commands: Commands) {
    commands.add_observer(|event: On<MouseInput>| {
        if event.button == MouseButton::Left && event.state == ElementState::Pressed {
            println!("窗口 {:?} 按下鼠标左键", event.window_id);
        }
    });
    commands.add_observer(|event: On<Resized>| {
        println!("窗口 {:?} 尺寸变为 {:?}", event.window_id, event.size);
    });
    commands.add_observer(|_: On<CloseRequested>, mut commands: Commands| {
        commands.trigger(Shutdown);
    });
}

fn main() {
    Application::new().run(init).expect("Application failed");
}
```

此片段展示注册和退出方式；创建窗口、初始化渲染器并请求首次重绘的完整示例见 [tao_observe.rs](../examples/tao_observe.rs)
。运行方式：`cargo run -p phanerite-executor --example tao_observe`。

窗口事件包含 `window_id`，上述 observer 监听所有窗口。只处理某个窗口时需在回调中比较该字段。当前平台事件是普通 Bevy `Event`
，没有实现按 UI 节点命中测试、捕获、冒泡或停止传播。

## 输入与分发过程

```text
Tao 平台事件 → Taao 异步事件流 → EventSource → StreamScheduler
                                                   ↓
                                     内部路由 → world.trigger(E)
                                                   ↓
                                         Bevy On<E> observer
                                                   ↓
                                             world.flush()
后台任务 → AsyncCommands → 命令通道 ──────────────────↑
```

平台输入直接转换并触发对应的类型化事件，不会额外触发原始 `taao::event::EventKind`。当前没有原始事件监听接口，也没有
`EventHandle::observe`、`emit`、`try_emit` 或 `pump`。手动触发类型化事件只按自身类型处理，不会再次进行平台路由。

observer 是同步 Bevy 系统，可以使用 `Res`、`ResMut`、`Query`、`Commands` 等系统参数；不要依赖多个 observer 的执行顺序。耗时工作应移到后台
executor，完成后通过 `AsyncCommands` 提交回 World，而不是在 observer 中阻塞或同步等待命令结果。

平台事件与异步命令按合并流逐项处理，每个输入处理后 flush。命令通道是无界的；平台输入与异步命令之间没有统一的全局提交顺序。

## 窗口事件：`event::window`

本节所有类型都包含 `window_id: tao::window::WindowId`。表中只列出其余字段；`—` 表示没有其他字段。类型名通常对应 Tao
`WindowEvent` 的同名变体。

### 窗口状态与文件

| 类型                   | 其他字段                                                       | 含义                                                     |
|------------------------|----------------------------------------------------------------|----------------------------------------------------------|
| `Resized`              | `size: PhysicalSize<u32>`                                      | 窗口客户区尺寸变化，单位为物理像素                       |
| `Moved`                | `position: PhysicalPosition<i32>`                              | 窗口位置变化，保留 Tao 的物理坐标                        |
| `CloseRequested`       | —                                                              | 收到关闭请求；路由本身不关闭窗口或退出应用               |
| `Destroyed`            | —                                                              | 窗口已销毁                                               |
| `Started`              | —                                                              | 窗口生命周期进入 started 状态，Tao 主要在 Android 上提供 |
| `Suspended`            | —                                                              | 窗口生命周期暂停，Tao 在 Android/iOS 上提供              |
| `Resumed`              | —                                                              | 窗口生命周期恢复，Tao 在 Android/iOS 上提供              |
| `Stopped`              | —                                                              | 窗口生命周期停止，Tao 主要在 Android 上提供              |
| `Focused`              | `focused: bool`                                                | 获得或失去焦点                                           |
| `DroppedFile`          | `path: PathBuf`                                                | 文件被拖放到窗口；多个文件可产生多条事件                 |
| `HoveredFile`          | `path: PathBuf`                                                | 文件拖动到窗口上方                                       |
| `HoveredFileCancelled` | —                                                              | 文件拖动离开或取消                                       |
| `ScaleFactorChanged`   | `scale_factor: f64`、`suggested_inner_size: PhysicalSize<u32>` | DPI 缩放比例及建议客户区尺寸变化                         |
| `ThemeChanged`         | `theme: tao::window::Theme`                                    | 系统主题变化                                             |
| `DecorationsClick`     | —                                                              | 窗口装饰区域被点击，Tao 当前仅在 Windows 上提供          |

`PhysicalSize` 和 `PhysicalPosition` 来自 `tao::dpi`，`PathBuf` 来自 `std::path`。事件保留物理单位；需要逻辑单位时，使用对应窗口的缩放比例转换。

`ScaleFactorChanged` 是拥有数据所有权的通知。`suggested_inner_size` 是值拷贝，不能像同步 Tao 回调中的 `&mut PhysicalSize`
那样修改平台回调的尺寸。Taao 将此输入包装为 `EventKind::TaoScaleFactorChanged`，本模块再转换为上述类型。

### 键盘、鼠标与触摸

| 类型               | 其他字段                                                              | 含义                             |
|--------------------|-----------------------------------------------------------------------|----------------------------------|
| `ReceivedImeText`  | `text: String`                                                        | 收到文本输入                     |
| `KeyboardInput`    | `device_id: DeviceId`、`event: KeyEvent`、`is_synthetic: bool`        | 窗口键盘输入，包括是否为合成事件 |
| `ModifiersChanged` | `modifiers: ModifiersState`                                           | Shift、Ctrl 等修饰键状态变化     |
| `CursorMoved`      | `device_id: DeviceId`、`position: PhysicalPosition<f64>`              | 光标在客户区中的物理位置变化     |
| `CursorEntered`    | `device_id: DeviceId`                                                 | 光标进入窗口                     |
| `CursorLeft`       | `device_id: DeviceId`                                                 | 光标离开窗口                     |
| `MouseWheel`       | `device_id: DeviceId`、`delta: MouseScrollDelta`、`phase: TouchPhase` | 鼠标滚轮或触控板滚动             |
| `MouseInput`       | `device_id: DeviceId`、`state: ElementState`、`button: MouseButton`   | 鼠标按钮按下或释放               |
| `TouchpadPressure` | `device_id: DeviceId`、`pressure: f32`、`stage: i64`                  | 触控板压力变化                   |
| `AxisMotion`       | `device_id: DeviceId`、`axis: AxisId`、`value: f64`                   | 窗口收到设备轴输入               |
| `Touch`            | `touch: tao::event::Touch`                                            | 触摸点状态、位置等数据           |

`ModifiersState` 来自 `tao::keyboard`，其余表内的非基础输入类型来自 `tao::event`。

`MouseScrollDelta` 可能是按行滚动的 `LineDelta`，也可能是按物理像素滚动的 `PixelDelta`，处理时需要区分。跟踪修饰键状态请监听
`ModifiersChanged`；当前鼠标事件不包含 `modifiers` 字段。

`MouseInput` 只包含按钮状态，不包含光标位置。需要点击位置时，可结合相同窗口的 `CursorMoved` 保存的位置。这里尚未生成
`Click`、`PointerDown`、拖拽或双击等 UI 语义事件；这些需要上层结合命中测试和交互状态生成。

## 原始设备事件：`event::device`

本节所有类型都包含 `device_id: tao::event::DeviceId`，不包含 `window_id`。

| 类型          | 其他字段                                  | 含义                                     |
|---------------|-------------------------------------------|------------------------------------------|
| `Added`       | —                                         | 输入设备加入                             |
| `Removed`     | —                                         | 输入设备移除                             |
| `MouseMotion` | `delta: (f64, f64)`                       | 原始鼠标相对移动量，不是窗口内的光标位置 |
| `MouseWheel`  | `delta: MouseScrollDelta`                 | 原始滚轮输入                             |
| `Motion`      | `axis: AxisId`、`value: f64`              | 原始设备轴输入                           |
| `Button`      | `button: ButtonId`、`state: ElementState` | 原始设备按钮输入                         |
| `Key`         | `event: RawKeyEvent`                      | 原始键盘输入                             |
| `Text`        | `codepoint: char`                         | 原始文本字符                             |

表内非基础类型来自 `taao::tao::event`。窗口输入和设备输入是不同事件，例如 `window::MouseWheel` 与 `device::MouseWheel`
需要分别监听。可通过模块名避免名称冲突：

```rust
use bevy_ecs::prelude::*;
use phanerite_executor::event::{device, window};

fn init(mut commands: Commands) {
    commands.add_observer(|event: On<window::MouseWheel>| {
        println!("窗口滚动: {:?}", event.delta);
    });
    commands.add_observer(|event: On<device::MouseMotion>| {
        println!("设备移动: {:?}", event.delta);
    });
}
```

Tao 将设备事件定义为独立于窗口焦点的原始输入，实际投递能力取决于平台。同一物理操作可能同时产生窗口事件和设备事件，两者的
`device_id` 不保证相同；不要将它们直接当作两次 UI 操作。

## 事件循环事件：`event::lifecycle`

这些类型不共享统一字段，完整字段如下。

| 类型                  | 字段                               | 当前 Taao 来源                            |
|-----------------------|------------------------------------|-------------------------------------------|
| `NewEvents`           | `cause: tao::event::StartCause`    | Taao 0.1.3 过滤，不会自然到达             |
| `UserEvent`           | 无                                 | Taao 内部唤醒事件被过滤，不会自然到达     |
| `MainEventsCleared`   | 无                                 | Taao 0.1.3 过滤，不会自然到达             |
| `RedrawRequested`     | `window_id: tao::window::WindowId` | 窗口重绘请求                              |
| `RedrawEventsCleared` | 无                                 | Taao 0.1.3 过滤，不会自然到达             |
| `LoopDestroyed`       | 无                                 | Taao 0.1.3 过滤，不会自然到达             |
| `Opened`              | `urls: Vec<url::Url>`              | 外部资源打开应用，取决于平台              |
| `Reopen`              | `has_visible_windows: bool`        | 应用被重新打开，Tao 当前仅在 macOS 上提供 |

被过滤的类型仍然可以手动 `trigger`，但定义了类型不代表平台源会投递它。尤其不能依赖 `LoopDestroyed` 执行退出清理。

## 运行期间增删 observer

observer 是 ECS 实体。初始化或同步 observer 内使用 Bevy `Commands`；需要在后台任务中注册时，直接使用
`AsyncWorld` 系统参数，由 `spawn` 向任务传入异步命令句柄：

```rust
use bevy_ecs::prelude::*;
use phanerite_executor::{context::AsyncWorld, event::window};

fn init(world: AsyncWorld) {
    world.spawn(async |mut commands| {
        let id = *commands
            .add_observer(|event: On<window::Focused>| {
                println!("焦点状态: {}", event.focused);
            })
            .await
            .recv()
            .await?;

        // 在不再需要监听时，通过实体 ID 移除 observer。
        commands.with_commands(move |mut commands| {
            commands.entity(id).despawn();
        }).await.recv().await?;
        Ok::<(), phanerite_executor::async_world::CommandOutputError>(())
    }).detach();
}
```

第一次 `.await` 仅发送命令；`CommandOutput::recv().await` 等待 World 应用命令，并返回拥有所有权的 `Box<Entity>` 或
`Box<()>`。丢弃结果不会取消操作。不要在 World 所在线程同步等待结果；异步闭包及返回值须满足 `Send + 'static`
，不能携带借用的系统参数。具体命令语义见 [模块说明](modules.md)。

## 自定义事件与退出

自定义事件使用 Bevy 的 `Event` derive，无需单独注册类型：

```rust
use bevy_ecs::prelude::*;

#[derive(Event)]
struct RefreshRequested;

fn init(mut commands: Commands) {
    commands.add_observer(|_: On<RefreshRequested>| {
        println!("刷新请求");
    });
    commands.trigger(RefreshRequested);
}
```

后台任务使用 `commands.trigger(RefreshRequested).await` 提交，必要时继续 `.recv().await` 等待应用。`AsyncCommands` 还支持
`trigger_with`、`with_commands` 等接口；它们不绕过 World 线程。

`CloseRequested` 只是通知，默认不会关闭窗口或退出应用。触发 `phanerite_executor::event::Shutdown` 后，应用内部 observer
发出退出信号，主调度器和后台 executor 的运行 Future 结束。退出不是命令排空或后台任务完成的保证；请在触发前完成必要清理。渲染器注册也不会自动安装关闭清理
observer。

## 平台限制

Taao 0.1.4 的平台事件缓冲容量为 256，满时新事件会覆盖最旧事件；这与无界异步命令通道不同。因此耗时 observer
可能导致平台输入丢失。平台事件的可用性和顺序遵循 Tao，路由不会补齐平台缺失的事件。

当前不支持的窗口和设备事件会记录警告；顶层 Tao 事件的未覆盖分支仍为 `todo!()`，不能假定所有未来变体都能安全忽略或通过原始监听器收到。

## 对应源码

- [路由实现](../src/tao_event/routing.rs)
- [事件源与调度器](../src/async_world/dispatcher.rs)
- [异步命令](../src/async_world/command.rs)
- [窗口事件类型](../src/tao_event/window.rs)
- [设备事件类型](../src/tao_event/device.rs)
- [事件循环类型](../src/tao_event/lifecycle.rs)
- [应用运行与退出](../src/app/mod.rs)
- [完整 Tao 监听示例](../examples/tao_observe.rs)
