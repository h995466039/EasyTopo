# Iced 0.14 软件窗口实测接口记录

以下来自本机 `/tmp/easytopo-iced-probe` 的编译与真实窗口运行，供桌面实现直接复用。

## 依赖与启动

```toml
iced = { version = "=0.14.0", default-features = false, features = [
    "tiny-skia", "thread-pool", "image-without-codecs", "canvas", "advanced-shaping"
] }
```

```rust
iced::application(boot, update, view)
    .title(|_| "EasyTopo".to_owned())
    .window(iced::window::Settings {
        size: Size::new(1440.0, 974.0), // macOS 内容区约 1440×900，启动后须按真实 Resized 复核
        ..Default::default()
    })
    .subscription(subscription)
    .run()
```

- 请求外层 `size=1440×900` 时，macOS 26.6.2 实际内容区为 `1440×826`、scale factor `2`；为得到 Spec 的 `1440×900` 内容区，需要在 macOS 补 74 点标题栏并在首个 `Resized` 后验证。
- `window::events()` 提供 `Opened`、`Resized(Size)`、`Rescaled(f32)`、`Focused/Unfocused`、`FileDropped` 等；不广播 `RedrawRequested`。
- `window::frames()` 返回 `Subscription<Instant>`。该 `Instant` 在 `RedrawRequested` 创建时打点，随后执行 UI 更新与 `interface.draw`，广播给 `frames()`，最后软件 compositor 调用 `present`。
- Iced 没有 present 完成后的公开事件。`frames()` 消息进入下一次 `update` 时可作为“上一轮 draw/present 调用已完成”的应用侧代理上界；不能证明 WindowServer 扫描输出。
- `window::scale_factor(id)`、`window::size(id)`、`window::close(id)` 返回 Task。
- `window::screenshot(id)` 返回 `Task<window::Screenshot>`；结果含 `rgba`、物理 `size`、`scale_factor`。它执行一次完整离屏软件重绘，可用于首屏像素证据与保存 PNG，但不等于平台呈现追踪。

## Canvas

```rust
canvas::Canvas::new(ProgramImpl::new(...))
    .width(Length::Fill)
    .height(Length::Fill)
```

- `canvas::Program::update(&self, &mut State, &canvas::Event, Rectangle, mouse::Cursor)` 接收 `Window`、`Mouse`、`Keyboard` 事件；`bounds` 为逻辑点。
- 需要应用级状态更新时，在 `update` 返回 `canvas::Action::publish(message)`；`Action::request_redraw()` 可主动请求重绘。
- `draw(...) -> Vec<canvas::Geometry>`；`Frame::fill_rectangle` 与 `Frame::draw_image(bounds, &Handle)` 均已实测。
- `Handle::from_rgba(width, height, bytes)` 创建图像。tiny-skia 图块若合成为不透明背景，RGBA 不涉及透明预乘歧义，可直接传入。
- `window::screenshot` 实测全窗 `2880×1652`、`19,031,040` 字节，颜色与 RGBA 顺序正确。

## 软件栈核对

`iced_renderer → iced_tiny_skia 0.14.1 → softbuffer 0.4.8`，直接依赖 `tiny-skia 0.11.4`。目标 `aarch64-apple-darwin` 的 normal/build 实际构建图中 `iced_wgpu`、`wgpu`、`wgpu-bare`、`metal`、`glutin`、`glow`、`ash` 匹配数均为 0。

## 对 M0 回放的影响

- 以 `window::frames()` 消息在 `update` 中的实际处理时刻记录软件提交侧代理；同时保存其附带 `Instant` 和 Canvas 当前已绘制代次。
- 只有 Canvas 已绘制代次覆盖输入集合时才消费待呈现输入；空白、旧帧和缓存未补齐帧不消费。
- 正式平台扫描输出追踪留作后续硬件/桌面验收，M0 报告必须写明代理边界。
