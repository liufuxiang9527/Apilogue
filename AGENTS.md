# AGENTS.md

## 仓库现状

- 处于**静态 UI 原型 + 核心请求链路**阶段：`docs/` 是需求与设计稿；代码有 3 个 crate：
  - `crates/apilogue-app`：Rust + GPUI 的 7 个页面（`screens/*.rs` 对应设计稿 01–07）；
  - `crates/apilogue-core`：无 UI/无网络 —— 请求模型、`{{变量}}` 替换、请求准备/校验、演示数据（11 个单测）；
  - `crates/apilogue-http`：reqwest blocking 传输 —— 发送、超时、错误分类、charset 解码（7 个单测）。
- `docs/FEATURES.md` §5 里的 `apilogue-script / storage / sync / updater / cli` 仍未创建。
- 可交互范围：页面导航、深/浅主题切换、更新弹窗开关；**主工作区**（01）的 URL 输入（可编辑，支持 `{{变量}}` 与回车发送）、方法按钮循环切换、发送请求、Loading/成功/错误响应展示（真实 JSON 高亮 + 滚动、charset 解码、状态/耗时/大小/版本）。其余页面与按钮仍是静态展示（响应 Headers/Raw 标签、环境编辑、WebDAV、Runner、导入等未接真实逻辑）。

## 构建与运行

- 工具链：Rust stable **≥ 1.101**（`gpui-macros 0.3` 需要 `trim_prefix_suffix`，1.96 会 E0658）；Windows 需 MSVC BuildTools。
- 本机首次 `cargo fetch/build` 若访问 crates.io 超时，先设 `$env:CARGO_HTTP_PROXY='http://127.0.0.1:7890'`（系统代理端口）；依赖现已缓存。
- 命令：`cargo build -p apilogue-app`、`cargo run -p apilogue-app`（dev profile 为依赖开 `opt-level=3`，见根 `Cargo.toml`）；测试：`cargo test -p apilogue-core -p apilogue-http`（18 个单测，含本地 TCP mock server 的真实 HTTP 收发/超时/GBK 解码）。
- 演示真实发送：`APILOGUE_BASE_URL=http://127.0.0.1:<port>` 可覆盖内置环境变量 `{{base_url}}`（默认 `https://api.apilogue.dev` 是示例域名，直接发会连接失败——正常）；请求体目前固定为 `apilogue_core::DEFAULT_BODY_JSON` 加 `Accept`/`X-Tenant-Id` 头（暂无 Headers/Body 编辑器）。
- 视觉回归：`powershell -ExecutionPolicy Bypass -File scripts/shot.ps1 -Start <workspace|env|runner|import|webdav|appearance|update> -Theme <dark|light> -Out <png>`；它启动 exe 并用 `PrintWindow` 截图（必须先 `cargo build`）。
- 直达调试：`APILOGUE_START`、`APILOGUE_THEME` 环境变量可指定初始界面 / 主题（见 `app.rs::new`）。

## 代码结构与约定（crates/apilogue-app）

- `src/main.rs`：1568×968 无边框窗口（`appears_transparent: true`），初始化 `gpui_kit::init` + `AllAssets`。
- `src/app.rs`：`ApilogueApp { view, theme, show_update }`；`View::Main(MainScreen::{Workspace,Environment,Runner,Import})` / `View::Settings(SettingsTab::{WebDav,Appearance})`；渲染标题栏、状态栏、弹窗层并分发 `screens::*::render`。
- `src/theme.rs` + `themes/*.json` + `build.rs`：`build.rs` 自动嵌入 `themes/*.json` 生成注册表；`tokens(ThemeMode)` 解析为 `Tokens`。**新增主题 = 新增 JSON，勿把颜色写回代码**；改 token 后两个主题都要重新截图检查。
- `src/ui.rs`：共享原语（`txt/mono/paragraph/button/pill/tag/method_tag/icon_btn/card/section_label/...`）。所有组件颜色取 `Tokens` 字段，不要硬编码色值（极少数主题色板/预览缩略图除外）。
- `src/icons.rs`：自绘内联 SVG（`Ic` 枚举 → `Icon::default().data(svg)`），与 `docs/design/mockups/icons.js` 对应；不要用 emoji 当图标。
- `src/screens/*.rs`：每个文件对应一张设计稿（`workspace`=01、`environment`=02、`webdav`=03、`runner`=04、`import`=05、`update`=06、`appearance`=07）；`settings_common.rs` 提供设置页侧栏与 `page_head`。
- 请求链路：`app.rs::send_request` → `apilogue_core::prepare(&RequestSpec, &vars)`（返回 `PreparedRequest` + 未定义变量 warnings）→ `cx.background_spawn(async move { apilogue_http::send(&prepared) })` → `cx.spawn` 里 `this.update(cx, ...)` 写回 `ResponseState::{Sample,Loading,Success,Error}` → `workspace.rs::response_panel` 按状态分发。
- 注意 `apilogue-http` 用的是 **reqwest::blocking**（内部自带 Tokio runtime），不要改成 async reqwest 直接 `.await` 在 GPUI 执行器里（会因缺少 Tokio reactor 报错/panic）；如要换 async 需配独立 Tokio runtime。
- `workspace.rs` 里 `Input::new(&app.url_input)` 来自 `gpui_kit::component::input`；`InputState` 在 `ApilogueApp::new(window, cx)` 创建，回车发送通过 `cx.subscribe_in` 监听 `InputEvent::PressEnter`。动态响应体在 `workspace.rs`：`body_to_lines`（JSON→行/Token 或原始文本）→ `code_scroll`（`overflow_y_scroll`，大响应截断上限 `MAX_BODY_CHARS`/`MAX_RENDER_LINES`）。

## GPUI 易踩坑

- 可点击元素必须 `.id("唯一id")` 后再 `.cursor_pointer().on_click(cx.listener(|this, _, _, cx| { ...; cx.notify(); }))`；没有 `.id()` 调 `on_click` 编译不过。
- 布局/样式：`.w/h/size(px(…))`、`.px()/.py()/.p()/.gap()` 接受 `px(…)`；border 有 `.border_1()` + `.border_color()`、`.border_b_1()` 等；下划线/左侧高亮条用 `position: absolute` 子元素，不要依赖不存在的分边颜色。
- Flex 子项里的 `nowrap` 文本（`txt/normal/semibold`）会把 `min-width: auto` 撑到内容宽度：固定宽度列里的换行/截断容器必须加 `.min_w(px(0.))`（参考 `import.rs` 的 `aside` 与 tip 卡），否则右栏会溢出窗口。
- 需要换行的中文用 `paragraph()`（不设 nowrap）；单行截断用 `.overflow_hidden() + .text_ellipsis()` 并放在 `.min_w(px(0.))` 的 flex 容器里。
- 字体：界面 `Microsoft YaHei UI`（根节点 `font_family` 继承），等宽 `Consolas`（`ui.rs::MONO_FONT`）；图标尺寸通过 `Icon::with_size(px(…))`。
- 多段富文本一行内混排用多个 `row()` 子节点（或 `paragraph(format!(...))` 整段），不要在一个 `txt()` 里拼接多色。
- 写颜色透明度用 `rgba(0xRRGGBBAA)` / `alpha_hex(0xRRGGBB, a)`，`Tokens` 里已是 `Rgba`（可 `.into()` 为 `Hsla`）。
- 点击发送等异步提交统一在 `cx.background_spawn`（阻塞任务）→ `cx.spawn(async move |this, cx| { let r = task.await; this.update(cx, |this, cx| { ...; cx.notify(); }); })` 模式，见 `app.rs::send_request`。
- GPUI `Input` 要用 `.appearance(false).bordered(false).focus_bordered(false)` 嵌进自定义容器，并显式设置 `.text_size/.font_family/.text_color`；其 `InputState::value(cx)` 读取当前文本。
- `apilogue-core` 未定义模板变量时保留 `{{name}}` 并在 URL 解析时被 percent-encode（`{{x}}` → `%7B%7Bx%7D%7D`），同时返回 warning；修改相关逻辑时同步更新 `apilogue-core` 单测。

## 需求单一来源

- 产品 Apilogue：对标 Postman 的桌面端 API 调试工具，技术栈 Rust + GPUI。
- `docs/FEATURES.md` 是唯一需求来源，模块 M1–M17、条目编号（如 `REQ-24`、`DAV-09`、`I18N-03`、`SCR-18`）会跨章节被引用。
- 改需求时：保持已有 ID 稳定（追加新 ID 或标废弃，不要重排/复用）；同步更新总览表、里程碑（§4）、受影响章节，顶部版本号 +1，并在 §13 变更记录追加一行。
- 优先级定义：P0 = MVP 必做；P1 = 第二阶段；P2 = 增强；P3 = 远期 / 可选。
- 文档全部使用简体中文，功能表格式为 `| ID | 功能 | 说明 | 优先级 |`。

## 已确认决策（别按“常规 Postman 做法”改回去）

以下均记录在 `docs/FEATURES.md` §7「已确认决策」，未经用户明确要求不要推翻：

- **无云端账号**：不做注册/登录、自有云同步、团队协作（M12 明确不做）。跨设备只靠「配置数据导出/导入」或「WebDAV 同步」。
- **WebDAV 核心进 MVP**：`DAV-01~09`、`DAV-16`、`DAV-19`、`DAV-21`、`DAV-22` 为 P0；自动同步、增量、多设备、锁等留 P2；端到端加密、远端快照回滚 P3。
- **多语言默认简体中文**：内置 zh-CN（默认）+ en-US，设置内即时切换；「跟随系统语言」是 P2 可选项且默认关闭。
- **主题可扩展**：内置深色（默认）/ 亮色可切换；主题以 `themes/<id>.json` 资源定义、注册表驱动，后续新增更多主题不改业务代码（M18；设计稿见 `DESIGN.md` §3.5 与 07 界面）。
- **Postman 脚本导入后必须不改即可运行**：`SCR-13`、`SCR-18`、`SCR-21`、`IO-14` 均为 P1，沙箱兼容范围不能随意缩水。
- **在线更新**：更新检查默认开启（可关闭）；遥测与崩溃上报默认完全关闭。**无 Apple Developer 账号**，macOS 只发未签名 ZIP 并说明 Gatekeeper 风险。
- **性能/系统下限已确认**（§8）：启动 ≤ 2s、空闲内存 ≤ 250MB、Win10 1903+、macOS 12+ 等，改目标需先确认。
- MVP 目前包含：基础 HTTP 调试、变量、导入导出、本地持久化、WebDAV 同步核心；脚本与测试、在线更新仍在 P1。

## 远程仓库与提交

- 同一分支 `main` 必须**同步推送到两个远程**，缺一不可：
  - `origin` → GitHub：https://github.com/liufuxiang9527/Apilogue.git（旧地址 `await-ll/Apilogue` 已重定向到此，勿改回）
  - `gitee` → Gitee：https://gitee.com/await_liu/Apilogue.git
- 每次提交后执行：`git push origin main` 和 `git push gitee main`（`main` 的上游跟踪 `origin/main`；Gitee 侧分支名也是 `main`，不要按 Gitee 默认提示改成 `master`）。
- 只推了一个远程视为未完成。
- 本机 GitHub 直连会超时，仓库本地配置里已为 `github.com` 单独设置系统代理（`git config --get http.https://github.com/.proxy`，值 `http://127.0.0.1:7890`）；换机器/代理端口变化时需重新配置。Gitee 直连即可。

## UI 设计稿

- 实现任何界面之前先读 `docs/design/DESIGN.md`：设计 token / 主题系统（M18，深色默认 + 亮色，资源驱动可扩展）、组件约定、7 个界面的索引及对应需求 ID。
- `docs/design/mockups/*.html` + `styles.css` + `icons.js` 是设计稿源文件，`docs/design/screens/*.png` 是 2x 导出图。
- 改设计后运行 `powershell -ExecutionPolicy Bypass -File docs/design/render.ps1` 重新导出（依赖本机 Chrome/Edge），并同步更新 `DESIGN.md`。
- 视觉基线：深色为主、亮色共用 token；主色为薄荷绿 `#34D399`；界面文案默认简体中文；图标只用线性 SVG（`icons.js`），不用 emoji；不要改回 Postman 橙色风格。

## 约定

- 追加式修改需求清单，不删除历史变更记录（§13）。
- 涉及安全、签名、数据格式的条目在 §5（技术映射）、§9（数据格式）、§11（发布分发）有交叉引用，改动时三处一起核对。
