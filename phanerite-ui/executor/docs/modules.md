# 模块职责与运行流程

`phanerite-executor` 使用 Bevy ECS 管理应用状态和 observer，使用 Taao 驱动平台事件循环，并通过 wgpu 绘制窗口。事件使用说明见 [Tao 事件](tao-events.md)。

## 公共模块

| 模块 | 职责与主要接口 |
|------|----------------|
| `app` | `Application` 初始化 ECS World、GPU instance 和 executor，并运行平台事件循环；`Application` 也从 crate 根导出 |
| `context` | 导出可供初始化系统通过 `Res<T>` 获取的 `AsyncWorld`、`BackgroundExecutor`、`GpuInstance`、`TaaoSubmitter`；另导出退出 Future 类型 `Exit` |
| `async_world` | `AsyncCommands` 向 World 所在线程提交命令，`CommandOutput` 返回执行结果；`EventSource`、`WorldEvent`、`StreamScheduler` 合并和处理事件源 |
| `event` | 导出 `window`、`device`、`lifecycle` 下的类型化平台事件及应用退出事件 `Shutdown`；监听使用 Bevy 的 `On<E>` 和 `Commands::add_observer` |
| `window` | `Window` 持有原生窗口，`WindowBuilder` 通过 Taao 创建窗口；`WindowRender` 作为 ECS Component 持有 GPU 资源，`window::render` 提供绘制选项和自定义内容接口 |

`tao_event`、`utils` 和 `app::context` 是内部模块；请通过上表中的公共路径使用。当前没有 `Context`、`EventHandle`、`EventReceiver` 或独立的通用事件 dispatcher API。

## 启动与调度

`Application::new().run(init)` 接收一个 Bevy 初始化系统，默认使用 2 个后台线程。`run_with_threads(init, count)` 可以设置数量；传入 `0` 时，后台 executor 由本地 executor 驱动，不创建后台线程。`configure_gpu(InstanceDescriptor)` 在运行前配置共享 GPU instance。

应用先插入共享资源及 `Shutdown` observer，再在 Taao 事件循环内运行一次 `init` 并 flush 初始化命令。随后调度器合并平台事件与异步命令：

```text
Taao 平台事件 ──────────────────────────→ WorldEvent::TaaoEvent
后台任务 → AsyncWorld::commands() → 命令通道 → WorldEvent::AsyncCommand
                                                  ↓
                                      StreamScheduler（World 所在线程）
                                                  ↓
                                类型化事件 world.trigger / 命令 apply
                                                  ↓
                                            world.flush()
```

合并器交替优先轮询输入源，一侧结束后继续处理另一侧；两类输入之间没有统一的全局提交顺序。调度器处理每个输入后 flush World，并在下一轮检查退出信号。这里没有自动执行每帧 schedule；需要时显式提交 `run_schedule`。

## 异步访问 World

初始化系统可调用 `Res<AsyncWorld>::commands()` 获取可克隆的 `AsyncCommands`，交给 `BackgroundExecutor.executor.spawn(...).detach()` 中的异步任务。它不提供跨线程借用 `&mut World`，而是通过无界通道发送拥有所有权的命令。

命令有两个完成阶段：

```rust
// 位于后台异步任务中，commands 为 AsyncCommands。
let output = commands.spawn_empty().await; // 命令已发送。
let entity = *output.recv().await?;        // 命令已应用，取得 Box<Entity> 中的 ID。
```

`CommandOutput::recv()` 返回 `Result<Box<O>, async_channel::RecvError>`。丢弃结果句柄不会取消命令；未执行的命令被丢弃时，接收结果会失败。命令通道关闭后继续提交会 panic。不要在 World 所在线程同步等待结果，否则该线程无法执行正在等待的命令。

接口覆盖实体、资源、observer、事件、系统和 schedule 操作。需要原生实体 builder 或多个关联操作时，使用 `with_commands(move |commands| ...)`；闭包在 World 所在线程执行，内部队列应用后才返回结果。闭包及返回值必须满足 `Send + 'static`，借用 World 的值或实体 builder 不能从闭包中返回；应返回拥有所有权的 `Entity` 等数据。`append` 接收拥有所有权的 `CommandQueue`。

`Exit` 提供 `is_exited()` 和 `race(future)`，但当前 `Application` 不将它作为公共资源插入 World；应用退出入口是 `commands.trigger(Shutdown)`。退出不保证排空异步命令或等待后台任务完成，必要的清理应在触发退出前完成。

## 窗口与绘制

在后台任务中，通过 `Window::builder().build(&submitter).await` 创建窗口，其中 `submitter` 来自 `TaaoSubmitter.submitter`。通过 `WindowRender::new(&window, &instance).await` 或 `new_with_options` 创建渲染器，`instance` 来自 `GpuInstance.instance`。

`render.register(&mut commands).await` 消耗渲染器，提交生成 `WindowRender` 实体及注册 `RedrawRequested` observer 的命令。observer 查询渲染器，并根据 `window_id` 绘制目标窗口。此方法只等待命令发送，不等待应用，也不请求首次重绘。首次 `window.window.request_redraw()` 前应等待后续同一命令通道中的命令结果，作为此前注册已完成的确认；完整写法见 [窗口示例](../examples/create_window.rs)。

当前每次 `register` 都会新增一个查询全部渲染器的 observer；多窗口应用需注意重复注册可能导致重复绘制。注册不会安装关闭清理逻辑，也不返回渲染器实体 ID。应用负责处理关闭请求；若需单独释放某个窗口的渲染器，可通过 ECS 查询并移除对应实体，同时释放持有的原生窗口句柄。

重绘时会检查物理尺寸，零尺寸跳过绘制，尺寸变化时重新配置 surface。默认绘制白色背景。应用可监听 `Resized` 请求重绘，但不会自动持续请求下一帧。

自定义绘制使用 `WindowRenderOptions::default().with_content(|device, queue, config| ...)`。工厂在 GPU 初始化完成、surface 格式确定后调用一次，返回实现 `RenderContent: Send + Sync` 的对象，持续持有 pipeline、buffer 和纹理等资源。每帧清屏后调用 `render`，向同一个 encoder 添加命令；自定义 pass 使用 `LoadOp::Load` 保留背景。surface 重新配置时调用 `configure`，以更新依赖尺寸或格式的资源。

`WindowRender::encode` 只编码命令；`render` 编码并提交到调用方提供的纹理视图，不负责 surface 获取和呈现。完整示例见 [自定义绘制](../examples/custom_render.rs)。

## 运行示例与构建文档

在仓库根目录执行：

```sh
cargo run -p phanerite-executor --example create_window
cargo run -p phanerite-executor --example tao_observe
cargo run -p phanerite-executor --example custom_render
cargo doc -p phanerite-executor --no-deps
```
