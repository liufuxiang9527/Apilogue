# AGENTS.md

## 仓库现状

- 处于需求梳理与 UI 设计阶段：仓库里只有 `README.md`、`AGENTS.md`、`docs/FEATURES.md` 和 `docs/design/`（UI 设计规范 + HTML/CSS 设计稿 + PNG），**还没有任何源码、Cargo workspace、CI 或测试**。
- 不要假设构建/测试命令可用；脚手架落地后再把真实命令写进本文件。
- `docs/FEATURES.md` §5 的工程结构（`crates/apilogue-*`）与技术选型只是**建议方案**，不是已存在的代码。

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
