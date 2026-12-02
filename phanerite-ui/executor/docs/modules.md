# 模块职责与运行流程

`phanerite-executor` 使用 Bevy ECS 管理应用状态和 observer，使用 Taao 驱动平台事件循环，并通过 wgpu 绘制窗口。事件使用说明见 [Tao 事件](tao-events.md)。

## 公共模块

| 模块 | 职责与主要接口 |
|------|----------------|
| `app` | `Application` 初始化 ECS World、GPU instance 和 executor，并运行平台事件循环；`Application` 也从 crate 根导出 |
| `context` | 导出系统参数 `AsyncWorld`，以及通过 `Res<T>` 获取的资源 `AsyncCommands`、`BackgroundExecutor`、`GpuInstance`、`TaaoSubmitter`；另导出退出 Future 类型 `Exit` |
| `async_world` | `AsyncWorld` 启动带命令句柄的后台任务；`AsyncCommands` 向 World 所在线程提交命令，`CommandOutput` 返回执行结果，`CommandOutputError` 表示结果未送达；事件合并与调度类型为内部实现 |
| `event` | 导出 `window`、`device`、`lifecycle` 下的类型化平台事件及应用退出事件 `Shutdown`；监听使用 Bevy 的 `On<E>` 和 `Commands::add_observer` |
| `window` | `Window` 持有原生窗口，`WindowBuilder` 通过 Taao 创建窗口；`WindowRender` 作为 ECS Component 持有 GPU 资源，`window::render` 提供绘制选项和自定义内容接口 |

`tao_event`、`utils` 和 `app::context` 是内部模块；请通过上表中的公共路径使用。当前没有 `Context`、`EventHandle`、`EventReceiver` 或独立的通用事件 dispatcher API。

## 启动与调度

`Application::new().run(init)` 接收一个 Bevy 初始化系统，默认使用 2 个后台线程。`run_with_threads(init, count)` 可以设置数量；传入 `0` 时，后台 executor 由本地 executor 驱动，不创建后台线程。`configure_gpu(InstanceDescriptor)` 在运行前配置共享 GPU instance。

应用先插入共享资源及 `Shutdown` observer，再在 Taao 事件循环内运行一次 `init` 并 flush 初始化命令。随后调度器合并平台事件与异步命令：

```text
Taao 平台事件 ──────────────────────────→ WorldEvent::TaaoEvent
AsyncWorld::spawn → 后台任务 → AsyncCommands → 命令通道 → WorldEvent::AsyncCommand
                                                  ↓
                                      StreamScheduler（World 所在线程）
                                                  ↓
                                类型化事件 world.trigger / 命令 apply
                                                  ↓
                                            world.flush()
```

合并器交替优先轮询输入源，一侧结束后继续处理另一侧；两类输入之间没有统一的全局提交顺序。调度器处理每个输入后 flush World，并在下一轮检查退出信号。这里没有自动执行每帧 schedule；需要时显式提交 `run_schedule`。

## 异步访问 World

初始化系统或 observer 直接声明 `world: AsyncWorld` 系统参数，通过 `world.spawn(async |mut commands| { ... })` 启动后台任务。闭包收到可克隆的 `AsyncCommands`，通过无界通道向 World 所在线程发送拥有所有权的命令。`AsyncWorld` 本身不是 Resource；需要单独获取命令句柄时，可从 `Res<AsyncCommands>` 克隆。

```rust
use phanerite_executor::context::AsyncWorld;

fn init(world: AsyncWorld) {
    world.spawn(async |mut commands| {
        let entity = commands.spawn_empty().await.recv().await
            .expect("World stopped before entity creation");
        println!("Created entity {entity:?}");
    }).detach();
}
```

`spawn` 在调用线程执行闭包以构造 Future，随后由后台 executor 轮询 Future。Future 及其输出须满足 `Send + 'static`，不能捕获借用的系统参数。返回的 `Task` 可以等待结果，或调用 `.detach()` 让任务独立运行；直接丢弃未 detach 的任务会取消任务。应用退出不保证后台任务完成。

命令有两个完成阶段：

```rust
// 位于后台异步任务中，commands 为 AsyncCommands。
let output = commands.spawn_empty().await; // 命令已发送。
let entity = *output.recv().await?;        // 命令已应用，取得 Box<Entity> 中的 ID。
```

`CommandOutput::recv()` 返回 `Result<Box<O>, CommandOutputError>`；错误使用 `thiserror` 定义，并保留底层通道错误作为 source。丢弃结果句柄不会取消命令；未执行的命令被丢弃时，接收结果会失败。命令通道关闭后继续提交会 panic。不要在 World 所在线程同步等待结果，否则该线程无法执行正在等待的命令。

接口覆盖实体、资源、observer、事件、系统和 schedule 操作。需要原生实体 builder 或多个关联操作时，使用 `with_commands(move |commands| ...)`；闭包在 World 所在线程执行，内部队列应用后才返回结果。闭包及返回值必须满足 `Send + 'static`，借用 World 的值或实体 builder 不能从闭包中返回；应返回拥有所有权的 `Entity` 等数据。`append` 接收拥有所有权的 `CommandQueue`。

`Exit` 提供 `is_exited()` 和 `race(future)`，但当前 `Application` 不将它作为公共资源插入 World；应用退出入口是 `commands.trigger(Shutdown)`。退出不保证排空异步命令或等待后台任务完成，必要的清理应在触发退出前完成。

## 窗口与绘制

一个实体对应一个原生窗口，组件按需组合：

| 组件 | 职责 |
|------|------|
| `Window` | 持有 `Arc<TaoWindow>`，提供原生窗口操作 |
| `WindowRender` | 持有 surface、adapter、device、queue、surface 配置和清屏颜色 |
| `RenderContent` | 持有实现 `RenderContentImpl` 的自定义绘制对象，与 GPU 状态独立存储 |

后台任务使用 `Window::builder().build(&mut commands).await` 创建仅含 `Window` 的实体；使用 `.with_default_render()` 添加 GPU 渲染，或 `.with_render(options)` 指定选项。`commands` 是 `AsyncWorld::spawn` 传入的句柄，构建方法可变借用它，因此同一任务可继续提交其他命令。构建过程从 Resource 获取共享服务，在后台完成异步初始化，再一次插入组件并等待执行，返回 `Entity`。渲染窗口在组件插入完成后自动请求首次重绘。原生窗口创建失败时使用 `expect` panic；提交和 GPU 初始化错误向调用方返回。

`Application` 在初始化系统运行前注册一次全局重绘 observer 和一次尺寸变化 observer。重绘按 `Window.window.id()` 查找目标实体，联合查询 `Window`、`WindowRender`、可选的 `RenderContent`；无需 `WindowRender::register`。尺寸变化只为匹配窗口请求重绘，具体 surface 配置由帧流程处理。全局 observer 不随窗口数量增加。

只有 `Window` 时不绘制；添加 `WindowRender` 后默认清屏为白色；添加 `RenderContent` 后在清屏之后执行自定义绘制。帧流程按配置、获取帧、清屏、自定义绘制、提交、呈现的顺序执行。零尺寸窗口跳过绘制，尺寸变化时重新配置 surface 和内容。不自动连续请求下一帧。

自定义绘制使用 `WindowRenderOptions::default().with_content(|device, queue, config| ...)`，工厂返回实现 `RenderContentImpl: Send + Sync + 'static` 的对象，在初始 GPU 格式确定后创建。工厂产物保存为独立的 `RenderContent` 组件。没有工厂时不插入该组件。内容在首次绘制前及 surface 重新配置时收到 `configure`；自定义 pass 使用 `LoadOp::Load` 保留背景。

可通过 ECS 移除内容组件，使窗口只清屏；也可插入 `RenderContent::new(content)` 替换内容，再通过原生窗口请求重绘。内容必须使用目标渲染器的 device 创建资源；新内容会在首次绘制前配置。修改 GPU/surface 选项后可调用 `window::render::configure(&window, &mut render, content)` 显式更新配置。

`WindowRender::encode(encoder, target, content)` 编码清屏和可选内容，`render(target, content)` 编码并提交；两者接受 `Option<&mut RenderContent>`，不获取或呈现 surface 帧。完整示例见 [自定义绘制](../examples/custom_render.rs)。

应用负责决定 `CloseRequested` 是退出应用还是销毁单个窗口实体。despawn 窗口实体释放全部窗口、GPU 和内容组件；外部保留的原生窗口 `Arc` 仍可能延长窗口寿命。完整用法见 [窗口示例](../examples/create_window.rs)。

## 运行示例与构建文档

在仓库根目录执行：

```sh
cargo run -p phanerite-executor --example create_window
cargo run -p phanerite-executor --example tao_observe
cargo run -p phanerite-executor --example custom_render
cargo doc -p phanerite-executor --no-deps
```
