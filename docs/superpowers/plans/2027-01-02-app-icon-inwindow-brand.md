# 窗口内品牌标识主题渲染实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把 `>_` 终端提示符标识引入窗口内三处品牌位(标题栏 / 引导 / 关于页),颜色全部取自当前主题 token;OS 级图标保持默认。

**Architecture:** `icons.rs` 新增 `Ic::Prompt`(24 网格,坐标与 `docs/design/icon/apilogue-icon.svg` 逐字一致),按仓库约定同步 `docs/design/mockups/icons.js`;三个 screen 文件各替换一处,颜色取 `Tokens` 字段。GPUI 主题切换天然重渲染,无需门控。

**Tech Stack:** Rust / GPUI(gpui_kit)/ 实机验证用 `scripts/shot.ps1`

**Spec:** `docs/superpowers/specs/2027-01-02-app-icon-theme-rendering-design.md`

## Global Constraints

- 几何:`<path d="M6 6.2 11.6 12 6 17.8M13.8 17.8H18" stroke-width="2.4"/>`,圆头圆角复用 `icon()` 包装器。
- Token 映射:底板 `panel_2`、内描边 `line_2`(仅 ≥42px 处)、字形 `accent`。
- 不删 `Ic::LogoA`(dead code 只提及);不动 `tray.rs` / `build.rs` / docs 的 SVG 与 .ico。

## Review Focus

- 亮色主题下 `panel_2` 底 + `accent` 字形对比是否可辨(daylight `panel_2` #F1F5F9 vs `accent` #059669)→ Task 2 实机 light 截图。
- `icons.js` 与 `icons.rs` 路径数据必须逐字一致 → Task 1 验证步骤 grep 比对。

---

### Task 1: Ic::Prompt 与 icons.js 同步

**Files:**
- Modify: `crates/apilogue-app/src/icons.rs`(枚举 + `body()`)
- Modify: `docs/design/mockups/icons.js`(`i-terminal` 行后加 `i-prompt`)

- [ ] **Step 1:** `icons.rs` 枚举 `LogoA` 后加 `Prompt`;`body()` 加对应 arm(上述 path)。
- [ ] **Step 2:** `icons.js` 第 38 行后加 `<symbol id="i-prompt" viewBox="0 0 24 24"><path d="M6 6.2 11.6 12 6 17.8M13.8 17.8H18" stroke-width="2.4"/></symbol>`。
- [ ] **Step 3:** 验证:grep 两文件,断言 path `d` 字符串逐字一致;`cargo build -p apilogue-app` 通过。
- [ ] **Step 4:** Commit `feat(app): 新增 Ic::Prompt 终端提示符图标并同步 mockups`。

### Task 2: 三处替换与实机验证

**Files:**
- Modify: `crates/apilogue-app/src/app.rs`(~33567 标题栏)
- Modify: `crates/apilogue-app/src/screens/onboarding.rs`(~141 引导头部)
- Modify: `crates/apilogue-app/src/screens/about.rs`(~62-73 hero)

- [ ] **Step 1:** 标题栏:`icon_box(Ic::LogoA, t.on_accent, 16., 26., 8., t.accent)` → `icon_box(Ic::Prompt, t.accent, 16., 26., 8., t.panel_2)`。
- [ ] **Step 2:** 引导头部:`icon_box(Ic::LogoA, t.accent_text, 22., 42., 12., t.accent_soft)` → 42px 圆角 12 块 `bg(t.panel_2)` + `border_1().border_color(t.line_2)` + `icon(Ic::Prompt, t.accent, 22.)`。
- [ ] **Step 3:** 关于页 hero:块底 `t.accent_soft`→`t.panel_2`、描边 `t.accent_line`→`t.line_2`,图标 `Ic::Terminal, t.accent_text, 24.` → `Ic::Prompt, t.accent, 26.`。
- [ ] **Step 4:** `cargo test --workspace` 全绿。
- [ ] **Step 5:** 实机截图(`scripts/shot.ps1`):workspace+dark(引导头部)、about+dark、about+light;目检三处标识与主题跟随。
- [ ] **Step 6:** Commit `feat(app): 窗口内品牌标识改用主题色终端提示符标识`。