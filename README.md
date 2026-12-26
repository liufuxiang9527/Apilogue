# Apilogue

对标 Postman 的本地优先、离线可用的桌面端 API 调试工具，使用 **Rust + GPUI** 构建。

> 当前阶段：**静态 UI 原型**（7 个界面，严格按 `docs/design/` 的设计稿实现；仅页面导航与主题切换可交互，网络请求 / 脚本 / 持久化等尚未接入）。

## 文档

- 需求清单（唯一需求来源）：[`docs/FEATURES.md`](docs/FEATURES.md)
- UI 设计规范与 7 个界面设计稿：[`docs/design/DESIGN.md`](docs/design/DESIGN.md)
- 开发约定：[`AGENTS.md`](AGENTS.md)

## 运行静态原型

前置条件：Windows 10/11、Rust stable ≥ 1.101（MSVC 工具链 + Visual Studio Build Tools）。

```powershell
# 首次拉取依赖时如直连 crates.io 不通，可走本机代理：
# $env:CARGO_HTTP_PROXY = "http://127.0.0.1:7890"
cargo run -p apilogue-app
```

### 原型可交互导航

| 操作 | 效果 |
|---|---|
| 标题栏 `Apilogue` Logo | 返回「01 请求工作区」 |
| 左侧「集合 / 环境」分段 | 切换「01 请求工作区」↔「02 环境与变量」 |
| 集合列表右上角 `+` | 打开「05 导入与迁移」 |
| 响应区「测试 3/3」标签或底部测试条 | 打开「04 集合运行器与测试」 |
| 运行器标签「创建用户」 | 返回工作区 |
| 侧栏底部「WebDAV 已同步」卡片 / 标题栏设置图标 | 打开「03 WebDAV 同步设置」 |
| 设置侧栏「外观与语言」 | 打开「07 外观与语言」 |
| 主题卡片「深邃午夜 / 晨光白」 | **实时切换深色 / 亮色主题**（全局生效） |
| 状态栏版本号 `v0.6.2` | 打开「06 在线更新弹窗」（点关闭 / 跳过 / 取消返回） |

### 开发调试开关

启动时可通过环境变量直达指定界面或主题（仅静态原型阶段使用）：

```powershell
$env:APILOGUE_START  = "workspace|env|runner|import|webdav|appearance|update"
$env:APILOGUE_THEME  = "dark|light"
cargo run -p apilogue-app
```

窗口截图（用于回归对比，需先 `cargo build -p apilogue-app`）：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/shot.ps1 -Start workspace -Theme dark -Out shot.png
```

## 静态原型包含的页面

| # | 界面 | 主题（设计稿） | 需求覆盖 |
|---|---|---|---|
| 01 | 请求工作区 | 深色 | 集合树、多标签、请求构建、响应查看、测试结果、WebDAV 状态 |
| 02 | 环境与变量 | 亮色 | 环境管理、Secret 掩码、作用域解析、变量预览、变量引用 |
| 03 | WebDAV 同步设置 | 深色 | 连接配置、同步范围/冲突策略、远端目录布局、状态与日志 |
| 04 | 集合运行器与测试 | 深色 | 迭代进度、执行队列、断言明细、Console |
| 05 | 导入与迁移 | 亮色 | Postman 导入预览、兼容性报告、导入模式、凭据剔除 |
| 06 | 在线更新弹窗 | 深色 | 版本说明、签名校验、下载进度、默认检查提示 |
| 07 | 外观与语言 | 深色 | 主题卡片、实时预览、显示与语言、主题 Token、后续主题计划 |

全部界面支持深色 / 亮色两套主题（见 `docs/design/DESIGN.md` §3.5）。

## 工程结构

```
apilogue/
├─ crates/apilogue-app/
│  ├─ build.rs                  # 扫描 themes/*.json 生成主题注册表（新增主题只加 JSON）
│  ├─ themes/midnight.json      # 深邃午夜（默认，深色）
│  ├─ themes/daylight.json      # 晨光白（亮色）
│  └─ src/
│     ├─ main.rs                # 入口：1568×968 无边框窗口
│     ├─ app.rs                 # 状态机（View）、标题栏、状态栏、弹窗宿主
│     ├─ theme.rs               # 主题注册表 / Token 解析
│     ├─ ui.rs                  # 共享 UI 原语（按钮、标签、方法徽章、卡片…）
│     ├─ icons.rs               # 内联 SVG 图标（与设计稿一致）
│     └─ screens/               # 7 个静态页面 + 共用设置侧栏
├─ scripts/shot.ps1             # 启动指定界面并抓图（Windows）
└─ docs/                        # 需求、设计规范、设计稿源文件与导出图
```

## 当前范围说明

- 已实现：7 个页面的完整静态布局与视觉、页面导航、深/亮主题实时切换、更新弹窗开关。
- 尚未实现（后续迭代）：真实 HTTP 请求与响应、变量替换与编辑、脚本与断言、集合运行器逻辑、WebDAV 同步、导入解析、在线更新逻辑、偏好持久化等。
- 主题系统已按 M18 资源化：`crates/apilogue-app/themes/<id>.json` 提供 Token 与语法配色，由 `build.rs` 自动嵌入注册表；新增主题只需添加 JSON 文件（并在设置页加入对应入口/卡片）。
