# Apilogue UI 设计稿

> 依据：`docs/FEATURES.md`（v0.6）
> 定位：对标 Postman 的本地优先、离线可用的桌面端 API 调试工具（Rust + GPUI）
> 画布：1600 × 1000 逻辑像素，2x 导出（PNG 3200 × 2000）

设计语言：**Calm Midnight Console** —— 深夜蓝墨底色、1px 冷灰描边、终端薄荷绿主操作色、语义化 HTTP 方法色。深色为主（开发者长时间盯屏），亮色主题共用同一套语义 token。界面默认简体中文，全部文案为可外置的 i18n key 占位（见 M17）。主题系统（M18）内置「深邃午夜 / 晨光白 / 高对比度 / 暖色护眼 / OLED 纯黑 / 跟随系统」，所有颜色与代码高亮由主题资源驱动，后续可新增更多主题。

---

## 1. 界面总览

| # | 界面 | 主题 | 截图 | 覆盖需求 |
|---|---|---|---|---|
| 01 | 请求工作区（主界面） | 深色 | `screens/01-workspace-dark.png` | COL-02/07/10、REQ-01~09/12/19、RES-01/02/05/07/08、ENV-04/09、UX-02/04/05、DAV-08 |
| 02 | 环境与变量 | 亮色 | `screens/02-environments-light.png` | ENV-01~04/07/08/09/11/12/14、DATA、IO-15 |
| 03 | WebDAV 同步设置 | 深色 | `screens/03-webdav-sync.png` | DAV-01~09/13/16/19/21/22、SEC-01、UX-08 |
| 04 | 集合运行器与测试结果 | 深色 | `screens/04-runner-tests.png` | M5 SCR-04/07/10/12、M6 RUN-02/03/06/07、RES-07 |
| 05 | 导入与迁移（Postman 兼容性预览） | 亮色 | `screens/05-import-light.png` | IO-01/03/09/10/11/14/15/16、SCR-18/21、SEC-11 |
| 06 | 在线更新弹窗 | 深色 | `screens/06-update-dialog.png` | UPD-02/04/05/06/07/09、NFR-05 |
| 07 | 外观与语言（主题设置） | 深色 | `screens/07-appearance-theme.png` | THM-01~08/10/11、UX-04/08、I18N-04 |

<div>
  <img src="screens/01-workspace-dark.png" alt="请求工作区（深色）" width="49%">
  <img src="screens/02-environments-light.png" alt="环境与变量（亮色）" width="49%">
</div>
<div>
  <img src="screens/03-webdav-sync.png" alt="WebDAV 同步" width="49%">
  <img src="screens/04-runner-tests.png" alt="集合运行器" width="49%">
</div>
<div>
  <img src="screens/05-import-light.png" alt="导入与迁移（亮色）" width="49%">
  <img src="screens/06-update-dialog.png" alt="在线更新弹窗" width="49%">
</div>
<div>
  <img src="screens/07-appearance-theme.png" alt="外观与语言（主题设置）" width="72%">
</div>

---

## 2. 设计原则

1. **信息密度优先，而不是营销感**：这是高频操作的工具（Operate 模式）。紧凑行高（28–48px）、等宽字体承载数据、弱化装饰，让 URL、Header、JSON 成为视觉主角。
2. **语义化而非品牌化**：HTTP 方法、成功/失败/待处理、Secret 都用一致的颜色 + 图标 + 文本三重编码，不单靠颜色传递含义（可访问性）。
3. **状态始终可见**：顶栏「已同步 · 14:32」、侧栏底部 WebDAV 卡片、状态栏环境/编码/版本，让用户随时知道数据在哪、是否同步、当前环境。
4. **本地优先、无云端账号**：状态栏明示「离线优先 · 数据仅存本地」，设置页无登录/账号入口，同步只出现在 WebDAV。
5. **中文为默认语言**：所有界面以简体中文设计，按钮宽度、行高为中文与英文混合排版预留；long-form 英文文案按可换行/省略 + tooltip 处理。
6. **主题即资源**：颜色、阴影、代码高亮全部走语义 token；内置「深邃午夜（深色，默认）」「晨光白（亮色）」「高对比度」「暖色护眼」「OLED 纯黑」「跟随系统」，新增主题只加主题资源文件，不改业务代码（见第 3.5 节与 M18）。

---

## 3. 设计 Token

与 `mockups/styles.css` 中 `:root` / `[data-theme="light"]` 一一对应，实现时可映射到 GPUI 主题与 gpui-component 语义 token。

### 3.1 颜色

| 角色 | Token | 深色（默认） | 亮色 |
|---|---|---|---|
| 舞台背景 | `--stage` | `#070C16` | `#DFE6F0` |
| 应用背景 | `--bg` | `#0B1322` | `#F4F6FA` |
| 侧栏/导航 | `--sidebar` | `#0C1526` | `#FBFCFE` |
| 卡片/面板 | `--panel` | `#111C30` | `#FFFFFF` |
| 次级面板 | `--panel-2` | `#16233A` | `#F1F5F9` |
| 顶栏/状态栏 | `--chrome` | `#0A1220` | `#FBFCFE` |
| 描边 | `--line` / `--line-2` | `rgba(148,163,184,.14)` / `.24` | `rgba(15,23,42,.09)` / `.15` |
| 主文本 | `--text` | `#E8EFF9` | `#0F172A` |
| 次文本 | `--text-2` | `#B6C5DB` | `#334155` |
| 辅助文本 | `--text-muted` | `#8BA0BC` | `#5B6B82` |
| 弱文本 | `--text-faint` | `#60748F` | `#8695AA` |
| 品牌/主操作 | `--accent` | `#34D399`（按钮渐变 `#45E0AC → #2ECF97`，深色字 `#04261C`） | `#059669`（白字） |
| 主操作浅底 | `--accent-soft` | `rgba(52,211,153,.12)` | `rgba(5,150,105,.09)` |
| 成功 | `--ok` / `--ok-text` | `#34D399` / `#6EE7B7` | `#059669` / `#047857` |
| 警告 | `--warn` / `--warn-text` | `#FBBF24` / `#FCD34D` | `#D97706` / `#B45309` |
| 危险 | `--danger` / `--danger-text` | `#F87171` / `#FCA5A5` | `#DC2626` / `#B91C1C` |
| 代码背景 / 行号槽 | `--code-bg` / `--code-gutter` | `#091120` / `#0B1526` | `#FBFCFE` / `#F4F7FB` |
| 输入框 | `--input` | `#0A1424` | `#F8FAFC` |

**方法色 / 语义标签**（前景 + 12% 透明底）：

| 方法 | 深色前景 | 亮色前景 | 用途 |
|---|---|---|---|
| GET | `#34D399` | `#047857` | 读取请求、成功通过 |
| POST | `#FBBF24` | `#B45309` | 创建请求、当前运行请求 |
| PUT | `#60A5FA` | `#1D4ED8` | 更新、上传日志 |
| PATCH | `#C084FC` | `#7E22CE` | 局部更新、下载日志 |
| DELETE | `#F87171` | `#B91C1C` | 删除、失败 |
| WS | `#38BDF8` | `#0369A1` | WebSocket |

**JSON 语法高亮**：key `#93C5FD`、string `#86EFAC`、number `#FDBA74`、boolean/null `#C4B5FD`、标点 `#7D90AB`（亮色对应 `#1D4ED8 / #047857 / #C2410C / #7C3AED / #64748B`）。

### 3.2 字体

| 用途 | 字体栈 |
|---|---|
| 界面 | `"Segoe UI", "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC", sans-serif` |
| 等宽 / 数据 | `"Cascadia Code", "Cascadia Mono", "JetBrains Mono", Consolas, "Microsoft YaHei UI", monospace` |

字号阶梯：页面标题 18px/700、卡片标题 12.5px/700、正文 12.5–13px、辅助 11–11.5px、等宽数据 11–12.5px、KPI 20px/700 mono。正文行高 1.5–1.6，代码区行高 1.75–1.9。

### 3.3 圆角 / 间距 / 阴影

- 圆角：窗口 16、卡片 12、编辑器 10、输入框/按钮 8–9、小标签/徽章 4–6、胶囊 999。
- 间距：4 / 6 / 8 / 10 / 12 / 14 / 16 / 18 / 20 / 24 的 2px 网格；页面内边距 16×22。
- 阴影：窗口 `0 40px 90px -24px rgba(0,0,0,.7)`；主按钮绿色辉光 `0 8px 20px -8px rgba(52,211,153,.6)`；弹窗 `0 50px 100px -20px rgba(0,0,0,.75)`（亮色主题使用低对比阴影）。
- 图标：24×24 viewBox 的线性 SVG（Lucide 风格，`stroke-width 1.8`，无 emoji），见 `mockups/icons.js`。

### 3.4 布局骨架

- 应用窗口 1568 × 968（画布 1600 × 1000，四周 16px 展示留白）；`标题栏 44px` / `标签栏 40px` / `内容区自适应` / `状态栏 26px`。
- 主工作区：左侧栏 286px + 右侧内容；请求/响应默认上下分栏（请求 384px，响应自适应），可拖拽改为左右分栏（UX-02）。
- 设置页：左侧导航 226px + 右侧内容；WebDAV 内容区右侧信息列 382px。
- 亮色/深色共用布局与尺寸，只切换 token。

### 3.5 主题系统与扩展（M18）

| 主题 id | 名称 | mode | 使用位置 | 状态 |
|---|---|---|---|---|
| `midnight` | 深邃午夜 | `dark` | 01 / 03 / 04 / 06 / 07 | **默认**（P0） |
| `daylight` | 晨光白 | `light` | 02 / 05 | 内置（P0） |
| `system` | 跟随系统 | `auto` | 设置页主题卡片 | 内置（P1，按系统深浅色在 midnight / daylight 间实时切换，不可检测时回退 midnight） |
| `high_contrast` / `warm` / `oled` | 高对比度 / 暖色护眼 / OLED 纯黑 | `dark` | 设置页主题卡片 | 内置（P2，THM-11，新增主题资源即可） |
| 自定义主题包 | 导入 / 导出 | `dark` / `light` | 外观与语言页 | 已实现（THM-12，`.apilogue-theme.json` schema v1 + SHA-256 校验，同名覆盖前确认，可删除恢复默认） |

主题资源结构（`themes/<id>.json` 或 `.ron`，实现时按此建立类型）：

```jsonc
{
  "id": "midnight",
  "name": { "zh-CN": "深邃午夜", "en-US": "Midnight" },
  "mode": "dark",                       // dark | light，决定原生窗口控件明暗
  "tokens": {
    "bg": "#0B1322", "panel": "#111C30", "line": "rgba(148,163,184,.14)",
    "text": "#E8EFF9", "textMuted": "#8BA0BC", "accent": "#34D399",
    "ok": "#34D399", "warn": "#FBBF24", "danger": "#F87171",
    "method": { "get": "#34D399", "post": "#FBBF24", "put": "#60A5FA", "delete": "#F87171" }
  },
  "syntax": { "key": "#93C5FD", "string": "#86EFAC", "number": "#FDBA74", "boolean": "#C4B5FD" }
}
```

- 业务组件只读语义 token，禁止硬编码色值；切换主题时更新全局主题状态并重绘所有窗口，无需重启。
- 启动时在首帧前应用上次选择的主题，避免闪白；偏好持久化，可随配置数据包导出/导入携带。
- 可访问性基线：两套内置主题正文对比度 ≥ 4.5:1、非文本控件与焦点环 ≥ 3:1，状态同时用图标 + 文案表达。
- 外部主题包校验失败回退 `midnight` 并提示；主题定义不执行脚本、不引用外部资源。

---

## 4. 关键组件约定

| 组件 | 约定 |
|---|---|
| 标题栏 | 左：Logo + Apilogue + 工作区切换；中：全局搜索（`Ctrl K`）；右：同步状态、语言（简体中文）、设置、窗口控制（最小化/最大化/关闭，宽 44px） |
| 标签栏 | 请求标签带方法徽章、名称、关闭；未保存用 6px 琥珀色圆点；右侧环境选择器（绿点=当前环境，点击弹出 ENV-09 快速切换 / 变量值查看浮层：环境列表带启用/总数与激活勾选，下方「环境变量 / 全局变量」作用域标签切换当前变量值与全局变量（ENV-13），Secret 默认掩码并提供显示切换，右上环境作用域「管理环境」/ 全局作用域「编辑全局变量」入口；Esc / 遮罩关闭） |
| 集合树 | 文件夹组（展开箭头 + 彩色文件夹 + 计数）、请求行（方法徽章 + 名称）；选中行左侧 2px 高亮条 + 淡绿底 |
| URL 栏 | 方法下拉（96px）+ 等宽 URL 输入 + 主发送按钮（带下拉箭头）；下方变量提示条（ENV-07 / ENV-16）：已定义变量为薄荷绿软底 + Check 胶囊（Secret 带锁图标），未定义变量为琥珀警告胶囊（Alert + 「未定义」）；悬停胶囊弹出 `VariableTip` 显示来源（环境 / 集合 / 全局）、已定义或循环引用状态与当前值（Secret 恒掩码说明），未定义显示解释文案；切换环境 / 修改变量后即时刷新 |
| 请求标签页 | 参数 / 授权 / Headers / Body / 脚本 / 描述 / 设置；数量用等宽小徽章；选中项 2px 绿色下划线 |
| 最终请求预览 | REQ-21：请求工具栏「最终请求」（Eye 图标）打开宽 760px 模态（`req-preview-panel`）：头部图标/标题/说明；内容区顺序显示错误红卡或方法+解析后 URL、生效 Headers 列表、Body 字节数与文本/二进制 Hex 预览、黄色警告列表；footer「复制预览」+「关闭」；Esc / 遮罩关闭，不发送请求 |
| 请求描述 | 请求「描述」标签左右分栏：左侧等宽 Markdown 源码编辑器、右侧实时预览（`description-preview-scroll`）；预览支持标题 / 段落 / 列表 / 引用 / 代码块 / 分隔线 / 粗体 / 斜体 / 行内代码 / 链接，头部显示块数与字符数，空态「暂无描述」；标签非空显示 `MD` 徽章 |
| 响应工具栏 | 状态码胶囊（成功绿/失败红/3xx 警告）+ 耗时/大小/协议；二级标签 Body/Headers/Cookies/测试/耗时 + Pretty/Raw/Preview 分段控件 + 搜索框 |
| 测试结果 | 状态栏上方一行 3 个通过 chip + 汇总（3 通过 / 0 失败 / 14 ms）；Runner 中展开为可筛选列表，失败行红底并给出 expected/actual |
| 变量补全浮层 | ENV-06：输入 `{{` 在请求编辑区弹出宽 360px 候选面板（`var-completion-panel`）；每行 `{{变量名}}` + 值预览（Secret 恒掩码带锁）+ 来源标签（环境/集合/全局/动态）；↑↓ 循环选中并滚动、Enter 插入 `{{name}}` 且光标停在 `}}` 后、Esc / 点击外部关闭、点击行同样插入；空结果与底部计数/操作提示 |
| 变量表 | 启用勾选、变量名（mono）、**初始值（持久化）**（mono，140px，占位「持久化初始值（用于导出 / 持久化镜像）」）、**当前值（本地）**（mono，140px，占位「本地当前值（运行时生效）」，Secret 时两列均掩码 + 眼睛图标）、类型标签（默认/Secret）、说明、行末更多操作（ENV-10 双列；集合配置弹窗变量表同为双列 110px）；ENV-14 未使用变量在说明列右侧显示琥珀色「未使用」标签；底部「添加变量」虚线行与「清理未使用 (N)」/「批量编辑」按钮（无未使用时不显示清理按钮）；「批量编辑」打开 ENV-03 文本模式模态（`KEY=VALUE` 每行一个、`#` 注释忽略、Secret 掩码保持原值、解析错误红条显示行号） |
| 请求设置 | REQ-16：`设置` 标签单列可滚动表单——超时输入、最大重定向（1–50）、跟随重定向开关、TLS/SSL 证书校验开关、HTTP 代理输入、HTTP 版本 chips（自动 / HTTP/1.1 / HTTP/2）；每项带说明文字，按请求独立保存 |
| 表单字段 | 11px 标签 + 34px 输入框；密码类统一带锁 + 显隐图标；连接成功使用淡绿成功条 + 「测试连接」次按钮 |
| 弹窗 | 遮罩 `rgba(4,9,18,.62)` + 3px 模糊；弹窗宽 584px，圆角 16，左上渐变图标 + 标签/标题/元信息；底部左「跳过此版本」、右主次按钮 |
| Cookie 管理器 | 宽 940px 模态：头部 Cookie 图标 + 「Cookie 管理器」+ 数量 tag + 自动 Cookie Jar 开关；工具栏筛选 / 显示隐藏值 / 清除会话 / 清空全部；46px 列表行（名称与值、域名、路径、类型与属性、过期时间、编辑 / 删除）；底部添加 / 编辑表单（名称 / 值 / 域名 / 路径 + 主按钮）；值默认掩码 `••••••`，会话与持久用琥珀 / 绿色胶囊区分 |
| 代码片段弹窗 | 宽 920px 模态：头部代码图标 + 「生成代码片段」+ 当前语言 tag；6 个语言 chip（Rust / JS fetch / JS axios / Python / Go / Java，激活为 accent 软底 + Check）；警告条（未定义变量 / 缺失文件）；带行号的只读等宽代码预览（最大高 390px，上下与左右可滚动）；底部提示 + 主按钮「复制代码」（已复制时 Check + 「已复制」）/「关闭」 |

---

## 5. 各界面设计说明

### 01 请求工作区（深色）

- 请求工具栏提供「格式化 / 压缩 / 最终请求 / 复制为 cURL / 生成代码」：点击「最终请求」弹出预览模态，展示变量、Path Variables、授权与 Cookie Jar 应用后的 URL / Headers / Body 与警告，不产生真实请求；可一键复制预览文本。
- 展示核心闭环：集合树定位「创建用户」→ POST `{{base_url}}/v1/users` → 发送 → `201 Created` + 128 ms + 1.24 KB → Pretty JSON + 3 项断言全部通过。
- 变量自动补全（ENV-06）：在 URL / Headers / Body / 授权 / Path Variables / Query Params / form 字段 / 脚本中输入 `{{` 弹出变量候选浮层，输入继续过滤、↑↓ 选择、Enter 或点击插入完整 `{{变量名}}` 且光标停在末尾，Esc 或点击外部关闭；Secret 候选值恒为 `••••••••`，动态变量标为「动态 / 发送时自动生成」。
- 脚本 API 自动补全（SCR-15）：Pre-request / Tests 编辑器输入 `pm.` 或 `pm.<前缀>` 时弹出同一 360px 补全浮层（`var-completion-panel`），标题变为 `Code` 图标 +「脚本 API 补全」，右侧显示 `14 个 pm API` 或 `「pm.te」· N 个匹配」；候选行显示等宽 API 名（如 `pm.test`）、中文说明与 `API` 强调标签，Enter / 点击把已输入的 `pm.<前缀>` 替换为完整 API 名，↑↓ 选择、Esc 关闭；`{{` 变量补全优先于 `pm.` 补全。
- 变量高亮：URL 栏下方变量提示条把当前请求引用（URL / Path Variables / Headers / 生效请求体 / 脚本 / 生效授权）渲染为胶囊：已定义变量 `{{base_url}}`、`{{api_version}}`、`{{tenant_id}}` 为薄荷绿底 + Check，未定义变量为琥珀警告胶囊并标注「未定义」，Secret 变量带锁图标且悬停提示恒掩码；悬停已定义胶囊显示来源与当前值（ENV-07）。切换环境后提示条与悬停值立即更新（ENV-16）。标签栏右侧显示当前环境「开发环境」，点击后展开环境快速切换器与当前变量值查看器（ENV-09：宽 420px 浮层，环境行显示启用 / 总数与激活高亮，变量行显示启用/禁用、Secret 掩码与「显示 Secret」切换、空值占位，底部提示生效顺序）。
- 顶栏与状态栏同时给出 WebDAV 同步状态（「已同步 · 14:32」/「坚果云 · 2 分钟前」），符合 WebDAV 进 MVP 的决策。
- 侧栏底部留出「WebDAV 已同步」卡片与刷新按钮，手动同步入口显眼但不过度抢眼。
- 响应示例（MOCK-01 / MOCK-09）：响应工具栏快照按钮后新增两个 24px 图标按钮：`res-example-save`（Package，保存当前成功响应为示例；非成功响应淡色）与 `res-examples-open`（File，当前请求有示例时强调色）；底部状态条在刚保存示例时显示 Package 图标 +「已保存响应示例「…」」。管理弹窗为 920px 宽（`examples-backdrop` / `examples-panel`，max 640px）：头部 Package 图标 +「响应示例」+ 请求路径与「已保存 N / 20 个示例 · 切换 / 重命名 / 删除」；左侧 250px 列表（状态码徽章 2xx 绿 / ≥400 红 / 其他中性、名称、耗时与保存时间、单行响应体摘要；选中 `accent_soft` + `accent_line`，未选 `panel_2`），右侧详情（名称输入 + Secondary「保存名称」按钮、状态胶囊与耗时 / 时间 / 字符数 tag、`bg_2` 响应头列表、`code_bg` 等宽响应体预览、DangerSoft「删除示例」按钮）；空态居中 Package 图标与引导说明；底部说明 + Ghost「关闭」。
- **文件夹授权继承（REQ-14）**：请求授权胶囊 `auth-inherit` 文案为「继承文件夹 / 集合」；选择继承时下方信息卡显示真实来源与摘要（「继承文件夹「外部接口」的授权：Bearer Token」或「继承集合「订单服务」的授权：…」，未配置时提示所属文件夹与集合均未配置）；解析顺序 最近文件夹 → 上级文件夹 → 集合。文件夹配置弹窗（标题「文件夹配置」，副标题含 脚本 / 授权 / 描述 · 执行顺序：集合 → 文件夹 → 请求）新增「授权」标签（`coll-tab-auth`），选项为「继承上级 / Bearer Token / Basic Auth / API Key / OAuth 2.0」，其余表单（字段、Token 缓存、OAuth2 授权码 / 设备码流程按钮）与集合授权面板一致，仅在文件夹存在 `Bearer / Basic / API Key / OAuth 2.0` 时覆盖集合授权；保存按钮「保存配置」写回文件夹并持久化 / 加密凭据。
- 授权 OAuth 2.0（SEC-06）：授权标签胶囊行新增 `OAuth 2.0`（`auth-oauth2`，激活为 `accent_soft` + Check）；表单依次为 Token 端点 URL（520px 宽）、Client ID / Client Secret 两列、Scope（可选），下方 `panel` 卡片「令牌缓存（加密保存在 state.json）」：Lock 图标 + 状态文字（未获取 / 已缓存 + 有效期 UTC / 已过期将自动刷新）+ Soft Refresh「获取 Token」与 Secondary Trash「清除令牌」按钮、`ok_soft` / `danger_soft` 反馈条与说明；集合配置弹窗「授权」页使用同款布局（`cauth-kind-oauth2`）。
- **OAuth 2.0 边界流程（REQ-29）**：OAuth2 面板在原 Scope 下方新增两行——授权端点 URL（授权码流程）与设备授权端点 URL（设备码流程）双列输入、回调端口（宽 210px）与「交互式授权流程（REQ-29）」按钮行（`req-oauth-authcode-open` / `req-oauth-device-open`，集合面板 `cauth-oauth-*`，均为 30px Secondary 按钮带 Link / Globe 图标）；hint 文案说明本地回调端口占用自动顺延、手动粘贴回退与设备码无需回调端口。
  - **NTLM（REQ-13）**：授权标签与集合 / 文件夹授权面板 chip 行新增 `NTLM`（`auth-ntlm` / `cauth-kind-ntlm`）；表单复用用户名（标签注明 `DOMAIN\user 或 user@domain`）/ 密码双列输入与说明（401 NTLM 自动 NTLMv2 握手、Type1 → Type2 → Type3）；徽章显示 `NTLM`，摘要显示 `NTLM（NTLMv2）`。
- **Hawk（REQ-13）**：授权标签与集合 / 文件夹授权面板 chip 行新增 `Hawk`（`auth-hawk` / `cauth-kind-hawk`；chip 行支持 `flex_wrap` 以容纳全部授权类型）；表单为 Auth ID / Auth Key 双列、Algorithm（宽 180px）/ ext（可选）双列与说明；徽章显示 `Hawk`，摘要显示 `Hawk（algorithm）`。
- **Digest Auth（REQ-13）**：授权标签与集合 / 文件夹授权面板 chip 行新增 `Digest Auth`（`auth-digest` / `cauth-kind-digest`）；表单复用既有用户名 / 密码双列输入与说明（RFC 7616，401 后自动重试，MD5 / SHA-256 / -sess / qop auth / auth-int）；徽章显示 `Digest`，摘要显示 `Digest Auth`。
- **JWT Bearer（REQ-13）**：授权标签与集合 / 文件夹授权面板 chip 行新增 `JWT Bearer`（`auth-jwt-bearer` / `cauth-kind-jwt-bearer`）；表单为 JWT Token（`flex_1`）+ Header 前缀（宽 180px，默认 `Bearer`）与说明；徽章显示 `JWT`，摘要显示 `JWT Bearer（prefix）`。
- **OAuth 1.0a（REQ-13）**：授权标签与集合 / 文件夹授权面板 chip 行新增 `OAuth 1.0a`（`auth-oauth1` / `cauth-kind-oauth1`）；表单为 Consumer Key / Consumer Secret 双列、Access Token / Token Secret 双列、Realm（可选，宽 240px）与说明（RFC 5849 HMAC-SHA1 签名，Query 与表单体参与）；摘要显示 `OAuth 1.0a（HMAC-SHA1）`。
- **AWS SigV4（REQ-13）**：授权标签与集合 / 文件夹授权面板 chip 行新增 `AWS SigV4`（`auth-aws-sigv4` / `cauth-kind-aws_sigv4`）；表单为 Access Key ID / Secret Access Key 双列（各 `flex_1`）、Region / Service 双列、Session Token（可选）单列与说明（`支持 {{变量}}；发送前按 AWS Signature Version 4 对方法 / URL / Headers / 请求体签名…`）；继承 / 摘要显示 `AWS SigV4（service · region）`。
- **OAuth2 PKCE（REQ-13）**：授权码流程始终启用 S256 PKCE；授权链接卡标题行右侧在回调端口标签旁新增 `PKCE · S256` 胶囊（`accent_soft` 底 + `accent_text`）；授权 URL 自动附带 `code_challenge` 与 `code_challenge_method=S256`，换令牌时由背景流程附加 `code_verifier`，界面无需额外操作。
- 流程弹窗（`screens/oauth_flow.rs::oauth_flow_modal`）：700px 宽圆角面板，头部 Lock 图标盒 + 标题「OAuth 2.0 授权码流程 / 设备码流程」+ 目标标签（当前请求授权 / 集合授权）+ 状态标签（等待中 `accent_soft` / 空闲 `panel_2`）+ 说明与右上 ×。内容区 `oauth-flow-body` 可滚动，顶部反馈条（成功 `ok_soft` + Check / 失败 `danger_soft` + Alert）；授权码流程含主按钮「生成授权链接并开始等待 / 重新生成授权链接」（等待中出现「取消等待」）、端口占用琥珀提示条、授权链接卡（标题 +「回调端口 53683」accent 标签、等宽授权链接小卡片、回调地址行、「复制授权链接 / 打开浏览器 / 复制回调地址」按钮与等待提示）、手动粘贴卡（标题 + 输入框 + Soft「用授权码换取 Token」按钮 + 说明）；设备码流程含「开始设备码流程 / 重新获取设备码」与「取消轮询」、用户码卡（标题 + 「60 秒内有效」accent 标签、64px 高 `accent_line` 边框卡片内居中 26px 粗体等宽用户码、验证地址行、「复制用户码与地址 / 打开验证页」按钮、轮询状态文字）与「设备码流程说明」卡；底部 footer 左侧令牌加密与关闭取消任务说明、右侧「关闭」按钮；遮罩左右键关闭并取消任务。
  - 实机截图验证：端口占用 53682 时弹窗显示琥珀提示并改用 53683，授权链接与回调地址正确、等待中状态；模拟回调后显示绿色「授权成功：已缓存访问令牌 · 有效期至 … UTC」与顶部 Toast「OAuth2 授权码授权成功」；设备码弹窗显示 `ABCD-1234` 用户码与验证地址，轮询成功后显示绿色「设备码授权成功…」与 Toast「OAuth2 设备码授权成功」；手动粘贴错误 state 显示红色「OAuth state 校验失败…」，正确回调 URL 换取成功后显示绿色授权成功；Token 刷新失败在响应区与授权面板红色反馈条中显示重新授权提示。
- 集合文档（MOCK-04 / MOCK-05）：集合右键菜单新增「查看集合文档」；宽 980px 模态（`collection-docs-panel`，深 / 亮色 token）头部 File 图标 + 「集合文档」+ 说明 + 关闭 ×，下方统计 tag 行（请求 / 文件夹 / 已填写描述数 / 凭据仅显示授权类型），`collection-docs-scroll` 滚动区按集合描述 → 文件夹卡片（`bg_2` 底 + 细边框，嵌套子文件夹缩进 8px，标注「文件夹 / 子文件夹 · 第 N 层」）→ 请求卡（`panel` 底 + 细边框 + `method_tag` + 右对齐授权类型 + 等宽 URL + Markdown 描述预览）→ 根级请求顺序展示；空描述以 Info 图标 + 10px `text_faint`「未填写…描述」占位；底部左侧默认 Shield 提示或绿 / 红反馈条，右侧 `复制 Markdown`（Ghost）/ `导出 Markdown`（Secondary）/ `导出 HTML`（Primary）/ `关闭`（Ghost）。文件夹配置弹窗改为「脚本 / 描述」两个标签（与集合配置同款 chip 样式）。

- **集合版本历史（COL-13）**：集合配置弹窗顶部标签新增「版本 N」（`coll-tab-versions`，History 图标，仅集合配置显示，N 为当前集合快照数）；内容区左侧 232px 可滚动版本列表（`collection-versions-scroll`，行 `collection-version-row-{id}`：标签如「初始快照 / 自动快照 / 手动快照 / 恢复自 …」、当前内容绿色「当前」标签、UTC 时间与「N 请求 · M 文件夹」，选中态 `accent_soft` + `accent_line`），右侧字段级差异面板（标题「版本 · 时间」+「与当前集合内容完全一致 / 共 N 处字段级差异（敏感值已掩码）」、右上 `collection-version-restore`「恢复此版本」Secondary 按钮或绿色「当前内容」标签、`collection-version-diff-scroll` 差异列表：类型标签「当前新增 / 版本独有 / 字段不同」+ `[分类] 路径` + 「当前：… / 该版本：…」双列对比，最多 80 处）；上方标题行右侧 `collection-version-snapshot`「快照当前版本」按钮与成功 / 失败反馈条，底部 footer 仅保留「关闭」。说明条声明快照仅本机 `state.json` 保存（凭据加密、不随同步 / 导出）、自动记录保存修改、每集合保留最近 20 个、恢复前自动备份、差异敏感值掩码。

- **另存为请求（REQ-22）**：请求右键菜单在「复制请求」后新增「另存为…」（Save 图标）。620px 模态 `save_as_request_modal`：头部 Save 图标盒 +「另存为请求」+ 来源 `集合 / 请求` 副标题 + `save-as-close-x`；内容区「请求名称」输入框（默认 `原名 副本`，自动去重）、「目标集合」标题行右侧当前目标名、`save-as-collections-scroll`（最大高 112px）内 `save-as-collection-{id}` 集合 chips（选中 `accent_soft` + `accent_line` + Check，未选 `input` + `line`）、Info 提示同集合保留原文件夹 / 跨集合落根级并复制完整请求配置、红色错误反馈条；底部取消 + `save-as-submit` 主按钮「另存为请求」。Esc / 取消 / `×` 关闭。

### 01m 多工作区（COL-01）

- 标题栏左侧工作区切换按钮（`tb-workspace`，26px 高、`panel` 底 + `line` 边框 + 圆角 7，文本 `t.text_2` + ChevDown 图标）显示当前工作区名并可点击；点击后打开 720px 宽「工作区管理」模态（`workspace-manager-backdrop` 遮罩 + `panel` 圆角 14 面板，Esc / × / 关闭退出）。
- 模态头部：Layers 图标盒 +「工作区管理」+ 副标题「当前：{name} · 本地多工作区（新建 / 重命名 / 切换 / 删除）」+ 右上 ×。
- 新建 / 重命名行：`input` 底输入框（重命名态强调边框）+ 主按钮（`workspace-name-submit`，默认「+ 新建工作区」，重命名态「保存重命名」+ 次级「取消重命名」）+ Info 说明条；下方反馈条成功为 `ok_soft` / `accent_line` + Check，失败为 `danger_soft` / `danger` + Alert。
- 工作区列表（`workspace-list-scroll`，最大高 330px）：每行 `workspace-row-{idx}` `panel_2` 底 + 圆角 9，当前行 `accent_soft` 底 + `accent_line` + Check 图标盒与「当前」tag；显示名称（当前为 `accent_text`）、统计「N 个集合 · M 个请求 · K 个环境 · H 条历史」及右侧按钮：非当前行 Soft「切换」（`workspace-switch-{idx}`）、Secondary「重命名」（`workspace-rename-{idx}`）、DangerSoft「删除」（`workspace-delete-{idx}`）。删除确认在行内展开 `danger_soft` 区域 + Alert 警告文案 + 「取消 / 确认删除」（`workspace-delete-cancel` / `workspace-delete-confirm`）。底部提示「按 Esc 或右上角关闭 · 至少保留一个工作区 · 主题 / 网络 / WebDAV 等应用设置全局共享」+ 关闭按钮。
- 实机截图验证（预置个人工作区 / 团队工作区）：模态显示 2 行与当前标签；切换后主界面标题栏变为「团队工作区」、侧栏「团队集合 / 团队请求」、Toast「已切换到工作区「团队工作区」」；重命名后标题栏 / 模态即时显示「团队工作区 v2」并出现绿色反馈与 Toast；新建「新项目工作区」后自动切到内置 3 集合 / 9 请求示例；删除当前工作区确认后回到「个人工作区」并保留 2 行，重启后保持。

### 02 环境与变量（亮色）

- 侧栏切到「环境」：3 个环境（开发/预发布/生产）+ 全局变量入口；当前环境高亮。
- 10 个变量中 4 个启用，2 个 Secret 掩码显示；顶部统计「已启用 4 / 10」与作用域解析卡片的 Environment 计数一致。
- 右侧三张卡片：**作用域解析**（Local → Data → Environment → Collection → Global → Dynamic 的优先级可视化；Collection 显示当前请求集合真实名称与启用数；ENV-11 底部「作用域解析预览」输入变量名显示最终命中的作用域 · 来源、当前值（Secret 掩码）与是否覆盖低优先级同名变量，未定义显示琥珀警告，空输入显示提示；右列可滚动 `env-right-scroll`）、**实时预览**（`{{base_url}}/{{api_version}}/users` → 实际 URL；ENV-12 未定义变量保留占位符、变量循环引用检测时结果与底部说明切换为警告色，显示「变量循环引用：a → b → a（已保留占位符）」）、**变量引用**（当前请求引用次数 + 当前未引用标记「当前未用」），底部提示 Secret 保护（ENV-08 / IO-15）。
- **敏感信息保护（SEC-11）**：历史列表 URL 与 Runner Console 请求 URL 对敏感 Query 参数值与 userinfo 密码显示 `***`（原始 URL 仍可恢复 / 重发）；复制为 cURL / 导出 Postman 集合包含字面量凭据时以 Info Toast（强调色）或反馈条后缀提醒「含凭据，请注意分享安全 / 文件安全」，不阻断操作；Secret 变量沿用默认掩码与临时显示样式。
- **重定向安全提示（SEC-09）**：重定向目标是本地 / 内网地址时，在响应标签栏（Body / Headers / Cookies / 测试）下方显示通栏琥珀色提示条——`warn_soft` 背景、`warn` 边框、Alert 图标与 11px `warn_text` 说明文字「重定向目标为本地 / 内网地址：<URL>（请注意 SSRF 风险）」；危险重定向协议直接以错误响应展示，不渲染提示条。
- **未使用变量（ENV-14）**：变量表内未被任何集合请求 / 脚本 / 生效授权引用（含经变量值传递）的行在说明列右侧显示琥珀色「未使用」标签；底部「清理未使用 (N)」按钮打开统一确认弹窗，列出待删除变量名并说明删除后无法恢复，确认后从当前作用域移除、显示成功反馈条与 Toast。
- **批量编辑（ENV-03）**：底部「批量编辑」弹出宽 680px 文本模态：等宽文本域按 `KEY=VALUE` 每行一个变量，`#` 开头为注释；应用会保留已有变量的说明 / Secret / 启用状态、新增行为启用普通变量、删除行移除变量，Secret 默认显示 `••••••••` 掩码且保持不变会保留原值；解析失败在模态内显示红色错误条（含行号）并保持打开，应用成功关闭并显示反馈条与 Toast。
- **变量初始值 / 当前值（ENV-10）**：变量表拆为「初始值（持久化）」与「当前值（本地）」两列（各 140px，集合配置弹窗各 110px）；初始值用于导出（`.env` / Postman 环境 / 集合 Postman 变量）与数据包 `.apilogue` / Git 友好镜像，当前值用于本机运行时解析与实时预览；旧数据无初始值时两列回退为同一个值；Secret 行两列均掩码，`state.json` 中两值均以 `enc:v1:` 加密。
- **全局变量（ENV-13）**：侧栏「全局变量」是独立编辑入口；工作区顶栏环境快速查看器内「环境变量 / 全局变量」作用域标签可实时查看全局变量列表与统计，切到全局变量后右上角出现「编辑全局变量」直达本页全局编辑模式（标题「全局变量」+ 全局作用域胶囊、变量表与作用域卡高亮 Global）。
- 亮色主题验证：绿色主按钮改为 `#059669` + 白字，所有文本对比度 ≥ 4.5:1。

### 03 WebDAV 同步设置（深色）

- 设置导航按「应用 / 数据 / 其他」分组，`WebDAV 同步` 选中并带绿点；底部标注「本地模式 · 无云端账号」。
- 左列：**连接配置**（服务器地址、远程目录、用户名、密码 + 「连接成功 · 坚果云 · 86 ms · 支持 ETag / If-Match」）、**同步范围与策略**（集合/环境/全局变量勾选；历史记录/应用设置默认不同步；双向/仅上传/仅下载；冲突时保留较新版本；ETag + 草稿保护说明）、**远端目录布局**（与配置数据包同构的目录树）。
- 右列：**同步状态**（环形对勾 + 上次同步 14:32 · 1.2 s + 新增 2 / 更新 5 / 冲突 0 + 立即同步/保存配置）、**服务器能力**（ETag、If-Match、MKCOL、PROPFIND、Basic Auth、MOVE）、**同步日志**（9 条带时间与方向符号的等宽日志，可导出诊断）。
- 已呈现 MVP 核心（手动双向同步、基础冲突、状态与日志）、DAV-10 自动同步、DAV-17 可选端到端加密卡片与 DAV-18 远端版本快照卡片。
- **删除同步（DAV-11）**：无新增主界面控件；同步快照携带回收站派生的墓碑（`settings.json` 中的 `tombstones`，schema 7）。本地删除沿用现有删除确认与回收站；远端删除应用到本地时，受影响集合 / 文件夹 / 请求自动克隆为本地回收站条目（保留原删除时间，可继续通过现有回收站列表恢复），恢复后下一次同步会清除远端墓碑。同步日志与审计沿用现有「删除 N」摘要与同步结果，不额外弹窗。
- **端到端加密（DAV-17）**：连接配置下方新增「端到端加密」卡片（`webdav.rs::e2e_card`）：标题行 Lock 图标 +「端到端加密」+ `DAV-17 · 可选 · 口令不落远端`；`webdav-e2e-toggle` 整行开关（启用时 `accent_soft` + `accent_line`、Check 复选框与强调色「已启用端到端加密」、右侧 Lock 图标；关闭为「启用端到端加密（推荐跨设备同步时开启）」并说明 PBKDF2-HMAC-SHA256 + AES-256-GCM 整份加密与多设备同口令）；下方「同步口令（端到端加密）」输入框（默认提示「多设备需一致」）与 Info 说明（口令本机加密保存、不发送到远端；启用前需清空已有明文远端目录；密文模式不提供明文远端版本快照）。启用后「远端版本快照」卡显示「端到端加密 · 密文模式」标签与「端到端加密模式下远端仅保存密文」空态说明并隐藏创建 / 刷新按钮。

- **远端版本快照（DAV-18）**：左列「同步审计与诊断」上方新增卡片（`webdav.rs::remote_snapshots_card`）：标题行 History 图标 +「远端版本快照」+ `DAV-18 · N 个 · 每 20 个自动裁剪 · 同步前自动记录`，右侧 `webdav-snapshot-create`「创建快照」（Save 图标）与 `webdav-snapshot-refresh`「刷新」（Refresh 图标，读取中显示「读取中…」）。内容区顶部为成功 / 失败反馈条；空态显示 History 图标与「尚无远端版本快照」及自动记录说明；列表 `webdav-snapshots-scroll`（最大高 220px）每项 `webdav-snapshot-row-{idx}` 为 `bg_2` 圆角行：标签、`SHA 前 10 位` accent tag、`N 个分片` 中性 tag、UTC 时间 / 设备 / 字节数，右侧 `webdav-snapshot-rollback-{idx}`「回滚」Secondary 小按钮。底部说明快照索引 `snapshots/versions/index.json`、历史中尚无当前版本时回滚前自动保存、回滚后按当前同步范围应用到本地、旧分片从 `parts/<sha256>.json` 校验读取。
- **同步审计与诊断（DAV-20）**：左列最后一张卡（`webdav.rs::audit_card`）标题行「Terminal 图标 + 同步审计与诊断 + DAV-20 · 最近 N / 50 条 · 本机记录」，右侧三个小按钮 `webdav-copy-audit`「复制」（Copy 图标）、`webdav-export-audit`「导出审计日志」（Download 图标，默认文件名 `apilogue-sync-audit.log`）、`webdav-clear-audit`「清空」（Ghost）；空态显示提示「尚无同步审计记录」与说明；列表 `sync-audit-scroll`（最大高 260px，最多渲染 20 条）每项 `sync-audit-entry-{idx}` 为 `bg_2` 圆角卡片：首行 UTC 紧凑时间（等宽）+ 操作中文标签（连接测试 / 上传 / 下载 / 双向同步 / 首次同步向导）+ 状态胶囊（成功绿 / 冲突琥珀 / 等待选择强调色 / 失败红，18px 高）+ 耗时 ms + 右对齐设备名；摘要段落；文件操作芯片行（`panel` 底 + `line` 边框，等宽 `ACTION path [· N B]`）；底部等宽弱化服务器 URL 与 `/远程目录`。底部说明审计仅保存在本机 `state.json`（最多 50 条）且导出内容已脱敏（URL 凭据与敏感 Query 替换为 `***`）。

- **自动同步（DAV-10）**：位于「同步范围与策略」与「远端目录布局」之间的卡片（`webdav.rs::auto_sync_card`），标题行「Refresh 图标 + 自动同步 + DAV-10 · 未开启 / 已开启 · 每 N 分钟 / 已暂停 / 运行中 · 触发来源」。内容自上而下：
  - 启用开关行 `webdav-auto-sync-toggle`（整行可点击，开启时 `accent_soft` 底 + `accent_line` 描边 + 右上 Refresh 图标与 `accent_text` 标题「自动同步已开启」，关闭时为 `panel_2` + `line` 与「启用自动同步」；副文案说明启动时同步、本地变更后防抖与定时双向同步，执行与「立即同步」相同的范围 / 冲突策略 / 首次同步向导）。
  - 按钮行（`flex_wrap`）：「定时同步间隔」标签 + 74px 宽输入框（`wd_input`，默认 15）+「分钟（1–1440）」提示；`webdav-auto-sync-startup` 34px 高勾选按钮「启动时同步（已开启 / 已关闭）」（开启且自动同步启用时 `accent_soft`）；`webdav-auto-sync-pause` 26px 小号按钮「暂停自动同步」（Secondary + Pause 图标）/「继续自动同步」（Soft + Play 图标，暂停时按钮整体变为薄荷绿 Soft 样式）。
  - 状态条：按状态使用不同底色 / 图标 / 文案——关闭时 `bg_2` + Info「自动同步未开启：开启后将在启动时（如勾选）、本地变更后约 2 秒防抖、以及每 N 分钟定时执行双向同步。」；暂停时 `warn_soft` + Pause「已暂停自动同步：…」；自动同步进行中时 `accent_soft` + Refresh「自动同步进行中（{来源}）…」；检测到本地变更等待防抖时 `accent_soft` + Clock「检测到本地变更：等待约 2 秒防抖后自动同步…」；正常开启时 `bg_2` + Check「自动同步已开启：本地变更后约 2 秒防抖同步，每 N 分钟定时同步；启动时同步开启 / 关闭。」（未填写服务器地址时提示先填写地址）。
  - 底部说明段落（`text_faint`）：后台调度规则（本地保存后约 2 秒防抖、定时从上一次同步完成起算、暂停只停止自动触发不影响手动同步与进行中的任务）以及「自动同步同样写入右侧同步日志与「同步审计与诊断」」。
  - **离线重试（DAV-12）**：`AutoSyncTrigger::Retry` 触发时标题显示 `DAV-10 · 已开启 · 运行中 · 失败重试`；等待退避时标题 `DAV-10 · 已开启 · 等待重试（第 K 次）`，状态条变为 `warn_soft` + Clock，文案「上次自动同步失败，等待约 N 秒后进行第 K 次重试（指数退避，上限 60 秒）；可点击「立即重试」。」；按钮行新增 26px Soft「立即重试」按钮（`webdav-auto-sync-retry-now`，Refresh 图标），点击跳过剩余退避立即同步。退避序列 2 / 4 / 8 / 16 / 32 / 60 秒封顶。
- 实机截图验证：初始 `DAV-10 · 已开启 · 每 1 分钟` + 启用行高亮 + 状态条；暂停后标题 `DAV-10 · 已暂停`、按钮变「继续自动同步」、日志显示「已暂停 WebDAV 自动同步（本地修改仍会正常保存）」；离线失败后显示 `DAV-10 · 已开启 · 等待重试（第 3 次）`、琥珀状态条、8 秒剩余重试与「立即重试」按钮；恢复后同步日志记录「自动同步完成（失败重试）：已同步 · 刚刚」。

### 03b 代理与网络（深色 / 亮色 token）

- 设置侧栏新增「代理与网络」选中项（`nav-network`，Wifi 图标）；页面标题「代理与网络」+ 说明 + 右上「系统代理 / 自定义代理」与「TLS 校验开启 / 关闭」胶囊（关闭用 Danger 样式）。
- 左列可滚动：**全局 HTTP 代理**卡（模式 chips 选中为 `accent_soft` + Check，自定义时展开主机 / 端口 / 用户名 / 密码输入，下方状态条成功 `ok_soft` + Check 或校验失败 `warn_soft` + Alert；绕过列表输入与 10px 提示始终可见）、**TLS / SSL 证书校验**卡（开关行默认 `panel_2` + Check + Shield；关闭后 `danger_soft` 底 + Alert 图标 + `danger_text` 警告，底部说明生效规则）与 **自定义 CA 与客户端证书（SEC-04）**卡（Lock 图标 +「SEC-04 · 本机设置」：自定义根 CA PEM 路径输入 + Secondary Folder「选择文件…」`network-ca-pick`；客户端证书（PKCS#12/PEM）路径输入 + `network-cert-pick`；客户端证书密码输入（保存时加密）；每项 10.5px 提示；底部 `panel` 信息条说明生效范围与错误不回退）。
- 右列：**当前生效配置**卡（键值行：代理模式 / 全局代理 / 绕过列表 / TLS 校验 / 自定义 CA / 客户端证书（带密码标记），以及本机不同步说明）与 **规则与限制**卡（5 条 Info 图标规则说明，含自定义证书）。状态栏在 Network 页显示 Wifi 图标 +「TLS 校验开启 / 已关闭」（关闭时 `warn_text`）与 WebDAV 同步状态。
- 取色全部来自 `Tokens`（`accent_soft / accent_line / ok_soft / warn_soft / danger_soft / panel_2 / panel` 等），不使用硬编码颜色。

> 非界面产物（AUTO-01 / AUTO-02 / AUTO-03）：CLI Runner `crates/apilogue-cli` 与 CI 模板 `docs/ci-examples/`（GitHub Actions / GitLab CI）无独立 UI 页面，仅命令行与报告文件；支持 `--script-timeout-ms`、`setNextRequest` / `skipRequest` 流程控制、运行内 Cookie Jar、全局代理 / PAC / TLS 配置、OAuth2 令牌自动刷新与 JSON / JUnit 跳过结果报告；详见 README。

### 03m 代理自动配置 PAC（SEC-10）

- 代理与网络页「全局 HTTP 代理」卡在绕过列表下方新增「PAC 自动配置（可选，留空自动读取系统 PAC）」输入行：输入框（绝对路径 / URL）右侧为 Secondary Folder「选择文件…」按钮（`network-pac-pick`），下方 10.5px `text_faint` 说明支持 PAC URL（5 秒超时，缓存 60 秒）/ 本地文件、优先级与 SOCKS 限制。
- 右侧「当前生效配置」的系统代理模式显示「系统代理 / PAC / 环境变量」或「系统代理 + PAC / 环境变量」，新增「PAC 脚本」行（未配置显示「自动（系统 PAC，如已配置）」）；「规则与限制」更新代理优先级并新增「PAC 支持」条目。

### 03n 危险协议保护（SEC-09）

- 代理与网络页左列「自定义 CA 与客户端证书」卡下方新增「危险协议保护」卡：标题 `SEC-09 · 默认禁止` / `SEC-09 · 已允许（不推荐）`；整行可点击开关 `network-allow-dangerous`（`checkbox_box` + 标题 + 说明 + Shield / Alert 图标），默认 `panel_2` 底 + 「仅允许 http / https（已禁止 file:// / data:// 等危险协议）」，显式允许后切换为 `danger_soft` 底 + `danger_text` 描边 + 「已允许非 http/https 协议（不推荐）」并弹 Error Toast。
- 底部说明 `pm.sendRequest` 始终禁止危险协议与 WebSocket / SSE 各自校验；右侧「当前生效配置」新增「危险协议」行（已禁止 / 已显式允许非 http/https），「规则与限制」新增「危险协议（SEC-09）」条目。

### 03l 平台快捷键与右键菜单（UX-21）

- 快捷键标签区分平台：Windows / Linux 显示 `Ctrl+…`，macOS 显示 `Cmd+…`（标题栏搜索、状态栏提示、首次启动快捷键清单、查找替换页脚、自动备份说明均动态生成，UX-06 起随用户自定义绑定更新）；按键匹配使用 `Modifiers::secondary`。
- 原生应用菜单（macOS 菜单栏，Windows/Linux 由窗口内工具栏承载）：Apilogue / 文件 / 编辑 / 视图 四组菜单，动作经命令队列路由到与按钮 / 快捷键相同的处理函数。
- 右键菜单：集合 / 文件夹 / 请求沿用原有菜单；新增标签页（关闭标签 / 复制为 cURL / 关闭其他标签 / 关闭全部标签）、历史记录（恢复到编辑器 / 另存为请求 / 复制 URL / 删除记录）与响应区（复制响应体 / 复制原始响应头 / 保存响应体到文件… / 保存请求 / 响应快照；Pretty JSON 行右键字段提取优先于响应区菜单）。

### 03m 快捷键自定义（UX-06）

- 设置页侧栏「应用」分组新增「快捷键」（`nav-shortcuts`，`Ic::Command`）；页头 `page_head` 右侧为「已自定义 N / 5」胶囊（有自定义为绿色 ok 样式，否则中性）与「恢复全部默认」按钮（`shortcuts-reset-all`，无自定义时淡化）。页面主体 `shortcuts-main-scroll` 可纵向滚动。
- 内容布局：顶部反馈条（成功 `ok_soft` 底 + `accent_line` 边框 + Check；错误 / 冲突 `danger_soft` 底 + `danger` 边框 + Alert，自动换行），随后两张卡片：「全局快捷键」（全局搜索与命令面板、跨集合查找与替换）与「工作区快捷键」（发送当前请求、保存当前请求、新建请求），卡片头右侧显示「N 个动作」；底部「绑定规则与生效范围」卡片以四行标签 / 说明列出主修饰键、立即生效、冲突检测与存储位置。
- 动作行 `shortcut-row-{id}`：左侧动作名称 + 状态标签（「已自定义」为 `accent_soft` / `accent_text`，「默认」为 `panel_2` / `text_muted`）与一行说明；右侧为分段键帽（每段 24px 高圆角块：修饰键为 `panel_2` + `line_2` 边框、主键为 `accent_soft` + `accent_line` + `accent_text`，段间 `+` 淡色）与「修改」按钮（`shortcut-edit-{id}`，铅笔图标，26px 小号 Secondary）；已自定义时追加「恢复默认」（`shortcut-reset-{id}`，Ghost + Reload 图标）。
- 录制态：整行换为 `accent_soft` 背景 + `accent_line` 边框，右侧键帽替换为 Command 图标 + 「请按下新快捷键…」，按钮变为 Primary 底色「取消」（Close 图标），反馈条同步显示「正在录制「动作」的新快捷键：按下包含主修饰键的组合键，Esc 取消（当前 …）」；按键后即时恢复常规行并显示成功 / 冲突反馈与 Toast。
- 输入规则：必须包含主修饰键（Windows / Linux Ctrl，macOS Cmd），可叠加 Shift / Alt；支持字母、数字、Enter、F1–F12；Esc 取消录制；单独按修饰键 / CapsLock 被忽略。冲突组合被拒绝并提示占用动作，不修改原绑定。
- 动态展示：标题栏搜索框键帽、工作区状态栏提示、首次启动引导快捷键清单、跨集合查找替换页脚与数据页自动备份说明均读取当前生效绑定；页头 / 状态栏显示已自定义数量。

### 03k 高 DPI 与多显示器（UX-18）

- 全部界面使用 GPUI 逻辑像素，系统 150% / 200% DPI 缩放由平台换算；应用内缩放（UX-10）独立叠加。窗口最小逻辑尺寸 1360×860。
- 外观页「显示与语言」卡底部新增全宽 10.5px `text_faint` 状态行（`Ic::Max` 12px）：`当前显示器：W×H 逻辑像素 · 系统缩放 N% · 窗口最小 1360×860 · 跨显示器 / DPI 变化自动重绘`，随 `observe_window_display` / 窗口移动实时更新。

### 03j 中文输入法与字体（UX-17）

- 字体系统：UI 与等宽文本分别声明 CJK 回退链（界面 Microsoft YaHei UI / PingFang SC / Noto Sans CJK SC / SimSun；等宽 Sarasa Mono SC / NSimSun / SimSun），代码区中文按 2 列宽度换行与对齐；输入控件在 IME 组合态（`prefer_character_input`）下不触发全局快捷键。
- 外观页「等宽字体」由 4 个 chip（`display-mono-consolas / cascadia_code / jetbrains_mono / courier_new`）组成，激活项 `accent_soft` 底 + `accent_line` 边框 + 强调色文字，未激活 `input` 底 + `line` 边框；chip 文字按对应字体族显示，下方 10.5px `text_faint` 显示「当前 X · 中文回退 Microsoft YaHei / NSimSun」。

### 03i 单实例与文件关联（UX-19）

- 无新增界面元素；命令行传入 `.apilogue` 时复用「导入配置数据包」弹窗，传入 `.json/.yaml/.yml` 集合文件时进入导入页并显示解析预览，传入 cURL / HTTP / URL 时在工作区新建并打开请求并弹出 Toast 提示；第二实例不新建只读窗口，而是转发请求给已有实例并唤起其窗口后退出。

### 03h 拖拽体验（UX-20）

- 文件拖入：导入页主内容区 / 滚动区在 OS 文件拖入时以 `accent_soft` 底色 + `accent` 描边高亮；导入页副标题提示支持把文件拖入本页解析。form-data 编辑区与 binary 输入行同样支持文件拖入（高亮风格一致），文件字段页脚提示「文件字段支持直接拖入文件」。
- 拖出文本：响应工具栏在保存图标右侧新增 Upload 图标按钮（`res-drag-text`，非成功响应置灰，hover 显示「按住拖动：把响应文本导出为文件，可拖到资源管理器或编辑器」），拖动时跟随指针显示「拖出响应文本」浮标，释放到系统生成 `response-body.txt`。

### 03g 窗口状态持久化（UX-09）

- 应用窗口默认 1568×968、位于 `(24, 24)`，最小 1360×860；窗口的位置、大小与最大化状态随工作区布局写入 `layout.json`，不改变视觉样式与 token。
- 启动时恢复上次窗口位置 / 尺寸 / 最大化；越界（完全离屏、标题栏不可达或横向可见不足 160px）时自动居中到主显示器，超大尺寸收缩适配显示器可见区域。最后打开的标签由 `state.json` 的 `open_tabs` / `active_request` 恢复。

### 03f 字体与界面缩放（UX-10，深色 / 亮色 token）

- 外观页「显示与语言」卡：**界面缩放** 4 档分段控件（90% / 100% / 110% / 125%，默认 100%，激活段 `panel_3` 底 + 11.5px 半粗 `text`，未激活 `text_muted` 并 hover `panel_2`）；**代码字号** 步进器（`Min` / 数值 `13 px` 等宽半粗 / `Plus`，10–18 px，到达边界时图标变 `text_faint`），下方 10.5px `text_faint` 提示「作用于请求 / 响应编辑器与 Console · 10–18 px」。交互即改即生效并写入 `state.json`。
- 外观页主列包在 `appearance-scroll` 纵向滚动容器中；主题卡固定 204px 宽并使用 `flex_wrap` 排列（100% 四卡一行，125% 自动 2×2），预览缩略图宽度跟随卡片（`w_full`）避免重叠。
- 缩放实现：UI 模块统一从 `scale::px` 取尺寸，按 0.9 / 1.0 / 1.1 / 1.25 倍率整体缩放文字、图标、间距、面板与弹窗；滚动 / 拖拽坐标按倍率换算为设计像素。代码字号同时驱动请求编辑器、脚本 / 描述编辑器、响应代码区、Console 与代码片段预览。

### 03e 首次启动引导（UX-22，深色 / 亮色 token）

- 首次启动时在默认工作区上方显示 780px 宽圆角模态（`onboarding-backdrop` 半透明遮罩 + `onboarding-panel`，780px 宽、圆角 16、`panel` 底 + `line` 边框，点击遮罩 / 右键 / Esc / × 关闭）。
- 头部：`icon_box(LogoA)` 42px 圆角方块 +「欢迎使用 Apilogue」18px 粗体 + 说明「本地优先的 API 调试工作台 · 首次启动引导」+ 右上 Close 图标。
- `onboarding-scroll` 滚动区（最大 520px）：本地优先提示条（`accent_soft` 底 + `accent_line` 边框 + Shield 图标 + 本地优先胶囊 + 动态示例集合摘要）；下方 2×2 卡片（`bg_2` 底 + `line` 边框 + 圆角 11）：**示例集合**（Layers 图标 + Secondary「打开示例集合」）、**导入已有数据**（Upload 图标 + Secondary「导入 Postman / OpenAPI」/「粘贴 cURL / URL」）、**基础快捷键**（Command 图标 + 6 行 keycap 键位标签与说明）、**数据与隐私**（Shield 图标 + 3 条 Check 说明）。卡片标题使用 24px `accent_soft` 图标方块 + 12.5px 粗体。
- 底部 footer（上边框 `line`）：左侧 10.5px `text_faint` 提示「可在「关于 Apilogue」重新查看本引导 · 按 Esc 关闭」，右侧 Secondary「跳过引导」+ Primary Check「开始使用」。
- 关于页页头右侧新增 Secondary Info「欢迎引导」按钮（`about-onboarding-open`），位于「本地优先 · 离线可用」胶囊左侧。

### 03d 本地 Mock 服务（深色 / 亮色 token）

- 设置侧栏「应用」分组新增「本地 Mock 服务」（`nav-mock`，Terminal 图标，激活态为 `sel` 底 + 左侧 2px 薄荷绿条）；页头标题「本地 Mock 服务」+ 说明 + 右上状态胶囊（已停止 Neutral / 运行中 Ok，含 `http://127.0.0.1:端口`）。
- 左列 `mock-main-scroll` 可滚动：**Mock 服务**卡（状态条：停止时 `panel_2` + Info，运行时 `ok_soft` + `accent_line` + Terminal；端口 120px / 默认延迟 170px 等宽输入 + 自动换端口 / CORS 两个 Secondary/Soft 切换按钮；Mock 环境 chips（跟随当前激活环境 + 各环境名）；「可选 HTTPS（PKCS#12 服务器证书）」开关条（开启时 `accent_soft` + `accent_line`），展开证书路径输入 + Secondary Folder「选择文件…」+ 密码输入；Primary Play「启动服务」或 DangerSoft Close「停止服务」+ 路由统计提示；绿/红反馈条）；**Mock 规则**卡（标题右侧 `N / M 启用 · MOCK-03`；说明段落 + Secondary Plus「从响应示例添加规则」；空态提示卡；规则列表 `mock-rules-scroll` max 230px：每行 `panel_2`/选中 `accent_soft` + `accent_line`，左侧复选框 `mock-rule-toggle-{idx}`、中间名称 + 方法 tag + 等宽路径 + 次行请求/示例/状态/延迟摘要、右侧 Trash 删除；选中行下方分隔线 + 两行编辑表单：规则名称 / 方法覆盖 / 路径覆盖，示例名 / 状态码覆盖 / 延迟 / Primary Check「保存规则」；底部小字提示需重启生效）。
- 右列 360px：**运行概览**卡（键值行：状态 / 监听地址 127.0.0.1（仅本机）/ 端口（未运行时显示自动 +1..+20 或报错提示）/ 路由 / 环境 / 传输与 CORS / 默认延迟 + 本机不同步说明）；**请求日志**卡（`flex_1` 撑满剩余高度，头部 Clock 图标 +「请求日志」+ Ghost「刷新」「清空」小按钮；`mock-logs-scroll` 可滚动，空态引导；每条日志 `panel_2` 卡片：方法 + 单行路径（ellipsis）+ 状态码（2xx `ok_text` / 4xx `warn_text` / 5xx `danger_text`）+ 耗时 ms，次行 `note · 路由名` 或未匹配警告文案）。
- 状态栏 Mock 页显示 Terminal 图标 +「Mock 服务未运行」或「Mock 运行中 · URL」（`ok_text`）与 WebDAV 同步状态。

### 03s 主密码保护与锁定页（SEC-01，深色 / 亮色 token）

- 数据与备份页在「单实例与写锁」卡与「清理策略」卡之间新增「主密码保护」卡（复用 `card` + `card_head`，Lock 图标 + 标题「主密码保护」+ 右侧状态「已启用 · PBKDF2 100000 次迭代 / 未启用」）：Shield 图标说明条 + 未启用时 Primary「设置主密码…」（`security-set-password`）；启用时 Soft「立即锁定」（`security-lock-now`）+ Secondary「修改主密码…」（`security-change-password`）+ DangerSoft「关闭主密码…」（`security-disable-password`）+ 本地保存说明。
- 主密码模态（`master-password-backdrop`，宽 520px、圆角 14、`panel` 底）：Lock 图标盒 + 标题（设置主密码 / 修改主密码 / 关闭主密码保护）+ 副标题；按模式显示「当前主密码 / 新主密码（至少 8 个字符）/ 确认新主密码」掩码输入（`input` 底圆角 8，Lock 图标前缀）；底部说明 + 红/绿反馈条；右下「取消」（`master-password-cancel`）与主按钮（`master-password-submit`）；右上 × 关闭。
- 锁定页（`app-lock-backdrop` 使用 `t.bg` 全屏不透明覆盖层，置于 toast 之后最顶层）：居中 440px `panel` 圆角 16 卡片，Lock 图标盒（`accent_soft`）、标题「Apilogue 已锁定」、副标题「请输入主密码解锁 · 主密码仅保存 PBKDF2 校验值」、带 Lock 图标的掩码输入框（聚焦）、红色错误反馈条、并排「退出应用」（`lock-quit` Secondary）与「解锁」（`lock-unlock` Primary）、底部提示「按 Enter 解锁 · 锁定期间不运行定时监控与自动更新检查」。
- 实机截图验证：数据页卡片显示启用状态与三个按钮；设置模态输入主密码并确认后卡片变为已启用并弹成功 Toast；重启显示纯深色锁定页（应用侧栏/工作区完全被遮挡），错误密码显示红色「主密码不正确，请重试」，正确密码进入数据页并弹「已解锁 Apilogue」；「立即锁定」再次显示锁定页；关闭主密码模态验证后恢复未启用。

### 03c 数据与备份（深色 / 亮色 token）

- 设置侧栏「数据与备份」激活（`nav-data`，Database 图标高亮 + 左侧 2px 薄荷绿标）；页面标题「数据与备份」+ 说明 + 右上「数据仅存本机」Ok 胶囊。
- 左列 `data-main-scroll`：**存储概览**卡（6 个 `bg_2` 等宽统计卡：集合/请求、请求历史、响应快照、回收站、Cookie、状态文件大小；数据目录路径块；Secondary「前往导入与迁移（.apilogue 数据包）」按钮）；**数据目录与便携模式（DATA-10）**卡（模式胶囊：默认 Neutral / 环境变量覆盖 Warn / 便携模式与自定义目录 Ok，右侧模式说明段落；当前生效目录等宽路径块；环境变量覆盖提示条 `warn_soft` + Alert；便携模式标记路径说明；绿/红反馈条；Secondary Folder「更改数据目录…」+ Secondary Refresh「恢复默认目录」+ Secondary/Soft Cloud「启用便携模式 / 退出便携模式」；底部说明含空格与中文路径、迁移内容与便携模式用法）；**单实例与写锁（DATA-11）**卡（状态胶囊：已持有写锁 Ok / 只读模式 Warn，右侧单行说明；`bg_2` 详情块显示「本进程 PID N · 获取时间 UTC · 写锁文件路径」或「占用实例 PID N · 获取时间 · 写锁文件路径」；绿/红反馈条；Secondary/Primary Refresh「重试获取写锁」+ 提示；底部互斥规则说明）；**清理策略与容量上限**卡（3 + 2 + 2 列的等宽输入框，标签 11px、说明 10px、输入框 32px 高 `input` 底 + `line` 边框；绿色/红色反馈条；Primary Check「应用并立即清理」+ Secondary Refresh「恢复默认」+ 范围说明）；**历史记录与隐私（SEC-08）**卡（标题右侧「SEC-08 · 现有历史 N 条」；整行可点击开关 `data-history-redact-toggle`：`checkbox_box` + 标题「不记录含敏感头的请求体（已开启 / 已关闭）」+ 说明段落 + 右侧 Lock / Shield 线性图标；开启时 `accent_soft` 底 + `accent_line` 边框与 `${accent_text}` 标题，关闭时 `panel_2` 底 + `line` 边框；底部小字说明仅影响新记录、设置保存在本机 state.json）；**自动备份（DATA-05）**卡（启用开关行：关闭为 `panel_2` + Download 图标，开启为 `accent_soft` + `accent_line` 边框 + Cloud 图标；间隔 / 保留数量两列输入；「包含历史记录」与「包含凭据（明文）」两张并列选项卡，凭据开启时 `danger_soft` 底与 `danger_text` 描边；`backups/` 等宽路径块、最近备份时间与文件计数、最近 3 个备份文件名与大小；绿/红反馈条；Secondary Download「立即备份」按钮 + 说明）；**手动清空**卡（四枚 `DangerSoft` Trash 按钮显示当前计数，点击走统一确认弹窗）。
- 右列（352px）：**当前用量与上限**卡（历史 / 响应快照 / 回收站 / Runner 日志 / 同步日志 / Cookie Jar 六条 20 段进度条，正常填充 `accent`、满额 `warn_text`；保留天数说明）；**文件与目录**卡（右上 `data-copy-structure`「复制结构说明」小按钮（Copy 图标 + 10.5px 文案，24px 高 `panel_2` 底 + `line` 边框 + hover `accent_line`），下方 state.json / draft.json / layout.json / Git 镜像 / 崩溃日志 / 自动备份大小行，底部两行说明指向 `docs/DATA_DIRECTORY.md`）；**清理规则**卡（4 条 Info 图标说明：自动裁剪 / 旧数据保护 / 手动清空 / 备份建议）。
- 状态栏在 Data 页显示 Database 图标 +「历史 N / max · 快照 M / max」与 WebDAV 同步状态。

### 04m 定时监控（RUN-10，深色）

- Runner 页「运行集合」chips 行末尾新增「定时监控」chip（`runner-monitor-open`，Clock 图标，26px 高 / 圆角 7 / `panel` 底 + `line` 边框；存在启用监控时切换为 `accent_soft` 底 + `accent_line` + 文字强调色并追加「N 启用」tag）。
- 780px 宽「定时监控」模态（`runner-monitor-backdrop` + `panel` 圆角 14，Esc / × / 关闭退出）：头部 Clock 图标盒 +「定时监控」+ 副标题「当前工作区 {name} · 按间隔自动运行集合并通知 · 最多 10 个」；表单卡 `bg_2` + 圆角 10：名称输入（flex 1）+ 「迭代 [40px] 次」+「间隔 [48px] 分钟」输入组、集合 chips（选中 `accent_soft` + Check + `accent_text`）、Info 提示 + 主按钮「+ 添加监控」；反馈条绿 / 红与工作区管理一致。
- 监控列表（`runner-monitor-scroll`，最大高 280）：每行 `panel_2` + 圆角 9，左侧 Clock 图标盒（启用 accent_soft / 停用 panel）、名称 + 启用中 / 已停用 tag、第二行「集合：… · 每 N 分钟 · M 次迭代」、第三行上次运行 UTC 时间 + 状态（通过绿 / 有失败红 / 已停止黄 / 错误红 / 等待运行灰）+ 摘要；右侧 Soft「立即运行」、Secondary「停用 / 启用」、DangerSoft「删除」。空态为 Clock 图标 +「尚无定时监控」引导。
- 实机截图验证（755px 高问题修复后）：模态表单四行不挤压、添加后 250ms 自动触发并关闭模态，主界面出现「定时监控「监控演示 定时监控」完成：通过 2 / 失败 0 / 跳过 0」等 Toast；再次打开显示记录行「01-01 09:49:04 UTC · 通过 · 通过 2 / 失败 0 / 跳过 0 · 断言 2/2 · 105 ms」；点击「立即运行」后摘要更新为 91 ms；停用后标签变「已停用」、按钮变「启用」，重新启用后立即再运行；重启后保留记录。

### 04 集合运行器与测试结果（深色）

- 顶部：进度「迭代 3 / 5」+ 62% 进度条 + 暂停/停止；配置行依次为「迭代」「间隔 ms」「重试 次」（0–10，RUN-08）与状态胶囊；指标卡：通过请求 9、失败 1、断言 18/20、平均耗时 86 ms。
- 左列执行队列：迭代 1/2/3/4/5 状态点（2 失败、3 当前）；当前请求高亮 + 加载指示；底部显示数据行绑定「tenant = acme-labs」。
- 右列：测试结果（筛选 全部 20 / 通过 18 / 失败 2；失败用例红色行显示 `expected 200 but got 204` 与断言脚本行号「第 N 行」；`pm.test.skip` 跳过项使用中性 `ChevRight` 图标 +「跳过」标签，不计入通过 / 失败，头部统计显示通过 / 跳过 / 失败计数）；Console（命令、setVariable、断言通过/失败、迭代切换日志）。
- 顶部标签栏特意保留普通请求标签，体现运行器与编辑区可并行使用。
- 流程控制（SCR-09 / RUN-05）：`pm.execution.setNextRequest` / `skipRequest` 跳转与跳过在队列和结果中使用中性色「已跳过（skipRequest）」状态与 `ChevRight` 图标（不显示为红色失败）；统计卡在存在跳过时追加「· 跳过 N」，结果筛选在存在跳过时追加「跳过 N」chip；跳转 / 停止日志以普通 Console 行显示（`↷` 跳过、`setNextRequest(null)` 停止、未找到目标为失败行）。
- 变量隔离（RUN-15）：`pm.variables` local 变量不新增独立 UI，脚本编辑与运行器沿用现有界面；Runner 结果 / 报告不展示 local 表内容，仅通过模板结果与断言体现，进入新迭代自动清空。
- 失败重试（RUN-08）：同一请求的多次尝试各自作为独立结果行展示，尝试次数 > 1 时副标题与迭代标签追加「尝试 N」（如 `迭代 2 · 尝试 2`），Console 记录「请求「name」第 k/max 次尝试失败（原因），开始重试」；配置行「重试」输入沿用「间隔」输入的小型等宽输入样式。
- 运行选项（RUN-04）：集合芯片下方新增「运行选项」行，四个可点击 chip（遇错继续 / 保存响应 / 每轮重置变量 / 保持会话变量）——选中为 `accent_soft` 底 + 薄荷绿 Check，未选中为 `panel` 底 + 弱化 Close，运行 / 暂停中锁定不可切换；开启「保存响应」后结果明细行在断言下方追加「已保存响应 · HTTP 状态 · N 字符」摘要与 `panel_2` 响应体预览（最多 240 字符，换行显示为 `⏎`）。
- 停止与延迟（RUN-12）：运行选项下方新增「停止与延迟」行，包含三个紧凑输入组：随机延迟上限（`runner_delay_random_input`，宽 48，后缀 ms + `0 = 固定`）、最大失败（`runner_max_failures_input`，宽 40，后缀 次 + `0 = 不限`）、最大时长（`runner_max_duration_input`，宽 62，后缀 ms + `0 = 不限`），沿用 `panel` 底 + `line` 边框 + 圆角 7 样式；触发停止时 Console 以 Fail 样式记录中文原因并输出汇总，状态胶囊显示「已停止」。
- 结果筛选与失败重跑（RUN-07）：结果明细标题栏右侧依次为失败时出现的 `danger_soft` + `danger` 边框 + Refresh 图标的「重跑失败」按钮（`runner-rerun-failed`）、JSON / HTML / JUnit 导出按钮，以及可点击筛选 chips（`runner-filter-all` / `runner-filter-passed` / `runner-filter-failed` / `runner-filter-skipped`，24px 高、圆角 6，激活为 `panel_2` 底 + `line_3` 边框，带状态色圆点与计数；跳过为 0 时隐藏）；顶部副标题在重跑态显示「失败重跑 · N 个失败项」；空筛选结果使用 Shield 图标空态与当前筛选名提示。实机截图验证：首轮 2 通过 / 1 失败时按钮与「失败 1」chip 可见，点击「失败」只剩红色失败行，点击「重跑失败」后标题「失败重跑 · 1 个失败项」、1 通过 / 0 失败、Console 记录失败重跑完成。
- 最近运行记录（RUN-14）：左列改为上下两张卡——执行队列 `flex_1` 在上，底部固定 196px 的「最近运行」卡（History 图标，标题右侧 `N / 20` +「点击复用配置」）在下，行 `runner-recent-{i}` 63px 内三行展示集合名（失败重跑追加「· 失败重跑」）、右侧状态圆点（完成绿 / 有失败红 / 已停止琥珀）、UTC 时间 / 迭代 / 环境、通过 / 失败 / 跳过 / 断言 / 耗时；悬停 `panel_2` 高亮，整行点击复用配置并弹 Toast；空态为 History 图标（16px）+「尚无历史运行记录」。实机截图：预置 1 条记录显示「1 / 20」，点击后输入框恢复 5 次迭代 / 250 ms / 重试 2 / 并发 2 并弹出绿色信息 Toast「已复用「历史记录演示」的运行配置」；运行后卡片新增完成记录（2 / 20），中途停止后顶部记录显示黄色「已停止」（4 / 20）。

### 05 导入与迁移（亮色）

- **批量导出 / 导入报告（IO-09）**：导入页选项区「同名集合 / 环境冲突处理」渲染三个 chip（`import-conflict-rename` 同名重命名 / `import-conflict-overwrite` 同名覆盖 / `import-conflict-skip` 同名跳过，激活态 `accent_soft` + `accent_line` + Check）与当前策略说明；日志 / 侧栏新增「批量导出与报告」卡（`batch-export-open`「批量导出…」、`batch-report-open`「查看报告」、最近报告标题 / 汇总 / UTC 时间）；`batch_export_modal` 宽 640px 面板：集合勾选行（`batch-export-pick-{idx}`，选中 `accent_soft` + Check）、全选 / 清空、策略 chips（`batch-conflict-{rename|overwrite|skip}`）、敏感值提示条、`batch-export-run`；`batch_report_modal` 宽 760px 面板：5 个状态计数 chip（成功 `ok_soft` / 重命名 `accent_soft` / 覆盖 `warn_soft` / 跳过 `panel_2` / 失败 `danger_soft`）、条目列表（状态标签 + 名称 + 目标 + 说明）、`batch-report-copy` / `batch-report-save` / `batch-report-close`。
- **配置数据包导入预览（IO-11 / IO-12 / IO-13）**：760px 模态；统计卡（集合 / 请求 / 环境 / 全局变量）下方元信息依次为数据包版本 / 导出应用 / 环境变量 / 历史行数、完整性行（校验通过绿色 `ok_text`「Schema v2 · SHA-256 校验通过（前 12 位…）」；旧版 `warn_text`「Schema v2（已从旧版兼容升级）· 旧版数据包未包含校验和，已按兼容规则读取」）与凭据说明，旧版兼容时逐行追加琥珀色「兼容性提示：…」。数据包元信息下方新增「增量导入 · 选择要导入的项目」卡片（`panel_2` 底 + 细边框）：标题行含 Layers 图标、已选 / 总数（`集合 X/Y · 环境 A/B`）与右侧「全选」「清空」幽灵按钮；下方左右两列等宽列表（高 128px 可滚动），每项为可点击卡片 — 16px 复选框（选中薄荷绿底 + 深色对勾）、名称（选中 `text`，未选 `text_muted`）与等宽副标题「N 个请求 / N 个变量 · id」；选中项 `accent_soft` 底 + `accent_line` 描边，未选中 `bg_2` 底 + `line` 描边。列表下方提示行：全选为 Check + 中性文案，部分勾选为 Info + 强调色「增量模式…」，未勾选为 Alert + 琥珀色警告。导入方式说明卡保持三段；部分勾选时危险按钮文案由「覆盖本地」变为「覆盖所选」；弹窗顶部支持绿色 / 红色反馈条（如「请至少选择一个集合或环境再导入」）。
- **大集合后台导入（IO-16）**：解析期间来源卡右上角状态胶囊变为琥珀色 `warn_soft` 底 + Clock 图标 +「解析中 N%」，「读取并预览」主按钮切换为 `DangerSoft` 描边的「取消解析」（Close 图标）；来源卡内新增 `panel_2` 进度卡：首行 Clock 图标 + 阶段名（读取文件 / 解析文档 / 生成预览）+ 截断文件名 + 右侧强调色等宽百分比，下方 40 段 6px 圆角进度条（已完成段 `accent`，未完成段 `line`），底部 10px 灰字说明读取字节数或后台解析来源与「可随时取消」。取消后进度卡消失，来源卡下方出现中性提示条（Info 图标 +「已取消解析（本地数据未改动）」）；解析失败仍使用红色错误条，确认前不写入任何本地数据。
- 三步向导（选择来源 → 预览与兼容性 → 完成），来源 Tab：Postman Collection / 配置数据包 .zip / cURL / OpenAPI。
- 核心区域：**兼容性报告**（哪些完整支持、脚本 11/12 可直接运行、1 处未兼容 API `pm.visualizer` 降级标记、云端 Mock/Monitor 忽略提示），对应已确认决策「Postman 脚本导入后不改即可运行」与 IO-14。实现中脚本行由静态兼容性扫描动态生成：显示「脚本：Pre-request / Tests 共 N 段 …（已扫描 N 段 · require 支持 X/Y）」或「无脚本」，无问题为绿色 Check +「兼容」，存在未支持模块 / API（如 `pm.visualizer`、`pm.vault` 等；`CryptoJS.AES` / `CryptoJS.TripleDES` 已支持）时为琥珀 Alert +「需关注」，并在其下逐行列出最多 4 条带脚本位置的警告（其余合并为「另有 N 项」），确认导入后继续出现在完成页警告列表。
- **导入预览**展示 8 个请求及状态；**导入模式**（合并/覆盖/另存为副本）与**凭据处理**（默认不导入凭据）。
- 右列：将导入内容、模式说明、最近导入、敏感值默认剔除提示。
- 底部明示「导入失败会自动回滚，不会破坏现有数据」，主按钮显示「导入 32 个请求」。

### 06h 差量更新（UPD-16）

- 复用在线更新已有弹窗，不新增阶段：发现新版本仍显示完整包大小（如 `安装包 97.7 KB`）与说明；点击「下载并校验」后状态栏 / 底部反馈条显示「差分更新包已应用并通过完整包 SHA-256 与 Ed25519 签名校验：<完整包路径>」，完成后进入既有「vX 已下载并通过校验」弹窗（大小 / SHA-256 为重建后的完整包，可运行安装包）。
- 更新日志卡显示两条 `download` 记录：「开始下载差分更新包 vX（旧版 vA → 新版 vX，N 字节）→ delta-…patch」与「差量更新包下载并应用成功（旧版 vA → 新版 vX）：完整包 M 字节已通过 SHA-256 与 Ed25519 校验」；失败时沿用 `rollback` 日志样式并清理临时差量 / 重建文件。
- 实机截图验证：v0.7.0 弹窗显示安装包 97.7 KB，下载完成后反馈条为差分应用成功文案，完整包路径 `data/updates/Apilogue-0.7.0.exe`；更新日志记录差量下载与应用成功两条记录。

### 06g 灰度发布未命中状态（UPD-17）

- 弹窗复用在线更新弹窗框架（宽 660px、圆角 14）：头部图标盒切换为 Clock + `accent_soft` 底，kicker「在线更新 · 灰度发布」，标题「vX 正在灰度发布」，meta 仍显示当前版本 / 通道 / 最新版本 / 日期 / 大小（复用 `phase.manifest()`）；右上仍提供「导入离线更新包」与关闭 ×。
- 正文信息条为 `accent_soft` 底 + `accent_line` 边框 Info 图标，文案「vX 正在按比例灰度推送：当前阶段 N%，本机分桶 B/100 未命中，因此暂不提示下载。灰度比例提升后可点击「重新检查」；显式导入离线更新包不受灰度限制。」；下方 5 个 meta chip：`版本 vX`（强调）/ `灰度比例 N%` / `本机分桶 B/100` / `通道 stable` / `安装实例 <前 12 位>…`；说明段解释灰度按安装实例稳定分桶与 salt/percentage 推进批次。
- 底部左侧提示「未命中灰度不会下载安装包」，右侧 Secondary「关闭」（`update-close-btn`）与 Primary Refresh「重新检查」（`update-recheck`）。未命中时状态栏不显示待更新徽章、自动检查不弹窗。
- 实机截图验证（install_id `install-device-a`，salt `wave-1`，分桶 76）：percentage=76 时显示「v0.7.0 正在灰度发布」「灰度比例 76% / 本机分桶 76/100 / 安装实例 install-devi…」与解析说明；改为 77 后点击「重新检查」弹窗立即切回「发现新版本 v0.7.0」并可下载校验。

### 06 在线更新弹窗（深色）

- 半透明遮罩 + 640px 动态更新弹窗（`screens/update.rs::render(app, t, cx)`），按 `UpdatePhase` 渲染 9 种状态：`Idle`（检查更新引导）、`Checking`（请求清单中）、`Available{manifest, skipped}`（发现新版本 / 已跳过的版本）、`Skipped`（已跳过提示）、`UpToDate`（已是最新，含最近检查时间）、`Downloading`（进度条 + 百分比 + 已下载 / 总大小 / 平均速度 + 预计剩余 + 目标目录）、`Downloaded`（校验通过成功卡 + 路径 / 大小 / SHA-256 / 签名标签 + 平台安装与重启恢复提示）、`Error`（可读失败原因 + 重新检查 / 重试下载）。
- **Available 状态**：顶部「在线更新 · 发现新版本 / 安全更新」+ 标题 `发现新版本 v0.7.0`、元信息 `当前版本 v0.6.2 · 通道 稳定版 · 最新 v0.7.0 · 发布于 YYYY-MM-DD · 3.0 MB`；安全更新时显示红色提示条；事实胶囊（版本 / 发布日期 / 安装包大小 / SHA-256 前 8 位…末 4 位）；「本次更新 · 发布说明」Markdown 滚动卡片（`markdown_preview`，最大 250px，显示字数）；底部 Shield 说明「下载完成后强制校验 SHA-256 与 Ed25519 签名，失败自动删除临时文件」。操作：左侧「跳过此版本」（已跳过状态改为「清除跳过记录」）/「稍后」/ Primary「下载并校验」。
- **Downloading 状态**：进度卡显示百分比与 `已下载 / 总大小 · 速度/s`、薄荷绿进度条、`预计剩余约 N 秒` 与目标目录（截断省略）；底部「取消下载」（`DangerSoft`）与「后台运行」（关闭弹窗但下载继续，状态栏仍显示 `下载更新 N%` 徽章）。
- **Downloaded 状态**：绿色成功卡「v0.7.0 更新包已通过 SHA-256 与 Ed25519 签名校验」；路径块 + 大小 / SHA-256 / 「签名 Ed25519 · 已通过」标签；平台安装说明（Windows EXE / MSI、macOS 未签名 ZIP 需手动放行 Gatekeeper、Linux 手动安装）；操作：稍后 / 打开所在文件夹 / Primary「运行安装包」。
- 顶部右上角关闭按钮 `update-close`；状态栏版本号 `v0.6.2` 可点击打开弹窗并触发检查（`open_update_modal`）；存在待更新时版本号左侧显示 `status-update-badge`（`发现 vX` / `下载更新 N%` / `更新 vX 已就绪`）。

### 06b WebSocket 调试页（PRO-04 / PRO-09）

- 入口：标题栏插头图标 `tb-websocket`（新增自绘 `i-plug`）、命令面板「打开 WebSocket 调试」、原生菜单「视图 → WebSocket 调试」、`APILOGUE_START=websocket`；页面沿用主内容区（无设置侧栏），标题「WebSocket 调试」+ 11.5px 说明 + 右侧状态胶囊（未连接 / 连接中… / 已连接 · 子协议 chat / 重连中（第 N 次，X ms））与「清空记录」Secondary 按钮。
- 左列（flex_1，`h_full`）：**连接卡**（Plug 图标 +「连接」标题 + 右侧提示；等宽 URL 输入 + Primary「连接」（连接中为 `DangerSoft`「断开连接」`ws-connect`）；反馈条 `ok_soft` / `danger_soft`）；**消息记录卡**（`flex_1` 自适应高度：标题 + `filtered / total` 计数、170px 筛选输入 `ws_filter_input`、`清空`；列表 `ws-log-scroll` 最新在前，每条为 `panel_2` 圆角卡：时间 mono + 方向标签（发送 accent / 接收 ok / 系统 neutral）+ 类型标签（TEXT / JSON 发送 / BINARY / PING / PONG / CLOSE / CONNECTED / RECONNECTING / WARN / ERROR）+ 字节数 + 等宽消息文本；空态插头图标与引导）；**发送消息卡**（标题 + 文本 / JSON / 二进制（Hex）chips + Ping（Secondary）+ 发送（Primary）；86px 多行等宽 Textarea；格式提示与未连接提示）。
- 右列（328px，`h_full`）：**连接设置卡**（Headers 92px 多行 Textarea、子协议输入、Ping 间隔 118px + 单条消息上限并排、自动重连开关「自动重连（已开启 / 已关闭）」+ 退避说明、permessage-deflate 压缩开关「permessage-deflate 压缩（已开启 / 已关闭）」+ RFC 7692 协商 / 自动回退说明、代理 / TLS / 超时说明）；**已保存的请求卡**（`flex_1`：计数 `N / 50`、Primary「保存当前」`ws-save-request`；保存列表每行名称 + URL / 子协议截断、载入箭头 `ws-load-{id}`、删除 `ws-del-{id}`；空态「暂无保存的请求」）。
- 状态栏 WebSocket 分支：左侧插头图标 +「WebSocket · 已连接/重连中…/未连接」，右侧「WebSocket · RFC 6455」+ WebDAV 同步状态；主题、缩放与代码字号沿用现有 Token 体系。

### 01d 请求体边界处理（REQ-25）

- **多文件 form-data**：文件字段「选择」按钮支持一次选择多个文件；多个文件表现为同一字段名（key 相同）的多行文件行——目标行填入首个文件，其余文件按选择 / 拖入顺序插入其后。页脚说明更新为「multipart/form-data；发送时自动生成 boundary · 文件字段支持多选 / 多文件拖入（同名字段多行）· 超过 25 MB 会提示」。
- **超大文件警告**：文件字段或 binary 文件超过 25 MB 时，发送后的顶部警告条（`警告：…`，多条以 `；` 连接）与「最终请求」预览的黄色警告区显示琥珀色提示「文件字段 `attachments`：文件 `…\big.bin` 较大（27.00 MB），已完整读入内存，上传可能较慢或失败」。
- **重复 Header 与自定义 Content-Type**：最终请求预览的 Headers 列表与原顺序展示同名多行 Header（如 `X-Tag: alpha` / `X-Tag: beta`）以及用户自定义 `Content-Type`（如自定义 multipart boundary），发送时均由 `HeaderMap::append` / `prepare` 原样保留。

### 01e 流式上传进度与取消（REQ-26）

- 发送 binary 或 form-data 文件时，Loading 响应区主体从单行「正在发送请求…」切换为上传播报：Upload 图标（`accent_text`）、标题「正在流式上传文件…」（全部读取完成后为「上传完成，等待服务器响应…」）、36 段 5px 高进度条（已填 `accent` / 未填 `line`）、等宽百分比 `NN%` 与 `已上传 X / Y · 分块读取，不占用整文件内存`，下方提示「可按 Esc 或点击「取消请求」中止上传」。
- 头部 `res-cancel`「取消请求」与「重新发送」策略保持不变；点击取消会中止底层读取并进入现有琥珀色「已取消」面板（不写历史）；上传进度每 80 ms 自动刷新。

### 01c 重复发送策略与取消请求（REQ-28 / RES-09）

- **请求设置新增区块**：「重复发送（同一请求仍在等待响应时）」位于 HTTP 版本下方：两个 26px chip `setting-duplicate-cancel`「取消前一次」（默认）/ `setting-duplicate-parallel`「并行发送」，选中为 `accent_soft` 底 + `accent_line` 边框 + Check，未选中为 `input` 底 + `line` 边框，下方提示说明两种策略及「每个标签页独立保存响应与测试结果」。
- **发送按钮状态**：未发送时为「发送」；Loading 时保持可点击并按策略显示「重新发送」（取消前一次）或「并行发送」（并行），沿用 `accent_soft` 背景与 Refresh 图标。
- **Loading 响应区**：响应头部在「请求中…」胶囊旁新增 `res-cancel`「取消请求」按钮（Stop 图标，Secondary 26px）；居中提示下方添加「等待服务器响应 · 可按 Esc 或点击「取消请求」停止等待」。
- **已取消状态**：取消后响应头部为琥珀色 Warn pill「已取消」（Stop 图标），主体为 `warn_soft` 图标盒 +「请求已取消」标题 +「已取消请求」文本 +「已停止等待响应；后台请求如果稍后完成，其结果会被忽略且不写入历史。」提示；Toast 显示「已取消请求」。
- **多标签页**：每个请求标签页独立保存响应 / 测试 / Console 状态；切换标签立即显示该标签自己的加载 / 成功 / 错误 / 示例状态，后台完成的标签结果在切回时展示。

### 01b GraphQL 请求编辑器（REQ-11 / PRO-07 / PRO-11）

- 入口：请求 Body 标签页模式 chips 末尾新增 `GraphQL`（`body-kind-graphql`）；选择后 `body_badge` / 标签徽章显示 `graphql`。布局为左右两栏（左侧自适应、右侧固定 344px，整体随代码字号缩放）：
  - **左侧 Query 编辑区**：标题行「GraphQL Query」+ `N 行 · M 字符` + 状态胶囊（`待输入` 灰色 / 绿色 Check `语法有效` / 红色 Alert `语法错误`）；下方沿用请求代码编辑器容器（`code_bg` 边框圆角 + 行号 gutter + 等宽 Textarea `graphql_query_input`）；错误时在下方显示红色错误条（Alert 图标 + 完整「GraphQL 语法错误：第 L 行第 C 列（…）」），否则显示「字段提示」条（最多 8 个 `accent_soft` 胶囊 `graphql-hint-{idx}`，以等宽显示字段名 + 返回类型，点击插入光标处；加载 Schema 前显示提示文字）。
  - **OpenAPI 外部 `$ref`（IO-07）**：无新增控件；导入页选择 OpenAPI / Swagger 文件时自动以该文件所在目录解析并内联外部 `$ref`（资源管理器选择或输入相对/绝对路径均可），兼容性报告中不再出现外部 `$ref` 无法解析警告。
- **本地 SDL 加载（PRO-11）**：Schema 行在 `graphql-fetch-schema`「拉取 Schema」右侧新增 `graphql-load-sdl`「加载 SDL」按钮（`Ic::File`，`panel_2` 底 + `line` 描边，24px 高）；未加载 Schema 的空态说明补充「或「加载 SDL」读取本地 .graphql 文件」；加载成功反馈条显示「SDL · 文件名 · N 类型 · M 字段 · 根 X」。
- **SDL 指令校验（PRO-11）**：无新增控件；本地 SDL / URL SDL 解析失败时在原有模态错误条与 Schema 面板红色反馈条显示带行列的中文错误（如指令参数类型不匹配、缺少必填参数、位置不允许、非 repeatable 重复使用等），并保留原 Schema。
- **远端 SDL URL（PRO-11）**：Schema 行在「加载 SDL」右侧新增 `graphql-load-sdl-url`「URL」按钮（Globe 图标，`panel_2` + `line`，24px 高）；点击打开 580px 模态 `graphql_sdl_url_modal`：头部 Globe 图标盒 +「从 URL 加载 SDL」+ 复用当前请求 Headers / 授权 / 变量 / 代理 / TLS / Cookie 副标题 + 关闭 ×；内容区 `SDL URL（支持 {{变量}}）` 等宽输入框（占位 `https://api.example.com/schema.graphql`）、Info 说明（仅 http(s)、响应需为 SDL、成功后替换 Schema 并使在途 introspection 失效、失败保留原 Schema）与红色错误条；底部取消 + `graphql-sdl-url-submit`「拉取并加载」（提交中显示「拉取中…」）。Esc / 遮罩 / 取消关闭。
- **右侧 Variables 与 Schema 面板**：顶部「Variables (JSON)」+ 状态（`空对象` / 绿色 `合法 JSON` / 红色 `JSON 错误`）；62px 高等宽 JSON Textarea（`graphql_variables_input`，错误时红色边框并下方显示中文行列错误）；Schema 行（「Schema」标签 + 搜索输入框 + `graphql-fetch-schema`「拉取 Schema」按钮，拉取中显示旋转图标与 `拉取中…`）；成功/失败反馈条（成功 `ok_soft`「HTTP 200 · N 类型 · M 字段 · 根 Query」，失败 `danger_soft` 原因）；字段列表 `graphql-schema-scroll`（每行 `graphql-schema-field-{idx}` 显示类型名（弱化）+ `field(args): Type` 签名，hover `panel_2`，点击插入查询光标处并替换当前部分标识符，带参数字段插入 `field()`；空态显示 Braces 图标、`尚未拉取 Schema` 与说明「点击「拉取 Schema」复用当前 URL / 授权 / Headers / 代理」）；空 Schema 时列表区域为居中空态卡片；右列整体 `graphql-right-scroll` 可纵向滚动（Variables → GraphQL 订阅面板 → Schema，避免编辑器高度不足时重叠）。GraphQL 订阅面板位于 Variables 下方：标题行「GraphQL 订阅」/ 协商后显示「GraphQL 订阅 · {protocol}」+ 右侧 24px 按钮 `graphql-subscribe-toggle`（Soft「开始订阅」/ DangerSoft「停止订阅」）；下方新增 `graphql-sub-reconnect-toggle` 勾选行（开启文案「断线自动重连（已开启）· 1s → 2s → 4s → 8s 退避并重新订阅」，关闭「断线自动重连（已关闭）」）；反馈条（成功 `ok_soft` / 失败 `danger_soft`）与 112px 高 `panel` 底日志 `graphql-sub-logs`（每行 8.5px 等宽标签 NEXT / SYS / ERROR / WARN / DONE + 9.5px 正文，按最新在前展示最多 30 条）；未订阅且无日志时显示提示「点击「开始订阅」通过 WebSocket 接收 subscription 事件（自动协商 graphql-transport-ws / graphql-ws）」；Schema 列表与空态改为固定高度（150px / 86px）位于订阅面板下方。
- 交互反馈：拉取成功 Toast「GraphQL Schema 已加载」；插入字段 Toast「已插入字段 类型.字段」并标记未保存；语法/JSON 错误与发送失败在响应区显示 `GraphQL 请求错误：…`。

### 06c SSE 事件流调试页（PRO-05 / PRO-12）

- 入口：标题栏 RSS 图标 `tb-sse`（新增自绘 `i-rss`）、命令面板「打开 SSE 事件流调试」、原生菜单「视图 → SSE 事件流调试」、`APILOGUE_START=sse`；布局复用 WebSocket 调试页：标题「SSE 事件流调试」+ 说明 + 状态胶囊（未监听 / 连接中… / 监听中 / 重连中（第 N 次，X ms））+ 暂停 / 继续接收按钮 `sse-pause-toggle`（未暂停为 Secondary + Pause 图标「暂停」，暂停时为 Primary + Play 图标「继续接收」）+ 清空事件按钮。
- 左列：**连接卡**（RSS 图标、URL 输入、开始监听 / 停止监听按钮 `sse-connect`、反馈条、`Last-Event-ID` 标签）、**事件记录卡**（`flex_1`：计数、暂停时显示琥珀色「已暂停」tag 否则显示「本地历史」tag、筛选输入、清空；事件行显示时间、事件类型 tag、`id:` tag、`retry:` tag、字节数与等宽多行 data；筛选词在 data 中以 `StyledText` 高亮 `accent_soft` 底 + `accent_text` 色；滚动容器 `sse-events-scroll` 绑定 `track_scroll`；空态「尚未监听或收到事件」；事件历史持久化并重启恢复，按最新在前排列）。
- 右列（328px）：**连接设置卡**（Headers 多行输入、重连间隔 144px 与单条事件上限并排输入、自动重连开关 `sse-auto-reconnect-toggle`、自动滚动开关 `sse-auto-scroll-toggle`「自动滚动（已开启 / 已关闭）」+ 说明、代理 / TLS 说明）、**已保存的请求卡**（`sse-save-request`、载入 / 删除行与空态、`N / 50` 计数）。
- 状态栏 SSE 分支：左侧 RSS 图标 +「SSE · 监听中/重连中…/未监听」，右侧「SSE · text/event-stream」+ WebDAV 同步状态。

### 07b 系统托盘设置（UX-15）

- 外观与语言 →「显示与语言」卡在等宽字体 / 界面语言行与显示器状态行之间新增 `display-tray-toggle` 勾选块（`panel_2` 圆角 9；启用时 `accent_soft` 底 + `accent_line` 边框 + `checkbox_box` 勾选 + 标题 `accent_text`）：标题「系统托盘（最小化到托盘）」，说明「启用后点击窗口最小化会隐藏到系统托盘：单击 / 双击托盘图标恢复窗口，右键菜单可『显示主窗口』或『退出 Apilogue』；关闭后最小化恢复正常行为。当前平台支持：Windows（其他平台为无操作占位）。」
- 实机截图验证（深色、滚动至显示与语言卡）：启用后勾选块高亮，`state.json.tray_enabled=true`；最小化后窗口隐藏、托盘窗口 `ApilogueTrayWindow` 存在，左键恢复后回到原外观页并保持勾选状态。

### 07 外观与语言（主题设置）

- 设置导航中「外观与语言」选中；页头右侧显示当前主题胶囊「当前：深邃午夜 · 深色」。
- **主题卡片**（`flex_wrap`，每张 204px）：`深邃午夜`（选中态：薄荷绿描边 + 对勾 + 淡绿渐变底）、`晨光白`、`高对比度`、`暖色护眼`、`OLED 纯黑`、`跟随系统`（深浅各半的拼接缩略图，激活时副标题显示当前系统主题）；每张卡片内是真实界面骨架缩略图，直观区分明暗与主色；点击主题卡即时切换并取消跟随，点击「跟随系统」进入跟随模式并监听系统深浅色变化。
- 下方说明「主题由语义 Token 驱动，新增主题只需添加 `themes/<id>.json`，跟随系统会监听系统深浅色变化并实时切换」。
- **显示与语言**：界面缩放（90/100/110/125%）、代码字号步进器（13 px）、等宽字体下拉（Cascadia Code）、界面语言 chips（`language-zh-CN` 简体中文 / `language-en-US` English，激活 `accent_soft` 底 + `accent_line` 描边 + Check）、`language-follow-system` 跟随系统语言勾选行（默认关闭）；切换立即生效并持久化到本机 `state.json.language / follow_system_language`。
- **多语言（M17）**：`locales/zh-CN.json` 与 `locales/en-US.json` 由 `i18n.rs` 编译期内嵌；共享文本原语通过反查资源 + 动态模板翻译，用户内容使用 `raw_*` 原语不翻译；状态栏、侧栏、设置导航、模态与 Toast 随语言切换即时刷新。术语表见 `docs/i18n/GLOSSARY.md`；`APILOGUE_PSEUDO_LOCALE=1` 可启用伪本地化检查截断与遗漏文案（I18N-13）。
- **实时预览**：主按钮/次按钮、成功/冲突状态胶囊、五种方法徽章、聚焦态输入框与 JSON 语法高亮，验证当前主题 token 覆盖完整。
- 主题卡工具栏（THM-12）：标题行下新增 Secondary 按钮 `theme-import-open`「导入主题」（Upload 图标）、`theme-export-current`「导出当前主题」（Download 图标）与 `theme-export-template`「主题模板」（THM-14，Code 图标，导出可编辑模板 `apilogue-theme-template.apilogue-theme.json`），右侧 10.5px `text_faint` 说明「主题文件 .apilogue-theme.json · schema v1 · SHA-256 校验；同名自定义主题覆盖前会先提示」。主题卡下方新增「自定义主题（N）· 仅保存在本机 · 不随数据包 / WebDAV 同步」区块：空态提示或每套自定义主题一张 204px 预览卡 `theme-custom-{id}`（点击应用），卡片下方兄弟行放置 `theme-custom-export-{id}`「导出」与 DangerSoft `theme-custom-delete-{id}`「删除」按钮；导入 / 导出 / 删除结果显示在卡片底部绿 / 红色反馈条。主题开发指南与模板文件见 `docs/THEMES.md` 与 `docs/themes/theme-template.apilogue-theme.json`。
- 右列：当前主题 Token 色板（8 个语义色 + 动态计算的 hex + 语法高亮示例，标题右侧显示当前主题名称）、主题架构三步（资源 → 注册表 → 组件只读 token）、内置主题与扩展（5 套内置主题标记「已内置」；「自定义主题导入 / 导出」标记「已支持」）、对比度基线提示。

---

## 6. 可访问性与国际化

- 文本与背景对比度：主文本 ≥ 12:1（深色）与 ≥ 14:1（亮色）；次文本 ≥ 4.5:1；弱文本仅用于辅助元信息且不承载唯一关键信息；不使用颜色作为唯一状态指示（同时有图标/文字）。
- 可点击控件最小 28×28（桌面鼠标场景），主按钮 40px、表单输入 34px；所有图标按钮在实现时需带 `aria`/可访问名称（GPUI AccessKit）。
- 焦点可见：实现时沿用主色 2px focus ring（圆角同控件），信息密集视图支持全键盘操作；快捷键在 Windows/Linux 用 Ctrl、macOS 用 Cmd。
- 文案全部可外置：本稿为简体中文（默认），英文 locale 需检查同一组件的文本膨胀（建议使用 max-width + ellipsis + tooltip，而不是缩小字号）。
- 中文输入法：所有输入框按 IME 组合输入设计，不拦截组合态按键；等宽字体区域保证中文回退可读（UX-17）。

---

## 7. 工程说明：文件与重新渲染

```
docs/design/
├─ DESIGN.md                # 本文件
├─ render.ps1               # 一键重新渲染 7 张 PNG
├─ mockups/                 # HTML/CSS 源（可直接用浏览器打开）
│  ├─ styles.css            # 设计 token + 全部组件样式
│  ├─ icons.js              # Lucide 风格内联 SVG sprite
│  └─ 01..07-*.html
└─ screens/                 # 导出的 2x PNG（3200×2000）
```

- 重新渲染：`powershell -ExecutionPolicy Bypass -File docs/design/render.ps1`（需要本机 Chrome 或 Edge；每张图 1600×1000 逻辑像素、2x 导出）。
- 修改设计 token 只需改 `mockups/styles.css` 顶部 `:root` 与 `[data-theme="light"]`；新增界面按 `01` 的骨架复制即可。
- `06-update-dialog.html` 通过 iframe 引用 `01-workspace-dark.html` 作为模糊背景，修改 01 会自动同步到 06。
- 实现落点（Rust + GPUI 阶段）：布局参数、颜色 token、组件状态直接映射到 gpui-component 主题；变量胶囊/风险项文案统一走 M17 多语言 key；图标采用 SVG 资源而非 emoji。
- **静态原型实现对照**：已落地位于 `crates/apilogue-app`，`src/screens/*.rs` 与 01–07 设计稿一一对应；主题 Token 已按 M18 资源化为 `crates/apilogue-app/themes/*.json`（`build.rs` 自动嵌入注册表，新增主题 = 新增 JSON 文件）。其中 01 工作区已接入真实请求链路（`apilogue-core` + `apilogue-http` + `apilogue-storage`）：URL / Headers / Body 可编辑、方法按钮循环切换、发送后以真实的 Loading/Success/Error 状态替换设计稿的示例响应，响应 Body/Headers/Cookies 与 Pretty/Raw/Preview 可切换（HTML 安全文本预览、PNG/JPEG/GIF/WebP 图片预览、文本按 Pretty 展示；Headers 支持列表 / 原始抓包文本视图与复制原始响应头、重定向历史 / Header·Body·总计大小分解 / 首字节与下载耗时，Body 支持 Hex 十六进制视图；响应体流式读取上限 20 MB（超出显示「响应体已截断」徽章与说明；手动解压 gzip / deflate / br / zstd 并防解压炸弹），二进制响应显示「二进制」徽章与切换 Hex 提示；响应工具栏「响应视图设置」浮层支持自动换行（续行 `↪`）、11–14px 字号、Pretty JSON 2/4 空格缩进与恢复默认，设置持久化到 `state.json`；请求区与响应区可通过拖拽分隔条调整大小，并可用响应工具栏布局按钮在上下 / 左右分栏间切换，布局与分栏尺寸持久化；响应搜索支持匹配高亮、`Aa` 大小写敏感、`.*` 正则模式、结果计数与上一处 / 下一处循环跳转，右侧标签与工具行在窄响应区自动换行；换行与左右分栏下按实际视觉行定位匹配；Pretty JSON 非空对象 / 数组起始行在代码行号栏提供折叠箭头，折叠后隐藏内部子行、保留起止括号行与原行号并显示「… N 行」胶囊，嵌套折叠按 JSONPath 独立保存，搜索时临时展开并在清空后恢复，发送新请求清空折叠状态，工具栏提供「全部折叠 / 全部展开」批量操作；XML / HTML 响应在 Pretty 下按标签嵌套缩进并高亮标签 / 属性 / 文本（规范化处理指令、注释、CDATA 与 DOCTYPE，HTML void 元素与 script / style 原文保护），元素起始标签同样支持行号栏折叠与「… N 行」提示（RES-02）；大响应 Body / Raw 按每页 400 行分页，底部显示「第 A-B 行 / 共 N 行」与上一页 / 下一页，保留原始行号，折叠后按可见行重新分页，搜索命中自动切换页并滚动定位（RES-11）；删除请求 / 文件夹 / 集合、删除环境、永久删除 / 清空回收站、删除 / 清空快照、清空历史前统一弹出确认对话框（`confirm_modal`，含影响说明、取消与危险操作按钮，Esc / 遮罩关闭，UX-11）；轻量操作结果以右上角 Toast 通知反馈（成功 / 信息 2.8s、错误 5s 自动消失，点击立即关闭，最多 4 条，UX-11））、支持复制响应体与保存响应体到文件，请求历史与编辑状态本地持久化；02 环境与变量页已可真实切换环境、编辑/增删变量、切换启用与 Secret、查看实时解析与引用统计，并驱动工作区的 `{{变量}}` 替换（含全局变量编辑模式）；工作区「参数」标签页顶部展示 Path Variables（路径变量）卡片（识别 URL 路径 :name 占位符、只读变量名 + 可编辑值并支持 {{变量}}，发送时按路径段 URL 编码替换），下方为与 URL 查询字符串双向同步的 Query Params 表格；请求「描述」标签提供左右分栏 Markdown 源码编辑与实时预览（REQ-17：标题 / 段落 / 无序与有序列表 / 引用 / 围栏代码块 / 分隔线 / 粗体 / 斜体 / 行内代码 / 链接，头部显示块数与字符数，空态提示，非空标签显示 `MD` 徽章；描述随请求、草稿、历史快照、数据包与 WebDAV 同步）；响应 `Cookies` 标签顶部与侧栏集合标题新增 Cookie 管理器入口（宽 940px 模态，含自动 Cookie Jar 开关、筛选 / 显示隐藏值 / 清除会话 / 清空全部确认、Cookie 表格与添加编辑表单），自动捕获响应（含重定向各跳）的 `Set-Cookie` 并按域名 / 路径 / Secure / 过期匹配携带 `Cookie` 请求头，会话 Cookie 仅内存、持久 Cookie 值加密写入 `state.json`，单次发送与集合运行器共用（REQ-15）；请求工具栏「生成代码」打开 920px 代码片段弹窗（REQ-20），支持 Rust reqwest / JS fetch / JS axios / Python requests / Go net/http / Java OkHttp 六种可运行代码，预先解析变量 / 路径变量 / Headers 模板与授权，未定义变量在警告条提示，可一键复制并 Toast 反馈；「授权」支持 Bearer / Basic / API Key 自动注入，「设置」支持超时与重定向开关，均真实作用于请求发送；03 WebDAV 同步页已接入真实 PROPFIND / MKCOL / PUT / GET：连接测试、上传 / 下载 / 双向同步、动态状态与日志，远端布局为 `manifest.json` + `workspace.json`（同步集合、工作区配置、环境与全局变量）；WebDAV 密码与请求 / 环境凭据在 `state.json` 中静态加密（Windows DPAPI；其他平台 AES-256-GCM），页面提示「不以明文落盘」。01 工作区的集合树与标签栏已由真实数据驱动：集合与请求的增删改（含内联重命名与复制请求）、可嵌套文件夹（新建 / 子文件夹 / 内联重命名 / 折叠 / 递归删除，文件夹级 Pre-request 与 Tests 脚本继承）、展开/折叠、多标签页打开/切换/关闭（活跃未保存标签显示圆点，标签栏右侧标签溢出菜单列出全部打开标签）、每个请求独立配置与未保存保护（切换 / 关闭前「保存并继续 / 不保存 / 取消」确认弹窗，`draft.json` 自动草稿及重启恢复），并随 `state.json` 持久化与 WebDAV 同步；标题栏搜索框可点击或聚焦输入时按 Ctrl+K 打开全局搜索 / 命令面板（请求 / 文件夹路径 / 方法 / URL / 环境 / 变量名 / 10 个内置命令，Secret 值不参与搜索，Enter 打开首项）；按 Ctrl+Shift+F（或命令面板「跨集合查找与替换」）打开跨集合查找替换弹窗，默认按字面量实时查找集合 / 文件夹 / 请求名称、URL、Headers、Body、脚本与变量并预览，支持区分大小写、「.* 正则」模式、`$1` / `${name}` 捕获组替换与非法正则提示，一键全部替换（COL-14）；工作区快捷键支持 Ctrl+Enter 发送、Ctrl+S 保存、Ctrl+N 新建请求（macOS 使用 Cmd，状态栏显示快捷键提示，弹窗 / 浮层打开时自动屏蔽，UX-05）；请求工具栏可「复制为 cURL」，集合标题终端图标可打开「导入 cURL」弹窗（解析 -X/-H/-d/-u/-L/--max-time/-G/--json 等）。OpenAPI / Swagger 导入支持 Bearer / Basic / API Key 安全方案映射（顶层 security → 集合授权，操作级 security 覆盖或 `security: []` 关闭，自动补全空值变量；不支持的 oauth2 等给出兼容性警告）。02 环境与变量页已支持环境 CRUD（新建 / 内联重命名 / 复制 / 删除 / 切换，至少保留 1 个环境）、`.env` 文件导入当前作用域与导出 `.env`（引号/转义、跳过禁用变量、页头反馈条）、Postman Environment JSON 导入为新环境与导出当前作用域（保留 secret 类型与 enabled 标记），并支持 `{{$guid}}` / `{{$timestamp}}` / `{{$randomInt}}` 等内置动态变量。请求 Body 标签页支持 5 种类型切换：无 / raw / form-data（文本 + 文件字段表格，文件可通过系统选择框或路径输入）/ x-www-form-urlencoded / binary（文件路径 + 系统选择框），发送时分别生成 multipart、URL 编码或原始字节请求体并持久化与同步；请求工具栏「格式化 / 压缩」按钮可对 raw 请求体识别 JSON / XML 格式化（保留键顺序、转义与 XML script/style 原文）或压缩 JSON，语法错误在内联反馈条与 Toast 中显示第 X 行第 Y 列；「脚本」标签页为左右两栏 Pre-request / Tests 编辑器，由内置 QuickJS 沙箱真实执行（pm.test/pm.expect/pm.response/变量读写/Console/pm.sendRequest 回调或 Promise 并复用 Cookie Jar 与请求超时/pm.cookies 读取响应 Cookie/顶层 await 与 setTimeout 等异步能力/`require()` 内置 crypto-js·lodash·moment·uuid 与 `btoa`·`atob`/Postman 旧语法 `postman.*`·`tests[]`·`responseBody`/5s 超时；Script 标签右侧提供代码片段面板（SCR-11：11 个 Pre-request / Tests 片段，点击追加到对应编辑器并显示最近插入提示））；侧栏集合行终端图标可打开「集合配置」弹窗（COL-06：脚本 / 变量 / 授权 / 描述四个标签；脚本按 集合 → 文件夹链 → 请求 顺序执行，集合变量优先级 全局 < 集合 < 环境 并可被 `pm.collectionVariables` 读写，请求授权可「继承集合」或在请求授权标签覆盖，描述为 Markdown 文本并随同步 / Postman 导出保存）；集合行、文件夹行还支持拖拽移动/排序与右键菜单（COL-04/05：新建、复制、重命名、删除、导出、复制为 cURL、收藏置顶 / 取消收藏）；侧栏集合标题下提供快速筛选输入框（COL-09：按集合/文件夹/请求名、方法、URL 过滤并自动展开命中项，无匹配给出清除入口），收藏的集合 / 文件夹 / 请求稳定置顶并显示星标；响应区新增「测试」标签展示断言通过 / 失败原因与 Console，底部测试条实时显示通过 / 失败计数，Pre-request 出错会中止发送并显示错误；响应工具栏搜索框可过滤 Body 匹配行并显示匹配计数，保存图标将响应体写入文件（底部提示已保存文件名）。左侧历史记录保存完整请求快照，支持关键字搜索、点击完整恢复、行内另存为新请求、单条删除与清空。04「集合运行器与测试」页已接入真实顺序运行：集合芯片选择、1–50 次迭代或 CSV / JSON 数据文件（UTF-8 / GBK / GB18030，每行一次迭代，`{{列名}}` 与 `pm.iterationData` 可用）、请求间隔 0–60000 ms 与随机延迟上限 / 最大失败次数 / 最大执行时长停止条件（RUN-12）、开始 / 暂停 / 继续 / 停止（在途请求完成后冻结调度）、上次集合 / 迭代 / 数据文件 / 间隔 / 限制配置持久化、实时执行队列与进度、统计卡、结果明细（含失败断言原因）与 JSON / HTML / JUnit XML 三种报告导出、Console 日志，复用 QuickJS 脚本执行与变量改写；当前不支持运行中修改配置。05「导入与迁移」页已接入真实 Postman Collection v2.0 / v2.1 与 OpenAPI 3.x / Swagger 2.0（YAML / JSON）解析：顶部来源标签切换 Postman / OpenAPI，文件路径 / 系统选择框读取、解析预览与请求列表、兼容性报告、集合变量（含 OpenAPI `base_url` 与参数变量）生成新环境并激活、作为新集合写入（嵌套文件夹重建为真实文件夹树，请求归属对应文件夹；导出集时文件夹路径展平为「文件夹 / 请求名」），完成页展示导入汇总并可跳转工作区；OpenAPI 支持 servers、tags 文件夹、参数占位变量、`$ref`/allOf/oneOf、JSON / form-data / urlencoded 请求体示例与状态码测试脚本生成；右侧「导出集合（Postman v2.1）」列出本地集合，点击后经保存对话框导出标准 v2.1 JSON 并显示结果反馈，可再次导入往返；右侧「配置数据包 .apilogue」可导出全量配置（弹窗切换是否包含历史/明文凭据，默认剔除凭据与 Secret）并导入 `.apilogue` 文件：校验后弹出预览，选择合并导入 / 另存为副本 / 覆盖本地，卡片内显示结果摘要。

---

- 关于页 · 崩溃与诊断卡（DATA-08 / DATA-07）：右列本地数据卡下方增加「崩溃与诊断」卡——标题行 Shield 图标 + 标题、状态行（有日志时琥珀 Alert +「已记录崩溃日志（N 字节）」，无日志时绿色 Check +「暂无崩溃日志」）、诊断日志行（Layers 图标 +「诊断日志 · N 条（logs/apilogue.log，分级 + 脱敏）」）、`bg_2` 等宽自动换行日志路径、`paragraph` 说明（日志路径与脱敏规则）与两个全宽 Secondary 按钮「导出诊断报告」「导出诊断包（JSON）」（`about-export-diag-package`）；启动时存在 `crash.pending` 则右上角显示错误 Toast「检测到上次运行异常退出，已写入崩溃日志（草稿已恢复）」。
- **自动更新策略（UPD-11）**：关于页更新通道卡自动检查开关下方新增「自动更新策略（UPD-11）」区块：三个 `panel_2` chips 横向自适应换行（`update-policy-notify`「仅提示」/ `update-policy-download`「自动下载并询问安装」/ `update-policy-download_on_exit`「自动下载，退出时安装」，选中为 `accent_soft` 底 + `accent_line` 描边 + Check），下方 10px 说明当前策略描述与自动检查关闭时不触发 / 仍可手动检查提示。下载完成后对于退出安装策略显示更新反馈「…将在退出 Apilogue 时自动启动安装包（也可立即手动安装）」与 Toast「更新包已就绪，将在退出 Apilogue 时自动安装」。
- 关于页 · 更新日志卡（UPD-15）：左列更新通道卡与开源许可卡之间新增「更新日志」卡（Refresh 图标 + 标题；右侧「最近 N / 50 条 · 本机保存 · 随诊断包导出」）；列表每行显示 UTC 时间 `HH:MM:SS`、类型标签（检查中性 / 下载强调 / 安装成功绿 / 跳过与回滚琥珀）、版本 `vX.Y.Z` 与 11px 消息（error 级别时间为红色、warn 为琥珀色），最多展示 12 条，空态提示「暂无更新日志；检查、下载、校验、安装、跳过与回滚清理事件会记录在此（最近 50 条，仅本机保存）。」；底部说明日志脱敏、随诊断包导出以及 UPD-13 安装前备份 / 回滚行为。更新日志卡内在日志列表下方新增「上一版本备份 vX」面板（`panel_2` 圆角 9 边框；标题 Shield 图标 + 版本 + 右侧「备份可用 / 备份缺失」tag；第二行 `from → to` 与 `SHA-256 <前 16 位>…`；第三行备份路径；第四行说明 + 右侧 DangerSoft「回滚到上一版本」按钮 `about-rollback-update`）。点击后复用统一危险操作确认弹窗（标题「回滚到上一版本？」，正文列出将恢复的备份路径与目标可执行文件路径，确认按钮「回滚并退出」）。实机截图验证：备份面板显示「上一版本备份 v0.6.2 · 备份可用」、`0.6.2 → 0.7.0 · SHA-256 be030083b1a18584…` 与备份路径；点击后确认弹窗显示路径，确认后应用退出并写出 `rollback.log: restored previous version 0.6.2 from backup`。
- 离线更新包入口（UPD-14）：关于页更新通道卡头部在「检查更新」主按钮左侧新增 Secondary「导入离线更新包」（`about-import-offline-update`，Upload 图标）；更新弹窗头部关闭按钮左侧新增同款 28px `update-import-offline` 按钮。选择清单（`latest.json`）且同目录存在清单声明的安装包时完成 SHA-256 + Ed25519 校验并直接进入「vX 已下载并通过校验」下载完成视图（展示路径 / 大小 / SHA-256 / 签名与「运行安装包」）；失败进入更新失败视图并弹出错误 Toast。
- WebDAV 同步范围（DAV-04）：WebDAV 页「同步范围与策略」卡的五个范围开关改用可点击 chips（沿用原 30px 圆角 chip 样式：激活 `accent_soft` 底 + `accent_line` 描边 + 主色 Check + 数量/「已开启」，未激活 `input` 底 + `line` 描边 + 空心 Check + 数量 + 10px「默认不同步」提示；id `sync-scope-{collections|environments|globals|settings|history}`）；卡片右侧标题动态显示「当前范围：…」；说明条与目录布局注释同步更新。
- WebDAV 冲突策略（DAV-09）：「冲突时（双向同步内容不同）」列用 4 个 26px 高小 chips（`conflict-policy-{newer|local|remote|both}`：保留较新版本 / 本地优先 / 远端优先 / 保留双方副本；激活 `accent_soft` 底 + `accent_line` 描边 + 半粗文字，未激活 `input` 底 + `line` 描边 + `text_muted` 文字），下方以 10px `paragraph` 显示当前策略说明；点击即切换并持久化。
- WebDAV 连接能力探测（DAV-02）：「同步客户端能力」卡在能力胶囊下方新增检测行（Cloud 图标 + 10px `paragraph`「最近检测（HTTP N）：…」，`text_muted`）；尚未测试连接时为 Info 图标 + 浅色提示「尚未检测服务器能力：点击「测试连接」获取服务器类型、DAV 类、允许方法、锁定与 ETag 支持。」。
- WebDAV 首次同步向导（DAV-06 / DAV-24）：新增 680px 模态 `merge_wizard_modal`（遮罩 `0x040912a6`，`merge-wizard-backdrop` / `merge-wizard-panel`）：头部 Cloud 图标框 + 标题「首次同步 · 选择合并策略」+ 副标题 + `merge-wizard-close-x`；`bg_2` 信息卡两行（本地 Terminal 图标 / 远端 Cloud 图标 + 摘要，及同步范围提示）；摘要卡下方新增「字段级差异预览（N 处）」`bg_2` 面板（标题行 `Ic::Swap` + 标题与右侧「范围：… · 凭据 / 敏感值已隐藏」，`merge-wizard-diff-scroll` max 156px 滚动列表，每条为类型标签 `本地独有 / 远端独有 / 字段不同`（accent_soft / warn_soft / panel_2）+ `[类别] 路径` + 并排「本地：…」↔「远端：…」两列（中间 Swap 图标），最多 80 条并提示总数，空态说明无字段差异）；4 个 `wizard_option` 选项行（`merge-choice-newer / local / remote / both`：图标框 + 标题 + 首项「推荐」胶囊 + 10.5px 描述 + ArrowRight，hover 时 `accent_line` 描边 + `panel_3` 背景）；底部说明 + Secondary 取消 `merge-wizard-cancel`。范围与策略卡底部新增右对齐 Ghost 按钮 `sync-wizard-reset`「重新运行首次同步向导」（Refresh 图标，26px 高）。
- WebDAV 同步结果摘要（DAV-05）：右侧「同步状态」卡按钮行下方新增摘要条（`summary_strip`：4 个等宽 30px 高圆角胶囊，背景依次 `accent_soft`（新增，主色数字）/ `panel_2`（更新、删除）/ `bg_2`（冲突为 0）或 `danger_soft` + `danger_text`（冲突 > 0）；每个胶囊为 10.5px 标签 + 12px 粗体数字）；尚无摘要时不渲染。
- WebDAV 并发安全（DAV-21）：不新增控件，复用现有组件——同步后若有未保存编辑或其他已打开标签被远端更新 / 删除，右上角显示 Info Toast 并在右侧同步日志追加 Info 条目；被保留的活动请求继续显示标签栏未保存圆点与草稿状态。
- WebDAV 限流与路径（DAV-22）：「同步客户端能力」卡能力胶囊新增第 6 个「429 重试」（`flex_wrap` 自动换行到第二行）；「上传 / 下载 / 双向同步」提示卡文案补充 429/503 退避与中文目录编码说明。
- WebDAV 数据完整性（DAV-23）：不新增卡片与控件；远端恢复成功时同步日志新增琥珀色 `!` 警告行（`SyncLogLevel::Warn` → `warn_text`）「完整性恢复：…本地数据未受影响」；同步审计文件操作列表新增 `RECOVER` 行（`manifest.backup.json` / `collections/…json` 等分片 / legacy `snapshots/…json`），审计报告日志级别增加 `WARN`；不可恢复时沿用错误状态条与红色日志显示「数据完整性保护：…本地数据保持不变」。
- 运行完成通知（AUTO-05）：Runner 页「停止与延迟」行下方新增「完成通知」行（`normal` 标签 + `panel` 底圆角 26px 块：`Webhook` 标签 + 420px 输入框 `runner_webhook_input` + `http/https · 运行结束 POST JSON 汇总` 提示）；运行结束弹完成 Toast，Console 记录 Webhook 发送结果。
- Runner 并行执行（RUN-11）：运行器页头「重试」输入右侧新增「并发 `输入框` 迭代」小块（`runner_concurrency_input`，宽 36，placeholder `1`；Blur 持久化）；开始运行日志追加「· 并发 N」与「并行执行已启用：最多同时运行 N 个迭代」；结果 / Console / 状态标签沿用既有样式。
- WebSocket / SSE 客户端证书（mTLS）：无新增控件；连接设置卡的「代理 / TLS」说明补充「客户端证书（mTLS）」。SOCKS5 代理（`socks5://` / `socks5h://`）经环境变量或显式选项启用，不新增 UI 控件。
- WebSocket permessage-deflate（RFC 7692）：连接设置卡自动重连下方新增 `ws-permessage-deflate-toggle` 开关行（`panel_2` / 开启 `accent_soft`，主文案「permessage-deflate 压缩（已开启 / 已关闭）」，副文案说明 `Sec-WebSocket-Extensions` 协商与服务器不支持时自动回退）；连接成功反馈与日志显示「已连接 WebSocket（permessage-deflate 压缩）」。

- 配置数据包 ZIP（IO-10）：导入页卡片标题改为「配置数据包 .apilogue / ZIP」；导出弹窗在摘要卡下方新增「导出格式」行，含 `bundle-format-json`「JSON (.apilogue)」与 `bundle-format-zip`「ZIP (.zip)」两个 chip（选中 `accent_soft` + Check，默认 JSON）；选择 ZIP 时密码提示改为「ZIP 格式暂不支持密码加密；请改用 JSON 格式或留空密码」，底部主按钮文字变为「导出 .zip」并默认保存名 `apilogue-backup.zip`；导入文件选择器同时接受 `.apilogue` / `.zip`，沿用既有预览弹窗。
- 无障碍语义（UX-14）：不新增视觉元素；自绘可交互元素补充 AccessKit `role` / `aria_label` / `aria_selected` / `aria_expanded` / `aria_keyshortcuts` / 稳定 AutomationId（标题栏、侧栏分段与集合树、请求 / 响应标签、工具栏按钮、模态 Dialog / AlertDialog、设置导航、环境侧栏、搜索命中行），UIAutomation 可见角色与中文名称。
- 加密配置数据包（IO-10/11）：导出弹窗在「包含凭据」行后新增 `panel_2` 卡片（Lock 图标 +「加密密码（可选）」+ 说明 + 32px 高掩码输入框）；加密 `.apilogue` 导入先显示 520px 密码弹窗（Lock 图标头 + 文件名 + 说明卡 + 错误红条 + `bundle-encrypted-cancel` / `bundle-encrypted-submit`），解密通过后进入原导入预览弹窗。
- 响应视图设置扩展（RES-17）：`response-view-settings` 浮层加宽为 318px 并上移至 `top:420`；新增「代码行高」五档 chips `resp-lineheight-{150,170,190,210,230}`、「等宽字体」chips `resp-font-family-{default,consolas,cascadia_code,jetbrains_mono,courier_new}`（`flex_wrap`）与「按内容类型自动切换视图」开关 `resp-auto-view-toggle`（开启为 `accent_soft` + Check），底部说明「作用于响应代码区」。
- Markdown 扩展语法（REQ-17）：描述预览新增表格卡（`rounded` 8px、`line` 描边、`panel_2` 表头行、数据行顶部 `line` 分隔线、单元格 9px/6px 内边距、按列对齐 `justify_start/center/end`）、任务列表行（14px 勾选框，选中 `accent` 底 + `bg` 色 `Check` 图标，未选 `input` 底 + `line_2` 边框；已勾选文字 `text_muted`，未勾选 `Medium` `text_2`）与嵌套强调 / 删除线（`StrikethroughStyle` thickness 1px + `text_faint` 色）。集合文档导出 HTML 增加 `.markdown table/th/td` 与 `.task-list` / `.task-item` 样式。
- 日志与历史脱敏（SEC-07）：不新增控件；响应「测试」Console、集合运行器 Console 与脚本错误 / 断言失败详情中的敏感头、Bearer / Basic / Token 凭据、敏感 Query 与 Secret 变量字面值统一以 `***` 显示；历史记录存储的敏感请求头字面值与 Secret 变量值同样替换为 `***`（`{{模板}}` 保留）。
- 请求编辑器撤销 / 重做与 Tab 缩进（REQ-27）：请求工具栏「格式化」左侧新增两个 26×24、`panel` 底 + `line` 描边的图标按钮 `req-undo`（`Ic::Undo`）与 `req-redo`（`Ic::Redo`），悬停 tooltip 标明快捷键；多行编辑器接受 `Tab` / `Shift+Tab`（2 空格），撤销 / 重做沿用输入引擎内置历史与 `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z`。
- 网络时间线（RES-13）：`Headers` 标签大小/耗时信息条下方新增「网络时间线」卡（`Clock` 图标 + 标题 + 右侧汇总 `总 N ms · 首字节 N ms · 下载 N ms`）；420px 高 8px 分段条按 DNS（`syn_key`）/ TCP（`accent`）/ TLS（`syn_str`）/ 等待（`warn`）/ 下载（`syn_num`）着色，下方 `flex_wrap` 图例 `timeline-phase-{id}` 为色点 + `名称 N ms` + 百分比，未探测阶段显示 `— 未探测`；有 `note` 时追加 `Alert` + `warn_text` 提示行。
- Runner 数据文件流式读取（RUN-13）：数据文件行解析成功提示在超过 200 行时显示 `文件名 · 200 行（仅加载前 200 行，流式读取） · 列：…`（绿色 Check + `ok`）；未截断时保持 `文件名 · N 行 · 列：…`；启动运行日志在 `truncated` 时显示「数据文件超过 200 行，仅运行前 200 行」。
- WebDAV 多设备并发（DAV-14 / DAV-15）：不新增控件；412 / 423 同步失败沿用错误状态条、红色日志与审计摘要显示中文原因（「远端已被其他设备更新（HTTP 412 前置条件失败）…本地数据未变」/「远端资源已被其他客户端锁定（HTTP 423）…」），`SyncLogLevel::Error`；服务器支持 LOCK 时由上传流程自动持有短锁，不支持时透明降级为 ETag 条件请求，界面无额外提示。
- WebDAV 增量同步（DAV-13 / DAV-07）：不新增控件；上传 / 双向同步成功日志与审计摘要显示「增量 X 分片 / 复用 Y 分片」，审计文件操作列出实际 PUT 的变更分片（`collections/…json`、`environments/…json`、`settings.json`、`globals.json`、`history.json`）与清单文件；读取 / 下载审计以「（增量分片）」表示按分片读取与校验。
- WebDAV 安全传输（DAV-16）：连接配置卡在用户名/密码行下新增一行——左列「自签 CA 证书（PEM，可选）」等宽输入框 + Secondary「选择文件…」按钮（`webdav-ca-pick`，Folder 图标），右列「HTTPS 安全传输」34px 高开关（`webdav-allow-insecure`：`ui::checkbox_box` + 文案「强制 HTTPS · 证书校验开启」/「已允许非 HTTPS（不推荐）」+ 右侧 Shield / Alert 图标；开启时 `danger_soft` 底 + `danger_text` 描边与文字）；下方新增 Shield 说明行；左列主内容 `webdav-main-scroll` 可纵向滚动以容纳新增行。
- 导出脱敏（IO-15）：导入页「导出集合（Postman v2.1）」卡顶部新增复选框行（16px `ui::checkbox_box`，未选 `input` 底 + `line_3` 边框，选中主色底 + `on_accent` Check），标题「包含敏感值」+ 10px 说明，未选中 `panel_2` 底、选中 `danger_soft` 底 + `warn` 描边；环境页页头在「导出 Postman」后新增 28px 高 `env-export-secrets-toggle` 胶囊（复选框 +「导出含敏感值」，选中 `danger_soft` + `danger_text` 描边与文字）；复选框样式抽为 `ui::checkbox_box` 供两页复用。
- 智能粘贴（IO-17）：侧栏集合标题行新增剪贴板图标按钮（位于终端「导入」与 Cookie 之间，沿用 24px 图标按钮样式）；「导入 / 粘贴请求」弹窗沿用原 cURL 弹窗布局（640px，标题与说明改为支持 cURL / HTTP 报文 / URL），等宽 Textarea 示例增加 HTTP 报文；URL 输入框粘贴识别后以 Toast 反馈（成功）并自动填充；图标新增自绘 `i-clipboard`，并同步 `docs/design/mockups/icons.js`。
- 数据版本迁移提示（DATA-02 / UPD-19）：不新增独立页面；启动完成旧版本 `state.json` 迁移后，在右上角 Toast 层显示信息提示（文案含版本 `v1 → v2`、规范化项数与 `backups/state-pre-migration-…json` 路径），失败 / 未来版本显示错误 Toast；Toast 文案使用自动换行段落，长路径不会截断。数据与备份页「文件与目录」与 `data-copy-structure` 摘要同步列出 `migration-notice.json`、`migration.log` 与迁移前备份文件。
- 导入页 HAR 抓包（IO-08）：来源标签栏在「OpenAPI / Swagger」后新增 `HAR 抓包` 标签（`import-src-har`，`Ic::Wifi`）；来源卡标题「HAR 抓包文件（浏览器 Network → Export HAR，HAR 1.2）」，副标题与文件提示说明按页面分组、映射方法 / URL / Headers / 请求体并过滤伪首部与传输头；解析预览、兼容性报告与右侧摘要复用现有卡片（例如提示「请求 `v1/upload` 的 multipart 表单包含 1 个文件字段：HAR 仅保存文件名…」）。
- 导入页 Postman 备份（IO-05）：来源标签栏在「HAR 抓包」后新增 `Postman 备份`（`import-src-postman-backup`，`Ic::Package`）；来源卡标题「Postman 备份 / 数据目录（Export Data 全量备份）」，说明文字自动换行，按钮行新增「选择目录…」（`import-pick-dir`）；预览摘要下新增薄荷绿摘要卡 `backup_summary`（Package 图标 + 「Postman 备份：N 个集合 · M 个环境 · K 个全局变量块（共 R 个请求）」+ 导入规则），右侧「将导入的内容」增加「环境」「全局变量块」行并把「新集合」显示为备份中的集合数，footer 主按钮为「导入备份（R 个请求）」，完成页显示「备份中的环境（首个「…」）已追加到环境列表，全局变量已按 key 合并到全局作用域；当前激活环境保持不变…」；页面副标题改为自动换行并提及 Postman 备份 / 数据目录；来源卡底部提示改为 `paragraph` 自动换行不再被右侧裁切。
- 关于页（UX-16，`screens/about.rs`）：沿用设置页 226px 侧栏（「关于 Apilogue」`nav-about` 激活态左侧 2px 薄荷绿标 + `sel` 背景）与 `page_head`；主区 `about-scroll` 纵向滚动、左宽右 330px 双列——hero 卡（52px `accent_soft` Terminal 图标 + 标题 / 版本 / 本地优先胶囊 + 构建号 / commit / 分支 / 构建时间中性胶囊）、**更新通道与更新源卡**（`update_channel_card`：30px 通道 chips，选中 `accent_soft` + Check，右侧 Primary「检查更新」按钮；副标题显示当前通道说明；反馈条展示最近检查 / 下载结果；分隔线后为自动检查更新开关 `about-update-auto-toggle`（`accent_soft` 底 + `checkbox_box` + 说明 + 右侧间隔胶囊）、检查间隔输入（110px）与自定义清单 URL 输入（等宽，留空使用通道默认 GitHub Releases）、下载镜像源输入、`bg_2` 等宽「当前生效清单 URL」块、状态 / 最近检查时间 / 清单来源 / 镜像配置标签；已跳过版本时显示琥珀色提示条与「清除跳过」按钮 `about-update-clear-skip`；底部说明更新遵循全局代理 / PAC / TLS 与自定义 CA，仅允许 HTTPS（本机回环用于本地 Mock），下载后强制校验 SHA-256 与 Ed25519）、开源许可卡（28px 双列行：等宽组件名 / 许可摘要）、右侧构建信息卡（30px 键值行）与本地数据卡（`bg_2` 等宽自动换行路径 + 分隔线 + Git 友好存储开关：未启用 `panel_2` 底、启用 `accent_soft` 底 + `accent_line`，`checkbox_box` + 标题 + 10px 脱敏/稳定输出说明；启用后追加 `git/` 路径块、绿色/红色反馈条与 28px Secondary「立即写入镜像」按钮）；尚未单独出稿，视觉沿用设置页卡片与胶囊体系。

### gRPC 调试页（PRO-06 / PRO-10）

- 沿用 WebSocket / SSE 调试页的双列布局与卡片体系：页头标题「gRPC 调试」+ 说明 + 阶段状态胶囊（未调用 / 调用中… / 流已打开 / 调用成功 / 调用失败）+ 清空记录按钮。
- 左列：**连接与 Schema** 卡（服务器地址等宽输入 + `TLS / 明文 h2c` 与 `校验证书 / 跳过校验` 两个切换芯片；Proto 文件路径 + 选择 / 加载 Proto / 服务反射按钮；导入路径 + Deadline ms 输入；`Metadata` 等宽多行文本域；反馈条；已选方法胶囊 + 输入 → 输出类型）；**请求消息（JSON）** 卡（等宽多行编辑区，Unary / Server Streaming 提供「填充示例 / 开始调用」，流式请求进行中切换为「发送消息 / 结束发送 / 取消调用」并显示琥珀色进行中胶囊）；**调用日志** 卡（最新在前，每条含时间 / 方向标签 SEND·RECV·SYS / 字节数与等宽多行 JSON / 状态详情）。
- 右列：**方法浏览** 卡（按 service 分组的方法行，选中为 `accent_soft` 底 + `accent_line` 描边，类型胶囊：Unary 中性、Server/Client Stream 绿色、Bidi Stream 琥珀）；**调用状态与错误详情** 卡（状态码胶囊 + message + `grpc-status-details-bin` 解码 JSON 滚动块）；**说明** 卡（反射、Metadata `-bin`、TLS/mTLS 与 well-known types 提示）。
- 图标沿用 `Ic::Layers`（标题栏 `tb-grpc` 与卡片标题）；不新增设计稿，遵循 `DESIGN.md` Token 与卡片圆角 / 边框约定。英文长标签在窄列中允许换行，保持 I18N-07 兼容。

### HTTP/3 请求（PRO-03）

- 请求「设置」标签的 HTTP 版本 chips 增加第四项 `HTTP/3`（id `setting-http-http3`），与自动 / HTTP/1.1 / HTTP/2 同一 chip 样式；下方提示说明 QUIC、仅 `https://`、直连且不支持代理与流式上传。响应区继续使用现有协议版本元数据展示 `HTTP/3`，无需新增独立页面。

### 文档发布与评论（MOCK-06）

- 集合文档模态保持 980px 面板：统计行增加「N 条评论」tag；新增「文档 / 评论 N」标签 chips；站点栏提供「发布本地文档站 / 重新发布」按钮，发布后显示 URL 以及「打开文档站」「停止」「复制地址」操作。
- 评论页包含评论表单卡（目标 chips 滚动区 + 作者输入 + 评论 Textarea + 添加按钮）与评论列表（目标 tag、作者、UTC 时间、待处理/已解决 tag、行内标记/删除按钮、纯文本正文）。视觉沿用文档模态的 `panel` / `line` / `accent_soft` 与标签样式，不新增设计稿。

### 脚本调试（SCR-20）

- Script 标签约束条右侧新增两个 Secondary 小按钮「调试 Pre」「调试 Tests」；点击打开 1040×680 模态弹窗：左侧为只读脚本源码行（行号 + 断点红点 / 暂停行强调色高亮，点击行切换断点），右侧为调试控制（开始调试 / 暂停 / 继续 / 单步 / 停止 / 清空断点）、变量查看与执行输出三张卡片。
- 状态胶囊沿用现有协议调试页样式（未启动 / 运行中 / 已暂停 / 已完成 / 已停止 / 执行错误）；变量行使用 scope 小标签 + 等宽 `name = value`；输出使用等宽 Console 与断言结果列表；不新增设计稿。

### 消息协议调试页（PRO-08 MQTT / Socket.IO）

- 沿用协议调试页双列布局与卡片体系：页头标题「消息协议调试」+ 说明 + 当前协议状态胶囊 + 清空记录；下方为协议切换 chips（`MQTT 3.1.1` / `Socket.IO v4`）。
- MQTT：左列 **连接配置** 卡（Broker 地址、TLS 校验证书 chip、连接 / 断开、Client ID、用户名、密码、Keep Alive）、**订阅主题** 卡（主题输入、QoS 0–2 chips、订阅 / 取消订阅、已订阅主题胶囊）、**发布消息** 卡（主题、QoS 0–1 chips、Retain chip、发布、负载多行文本域）与 **消息日志** 卡；右列「当前会话」与「说明」卡，沿用 `Ic::Zap`（标题栏 `tb-messaging` 与卡片图标）。
- Socket.IO：左列 **连接配置** 卡（服务器地址、命名空间、连接 / 断开、Auth JSON 与握手 Header 多行文本域）、**发送事件** 卡（事件名称与参数 JSON）与 **消息日志** 卡；右列「当前会话」与「说明」卡。日志区分 SEND / RECV / SYS，采用与 gRPC / WebSocket 日志一致的等宽多行样式；不新增设计稿，遵循现有 Token 与卡片圆角 / 边框约定。

## 8. 范围说明

- 已出具 **P0/MVP 相关全部核心界面**（主工作区、环境与变量、WebDAV 同步、导入迁移、外观与主题）以及 P1 中视觉信息量最大的 Runner/测试与在线更新（06 弹窗已实现检查 / 下载进度 / 校验结果 / 跳过 / 重试的动态状态，关于页提供更新源与自动检查配置）。
- 主题覆盖深色（默认）与亮色两套完整 token，并在 07 界面给出主题切换、跟随系统入口与后续更多主题的扩展位。
- 未单独出图（沿用同一设计语言扩展即可）：设置中的代理/备份子页、Mock Server、gRPC/WebSocket/GraphQL 专属编辑器、命令行 Runner 等 P2/P3 界面；回收站（COL-12）作为主工作区模态弹窗沿用现有模态样式实现，尚未单独出稿；主工作区侧栏右缘新增 6px 可拖拽手柄（260–420px，默认 286px），集合/文件夹折叠状态、侧栏宽度与侧栏选中标签随 `layout.json` 重启恢复（COL-11）；全局搜索 / 命令面板支持 ↑↓ 循环选择、自动滚动、悬停选中、Enter 打开当前项与 Esc 关闭（COL-09）；响应字符集胶囊在存在 `Content-Encoding` 时显示压缩前后尺寸，点击打开「响应解码字符集」弹窗（自动 / UTF-8 / GBK / GB18030 / Big5 / Shift_JIS / Latin-1，RES-18）；响应工具栏相机图标保存请求 / 响应快照，图层图标打开「请求 / 响应快照」双栏弹窗（RES-16）；对比图标打开「响应对比」弹窗（左右选择当前响应 / 快照、交换、JSON 字段级新增/删除/修改 diff 卡片与非 JSON 文本回退，RES-20）；集合树拖拽时悬停到请求行 / 文件夹行 / 集合行显示 `accent_soft` 背景 + `accent` 描边放置高亮（COL-04）；Pretty JSON 响应行右键弹出「JSON 字段提取」菜单，可复制 JSONPath / 字段值 / 格式化片段（RES-21）；Pretty JSON 折叠箭头位于代码行号栏左侧（宽 50px），折叠行尾显示「… N 行」胶囊，Body 工具栏搜索框前提供「全部折叠 / 全部展开」文字按钮；XML / HTML Pretty 视图使用相同标签缩进与折叠样式（RES-02）；大响应分页栏 `res-pager` 位于代码区底部、沿用状态条次要文字与 `panel` 按钮样式（RES-11）；Path Variables 卡片沿用 Query Params 代码区容器样式（标题行 + 列头 + 42px 输入行，最大高 180 滚动，REQ-04）；代码片段生成弹窗（REQ-20）作为宽 920px 工作区模态弹窗实现（语言 chips + 警告条 + 行号代码预览 + 复制代码），尚未单独出稿；请求工具栏「格式化 / 压缩」按钮与请求体格式反馈条（REQ-27）沿用工具栏 chip 按钮与状态条样式，尚未单独出稿；请求「描述」标签的左右分栏 Markdown 编辑与预览（REQ-17）作为脚本编辑区分栏的复用样式实现，尚未单独出稿；Script 标签右侧代码片段面板（SCR-11，宽 190px，含 Pre-request / Tests 分组片段按钮与最近插入提示）作为脚本编辑区附加栏实现，尚未单独出稿；Script 标签顶部脚本运行约束条（SCR-16：启用脚本执行勾选框、单脚本超时 ms 输入、内存上限 MB 输入、Runner 脚本错误时停止勾选框，`panel` 背景 + 边框圆角 + 自动换行）沿用现有输入与勾选样式实现，尚未单独出稿；Cookie 管理器（REQ-15）作为宽 940px 工作区模态弹窗实现（顶部 Cookie 图标 + 数量 tag + 自动开关，工具栏筛选与操作，表格列宽：名称/值弹性、域名 160、路径 76、类型/属性 170、过期 126、操作 50，底部添加/编辑表单与表单反馈条），尚未单独出稿；统一危险操作确认弹窗（UX-11）沿用宽 460 模态面板、红色 `Alert` 图标与 `DangerSoft` 确认按钮，尚未单独出稿；Toast 通知层（UX-11）固定在右上角（top 56px / right 18px，宽 360px），圆角面板按成功绿 / 信息强调色 / 错误红描边并带图标，点击关闭，尚未单独出稿；跨集合查找与替换弹窗（COL-14）作为工作区模态弹窗沿用统一表单 / 预览列表样式实现，尚未单独出稿（查找区含「区分大小写」与「.* 正则」切换，非法正则显示红色错误行）；工作区状态栏左侧在「离线优先 · 数据仅存本地」后追加 `Ctrl+Enter 发送 · Ctrl+S 保存 · Ctrl+N 新建请求` 快捷键提示（UX-05）；后续设计时复用本文件的 token、主题资源与组件约定。
