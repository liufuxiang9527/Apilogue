# Apilogue

对标 Postman 的本地优先、离线可用的桌面端 API 调试工具，使用 **Rust + GPUI** 构建。

> 当前阶段：**静态 UI 原型 + 集合与多标签页 + 核心请求链路 + 环境变量管理 + WebDAV 同步核心 + 本地持久化**。7 个界面已按 `docs/design/` 设计稿实现；主工作区已可管理集合树（新增 / 复制 / 重命名 / 删除集合与请求、可嵌套文件夹、拖拽排序与跨层级移动、右键菜单、**集合配置（脚本 / 变量 / 授权 / 描述）**）、多标签页打开与切换、导入 / 导出 cURL 命令、生成多语言代码片段（REQ-20）、请求体 JSON/XML 格式化 / JSON 压缩与语法错误行列提示、请求描述 Markdown 编辑与实时预览、在各自请求中编辑 URL / Query 参数表 / Headers / 请求体（无 / raw / form-data / x-www-form-urlencoded / binary）/ 授权（支持继承集合授权）/ 请求设置 / Pre-request 与 Tests 脚本并真实发送 HTTP 请求（脚本由内置 QuickJS 沙箱真实执行：变量读写、断言、Console、`pm.sendRequest`）、切换响应 Body/Headers/Cookies/测试与 Pretty/Raw/Preview/Hex（含重定向历史、Header/Body/总计大小分解、首字节/下载耗时与复制原始响应头、**响应体流式读取 20 MB 解压上限防 gzip 炸弹 + 二进制内容检测**）、**自动 Cookie Jar 与 Cookie 管理器（REQ-15）**（响应 Set-Cookie 捕获、按域名 / 路径 / Secure 自动携带 Cookie、会话 / 持久区分、Cookie 管理器增删改 / 清空 / 开关）、响应视图设置（自动换行 / 字体大小 / Pretty 缩进宽度，持久化）、**请求 / 响应上下或左右分栏切换与分隔条拖拽调宽**、**响应搜索（匹配高亮 / 上一处下一处跳转 / 大小写与正则开关 / 结果计数）**、记录请求历史；「环境与变量」页已可新建 / 复制 / 重命名 / 删除 / 切换环境，编辑多环境与全局变量并驱动 `{{变量}}` 替换；「导入与迁移」页已可真实读取 **Postman Collection v2.0 / v2.1 JSON** 与 **OpenAPI 3.x / Swagger 2.0（YAML / JSON）**，先预览兼容性再导入集合、请求、集合变量与集合授权；WebDAV 设置页可配置服务器、测试连接并执行上传 / 下载 / 双向同步（含集合同步）；「集合运行器」页可按集合顺序运行请求（多迭代、实时队列、断言与 Console、可停止）；数据持久化到本地。脚本沙箱已支持异步 `await` / 定时器、`require()` 内置模块（crypto-js / lodash / moment / uuid / cheerio / xml2js / ajv / tv4）与 Postman 旧语法，`pm.sendRequest` 复用 Cookie Jar 与超时配置、`pm.cookies` 可读取响应 Cookie，Script 标签右侧提供 11 个可一键插入的代码片段（SCR-11）；集合变量 / 集合授权继承 / 三层脚本继承与数据文件驱动运行器均已接入；集合运行器支持 `pm.execution.setNextRequest` / `skipRequest`（跳转 / 跳过 / 停止，SCR-09 / RUN-05），并提供 RUN-04 运行选项（遇错继续、保存响应、每轮重置变量、保持会话变量，持久化到 `state.json`）。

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

# 单元测试（核心模型 / 请求体构建 / cURL 解析导出 / Postman v2.1 解析与导出 / Postman Environment 导入导出 / 运行器数据文件 / 动态变量 / .env 解析导出 / JS 脚本沙箱（含异步、require 内置模块与旧语法）/ OpenAPI 与 Swagger 解析 / HTTP 传输 / 本地存储与 .apilogue 数据包 / WebDAV 同步 / 授权与设置辅助 / 集合与文件夹辅助 / 集合变量与授权继承 / OpenAPI 安全方案映射 / 全局搜索 / 运行器数据文件与报告 / 响应预览、原始头、重定向记录、Hex 视图与视图设置 / 响应搜索（大小写、正则、计数与循环跳转） / 响应解压上限、gzip/deflate/br/zstd 解压与手工字符集切换 / 请求响应快照采集与大响应裁剪 / 响应字段级对比（JSON 增删改与文本行回退） / JSONPath 字段提取元数据与路径构造 / 跨集合查找替换（字面量 / 正则模式、捕获组与大小写开关） / 工作区快捷键映射 / Pretty JSON 折叠（按 JSONPath 隐藏子行与搜索临时展开） / XML 与 HTML Pretty 格式化、语法高亮与元素折叠 / 大响应分页窗口与原始行号映射 / Toast 通知延迟映射 / URL 路径变量提取 / 编码 / 替换与模板解析 / Cookie 解析、Cookie Jar 匹配与合并、Set-Cookie 捕获与加密持久化 / 脚本 `pm.sendRequest` 复用 Cookie Jar 与超时、`pm.cookies` 响应 Cookie API / 脚本代码片段库（唯一 id、API 引用与合并逻辑）/ JSON / XML 请求体格式化、JSON 压缩与错误行列定位 / 请求描述 Markdown 块与行内解析 / 变量递归解析、循环引用检测与 URL 替换后编码时机 / 代码片段生成（六种语言、表单/文件/URL 编码、转义与选项）/ 二进制检测 / 凭据加密存储 / 草稿与未保存保护 / 收藏排序与集合树筛选 / 回收站软删除与恢复 / 工作区布局（折叠状态、侧栏宽度与标签持久化） / 全局搜索选中索引循环 / 历史辅助 / 环境与全局变量快速查看器计数与 Secret 掩码 / 环境批量编辑文本格式化、解析与应用（保留元数据与 Secret 掩码）/ 未使用变量全量扫描与传递依赖展开 / 请求变量引用提取 / 变量补全 `{{` 触发检测与候选过滤 / 作用域优先级解析（环境 > 集合 > 全局与覆盖来源） / 最终请求预览文本格式化 / 请求网络设置（最大重定向 / TLS 校验 / 代理 / HTTP 版本）传递与重定向上限 / 脚本约束超时与内存解析 / Runner 脚本错误识别 / 运行器流程控制（setNextRequest 跳转/按 id 跳转/停止/未知目标、skipRequest 跳过与 Tests 阶段覆盖）与跳过结果报告 / 运行器选项（保存响应截断与报告输出、变量基线恢复）/ `require()` 兼容模块（cheerio HTML 解析与 CSS 选择器、xml2js 解析/构建与错误、ajv 与 tv4 JSON Schema 校验）/ 脚本兼容性扫描（require 模块支持清单、注释与字符串忽略、未兼容 API 定位、干净/空脚本）与 Postman 集合脚本收集 / 运行器失败重试（重试次数解析与钳制、失败/通过/跳过结果的 should_retry 判定）/ 重定向安全（本地/内网地址识别与提示、危险重定向协议拒绝）/ 代理自动配置（自定义/环境变量优先级、NO_PROXY 域名·端口·通配·IPv6 匹配、代理凭据百分号解码）/ 敏感信息脱敏与凭据提醒（URL 敏感 Query 与 userinfo 脱敏、cURL 与集合凭据检测）/ 导出脱敏（Auth / 敏感头 / 敏感 Query / Secret 与敏感变量掩码、模板保留、Postman Environment 与 .env 导出构建）/ Runner local 变量隔离（local 优先级与回退、模板解析、Tests 可见且不写入环境变量）/ 测试结果统计（`pm.test.skip` 跳过项、失败断言脚本行号与堆栈行号归一化）/ 关于页与更新通道（`UpdateChannel` id / label / description / from_id 往返、构建元数据常量非空）/ 崩溃诊断（crash.log 写入与一次性 pending 提示、诊断报告包含构建信息与崩溃日志且无凭据）/ 智能粘贴识别（cURL 命令字段映射、HTTP 报文请求行/头部/请求体与 Host 规则、URL 与无效输入、app 请求构建）/ 导出脱敏（集合 Auth / 敏感头 / 敏感 Query / 变量掩码与模板保留、环境变量掩码与 Postman Environment / .env 文本构建）/ WebDAV 同步范围与合并（`SyncScope` 默认值与标签、`merge_snapshot_for_upload` 保留远端未勾选模块、空模块跳过、旧快照 `includes_settings` 默认兼容、`sync_apply_plan` 应用计划、部分同步上传与无变化判定、`WebDavData` 范围默认值与往返）/ WebDAV 冲突策略（`ConflictPolicy` id / label / 描述 / 未知值回退、分歧快照按本地优先 / 远端优先 / 保留双方 / 保留较新处理、一致内容与空远端判定、`WebDavData.conflict_policy` 默认与往返）/ WebDAV 安全传输（默认强制 HTTPS 与显式例外、远程目录路径校验与规范化、自签 CA PEM 证书加载与缺失/不完整/无效报错）/ WebDAV 限流与路径编码（429/503 自动重试与 `Retry-After` 解析、指数退避与重试耗尽错误、中文 / 特殊字符目录与文件名百分号编码）/ WebDAV 并发安全（已打开标签远端更新 / 删除检测、活动标签排除、名称预览截断）/ WebDAV 同步结果摘要（集合 / 请求 / 环境 / 变量 / 全局 / 历史 / 设置差异统计、同步范围过滤、冲突计数与摘要标签）/ WebDAV 首次同步向导（`merge_wizard_required` 触发条件、空远端与一致内容跳过、`MergeWizardChoice` 策略区分）/ WebDAV 连接能力探测（Server / DAV 类 / Allow / ETag 解析与摘要、目录缺失跳过 OPTIONS、`ConnectionInfo` 字段）/ 配置数据包增量选择（`BundleSelection` 全选/多选判定、合并/副本/覆盖所选与部分覆盖保留未选本地项）、后台导入任务控制（分块读取字节进度、解析 / 生成阶段、完成与取消状态），共 285 个）
cargo test --workspace
```

### WebDAV 同步（MVP 核心）

- 入口：侧栏底部「WebDAV 已同步」卡片或标题栏设置图标 →「WebDAV 同步」。
- **连接配置可编辑**：服务器地址（如 `https://dav.jianguoyun.com/dav/`）、远程目录（默认 `Apilogue`）、用户名、密码 / 应用专用密码；配置保存在本地 `state.json`，其中密码使用系统凭据保护加密后写入（Windows DPAPI；其他平台 AES-256-GCM），不以明文落盘（详见下方「凭据加密存储」）。「测试连接」使用 `PROPFIND Depth: 0` 探测目录（区分连接成功 / 目录尚不存在 / 认证失败 / 其他 HTTP 错误）。
- **安全传输（DAV-16）**：
  - **默认强制 HTTPS**：`http://` 地址默认被拒绝（错误提示「服务器地址必须使用 HTTPS（默认拒绝 HTTP 明文传输凭据）；如确需 HTTP，请在连接配置中显式勾选「允许非 HTTPS（不推荐）」」）；连接卡片新增 34px 高「HTTPS 安全传输」开关（`webdav-allow-insecure`，`WebDavData.allow_insecure_http` 默认 `false`），勾选后显示红色警示样式「已允许非 HTTPS（不推荐）」并持久化，仅此时允许明文 HTTP（密码与同步数据会明文传输）。
  - **证书校验与自签 CA**：TLS 证书校验默认开启；连接卡片新增「自签 CA 证书（PEM，可选）」输入与「选择文件…」按钮（`webdav-ca-pick`，`WebDavData.ca_cert_path`），指向 PEM 根证书文件（可含多个 `CERTIFICATE` 块），加载为额外受信任根证书；文件缺失、不是 PEM 文本、缺少 `END CERTIFICATE` 或无有效证书块时给出中文配置错误。
  - **路径规范化**：远程目录拒绝 `.` / `..` 段、反斜杠与控制字符，多余斜杠自动过滤；内部同步文件路径拒绝 `.` / `..` 段；服务器地址移除 query / fragment 并确保目录尾斜杠。
- **同步方向**：双向同步 / 仅上传 / 仅下载（切换立即生效，点击「立即同步」执行；右侧新增「保存配置」会立即落盘）。
- **同步范围选择（DAV-04）**：「同步范围与策略」卡片内的 5 个可点击 chips——**集合 / 环境 / 全局变量**（默认勾选）与**工作区设置 / 历史记录**（默认不勾选，标注「默认不同步」）；点击立即持久化到 `state.json` 的 `webdav.sync_*` 字段（旧状态升级后保持默认），标题右侧动态显示「当前范围：…」。至少需勾选一项，否则同步操作在日志中提示「请至少勾选一项同步内容」并报错。
  - 上传 / 双向同步上传前先读取远端快照，把未勾选模块替换为远端原值再写回（远端为空时未勾选模块留空且 `includes_settings=false`），不会覆盖其他设备的未勾选数据；
  - 下载 / 双向同步下载只应用勾选的模块（`sync_apply_plan`：远端缺失/为空的模块跳过，不清空本地；未勾选模块保留本地；`includes_settings=false` 的远端快照不覆盖工作区设置）；同步日志记录实际应用的模块；
  - **工作区设置** = 当前工作区请求配置（URL / 方法 / Headers / 请求体类型与表单字段 / 二进制路径 / 脚本 / 授权 / 超时 / 重定向 / 网络设置 / 脚本约束）与当前激活环境；**历史记录** = 最多 50 条请求历史（可能包含请求快照与凭据，请确认文件安全后开启）；WebDAV 连接配置、主题、缓存与 Cookie Jar 始终不同步。
- **连接能力探测（DAV-02）**：「测试连接」先以 `PROPFIND Depth: 0` 判定目录存在（200/207）/ 未创建（404）/ 认证失败（401/403）/ 其他错误；目录存在时追加一次 `OPTIONS` 探测（探测失败不影响连接成功），解析响应头：
  - `Server`（服务器类型 / 软件）、`DAV` 合规类（`1` / `2` / `3` / `access-control` 等，空格或逗号分隔；class 2 表示支持 LOCK/UNLOCK 锁定）、`Allow` 允许的方法（大写去重）与 `ETag`（是否在响应头观测到）；
  - 结果写入同步日志（「连接成功 · 远端目录已存在（HTTP 207）· 服务器 … · DAV 1 / 2 · 允许方法 … · 锁定 支持/未声明 · ETag 已观测/未声明」），并显示在右侧「同步客户端能力」卡底部「最近检测（HTTP N）：…」；未检测时显示「尚未检测服务器能力…」提示；未返回的头显示「未声明」；目录不存在（404）时跳过 OPTIONS，只提示上传时自动创建。
- **服务器兼容清单（DAV-19）**：按 RFC 4918 与常见 WebDAV 服务行为适配（自动化测试使用进程内 Mock WebDAV，未在 CI 连接真实公网服务），使用注意事项：
  - **坚果云**：必须 HTTPS（默认强制）并使用应用专用密码；目录创建与请求频率受限，遇 429/503 按 `Retry-After` 自动退避重试最多 2 次；`Server` / `DAV` 头可能不完整，能力卡显示「未声明」属正常。
  - **Nextcloud / ownCloud**：通常声明 `DAV: 1, 2`（含锁定）与 ETag，建议应用密码；中文路径按 URL 百分号编码；目录已存在时 PROPFIND / OPTIONS 返回 207 / 200。
  - **Alist**：可能不返回 `DAV` / `Allow` 头（能力卡显示未声明）；固定小写同步文件名 `manifest.json` / `workspace.json` 适配大小写敏感实现；中文目录自动编码。
  - **Apache mod_dav**：需启用 `Dav On` 并配置认证与 `AllowMethods`；自签证书通过「自签 CA 证书（PEM）」导入。
  - **通用**：默认强制 HTTPS（本地/内网可显式允许 HTTP）；重定向限制 5 跳；远程目录拒绝 `.` / `..` / 反斜杠 / 控制字符；单请求超时 30 秒。
- **限流与路径编码（DAV-22）**：
  - 所有 WebDAV 请求（PROPFIND / MKCOL / PUT / GET）遇 HTTP 429 或 503 自动重试最多 2 次（共 3 次尝试）：优先按 `Retry-After` 延迟秒数等待（`0` 立即重试，最长封顶 30 秒），否则指数退避 500ms → 1s；重试耗尽后按原 HTTP 状态返回错误（如「上传文件失败：服务器返回 HTTP 429」）；兼容坚果云等按频率限流的服务器（PUT 幂等，请求体为内存字节，重试安全）。`Retry-After` 的 HTTP-date 形式不解析，回退到指数退避。
  - 中文 / 特殊字符远程目录与文件名：各路径段经 URL 解析器自动百分号编码（如 `团队/项目 A?x#y` → `%E5%9B%A2%E9%98%9F/%E9%A1%B9%E7%9B%AE%20A%3Fx%23y`），空格、`?`、`#` 等不会破坏远端路径；同步文件名固定小写（`manifest.json` / `workspace.json`）以适配大小写敏感服务器。
  - 右侧「同步客户端能力」卡新增「429 重试」能力标签。
- **并发安全（DAV-21）**：WebDAV 下载 / 双向下载应用远端快照时保护本地编辑与已打开标签（数据包 `.apilogue` 的 Replace 导入仍按显式覆盖处理）：
  - 同步前若当前请求有未保存编辑（未保存圆点 / 草稿），先捕获编辑器快照；若远端更新改动了编辑器且原活动请求仍存在，应用后把本地未保存编辑恢复回编辑器、继续标记未保存并写入 `draft.json`，底层集合保留远端版本；同步日志与 Info Toast 提示「检测到未保存编辑：请求「…」的本地编辑与草稿已保留（远端更新已写入底层集合，保存将覆盖远端版本）」——只有用户保存（`Ctrl+S`）才以本地编辑覆盖。
  - 若远端删除了正在编辑的请求，本地未保存内容保留为副本请求「原名（同步冲突副本）」（优先放回原集合，否则第一个集合；原文件夹无效则放根级），自动打开副本并持久化，日志与 Toast 提示。
  - 本次同步未涉及集合 / 设置（如仅同步环境、全局变量或历史）时，保留编辑器内容、未保存状态与草稿，仅提示已保留。
  - 其他已打开（非活动）标签与本地比较：被远端修改或删除的请求在同步日志与 Info Toast 中提示「远端更新了 N 个已打开标签：…（切换标签时加载最新内容）」/「远端删除了 N 个已打开请求：…（已关闭对应标签）」，切换标签时加载最新内容。
  - 写盘（`state.json` / `draft.json`）只在 UI 线程串行执行并采用原子写；同步网络任务在后台线程运行，不直接触碰本地文件，避免与本地保存并发冲突。
- **首次同步与合并向导（DAV-06）**：
  - 空远端：无需向导，直接 `MKCOL` 初始化远端目录并上传本地快照，成功后标记 `webdav.initial_sync_confirmed=true`。
  - 本地与远端均有数据且按当前范围合并后的内容不同，且尚未完成首次确认（`webdav.initial_sync_confirmed=false`，旧状态默认 false）时，双向同步不自动覆盖：后台拉取远端快照后弹出「首次同步 · 选择合并策略」模态框（`merge_wizard_modal`），展示本地摘要（集合 / 请求 / 环境 / 全局变量数）、远端摘要（同左 + 设备 / 更新时间 UTC / 字节数）与当前同步范围，并提供 4 个选项：
    - **按冲突策略自动同步（推荐）**：按当前「冲突时」策略与修改时间执行双向同步（默认保留较新版本）；
    - **以本地为准（上传覆盖远端）**：执行仅上传（按范围合并远端未勾选模块，远端缺失时初始化目录）；
    - **以远端为准（下载覆盖本地）**：执行仅下载并按当前范围应用远端快照；
    - **保留双方副本**：不改动本地也不上传，把远端快照保存为数据目录 `sync-conflict-<Unix 毫秒>.json`，摘要记为 1 次冲突，稍后可手动选择仅上传 / 仅下载（不标记确认，下次双向同步仍会询问）。
  - 取消 / 遮罩 / `Esc` / `×` 关闭向导且不改动两端；选择前三项后标记已确认并持久化到 `state.json`，之后的双向同步不再询问、直接由冲突策略处理；首次上传或下载成功同样视为完成首次确认。
  - 「同步范围与策略」卡底部提供「重新运行首次同步向导」按钮（`sync-wizard-reset`）重置确认标记。
- **同步结果摘要（DAV-05）**：每次上传 / 下载 / 双向同步完成后，右侧「同步状态」卡按钮下方显示四格摘要条（新增 / 更新 / 删除 / 冲突，冲突大于 0 时以红色警示），同步日志追加「结果摘要：新增 X · 更新 Y · 删除 Z · 冲突 C」：
  - 统计规则（`summarize_snapshot_diff(old, new, scope)`，只比较已勾选的同步范围）：集合 / 环境按 id 比较（新集合或新环境整体计 1 项，不展开其内部请求 / 变量；删除同理）；两个版本都存在的集合比较名称 / 描述 / 授权 / 脚本 / 收藏 / 文件夹与集合变量（按 key 新增 / 更新 / 删除），其请求按 id 新增 / 更新（同 id 内容不同）/ 删除；已存在环境比较名称与变量（按 key）；全局变量按 key 新增 / 更新 / 删除；历史按条数增减或内容变化计 1；工作区设置逐字段计更新；未勾选模块不计入。
  - 上传 / 双向上传以「合并后的远端快照相对原远端（远端为空时按空快照）」计算；下载 / 双向下载以「本地旧快照与远端快照」计算；「保留较新版本」触发 `Conflict` 或「保留双方副本」时冲突计 1；网络 / 认证等失败不改变摘要；数据包导入不更新摘要。
- **同步内容（全选时）**：集合与全部已保存请求、当前工作区请求配置、全部环境（含当前激活环境）、全局变量、可选历史记录；**不参与同步**：主题、WebDAV 连接配置、Cookie Jar。
- **远端布局**（自动 `MKCOL` 创建目录）：
  - `<base>/<remote_dir>/manifest.json`：`schema_version`（当前为 5）、`app_version`、`updated_at`（Unix 毫秒）、`device`、`size`、`sha256`
  - `<base>/<remote_dir>/workspace.json`：同步快照（按勾选范围包含工作区设置 / 集合 / 环境 / 全局变量 / 可选历史；`includes_settings` 标记设置块是否存在，`history` 为可选历史）；旧版（schema 1–4，缺集合、请求体、脚本或范围字段）远端快照仍可读取（缺省视为包含设置、无历史）
- **完整性校验**：上传先写 `workspace.json` 再写 `manifest.json`；下载读取 manifest 后校验 `workspace.json` 的 SHA-256，不一致时拒绝应用并报错；远端 schema 版本高于当前应用时提示升级。
- **冲突策略（DAV-09）**：「冲突时（双向同步内容不同）」提供 4 个可点击 chips（`conflict-policy-{newer|local|remote|both}`）与当前策略说明，选择立即持久化到 `state.json` 的 `webdav.conflict_policy`（旧状态默认 `newer`）：
  - **保留较新版本**（默认）：先将本地勾选模块与远端未勾选模块合并再比较；内容哈希一致 → 无需同步；远端为空 → 上传；远端 `updated_at` 晚于本地 `state.json` 修改时间 → 下载并按范围应用；本地较新 → 上传；时间相同但内容不同 → 提示冲突，需改用「仅上传」或「仅下载」；
  - **本地优先**：内容不同时始终上传本地版本覆盖远端；
  - **远端优先**：内容不同时始终下载远端版本覆盖本地；
  - **保留双方副本**：内容不同时不改动本地也不上传，把远端快照保存为数据目录下的 `sync-conflict-<Unix 毫秒>.json`（可通过数据包/手动迁移恢复），状态显示「冲突 · 已保留双方副本」，稍后可选择「仅上传」或「仅下载」；保存失败时状态报错且两端数据不变。
  - 内容一致 → 无需同步、远端为空 → 上传对全部策略一致；「仅上传」「仅下载」不受冲突策略影响。
- 状态卡、同步日志（时间 / 符号 / 内容，最多保留 50 条，可清空）均为真实结果；下载成功后按勾选范围更新集合树、已打开标签页、工作区输入、环境与全局变量及参数表（未勾选模块与编辑中内容保持不变）。

### 凭据加密存储（SEC-01 / DAV-03）

- `state.json` 中的敏感字面量在写盘前统一加密为 `enc:v1:<base64>`，加载时透明解密回内存使用：
  - WebDAV 密码；
  - 工作区、集合、各请求以及历史请求快照中的 Auth `token` / `password` / `api_key_value`；
  - 环境变量、全局变量、集合变量中 `secret: true` 的值；
  - Cookie Jar 中持久 Cookie 的值（REQ-15）；
  - 空值、`{{变量}}` 模板引用（如 `Bearer {{token}}`、默认 `{{token}}`）与用户名列保持明文，避免无意义加密。
- **Windows**：使用当前 Windows 账户的 DPAPI（`CryptProtectData` / `CryptUnprotectData` + 应用固定 entropy），无需额外密钥文件，密文与当前用户账户绑定；复制到其他账户无法解密时保留原标记并写入 stderr，不会破坏其他数据。
- **其他平台**：使用 AES-256-GCM（`ring`）加密，随机 256 位密钥保存在同目录 `credentials.key`（Unix 权限尽量收紧为 `0600`）。
- **旧数据兼容**：旧版明文 `state.json` 正常读取，并在下一次保存时自动迁移为加密存储；`.apilogue` 数据包导出时仍按原规则剔除凭据（默认）或由用户显式选择包含明文。
- **测试**：`apilogue-storage` 新增单测覆盖全字段加密落盘 / 透明解密往返、旧明文迁移与重新加密、模板/空值不加密。

### Cookie Jar 与 Cookie 管理器（REQ-15）

- **自动 Cookie Jar**：发送请求时按最终 URL 的域名 / 路径 / Secure / 过期时间从本地 Cookie Jar 挑选 Cookie，自动合并为 `Cookie` 请求头（手动 `Cookie` 头中同名项优先，其余 jar Cookie 按路径长度 / 创建时间顺序追加）；响应（含重定向各跳的 `Set-Cookie`）自动解析进入 Cookie Jar：`Domain` 不匹配请求主机的 Cookie 被拒绝，`Max-Age` 优先于 `Expires`，`Max-Age<=0` 或已过期即删除，无 `Domain` 的 Cookie 为 host-only，`Secure` Cookie 只在 HTTPS 请求中携带，`HttpOnly` / `SameSite` 属性保留展示；单次发送与集合运行器共用同一套匹配与捕获逻辑。
- **会话 / 持久区分**：无 `Expires` / `Max-Age` 的 Cookie 为会话 Cookie，仅保存在内存中，关闭应用即失效且不会写入 `state.json`；带过期时间的持久 Cookie 随 `state.json` 保存并在重启后恢复，过期自动清理；Cookie 值使用与 Auth / Secret 相同的静态加密（Windows DPAPI / 其他平台 AES-256-GCM，`enc:v1:`），上限 300 条；Cookie Jar 不进入 `.apilogue` 数据包与 WebDAV 同步。
- **Cookie 管理器**：侧栏集合标题行的 Cookie 图标（`cookies-open`，有 Cookie 时显示数量角标）或响应 `Cookies` 标签内的「Cookie 管理器（N）」按钮（`cookie-manager-open`）打开宽 940px 弹窗：
  - 顶部「自动 Cookie Jar · 已开启 / 已关闭」开关（`cookie-jar-toggle`，持久化到 `cookie_jar_enabled`）；关闭后不再自动捕获 Set-Cookie 或发送 Cookie，已有 Cookie 保留；
  - 筛选框（按名称 / 域名 / 路径）、显示 / 隐藏值（`cookie-reveal-toggle`，默认掩码 `••••••`）、「清除会话」（`cookies-clear-session`，移除全部会话 Cookie）与「清空全部」（`cookies-clear-all`，经统一确认弹窗）；
  - Cookie 列表按域名 / 路径 / 名称排序：名称与值、域名（域名 Cookie 前置 `.`）、路径、类型胶囊（会话 / 持久）与属性（Secure / HttpOnly / SameSite）、过期时间（UTC），行内铅笔编辑（`cookie-edit-{idx}`）与垃圾桶删除（`cookie-del-{idx}`）；空态与筛选无结果提示；
  - 底部添加 / 编辑表单：名称、值、域名（前导点如 `.example.com` 表示匹配子域名，否则 host-only）、路径（默认 `/`）；手动添加的为会话 Cookie，同键（名称 + 域名 + 路径）覆盖已有 Cookie 的值并保留其过期时间与属性；编辑保留原有过期时间 / Secure / HttpOnly / SameSite；校验非法名称 / 控制字符 / 域名（含端口）/ 路径并给出中文错误；
  - 新增 / 编辑 / 删除 / 清空 / 开关立即持久化；`Esc`、遮罩点击、右上角 `×` 或「关闭」退出；打开时屏蔽工作区快捷键。
- **响应 Cookies 标签**：顶部显示响应 `Set-Cookie` 数量与「Cookie 管理器（N）」入口，下方逐条展示解析的名称 / 值与属性。
- **已知限制**：重定向链中段返回的 `Set-Cookie` 会全部进入 Cookie Jar，但在同一次重定向的下一跳不会立即携带（下一次请求生效）；脚本 `pm.sendRequest` 已复用 Cookie Jar 与超时配置、`pm.cookies` 可读取响应 Cookie（SCR-19），`pm.execution.setNextRequest` / `skipRequest` 流程控制在集合运行器中生效（SCR-09 / RUN-05）。

### 集合树与多标签页已可交互

- **内置示例集合**：首次启动（或从旧版 `state.json` 升级）会创建「用户服务（4）」「订单服务（3）」「认证接口（2）」共 9 个真实 HTTP 请求；旧版工作区 URL / Headers / Body / 授权 / 设置会迁移进「创建用户」请求，不丢失原有编辑内容。默认打开「创建用户 / 获取用户列表 / 获取用户详情」三个标签，当前激活「创建用户」。
- **集合树**：
  - 集合行：点击展开 / 折叠（箭头切换）、终端图标打开「集合配置」弹窗（脚本 / 变量 / 授权 / 描述四个标签，有脚本时图标高亮）、`+` 在该集合新增根级请求、文件夹图标新建根级文件夹、铅笔内联重命名、垃圾桶删除集合（同集合内已打开的标签一并关闭，自动切换到相邻标签）。
  - **集合配置（COL-06）**：弹窗顶部标签切换 **脚本 / 变量 / 授权 / 描述**，底部「保存配置」一次性写入 `CollectionData` 并持久化：
    - **脚本**：集合级 Pre-request 与 Tests/Post-response 脚本（执行顺序 集合 → 外层文件夹 → 内层文件夹 → 请求）；
    - **变量**：集合变量表（启用勾选、变量名、值、可切换 Secret 并掩码显示、说明、删除、添加变量），优先级 **全局 < 集合 < 环境**，请求 URL / Headers / Body / 授权 / 脚本均可通过 `{{变量名}}` 引用；脚本中 `pm.collectionVariables.get/set/unset/has/clear` 的修改会写回所属集合并持久化，`pm.variables.get` 优先级 local > iterationData > environment > collection > globals；内置示例集合自带 `user_id` / `order_id` / `refresh_token`（Secret）演示集合变量；
    - **授权**：无授权 / Bearer Token / Basic Auth / API Key（Header 或 Query），字段支持 `{{变量}}`；请求的授权方式为 **「继承集合」**（新建请求默认）时发送请求、集合运行器与「复制为 cURL」都会使用该集合授权；请求授权标签可切换为无授权或任意独立授权覆盖，并显示当前继承的集合授权摘要；
    - **描述**：Markdown 文本说明（仅本地保存、随同步 / 数据包迁移，并导出到 Postman `info.description`）。
  - 当活动请求所属集合的配置在弹窗中保存后，直接再次发送即可生效；集合变量 / 授权 / 描述随 `state.json`、WebDAV 同步、`.apilogue` 数据包与 Postman Collection 导出 / 导入完整保留。
  - **嵌套文件夹（COL-02，文件夹 CRUD）**：集合下按顺序渲染根级文件夹与根级请求；文件夹行显示箭头 / 文件夹图标 / 名称，可点击折叠 / 展开（`collapsed_folders`，持久化到 `layout.json`，COL-11），内部递归渲染子文件夹与所属请求（逐级缩进）。文件夹行按钮：终端（打开「文件夹脚本」弹窗，编辑文件夹级 Pre-request / Tests，有脚本时高亮）、`+`（在文件夹内新增请求并打开）、文件夹图标（在文件夹内新建子文件夹）、铅笔内联重命名、垃圾桶删除文件夹（递归删除所有子文件夹与其中的请求，关闭对应标签并在当前请求被删时切到相邻标签）。名称冲突时新建文件夹自动追加序号；新建子文件夹自动展开父级；`RequestData.folder_id` 记录归属，文件夹与请求随 `state.json`、WebDAV 同步及 `.apilogue` 数据包导入导出。
  - 请求行：方法徽章 + 名称，点击打开或切换到对应标签；复制图标复制请求（「原名 副本」，插入到原请求之后并打开，保留所属文件夹）；铅笔内联重命名（Enter 或失焦提交）；垃圾桶删除请求并关闭对应标签。
  - **拖拽排序与移动（COL-04）**：拖动请求或文件夹时显示跟随指针的拖拽浮标，悬停在可放置目标上时目标行实时高亮（`accent_soft` 半透明薄荷底 + `accent` 薄荷描边，使用 GPUI `drag_over::<DragItem>` 样式响应；拖动中的请求 / 文件夹自身与自身目标不高亮）；放置目标：
    - 拖到请求行 → 插入到该请求之前（同文件夹重排；跨集合则移动并保留/更新归属；文件夹拖到请求行则移入该请求所在文件夹）；
    - 拖到文件夹行 → 请求移入该文件夹；文件夹变为其子文件夹（跨集合时连同全部子文件夹与请求一起移动；禁止拖入自身或后代）；
    - 拖到集合行 → 移到该集合的根级（文件夹到根级，请求回到集合根）。
    移动后自动展开目标集合 / 文件夹并持久化；已打开标签与当前选中请求保持不变。
  - **右键菜单（COL-05）**：在集合行、文件夹行、请求行上右键打开定位菜单（超出窗口时自动夹紧位置，点击空白处或再次右键关闭）：
    - 集合：新建请求、新建文件夹、集合配置、收藏置顶 / 取消收藏、重命名、导出为 Postman JSON、删除集合；
    - 文件夹：新建请求、新建子文件夹、文件夹脚本、收藏置顶 / 取消收藏、重命名、删除文件夹；
    - 请求：打开请求、复制请求、复制为 cURL、收藏置顶 / 取消收藏、重命名、删除请求。
  - **收藏置顶（COL-03）**：集合、文件夹、请求均可通过右键菜单收藏 / 取消收藏（`favorite` 随 `state.json`、WebDAV 同步与 `.apilogue` 数据包持久化）；被收藏项在各自同级中稳定置顶（收藏组内与非收藏组内保持原有顺序），行首显示星标图标（集合 / 文件夹在文件夹图标后、请求在方法徽章后）。
  - **侧栏快速筛选（COL-09）**：集合标题下方新增筛选输入框（占位「筛选集合 / 请求 / 方法 / URL…」）：
    - 不区分大小写匹配集合名、文件夹名、请求名、HTTP 方法与 URL；集合名命中时展示整个集合，否则仅显示命中的文件夹与请求（含子文件夹递归匹配，最多 32 层防循环）；
    - 筛选期间自动展开所有包含匹配项的集合 / 文件夹；无匹配时显示空态与「清除筛选」；输入非空时右侧出现清除按钮（`tree-filter-clear`）；筛选文本仅会话内保存。
  - 侧栏集合标题右侧：终端图标打开「导入 / 粘贴请求」弹窗（cURL / HTTP 报文 / URL）；剪贴板图标从系统剪贴板智能粘贴并新建请求；`+` 新建集合；空集合以空状态提示。
- **多标签页（COL-07）**：
  - 标签栏按打开顺序显示所有已打开请求（方法徽章 + 名称，超出一行可横向滚动），点击标签切换；`×` 关闭标签（请求仍保留在集合中）；`+` 在当前激活请求所在集合新建请求并打开。
  - 当前激活标签存在未保存编辑时，标签名称旁显示黄色圆点（`tab-dirty-{id}`）。
  - 标签栏右侧新增**标签溢出菜单**按钮（显示已打开标签数量 + 下拉箭头）：点击弹出「已打开的标签」列表（最多 400px 可滚动），逐项展示方法徽章、名称、当前激活勾选或未保存圆点，点击即可切换；点击空白处或按 Esc 关闭。
  - 每个标签对应独立请求配置（URL / 参数 / Headers / Body / 授权 / 超时 / 重定向），切换时加载对应配置。
- **未保存保护与自动草稿（COL-08）**：
  - 对 URL / 参数 / Headers / Body / 授权 / 设置 / 脚本 / 请求体表单等请求编辑器的修改会立即标记「未保存」（面包屑右侧黄色提示 + 标签圆点），并实时写入独立草稿文件 `data_dir/draft.json`（Auth 凭据字段用系统凭据保护加密，不落明文）；请求编辑器的失焦不再自动保存。
  - 在有未保存更改时切换请求标签、关闭当前标签或从历史恢复内容，会弹出「未保存的更改」确认弹窗：**保存并继续**（写入 `state.json` 并清空草稿后执行操作）、**不保存**（恢复上次保存内容并清空草稿后执行操作）、**取消**（留在当前请求继续编辑）；点击遮罩或按 Esc 等同取消。
  - 显式保存入口：请求工具栏保存图标 / 发送请求 / 切换前的「保存并继续」；保存后草稿自动清除。
  - 应用意外退出后重新启动时，如果 `draft.json` 属于当前激活请求，会自动把草稿恢复到编辑器并保持「未保存」状态，可继续编辑或选择不保存丢弃。
  - 测试断言：切换 / 关闭时 Cancel 留在原请求、Discard 恢复上次保存内容并继续切换 / 关闭、Save 保存修改后继续；强制结束进程后重启可恢复草稿；`draft.json` 中的 Auth Token 为 `enc:v1:` 密文。
- **请求 / 响应分栏布局（UX-02）**：
  - 请求区与响应区之间新增可拖拽分隔条（上下分栏时为横向手柄、左右分栏时为纵向手柄），悬停 / 拖拽时高亮；拖动实时调整请求区高度（220–640 px）或宽度（360–600 px），松手后写入 `state.json`。
  - 响应区工具栏右侧新增布局切换按钮（`response-layout-toggle`：上下布局显示分栏图标、左右布局显示分行图标），一键在「上下分栏 / 左右分栏」间切换并持久化；左右分栏时响应工具栏搜索框自动收窄以适配宽度。
  - 布局与分栏尺寸保存在 `state.json` 的 `response_view`（`layout` / `vertical_split` / `horizontal_split`），重启后恢复；启动时钳制到合法范围。
- **工作区布局持久化与侧栏宽度调整（COL-11）**：
  - 侧栏右缘新增 6px 拖拽手柄（`sidebar-resize-handle`），拖动实时调整侧栏宽度（260–420 px，超出范围自动钳制），拖动中显示强调色竖线，松手后保存。
  - 集合 / 文件夹展开与折叠状态、当前侧栏标签（集合 / 历史）与侧栏宽度统一保存到独立文件 `data_dir/layout.json`（`WorkspaceLayoutData`），重启后恢复；不存在的集合 / 文件夹 id 在加载时自动过滤。
  - 布局变更只写 `layout.json`，不会触发 `state.json` 保存，因此不会清除未保存标记或自动草稿。
- **持久化**：集合、已保存请求、打开标签顺序、当前激活请求与（存在未保存编辑时的）自动草稿写入本地数据目录，重启后恢复；集合 / 文件夹折叠状态、侧栏宽度与侧栏标签写入 `layout.json`；请求 / 响应视图设置写入 `state.json` 的 `response_view`。

### 全局搜索与命令面板（COL-09）

- 入口：点击标题栏搜索框（`搜索集合、请求或命令…` / `Ctrl K`），或在应用内聚焦任意输入时按 **Ctrl+K**；弹窗内显示输入框和实时结果列表（最多 50 条）。
- **请求**：匹配请求名称、方法、URL、集合名、文件夹路径（大小写不敏感，空格分隔的多个词需全部命中）；结果按名称精确 > 名称前缀 > 名称包含 > URL > 文件夹 > 集合排序，展示方法徽章、`集合 / 文件夹路径 · URL` 定位信息；选择后按 Enter 打开选中结果（自动切到工作区并打开对应请求标签）。
- **环境与变量**：匹配环境名称（点击切到该环境并进入环境页）、环境变量 key / 说明、全局变量 key / 说明（点击环境变量进入对应环境页，点击全局变量进入全局作用域）；**Secret 变量的值永不参与搜索**。
- **内置命令（空查询时全部列出）**：新建集合、导入 cURL、打开集合运行器、打开导入与迁移、打开环境与变量、编辑全局变量、打开 WebDAV 同步、切换深色 / 浅色主题、打开导入历史、跨集合查找与替换；点击或回车执行所选命令。
- **键盘与鼠标导航**：列表默认选中第一项（`search_selected`），**↑ / ↓** 循环移动选中行（首尾回绕）并自动滚动保证可见；**Enter** 打开当前选中结果；鼠标悬停结果行同步选中；点击任意结果直接跳转；**Esc** 或右上角 `×` 关闭；页脚显示当前序号 / 总数（如 `3 / 10 个结果`）；搜索框为空时显示全部命令，无匹配时显示空态提示；修改查询词后选中项重置为第一项。

### 跨集合查找与替换（COL-14）

- **入口**：应用内按 **Ctrl+Shift+F**、从全局搜索 / 命令面板执行「跨集合查找与替换」，或点击弹窗右上角 `×` / 按 **Esc** 关闭；查找框与替换框均支持 Enter 立即执行全部替换。
- **查找范围**：当前工作区全部集合与文件夹名称、请求名称、URL、Headers、请求体、Pre-request / Tests 脚本，以及集合变量、所有环境变量与全局变量的变量名与非 Secret 变量值（**Secret 变量值不参与查找与替换**）；不修改历史记录、响应快照和草稿文件。
- **匹配方式**：默认按字面量匹配（`$`、`\`、`.` 等字符不作为正则），支持中文与空格；默认大小写不敏感，可点击「区分大小写」按钮切换；点击 `.* 正则`（`find-replace-regex`）切换为正则表达式匹配（大小写开关同样作用于正则）。输入时实时统计匹配总数并列出每一条匹配的类别（名称 / URL / Headers / Body / 脚本 / 变量）、字段说明、所在集合与文件夹 / 请求位置及前后文片段（高亮当前匹配），最多预览前 200 条，超出时提示总数（全部替换仍会处理全部匹配）。非法正则会在统计行显示红色「正则表达式无效：…」错误并清空预览，零长度匹配自动忽略。
- **批量替换**：点击「全部替换（N 处）」或按 Enter 后把所有匹配替换为替换文本（留空即删除匹配内容）；字面量模式下 `$1`、反斜杠等按原样写入，不做捕获组展开；**正则模式**下替换文本支持 `$1` / `${name}` 捕获组引用与 `$$` 字面量 `$`（基于 Rust `regex`，不支持 lookaround 与反向引用）；替换完成后刷新当前请求编辑器（URL / 参数表 / 请求体等）、集合树与环境变量表，立即写入本地 `state.json`（集合数据属于 WebDAV 同步内容，后续上传 / 双向同步会包含此次替换），在弹窗内显示「已替换 N 处匹配并保存到本地配置」并弹出成功 Toast；无匹配、空查询或非法正则给出对应提示。

### 工作区快捷键（UX-05）

- 仅在工作区页面且没有弹窗 / 浮层（搜索、查找替换、快照、对比、回收站、未保存确认、导出 / 导入数据包、内联重命名等）打开时生效；Windows / Linux 使用 `Ctrl`，macOS 使用 `Cmd`。
- **Ctrl+Enter**：发送当前请求（即使焦点位于 URL / Headers / Body 输入框内也只发送一次）；**Ctrl+S**：保存当前请求与工作区状态，面包屑从「未保存」变为「已保存」并清除 `draft.json` 草稿；**Ctrl+N**：在当前请求所属集合 / 文件夹（无标签时取首个集合）新建请求并打开。
- 同时保留 **Ctrl+K** 全局搜索 / 命令面板与 **Ctrl+Shift+F** 跨集合查找替换；`Esc` 关闭最上层弹窗 / 浮层。
- 工作区底部状态栏显示 `Ctrl+Enter 发送 · Ctrl+S 保存 · Ctrl+N 新建请求` 提示。

### 环境与变量已可交互

- 左侧「环境」页进入（或工作区右上角环境快速查看器 →「管理环境」）；首次启动内置 3 个环境（开发环境 / 预发布环境 / 生产环境），侧栏列出全部环境与全局变量数。
- **环境 CRUD（ENV-01）**：侧栏环境标题 `+` 新建空环境并切换过去；环境行的铅笔内联重命名（Enter 或失焦提交）、复制图标或顶部「复制环境」按钮复制环境（含全部变量，名称加「副本」并切换过去）、垃圾桶删除环境（仅剩 1 个环境时隐藏删除按钮；点击后先弹出统一确认弹窗，显示环境名称与变量数量，确认后才删除并自动切到相邻环境）；新环境与全部环境一起随 `state.json`、WebDAV 同步。
- 点击环境行**切换当前激活环境**：变量表、作用域计数、实时预览、工作区 `{{变量}}` 解析立即按新环境生效并保存。
- 点击侧栏「全局变量」进入**全局变量编辑模式**（标题显示「全局作用域」）：同样可编辑 / 新增 / 删除 / 启用 / Secret 切换；全局变量在所有环境可用，同名变量会被环境变量覆盖。
- 变量表支持：这是可直接编辑的输入框（变量名 / 值 / 说明）、启用勾选、点击类型标签切换「默认 / Secret」、点击垃圾桶删除、右上角「新增变量」或表尾「添加变量」。
- **批量编辑（文本模式，ENV-03）**：变量表底部「批量编辑」打开模态框（`env-batch-modal`，显示当前作用域与变量数量），文本域每行一个 `KEY=VALUE`，以 `#` 开头的行与空行忽略，值首尾空白去除；重复 key 以最后一行为准（保留首次出现位置）。已有变量的说明 / Secret / 启用状态在应用时保留，仅更新值；新行创建启用的普通变量（说明为「批量编辑添加」）；文本中删除的行会从当前作用域移除变量。Secret 值默认以 `••••••••` 掩码显示，保持掩码不变会保留原 Secret 值，输入新值则覆盖；在环境页点击眼睛显示 Secret 后重新打开批量编辑会显示明文。解析失败（如缺少 `=` 或变量名为空）在模态框内显示红条与行号并保持打开，不修改数据；应用成功后关闭模态框、重建变量表、写入 `state.json`，页头反馈与 Toast 显示「批量编辑已应用：新增 X、更新 Y、删除 Z」。当前仅支持单行值（含换行的变量值无法在文本模式中表示）。
- Secret 变量默认掩码显示，点击眼睛图标在掩码 / 明文间切换（可编辑值）。
- 右侧「实时预览」按当前环境实时解析 `{{base_url}}/{{api_version}}/users`；未定义变量以黄色提示；「变量引用」按当前 URL/Headers/Body 统计各变量引用次数（当前请求未引用显示「当前未用」；工作区全量未使用检测见 ENV-14）。
- 变量作用域：Global（全局共享）→ Environment（当前激活环境中已启用的变量覆盖同名全局变量）。
- **作用域解析预览（ENV-11）**：环境页右侧「作用域解析」卡片中的 Collection 名称与启用数改为当前请求所属集合的真实值；卡片底部新增「作用域解析预览」输入框，输入变量名后即时展示：
  - 最终命中作用域（按 Environment > Collection > Global > Dynamic 优先级；仅统计已启用且变量名非空的变量；Local / Data 属于运行时作用域，在离线环境页不参与解析）、来源名称（环境名 / 当前集合名 / 全局变量 / 内置动态变量）与当前值（Secret 变量显示 `••••••••（Secret 已掩码）` 并标注 Secret 标签）；
  - 若更高优先级命中且低优先级作用域也存在同名启用变量，额外提示「同名变量在 Collection / Global 中也有定义，已被当前作用域覆盖」；输入内置动态变量名（如 `$guid`）显示 Dynamic · 内置动态变量 / 发送时自动生成；未命中任何作用域时以琥珀警告显示「未命中任何作用域：{{name}} 发送时将保留原文并提示未定义」；空输入显示使用提示。
  - 右侧卡片列改为可滚动（`env-right-scroll`），避免新增预览区域后在较矮窗口被裁切。
- **环境快速切换器与变量值查看器（ENV-09）**：点击工作区标签栏右侧的环境选择器（`env-select`）弹出浮层（`env-menu-overlay`，宽 420px，遮罩 / Esc / 关闭按钮均可关闭；打开时屏蔽工作区快捷键）：
  - 上半部为环境列表：每行显示环境名、当前激活勾选与琥珀/绿色高亮、启用数 / 变量总数；点击任意环境立即切换激活环境并持久化，浮层保持打开让下半部变量查看器实时刷新；右上角「管理环境」跳转环境页并关闭浮层；
  - 下半部为当前变量值查看器：顶部有「环境变量 启用/总数」与「全局变量 启用/总数」两个作用域标签（见 ENV-13），显示所选作用域的全部非空名变量（启用的正常显示、禁用的淡化并标注「已禁用」，Secret 标注 `Secret`），空值显示「（未填写）」；Secret 值默认以 `••••••••` 掩码，点击「显示 Secret / 隐藏 Secret」在本次浮层内切换，关闭或重新打开时恢复掩码；无变量时显示对应空态提示，底部提示变量生效顺序（全局 < 集合 < 当前环境）或全局变量覆盖规则。
- **全局变量管理与快速查看器（ENV-13）**：
  - 独立编辑入口：环境页侧栏「全局变量」行 / 顶栏环境快速查看器中的「全局变量」标签 → 右上角「编辑全局变量」（`env-menu-edit-globals`）→ 关闭浮层、进入环境页并切换到全局作用域编辑（`switch_to_globals`）；环境页标题显示「全局变量 / 全局作用域」，可增删改、切换启用 / Secret / 说明，并使用同一套未使用检测与清理、`.env` / Postman 导入导出。
  - 快速查看器：在环境快速查看浮层内用 `env-menu-tab-env` / `env-menu-tab-globals` 两个作用域标签切换「环境变量 x/y」与「全局变量 x/y」；切到全局变量后列出全局变量当前值（启用/禁用样式、Secret 标签与统一掩码切换、空值占位，空列表提示「暂无全局变量，可点击右上角「编辑全局变量」添加」），右上角动作切换为「编辑全局变量」，底部说明「全局变量在所有环境可用，同名会被集合 / 环境覆盖」；变量列表实时读取当前编辑作用域（全局编辑模式下取 `env_rows`），新增 / 修改 / 删除后统计与列表立即刷新。
- **变量高亮与悬停查看（ENV-07 / ENV-16）**：工作区请求编辑器 URL 栏下方显示当前请求的变量提示条（`request-variable-bar`），自动汇总当前请求 URL、Path Variables、Headers（跳过注释与坏行）、当前生效请求体（raw 文本 / 启用的表单字段 / binary 路径）、Pre-request / Tests 脚本与生效授权中的 `{{变量}}`（内置 `$` 动态变量不列出）：
  - 已定义变量显示为强调色（薄荷绿软底 + Check）胶囊，来源按优先级显示（环境 > 集合 > 全局）；Secret 变量在胶囊右侧带锁图标，悬停提示中值始终掩码为 `••••••••（Secret 变量，已掩码）` 并提示可在环境页查看；
  - 未定义变量显示为琥珀色警告胶囊（Alert 图标 + 「未定义」），悬停提示说明未在当前环境 / 集合变量 / 全局变量中定义，发送时会保留原文并给出未定义警告；
  - 悬停已定义胶囊显示来源标签、已定义 / 循环引用状态与当前值（变量值存在循环引用时提示会保留原文）；提示条在每次渲染时基于当前激活环境 / 集合 / 全局变量与编辑器实时内容重新计算，因此切换环境、修改变量或脚本改写变量后会立即刷新（ENV-16）。
- **变量自动补全（ENV-06）**：在请求编辑器的 URL、Headers、Body、授权字段、binary 路径、Path Variables、Query Params、form-data / urlencoded 字段与 Pre-request / Tests 脚本中输入 `{{` 立即弹出变量补全浮层（`var-completion-panel`，宽 360px，固定显示在请求编辑区上方）：
  - 候选列表来自当前生效作用域（环境 > 集合 > 全局，按优先级覆盖后的启用变量）并追加内置动态变量（`$guid`、`$timestamp`、`$randomInt`、`$randomEmail` 等 16 个，来源标签「动态」，值预览「发送时自动生成」）；每行显示 `{{变量名}}`、值预览、来源标签；Secret 变量带锁图标且值预览恒为 `••••••••`。空查询显示全部候选，继续输入按变量名大小写不敏感过滤（前缀匹配排在前，再是包含匹配），无匹配时显示「没有匹配「…」的变量」。
  - 键盘 `↑` / `↓` 循环切换选中项并自动滚动到可见位置（同时保持编辑器光标不动）；`Enter` 用选中的变量替换当前 `{{查询` 并插入完整的 `{{变量名}}`，光标停在 `}}` 之后，不触发发送、也不在文本域中留下换行；`Esc` 关闭浮层并保留已输入文本；鼠标点击候选项同样插入，点击其它区域关闭浮层。插入后同步标记请求未保存并写入自动草稿（URL 补全还会同步查询参数表、Query Params 补全回写 URL）。
  - 已闭合的 `{{变量}}` 占位符内部不会重复触发补全；换行后、超长查询或关闭 `}}` 后浮层关闭。当前补全覆盖请求编辑器字段（集合配置弹窗中的字段与请求描述 Markdown 不参与）。
- **变量边界处理（ENV-12）**：变量值可以继续引用其他变量（例如 `base_url={{base}}/{{version}}`），解析 URL / Path Variables / Headers / Body / 授权与代码片段时递归展开；值的换行、引号、`&`、`=`、`+`、`%` 与中文等字符在替换结果中按原样保留。循环引用（如 `a → b → a`、`a → a`，或自引用变量）不会无限递归：循环处占位符保留原文并记录链路（`TemplateResult.cycles`，按最小变量名轮转去重），在发送前警告条、Path Variables 提示、授权警告、代码片段警告中显示，环境页实时预览也会以警告色显示「变量循环引用：a → b → a（已保留占位符）」。未定义变量同样保留 `{{name}}` 原文并警告（嵌套在变量值中的未定义变量也会被报告）。URL 编码时机统一为「先递归替换，再按字段处理」：URL 整体替换后交给 URL 解析器做一次编码，路径 / 查询中的空格与非 ASCII 字符转为 `%XX`，已存在的 `%2F` / `%20` 等编码原样保留不二次编码；变量值里的 `&`、`=`、`/` 等分隔符不会自动转义（需要时请预先编码，或使用 Path Variables / urlencoded 表单字段）。
- **未使用变量检测与批量清理（ENV-14）**：
  - 扫描工作区全部集合：请求 URL / Path Variables 值 / Headers（跳过注释与坏行）/ 当前生效的请求体（raw 文本、启用的 form-data / urlencoded 字段、binary 路径）/ Pre-request 与 Tests 脚本 / 实际生效的授权字段（Bearer token、Basic 用户名密码、API Key 名称与值），以及集合与文件夹脚本、集合级生效授权；未启用的请求体模式、已禁用的表单字段、非当前授权类型下的默认 `{{token}}` 占位不会误计为引用。
  - 引用会沿启用的变量值递归传播：例如 `base_url={{base}}/{{version}}` 且请求使用 `{{base_url}}` 时，`base` 与 `version` 也视为已使用；循环引用不会死循环。当前查看作用域（激活环境或全局变量）中没有任何请求引用（含传递引用）的非空变量标记为「未使用」：变量表对应行说明列追加琥珀色「未使用」标签，底部显示「清理未使用 (N)」按钮。
  - 点击「清理未使用 (N)」弹出统一二次确认弹窗（列出待删除变量名，超过 6 个时截断并显示总数）；取消 / Esc 不改动，确认后从当前作用域删除这些变量、重建变量表、写入 `state.json` 并在页头显示「已清理 N 个未使用变量」反馈条与 Toast；没有未使用变量时不显示清理按钮，程序化调用会提示「当前作用域没有未使用的变量」。
  - 当前检测为静态 `{{name}}` 扫描：脚本里通过 `pm.environment.get('name')` 等动态字符串读取的变量名不会被视为引用（清理前请在确认弹窗核对变量名）。
- **动态变量（ENV-05）**：`{{$guid}}` / `{{$randomUUID}}`、`{{$timestamp}}`、`{{$isoTimestamp}}`、`{{$randomInt}}`（0–1000）、`{{$randomAlphaNumeric}}`、`{{$randomBoolean}}`、`{{$randomEmail}}`、`{{$randomFirstName}}`、`{{$randomLastName}}`、`{{$randomFullName}}`、`{{$randomUserName}}`、`{{$randomIP}}`、`{{$randomColor}}`、`{{$randomHexColor}}`、`{{$randomPhoneNumber}}` 在 URL / Query / Headers / Body / 授权 / 脚本变量替换中即时解析（不产生未定义变量警告；用户自定义同名变量优先；未识别的 `{{$xxx}}` 仍按未定义变量警告）。
- **`.env` 导入 / 导出（ENV-15）**：
  - 「从 .env 导入」打开系统文件选择框，将 `.env` 解析并合并到当前作用域（激活环境或全局变量）：同名 key 更新值并重新启用，新 key 追加（说明为「从 .env 导入」）；支持 `KEY=VALUE`、`export KEY=VALUE`、`#` 注释、空行、单引号原样、双引号转义（`\n`、`\r`、`\t`、`\"`、`\\`）、无引号值后「空白 + #」行内注释，UTF-8 BOM；缺 `=` 或非法变量名的行被忽略并计数提示；完成后在页面顶部显示反馈条（新增 / 更新 / 忽略行数）。
  - 「导出 .env」弹出保存对话框（默认 `apilogue.env`），把当前作用域中**已启用且变量名非空**的变量写入 `.env`（值含空白 / `#` / 引号 / 反斜杠 / 换行时自动加双引号并转义，可被解析器原样还原），跳过已禁用/空名变量并提示数量；默认对 Secret 或敏感名称（token / secret / password / api_key 等）变量的字面量值写入 `***`（纯 `{{变量}}` 模板保留），反馈追加掩码数量；勾选页头「导出含敏感值」（`env-export-secrets-toggle`）后按原值导出（IO-15）；失败在反馈条显示错误。
- **Postman Environment 导入 / 导出（IO-04）**：
  - 页头「导入 Postman」选择 Postman 导出的 Environment JSON（`{"name","values":[{key,value,type,enabled}],"_postman_variable_scope"}`）：解析后**新建一个环境**并切换过去（同名自动追加 `(2)` 序号），保留 `type=secret` → Secret、`enabled:false` 与旧版 `disabled:true` → 禁用，非字符串标量转字符串，空 key/非对象项忽略并计数；变量说明为「从 Postman 环境导入」；完成后反馈条显示导入变量数、Secret 数、禁用数与忽略项。无法解析、缺少 `values` 或无有效变量时在反馈条给出错误。
  - 「导出 Postman」弹出保存对话框（默认 `<作用域名>.postman_environment.json`），把当前作用域（激活环境，或全局模式下的「全局变量」，scope 分别写 `environment` / `globals`）的**全部变量**导出为 Postman Environment JSON：Secret 标记 `"type":"secret"`、禁用变量保留 `"enabled":false`，值按原样（含引号/换行）JSON 转义；默认把 Secret / 敏感名称变量的字面量值掩码为 `***`（模板保留），反馈显示掩码数量；勾选页头「导出含敏感值」后明文导出并提示 Secret 明文写入（IO-15）；导出后反馈条显示变量数、Secret 数与禁用数。

### 集合运行器（RUN-01 / 03 / 04 / 05 / 06 / 07 / 08 / 09 / 12 / 14）

- 入口：工作区侧栏集合标题右侧 ▶ 按钮，或 `APILOGUE_START=runner`；页面顶部标签可返回「请求工作区」。
- **运行配置（RUN-14 持久化）**：在一行点击集合芯片切换要运行的集合（显示请求数，运行 / 暂停中禁止切换）；「迭代」输入框支持 1–50 次（超出/非法回退 1）；「间隔」输入框为相邻请求之间的延迟毫秒数（0–60000，负数/非法回退 0）；「重试」输入框为失败请求的额外重试次数（0–10，非法回退 0，RUN-08）；使用当前激活环境的变量与当前 `{{变量}}` 替换；`APILOGUE_BASE_URL` 覆盖同样作用于运行器（便于本地演示）。上次使用的集合、迭代次数、数据文件路径与请求间隔随 `state.json` 持久化（RUN-14），重启后自动恢复到运行器输入框与集合选择（运行结果 / 日志仍仅会话内保存）。
- **数据文件（CSV / JSON，RUN-03 / RUN-13）**：
  - 运行器页「数据文件」行可输入路径、点击「选择数据文件…」（系统文件选择框）或「加载」预览；解析成功显示 `文件名 · N 行 · 列：a, b`，失败在行内显示红色错误。
  - CSV 支持 RFC 4180 引号字段（逗号、`""` 转义、字段内换行）、CRLF/LF、UTF-8 BOM；首行为表头（去空白、空表头补 `column_N`、重复表头自动加 `_2`）；缺列补空、多余列截断、全空行跳过。
  - JSON 支持对象数组（也接受 `{"data": [...]}`）；标量直接字符串化，`null` 为空串，对象/数组存紧凑 JSON。
  - **编码（RUN-13）**：UTF-8（含 BOM）直接读取；不是合法 UTF-8 时按 **GBK / GB18030** 解码（兼容 Windows / Excel 导出的中文 CSV 与 JSON）；文件仍包含无法解码的字节时提示编码无法识别。
  - 提供数据文件时，**迭代次数 = 数据行数**（忽略迭代输入，最多运行前 200 行并提示），每行作为一次迭代；所有请求都能用 `{{列名}}` 直接引用（优先于环境变量），脚本可用 `pm.iterationData.get/has/toObject`（`pm.variables.get` 优先级 local > iterationData > environment > collection > globals）。启动时会重新读取文件，文件缺失/格式错误则中止本次运行并在 Console 报错；队列底部显示「数据文件 … · 当前第 x/N 行」。
- **开始 / 暂停 / 继续 / 停止（RUN-12）**：点击「开始运行」后按集合内请求顺序逐条执行（迭代次数 × 请求数），每条请求真实执行 `集合 Pre-request → 文件夹链 Pre-request → 请求 Pre-request` 脚本 → 准备请求（auth / 模板 / 请求体）→ 发送 HTTP → 执行 `集合 Tests → 文件夹链 Tests → 请求 Tests` 脚本；脚本对 environment / globals 的修改即时写回并影响后续请求与持久化。相邻请求之间按「间隔」延迟（首条立即执行；延迟期间暂停或停止会取消下一调度，恢复后从下一条继续）。
  - **暂停**：运行中点击「暂停」进入已暂停状态并记录日志；若当前有请求在途，会等待该请求完成并记录结果，但不再调度下一条；暂停在间隔等待期间则立即冻结调度。
  - **继续**：已暂停时按钮变为「继续」，恢复调度（在途请求未完成时等待其完成后再继续，否则立即执行下一条）。
  - **停止**：运行中或已暂停时点击「停止」会立刻标记停止、使在途结果失效并停止后续请求。
- **运行选项（RUN-04，随 `state.json` 的 `runner` 持久化）**：标题下方「运行选项」行提供四个可点击 chip（运行 / 暂停中锁定、切换被忽略，下次运行前可修改）：
  - **遇错继续**（默认开启）：关闭后任一请求失败（请求错误或存在失败断言 / Tests 脚本错误）在记录结果后立即停止运行，日志记录「检测到请求失败，已按配置停止运行」并输出汇总；跳过结果与通过请求不触发停止；与 SCR-16「Runner 脚本错误时停止」可同时开启（脚本错误仍优先按脚本错误文案记录）。
  - **保存响应**（默认关闭）：开启后每个成功响应保存状态码、状态文本、响应头、响应体（最多 8000 字符，超出标记截断）与耗时；结果明细行显示「已保存响应 · HTTP 状态 · N 字符」与响应体单行预览，JSON / HTML / JUnit 报告同样包含（JUnit 写入 `<system-out>`）。
  - **每轮重置变量**（默认关闭）：从第 2 次迭代开始，每次进入新迭代的首个请求前把环境 / 全局 / 集合变量恢复为本次运行开始前的快照，日志记录「已重置变量到运行前状态（第 N 次迭代）」；同一次迭代内脚本的变量修改继续生效。
  - **保持会话变量**（默认开启）：关闭后运行完成、`setNextRequest(null)` / 未知目标停止、请求失败停止、达到最大步数或手动停止时，若脚本改写过环境 / 全局 / 集合变量则恢复为运行前快照并记录日志「已恢复运行前变量（未保持会话变量）」。
- **失败重试（RUN-08）**：顶部「重试」输入框（`runner_retries_input`，0–10 次，默认 0；非法回退 0，Blur 持久化到 `runner.retries`）。每个请求最多执行 `重试次数 + 1` 次尝试：
  - 首次尝试失败（HTTP / 准备错误、断言未通过或 Tests 脚本错误；被 `skipRequest` 跳过的结果不算失败）后若还有剩余重试次数，在相同请求与迭代上再次执行（不推进迭代或流程控制），Console 记录「请求「name」第 k/max 次尝试失败（原因），开始重试」；结果明细与执行队列对尝试次数 > 1 的结果显示「尝试 N」。
  - 重试耗尽后才进入停止策略（遇错继续 / Runner 脚本错误时停止）、`setNextRequest` 跳转或迭代推进；暂停期间当前尝试失败需要重试时，恢复后从同一请求的下一尝试继续；手动停止 / 新运行会重置尝试计数。
  - JSON 报告结果新增 `attempt`；HTML 结果表的迭代列与 JUnit `testcase` 名称在 `attempt > 1` 时追加「尝试 N」。
- **变量隔离（RUN-15）**：运行器维护独立的 local 变量表（`pm.variables`，优先级 local > 数据文件 > 环境 > 集合 > 全局，`APILOGUE_BASE_URL` 覆盖仍最后生效）：
  - 同一迭代内当前请求 Pre-request 设置的 local 变量立即用于该请求的模板替换与 Tests 脚本，并在后续请求（含 `setNextRequest` 跳转目标）继续可见；每次进入新迭代自动清空；重试同一请求保持本迭代 local 变量。
  - `pm.variables.set/unset` 只存在于会话内 local 表，不写入环境 / 全局 / 集合变量，不进入 `state.json` / 历史 / WebDAV；只有显式的 `pm.environment.*`、`pm.globals.*`、`pm.collectionVariables.*` 才会写回并在运行结束后按 RUN-04「保持会话变量 / 每轮重置变量」策略处理。
  - 单次普通发送同样支持 Pre-request 设置 local 变量供模板与 Tests 读取（不跨请求保留）。
- **流程控制（SCR-09 / RUN-05）**：
  - `pm.execution.setNextRequest(nameOrId)` 或旧语法 `postman.setNextRequest(...)` 在 Pre-request 与 Tests 中均可设置下一请求（同一请求两阶段都设置时 Tests 覆盖 Pre-request）；目标可为集合内请求名称或 id，在当前迭代内跳转（不改变当前迭代号，可跳到任意位置、支持回跳循环）；`setNextRequest(null)`（或空字符串）立即停止本次运行、置为「已停止」并写入 Console 日志与汇总；目标不存在时停止并提示「`setNextRequest` 未找到请求「X」，已停止运行」。
  - `pm.execution.skipRequest()` 在 Pre-request 中跳过当前请求：不发送 HTTP、不执行 Tests、不消耗迭代推进；结果标记为「已跳过」（可通过 `setNextRequest` 指定后续请求）。
  - 每个集合运行最多执行 10,000 步（`RUNNER_MAX_JOBS`）防止 `setNextRequest` 无限循环；跳转 / 跳过 / 停止均写入 Console。单次普通发送中调用 `setNextRequest` / `skipRequest` 只记录指令、不调度其他请求。
  - 界面：执行队列与结果明细以中性色显示「已跳过」状态；统计卡在存在跳过时追加「· 跳过 N」；结果筛选栏在存在跳过时显示「跳过 N」chip；当前迭代号按实际跳转 / 迭代跟踪。
- **实时界面**：
  - 顶部状态胶囊（未运行 / 运行中 n/N / 已暂停 n/N / 已完成 / 已停止）与底部状态栏同步更新；
  - 统计卡：通过请求、失败请求（含最后失败请求名）、断言通过 / 总数、平均耗时；
  - 左侧执行队列：每个请求的实时状态（等待 / 运行中 / 通过 / 失败）、最近一次迭代的 HTTP 状态、断言计数与耗时，以及迭代进度条；
  - 右侧结果明细：按最新在前列出每次执行，展示迭代号、HTTP 状态、耗时、断言统计、错误原因与失败断言详情；开启「保存响应」时追加响应头 / 响应体保存摘要与响应体预览；
  - Console：按时间倒序显示运行事件、请求 URL、脚本 `console.*` 输出与断言汇总，可一键清空（最多 200 条）。
- **导出报告（RUN-09，JSON / HTML / JUnit XML）**：存在运行结果时，结果明细标题栏提供「JSON」「HTML」「JUnit」三个导出按钮（无结果时显示禁用态「导出报告」），分别弹出保存对话框：
  - **JSON**（默认 `apilogue-runner-report.json`）：结构化报告 `app / version / exported_at / collection / environment / iterations / summary { total, passed, skipped, failed, assertions_total, assertions_passed, avg_elapsed_ms } / results[]`（按执行顺序，含每次迭代的请求、方法、URL、状态码、耗时、是否通过、是否跳过、错误、断言明细、Console 日志与 `response`（未保存响应时为 `null`，保存时为 `{ status, status_text, headers, body, body_truncated, elapsed_ms }`））；
  - **HTML**（默认 `apilogue-runner-report.html`）：自包含离线报告（内联样式、无外部资源），含集合 / 环境 / 迭代 / 时间、请求总数 / 通过 / 失败 / 断言通过数 / 平均耗时统计卡（存在跳过时额外显示「跳过」卡），以及按执行顺序的结果表（迭代、请求、方法、URL、状态、耗时、断言、结果），跳过行以中性样式显示「跳过」，失败请求下方展开错误与失败断言详情，开启「保存响应」时每行下方追加「已保存响应」摘要与响应体（单条最多展示 4000 字符）；所有动态文本做 HTML 转义；
  - **JUnit XML**（默认 `apilogue-runner-report.junit.xml`）：`<testsuites>` / `<testsuite>` 汇总 tests / failures / skipped / errors / time，每次迭代请求为 `<testcase classname="集合.请求" name="请求 [迭代 N]" time="秒">`，失败请求写入 `<failure message type="AssertionError">` 详情，跳过请求写入 `<skipped message="pm.execution.skipRequest"/>`，开启「保存响应」时写入 `<system-out>响应体</system-out>`；属性与文本做 XML 转义；
  - 导出成功/失败在 Console 记录格式与路径；三种报告均按执行时间正序输出（界面结果列表为最新在前）。
- 当前限制：运行中不可修改集合 / 迭代 / 间隔 / 数据文件配置与运行选项；运行结果（除按配置保存到 `state.json` 的运行器选项外）不写入 `state.json` 与工作区历史；「保存响应」仅保存成功响应且响应体截断至 8000 字符。

### 脚本执行与测试结果（SCR-03 / 04 / 06 / 07 / 10 / 12 / 14 / 19）

- 新增独立 crate **`apilogue-script`**：基于 **QuickJS（rquickjs 0.15，纯预生成绑定 + cc 编译，无需 clang/bindgen）**，每次执行创建隔离的运行时与上下文，默认 **5000 ms 执行超时**（中断回调强制停止，返回「脚本执行超时」）。
- **脚本运行约束（SCR-16）**：Script 标签顶部提供约束工具条：
  - **启用脚本执行**开关（`script-enabled-toggle`，默认开启）：关闭后单次发送与集合运行器均不执行 Pre-request / Tests 脚本（保留脚本原文与测试结果空态）；设置持久化到 `state.json`，随 `.apilogue` 数据包与 WebDAV 同步。
  - **单脚本超时(ms)**（50–600000，默认 5000）与**内存上限(MB)**（0–4096，默认 64；0 表示不限制）输入框：分别作为 QuickJS 执行超时（含异步定时器等待）与 `Runtime::set_memory_limit` 堆内存上限；非法值回退上次有效值并在发送 / 最终请求预览中产生警告；输入失焦时仅保存全局脚本设置（不触发当前请求保存，避免影响未保存草稿）。
  - **Runner 脚本错误时停止**开关（`runner-stop-script-toggle`，默认关闭）：开启后集合运行器某个请求的 Pre-request 失败或 Tests 脚本执行错误时立即将运行状态置为「已停止」、使后续调度失效并记录 Console 日志「检测到脚本错误，已按配置停止运行」；关闭时沿用原有「遇错继续」行为。
  - 以上设置随 `AppStateData` 持久化，并纳入 `.apilogue` 数据包（BundleSettings）与 WebDAV 同步快照；当前不提供独立的内存上限动态下调通知或脚本级单独超时覆盖。
- **执行时机**：发送请求前运行 `Pre-request Script`（修改后的变量立即参与 `{{变量}}` 替换与请求准备）；收到响应后运行 `Tests · Post-response` 脚本；两者均按请求保存、同步。
- **脚本 API（`prelude.js` 注入 `pm` / `console` / Chai 风格 `expect`）**：
  - `pm.test(name, fn)` 记录通过 / 失败与错误信息；支持回调式 `done`（可同步或异步调用，如 `setTimeout(() => done(), 10)`）以及返回 Promise / `async` 测试函数（自动等待结算，未完成或未调用 `done()` 在脚本结束时判失败）。`pm.test.skip(name)` 记录一个跳过项（`skipped: true`、不执行函数、不使测试失败且不计入通过数）。**失败定位（SCR-12）**：失败的断言 / 抛错会从 QuickJS 堆栈提取用户脚本 1-based 行号（`TestResult.line`），Tests 标签显示「第 N 行」；未捕获错误的堆栈行号同样从包装偏移还原为用户脚本行号（`eval_script:N`）。
  - `pm.expect(actual)`：`to/be/is/that/and/have/with/not/deep/own...` 链式断言，覆盖 `equal/eql/above/least/below/most/within/closeTo/include/match/string/property/ownProperty/lengthOf/oneOf/members/keys/a/an/satisfy/throw` 及 `true/false/null/undefined/NaN/ok/exist/empty` 等 getter；支持 `.property('a').deep.eql(...)` 切换断言目标。
  - `pm.response`：`code/status/responseTime/responseSize/text()/json()/headers.get/has/all/toObject`，以及 `pm.response.to.have.status(code)`、`.to.have.header(name)`、`.to.have.jsonBody()`、`.to.be.ok/success/clientError/serverError/error/withBody`。
  - `pm.request`：`method/url(raw、toString)/headers.get/has/body`。
  - 变量作用域：`pm.environment.get/set/unset/has/clear`、`pm.globals.*`、`pm.collectionVariables.*`、`pm.variables.*`（含 `replaceIn(template)`，优先级 local > iterationData > environment > collection > globals）、`pm.iterationData.get/has/toObject`（来自运行器 CSV / JSON 数据文件当前行）；脚本对 environment / globals / **collection** 的 set / unset 在请求前后都会**写回本地状态并持久化**（环境/全局重建变量表；集合变量写入当前请求或运行器所属集合，随 WebDAV 同步）。**`pm.variables.set/unset` 仅写入 local 作用域（RUN-15）**：不写入环境 / 全局 / 集合变量也不持久化；单次发送的 Pre-request 设置值会立即参与本次 URL / Headers / Body / 授权 / Path Variables 模板解析，并在同一请求的 Tests 脚本中可读取；集合运行器同一迭代内后续请求可读取，进入新迭代自动清空。
  - `console.log/info/warn/error/debug` 捕获为 Console 日志；未捕获异常与语法错误记录完整错误信息（含位置/堆栈）。
  - `pm.sendRequest(urlOrReq, callback?)`：执行辅助 HTTP 请求（支持字符串 URL 或 `{ method, url, header/headers, body }` 对象）；传回调时按 `(err, res)` 调用，不传回调时返回 **Promise** 可 `await`（失败 reject）；`res` 提供 `code/status/headers/text()/json()/responseTime/responseSize`。**SCR-19**：复用应用 Cookie Jar（按最终 URL 的域名 / 路径 / Secure / 过期匹配自动附加 Cookie，手动 `Cookie` 同名优先；响应 `Set-Cookie` 解析写回 Jar 并同步回 Cookie 管理器，会话 Cookie 仅内存、持久 Cookie 加密持久化；自动 Cookie Jar 关闭时不读写），并遵循当前请求的超时设置（`send_request_timeout_ms`，默认 30s）；脚本内多次 `pm.sendRequest` 会使用前一次写入的 Cookie，且辅助请求不计入主请求历史 / 测试结果。
  - `pm.cookies`：读取当前响应 `Set-Cookie` 解析出的 Cookie，提供 `get(name)`（返回 Cookie 值字符串）、`has(name)`、`toObject()`（名称 → 值对象）；Pre-request 阶段无响应时为空对象，可用于断言响应 Cookie 或写回环境变量。
  - `pm.execution`（SCR-09 / RUN-05）：`pm.execution.setNextRequest(nameOrId | null)` 设置下一请求或停止运行，`pm.execution.skipRequest()` 在运行器 Pre-request 阶段跳过当前请求；指令随 `ScriptOutcome.next_request / skip_request` 返回，由集合运行器消费（详见上方集合运行器「流程控制」）。
  - **代码片段库（SCR-11）**：`Script` 标签右侧新增「代码片段」面板（`script-snippets-scroll`，宽 190px，11 个片段分 Pre-request / Tests 两组，可滚动）：
    - **Pre-request**（5 个）：设置环境变量、读取环境变量、设置集合变量、读取请求体 JSON、发送辅助请求；
    - **Tests**（6 个）：断言状态码 200、断言 JSON 字段、断言响应头存在、断言响应耗时、保存响应字段到变量、断言响应 Cookie；
    - 点击片段（`script-snippet-{id}`）将其追加到对应编辑器末尾（已有内容时以空行分隔），自动聚焦编辑器、标记请求未保存并写入自动草稿 `draft.json`，面板底部显示「已插入：{名称}」；切换请求时清除该提示。全部片段仅使用 `prelude.js` 已支持的 `pm.*` API。
- **异步脚本（SCR-17）**：用户脚本在 async 包装中执行，支持 **顶层 `await`、`async/await`、Promise 微任务、`setTimeout / clearTimeout / setInterval / clearInterval`**；执行器通过 QuickJS job 队列（`drain_jobs`）与真实定时器等待推进异步流程，整体受可配置执行超时（默认 5000 ms，SCR-16）约束（含定时器等待）；异步测试未结算或顶层 `await` 永不完成会返回可读错误（`异步测试未完成…` / `脚本存在未完成的异步操作…`），单个脚本异步循环上限 5000 轮防止死循环。
- **错误处理**：Pre-request 脚本抛错或超时会**中止本次发送**（不发出请求），响应区显示 `Pre-request 脚本执行失败：…` 并记录失败历史；Tests 脚本抛错时保留已有断言结果并追加「Tests 脚本执行错误」失败项。脚本执行前后同步 Cookie Jar 变更：Pre-request 中 `pm.sendRequest` 设置/删除的 Cookie 在本次主请求发送前生效，Tests 阶段可读到主响应写入后的 Cookie；单次发送与集合运行器的 Pre-request / Tests 均复用同一套 Jar 与请求超时时间。
- **响应面板**：新增 `测试` 标签（徽章 `通过数/总数`，跳过项不计入通过数），展示每条断言（通过绿 / 失败红 + 失败原因与「第 N 行」、跳过中性色 `ChevRight` +「跳过」标签）、脚本错误与 Console 日志；头部与底部状态条显示 **通过 / 跳过 / 失败** 计数，底部在存在测试结果时展示前 3 条测试 chip（跳过着中性色）。运行器 JSON 报告的断言项同步包含 `skipped` 与 `line` 字段。
- **`require()` 内置兼容模块（SCR-18 常用子集）**：
  - 全局 `btoa` / `atob`（Latin-1，非法字符报错，支持 `-`/`_` 与缺省填充容错）；
  - `require('crypto-js')`：`MD5`、`SHA1`、`SHA256`、`SHA512`、`HmacMD5/HmacSHA1/HmacSHA256/HmacSHA512`（`WordArray.toString()` 默认 Hex，可传 `CryptoJS.enc.Base64`；`CryptoJS.enc.Hex/Base64/Utf8.stringify/parse`），摘要由 Rust 原生桥计算；`AES/TripleDES` 调用会抛出可读的「暂未兼容」错误；
  - `require('lodash')`（及 `lodash/<fn>` 单函数、`_` 别名）：`get/set/has/unset`、`map/filter/reject/find/findIndex/some/every/reduce/forEach/each/mapValues`、`includes`、`assign/extend/defaults/merge/pick/omit/cloneDeep/isEqual`、`keys/values/entries/fromPairs/zipObject/invert`、`uniq/uniqBy/sortBy/groupBy/keyBy/flatten/flattenDeep/compact/difference/intersection/union/without`、`first/head/last/nth/take/drop/chunk`、字符串与数值工具（`trim/trimStart/trimEnd/toLower/toUpper/capitalize/camelCase/snakeCase/kebabCase/startsWith/endsWith/padStart/padEnd/repeat/split/join/sum/sumBy/max/min/mean/range/times/clamp/round/floor/ceil/random`）、`isArray/isObject/isPlainObject/isString/isNumber/isBoolean/isFunction/isNil/isEmpty`、`debounce/throttle/memoize`（简化版）；集合迭代函数支持函数 / 属性路径 / `[path, value]` / 对象匹配简写；
  - `require('moment')`：`moment(input)`、`moment.utc`、`moment.unix`、`format`（`YYYY/YY/MMMM/MMM/MM/M/DD/D/dddd/ddd/dd/d/HH/H/hh/h/mm/m/ss/s/SSS/Z/ZZ/X/x` 与 `[转义]`）、`add/subtract`、`startOf/endOf`、`toISOString/toDate/unix/valueOf/clone`、`isBefore/isAfter/isSame`、`utc()/local()`、`year/month/date/hour/minute/second`；
  - `require('uuid')`（`v4/validate/version`）与 `require('uuid/v4')`；
  - `require('cheerio')`：`cheerio.load(html)` 返回 `$`（也支持 `$('<p>...</p>')` 片段）；支持常见 CSS 选择器（标签 / `#id` / `.class` / `[attr]` 与 `= ^= $= *= ~= |= !=` / 后代与 `>` `+` `~` 组合 / 逗号分组 / `:first` `:last` `:eq` `:lt` `:gt` `:first-child` `:last-child` `:nth-child` `:not` `:contains` `:has` `:checked` `:disabled` 等）、`.text() .html() .outerHtml() .attr() .removeAttr() .hasClass() .addClass() .removeClass() .toggleClass() .prop() .data() .val() .css() .find() .filter() .not() .is() .has() .children() .parent() .parents() .closest() .siblings() .next() .prev() .nextAll() .prevAll() .eq() .first() .last() .slice() .get() .toArray() .each() .map() .length` 与 `$.root() $.html() $.text() $.contains()`；解析时处理注释 / DOCTYPE / CDATA / 实体解码 / void 标签 / `script`·`style` 原文；序列化时转义文本与属性；
  - `require('xml2js')`：`parseString(xml, options?, callback)`（回调式 `(err, result)`，无回调时同步返回结果；默认 `explicitArray: true`、`explicitRoot: true`，支持 `explicitArray: false` / `explicitRoot: false` / `mergeAttrs` / `explicitCharkey` / `attrkey` / `charkey` / `trim`；属性位于 `$`，文本位于 `_`，CDATA / 注释 / 声明 / 实体解码与错误标签校验，非法 XML 返回 `Invalid XML: …`）、`parseStringPromise(xml, options)` 与 `new xml2js.Builder(options).buildObject(obj)`（`$` 属性 / `_` 文本 / 子节点数组、文本转义、可选 `headless` 去掉 XML 声明）；
  - `require('ajv')`：`new Ajv(options)`（`options.formats`）、`compile(schema)` → `validate(data)` 与 `validate.errors`（`instancePath / schemaPath / keyword / params / message`）、`validate(schemaOrKey, data)`、`addSchema / getSchema / addFormat / addKeyword / removeKeyword / errorsText`；支持 `type`（含数组与 integer） / `enum / const` / 数值范围与 `multipleOf` / 字符串长度与 `pattern / format`（内置 email、uri、date、date-time、time、uuid、ipv4） / 数组 `items`（schema 或元组）与 `additionalItems / minItems / maxItems / uniqueItems / contains` / 对象 `properties / patternProperties / additionalProperties / required / minProperties / maxProperties / propertyNames / dependencies / dependentRequired` / `allOf / anyOf / oneOf / not / if·then·else` / 本地 `$ref`（`#/$defs/...`、`#/definitions/...`）与通过 `addSchema` 注册的外部引用 / 自定义关键字（函数或 `{ validate }`）；
  - `require('tv4')`：`tv4.validate(data, schema)`（结果写入 `tv4.error`）、`tv4.validateMultiple(data, schema)`（`{ valid, errors[{ message, dataPath, schemaPath }], missing }`）、`tv4.validateResult(data, schema)`、`tv4.addSchema / getSchema / addFormat`；复用同一 JSON Schema 校验核心；
  - 其他模块（如 `left-pad`）会抛出包含「暂不兼容」与已支持模块清单的可读错误。
- **Postman 旧语法兼容（SCR-13）**：
  - 全局 `postman.setEnvironmentVariable/getEnvironmentVariable/clearEnvironmentVariable/setGlobalVariable/getGlobalVariable/clearGlobalVariable`、`postman.getResponseHeader/getResponseCookie`；`postman.setNextRequest(nameOrId | null)` 与 `pm.execution.setNextRequest` 等价，在集合运行器中生效；
  - `environment` / `globals` 作用域对象（属性读写、`delete` 与 `toObject()`，读写同样记录变量变更并写回）；`responseBody`、`responseCode.code/name`、`responseHeaders`、`responseTime`、`request`、`data`；
  - `tests["名称"] = 布尔值或函数` 旧式断言，在脚本结束时统一收集为测试结果（返回 `false` 记为失败，抛错记录原因；异步断言提示改用 `pm.test`）；可与 `pm.test` / `pm.expect` 混用。
- **脚本层级与顺序（SCR-02 完整三层：集合 → 文件夹链 → 请求）**：集合行终端图标打开「集合配置」的脚本标签，文件夹行终端图标打开「文件夹脚本」弹窗，分别编辑该层级的 `Pre-request` 与 `Tests`（独立保存、随 `state.json` 持久化与 WebDAV 同步）；单次发送与集合运行器均按 **集合 Pre-request → 外层文件夹 → … → 内层文件夹 → 请求 Pre-request**、**集合 Tests → 文件夹 Tests → 请求 Tests** 的顺序拼接执行（空层自动跳过、循环父子引用安全终止），Pre-request 任一层失败都会中止发送。集合级脚本同样可从 Postman Collection 根级 `event` 导入。
- 当前限制：`CryptoJS.AES` / `CryptoJS.TripleDES` 及未列出的 npm 模块暂未兼容，后续兼容性迭代补齐；`cheerio` 选择器与解析为常用子集（未实现完整 CSS / DOM 规范与 `script` 执行），`ajv` / `tv4` 覆盖常用 JSON Schema draft-07 子集（不含远程 `$ref` 与全部 format）。

### Postman Collection 与 OpenAPI 导入 / 导出（IO-01 / IO-03 / IO-04 / IO-07 / IO-16）

- 入口：工作区侧栏集合标题右侧上传图标 →「导入与迁移」页；或 `APILOGUE_START=import`。
- **来源标签**：顶部可在 **Postman Collection** 与 **OpenAPI / Swagger** 间切换（切换会清空未确认的预览/错误）；导入输入框同时接受两者文件路径。
- **读取与预览**：输入或粘贴文件路径（支持「选择文件…」系统文件选择框），点击「读取并预览」/ 按 Enter 解析；解析失败、格式不符或版本不支持会在页面内给出可读错误（若在 Postman 标签读取 OpenAPI 文档，或反之，会提示切换标签）。**确认前不会写入任何本地数据**。
- **大集合导入体验（IO-16）**：
  - 读取与解析在后台线程执行（`cx.background_spawn`），不阻塞界面操作；文件按 64 KiB 分块读取并上报字节进度，解析 / 生成预览阶段有独立阶段进度，进度卡片显示当前阶段、文件名、百分比与 40 段进度条（解析阶段前端会缓慢推进至 78%，避免大文件解析看起来卡住）。
  - 解析进行中原「读取并预览」按钮切换为「取消解析」：点击立即结束任务、隐藏进度并显示中性提示「已取消解析（本地数据未改动）」；后台读取在下一块检查到取消即退出，正在进行的解析结果在完成后被丢弃（任务 id 失效），不会覆盖预览或修改 `state.json`。取消后可立刻重新读取同一文件或切换来源。
  - 切换 Postman / OpenAPI 来源、清空导入或重新读取都会使旧任务失效；解析失败只显示错误条与提示，不会写入任何集合、环境或请求数据。
  - 验证：80,000 请求（约 27 MB）与 240,000 请求（约 81 MB）集合文件解析中显示「读取文件 → 解析文档 → 生成预览」进度；取消后提示保持且 4 秒后无预览回写；再次点击读取可正常完成并展示 240,000 请求预览。
- **支持范围**（纯核心 `apilogue-core::parse_postman_collection` / `export_postman_collection` / `postman_env`，共 18 个单测）：
  - Postman Collection **v2.0 / v2.1**（`info`、`item`、嵌套文件夹、集合描述）；v1 格式给出明确升级提示。
  - 请求：方法、URL（字符串或对象形式，`raw` 优先；无 `raw` 时按 protocol/host/path/query 重建并跳过 disabled 参数）、Headers（跳过 disabled）、超时、`protocolProfileBehavior.followRedirects`。
  - 请求体：`raw`（JSON/XML/HTML/JS/Text 自动补 `Content-Type`）、`urlencoded`、`formdata`（文本 + `file` 类型取 `src`，多文件时取第一个并警告）、`file`（→ binary）、`graphql`（Query + Variables 转为 JSON raw 请求体）。
  - 认证：Bearer / Basic / API Key（Header 或 Query）、`noauth` 覆盖；集合级 `auth` 写入新集合的集合授权，未声明自有授权的请求保存为「继承集合」；遇到 OAuth2 等暂不支持类型给出兼容性警告并降级为无认证。
  - 集合变量 `variable`（跳过 disabled）→ 写入新集合的**集合变量**（可在集合配置的「变量」标签查看编辑，`{{变量}}` 与 `pm.collectionVariables` 直接可用）；请求级脚本 `event`（`prerequest` / `test`）→ 保留到请求「脚本」标签；集合根级 `event` → 保留为集合脚本（随集合保存，按 集合 → 请求 顺序执行）。
- **预览与兼容性报告**：统计请求 / 文件夹 / 变量 / 脚本 / 兼容性提示数量；逐项说明文件夹重建为嵌套树、请求体、认证、脚本、集合变量与警告；列出前 8 个请求的方法 / 完整路径 / URL。
- **脚本兼容性分析（SCR-21 / IO-14）**：导入预览的兼容性报告由 `apilogue-script::analyze_script_compatibility` 扫描集合与各请求的 Pre-request / Tests 脚本（注释与字符串内容不参与 API 识别，`require('...')` 参数仍解析）：
  - 对照沙箱支持清单识别 `require()` 模块：`crypto-js` / `cryptojs` / `lodash`（含 `lodash/*`、`_`）/ `moment` / `uuid`（含 `uuid/v4`）/ `cheerio` / `xml2js` / `ajv` / `tv4`；
  - 标记暂未兼容 API：`CryptoJS.AES`、`CryptoJS.TripleDES`、`pm.visualizer`、`pm.vault`、`pm.execution.runRequest`；
  - 报告行显示「已扫描 N 段 · require 支持 X/Y」或「无脚本」，存在未兼容项时标为「需关注」并逐条列出（最多 4 条，其余提示在导入完成页保留）；确认导入后所有脚本兼容性警告并入 `ImportDone.warnings`（导入完成页警告数量与列表）。
  - 该扫描为静态兼容性提示，不替代实际执行；`pm.execution.setNextRequest` / `skipRequest`、`pm.sendRequest`、`pm.cookies` 等已支持 API 不会误报。
- **确认导入**：作为**新集合**写入（同名自动追加 `(2)` 等序号，不覆盖已有集合；重复导入不会破坏数据）；**文件夹按原始路径重建为嵌套文件夹树**（相同路径复用同一文件夹，文件夹内请求保留原名称与归属），根级请求保留在集合根；导入完成页展示已导入请求数、集合变量数、脚本段数与警告，可直接「前往工作区」打开第一个导入请求，或「继续导入」。
- 导入后的集合（含描述、变量、授权、脚本）、请求（含 body 类型 / 表单字段 / 二进制路径 / 脚本原文 / 认证）全部写入 `state.json` 并参与 WebDAV 同步。
- **导出集合为 Postman v2.1（IO-03）**：本页右侧「导出集合（Postman v2.1）」列表展示所有本地集合（请求数），点击任一集合弹出保存对话框（默认 `<集合名>.postman_collection.json`）；导出时先同步当前编辑中的请求，再生成标准 v2.1 JSON：
  - `info.schema` 为 `https://schema.getpostman.com/json/collection/v2.1.0/collection.json`，`info.description` 写入集合描述；`variable[]` 写入已启用的集合变量；根级 `auth` 写入集合授权（无配置时不输出）；`item[]` 含每个请求的名称（含文件夹路径时写成「文件夹 / 请求名」，即文件夹路径展平到名称）、方法、URL、Headers、请求体（raw + 语言推断 / formdata 文本与文件字段 / urlencoded / file binary / graphql）、超时 `timeout`、`protocolProfileBehavior.followRedirects=false`（仅在关闭重定向时）、认证（Bearer / Basic / API Key→Header 或 Query / noauth；授权为「继承集合」的请求不写 `auth`，由 Postman 继承集合授权）与请求级 `event`（prerequest / test 原文）；
  - 集合级 Pre-request / Tests 脚本写到根级 `event`；导出的 JSON 可直接被 Postman 或本站「读取并预览」重新导入（单元测试覆盖导出 → 解析往返）；
  - 导出成功/失败在卡片下方显示反馈（含集合名、请求数与保存路径）；默认导出脱敏（IO-15，见下），仅当勾选「包含敏感值」且集合含字面量凭据（非 `{{变量}}` 的 Auth Token / 密码 / API Key、启用的 Secret 变量值、敏感 Header 或 Query 参数）时，反馈与 Toast 追加「包含凭据，请注意文件安全」提示。
- **导出脱敏选项（IO-15）**：
  - 开关：导入页「导出集合（Postman v2.1）」卡顶部 `export-secrets-toggle`「包含敏感值」、环境页页头 `env-export-secrets-toggle`「导出含敏感值」，默认**关闭**（每次启动恢复安全默认，会话内共享同一开关）；开启时该行变为 `danger_soft` 警示样式并说明将明文写入的范围。
  - 默认脱敏规则（`apilogue-app::app` 纯函数）：集合导出前克隆副本，把 Auth（集合/请求的 Bearer token、Basic password、API Key value）、敏感 Headers（`Authorization` / `Cookie` / `X-Api-Key` 等以及含 token/secret/apikey/api-key/password 的头）、URL 中敏感 Query 参数（`SENSITIVE_QUERY_KEYS`）与 `scheme://user:pass@host` 密码、Secret 或敏感名称集合变量的**字面量**值替换为 `***`；纯 `{{变量}}` 占位与 `Bearer {{token}}` 等模板值原样保留；普通变量、URL 路径与方法、Header 名、用户名、请求体、脚本与描述保持不变。
  - 环境变量导出（Postman Environment 与 `.env`）：`export_variable_value` 对 `secret` 变量或名称命中敏感规则（`SENSITIVE_QUERY_KEYS` 或包含 token / secret / password / passwd / apikey / api_key）且含字面量文本的值输出 `***`，空值、纯模板与普通变量原样输出；被掩码数量写入导出反馈（「N 个敏感值已掩码为 ***」）。
  - 开启「包含敏感值」后按原值导出，保留原有凭据提醒（集合导出 Info Toast、环境导出「N 个 Secret 明文写入」）；`.apilogue` 数据包另有独立的「包含凭据」开关与剔除逻辑不受此开关影响。
  - 限制：请求体正文、脚本源码与 Markdown 描述不在静态脱敏范围内（其中硬编码的凭据需人工检查）。
- **OpenAPI 3.x / Swagger 2.0 导入（IO-07）**：切换到「OpenAPI / Swagger」标签后读取 `.yaml` / `.yml` / `.json` 文档，解析为与 Postman 相同的 `PostmanCollection` 进入预览 / 确认流程：
  - 版本：支持 Swagger `2.0` 与 OpenAPI `3.x`（3.0 / 3.1）；解析失败、顶层非对象、版本不支持、缺少 `paths` 给出中文错误；YAML / JSON 自动识别（YAML 由 `serde_yaml` 解析）。
  - 集合信息：`info.title` → 集合名，`info.description` + `info.version` + 规格写入描述；`servers[0].url`（替换 `servers[].variables` 的 `default`）或 Swagger `schemes[0]://host/basePath` → 集合变量 `base_url`（多个服务器仅用第一个并警告；缺失时 `base_url` 留空并警告）。
  - 路径与文件夹：遍历 `paths` 的 `get/post/put/patch/delete/head/options`；`tags[0]` 生成一级文件夹（统计去重标签数）；请求名依次取 `summary` → `operationId` → `METHOD /path`。
  - 参数与变量：路径级 + 操作级 `parameters`（支持 `$ref` 到 `#/components/parameters` 或 `#/parameters`，操作级同 `name+in` 覆盖路径级）；`path` 参数把 `{name}` 替换为 `{{name}}`，`query` 参数拼接为 `name={{name}}`，`header` 参数生成同名 Header 值 `{{name}}`；同时把参数加入集合变量（取 `example` / `x-example` / `default` / `enum[0]`，否则空串；同名变量保留已有非空值）；未在 `parameters` 中定义的 `{x}` 保留并写入兼容性警告。
  - 请求体：
    - OpenAPI 3 `requestBody.content`：优先 `application/json`，其次任意含 `json` 的媒体类型，否则第一个；`multipart/form-data` → FormData（`format: binary` 映射文件字段，其余为文本字段，取 example / 类型默认值），`application/x-www-form-urlencoded` → UrlEncoded，其余 → Raw（`content_type` 为媒体类型）；
    - Swagger 2：`in: formData` 参数生成 FormData / UrlEncoded（`type: file` 为文件字段），`in: body` 使用 `schema` + `consumes` 生成 Raw；
    - 示例生成：`example` / `default` / `enum[0]` 优先；`allOf` 合并对象、`oneOf/anyOf` 取首个；对象按 `properties` 生成全部字段、数组生成单元素数组、字符串按 `format`（`date-time` / `date` / `email` / `uuid` / `uri`）填充、数值 0、布尔 true；递归解析本地 `$ref`（最多 8 层，循环引用在嵌套超过 10 层时截断并警告，无法解析的 `$ref` 也写入警告且不崩溃）。
  - **安全方案映射（Bearer / Basic / API Key）**：读取 OpenAPI 3 `components.securitySchemes` 或 Swagger 2 `securityDefinitions`：
    - `http` + `scheme: bearer` → Bearer Token `{{bearer_token}}`；
    - `http` + `scheme: basic`（或 Swagger 2 `type: basic`）→ Basic Auth `{{basic_username}}` / `{{basic_password}}`；
    - `type: apiKey`（`in: header` 或 `query`）→ API Key，变量名由 `name` 推导（如 `X-API-Key` → `{{x_api_key}}`、`access_token` → `{{access_token}}`），自动记录 Header / Query 位置；
    - 顶层 `security` 映射为**集合授权**，未声明自身 `security` 的操作继承该授权；操作级 `security` 覆盖顶层，`security: []` 表示显式无授权；
    - `oauth2` / `openIdConnect` / 未支持的 `http` 方案给出兼容性警告（同一方案只提示一次），未定义的安全方案名也会警告并跳过；
    - 自动把用到的空值变量（`bearer_token`、`basic_username`、`basic_password`、API Key 变量）加入集合变量，导入后在「集合配置 → 变量」中填写即可发送请求。
  - 脚本与兼容性提示：为每个操作按 `responses` 生成一条状态码断言（最小 2xx，否则第一个数字状态码；无数字响应则不生成）；认证统计按映射结果给出 Bearer / Basic / API Key 数量，不支持的方案保留在兼容性提示中。
  - 确认导入后与其他来源一致：新集合（嵌套标签文件夹）+ 集合变量（`base_url`、参数变量与安全方案变量，见集合配置的「变量」标签）+ 集合/请求授权，可随 `state.json` 与 WebDAV 同步。

### 配置数据包 `.apilogue`（IO-10 / IO-11 / IO-13 / IO-18）

- 入口：「导入与迁移」页右侧「配置数据包 .apilogue」卡片（`导出数据包` / `导入数据包`）。
- **导出（IO-10）**：点击「导出数据包」打开选项弹窗：
  - 导出内容：全部集合与请求、环境与变量、全局变量、工作区设置（URL / 方法 / Headers / Body 类型与表单字段 / 二进制路径 / 请求级脚本 / 授权 / 超时 / 重定向）、WebDAV 配置（默认不含密码）、打开标签与激活项、外观主题；保存对话框默认文件名为 `apilogue-backup.apilogue`（pretty JSON，`format: "apilogue-bundle"`, `version: 1`, `app_version`, `exported_at`）。
  - 可选「包含历史记录」（默认关闭；开启时写入当前历史条目）；可选「包含凭据（明文）」（默认关闭）。**默认安全导出**会剔除：工作区、所有请求与**集合级 Auth** 的字面量 Token / 密码 / API Key（`{{变量}}` 引用保留）、`secret: true` 的环境 / 全局 / **集合**变量值、WebDAV 密码；弹窗会明确提示当前是否含明文凭据。导出后卡片显示保存路径与集合 / 请求 / 环境 / 变量 / 历史数量及「已剔除凭据 / 已包含明文凭据」。
- **导入（IO-11 / IO-18）**：选择 `.apilogue` 文件后先完整解析与校验（`format`、`version` 不超过当前支持版本、至少包含集合 / 环境 / 全局变量之一；非法 JSON / 缺字段 / 新版本 / 空包给出中文错误，**校验失败不会改动任何本地数据**），成功则弹出预览弹窗展示集合 / 请求 / 环境 / 全局变量 / 历史 / 导出应用版本 / 是否含凭据，并选择三种模式：
  - **合并导入**：按 id 追加不冲突的集合与环境（跳过重复 id），按 key 追加不冲突的全局变量（重复 key 跳过），数据包含历史时追加不重复的历史（截断到 50 条）；不修改本地工作区设置与激活环境。
  - **另存为副本**：为导入的集合与环境生成新 id 和「（副本）」名称（同名再加 ` (2)`），文件夹与请求 id 全部重新生成并保持 `folder_id` 指向新文件夹；全局变量重名自动追加 `_2`/`_3` 后缀；不修改本地设置、历史与当前激活环境。
  - **覆盖本地**：用数据包完全替换集合、环境、全局变量、工作区设置、外观主题与 WebDAV 配置；仅当数据包 `includes_history` 为真时替换本地历史（否则保留本地历史）；空集合/空全局变量按数据包保持为空。
  - **增量配置导入（IO-13）**：预览弹窗新增「增量导入 · 选择要导入的项目」区域，按集合 / 环境逐项勾选（默认全选；支持「全选」「清空」，展示已选 / 总数、每项请求数 / 变量数与 id，长列表可滚动）：
    - 合并导入 / 另存为副本仅处理勾选的集合与环境；未勾选的集合与环境不参与冲突跳过计数，也不生成副本；全局变量与历史仍按原模式处理。
    - 覆盖本地在**全部勾选**时沿用完整覆盖语义；**部分勾选**（或只选部分环境）时按钮变为「覆盖所选」，只按 id 原地替换（或追加）所选集合 / 环境，未选中的本地集合、环境、全局变量、历史、工作区设置与主题保持不变。
    - 至少勾选一个集合或环境才可导入（仅含全局变量 / 设置的数据包除外）；全部清空后点击导入会保留弹窗并显示红色反馈「请至少选择一个集合或环境再导入」与错误 Toast，不修改本地数据。
  - 应用后卡片显示结果摘要（合并/新增/跳过数量、是否恢复设置与历史条数；部分覆盖显示「已按增量选择覆盖本地配置：…」）；数据包导出 / 导入的字段结构、凭据剔除规则、合并/覆盖/副本与增量选择语义由 `apilogue-storage::bundle` 单测覆盖。

### 主工作区已可真实发送请求

- **URL 输入框**：可编辑，支持 `{{变量}}` 模板，默认变量来自内置「开发环境」（`base_url`、`api_version`、`token`、`tenant_id`）；未定义变量保留原样并在面包屑旁给出黄色警告；输入框内按 Enter 发送。
- **方法按钮**：点击循环 `GET → POST → PUT → PATCH → DELETE → HEAD → OPTIONS`。
- **请求标签页**：
  - `Body`：顶部模式切换 `无 / raw / form-data / x-www-form-urlencoded / binary`，每个请求独立保存所选类型与内容（持久化 + WebDAV 同步）：
    - `无`：不发送请求体。
    - `raw`：多行代码编辑器，可编辑任意文本/JSON，`raw · JSON` / `raw · Text` 徽章自动识别；发送时 JSON 自动补 `Content-Type: application/json`，其他文本补 `Content-Type: text/plain; charset=utf-8`。
    - **格式化 / 压缩（REQ-27 / REQ-07）**：工具栏「格式化」（`req-format-body`）按首个非空白字符自动识别 JSON（`{` / `[`）或 XML（`<`）并格式化为 2 空格缩进：JSON 保留键顺序、字符串转义与数字写法，XML 保留标签 / 属性 / 声明 / 注释 / CDATA / `script`·`style` 原文，单行文本元素保持 `<tag>text</tag>`；「压缩」（`req-minify-body`）移除 JSON 字符串外空白并显示字符数变化（如 `74 → 35 字符`）。非法语法不修改原文，在编辑区上方显示红 / 绿反馈条并通过 Toast 提示，错误包含第 X 行第 Y 列与原因（例如 `JSON 语法错误：第 3 行第 3 列（expected ',' or '}'）`）；非 `raw` 模式点击提示「仅 raw 请求体支持格式化」；成功格式化 / 压缩自动标记未保存并写入 `draft.json`，修改正文、切换请求或切换 Body 模式时清除反馈条。
    - `form-data`：可编辑表格（启用勾选 / 文本/文件类型切换 / 字段名 / 字段值 / 选择文件 / 删除），底部「添加文本字段」「添加文件字段」；支持文本与文件混合、多文件字段；文件字段可手填路径或点击「选择」调用系统文件选择框；发送时自动生成 `multipart/form-data; boundary=…`（含文件 `filename` 与按扩展名推断的 `Content-Type`，字段支持 `{{变量}}`，未选择文件的文件字段忽略并给出警告，文件不存在时发送前报可读错误）。
    - `x-www-form-urlencoded`：字段表格（与 form-data 共享字段行，仅按文本键值处理），发送时自动 URL 编码并补 `Content-Type: application/x-www-form-urlencoded`。
    - `binary`：单个文件路径输入 + 「选择文件…」系统文件选择框，发送文件原始字节并按扩展名推断 `Content-Type`（如 `.png → image/png`、`.json → application/json`）；未选择或文件不存在时发送前给出可读错误。
  - `Headers`：每行一个 `Name: Value` 的文本编辑器（`#` 开头为注释、支持 `{{变量}}`），数量徽章实时统计；无法解析的行会被忽略并给出黄色警告。
  - `参数`（Path Variables / Query Params）：
    - **Path Variables（REQ-04）**：自动识别 URL 路径段中的 `:name` 占位符（如 `/users/:id/posts/:post_id`，忽略 `https:` / 端口 `:8080` 与 `?` / `#` 之后的内容），标签顶部展示「Path Variables（路径变量）」卡片：变量名（来自 URL）只读，变量值可编辑并支持 `{{变量}}` 引用；URL 路径增删占位符时表格自动增删行，同名变量保留原值；无路径变量时不显示该卡片。发送时先解析变量值中的 `{{变量}}`，再按路径段进行百分号编码（保留 `A-Z a-z 0-9 - . _ ~`，中文 `林知夏` → `%E6%9E%97%E7%9F%A5%E5%A4%8F`、空格 `%20`、`/` `%2F`、`?` `%3F`），仅替换 URL 路径部分，查询串与片段保持原样；同名占位符可多次出现。未填写或模板变量未定义的路径变量保留 `:name` 原文并给出黄色警告。`path_vars` 随请求保存到 `state.json`、自动草稿、历史请求快照、`.apilogue` 数据包与 WebDAV 同步集合；集合运行器发送时使用同样的替换规则。
    - **Query Params**：可编辑表格（启用勾选 / 参数名 / 参数值 / 删除 / 添加参数），**与 URL 查询字符串双向实时同步**：改表格立即重写 URL 的 `?a=1&b=2`（自动编解码、保留 `{{变量}}` 占位符），改 URL 立即重建表格；禁用/删除参数会从 URL 移除；标签徽章实时统计路径变量与查询参数总数。
  - `授权`：可选 `继承集合 / 无授权 / Bearer Token / Basic Auth / API Key`；字段均支持 `{{变量}}`；「继承集合」显示当前所属集合的授权摘要（集合未配置时不注入授权）：
    - Bearer：自动添加 `Authorization: Bearer <token>`（默认 Token 为 `{{token}}`，即当前环境的 `token`）；
    - Basic：自动生成 `Authorization: Basic <base64(用户名:密码)>`；
    - API Key：可设置 Key 名称/值，并选择添加到请求 Header 或 URL Query 参数；
    - 若 Headers 中已手动填写 `Authorization`（或同名 Header），不覆盖并给出黄色警告；授权字段含未定义变量时不会注入并提示。
  - `设置`（REQ-16 请求设置扩展，按请求独立保存并随集合/草稿/历史/数据包/WebDAV 同步）：
    - 超时时间（毫秒，默认 30000，非法值回退上次有效值并提示）；
    - 最大重定向次数（1–50，默认 10，非法值回退上次有效值并作为警告出现在发送/预览中）；
    - 开关「跟随 3xx 重定向」：关闭后 3xx 响应直接返回（可查看 Location 等响应头），开启时按最大重定向次数逐跳跟随；
    - 开关「校验 TLS / SSL 证书」：默认开启；关闭后接受自签名或过期证书（仅建议本地调试）；
    - HTTP 代理输入框（SEC-10）：可填 `http://` / `https://` 代理地址（含 `user:pass@host:port`，用户名 / 密码支持 URL 编码，自动转为代理 Basic 认证）；留空时按环境变量 `HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY`（`https` 目标优先 `HTTPS_PROXY`，`http` 目标优先 `HTTP_PROXY`，回退 `ALL_PROXY`，大小写变量名均可）解析，均未设置时交回 reqwest 的系统代理；`NO_PROXY`（大小写兼容，逗号分隔，支持 `*`、`.domain` / 子域后缀、`host:port`、IPv4 / `[IPv6]`）同时作用于自定义代理与环境代理，命中则直连；自定义代理优先于环境变量；发送时若代理地址非法返回可读错误；
    - HTTP 版本 chips：自动（服务器协商）/ HTTP/1.1（强制 HTTP/1）/ HTTP/2（h2 先验知识）；
    - 当前仍不支持客户端证书（mTLS）与独立的全局代理设置面板；单请求自定义代理用于主请求 / Runner，`pm.sendRequest` 与 WebDAV 同步复用系统 / 环境变量代理。
  - `脚本`：左右两栏代码编辑器，分别为 `Pre-request Script`（发送前执行，可使用 QuickJS 沙箱运行）与 `Tests · Post-response`（响应后执行断言），JavaScript 按请求保存 / 同步并由 `apilogue-script` 真实执行（`pm.test` / `pm.expect` / `pm.response` / `pm.environment` / `pm.sendRequest` / `console` 等）；标签徽章显示 `pre` / `tests` / `2`，执行结果显示在响应区「测试」标签与底部测试条。
  - `描述`（请求描述，REQ-17）：左右两栏 Markdown 文档编辑与实时预览（`reqtab-description`，标签有内容时显示 `MD` 徽章）：左侧宽 50% 源码编辑器（等宽字体，绑定 `description_input`，修改即标记未保存并写入草稿）；右侧实时预览（`description-preview-scroll` 可纵向滚动）支持标题 `#`–`######`、段落（软换行合并）、无序 / 有序列表（按缩进嵌套）、引用块（左侧强调色竖条）、围栏代码块（``` / ~~~，显示语言名，最多预览 200 行）、分隔线 `---` / `***` / `___`，以及行内 **粗体**、*斜体*、`` `行内代码` ``、`[链接](url)`（链接显示强调色并附 URL）与反斜杠转义；空描述显示「暂无描述」空态并显示块数 / 字符数统计。描述保存在 `RequestData.description`，随 `state.json`、自动草稿、历史请求快照、`.apilogue` 数据包与 WebDAV 集合同步；切换请求自动回填 / 清空，未保存保护与历史恢复同样覆盖描述字段。当前 Postman 请求级 `description` 尚未映射到请求描述，Markdown 解析为轻量预览子集（不含表格 / 任务列表 / 嵌套强调）。
- **最终请求预览（REQ-21）**：请求工具栏「最终请求」按钮（`req-preview-final`，Eye 图标）打开宽 760px 模态框，展示变量替换后的实际发送内容：
  - URL 区显示方法与解析后的完整 URL（先替换 Path Variables 与 `{{变量}}`，再由 URL 解析器规范化；未定义变量保留为占位符原文并给出警告）；
  - 列出最终生效 Headers（包含解析后的 Header 模板、自动补充的 `Content-Type`、生效授权注入的 `Authorization` / API Key Header，以及启用 Cookie Jar 时匹配到的 `Cookie` 头，手动同名 Cookie 优先）；
  - Body 区显示最终请求体字节数与文本内容（超过 12,000 字符截断并提示；非 UTF-8 或含控制字符的二进制内容以最多 4 KiB Hex dump 展示）；`prepare` 失败（如 URL 非法、Header 非法、文件缺失）显示红色错误卡与警告列表；
  - 黄色警告区列出变量未定义 / 循环引用 / Path Variables 缺失 / 非法超时 / 文件字段忽略等与真实发送一致的警告；底部提示预览不会发送请求、不执行 Pre-request 脚本、不写历史或改动响应；「复制预览」（`req-preview-copy`）把 `方法 URL + Headers + Body + 警告` 文本写入剪贴板并 Toast 提示；Esc / 遮罩 / 关闭按钮退出并屏蔽工作区快捷键。
- **cURL 导入 / 导出与请求复制**：
  - 请求工具栏「复制为 cURL」将当前请求（方法 / URL / Headers / 请求体 / 授权 / 超时 / 重定向）导出为 POSIX 单引号转义的 `curl` 命令写入剪贴板，按钮短暂显示「已复制 cURL」；若命令包含凭据（Basic `-u`、授权头 / Cookie / API Key 或敏感 Query 参数），Toast 改为信息提示「已复制 cURL 命令（含凭据，请注意分享安全）」；raw 导出 `--data-raw`，form-data 导出 `-F`（文件字段 `name=@path`），urlencoded 导出逐项 `--data-urlencode`，binary 导出 `--data-binary '@path'`；Bearer Token 导出为 `Authorization` 头，Basic Auth 导出为 `-u`，API Key 按 Header / Query 位置导出，非默认超时导出 `--max-time`，关闭重定向时不加 `-L`。
  - 集合标题终端图标打开「导入 / 粘贴请求」弹窗：粘贴 cURL 命令（支持 `-X/--request`、`-H/--header`、`-d/--data/--data-raw`、`--data-binary`（`@file` → binary）、`--data-urlencode`（→ urlencoded）、`-F/--form`（`name=value` / `name=@path` → form-data）、`--json`、`--url`、`-G/--get`、`-u/--user`、`-A/-e/-b`、`-I/--head`、`-L/--location`、`-m/--max-time`、`-XPOST` 紧贴参数、POSIX `\` / PowerShell `` ` `` / cmd `^` 续行符、`$ ` 与 `PS> ` 提示符）、原始 HTTP 请求报文或完整 http/https URL，经 `apilogue_core::detect_pasted_request` 统一识别后作为新请求保存到当前集合并打开其标签（名称取 URL 最后路径段 / 主机名）；Basic Auth `-u` 写入授权标签；无效输入在弹窗内给出可读错误。
  - **智能粘贴识别（IO-17）**：
    - `apilogue-core::paste`：`detect_pasted_request(input)` 依次识别 cURL 命令（`looks_like_curl_command`：忽略 `$ ` / `PS>` 提示符，复用 `parse_curl`）、原始 HTTP 请求报文（`looks_like_http_message`：请求行 `METHOD target HTTP/x.y`，头部 `Name: Value`（支持折行）、空行后的请求体 → raw；`Host` 头（`:443` 用 https，否则 http）与相对 target 组成 URL，绝对 URL target 直接使用；`Host` 与 `Content-Length` 不写入请求头；缺 Host 或不支持的方法报中文错误）、完整 `http://` / `https://` URL（GET 请求）；未知文本返回可读错误。
    - 侧栏集合标题新增剪贴板图标按钮（`smart-paste-open` → `smart_paste_new_request`）：读取系统剪贴板文本并识别为 cURL / HTTP 报文 / URL，成功则新建请求（名称取 URL 末段 / 主机名）保存到当前集合并打开，Toast「已从「…」新建请求」；剪贴板为空或无法识别时以错误 Toast 提示。
    - URL 地址栏粘贴自动识别：把 cURL 命令或 HTTP 报文粘贴到 URL 输入框时自动转换为当前请求（覆盖方法 / URL / Headers / Body（raw / form-data / urlencoded / binary）/ Basic 授权 / `--max-time` 超时 / 重定向），清空补全与格式化反馈并标记未保存，Toast「已识别为「…」并填充当前请求」；普通 URL 输入行为不变。
    - 导入弹窗（`submit_curl_import`）与智能粘贴共用 `request_data_from_pasted`（curl 字段映射同前，HTTP 报文与 URL 映射为对应请求字段）；`Ic::Clipboard` 新增自绘图标并同步 `docs/design/mockups/icons.js`。
  - 请求行复制图标可一键复制请求（REQ-22）。
- **代码片段生成（REQ-20）**：
  - 请求工具栏「生成代码」按钮（`req-code-snippets`）打开宽 920px 代码片段弹窗；按**当前编辑器请求**生成可运行代码：先生成前解析当前环境 / 集合 / 全局变量（`{{变量}}`）、Path Variables、Headers 模板并合并生效授权（Bearer / Basic / API Key 注入 Header 或 Query），再按请求体类型输出对应写法。
  - 支持 6 种语言 / 客户端：**Rust · reqwest**（blocking + multipart feature 注释、`Method::from_bytes`、raw string 多行 body、`Form::new` 多字段 / 文件、`.form(&[…])`、`std::fs::read` 二进制、`Duration::from_millis`、`redirect::Policy::none()`）、**JS · fetch**（async IIFE、`FormData` + `Blob`/`fs.readFileSync` 文件字段、`URLSearchParams`、`AbortSignal.timeout`、`redirect: "manual"`）、**JS · axios**（`form-data` + `fs.createReadStream`、`...form.getHeaders()`、`timeout`、`maxRedirects: 0`）、**Python · requests**（`headers` / `data` / `files` 列表保留重复键、文件 `open(..., "rb")`、`timeout` 秒、`allow_redirects=False`）、**Go · net/http**（按内容自动选 import、`bytes`/`os`/`strings`/`mime/multipart` 文件 part、`Timeout`、`CheckRedirect` 返回 `http.ErrUseLastResponse`）、**Java · OkHttp**（`RequestBody.create` / `MultipartBody.Builder` / `File`、`TimeUnit` 超时、`.followRedirects(false)`、`try (Response …)`）。
  - 顶部语言 chips（`snippet-lang-{id}`）切换即时重新生成；未定义变量或缺失文件字段在警告条中给出中文说明，未定义模板按原样保留占位符；带行号的只读等宽代码预览可上下 / 左右滚动；「复制代码」（`snippets-copy`）写剪贴板并 Toast 提示「已复制 {语言} 代码片段」，按钮变为「已复制」；Esc / 遮罩 / `×` / 「关闭」退出并屏蔽工作区快捷键。
  - 已验证生成的 JS fetch 与 Python requests 片段可直接对本地 mock 发送 POST 并收到 200 响应（`node --check` / `python -m py_compile` 均通过，Headers 与 JSON body 与请求一致）。JS 片段中的文件字段基于 Node 18+ 的 `fs` / `form-data` 包；生成代码仅作为可复制模板，不会自动执行。
- **响应区**：
  - 实时展示状态码（2xx 绿 / 3xx 黄 / 4xx·5xx 红）、耗时、大小、HTTP 版本。
  - 标签可切换：`Body`（Pretty / Raw / Preview / Hex 切换；Pretty 下 JSON / XML / HTML 自动格式化 + 语法高亮 + 折叠 + 滚动，其余文本按原文展示，空 / 过大响应提示）、`Headers`（真实响应头列表，可切换「列表 / 原始」）、`Cookies`（解析 `Set-Cookie` 的名称/值与属性，顶部提供「Cookie 管理器（N）」入口，自动保存进 Cookie Jar，详见上方 Cookie Jar 章节）。
  - **重定向历史（RES-14）**：客户端改为逐跳手动跟随重定向（最多 10 跳，302/303 自动转为 GET 并移除请求体与 Content-* 头，307/308 保留方法与请求体，跨源重定向自动移除 Authorization / Cookie 防止凭据泄露）。响应头行显示「N 跳重定向」徽章，`Headers` 标签顶部列出每一跳的状态码、`Location`、解析后的目标 URL 与耗时（如 `#1 302 Found Location: /next → http://…/next`）。
  - **重定向安全提示与危险协议拦截（SEC-09）**：重定向目标为 `localhost` / `*.localhost` / `*.local` / `*.internal`、私有 / 环回 / 链路本地 / 未指定地址（127/8、10/8、172.16/12、192.168/16、169.254/16、100.64/10、`::1`、`fc00::/7`、`fe80::/10` 及 IPv4 映射）时，响应携带 `redirect_security_note`，响应区在标签栏下方显示琥珀色提示条「重定向目标为本地 / 内网地址：<目标 URL>（请注意 SSRF 风险）」；`Location` 解析为 `http` / `https` 之外的协议（如 `file://`、`data://`）时直接返回「拒绝重定向到不支持的协议 …（仅允许 http / https）」错误；初始请求 URL 的非 http(s) 协议仍由 `prepare` 的 `UnsupportedScheme` 拒绝。
  - **响应大小分解与粗粒度耗时（RES-15）**：`Headers` 标签展示 `Header X · Body Y · 总计 Z` 以及 `首字节 / 下载 / 总耗时`；Header 大小按状态行 + 响应头文本字节估算。
  - **Hex / ASCII 视图（RES-12）**：`Body` 工具栏新增 `Hex`，按 `offset + 16 字节十六进制 + ASCII` 显示原始响应字节（最多显示前 6 KB 并提示截断），适合 binary / 图片 / 乱码响应；搜索框仅作用于 Pretty / Raw。
  - **复制原始响应头（RES-10）**：`Headers` 标签工具栏的复制按钮把 `HTTP/x.y code text` 状态行 + 全部 Header 行写入剪贴板（底部提示「已复制到剪贴板」）。
  - **大响应保护与二进制检测（RES-11 / RES-18）**：
    - 响应体按流式读取（手动解压 gzip / deflate / brotli / zstd 后）最多保留 **20 MB**，超出即截断并标记 `body_truncated`，避免解压炸弹或超大响应耗尽内存；界面显示「响应体已截断」徽章、底部「已截断（上限 20.00 MB）」提示与说明文字；文本/JSON/XML 响应先截取前 200 KB 解码文本，最多索引 20,000 行，再按每页 400 行分页展示（Body Pretty / Raw 可翻页查看，见下）；Preview 文本与旧版 `body_to_lines` 路径仅显示前 400 行并追加截断提示。
    - 按 Content-Type（`image/*`、`audio/*`、`video/*`、`font/*`、octet-stream、pdf/zip/gzip/protobuf）、常见魔数（PNG/JPEG/GIF/WebP/PDF/ZIP）及前 4 KiB 控制字符检测二进制响应；二进制响应显示「二进制」徽章、底部「二进制响应 · 可切换 Hex」提示，Body 文本视图提示切换到 Hex 查看原始字节。
  - **响应视图设置（RES-17）**：响应工具栏右侧设置按钮（`response-view-settings`）打开浮层（点击空白处关闭），提供：
    - **自动换行**：长行按可用宽度折行（ASCII 占 1 列、中文等宽字符占 2 列，沿用语法配色），续行在行号栏显示 `↪`；
    - **字体大小**：11 / 12 / 13 / 14 px，同时作用于 Pretty / Raw / Hex / Preview 文本并相应调整行高；
    - **Pretty JSON 缩进**：2 空格 / 4 空格两档；
    - **恢复默认**：关闭换行、12px、2 空格。
    设置实时生效并保存到 `state.json` 的 `response_view`，重启后保留。
  - **Pretty JSON 折叠（RES-02）**：
    - Pretty JSON 中每个非空对象 `{…}` 与数组 `[…]` 的起始行在代码行号栏（宽 50px）显示折叠箭头（`⌄` 展开 / `›` 折叠），点击即可隐藏该节点内部的全部子行；起始行与匹配的闭括号行保持可见，行号保留原始行号（被折叠的行号不重排）。
    - 折叠后的起始行末尾显示 `… N 行` 胶囊，标明隐藏子行数量；嵌套节点分别按 JSONPath 记录折叠状态，折叠父节点后再展开会保留子节点原有折叠状态。
    - 折叠状态仅保存在当前会话（`response_collapsed_folds: BTreeSet<String>`），发送新请求时清空；Raw / Hex / 非 JSON 文本视图与示例响应不显示折叠箭头。点击箭头不会触发行右键菜单。
    - 响应搜索输入非空查询时自动临时展开全部折叠以保证匹配计数、高亮与跳转定位一致；清空搜索后恢复原有折叠状态。Body Preview 中的 Pretty JSON 文本框同样支持折叠。
    - **全部折叠 / 全部展开**：响应为 Body Pretty 且状态成功时，标签栏工具区显示「全部折叠」（`res-fold-all`）与「全部展开」（`res-expand-all`）按钮；「全部折叠」收集当前响应中所有可折叠节点的 JSONPath（XML / HTML 为元素路径）写入折叠集合并回到第 1 页与页首；「全部展开」清空折叠集合；没有可折叠节点时提示 Toast「当前响应没有可折叠节点」。XML / HTML Pretty 视图共用同一组按钮。
  - **XML / HTML Pretty 格式化与折叠（RES-02）**：
    - Pretty 视图（以及 Preview 的文本分支）在内容去除前导空白后以 `<` 开头时，尝试按 XML / HTML 自动格式化并语法高亮；JSON 解析优先，未检测到真实标签的普通文本回退为原始行。
    - 标签名按嵌套层级缩进并着色，属性名 / `=` / 属性值（引号字符串或未加引号值）独立着色；`<?xml ...?>` 等处理指令、`<!-- 注释 -->`、`<![CDATA[...]]>` 与 `<!DOCTYPE ...>` 保留并规范化为单行；文本节点合并空白后按所在层级缩进展示。
    - 支持自闭合 `<tag/>`；在 HTML 文档（前 2 KiB 含 `<!doctype html>` 或 `<html`）中，void 元素 `area / base / br / col / embed / hr / img / input / link / meta / param / source / track / wbr` 自动视为无子节点；HTML `<script>` / `<style>` 内部原始文本整体作为内容行保留，避免脚本中的 `<` 被误判为标签。
    - 元素折叠沿用 JSON 折叠交互：起始标签行在行号栏显示折叠箭头，折叠后隐藏元素内部子行并保留起始 / 关闭标签行与原始行号，行尾显示 `… N 行`；空元素（如 `<empty></empty>`）与自闭合 / void 元素不产生可折叠区间；折叠键为内部元素路径（如 `/user[3]`，基于起始行下标保证唯一），与 JSONPath 共用同一会话折叠集合及搜索临时展开 / 清空恢复逻辑。
  - **大响应分页预览（RES-11）**：
    - Body Pretty / Raw 的响应行超过 400 行时，内容区底部显示分页栏 `res-pager`：`分页预览 · 第 A-B 行 / 共 N 行（每页 400 行）`、当前页 / 总页数（如 `1/2`）与「上一页」「下一页」按钮（`res-page-prev` / `res-page-next`，首尾页对应按钮置灰不可点）。
    - 翻页按**可见行**分页：折叠隐藏的子行不计入页数，切换折叠后页数重新计算并自动钳制当前页；每页仍保留源码中的原始行号（第二页从 `401` 开始，不重新从 1 编号）。
    - 手动翻页时滚动位置回到页首；响应搜索会索引全部已索引行（最多 20,000 行），输入查询时临时展开全部折叠；按 Enter / 点击下一处时自动切换到匹配所在页并滚动定位到匹配视觉行。
    - 发送新请求或切换响应解码字符集时回到第 1 页；页面大小 400 行、最多索引 20,000 行，超出后分页栏仍可浏览已有索引并显示截断说明。
  - **Body Preview（RES-04）**：
    - HTML（`text/html` / `application/xhtml+xml`）：安全文本预览——跳过 `script` / `style` 内容（不执行脚本、不加载外部资源），解码常见命名/数字 HTML 实体，保留标题、段落、换行、列表项（`• `）与表格单元格间距，按纯文本排版展示（最多约 40000 字符）；顶部提示「HTML 安全预览」。
    - 图片（`image/png` / `image/jpeg` / `image/gif` / `image/webp`）：响应体保存到数据目录临时文件（`response-preview.<ext>`）后用 GPUI 图片元素按比例居中展示，显示 MIME 与字节数；其他图片格式 / SVG / PDF 给出不支持提示（不执行 SVG 脚本）。
    - 文本 / JSON / XML（或缺少 Content-Type）：按 Pretty 格式化文本展示；其他二进制 Content-Type 给出「暂不支持内嵌预览」提示，可切回 Pretty / Raw 或保存响应体。
  - **响应 Headers 原始视图（RES-05）**：`Headers` 标签内提供「列表 / 原始」切换；列表视图显示名称 + 值（重复 `Set-Cookie` 逐条展示）；原始视图显示与抓包一致的文本块：`HTTP/1.1 200 OK` 状态行 + 各 Header `Name: Value`（保留响应到达顺序与大小写，每行带行号、可滚动）。
  - 点击复制按钮将响应体写入系统剪贴板，底部提示「已复制到剪贴板」；点击保存图标弹出系统保存文件对话框，将当前响应体写入文件（JSON 默认 `response.json`，否则 `response.txt`），成功后底部提示「已保存到 文件名」，写入失败在面包屑旁提示错误。
  - **响应搜索增强（RES-19）**：响应工具栏搜索框支持实时匹配高亮（Body Pretty / Raw，含自动换行后的续行）；所有匹配以琥珀色底高亮、当前匹配为实心高亮。右侧提供「Aa」大小写敏感开关与「.*」正则模式开关（纯文本模式自动转义元字符，非法正则以红色「正则错误」提示；空匹配自动忽略）。非空查询时显示「当前/总数」结果计数与上一处 / 下一处按钮（循环跳转并将目标行滚动到视图顶部）；搜索框内按 `Enter` 跳下一处、`Shift+Enter` 跳上一处。响应换行 / 左右分栏时仍按实际显示的视觉行精确滚动到匹配所在行。清空搜索恢复无高亮完整响应。
  - **响应字符集与内容解压（RES-18）**：
    - 发送请求时默认携带 `Accept-Encoding: gzip, deflate, br, zstd`（手动设置的 Accept-Encoding 不会被覆盖）；关闭 reqwest 自动解压，由传输层手动解压并记录编码前后的字节数。支持 `gzip` / `x-gzip`、`deflate`（zlib 封装与裸 deflate 回退）、`br`、`zstd`；任何阶段均受 20 MB 上限约束，解压输出超限截断并标记「已截断」。
    - 底部信息条显示 `GZIP · 71 B → 3.71 KB` 等压缩 / 解压尺寸胶囊（多编码以 `+` 连接，如 `GZIP+BR`）；Headers 信息行追加 `· GZIP 传输 71 B → 解压 3.71 KB`，并保留原始 `Content-Encoding` / `Content-Length` 响应头。
    - 不支持的编码（如 `compress`）或损坏压缩流回退为原始字节，显示「解压失败 · 回退原始字节」警告并在 Body 备注原因。
    - 默认按 `Content-Type` 的 charset、BOM、UTF-8 依次解码（支持 GBK / GB18030 等）；底部可点击的「解码 · 自动 · GBK」胶囊打开「响应解码字符集」弹窗，可手动切换 自动 / UTF-8 / GBK / GB2312 / GB18030 / Big5 / Shift_JIS / Latin-1（Windows-1252）并即时重新解码当前响应；再次发送请求后恢复自动。
    - 手动编码与字节不匹配时使用替换字符并显示琥珀色警告胶囊「解码含非法字节 · 已回退」与 Body 备注，原始字节仍保留供 Hex 视图查看。
  - **请求 / 响应快照（RES-16）**：
    - 发送成功后响应工具栏提供相机图标（`res-snapshot`）：「保存当前请求与响应快照」记录完整请求配置（URL / 参数 / Headers / Body / 授权 / 脚本 / 超时 / 重定向）与当时响应的解码结果（状态码与文字、HTTP 版本、响应头、解码后响应体、耗时、字节大小、压缩编码与传输大小、字符集与解码错误标记）；底部提示「已保存请求/响应快照」，图层图标高亮。
    - 请求工具栏图层图标（`res-snapshots`，`Layers`）打开「请求 / 响应快照」弹窗：左侧列表按最新在前显示快照（方法徽章、名称、`方法 URL`、状态 / 大小 / 时间及响应体前 30 字符摘要，便于区分同名快照），点击切换右侧详情；每行垃圾桶按钮经统一确认弹窗删除单个快照；右上角 ×、底部关闭、点击遮罩或 `Esc` 退出；底部「清空快照」经确认后移除全部。
    - 右侧详情展示请求名称 / 方法 / URL / 保存时间、请求 Headers 与请求体（预览最多 4000 字符）、响应状态胶囊 / 耗时 / 大小 / 字符集（以及压缩前后大小与非法字节警告）、响应 Headers 与响应体（预览最多 12000 字符），滚动区域 `snapshot-detail-scroll`。
    - 快照持久化到 `state.json`（`snapshots`，最多保留 20 个，最新在前；请求 Auth 凭据随状态文件静态加密）；单个快照响应体最多保存前 120000 字符并标记 `body_clipped` 与完整字节数。快照仅本地保存，不进入 WebDAV 同步快照与 `.apilogue` 数据包。
  - **响应对比（RES-20）**：
    - 响应工具栏新增对比图标（`res-compare`，`Diff`）打开「响应对比」弹窗（960×640）；快照弹窗底部也提供「响应对比」按钮。对比对象可选「当前响应」与任意已保存快照（下拉选择器 `compare-pick-left` / `compare-pick-right` 与交换按钮 `compare-swap`），默认优先对比最新两个快照；仅有 1 个快照时自动对比当前响应与快照。
    - 选择器打开源选择列表（`compare-picker-scroll`，含当前响应与所有快照的状态、大小、时间、响应体摘要）；`Esc` 在选源页返回对比页、在对比页关闭弹窗。
    - **JSON 字段级 diff**：递归对比对象 / 数组生成 JSONPath 风格路径（`$.user.name`、`$.items[2]`、特殊 key 用 `["a.b"]`）；仅列出新增（绿色 `+`）、删除（红色 `-`）、修改（琥珀色 `~`）的字段及其基准值 / 对比值；摘要胶囊显示新增 / 删除 / 修改数量与总差异数，相同字段不显示；完全一致时显示「未发现差异」。
    - **非 JSON 回退**：任一响应体不是合法 JSON 时自动切换为文本行对比（LCS，最多 300 行），以 `第 N 行（文本）` 显示新增 / 删除行，并在顶部显示说明。
    - 单个值与文本行预览最多 320 字符，输入响应体超过 200000 字符时仅对比前 200000 字符并提示；最多渲染前 400 处差异（其余提示总数）。
  - **JSONPath / 字段提取（RES-21）**：
    - Pretty JSON 响应视图的每行（根对象 / 数组、嵌套对象 / 数组、原始值与闭合括号）附带 JSONPath、字段值与格式化片段元数据；在响应正文行上**右键**弹出「JSON 字段提取」菜单（`response-field-menu-panel`，锚定光标并自动钳制在窗口内），顶部显示当前 `$.path`。
    - 三个一键复制动作：
      - **复制 JSONPath**（`resp-ctx-copy-path`）：如 `$.user.name`、`$.items[2]`；非标识符 key 自动转义为 `["a.b"]`；
      - **复制字段值**（`resp-ctx-copy-value`）：字符串复制未加引号的原文（如 `林知夏`），数字 / 布尔 / null 原样复制，对象 / 数组复制格式化 JSON；
      - **复制格式化片段**（`resp-ctx-copy-fragment`）：复制带缩进的 Pretty JSON 文本（对象 / 数组为整个子树）。
    - 点击菜单外遮罩、按 `Esc` 关闭；复制成功后底部状态条显示「已复制 JSONPath / 已复制字段值 / 已复制格式化片段」；Raw / Hex / 非 JSON（Pretty 回退文本）行不提供该菜单。
  - 网络失败/超时/非法 URL 显示可读错误。
- **请求历史与本地持久化**：
  - 每次发送都会记录到左侧「历史」（最新在前，最多 50 条，含方法 / URL / 状态码 / 耗时 / 时间，以及**请求快照**：Headers、Body（含类型 / 表单字段 / 二进制路径）、授权、脚本、超时与重定向设置）。
  - 历史列表顶部可按方法 / URL / 状态码 / 时间 / 成功失败关键字实时搜索；点击条目恢复**完整请求快照**到编辑器（旧状态文件里没有快照的历史条目退化为仅恢复方法 + URL）；每行保存图标将历史条目另存为新请求（名称为 `METHOD 路径末段 / 主机`）并打开其标签页；垃圾桶删除单条；标题「清空」经统一确认弹窗确认后清空全部。
  - **敏感信息默认脱敏（SEC-11）**：历史列表中的 URL 与集合运行器 Console 的请求 URL 会遮蔽 `scheme://user:pass@host` 的密码与敏感 Query 参数值（`token / access_token / refresh_token / id_token / api_key / apikey / key / secret / client_secret / password / passwd / pwd / authorization / auth / session / sid / jwt / signature / sig` → `***`，保留参数名与顺序；原始 URL 仍用于恢复 / 重发与编辑）；Secret 变量在表格、快速查看器与补全候选中默认掩码（可临时显示）。复制为 cURL 且命令包含凭据（Basic `-u`、授权头 / Cookie / API Key 头或敏感 Query 参数）时 Toast 提示「已复制 cURL 命令（含凭据，请注意分享安全）」；导出 Postman 集合时若包含字面量凭据（非 `{{变量}}` 的 Auth Token/密码/API Key、启用的 Secret 变量值、敏感 Header/Query）在成功反馈与 Toast 中追加「包含凭据，请注意文件安全」提醒；`.apilogue` 数据包包含凭据开关显示红色警告条。脚本 Console 原文不由宿主自动脱敏（脚本应避免输出 Secret）。
  - 集合与请求、打开标签与当前激活请求、主题、方法、URL（含 Query Params）、Headers、Body、授权配置、超时/重定向设置、环境与变量（含当前激活环境）、全局变量、历史（含请求快照）、回收站、请求/响应快照、Cookie Jar 持久 Cookie 与自动开关、WebDAV 连接配置自动保存到本地 `state.json`（Windows 默认 `%APPDATA%\Apilogue\state.json`，可用 `APILOGUE_DATA_DIR` 指定目录），写入采用临时文件 + `fsync` + 原子重命名；集合 / 文件夹折叠状态、侧栏宽度与侧栏标签另存于同目录 `layout.json`（与请求编辑解耦，不影响未保存保护），未保存编辑的草稿保存于 `draft.json`；损坏的状态 / 布局 / 草稿文件会被忽略而不是阻止启动。
- 开发演示：用 `APILOGUE_BASE_URL` 可临时覆盖 `{{base_url}}`，例如指向本机测试服务：

```powershell
$env:APILOGUE_BASE_URL = "http://127.0.0.1:8787"
cargo run -p apilogue-app
```

- 默认的 `https://api.apilogue.dev` 是设计稿里的示例域名，若未修改 URL 直接发送会得到真实的连接失败提示（这是预期行为）。

### 关于 Apilogue（UX-16）

- 入口：设置侧栏「关于 Apilogue」（`nav-about`，高亮当前页）或 `APILOGUE_START=about` 直达关于页（`screens/about.rs`，使用共享 `settings_page` 侧栏与 `page_head`，主区 `about-scroll` 可纵向滚动）。
- **版本与构建信息**：左侧 hero 卡显示图标、`Apilogue`、`v0.6.2` 与「本地优先 · 离线可用」，并以中性胶囊显示构建号 / commit / 分支 / 构建时间；右侧构建信息卡逐行列出 `版本号`、`构建号 #N`、`Commit`、`分支`、`构建时间（UTC）`、`运行平台（OS / ARCH / 位数）` 与技术栈。构建元数据由 `build.rs` 在编译时读取 `git rev-parse --short HEAD`、`--abbrev-ref HEAD`、`rev-list --count HEAD` 与当前 Unix 时间，注入 `APILOGUE_GIT_COMMIT` / `APILOGUE_GIT_BRANCH` / `APILOGUE_BUILD_NUMBER` / `APILOGUE_BUILT_AT`（git 不可用时回退 `unknown` / `0`）；`.git/HEAD` 与 refs 路径变化触发重新运行构建脚本。
- **更新通道**：稳定版 / 测试版 / 夜间版 chips（`about-channel-{id}`），当前选中为 `accent_soft` + Check；点击调用 `set_update_channel` 持久化到 `state.json` 的 `update_channel`（默认 `stable`，未知值回退稳定版）并 Toast「更新通道已切换为…」；「检查更新」（`about-check-update`）打开现有在线更新弹窗（当前为手动检查入口演示，不执行后台下载 / 自动更新）。
- **崩溃捕获与诊断（DATA-08）**：`main.rs` 启动时安装全局 panic hook，捕获到未处理 panic 时把消息、位置（文件:行:列）、完整 `Backtrace` 与时间戳写入数据目录的 `crash.log`，并写入 `crash.pending` 标记；下次启动读取标记并弹出错误 Toast「检测到上次运行异常退出，已写入崩溃日志（草稿已恢复）」后移除标记（`crash.log` 保留）。关于页右侧「崩溃与诊断」卡显示当前 `crash.log` 状态（存在字节数 / 暂无）与完整路径，并提供「导出诊断报告」（`about-export-diagnostics`）保存 `apilogue-diagnostics.txt`：包含生成时间、版本 / 构建号 / commit / 分支、平台、数据目录、崩溃日志路径与全文，明确不包含令牌 / 密码 / Cookie 值 / 请求体。限制：仅文本日志与 Rust 回溯，不生成 minidump / 不自动上传。
- **开源许可与本地数据**：列出主要第三方组件许可摘要（gpui / gpui-kit、reqwest / hyper / tokio、rquickjs / QuickJS、serde 系列、flate2 / brotli / zstd、ring、time / regex / url / base64、encoding_rs）；本地数据卡以等宽自动换行路径显示当前 `data_dir` 并说明 `state.json`、`draft.json` 与 `layout.json` 的作用；页面同时注明 Apilogue 项目自身 License 尚未在仓库中声明。

### 回收站（COL-12）

- **软删除**：在集合树中删除请求、文件夹（连同子树与所属请求）或集合（连同文件夹与请求）时，先弹出统一二次确认弹窗，确认后才把完整快照移入回收站（`AppStateData.trash`，最新在前，最多保留 50 项），同时沿用原有的标签关闭 / 相邻标签切换 / 编辑器草稿行为。
- **入口**：侧栏集合标题行的垃圾桶图标（`trash-open`），有已删除条目时显示琥珀色图标与数量角标；点击打开「回收站」模态框（宽 680px，点击遮罩、右上角 `×` 或 `关闭` 退出）。
- **列表**：每条显示类型图标（请求 / 文件夹 / 集合）、名称、类型胶囊、来源路径（`集合 / 文件夹`）或集合内请求与文件夹数量、删除时间；行内提供「恢复」与「永久删除」按钮，底部提供「清空回收站」。
- **恢复规则**：
  - 请求：放回原集合；原文件夹已不存在时回退到集合根目录，并自动展开目标集合与文件夹；原集合已不存在时提示失败并保留该条目。
  - 文件夹：恢复整个文件夹子树与其中全部请求；原父文件夹已不存在时回退到集合根目录；自动展开目标集合与父级链。
  - 集合：恢复完整集合快照（文件夹、请求、变量、授权、脚本、描述、收藏）；若集合 ID 已被占用则重新生成 ID。
  - 成功 / 失败结果在模态框顶部以绿色 / 红色反馈条显示。
- **永久删除 / 清空**：点击行内「永久删除」或底部「清空回收站」先弹出统一确认弹窗，确认后才从回收站彻底移除并写盘，不可恢复。
- **持久化与安全**：回收站保存在 `state.json`，重启后保留；随状态文件一起对 Auth 凭据、集合授权与 Secret 集合变量做静态加密（`enc:v1:`），不进入 WebDAV 同步快照与 `.apilogue` 数据包。

### 统一确认弹窗（UX-11）

- 所有破坏性 / 清空操作共用同一套危险操作确认弹窗（`screens/confirm.rs::confirm_modal`）：
  - 删除请求 / 文件夹 / 集合（移入回收站，提示名称与影响数量 / 范围）；
  - 回收站内永久删除单条、清空回收站；
  - 删除单个快照、清空全部快照；
  - 清空全部请求历史（含请求快照）；
  - 删除环境（提示环境名称与变量数量，确认后永久删除并切换到相邻环境）。
- 弹窗（`confirm-backdrop` / 面板宽 460）显示红色警告图标、「此操作需要确认」、操作标题与具体影响说明；底部提供「取消」（`confirm-cancel`）与危险操作按钮（`confirm-accept`，显示对应动作文案，如「移入回收站 / 永久删除 / 清空回收站 / 删除快照 / 清空快照 / 清空历史」）。
- 点击遮罩、右上角 `Esc` 或「取消」关闭弹窗且不执行任何操作；点击确认后立即执行并关闭，保留底层弹窗（如回收站、快照弹窗）继续展示结果反馈。弹窗打开期间工作区快捷键被屏蔽。

### Toast 通知（UX-11）

- 应用右上角（`.absolute().top(56px).right(18px)`，宽 360px，最多保留最新 4 条）展示轻量 Toast 通知：
  - 成功（绿色 Check 描边）/ 信息（强调色 Info）/ 错误（红色 Alert），圆角面板 + 图标 + 文案 + 关闭 `×`；
  - 点击 Toast 立即关闭；成功 / 信息 Toast **2.8 秒**自动消失，错误 Toast **5 秒**自动消失（`toast_lifetime_ms`）；
  - 通知仅当前会话保存，不写入 `state.json`；叠加在模态弹窗之上显示。
- 已接入的动作反馈：保存当前请求 / 工作区（`Ctrl+S` 与工具栏保存按钮）、复制为 cURL、复制响应体 / 原始响应头 / JSON 提取字段、收藏置顶与取消收藏、跨集合替换成功 / 空查询 / 无匹配错误、保存请求 / 响应快照、导出 Postman 集合、导出配置数据包 `.apilogue`、导出运行器 JSON / HTML / JUnit 报告（成功与失败均提示），以及确认弹窗执行后的删除 / 移入回收站 / 清空操作。

### 原型可交互导航

| 操作 | 效果 |
|---|---|
| 标题栏 `Apilogue` Logo | 返回「01 请求工作区」 |
| 左侧「集合 / 环境」分段 | 切换「01 请求工作区」↔「02 环境与变量」 |
| 集合树行内 `+` / 铅笔 / 垃圾桶 | 新增请求 / 内联重命名 / 删除（集合或请求） |
| 请求行复制图标 / 集合标题终端图标 / 剪贴板图标 | 复制请求 / 打开「导入 / 粘贴请求」弹窗 / 从剪贴板智能粘贴新建请求（IO-17） |
| 集合标题上传图标 | 打开「导入与迁移」页（Postman Collection v2.0 / v2.1 真实导入） |
| 集合标题 ▶ 图标 | 打开「集合运行器」页（真实顺序运行、脚本、断言与 Console） |
| 请求工具栏「复制为 cURL」 | 复制当前请求的 cURL 命令到剪贴板 |
| 环境侧栏 `+` / 铅笔 / 复制 / 垃圾桶 | 新建 / 重命名 / 复制 / 删除环境 |
| 标签栏 `+` | 在当前集合新建请求并打开标签 |
| 响应区「测试 3/3」标签或底部测试条 | 打开「04 集合运行器与测试」 |
| 运行器标签「创建用户」 | 返回工作区 |
| 侧栏底部「WebDAV 已同步」卡片 / 标题栏设置图标 | 打开「03 WebDAV 同步设置」 |
| 设置侧栏「外观与语言」 | 打开「07 外观与语言」 |
| 设置侧栏「关于 Apilogue」 | 打开「关于」页（版本 / 构建号 / commit / 更新通道 / 开源许可，UX-16） |
| 主题卡片「深邃午夜 / 晨光白」 | **实时切换深色 / 亮色主题**（全局生效） |
| 状态栏版本号 `v0.6.2` | 打开「06 在线更新弹窗」（点关闭 / 跳过 / 取消返回） |

### 开发调试开关

启动时可通过环境变量直达指定界面或主题（仅静态原型阶段使用）：

```powershell
$env:APILOGUE_START  = "workspace|env|runner|import|webdav|appearance|about|update"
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
| 04 | 集合运行器与测试 | 深色 | 真实集合运行：集合选择 / 迭代 / 开始停止、实时队列与进度、结果明细与断言失败原因、Console |
| 05 | 导入与迁移 | 亮色 | Postman Collection v2.0 / v2.1 真实读取、解析预览、兼容性报告与集合/变量/脚本导入 |
| 06 | 在线更新弹窗 | 深色 | 版本说明、签名校验、下载进度、默认检查提示 |
| 07 | 外观与语言 | 深色 | 主题卡片、实时预览、显示与语言、主题 Token、后续主题计划 |

全部界面支持深色 / 亮色两套主题（见 `docs/design/DESIGN.md` §3.5）。

## 工程结构

```
apilogue/
├─ crates/apilogue-core/        # 无 UI / 无网络的核心层
│  └─ src/{lib,model,template,query,curl,postman,postman_env,openapi,runner_data,dotenv}.rs # 请求模型、{{变量}}/动态变量替换、Query 解析/构造、cURL 解析/导出、Postman v2.1 解析与导出（含集合级脚本/授权/变量）、Postman Environment 导入导出、OpenAPI 3.x / Swagger 2.0（YAML/JSON）解析（openapi.rs，serde_yaml）、CSV/JSON 运行数据文件解析、.env 解析导出、multipart/urlencoded/binary 请求体构建、请求准备与校验、演示数据（78 个单测；CSV/JSON 运行数据文件支持 UTF-8 / GBK）
├─ crates/apilogue-http/        # HTTP 传输层（reqwest blocking）
│  └─ src/lib.rs                # 发送、超时、逐跳重定向与 RedirectHop / 重定向安全提示、代理解析（自定义/HTTP(S)_PROXY/ALL_PROXY/NO_PROXY/代理 Basic 认证）、响应头/首字节/下载耗时/大小测量、手动解压 gzip/deflate/br/zstd 与 20 MB 上限、压缩前后字节统计/失败回退、手动字符集重解码、二进制检测、错误分类、charset 解码、响应解析（20 个单测）
├─ crates/apilogue-storage/     # 本地持久化（状态文件、原子写入、凭据加密、历史、环境、集合/请求、WebDAV 配置、.apilogue 数据包）
│  ├─ src/lib.rs                # 数据目录、load/save、损坏回退、schema 版本、加密集成、响应视图设置、草稿读写、收藏标记、回收站条目、布局文件读写、请求/响应快照（18 个单测）
│  ├─ src/diagnostics.rs        # 崩溃报告 crash.log / crash.pending 标记与一次性启动提示（1 个单测）
│  ├─ src/secrets.rs            # 凭据静态加密（Windows DPAPI / 其他平台 AES-256-GCM + credentials.key，enc:v1: 标记）
│  └─ src/bundle.rs             # CollectionData/FolderData 数据包：.apilogue 导出/凭据剔除/校验/合并/覆盖/副本（6 个单测）
├─ crates/apilogue-sync/        # WebDAV 同步核心（reqwest blocking + sha2）
│  └─ src/lib.rs                # PROPFIND/MKCOL/PUT/GET、manifest+SHA-256、上传/下载/双向同步（8 个单测，内置 Mock WebDAV）
├─ crates/apilogue-script/      # JavaScript 脚本沙箱（rquickjs 0.15 / QuickJS）
│  ├─ src/lib.rs                # run_script / run_script_with_options、异步 job/定时器驱动、超时中断、pm.sendRequest（Cookie Jar / 超时）与摘要原生桥、iterationData、collectionVariables、结果收集（含 skipped / 行号定位）、`pm.execution` 流程指令、脚本兼容性扫描（33 个单测）
│  └─ src/prelude.js            # pm / pm.execution 流程指令 / expect / console / 定时器 / btoa·atob / require 内置模块（crypto-js·lodash·moment·uuid·cheerio·xml2js·ajv·tv4）/ Postman 旧语法（postman.*、tests[]、responseBody）
├─ crates/apilogue-app/         # GPUI 桌面应用
│  ├─ build.rs                  # 扫描 themes/*.json 生成主题注册表（新增主题只加 JSON）
│  ├─ themes/midnight.json      # 深邃午夜（默认，深色）
│  ├─ themes/daylight.json      # 晨光白（亮色）
│  └─ src/
│     ├─ main.rs                # 入口：1568×968 无边框窗口
│     ├─ app.rs                 # 状态机（View）、请求发送、标题栏、状态栏、弹窗宿主
│     ├─ theme.rs               # 主题注册表 / Token 解析
│     ├─ ui.rs                  # 共享 UI 原语（按钮、标签、方法徽章、卡片…）
│     ├─ icons.rs               # 内联 SVG 图标（与设计稿一致）
│     ├─ script_snippets.rs     # Script 代码片段库（11 个片段枚举、合并逻辑与单测）
│     ├─ screens/               # 7 个页面 + 共用设置侧栏 + about.rs（关于页：构建信息 / 更新通道 / 开源许可）
│     └─ (app.rs 内含授权注入 / Headers 解析 / 集合种子数据 / cURL 辅助 / 运行报告 / 历史辅助 / .env 合并 / 脚本层级拼接 / 文件夹链与导入路径 / 集合导出映射 / 文件名清洗 / 数据包摘要 / 全局搜索排序与脱敏 / 运行器 HTML 与 JUnit 报告 / 运行器间隔解析 / 原始 Headers、HTML 安全预览与 Hex dump 、响应搜索辅助、响应视图设置归一化与侧栏宽度钳制、草稿恢复、收藏排序、集合树筛选、回收站恢复、全局搜索选中索引循环、请求/响应快照构建与大响应裁剪、响应 JSON 字段级对比、JSONPath 路径构造与特殊 key 转义、跨集合查找匹配与字面量替换 / 大小写处理、正则查找替换（捕获组 / 无效正则 / 零长度忽略）、工作区快捷键映射、Pretty JSON 折叠隐藏行计算、XML/HTML 格式化与元素折叠、大响应分页窗口与原始行号映射、Toast 通知延迟映射、Path Variables 模板解析与编码替换、Cookie Jar 匹配 / 手动 Cookie 头合并、Set-Cookie 捕获与表单域名校验、代码片段请求构建（变量 / 路径变量 / 授权 / 请求体解析）、脚本 Cookie Jar 选项与运行器预脚本 Cookie 联动、脚本代码片段合并、请求描述草稿恢复、变量循环引用警告、环境 / 全局变量快速查看器变量计数与 Secret 掩码、环境批量编辑文本解析与合并（元数据 / Secret 掩码保留）、未使用变量扫描与传递依赖展开、变量补全触发检测与过滤、作用域优先级解析与覆盖来源、最终请求预览文本格式化、脚本超时 / 内存解析与 Runner 脚本错误识别、Runner 流程控制解析（线性推进 / 名称或 id 跳转 / 停止 / 未知目标）与跳过结果报告、RUN-04 运行选项（保存响应截断与 JSON/HTML/JUnit 报告输出、环境/全局/集合变量基线恢复）、Postman 集合脚本兼容性收集（集合级 + 请求级 Pre-request / Tests、未兼容模块与 API 警告）、运行器重试解析与 should_retry 判定、敏感 URL 脱敏与 cURL/集合凭据提醒检测、Runner local 变量隔离（模板替换与 Tests 读取、不写入环境变量）、关于页更新通道往返与构建元数据常量、诊断报告构建（含与不含崩溃日志）、智能粘贴请求构建（cURL / HTTP 报文 / URL）、导出脱敏（集合 Auth / 敏感 Headers / 敏感 Query / 变量掩码与模板保留、Postman Environment 与 .env 文本构建）、WebDAV 已打开标签差异检测（远端更新 / 删除、活动标签排除、名称预览）、WebDAV 首次同步向导触发条件与合并策略等 81 个单元测试；core 103 + http 20 含请求网络设置传递、最大重定向限制、重定向安全提示/危险协议拒绝与代理自动配置解析)
├─ scripts/shot.ps1             # 启动指定界面并抓图（Windows）
└─ docs/                        # 需求、设计规范、设计稿源文件与导出图
```

## 当前范围说明

- 已实现：7 个页面的静态布局与视觉、页面导航、深/亮主题实时切换（含持久化）、更新弹窗开关；**集合树与多标签页**（示例集合、集合/请求/嵌套文件夹增删改、展开折叠、**拖拽排序与跨文件夹/集合同步移动**、**集合/文件夹/请求右键菜单（含收藏置顶）**、**集合 / 文件夹 / 请求收藏置顶与星标**、**集合树快速筛选（名称 / 方法 / URL）**、标签打开/切换/关闭、**未保存保护（保存 / 不保存 / 取消弹窗）与自动草稿恢复**、**未保存标签圆点与标签溢出菜单**、**删除请求 / 文件夹 / 集合时移入回收站（可恢复、永久删除、清空，持久化并加密凭据）**、**集合 / 文件夹折叠状态、侧栏宽度拖拽（260–420px）与侧栏标签持久化到 `layout.json`**、每个请求独立配置、集合/文件夹/标签持久化）；**主工作区真实请求链路**（URL / Path Variables 路径变量与 Query Params 表格 / Headers / 请求体类型（无 / raw / form-data 文本与文件 / x-www-form-urlencoded / binary 文件）/ 授权 / 请求设置编辑、方法切换、变量替换与未定义变量警告、发送/加载/成功/错误状态、真实响应头/耗时/大小/版本、charset 解码、响应 Body/Headers/Cookies 与 Pretty/Raw 切换、复制响应体、JSON 高亮与滚动）；**环境与变量管理**（多环境新建 / 复制 / 重命名 / 删除 / 切换、全局变量编辑、变量增删改、启用/Secret、掩码切换、实时预览与引用统计、**顶部环境快速切换器与当前变量值查看器（ENV-09：环境列表实时切换、启用/总数、Secret 默认掩码与本次显示切换、管理环境入口）**、**全局变量快速查看与独立编辑入口（ENV-13：环境变量 / 全局变量作用域标签、全局变量计数与列表、编辑全局变量直达全局作用域）**、**未使用变量检测与批量清理（ENV-14：全集合请求/脚本/生效授权扫描、变量值传递依赖、行内「未使用」标记、清理确认与反馈）**、**变量表文本批量编辑（ENV-03：`KEY=VALUE` 行解析、元数据保留、Secret 掩码保留、行号错误提示）**、**请求变量高亮与悬停查看（ENV-07 / ENV-16：URL 栏下变量提示条、已定义/未定义/Secret 胶囊、悬停来源与当前值、切换环境即时刷新）**、**变量自动补全（ENV-06：输入 `{{` 弹出作用域变量与动态变量列表，↑↓ / Enter / 点击插入，Esc / 点击外部关闭）**、**作用域解析预览（ENV-11：输入变量名查看最终命中的 Environment / Collection / Global / Dynamic 作用域、当前值与覆盖来源）**、**最终请求预览（REQ-21：变量 / 路径变量 / 授权 / Cookie Jar 应用后的 URL、Headers、Body 与警告，不发送请求，可复制预览）**、**请求设置扩展（REQ-16：最大重定向 1–50、TLS 证书校验开关、HTTP 代理、HTTP 版本自动/1.1/2）**、**脚本运行约束（SCR-16：全局启用开关、可配单脚本超时 50–600000 ms、QuickJS 内存上限 0–4096 MB、Runner 脚本错误停止策略）**、`.env` 与 Postman Environment 导入导出、`{{$guid}}` 等动态变量，驱动请求变量解析）；**cURL 导入 / 导出与请求复制**（弹窗粘贴解析、复制为 cURL、复制请求副本）；**代码片段生成（REQ-20）**（工具栏「生成代码」弹窗，Rust reqwest / JS fetch·axios / Python requests / Go net/http / Java OkHttp 六种代码片段；解析变量、路径变量、Headers 模板与授权，支持 raw / form-data 文件 / urlencoded / binary 请求体与超时 / 重定向设置，警告未定义变量，一键复制代码并 Toast 反馈）；**Postman Collection v2.0 / v2.1 与 OpenAPI 3.x / Swagger 2.0 导入**（来源标签切换、文件读取与预览、兼容性报告、请求体/认证/参数变量/集合变量/脚本映射、新集合与集合变量/授权写入；OpenAPI 支持 YAML/JSON、servers→`base_url`、tags→文件夹、`$ref`/allOf/oneOf、JSON/form-data/urlencoded 请求体、状态码测试生成与 Bearer / Basic / API Key 安全方案映射）；**Postman Collection 导出**（本地集合导出为标准 v2.1 JSON，导入迁移页点击下载）；**配置数据包 `.apilogue`**（全量备份导出：默认剔除凭据与 Secret、可选历史与明文凭据；导入前校验与预览，支持合并 / 覆盖 / 另存为副本，覆盖含主题与 WebDAV 配置）；**脚本执行与断言**（`apilogue-script` QuickJS 沙箱：Pre-request 变量改写与中止、Tests 断言、Console、`pm.sendRequest` 回调/Promise、**`pm.sendRequest` 复用 Cookie Jar 与超时配置（SCR-19）**、`pm.cookies` 读取响应 Cookie（SCR-09）、异步 await/定时器、`require()` 内置 crypto-js/lodash/moment/uuid 与 `btoa/atob`、Postman 旧语法 `postman.*`/`tests[]`/`responseBody`、集合 → 文件夹链 → 请求脚本继承与集合/文件夹脚本弹窗、5s 超时、响应「测试」标签与底部测试条）；**脚本代码片段库（SCR-11）**（Script 标签右侧 11 个 Pre-request / Tests 片段一键插入对应编辑器，空行分隔、自动聚焦、标记未保存写入草稿并显示最近插入提示）；**请求体格式化与压缩（REQ-27 / REQ-07）**（工具栏「格式化」自动识别 JSON / XML 并保留键序与词法，JSON「压缩」显示字符数变化；语法错误不改原文，在编辑区反馈条与 Toast 中显示第 X 行第 Y 列及原因）；**请求描述（REQ-17）**（「描述」标签左右分栏 Markdown 编辑器与实时预览，支持标题 / 列表 / 引用 / 围栏代码块 / 分隔线 / 粗体 / 斜体 / 行内代码 / 链接，描述随请求、草稿、历史、数据包与 WebDAV 同步）；**集合运行器**（集合选择、1–50 次迭代或 CSV/JSON 数据文件每行一次迭代（UTF-8 / GBK / GB18030）、`pm.iterationData` 与 `{{列名}}`、请求间隔 0–60000 ms、开始 / 暂停 / 继续 / 停止、上次集合 / 迭代 / 数据文件 / 间隔配置持久化、实时队列与进度、结果明细、断言统计、Console、脚本变量改写持久化、导出 JSON / HTML / JUnit XML 报告）；**WebDAV 同步核心**（连接配置、连接测试、上传 / 下载 / 双向同步、manifest + SHA-256 校验、状态与日志、集合同步）；**请求历史**（请求快照记录 / 搜索 / 完整恢复 / 另存为请求 / 单条删除 / 清空）、**全局搜索与命令面板**（标题栏点击 / Ctrl+K，搜索请求 / 文件夹路径 / URL / 方法 / 环境 / 变量名 / 内置命令，↑↓ 选择 / Enter 打开选中项 / Esc 关闭并自动滚动，Secret 值不参与搜索，结果序号 / 总数展示）、**响应增强**（Body 搜索过滤、保存响应体到文件、Body Preview 安全预览 HTML / 图片 / 文本、Hex 十六进制视图、Headers 列表 / 原始视图与复制原始响应头、重定向历史、Header / Body / 总计大小分解与首字节 / 下载耗时、流式读取 20 MB 解压上限、手动解压 gzip/deflate/br/zstd 与压缩前后大小、手动切换解码字符集（自动 / UTF-8 / GBK / GB18030 / Big5 / Shift_JIS / Latin-1）、解码失败回退提示与二进制响应检测）、**请求 / 响应快照（RES-16）**（响应工具栏相机图标保存当前请求与响应快照，快照弹窗分栏查看请求/响应详情、切换/删除/清空，快照持久化到 `state.json` 并加密请求凭据）、**响应对比（RES-20）**（对比当前响应与快照或两个快照，JSON 字段级新增/删除/修改 diff 与 JSONPath 路径、摘要计数、左右源切换/交换，非 JSON 回退文本行对比）、**JSONPath / 字段提取（RES-21）**（Pretty JSON 响应行右键弹出字段提取菜单，一键复制 JSONPath、字段值或格式化片段，底部状态条提示复制结果）、**Pretty JSON 折叠（RES-02）**（非空对象 / 数组起始行 gutter 折叠箭头，按 JSONPath 折叠隐藏子行并显示 `… N 行` 提示，嵌套折叠独立保留，搜索时临时展开、清空恢复，新请求清空，工具栏「全部折叠 / 全部展开」批量操作）、**XML / HTML Pretty 格式化与折叠（RES-02）**（标签缩进与语法高亮、处理指令 / 注释 / CDATA / DOCTYPE、HTML void 元素与 script / style 原文保护，元素起始标签 gutter 折叠与 `… N 行` 提示）、**大响应分页预览（RES-11）**（Body / Raw 每页 400 行，保留原始行号，上一页 / 下一页与页码范围栏，折叠后按可见行重新分页，搜索命中自动切换页并滚动定位；最多索引 20,000 行）、**跨集合查找与替换（COL-14）**（`Ctrl+Shift+F` 或命令面板打开弹窗，按集合 / 文件夹 / 请求名称、URL、Headers、Body、脚本与变量实时预览匹配，支持区分大小写、`.* 正则` 模式与 `$1` / `${name}` 捕获组替换、非法正则提示与 Toast 反馈，并刷新编辑器与本地配置）、**自动 Cookie Jar 与 Cookie 管理器（REQ-15）**（响应 Set-Cookie 与重定向各跳自动捕获、按域名 / 路径 / Secure / 过期匹配合并 Cookie 请求头、会话 Cookie 仅内存 / 持久 Cookie 加密写入 `state.json`、手动 Cookie 头同名优先、Cookie 管理器列表 / 筛选 / 显示隐藏值 / 添加编辑删除 / 清除会话 / 清空全部确认 / 自动开关，单次发送与集合运行器共用）、**工作区快捷键（UX-05）**（`Ctrl+Enter` 发送、`Ctrl+S` 保存并清草稿、`Ctrl+N` 新建请求；弹窗 / 浮层打开时屏蔽；状态栏显示快捷键提示）、**统一二次确认弹窗（UX-11）**（删除请求 / 文件夹 / 集合、删除环境、永久删除 / 清空回收站、删除 / 清空快照、清空历史前统一确认，Esc / 遮罩 / 取消可退出）、**统一 Toast 通知（UX-11）**（右上角成功 / 信息 / 错误 Toast，点击关闭，成功 / 信息 2.8s、错误 5s 自动消失，最多 4 条，覆盖保存 / 复制 / 收藏 / 查找替换 / 快照 / 导出 / 删除确认等反馈）、**响应视图设置**（自动换行 / 字号 11–14px / Pretty 缩进 2 或 4 空格，持久化到 `state.json`）、**请求 / 响应上下或左右分栏切换与可拖拽分隔条**、**工作区布局持久化（折叠状态 / 侧栏宽度拖拽 260–420px / 侧栏标签写入 `layout.json`，不干扰未保存草稿）**、**回收站（软删除请求 / 文件夹 / 集合，支持恢复、永久删除与清空，随 `state.json` 持久化）**、**凭据静态加密**（WebDAV 密码 / Auth 凭据 / Secret 变量在 `state.json` 中以 Windows DPAPI（其他平台 AES-256-GCM）加密为 `enc:v1:` 密文，加载时透明解密，旧明文自动迁移）与**本地持久化**（原子写入、损坏回退）。
- 尚未实现（后续迭代）：`require()` 兼容模块的剩余部分（CryptoJS.AES / TripleDES 与更多 npm 模块）、真实浏览器级 HTML 渲染 / PDF 预览、基于 DNS/TCP/TLS 分段的网络时间线（当前仅提供首字节与下载粗粒度耗时）、响应视图设置中的行高/字体族自定义与按内容类型自动切换查看模式、数据包加密 / 按项勾选增量导入 / ZIP 格式、主密码保护与系统 keyring 多平台适配（当前凭据加密已接入 Windows DPAPI / AES-256-GCM）、OpenAPI GraphQL 请求体与外部 `$ref`、XML / HTML 完整标准解析（当前为轻量词法格式化，省略闭合标签的 HTML 缩进较保守）、cURL / Postman 导出保留 `:name` 路径占位符原文（不嵌入已填路径变量值）、主请求与脚本辅助请求重定向链中段 Set-Cookie 在下一跳立即生效、请求编辑器专用撤销 / 重做历史与 Tab 缩进快捷键（REQ-27 其余部分）、Postman 请求级 `description` 与请求描述的互相映射、Markdown 预览的表格 / 任务列表 / 嵌套强调扩展语法、在线更新逻辑等。
- 主题系统已按 M18 资源化：`crates/apilogue-app/themes/<id>.json` 提供 Token 与语法配色，由 `build.rs` 自动嵌入注册表；新增主题只需添加 JSON 文件（并在设置页加入对应入口/卡片）。
