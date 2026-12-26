# Apilogue 功能清单（对标 Postman）

> 技术栈：Rust + GPUI（桌面端 API 调试工具）
> 版本：v0.6（需求梳理稿，已做缺口评审，关键决策已确认）
> 优先级：P0 = MVP 必做；P1 = 第二阶段；P2 = 增强；P3 = 远期 / 可选

---

## 1. 产品定位

- **是什么**：本地优先、离线可用的桌面端 API 开发与调试工具，对标 Postman 的核心能力。
- **无云端账号**：应用不提供注册/登录，不依赖自有云服务；所有数据默认存于本地。
- **数据迁移与同步**（二选一或组合使用）：
  1. **导出 / 导入配置数据**：将完整配置数据（集合、环境、全局变量、设置等）导出为数据包，在另一台设备导入，实现备份与迁移。
  2. **WebDAV 远程同步**：对接自托管/第三方网盘（Nextcloud、坚果云、Alist 等）实现多设备同步，不绑定具体厂商。
- **不是什么**：不做云端账号体系、团队协作、在线 Mock 托管。
- **目标用户**：后端 / 前端 / 测试工程师，日常调试 HTTP 接口、管理接口集合与测试用例。

---

## 2. 功能模块总览

| 编号 | 模块 | 英文 | 优先级 |
|---|---|---|---|
| M1 | 工作区与集合管理 | Workspace & Collections | P0 |
| M2 | 请求构建器 | Request Builder | P0 |
| M3 | 响应查看器 | Response Viewer | P0 |
| M4 | 环境与变量 | Environment & Variables | P0 |
| M5 | 脚本与测试 | Scripting & Tests | P1 |
| M6 | 集合运行器 | Collection Runner | P1 |
| M7 | 协议支持 | Protocols | P1/P2 |
| M8 | 认证与安全 | Auth & Security | P0/P1 |
| M9 | 导入导出与互操作 | Import & Export | P0/P1 |
| M10 | Mock 与文档 | Mock & Docs | P2/P3 |
| M11 | 自动化与集成 | Automation & CI | P2 |
| M12 | 云端账号与团队协作 | Cloud Collaboration | 不做（非目标） |
| M13 | 桌面应用体验 | App UX | P0 |
| M14 | 数据存储与可靠性 | Data & Reliability | P0 |
| M15 | WebDAV 远程同步 | WebDAV Remote Sync | P0/P2 |
| M16 | 在线更新 | Auto Update | P1/P2 |
| M17 | 多语言 | Internationalization (i18n) | P1/P2 |

---

## 3. 详细功能清单

### M1 工作区与集合管理（P0）

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| COL-01 | 工作区 | 默认本地工作区；新建 / 重命名 / 切换 / 删除 | P0 |
| COL-02 | 集合树 | 集合 → 文件夹（可嵌套）→ 请求 的树形结构 | P0 |
| COL-03 | 集合/文件夹/请求 CRUD | 新建、重命名、复制、删除、收藏置顶 | P0 |
| COL-04 | 拖拽排序与移动 | 集合内及跨集合拖动，支持放到文件夹/根级 | P0 |
| COL-05 | 右键菜单 | 新建请求/文件夹、复制、重命名、删除、导出、复制为 cURL 等 | P0 |
| COL-06 | 集合配置 | 集合级变量、集合级 Auth、集合级脚本、Markdown 描述 | P1 |
| COL-07 | 多标签页 | 同时打开多个请求 Tab；未保存标记与关闭确认；Tab 溢出菜单 | P0 |
| COL-08 | 未保存保护 | 切换/关闭前提示保存、不保存、取消；自动草稿 | P0 |
| COL-09 | 全局搜索/过滤 | 按名称、URL、方法、集合内容搜索；当前集合内快速过滤 | P1 |
| COL-10 | 历史记录 | 自动记录已发送请求（时间、方法、URL、状态码、耗时）；点击还原；搜索；删除/清空；保存为请求 | P0 |
| COL-11 | 展开/折叠状态持久化 | 集合树状态、选中的 Tab、侧栏宽度等布局状态重启保留 | P1 |
| COL-12 | 回收站 | 软删除与恢复 | P2 |
| COL-13 | 集合版本历史 | 快照/差异对比 | P3 |
| COL-14 | 跨集合查找与替换 | 按名称 / URL / Header / Body 内容全局查找；支持批量替换变量名、URL 前缀等 | P2 |

### M2 请求构建器（P0）

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| REQ-01 | 请求方法 | GET / POST / PUT / PATCH / DELETE / HEAD / OPTIONS + 自定义方法 | P0 |
| REQ-02 | URL 输入栏 | 变量高亮、历史/变量自动补全、协议与主机提示、发送按钮、保存按钮 | P0 |
| REQ-03 | Query Params | 表格编辑（key / value / description / 启用开关）；与 URL 双向同步；自动 URL 编码；批量编辑 | P0 |
| REQ-04 | Path Variables | 识别 URL 中的 `:id` 占位符，生成 path 变量表格并替换 | P1 |
| REQ-05 | Headers | key / value / description / 启用开关；常见 Header 补全；自动头（Host、Content-Length 等）只读展示；批量编辑 | P0 |
| REQ-06 | Body - none | 无请求体 | P0 |
| REQ-07 | Body - raw | JSON / XML / Text / HTML / JavaScript；JSON 格式化与压缩 | P0 |
| REQ-08 | Body - form-data | 文本字段 + 文件字段（文件选择、多文件、类型选择） | P0 |
| REQ-09 | Body - x-www-form-urlencoded | 键值表编辑 | P0 |
| REQ-10 | Body - binary | 选择单个文件作为请求体 | P1 |
| REQ-11 | Body - GraphQL | Query 编辑器 + Variables JSON | P2 |
| REQ-12 | Auth - 基础 | No Auth、Bearer Token、Basic Auth、API Key（Header/Query） | P0 |
| REQ-13 | Auth - 完整 | Digest、OAuth 1.0a、OAuth 2.0（授权码/PKCE/客户端凭证/密码，Token 获取与自动刷新）、JWT Bearer、AWS SigV4、Hawk、NTLM 等 | P1 |
| REQ-14 | Auth 继承 | 请求 → 文件夹 → 集合 的 Auth 继承与覆盖 | P1 |
| REQ-15 | Cookies | Cookie 管理器、自动 Cookie Jar（按域名存储/发送/会话保持） | P1 |
| REQ-16 | 请求设置 | 跟随重定向/最大次数、SSL 证书校验、超时、代理、HTTP 版本、客户端证书 | P1 |
| REQ-17 | 请求描述 | Markdown 文档编辑与预览 | P1 |
| REQ-18 | 从 cURL 导入 | 粘贴 cURL 自动解析为方法/URL/Headers/Body/Auth | P0 |
| REQ-19 | 复制为 cURL | 一键生成 cURL 命令 | P0 |
| REQ-20 | 代码片段生成 | Rust(reqwest)、JS(fetch/axios)、Python(requests)、Go、Java(OkHttp) 等 | P1 |
| REQ-21 | 最终请求预览 | 展示变量替换后的实际 URL/Headers/Body | P2 |
| REQ-22 | 重复请求 / 另存为 | Duplicate、Save As | P0 |
| REQ-23 | 请求收藏/固定 | 常用请求置顶 | P1 |
| REQ-24 | URL 编码与解析边界 | 已编码字符（如 `%2F`、`%20`）原样保留不二次编码；`+` 与空格处理正确；重复 Query key 保留；保留 Header 顺序与大小写；URL 非法时给出定位提示 | P0 |
| REQ-25 | 请求体边界处理 | 多文件 form-data、自定义 Content-Type、缺失文件/路径失效提示、超大文件提示、重复 Header 支持 | P1 |
| REQ-26 | 大文件上传 | 文件请求体流式发送（不整文件读入内存）、上传进度、取消 | P1 |
| REQ-27 | 请求编辑器辅助 | 撤销/重做、JSON/XML 格式化与语法错误定位、Tab 缩进、编辑器快捷键 | P1 |
| REQ-28 | 重复发送策略 | 同一请求重复发送时「取消前一次 / 并行发送」可配置；多标签页并发请求状态独立 | P1 |
| REQ-29 | OAuth2 边界场景 | 回调端口被占用时自动换端口或提示；无法打开浏览器时支持手动粘贴回调 URL/授权码；设备码流程；Token 刷新失败提示 | P2 |

### M3 响应查看器（P0）

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| RES-01 | 响应概要 | 状态码 + 文案、耗时、响应大小、协议版本、远端地址 | P0 |
| RES-02 | Body - Pretty | JSON / XML / HTML 自动格式化 + 语法高亮 + 折叠 + 搜索 + 复制 | P0 |
| RES-03 | Body - Raw | 原文视图、自动换行开关、行号 | P0 |
| RES-04 | Body - Preview | HTML 安全预览、图片、PDF、字体预览（P2） | P1 |
| RES-05 | 响应 Headers | 列表视图 + 原始头视图 | P0 |
| RES-06 | 响应 Cookies | 解析 Set-Cookie 并展示 | P1 |
| RES-07 | Test Results | 断言通过/失败数量、逐条详情、失败原因 | P1 |
| RES-08 | 错误展示 | DNS 失败、连接拒绝、TLS/证书错误、超时、取消；给出可读错误信息 | P0 |
| RES-09 | 加载与取消 | 发送中动画、取消请求、并发请求管理 | P0 |
| RES-10 | 保存/复制响应 | 保存 Body 到文件、复制 Body/Headers | P0 |
| RES-11 | 大响应处理 | 虚拟滚动、超出阈值截断提示/分页预览、流式渲染、二进制检测、解压大小上限保护（防 gzip 炸弹） | P0 |
| RES-12 | 二进制/Hex 视图 | Hex + ASCII 查看 | P2 |
| RES-13 | 网络时间线 | DNS / TCP / TLS / TTFB / Download 分段耗时 | P2 |
| RES-14 | 重定向历史 | 展示每一跳状态码与 Location | P2 |
| RES-15 | 响应大小分解 | Header / Body / 总大小 | P2 |
| RES-16 | 请求/响应快照 | 保存当次请求与响应快照，便于对照 | P2 |
| RES-17 | 响应视图设置 | 换行、字体大小、Pretty 缩进宽度 | P0 |
| RES-18 | 字符集与内容编码 | 按 Content-Type charset 自动解码（UTF-8 / GBK / GB18030 / Latin-1 等，可手动切换解码）；自动解压 gzip / deflate / br / zstd 并展示压缩前后大小；解码失败回退原始字节并提示 | P0 |
| RES-19 | 响应搜索增强 | 搜索高亮、匹配计数、上/下一个跳转、大小写敏感与正则开关（兼容虚拟滚动） | P1 |
| RES-20 | 响应对比 | 两次响应 / 两个 Example 之间的字段级 diff | P2 |
| RES-21 | JSONPath / 字段提取 | 右键一键复制 JSONPath、字段值或格式化片段 | P2 |

### M4 环境与变量（P0）

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| ENV-01 | 环境管理 | 新建 / 复制 / 重命名 / 删除 / 切换激活环境 | P0 |
| ENV-02 | 变量作用域 | Global、Collection、Environment、Local（脚本/Runner）、Data（数据文件）、Dynamic；优先级从高到低 | P0 |
| ENV-03 | 变量表格 | key / value / description / 启用；批量编辑（文本模式） | P0 |
| ENV-04 | 模板替换 | `{{var}}` 支持 URL、Params、Headers、Body、Auth、脚本等 | P0 |
| ENV-05 | 动态变量 | `$guid`、`$timestamp`、`$isoTimestamp`、`$randomInt`、`$randomAlphaNumeric`、`$randomEmail`、`$randomFirstName` 等 | P1 |
| ENV-06 | 变量自动补全 | 输入 `{{` 弹出可用变量列表并插入 | P1 |
| ENV-07 | 变量高亮与查看 | 已定义变量高亮、hover 显示当前值；未定义变量警告 | P1 |
| ENV-08 | Secret 变量 | 值掩码显示、导出时排除、日志脱敏 | P1 |
| ENV-09 | 快速切换器 | 顶部环境下拉 + 当前变量值查看器 | P0 |
| ENV-10 | 初始值/当前值 | 区分 persisted 初始值与本地当前值 | P2 |
| ENV-11 | 作用域解析预览 | 查看某变量最终命中哪个作用域 | P2 |
| ENV-12 | 变量边界处理 | 未定义变量保留原样并在发送前警告；循环引用检测；变量值含换行/特殊字符原样保留；明确 URL 编码时机（替换后编码或按字段） | P1 |
| ENV-13 | 全局变量管理界面 | 独立的 Global Variables 编辑入口与快速查看器 | P1 |
| ENV-14 | 未使用变量检测 | 标记未被任何请求引用的变量并支持批量清理 | P2 |
| ENV-15 | 环境批量导入 | 从 `.env`、`key=value` 文本导入到环境；导出为同样格式 | P2 |
| ENV-16 | 变量变更即时生效 | 切换环境或脚本修改变量后，已打开 Tab 的变量高亮与当前值即时刷新 | P1 |

### M5 脚本与测试（P1）

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| SCR-01 | 脚本编辑区 | Pre-request Script、Post-response（Tests）两个脚本区，代码高亮 | P1 |
| SCR-02 | 脚本层级与顺序 | 请求级、文件夹级、集合级；执行顺序：集合 → 文件夹 → 请求；支持继承 | P1 |
| SCR-03 | JS 运行时 | 嵌入式 ECMAScript 引擎（QuickJS / Boa），执行超时限制、隔离 | P1 |
| SCR-04 | `pm.test` / `pm.expect` | 断言注册与 Chai 风格断言库子集（equal、eql、include、match、have.property、be.above 等） | P1 |
| SCR-05 | `pm.request` | 读取/修改 方法、URL、Headers、Body | P1 |
| SCR-06 | `pm.response` | code、status、headers、responseTime、responseSize、text()、json() | P1 |
| SCR-07 | 变量 API | `pm.environment`、`pm.globals`、`pm.collectionVariables`、`pm.variables`、`pm.iterationData` 的 get/set/unset | P1 |
| SCR-08 | `pm.sendRequest` | 脚本内异步发送辅助请求（回调 / Promise） | P1 |
| SCR-09 | 流程控制 | `pm.execution.setNextRequest`、`skipRequest`、`pm.cookies` | P2 |
| SCR-10 | Console 面板 | `console.log/info/warn/error` 输出展示 | P1 |
| SCR-11 | 代码片段库 | 右侧 snippets：断言状态码、断言 JSON 字段、设置变量等，一键插入 | P1 |
| SCR-12 | 测试结果统计 | 通过/失败/跳过计数与详情，失败定位到脚本行（P2） | P1 |
| SCR-13 | 旧语法兼容 | `tests[]`、`postman.setEnvironmentVariable` 等，保证导入的旧集合脚本可运行 | P1 |
| SCR-14 | 脚本错误处理 | 异常信息、超时中断、执行日志 | P1 |
| SCR-15 | 脚本自动补全 | pm API / 变量补全 | P2 |
| SCR-16 | 脚本运行约束 | 单脚本执行超时（默认值可配）、内存上限、禁用脚本总开关、Runner 中脚本错误继续/停止策略可配置 | P1 |
| SCR-17 | 异步脚本支持 | async/await、Promise、setTimeout 白名单与时长限制 | P1 |
| SCR-18 | 沙箱内置库兼容（Postman 脚本不改即可运行） | 导入的 Postman 集合脚本需无需修改即可执行：支持 `require()` 常用内置模块（lodash、CryptoJS、cheerio、xml2js、atob/btoa、uuid、ajv/tv4、moment 等）并公布兼容清单；不支持的 API 在导入报告中标出 | P1 |
| SCR-19 | 脚本请求一致性 | `pm.sendRequest` 复用全局代理、证书、Cookie Jar 与超时配置；不计入主请求结果 | P1 |
| SCR-20 | 脚本调试 | 断点、单步执行、变量查看 | P3 |
| SCR-21 | Postman 脚本兼容性回归 | 以官方/真实 Postman 集合脚本为测试集，持续验证「导入→运行→断言」通过；输出脚本兼容性报告 | P1 |

### M6 集合运行器（P1）

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| RUN-01 | 运行入口 | 集合/文件夹右键 Run；运行配置对话框 | P1 |
| RUN-02 | 迭代与延迟 | 迭代次数、请求间固定延迟 | P1 |
| RUN-03 | 数据文件 | CSV / JSON 数据文件导入、字段预览、按行迭代绑定变量 | P1 |
| RUN-04 | 运行选项 | 遇错继续、保存响应、每轮重置变量、保持会话变量 | P1 |
| RUN-05 | 执行顺序 | 按集合树顺序执行，遵循 `setNextRequest` 跳转 | P1 |
| RUN-06 | 实时面板 | 当前迭代/请求、进度条、已通过/失败统计、暂停/继续/停止 | P1 |
| RUN-07 | 结果报告 | 按请求/迭代查看详情与响应、失败重跑 | P1 |
| RUN-08 | 失败重试 | Runner 级重试配置 | P2 |
| RUN-09 | 报告导出 | JSON / HTML / JUnit XML | P2 |
| RUN-10 | 定时监控 | Monitor（定时运行 + 通知） | P3 |
| RUN-11 | 并行执行 | 多迭代并发执行，并发度可配置 | P2 |
| RUN-12 | 停止条件 | 最大失败次数、最大执行时长、遇错停止等策略；请求延迟可设随机范围 | P2 |
| RUN-13 | 数据文件边界 | 编码（UTF-8 / UTF-8 BOM / GBK）、空行与引号转义、列名映射、大文件流式读取 | P1 |
| RUN-14 | Runner 配置持久化 | 保存并复用上次运行配置，最近运行记录 | P2 |
| RUN-15 | 变量隔离 | 每次运行/迭代的变量快照隔离，避免意外污染全局变量（除显式设置） | P1 |

### M7 协议支持

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| PRO-01 | HTTP/1.1 | 基础协议 | P0 |
| PRO-02 | HTTP/2 | 协商与展示 | P2 |
| PRO-03 | HTTP/3 | QUIC（可选） | P3 |
| PRO-04 | WebSocket | 建立连接、发送文本/JSON/二进制消息、消息记录、Headers、保存为请求、断开、Ping/Pong | P1 |
| PRO-05 | SSE | 流式事件接收、增量展示、断开重连 | P2 |
| PRO-06 | gRPC | proto 文件加载/服务反射、方法浏览、Metadata、消息 JSON 编辑、Unary 与三种流式 | P2 |
| PRO-07 | GraphQL | Query 编辑器、Variables、Schema introspection 与提示 | P2 |
| PRO-08 | MQTT / Socket.IO | 可选扩展 | P3 |
| PRO-09 | WebSocket 细节 | 子协议、自动重连与 Ping 间隔配置、消息搜索/过滤、wss 证书与代理、单条消息大小限制 | P1/P2 |
| PRO-10 | gRPC 细节 | TLS/mTLS 与自定义 CA、deadline、Metadata（含 `-bin`）、well-known types、proto 文件管理与导入路径、状态码与错误详情展示 | P2 |
| PRO-11 | GraphQL 细节 | Schema 拉取复用当前请求 Auth/Headers/代理；订阅（WebSocket）；查询语法校验与错误展示 | P2 |
| PRO-12 | SSE 细节 | Last-Event-ID 重连、事件类型过滤、暂停/清空、自动滚动开关 | P2 |

### M8 认证与安全

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| SEC-01 | 凭据加密存储 | Basic/Bearer/OAuth Token、API Key、代理密码、WebDAV 密码、客户端证书口令统一存入系统 keyring 或本地加密库（AES-GCM），不落明文；可选主密码保护 | P0 |
| SEC-02 | 代理设置 | 系统代理 / 自定义代理（host、port、认证）、绕过列表、全局与请求级 | P1 |
| SEC-03 | SSL 校验 | 默认校验；可按请求/全局关闭 | P1 |
| SEC-04 | 证书管理 | 自定义 CA、客户端证书（PKCS#12/PEM） | P2 |
| SEC-05 | 重定向控制 | 跟随/不跟随、最大跳数、敏感头跨域处理 | P1 |
| SEC-06 | OAuth2 Token 缓存 | Token 持久化、过期自动刷新、清除 | P1 |
| SEC-07 | 日志脱敏 | Authorization、Cookie、Secret 变量在日志与历史中脱敏 | P1 |
| SEC-08 | 历史脱敏 | 可配置不记录含敏感头的请求体 | P2 |
| SEC-09 | 协议方案安全 | 禁止/显式确认危险协议（`file://`、`data://`）；重定向到本地/内网地址时给出提示；JS 沙箱不可访问本地文件与系统命令 | P1 |
| SEC-10 | 代理自动配置 | 识别系统代理、环境变量（`HTTP_PROXY` / `HTTPS_PROXY` / `NO_PROXY`）、PAC（P2）、代理认证；WebDAV 与更新请求复用代理设置 | P1/P2 |
| SEC-11 | 敏感数据展示保护 | Secret 变量默认掩码、可临时显示；复制/导出含凭据内容时提醒；日志与历史默认脱敏 | P1 |

### M9 导入导出与互操作

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| IO-01 | Postman Collection v2.1 导入 | 集合、文件夹、请求、脚本、变量、Auth、Event 解析 | P0 |
| IO-02 | Postman Collection v2.0 导入 | 旧版本兼容 | P1 |
| IO-03 | 导出 Collection JSON | 导出为 Postman v2.1 兼容格式（便于迁移与互通） | P0 |
| IO-04 | Postman Environment 导入/导出 | 环境变量文件互操作 | P0 |
| IO-05 | Postman 数据目录/全量备份导入 | 可选择 Postman 备份或数据目录导入 | P2 |
| IO-06 | cURL 导入 | 粘贴识别 | P0 |
| IO-07 | OpenAPI / Swagger 导入 | 2.0 / 3.0 生成集合 | P2 |
| IO-08 | HAR 导入 | 浏览器网络记录转请求 | P2 |
| IO-09 | 批量导出 / 导入报告 | 冲突处理与结果汇总 | P2 |
| IO-10 | 配置数据导出 | 导出完整配置数据包：工作区、集合、环境、全局变量、应用设置；可选是否包含历史记录；凭据（密码/Token/WebDAV 密码）默认剔除，可选加密包含；格式 JSON / ZIP；用于备份与跨设备迁移 | P1 |
| IO-11 | 配置数据导入 | 从配置数据包导入；导入前预览（集合 / 环境 / 请求数量、冲突项）；导入模式：合并（跳过重复）/ 覆盖 / 另存为副本；导入失败回滚 | P1 |
| IO-12 | 数据包版本与校验 | manifest 版本号、schema 与校验和（hash）校验、高版本提示、向后兼容迁移 | P2 |
| IO-13 | 增量配置导入 | 仅导入数据包中的选定集合 / 环境（按项勾选） | P2 |
| IO-14 | 导入兼容性报告 | 导入 Postman 时列出无法映射的字段/能力（未兼容的沙箱 API/内置库、云端 Mock、证书设置等）并给出降级说明；脚本不可运行的项明确标出 | P1 |
| IO-15 | 导出脱敏选项 | 导出集合/环境时提供「包含敏感值」开关，默认排除或掩码 secret / token / 密码 | P1 |
| IO-16 | 大集合导入体验 | 导入进度显示、可取消、后台解析，失败不破坏现有数据 | P1 |
| IO-17 | 智能粘贴识别 | 粘贴到地址栏/新建入口自动识别 cURL、完整 URL、HTTP 报文并转为请求 | P1 |
| IO-18 | 自有格式与往返一致 | 定义 `.apilogue` 集合/环境文件格式；导入导出往返一致性测试 | P1 |

### M10 Mock 与文档

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| MOCK-01 | 保存响应示例 | 保存一次响应为 Example | P2 |
| MOCK-02 | 本地 Mock Server | 内嵌 HTTP 服务，按路径/方法/示例返回 | P2 |
| MOCK-03 | Mock 匹配规则 | 环境、示例名、延迟、状态码 | P2 |
| MOCK-04 | 集合文档预览 | 集合/文件夹/请求描述汇总为可读文档 | P2 |
| MOCK-05 | 文档导出 | Markdown / HTML 导出 | P2 |
| MOCK-06 | 文档发布与评论 | 在线文档站 | P3 |
| MOCK-07 | Mock 服务安全与运维 | 默认仅监听 127.0.0.1；端口占用检测/自动换端口；启停与请求日志；CORS；可选 HTTPS | P2 |
| MOCK-08 | 动态响应模板 | 状态码、Header、延迟、变量/动态变量替换响应模板 | P2 |
| MOCK-09 | 多示例管理 | 一个请求可保存多个 Example（按状态码/名称区分），示例切换与编辑 | P2 |

### M11 自动化与集成

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| AUTO-01 | CLI Runner | 独立命令行运行集合 + 环境 + 数据文件，输出结果 | P2 |
| AUTO-02 | 退出码与报告 | 失败返回非零退出码；JUnit/JSON 报告 | P2 |
| AUTO-03 | CI 集成示例 | GitHub Actions / GitLab CI 模板 | P2 |
| AUTO-04 | Git 友好存储 | 集合/环境以目录+JSON 存储，支持版本管理与 diff | P1 |
| AUTO-05 | Webhook / 通知 | 运行完成通知 | P3 |
| AUTO-06 | 稳定序列化 | 导出 JSON 键顺序、缩进稳定，避免无意义 diff，便于 Git 管理 | P1 |

### M12 云端账号与团队协作（明确不做）

- 不提供云端账号注册 / 登录、自有云同步服务、团队工作区、成员权限、共享与评论、实时协作。
- 跨设备的数据迁移与同步仅通过两条路径实现：**M9 配置数据导出 / 导入**（手动、一次性）与 **M15 WebDAV 远程同步**（可重复、可自动）。
- 原 `TEAM-01 ~ TEAM-04` 相关条目已废弃，不再排期。

### M13 桌面应用体验

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| UX-01 | 启动/欢迎页 | 最近打开、新建集合、导入入口 | P1 |
| UX-02 | 主界面布局 | 左侧栏（Collections / Environments / History）+ 请求区 + 响应区；分隔条可拖拽；响应区上下/左右切换 | P0 |
| UX-03 | 多标签页 | 见 COL-07 | P0 |
| UX-04 | 主题 | 亮色 / 暗色 / 跟随系统 | P0 |
| UX-05 | 快捷键 | Ctrl+Enter 发送、Ctrl+S 保存、Ctrl+N 新建请求、Ctrl+K 命令面板等 | P0 |
| UX-06 | 快捷键自定义 | 查看与修改绑定 | P2 |
| UX-07 | 命令面板 | 全局搜索与动作执行 | P1 |
| UX-08 | 设置页 | 通用、外观、代理、网络、编辑器、数据、关于 | P0 |
| UX-09 | 窗口状态持久化 | 大小、位置、布局、最后打开的 Tab | P1 |
| UX-10 | 字体与缩放 | 代码字号、界面缩放 | P1 |
| UX-11 | 通知/Toast/对话框 | 统一反馈与确认 | P0 |
| UX-12 | 文件对话框 | 打开/保存/选择目录（原生对话框） | P0 |
| UX-13 | 国际化入口 | 已升级为独立模块，详见 M17 多语言 | P1 |
| UX-14 | 无障碍 | AccessKit 语义、键盘可达 | P2 |
| UX-15 | 系统托盘 | 桌面集成（最小化到托盘） | P3 |
| UX-16 | 关于页 | 版本号、构建号、commit、更新通道、检查更新入口、开源许可 | P1 |
| UX-17 | 中文输入法与字体 | IME 组合输入/候选词兼容（Windows 微软拼音等）；CJK 字体回退与等宽字体渲染、代码区中文对齐 | P0/P1 |
| UX-18 | 高 DPI 与多显示器 | 150%/200% 缩放、跨显示器移动、窗口最小尺寸、缩放变化重绘正确 | P1 |
| UX-19 | 单实例与文件关联 | 单实例约束；关联 `.apilogue`/JSON 集合文件；命令行参数打开集合或导入 cURL；第二实例唤起已有窗口 | P2 |
| UX-20 | 拖拽体验 | 文件拖入导入区或 form-data 字段、集合拖拽、拖出文本 | P1 |
| UX-21 | 平台快捷键差异 | Windows/Linux 用 Ctrl、macOS 用 Cmd；系统菜单栏与右键菜单完整可用 | P1 |
| UX-22 | 首次启动引导 | 欢迎页、示例集合、导入入口、基础快捷键提示 | P2 |

### M14 数据存储与可靠性

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| DATA-01 | 本地持久化 | 集合/环境/历史/设置落盘 | P0 |
| DATA-02 | 数据版本与迁移 | schema 版本号与升级 | P1 |
| DATA-03 | 草稿自动恢复 | 崩溃/意外关闭后恢复未保存请求 | P1 |
| DATA-04 | 备份与恢复 | 与 IO-10 / IO-11 复用同一「配置数据包」格式：导出全部数据、从数据包恢复 | P1 |
| DATA-05 | 自动备份 | 定时生成配置数据包快照（本地目录） | P2 |
| DATA-06 | 后台任务模型 | 请求在后台执行，不阻塞 UI；取消、超时、并发上限 | P0 |
| DATA-07 | 诊断日志 | tracing 日志分级、脱敏、导出诊断包 | P2 |
| DATA-08 | 崩溃捕获与诊断 | 全局 panic hook、崩溃日志落盘、下次启动提示恢复草稿/导出诊断包 | P1 |
| DATA-09 | 原子写入与损坏恢复 | 临时文件 + 原子 rename、写队列、索引/校验和检测损坏、从备份恢复 | P0 |
| DATA-10 | 数据目录与便携模式 | 自定义数据目录、便携模式（数据随安装目录）、支持含空格/中文路径 | P1 |
| DATA-11 | 单实例与写锁 | 文件锁防止多进程同时写；同步写入与本地编辑互斥，冲突前先落盘 | P1 |
| DATA-12 | 容量上限与清理 | 历史记录/响应快照/日志的最大条数/天数与清理策略，可手动清空 | P1 |
| DATA-13 | 数据目录结构文档化 | 本地数据目录结构、文件命名与备份方式写入文档，可直接复制目录完成迁移 | P2 |

### M15 WebDAV 远程同步

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| DAV-01 | 服务器配置 | WebDAV 服务器 URL、远程根目录、用户名 / 密码（或应用专用密码）、认证方式（Basic/Digest）；自定义端口；配置多套服务器并可切换 | P0 |
| DAV-02 | 连接测试 | 保存前测试连通性与认证；展示服务器类型、WebDAV 能力（PROPFIND/MKCOL/ETag/锁）与可读错误信息 | P0 |
| DAV-03 | 凭据安全存储 | 密码 / Token 存入系统 keyring 或本地加密库，不落明文；配置导出时自动剔除凭据 | P0 |
| DAV-04 | 同步范围选择 | 勾选同步内容：集合、环境、全局变量；历史记录 / 设置 / 缓存默认不同步，可选 | P0 |
| DAV-05 | 手动同步 | 一键「上传到远端」「从远端下载」「双向同步」；显示进度与结果摘要（新增/更新/冲突/删除数量） | P0 |
| DAV-06 | 首次同步与向导 | 空远端初始化目录结构（MKCOL）；本地/远端均有数据时引导选择合并策略 | P0 |
| DAV-07 | 远端目录布局 | 约定清晰的远端结构（如 `Apilogue/manifest.json`、`collections/`、`environments/`），集合按文件拆分，便于查看与备份 | P0 |
| DAV-08 | 同步状态展示 | 状态栏 / 图标展示 已同步 / 同步中 / 有冲突 / 离线 / 失败；显示最后同步时间；同步日志可查看 | P0 |
| DAV-09 | 基础冲突处理 | 基于 ETag / Last-Modified / 内容哈希判断变更；冲突策略：保留最新、本地优先、远端优先、保留双方副本 | P0 |
| DAV-10 | 自动同步 | 启动时同步、本地变更后防抖自动同步、定时同步（间隔可配）、手动暂停自动同步 | P2 |
| DAV-11 | 删除同步 | 本地删除 / 远端删除的传播（墓碑机制或软删除），支持恢复 | P2 |
| DAV-12 | 离线与重试 | 断网或服务器不可用时本地照常使用，变更入队；恢复后按指数退避重试；失败可手动重试 | P2 |
| DAV-13 | 增量同步 | 仅传输变更的文件（按 ETag / 哈希 / 修改时间），避免全量上传；大集合分文件存储 | P2 |
| DAV-14 | 多设备同步 | 同一 WebDAV 服务器下多设备间同步，设备标识与同步状态记录；条件请求（If-Match）防止覆盖他人更新 | P2 |
| DAV-15 | 锁与并发保护 | 处理 WebDAV 锁定 / 412 冲突；不支持锁的服务器降级为 ETag 校验 | P2 |
| DAV-16 | 安全传输 | 默认要求 HTTPS（允许用户显式例外）；证书校验；自签 CA 导入；路径规范化防目录穿越 | P0 |
| DAV-17 | 端到端加密（可选） | 同步前本地加密（口令派生密钥），远端仅存密文，多设备输入同一口令解密 | P3 |
| DAV-18 | 远端版本快照与回滚 | 同步前/定时在远端生成快照目录，支持回滚到指定版本 | P3 |
| DAV-19 | 服务器兼容清单 | 适配并测试坚果云、Nextcloud / ownCloud、Alist、Apache mod_dav、通用 WebDAV 服务；文档列出已验证服务器 | P0 |
| DAV-20 | 同步审计与诊断 | 每次同步记录时间、设备、文件级操作明细；可导出脱敏同步日志用于排障 | P2 |
| DAV-21 | 同步与本地编辑并发安全 | 同步时正在编辑的请求保护：未保存草稿不被覆盖；同步更新已打开 Tab 时提示刷新；与本地写锁配合 | P0 |
| DAV-22 | 限流与中文路径 | 处理 429/503 限流（按 Retry-After 退避）；远端中文/特殊字符文件名编码；大小写敏感服务器适配；坚果云目录/频率限制说明 | P0 |
| DAV-23 | 数据完整性保护 | 下载后校验哈希；远端单文件损坏时跳过并尝试恢复，不破坏本地数据 | P2 |
| DAV-24 | 冲突差异预览 | 冲突界面展示本地/远端字段级差异，辅助手动选择合并 | P2 |

### M16 在线更新

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| UPD-01 | 更新源配置 | 默认使用 GitHub Releases（`await-ll/Apilogue`）或自定义更新清单 URL（`latest.json` manifest：版本号、下载地址、SHA-256、签名、更新说明）；支持镜像源；更新请求遵循全局代理与证书设置 | P1 |
| UPD-02 | 版本检查 | 手动检查（关于页 / 菜单 / 命令面板）；**启动时自动检查默认开启**（首次联网前告知，可在设置关闭）；定时检查（间隔可配）；展示当前版本、最新版本、发布日期 | P1 |
| UPD-03 | 版本比较与跳过 | SemVer 版本比较；支持「跳过此版本」（不再提醒该版本，后续版本仍提醒） | P1 |
| UPD-04 | 更新说明展示 | 弹窗展示新版本 Changelog / 发布说明（Markdown 渲染）、安装包大小、发布日期；安全更新特别标识 | P1 |
| UPD-05 | 下载管理 | 后台异步下载，显示进度 / 速度 / 剩余时间；支持取消、失败重试 | P1 |
| UPD-06 | 完整性校验 | 下载完成后校验 SHA-256，校验失败自动删除并提示重试 | P1 |
| UPD-07 | 签名验证与防降级 | 更新包 Ed25519 / minisign 签名校验，公钥内置于应用；仅允许 HTTPS；拒绝低于当前版本的安装包（防降级攻击） | P1 |
| UPD-08 | 安装与重启 | Windows：MSI/EXE 静默安装或自替换可执行文件；macOS：当前无 Apple Developer 账号，提供未签名 ZIP（不做代码签名/公证，界面与文档说明 Gatekeeper 风险及手动放行方式，更新以提示下载安装包为主）；Linux：AppImage 自替换、deb/rpm 提示手动安装；安装后提示重启并恢复会话（Tab、未保存草稿） | P1 |
| UPD-09 | 更新提示 UI | 更新对话框 / 通知条：发现新版本 → 立即更新 / 稍后 / 跳过此版本；下载进度与安装状态展示；状态栏更新标识 | P1 |
| UPD-10 | 失败处理 | 网络失败、校验失败、签名不匹配、权限不足、磁盘空间不足给出可读提示；任何失败不影响当前安装与本地数据 | P1 |
| UPD-11 | 自动更新策略 | 设置项：仅提示 / 自动下载并询问安装 / 自动下载并在下次退出时安装；支持暂停自动检查 | P2 |
| UPD-12 | 更新通道 | stable / beta 通道切换（默认 stable）；不同通道可指向不同 manifest | P2 |
| UPD-13 | 回滚 | 安装前保留上一版本备份；更新失败或新版本无法启动时回滚到上一版本 | P2 |
| UPD-14 | 离线更新包 | 手动下载更新包后在应用内导入安装；包格式与在线更新一致（同样强制签名校验） | P2 |
| UPD-15 | 更新日志与诊断 | 记录检查 / 下载 / 安装 / 回滚日志；关于页展示版本、构建号、commit、通道；可导出诊断信息 | P2 |
| UPD-16 | 差分更新 | 仅下载版本间差异（delta 包）以减小流量 | P3 |
| UPD-17 | 灰度发布 | 按通道 / 比例分阶段推送更新 | P3 |
| UPD-18 | 发布与密钥管理 | CI 自动生成 manifest/校验和/minisign 签名；签名私钥离线保管、轮换与吊销流程；Windows 代码签名（如有证书）；macOS 暂无 Apple Developer 账号，发布未签名 ZIP 并在下载页/文档明示风险，预留后续签名+公证流程；发布前自动冒烟测试 | P1 |
| UPD-19 | 跨版本数据迁移保护 | 新版本首次启动自动备份数据并执行 schema 迁移；迁移失败自动回退旧版本并提示 | P1 |

### M17 多语言（i18n）

| ID | 功能 | 说明 | 优先级 |
|---|---|---|---|
| I18N-01 | 多语言框架与文案外置 | 全部界面文案、菜单、提示、错误信息、对话框抽离为 key-based 语言资源，不硬编码；缺失 key 时回退到简体中文并记录警告 | P1 |
| I18N-02 | 内置语言 | 首期提供 简体中文（zh-CN）与 English（en-US）；语言资源随安装包内置，无需联网下载 | P1 |
| I18N-03 | 默认语言 | 首次启动默认简体中文（zh-CN），不受系统区域设置影响；之后记住用户上次选择 | P1 |
| I18N-04 | 即时语言切换 | 设置页切换语言后立即生效（无需重启）；已打开页面、侧栏、对话框、状态栏、Toast 文案同步刷新；选择持久化 | P1 |
| I18N-05 | 文案覆盖范围 | 主界面、设置、关于页、导入导出、WebDAV、在线更新、错误与 Toast、空状态、右键菜单、快捷键说明、欢迎页、内置示例集合与默认请求名 | P1 |
| I18N-06 | 插值与复数 | 支持 `{count}`、`{name}` 等占位符、复数形式（1 request / 2 requests）、转义；禁止通过拼接字符串组句 | P1 |
| I18N-07 | 布局兼容 | 英文等较长文案不截断、不溢出，可换行或省略并保留 tooltip；按钮、标签、表格列宽自适应 | P1 |
| I18N-08 | 用户内容不翻译 | 用户创建的集合、请求、环境、脚本内容保持原样；仅内置模板、默认名称、示例与界面提示本地化 | P1 |
| I18N-09 | 资源组织与校验 | 按模块拆分语言资源（如 `locales/zh-CN/*.ftl` 或 `*.json`）；构建时嵌入；开发/CI 模式校验缺失与多余 key | P1 |
| I18N-10 | 跟随系统语言（可选） | 设置项提供「跟随系统语言」开关（默认关闭，默认仍为简体中文）；系统语言不在支持列表时回退 zh-CN | P2 |
| I18N-11 | 本地化格式 | 日期时间、数字与千分位、文件大小、耗时（ms/s）、相对时间（「3 分钟前」）按当前语言区域格式化 | P2 |
| I18N-12 | 错误与日志语言 | 面向用户的错误信息走 i18n（错误码与文案分离）；诊断日志可保持英文或当前语言 | P2 |
| I18N-13 | 翻译质量保障 | 伪本地化（pseudo-localization）测试、缺失 key 的 CI 门禁、中英文切换截图回归；维护统一术语表（Request / Collection / Environment 等） | P2 |
| I18N-14 | 双语文档与发布说明 | README、CHANGELOG、更新弹窗中的发布说明提供中英双语；安装包描述等元数据双语 | P2 |
| I18N-15 | 外部语言包 | 支持从外部文件加载 / 覆盖语言包，便于社区扩展新语言（带格式与版本校验） | P3 |
| I18N-16 | 更多语言 | 繁體中文、日本語等按需扩展；架构不绑定中英两种语言 | P3 |
| I18N-17 | CLI 多语言 | CLI Runner 的帮助与输出支持 `--lang zh-CN|en-US`，默认跟随应用语言设置 | P3 |

---

## 4. 里程碑建议

### MVP（P0）
- 集合树与 CRUD、拖拽排序、多标签页、未保存保护
- HTTP 请求构建：方法、URL、Query Params、Headers、Body（none/raw/json/form-data/urlencoded）、基础 Auth（Bearer/Basic/API Key）
- 发送 / 取消请求；响应查看：状态、耗时、大小、Pretty/Raw、Headers、错误展示；大响应虚拟化
- 环境管理、变量表格、`{{var}}` 替换、环境快速切换
- 历史记录
- 导入/导出 Postman Collection v2.1、Environment 导入导出、cURL 导入、复制 cURL
- 本地持久化、主题、快捷键、设置页、主界面布局
- 关键正确性基线：URL 编码边界（REQ-24）、响应字符集解码与内容解压（RES-18）、原子写入与损坏恢复（DATA-09）、凭据加密存储（SEC-01）
- 关键平台风险验证：中文输入法与字体（UX-17）需在 MVP 阶段完成验证
- **WebDAV 同步核心（已确认放入 MVP）**：服务器配置 + 连接测试、凭据加密、同步范围选择、手动上传/下载/双向同步、首次同步向导、远端目录布局、同步状态与日志、基础冲突处理、HTTPS/证书校验、常见服务器兼容（DAV-01~09、DAV-16、DAV-19、DAV-21、DAV-22）

### M2（P1）
- 脚本与测试（JS 运行时、pm.* 核心 API、Test Results、Console）
- 集合 Runner（迭代、数据文件、实时面板、报告）
- 完整 Auth（OAuth2、Digest、JWT、AWS SigV4 等）、Cookies、请求设置（重定向/SSL/超时/代理）
- 集合级变量/Auth/脚本继承、代码片段生成
- GraphQL、WebSocket
- 全局搜索、命令面板、Keyring 加密、草稿恢复、备份
- 配置数据导出 / 导入：完整数据包导出、导入预览与合并/覆盖/副本模式、失败回滚（IO-10 / IO-11）
- **Postman 脚本兼容（已确认）**：沙箱内置库兼容、旧语法兼容、导入脚本不改即可运行与兼容性回归（SCR-13、SCR-18、SCR-21、IO-14）
- 在线更新核心：更新源（GitHub Releases / 自定义 manifest）、手动/启动检查、更新说明展示、下载进度、SHA-256 与签名校验、防降级、三平台安装与重启恢复、失败处理、关于页版本信息
- 关键质量项：导入兼容性报告与导出脱敏（IO-14/IO-15）、实时更新与编辑并发保护（ENV-16/DAV-21）、发布与密钥管理（UPD-18）、跨版本迁移保护（UPD-19）
- 多语言基础：i18n 框架与全量文案外置、内置简体中文（默认）+ English、设置内即时切换、插值与复数、布局兼容（I18N-01~I18N-09）

### M3（P2）
- gRPC、SSE、HTTP/2
- Mock Server、Examples、集合文档
- CLI Runner、CI 集成、OpenAPI/HAR 导入
- 响应时间线、重定向历史、Hex 视图、响应大小分解
- 国际化、无障碍、证书管理、自动化备份
- 配置数据包进阶：版本校验、增量导入（IO-12 / IO-13）
- WebDAV 进阶：自动同步（启动/变更/定时）、冲突差异预览、删除传播、离线队列与重试、增量同步、多设备同步、锁与并发保护、同步审计日志（DAV-10~15、DAV-20、DAV-23、DAV-24）
- 在线更新进阶：自动更新策略（退出时安装 / 静默安装）、stable/beta 通道、版本回滚、离线更新包导入、更新日志与诊断
- 多语言进阶：跟随系统语言开关、本地化日期/数字/大小格式、翻译质量保障（伪本地化/CI key 检查）、双语文档与发布说明（I18N-10~I18N-14）

### M4（P3）
- 在线文档、Monitor、插件体系、系统托盘、MQTT/Socket.IO
- WebDAV 远期：端到端加密、远端版本快照与回滚
- 在线更新远期：差分更新、灰度发布
- 多语言远期：外部语言包、更多语言、CLI 多语言（I18N-15~I18N-17）

---

## 5. Rust + GPUI 技术映射（参考）

| 领域 | 选型建议 | 备注 |
|---|---|---|
| UI 框架 | `gpui`（0.3.x）+ `gpui-component` / `gpui-kit`（1.1.x） | 组件库提供 Dock/Tabs、Tree、DataTable、VirtualList、Editor（tree-sitter/syntect 高亮）、Input、Modal、Notification、主题；gpui 仍为 pre-1.0，需锁定版本 |
| 平台 | Windows / macOS / Linux 原生；WebAssembly 可选 | gpui 官方支持三端，iOS 实验性 |
| 异步运行时 | `tokio` | UI 主线程与网络任务解耦 |
| HTTP 客户端 | `reqwest`（rustls）+ `hyper` | 流式读取、取消、超时、重定向控制、代理 |
| WebSocket | `tokio-tungstenite` | |
| SSE | `eventsource-stream` 或基于 reqwest 字节流自解析 | |
| gRPC | `tonic` + `prost` + `tonic-reflection` | 流式 RPC 支持 |
| GraphQL | `graphql-parser` + reqwest | introspection schema 解析 |
| 脚本运行时 | `rquickjs`（QuickJS 绑定，推荐）或 `boa_engine`（纯 Rust） | 宿主函数注入实现 `pm.*`；超时/内存限制 |
| 断言库 | 自研 `pm.expect` 链式断言（JS side helper） | 覆盖 Chai 常用子集 |
| 存储 | 集合/环境：磁盘 JSON 文件（Git 友好）；历史/设置：SQLite（`rusqlite` / `sqlx`） | |
| 序列化 | `serde` / `serde_json` / `toml` | |
| 加密 | `keyring`（系统凭据）+ `aes-gcm` | |
| OAuth2 | `oauth2` crate + 本地回环回调（`axum`/`tiny_http`）+ `open` 打开系统浏览器 | PKCE 需支持 |
| TLS / 证书 / 代理 | `rustls`、`rustls-native-certs`、reqwest proxy | |
| 文件对话框 | `rfd` 或 gpui 平台能力 | |
| 剪贴板 | gpui 内置（`cx.write_to_clipboard` / `read_from_clipboard`） | |
| cURL 解析/生成 | 自研解析器（shell 词法 + 参数表） | 或选用成熟 crate |
| OpenAPI | `openapiv3` / `oas3` | |
| Markdown / HTML 预览 | gpui-component 的 Markdown / HTML 组件 | |
| 日志 | `tracing` + `tracing-subscriber` | |
| WebDAV 客户端 | `reqwest_dav` 或基于 `reqwest` 自实现（PROPFIND / MKCOL / PUT / GET / DELETE / MOVE + `quick-xml` 解析 multistatus） | 条件请求 ETag/If-Match；Basic/Digest 认证；自签 CA 走 rustls；远端变更检测可用轮询 manifest |
| 同步冲突比对 | 内容哈希（`blake3`）+ 文件 mtime + ETag；差异预览用 `similar` | |
| 配置数据包 | `serde_json` + `zip`（ZIP 打包/manifest.json/校验和）；同构于 WebDAV 远端目录结构 | 与 WebDAV 共用序列化模型，导入导出即打包/解包 |
| 在线更新 | `self_update` 或基于 `reqwest` + `semver` 自实现检查/下载；`sha2` 校验、`minisign-verify`（Ed25519）验签；`self-replace` 自替换可执行文件；安装包与 `latest.json` manifest 由 CI（GitHub Actions）发布到 Releases | Windows 优先 MSI 静默安装，macOS 需代码签名/公证，Linux AppImage 自替换 |
| 多语言（i18n） | `fluent-bundle` + `unic-langid`（Fluent，支持复数/插值，推荐）或 `rust-i18n`；语言资源按模块拆分 `locales/zh-CN/*.ftl`、`locales/en-US/*.ftl`，构建时 `include_str!` 嵌入；`sys-locale` 仅用于「跟随系统」选项 | 默认 `zh-CN`；缺 key 回退 zh-CN；切换语言更新全局语言状态并 `cx.notify` 刷新界面；错误码与文案分离 |
| 端到端加密（P3，可选） | `argon2`（口令派生）+ `chacha20poly1305` / `aes-gcm` | |
| 打包分发 | `cargo-packager` / `cargo-wix`（MSI）/ `cargo-bundle`（macOS） | |

### 建议的工程结构

```
apilogue/
├─ crates/
│  ├─ apilogue-core/       # 领域模型（集合、请求、响应、环境、变量）+ 执行引擎（无 UI 依赖）
│  ├─ apilogue-http/       # HTTP 客户端、协议适配（WS/SSE/gRPC）
│  ├─ apilogue-script/     # JS 运行时与 pm.* API
│  ├─ apilogue-storage/    # 本地持久化、导入导出（Postman/cURL/OpenAPI）
│  ├─ apilogue-sync/       # WebDAV 同步引擎（差异计算、冲突处理、队列与重试）
│  ├─ apilogue-updater/    # 在线更新（版本检查、下载、签名校验、安装与回滚）
│  ├─ apilogue-cli/        # 命令行 Runner
│  └─ apilogue-app/        # GPUI 桌面应用（视图、状态、主题、快捷键；locales/ 语言资源，zh-CN 默认、en-US）
└─ docs/
```

---

## 6. 非目标（初期明确不做）

- 云端账号体系、自有云同步服务、团队协作与共享：**长期不做**
- 在线 Mock 托管（归入 P3）
- 数据迁移与同步只走两条路径：配置数据导出/导入（M9，IO-10~IO-13）或 WebDAV 同步（M15）；WebDAV 仅做文件级同步，不提供云存储服务，不绑定具体网盘厂商
- 移动端
- 插件市场 / 第三方扩展商店
- 浏览器插件抓取请求（可通过 HAR 导入替代，P2）

---

## 7. 待确认问题与已确认决策

### 待确认问题

1. **协议优先级**：WebSocket / GraphQL / gRPC 中哪些必须尽早支持？
2. **Postman 兼容范围**：除 Collection v2.1 / Environment / 脚本外，是否还需要导入 Postman 全量备份或数据目录（IO-05）？
3. **配置数据包内容**：导出配置数据时是否包含历史记录、应用设置与凭据？建议：设置可选、历史记录默认不含、凭据默认剔除（可显式加密包含）。
4. **WebDAV 进阶策略**：自动同步采用「启动时 / 变更后防抖 / 定时」哪些？优先适配哪些服务器（坚果云 / Nextcloud / Alist / 通用 WebDAV）？是否需要端到端加密（DAV-17）和远端版本快照（DAV-18）？
5. **同步数据范围**：除集合、环境、全局变量外，是否需要同步历史记录、应用设置？历史记录涉及体积与隐私，建议默认不同步。
6. **多语言范围**：首期是否只做 简体中文（默认）+ English？是否需要「跟随系统语言」选项（建议 P2 提供，且默认仍为简体中文）？

### 已确认决策（v0.6）

| 议题 | 决策 |
|---|---|
| 产品定位 | 本地优先、**无云端账号**；跨设备迁移与同步仅通过「配置数据导出/导入」或「WebDAV 同步」 |
| 数据同步 | WebDAV 同步，不绑定网盘厂商 |
| 在线更新 | 提供在线更新；**更新检查默认开启**；**遥测/崩溃上报默认完全关闭** |
| 多语言 | 提供多语言，**默认简体中文** |
| Postman 脚本 | **支持导入的 Postman 脚本不改即可运行** → SCR-13、SCR-18、SCR-21 提升为 P1 |
| 发布签名 | **无 Apple Developer 账号** → macOS 提供未签名 ZIP，文档说明 Gatekeeper 风险，不做签名与公证 |
| 性能与系统下限 | 接受 NFR-01 / NFR-02 的目标值（启动 ≤ 2s、空闲内存 ≤ 250MB、Windows 10 1903+ 等） |
| MVP 边界 | **WebDAV 同步核心放入 MVP（P0）**；脚本与测试、在线更新仍在 P1 |

---

## 8. 非功能需求（NFR）

| ID | 需求 | 说明 / 目标值（NFR-01、NFR-02 目标值已确认） | 优先级 |
|---|---|---|---|
| NFR-01 | 性能指标 | 冷启动 ≤ 2s（主流配置）；空闲内存 ≤ 250MB；10,000 请求的集合树展开/滚动流畅（≥ 60fps）；1MB JSON 格式化 ≤ 200ms；100MB 响应不 OOM 且可流式/截断查看；输入响应 < 50ms | P1（需基线测试） |
| NFR-02 | 系统兼容 | Windows 10 1903+ / Windows 11（x64，可选 arm64）；macOS 12+（Apple Silicon + Intel）；Linux（glibc 2.31+，X11 与 Wayland）；显卡需支持 DirectX 11 / Metal / Vulkan 或 wgpu 回退 | P1 |
| NFR-03 | 包体与资源 | 安装包目标 ≤ 60MB；空闲时不做高 CPU 轮询（仅定时同步/更新检查等用户可配置的周期任务） | P2 |
| NFR-04 | 离线可用 | 除用户主动发送的请求、更新检查（默认开启，可关闭）、WebDAV 同步外不发起网络连接；无账号、无强制登录、无云端依赖；离线/内网环境可彻底关闭更新检查 | P0 |
| NFR-05 | 隐私 | **更新检查默认开启**（首次联网前告知，可在设置关闭）；**遥测与崩溃上报默认完全关闭**（仅本地日志，用户主动导出）；敏感信息脱敏；数据目录仅当前用户可读写 | P0 |
| NFR-06 | 安全 | 凭据加密存储；更新包强制验签；WebDAV 默认 HTTPS；依赖漏洞扫描纳入 CI；导入内容视作不可信输入 | P0/P1 |
| NFR-07 | 可靠性 | 原子写与损坏检测；崩溃后可恢复草稿；长时间运行无持续内存增长；导入/同步失败可回滚 | P1 |
| NFR-08 | 可维护性 | workspace 分层，core 不依赖 UI；统一错误类型与结构化日志；clippy/fmt 零警告；跟随 stable 工具链 | P1 |
| NFR-09 | 可测试性 | 核心纯逻辑（变量替换、URL 编码、导入导出、模型）单测覆盖；协议层用本地 Mock Server 集成测试；UI 关键流程集成测试；性能基准可回归 | P1 |
| NFR-10 | 国际化与无障碍 | 见 M17 多语言：文案外置、默认简体中文、支持 English；AccessKit 语义、主要流程可纯键盘完成 | P1/P2 |
| NFR-11 | 可观测性 | tracing 结构化日志分级；诊断包包含版本、OS、脱敏日志、配置摘要 | P2 |
| NFR-12 | 许可证合规 | 依赖许可证审查（以 MIT/Apache-2.0/BSD 为主，避免强传染性许可证）；明确本项目 License（README 当前未声明） | P1 |

---

## 9. 数据模型与文件格式约定（待设计文档细化）

| 主题 | 约定建议 |
|---|---|
| 稳定标识 | 集合、文件夹、请求、环境、示例均持久化稳定 UUID 与排序键；重命名/移动不改变 ID，保证 diff、同步、引用稳定 |
| 自有格式 | 定义 `.apilogue` 集合/环境文件（JSON Schema 文档化）；本地存储、导出、WebDAV 同步复用同一序列化模型 |
| 与 Postman v2.1 映射 | 明确「支持字段 / 忽略字段 / 降级字段」矩阵；导入时生成兼容性报告（IO-14），导出时保持 Postman 可导入 |
| 配置数据包 | ZIP：`manifest.json`（schema_version、app_version、exported_at、includes、checksums）+ `collections/` + `environments/` + `globals.json` + `settings.json` + 可选 `history/`；与 WebDAV 远端目录结构同构 |
| Schema 版本 | 所有持久化文件带 `schema_version`，迁移函数链式升级，迁移前自动备份（DATA-02 / UPD-19） |
| 敏感字段 | 凭据不写入明文 JSON：本地 keyring/加密库单独存储，数据包/导出中默认剔除，只有显式选择并加密时才包含 |
| 更新清单 | `latest.json`：version、channel、notes、pub_date、assets[{target, url, size, sha256, signature}]；由 CI 生成并签名 |

---

## 10. 质量保证与测试策略

- **单元测试**：领域模型、变量替换与作用域解析、URL 编解码边界、cURL 解析/生成、导入导出往返、拒绝大响应/解压上限等。
- **协议集成测试**：本地 Mock Server（如 `wiremock` / `httpmock`）覆盖重定向、gzip/br/deflate、分块传输、慢响应、超时、TLS 证书错误、大响应、重复 Header；WebSocket / SSE / gRPC 用本地测试服务。
- **黄金用例**：Postman 官方示例集合导入 → 导出 → 再导入往返一致；cURL 兼容矩阵（bash/zsh/cmd/PowerShell 引号与续行）；字符集样本（UTF-8 / GBK / 乱码回退）。
- **UI 测试**：GPUI 集成测试能力覆盖关键流程（新建请求→发送→查看响应、环境切换、导入）；三平台手工冒烟清单（IME 中文输入、高 DPI、拖拽、快捷键）。
- **性能基准**：`criterion` 基准覆盖 JSON 格式化、变量替换、大集合树渲染数据准备、导入大文件；CI 定期运行并留存基线。
- **CI 门禁**：`cargo fmt --check`、`cargo clippy -D warnings`、`cargo test`、`cargo audit`、`cargo deny`（许可证/依赖）、三平台构建；发布前冒烟测试与签名校验。

---

## 11. 发布与分发

- **版本号**：SemVer（`MAJOR.MINOR.PATCH`），预发布走 `-beta.N`；维护 `CHANGELOG.md`；tag 触发 GitHub Actions 构建与发布。
- **平台产物**：
  - Windows：MSI 安装包 + 便携 ZIP；代码签名（需证书；若无证书需在下载页说明 SmartScreen 提示）。
  - macOS：未签名 ZIP（`.app`）。**当前无 Apple Developer 账号**，暂不做代码签名与公证；下载页与文档需明确说明 Gatekeeper 风险及手动放行方式（如右键「打开」或系统设置中允许）；后续获得账号再补齐签名 + 公证流程。
  - Linux：AppImage（自替换更新）+ tar.gz；可选 deb/rpm。
- **更新清单**：`latest.json` + minisign 签名与 SHA-256，随 GitHub Release 发布；公钥内置应用；签名私钥离线保管或 CI Secret + 轮换/吊销预案（UPD-18）。
- **发布通道**：stable（正式 Release）/ beta（prerelease tag），对应 UPD-12。
- **回滚与撤回**：发现严重问题时下架 Release、发布修订版本；应用端支持回滚上一版本（UPD-13）。
- **发布检查清单**：版本号与 CHANGELOG → 全量测试 → 三平台构建签名 → 生成 manifest 与签名 → 冒烟安装/升级测试（含跨版本迁移 UPD-19）→ 发布 → 监控反馈。

---

## 12. 风险与前置验证（Spike）

| 风险 | 说明 | 应对 |
|---|---|---|
| GPUI pre-1.0 API 变动 | 破坏性变更频繁，升级成本不可控 | 锁定版本；UI 层做薄封装；升级集中评估 |
| IME / CJK / 字体渲染 | 中文输入法组合输入与字体回退在 GPUI 上的表现未经本项目验证 | MVP 前做 Windows 中文输入 Spike（UX-17） |
| 组件库能力与许可证 | 编辑器大文件、DataTable 虚拟滚动是否满足需求；许可证需确认（Apache-2.0/MIT） | 需求验证 Spike；必要时自研关键控件 |
| 嵌入 JS 引擎 | rquickjs 编译链、三平台打包、沙箱与内存/超时控制 | 早期 Spike，评估体积与性能 |
| 网络分段计时 | reqwest 不暴露 DNS/TCP/TLS 分段耗时 | 需自建 hyper connector 或将该功能降级为总耗时 |
| 大响应内存与渲染 | 100MB 响应、gzip 炸弹、虚拟滚动性能 | 流式读取 + 阈值截断 + 解压上限（RES-11 / RES-18） |
| Postman 兼容工作量 | 沙箱库、Auth、脚本语义、边界字段差异大；已确认导入脚本需不改即可运行 | 以官方/真实集合脚本建立兼容性回归集（SCR-21）；公布兼容清单 + 导入兼容性报告（IO-14） |
| 三平台签名与打包成本 | Windows 证书；macOS 当前无 Apple Developer 账号，无法签名/公证 | Windows 视证书情况处理；macOS 发行未签名 ZIP 并明示 Gatekeeper 风险，预留后续签名流程（第 11 节） |
| 范围膨胀 | 17 个模块、200+ 条目，MVP 边界易失控（WebDAV 核心已并入 MVP，进一步增大 MVP 体量） | 严格按 P0 → P1 → P2 推进；MVP 内 WebDAV 仅做「手动双向同步 + 基础冲突」，自动同步/增量等留 P2 |

---

## 13. 需求状态与变更记录

**状态定义**：待评审 / 已确认 / 实现中 / 已完成 / 暂缓 / 不做。

| 版本 | 日期 | 变更 |
|---|---|---|
| v0.1 | — | 初始功能清单（M1–M14） |
| v0.2 | — | 新增 M15 WebDAV 远程同步；明确无云端账号；新增配置数据导出/导入（IO-10~IO-13）；M12 云端协作改为不做 |
| v0.3 | — | 新增 M16 在线更新（UPD-01~UPD-17）；UX-15 拆分、新增 UX-16 关于页 |
| v0.4 | — | 缺口评审：修正 SEC-01 为 P0；补充 REQ-24~29、RES-18~21、ENV-12~16、SCR-16~20、RUN-11~15、PRO-09~12、SEC-09~11、IO-14~18、MOCK-07~09、AUTO-06、UX-17~22、DATA-08~13、DAV-21~23、UPD-18~19、COL-14；新增第 8–13 章（NFR、数据格式、测试策略、发布分发、风险、变更记录） |
| v0.5 | — | 新增 M17 多语言（I18N-01~I18N-17，默认简体中文、内置 English、即时切换等）；UX-13 指向 M17；补充里程碑、技术映射与待确认问题 |
| v0.6 | — | 落定关键决策：Postman 脚本导入不改即可运行（SCR-13、SCR-18、SCR-21 升为 P1）；无 Apple Developer 账号 → macOS 未签名 ZIP 并说明风险（UPD-08、UPD-18、第 11 节）；更新检查默认开启、遥测/崩溃上报默认关闭（UPD-02、NFR-04、NFR-05）；确认 NFR-01/NFR-02 指标；WebDAV 核心移入 MVP（M15 核心项升 P0，新增 DAV-24 冲突差异预览 P2）；第 7 节拆分为「待确认问题」与「已确认决策」 |

**已确认决策**：本地优先；无云端账号（迁移与同步仅通过配置数据导出/导入或 WebDAV）；提供在线更新且更新检查默认开启、遥测/崩溃上报默认关闭；多语言默认简体中文；导入的 Postman 脚本不改即可运行；无 Apple Developer 账号（macOS 未签名 ZIP）；接受 NFR-01/NFR-02 指标；WebDAV 核心放入 MVP。其余待确认项见第 7 节。
