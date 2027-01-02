# 窗口内品牌标识主题渲染设计(v2)

> 日期:2027-01-02 · 状态:待用户批准
> **v1 废止**:v1 的 Win32 运行时图标 / 托盘更新 / EXE 嵌入方案按用户决定废止——系统托盘、快捷方式、任务栏、资源管理器、EXE 一律保持 Windows 默认图标;只有应用窗口内页面上渲染的品牌标识跟随主题色。

## 意图与为什么

用户决定:OS 级图标保持默认,窗口内渲染的图标才主题化。现状(侦察结论):

- 窗口内品牌标识共三处:标题栏 `tb-logo`(`app.rs` ~33567,`Ic::LogoA` 字母标)、首次启动引导头部(`onboarding.rs` ~141,同 `LogoA`)、「关于」页 hero(`about.rs` ~62-73,`Ic::Terminal` 通用图标)。
- 图标体系在 `icons.rs`(`Ic` 枚举 → 内联 SVG,24 网格),约定与 `docs/design/mockups/icons.js` 同步。
- 主题 token 对内置与自定义主题必然齐全(45 个强制 schema),取色无需回退分支。

目标:把已设计的 `>_` 终端提示符标识(`docs/design/icon/apilogue-icon.svg`)作为窗口内品牌标识,颜色全部取自当前主题 token,切主题(含自定义)即时生效。

## 非目标 / 反目标

- 不动托盘(`tray.rs`)、不嵌 EXE、不调 `WM_SETICON`、不做运行时栅格化(v1 全部废止)。
- 不删 `Ic::LogoA`(替换后成 dead code;按 AGENTS.md 只提及不删)。
- 不改 `docs/design/icon/` 的 SVG / .ico 主源(品牌资产保留)。
- 不改主题系统。

## 设计

### 新图标变体

`icons.rs` 新增 `Ic::Prompt`:

```
<path d="M6 6.2 11.6 12 6 17.8M13.8 17.8H18" stroke-width="2.4"/>
```

Chevron + 下划线坐标与 master SVG 逐字一致;圆头圆角复用 `icon()` 包装器默认属性。按仓库约定同步在 `docs/design/mockups/icons.js` 增加 `i-prompt`。

### Token 映射(三处统一)

| 部位 | token | 说明 |
|---|---|---|
| 底板背景 | `panel_2` | master 的 `panel_2 → bg` 渐变在 token 里退化为单色,跨主题稳定 |
| 内描边 | `line_2` | 仅 ≥42px 的引导 / 关于页绘制;26px 标题栏不画(构建者自决) |
| 字形 | `accent` | midnight 的 `accent` #34D399 与 master 字形渐变同源 |

### 三处替换

1. **标题栏**:`icon_box(Ic::LogoA, t.on_accent, 16., 26., 8., t.accent)` → `icon_box(Ic::Prompt, t.accent, 16., 26., 8., t.panel_2)`。
2. **引导头部**:`icon_box(Ic::LogoA, t.accent_text, 22., 42., 12., t.accent_soft)` → 42px 圆角块 `panel_2` 底 + `line_2` 1px 描边 + `Ic::Prompt` `t.accent` 22px。
3. **关于页 hero**:52px 块由 `accent_soft`/`accent_line`/`Ic::Terminal` → `panel_2` 底 + `line_2` 描边 + `Ic::Prompt` `t.accent` 26px。

### 为什么不需要门控

GPUI 在主题切换时以新 `Tokens` 重渲染,所有颜色在 render 时取自 `t`,主题切换天然即时生效;无 Win32 调用、无签名门控、无每帧开销问题。

## 测试与验收

- `cargo test --workspace` 全绿。
- 实机:启动查看三处标识;切 5 套内置主题逐一观察跟随;导入自定义主题(改 accent 为醒目色)验证字形即时变色。
- `icons.js` 同步:人工比对(仓库约定,无自动检查)。

## 构建者自决项

圆角 / 描边具体参数、标题栏小尺寸是否描边、字形尺寸微调;不影响接口与验收。