# Apilogue

对标 Postman 的本地优先、离线可用的桌面端 API 调试工具，使用 **Rust + GPUI** 构建。

> 当前阶段：**静态 UI 原型 + 集合与多标签页 + 核心请求链路 + 环境变量管理 + WebDAV 同步核心 + 本地持久化**。7 个界面已按 `docs/design/` 设计稿实现；主工作区已可管理集合树（新增 / 复制 / 重命名 / 删除集合与请求、可嵌套文件夹、拖拽排序与跨层级移动、右键菜单、**集合配置（脚本 / 变量 / 授权 / 描述）**）、多标签页打开与切换、导入 / 导出 cURL 命令、生成多语言代码片段（REQ-20）、请求体 JSON/XML 格式化 / JSON 压缩与语法错误行列提示、**GraphQL 请求（Query + Variables JSON 编辑、实时语法校验、Schema introspection 与字段提示）**、**请求体边界处理（REQ-25：多文件 form-data、多选 / 多文件拖入、超 25 MB 文件提示、重复 Header 与自定义 Content-Type 保留）**、请求描述 Markdown 编辑与实时预览、在各自请求中编辑 URL / Query 参数表 / Headers / 请求体（无 / raw / form-data / x-www-form-urlencoded / binary / GraphQL）/ 授权（支持继承集合授权）/ 请求设置 / Pre-request 与 Tests 脚本并真实发送 HTTP 请求（脚本由内置 QuickJS 沙箱真实执行：变量读写、断言、Console、`pm.sendRequest`）、切换响应 Body/Headers/Cookies/测试与 Pretty/Raw/Preview/Hex（含重定向历史、Header/Body/总计大小分解、首字节/下载耗时与复制原始响应头、**响应体流式读取 20 MB 解压上限防 gzip 炸弹 + 二进制内容检测**）、**自动 Cookie Jar 与 Cookie 管理器（REQ-15）**（响应 Set-Cookie 捕获、按域名 / 路径 / Secure 自动携带 Cookie、会话 / 持久区分、Cookie 管理器增删改 / 清空 / 开关）、响应视图设置（自动换行 / 字体大小 / Pretty 缩进宽度，持久化）、**请求 / 响应上下或左右分栏切换与分隔条拖拽调宽**、**响应搜索（匹配高亮 / 上一处下一处跳转 / 大小写与正则开关 / 结果计数）**、记录请求历史、**重复发送策略（取消前一次 / 并行发送）与发送中取消请求、多标签页响应状态独立（REQ-28 / RES-09）**；「环境与变量」页已可新建 / 复制 / 重命名 / 删除 / 切换环境，编辑多环境与全局变量并驱动 `{{变量}}` 替换；「导入与迁移」页已可真实读取 **Postman Collection v2.0 / v2.1 JSON** 与 **OpenAPI 3.x / Swagger 2.0（YAML / JSON）**，先预览兼容性再导入集合、请求、集合变量与集合授权；WebDAV 设置页可配置服务器、测试连接并执行上传 / 下载 / 双向同步（含集合同步）与**同步审计 / 脱敏诊断日志导出（DAV-20）**、**WebDAV 自动同步（DAV-10：启动时 / 本地变更防抖 / 定时 / 暂停恢复）**；「集合运行器」页可按集合顺序运行请求（多迭代、实时队列、断言与 Console、可停止）；数据持久化到本地。脚本沙箱已支持异步 `await` / 定时器、`require()` 内置模块（crypto-js / lodash / moment / uuid / cheerio / xml2js / ajv / tv4）与 Postman 旧语法，`pm.sendRequest` 复用 Cookie Jar 与超时配置、`pm.cookies` 可读取响应 Cookie，Script 标签右侧提供 11 个可一键插入的代码片段（SCR-11）；集合变量 / 集合授权继承 / 三层脚本继承与数据文件驱动运行器均已接入；集合运行器支持 `pm.execution.setNextRequest` / `skipRequest`（跳转 / 跳过 / 停止，SCR-09 / RUN-05），并提供 RUN-04 运行选项（遇错继续、保存响应、每轮重置变量、保持会话变量，持久化到 `state.json`）以及 RUN-12 停止条件与随机延迟（最大失败次数、最大执行时长、随机延迟范围）；设置页新增「快捷键」可查看并录制修改工作区与全局快捷键（UX-06：冲突检测、单项 / 全部恢复默认，仅保存在本机 `state.json`）；OAuth 2.0 支持授权码流程（本机 127.0.0.1 回调，端口占用自动顺延，可手动粘贴回调 URL / 授权码）、设备码流程与 Token 刷新失败重新授权提示（REQ-29）；导入页新增「Postman 备份」来源，支持 Postman Export Data 备份 JSON 或 Postman 数据目录（扫描 backup/、storage/）批量导入多个集合、环境与全局变量（IO-05）。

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

# 单元测试（核心模型 / 请求体构建 / cURL 解析导出 / Postman v2.1 解析与导出 / Postman Environment 导入导出 / 运行器数据文件 / 动态变量 / .env 解析导出 / JS 脚本沙箱（含异步、require 内置模块与旧语法）/ OpenAPI 与 Swagger 解析 / HTTP 传输 / 本地存储与 .apilogue 数据包 / WebDAV 同步 / 授权与设置辅助 / 集合与文件夹辅助 / 集合变量与授权继承 / OpenAPI 安全方案映射 / 全局搜索 / 运行器数据文件与报告 / 响应预览、原始头、重定向记录、Hex 视图与视图设置 / 响应搜索（大小写、正则、计数与循环跳转） / 响应解压上限、gzip/deflate/br/zstd 解压与手工字符集切换 / 请求响应快照采集与大响应裁剪 / 响应字段级对比（JSON 增删改与文本行回退） / JSONPath 字段提取元数据与路径构造 / 跨集合查找替换（字面量 / 正则模式、捕获组与大小写开关） / 工作区快捷键映射 / Pretty JSON 折叠（按 JSONPath 隐藏子行与搜索临时展开） / XML 与 HTML Pretty 格式化、语法高亮与元素折叠 / 大响应分页窗口与原始行号映射 / Toast 通知延迟映射 / URL 路径变量提取 / 编码 / 替换与模板解析 / Cookie 解析、Cookie Jar 匹配与合并、Set-Cookie 捕获与加密持久化 / 脚本 `pm.sendRequest` 复用 Cookie Jar 与超时、`pm.cookies` 响应 Cookie API / 脚本代码片段库（唯一 id、API 引用与合并逻辑）/ JSON / XML 请求体格式化、JSON 压缩与错误行列定位 / 请求描述 Markdown 块与行内解析 / 变量递归解析、循环引用检测与 URL 替换后编码时机 / 代码片段生成（六种语言、表单/文件/URL 编码、转义与选项）/ 二进制检测 / 凭据加密存储 / 草稿与未保存保护 / 收藏排序与集合树筛选 / 回收站软删除与恢复 / 工作区布局（折叠状态、侧栏宽度与标签持久化） / 全局搜索选中索引循环 / 历史辅助 / 环境与全局变量快速查看器计数与 Secret 掩码 / 环境批量编辑文本格式化、解析与应用（保留元数据与 Secret 掩码）/ 未使用变量全量扫描与传递依赖展开 / 请求变量引用提取 / 变量补全 `{{` 触发检测与候选过滤 / 作用域优先级解析（环境 > 集合 > 全局与覆盖来源） / 最终请求预览文本格式化 / 请求网络设置（最大重定向 / TLS 校验 / 代理 / HTTP 版本）传递与重定向上限 / 脚本约束超时与内存解析 / Runner 脚本错误识别 / 运行器流程控制（setNextRequest 跳转/按 id 跳转/停止/未知目标、skipRequest 跳过与 Tests 阶段覆盖）与跳过结果报告 / 运行器选项（保存响应截断与报告输出、变量基线恢复）/ `require()` 兼容模块（cheerio HTML 解析与 CSS 选择器、xml2js 解析/构建与错误、ajv 与 tv4 JSON Schema 校验）/ 脚本兼容性扫描（require 模块支持清单、注释与字符串忽略、未兼容 API 定位、干净/空脚本）与 Postman 集合脚本收集 / 运行器失败重试（重试次数解析与钳制、失败/通过/跳过结果的 should_retry 判定）/ 重定向安全（本地/内网地址识别与提示、危险重定向协议拒绝）/ 代理自动配置（自定义/环境变量优先级、NO_PROXY 域名·端口·通配·IPv6 匹配、代理凭据百分号解码）/ 敏感信息脱敏与凭据提醒（URL 敏感 Query 与 userinfo 脱敏、cURL 与集合凭据检测）/ 导出脱敏（Auth / 敏感头 / 敏感 Query / Secret 与敏感变量掩码、模板保留、Postman Environment 与 .env 导出构建）/ Runner local 变量隔离（local 优先级与回退、模板解析、Tests 可见且不写入环境变量）/ 测试结果统计（`pm.test.skip` 跳过项、失败断言脚本行号与堆栈行号归一化）/ 关于页与更新通道（`UpdateChannel` id / label / description / from_id 往返、构建元数据常量非空）/ 崩溃诊断（crash.log 写入与一次性 pending 提示、诊断报告包含构建信息与崩溃日志且无凭据）/ 智能粘贴识别（cURL 命令字段映射、HTTP 报文请求行/头部/请求体与 Host 规则、URL 与无效输入、app 请求构建）/ 导出脱敏（集合 Auth / 敏感头 / 敏感 Query / 变量掩码与模板保留、环境变量掩码与 Postman Environment / .env 文本构建）/ WebDAV 同步范围与合并（`SyncScope` 默认值与标签、`merge_snapshot_for_upload` 保留远端未勾选模块、空模块跳过、旧快照 `includes_settings` 默认兼容、`sync_apply_plan` 应用计划、部分同步上传与无变化判定、`WebDavData` 范围默认值与往返）/ WebDAV 冲突策略（`ConflictPolicy` id / label / 描述 / 未知值回退、分歧快照按本地优先 / 远端优先 / 保留双方 / 保留较新处理、一致内容与空远端判定、`WebDavData.conflict_policy` 默认与往返）/ WebDAV 安全传输（默认强制 HTTPS 与显式例外、远程目录路径校验与规范化、自签 CA PEM 证书加载与缺失/不完整/无效报错）/ WebDAV 限流与路径编码（429/503 自动重试与 `Retry-After` 解析、指数退避与重试耗尽错误、中文 / 特殊字符目录与文件名百分号编码）/ WebDAV 并发安全（已打开标签远端更新 / 删除检测、活动标签排除、名称预览截断）/ WebDAV 同步结果摘要（集合 / 请求 / 环境 / 变量 / 全局 / 历史 / 设置差异统计、同步范围过滤、冲突计数与摘要标签）/ WebDAV 首次同步向导（`merge_wizard_required` 触发条件、空远端与一致内容跳过、`MergeWizardChoice` 策略区分）/ WebDAV 连接能力探测（Server / DAV 类 / Allow / ETag 解析与摘要、目录缺失跳过 OPTIONS、`ConnectionInfo` 字段）/ 配置数据包增量选择（`BundleSelection` 全选/多选判定、合并/副本/覆盖所选与部分覆盖保留未选本地项）、后台导入任务控制（分块读取字节进度、解析 / 生成阶段、完成与取消状态）、全局代理构造与优先级（自定义主机 / 端口 / 认证百分号编码、请求级覆盖、非法配置回退提示）、绕过列表与 NO_PROXY 合并、网络设置持久化与代理密码加密、Git 友好存储（集合/环境分文件镜像、凭据与敏感头/URL 脱敏、过期文件清理、稳定 JSON 字节一致）、集合文档生成（集合 / 文件夹 / 请求描述汇总、Markdown 排序与安全 HTML 转义、危险链接与凭据排除）、响应示例模型（超长响应体按字符截断 20000 并标记、元数据保留）、清理策略（输入解析 / 钳制 / 警告、按天数与最大条数裁剪、旧数据无时间戳保护）、自动备份（配置数据包脱敏/含凭据快照、文件名排序与同秒去重、旧备份清理与时间戳格式）、数据目录解析与迁移（环境变量 / 便携标记 / 自定义指针优先级、模式 id 往返、递归复制与中文空格路径、跳过指针文件与自身子目录防护）、单实例写锁（独占获取、持有者元数据、释放后可重取、异常路径回退）、历史脱敏（敏感头检测 / 请求体与表单与二进制路径清除 / 关闭开关保持原样 / 无敏感头保持请求体）、OAuth2 Token 缓存（client_credentials / refresh_token 请求构建与表单编码、响应解析与到期时间、30 秒提前过期判断、错误响应中文提示、apply_auth 访问令牌与空令牌 / 手动 Authorization 警告）、自定义 CA 与客户端证书（PEM 多证书块拆分与错误提示、PKCS#8 私钥要求、PKCS#12 加载错误、自定义 TLS 配置传入 PreparedRequest、密码仅在配置客户端证书时传递）、数据目录结构文档摘要（文件清单、备份命名、原子写入、加密与整目录迁移要点）、本地 Mock Server 核心（路由方法 / 路径参数 / 通配匹配、模板渲染与动态变量、CORS 预检、延迟与请求日志、端口占用自动换端口、可选 HTTPS 错误处理）、Mock 设置持久化与密码加密、路由路径推导与示例名匹配、CLI Runner（参数解析 / 帮助 / 列表、变量优先级、脚本继承与断言、CSV/JSON 数据文件迭代、重试、停止策略、JSON / JUnit 报告、退出码）、首次启动引导（快捷键清单覆盖、首次显示 / 完成后持久化 / 关于页重新打开）、界面缩放与代码字号（90/100/110/125% 与 10–18px 归一化、步进、px 缩放与坐标换算）、窗口状态持久化（布局文件窗口字段归一化、跨显示器恢复、越界居中、最大化往返）、拖拽体验（拖入文件选择优先级）、单实例与文件关联（命令行解析、转发文件一次性消费与损坏容错）、中文输入法与字体（等宽字体注册表、CJK 回退链、当前字体切换与未知值回退）、高 DPI 与多显示器（缩放百分比格式化、混合 DPI 显示器矩形、最小窗口逻辑尺寸）、平台快捷键与菜单（Ctrl/Cmd 标签、应用菜单定义与命令队列）、代理自动配置 PAC（QuickJS 求值、指令解析、脚本缓存、WebDAV 代理复用）、内置主题注册表（5 套主题对比度基线、id 往返与未知回退）、在线更新（清单解析 / SemVer 比较 / 跳过版本 / 防降级 / SHA-256 与 Ed25519 校验 / 流式下载与取消 / 镜像源解析 / 网络配置错误）、更新状态标签与默认通道、WebSocket（RFC 6455 握手 / 掩码帧 / 分片重组 / Ping·Pong / 关闭 / 消息大小上限 / HTTP CONNECT 代理与 Basic 认证、`apilogue-app` 十六进制解码 / Ping 与消息上限解析 / 保存名 / 日志筛选）、HAR 1.2 导入（页面文件夹映射、伪首部 / 传输头过滤、JSON / urlencoded / multipart 请求体、queryString 补全、文件字段警告与非法文档错误、跨格式标签提示）、数据版本迁移（v1→v2 规范化与备份、缺失版本按 v1、未来版本拒绝、备份失败回退旧状态与一次性迁移提示、迁移日志）、SSE 事件流（WHATWG 解析器 CRLF/BOM/注释/多行 data/id/retry、分块传输解码、本地 HTTP 流式事件、URL/Header/HTTP 错误校验、SSE 辅助解析与筛选）、GraphQL（查询语法校验与行列错误、变量 JSON 校验、JSON 请求体构建、introspection 解析、上下文选择集字段提示、Postman / 代码片段 / 运行器 / 变量引用映射）、Runner 停止条件与随机延迟（最大失败次数 / 最大时长解析与停止判定、确定性随机延迟范围、触发优先级）、重复发送策略与结果分发（取消前一次 / 并行发送、取消忽略、旧结果仅写历史、标签页响应状态缓存）、配置数据包版本与校验（SHA-256 校验和生成 / 篡改检测 / schema v2 缺校验和拒绝 / 未来 schema 拒绝 / 旧版 v1 兼容升级与提示 / 重导出迁移）、WebDAV 同步审计（结构化审计条目与文件级操作、设备 / 耗时记录、URL 与敏感 Query 脱敏报告、空审计报告、状态持久化与加载截断到 50 条）、请求体边界处理（超大文件 25 MB 提示、多文件 form-data 同名字段行追加、重复 Header 保留、自定义 Content-Type 不被覆盖、多文件表单与表单/二进制/URL 编码覆盖测试、传输层重复 Header 保留）、键盘快捷键自定义（默认绑定 / 规范化序列化 / 跨平台标签 / 主修饰键与按键校验 / 冲突检测 / 持久化覆盖清洗）、WebDAV 自动同步（触发条件优先级 / 防抖与定时阈值 / 间隔解析与钳制 / 暂停或向导或忙碌时阻断 / 配置持久化往返）、OAuth2 边界流程（授权码 URL 构造与回调解析 / state 校验 / 授权码换令牌 / 设备授权请求与响应缺省 / 设备轮询分类 / 本地回调监听端口顺延与回调 HTTP 处理 / 取消与超时 / 浏览器打开校验）、Postman 备份与数据目录导入（备份检测与多集合 / 环境 / 全局变量解析、坏集合跳过、globals 对象与数组、目录扫描合并与单集合回退、合成预览统计、缺失路径 / 空目录 / 单集合误选错误提示）、危险协议保护（SEC-09 默认拦截 file:// / data:// 等危险协议、显式允许后 prepare 给出警告且传输层仍拒绝、pm.sendRequest 始终禁止、中文错误含开关提示）、自定义主题导入导出（THM-12 主题文件 schema 版本 / SHA-256 校验和 / 篡改与保留 id 拒绝 / 颜色与缺失 Token 校验 / 内置主题导出往返 / 自定义主题本地持久化往返与旧状态兼容）、流式上传（REQ-26 懒加载二进制与 multipart 流式请求体、上传进度与百分比、精确字节发送、取消中止返回 Cancelled / 文本与文件 part 流式校验）、脚本 API 补全（SCR-15 `pm.` 前缀检测与 14 个 API 候选过滤、变量占位符优先、空查询 / 非标识符 / 换行 / 长前缀边界、候选来源与描述）、诊断日志与诊断包（DATA-07 五级日志与解析、Authorization / Cookie / URL userinfo / 敏感 Query / Bearer 凭据脱敏、{{模板}} 保留、结构化诊断包 JSON 含构建信息 / 状态计数 / 脱敏崩溃日志与日志列表且无凭据泄漏）、更新日志（UPD-15 更新事件类型 / 级别 / 版本 / 脱敏消息持久化往返、截断 50 条与旧状态兼容、诊断包 `update_log` 数组）、离线更新包（UPD-14 清单解析 / 通道与降级校验 / 大小匹配 / SHA-256 校验 / Ed25519 验签通过、篡改字节校验失败、错误公钥签名失败、同版本重装允许）、WebDAV 冲突差异（DAV-24 集合 / 请求 / 环境 / 变量 / 全局字段级比较、独有项类型、范围过滤、URL / Header / 授权 / Secret / Body 等敏感值全部脱敏不泄漏）、主题开发模板（THM-14 模板文件 45 tokens / 5 syntax 有效校验和、导出模板可被解析校验、修改 id / accent 重算校验和后可导入）、变量初始值 / 当前值（ENV-10 导出使用持久化初始值、Secret 掩码与加密、旧数据回退、批量编辑同步初始值、当前 / 初始密文往返）、请求文件夹 / 最近文件夹 / 集合逐级授权继承（`folder_auth_inheritance_resolves_nearest_folder_then_collection`）、文件夹授权凭据加密与旧数据兼容（`folder_auth_roundtrips_encrypts_credentials_and_defaults_to_legacy_compat`）、数据包脱敏清空文件夹授权凭据并可含凭据导出往返（`bundle_scrubs_and_keeps_folder_auth_credentials_with_export_option`）、WebDAV 数据完整性保护（DAV-23 冗余清单 / 内容寻址快照副本写入与恢复、损坏主文件回退并重新校验 SHA-256、双损坏拒绝且本地数据不变、恢复审计 RECOVER 与 WARN 日志）、WebDAV 增量同步与分片存储（DAV-13 分片上传 / 未变分片复用 / 仅变更集合或环境 PUT / 历史分片增删 / 分片损坏回退恢复 / 旧 monolith 兼容）、WebDAV 多设备条件请求与锁保护（DAV-14/15 If-Match / If-None-Match 412 冲突拒绝且双方数据不变、LOCK / If 锁令牌 / UNLOCK、405 降级 ETag、423 锁定错误）、批量导出 / 导入冲突处理与报告（IO-09 重命名 / 覆盖 / 跳过解析、大小写不敏感文件冲突、报告文本汇总与计数）、本地状态校验和与自动恢复（DATA-09 首次备份、保存轮转、校验和不匹配 / JSON 损坏从 state.json.bak 恢复并写一次性提示、旧文件无校验和兼容、只读读取备份不写盘、双损坏返回 None）、OAuth2 PKCE S256（RFC 7636 参考向量、随机 verifier、授权 URL code_challenge / method、带 code_verifier 的换令牌表单与公共客户端）、Runner 数据文件流式读取（RUN-13 大 CSV 截断 200 行与 truncated 标记、GB18030 跨块解码与引号 / 内嵌换行、JSON 截断与未闭合引号错误）、网络时间线（RES-13 连接探测 DNS / TCP / TLS 分段、等待与下载拆分、时间线采集默认关闭兼容现有测试）、编辑器 Tab / Shift+Tab 缩进（REQ-27 空选区插入、多行选区缩进与取消缩进、UTF-8 边界与选区映射）、日志与历史脱敏（SEC-07 敏感头 / 凭据 / URL Query / Secret 变量值掩码、Script Console 与断言 / 错误脱敏、历史头部 / 授权 / Secret 值脱敏与模板保留）、Runner 并发度解析（RUN-11 1–20 钳制与非法回退 1）、运行完成 Webhook 校验与载荷（AUTO-05 空关闭 / http(s) 校验 / 载荷汇总计数 / 结果正序 / 不泄漏 URL 与错误原文）、Postman 请求描述映射（字符串 / `{content}` 对象 / 请求对象内的 description 解析、导出 item.description 并往返、无描述不输出字段）、Markdown 扩展语法（GFM 表格对齐与转义竖线、任务列表勾选、嵌套强调 / 删除线 / 粗斜体、文档 HTML 表格与任务列表渲染及转义）、重定向链 Set-Cookie 立即生效（同源下一跳携带、手动 Cookie 保留、同名覆盖；pm.sendRequest 手动重定向 + Cookie 刷新）、响应视图设置扩展（行高 120–260 归一化与选项、字体族规范化、按内容类型自动切换视图模式判定与非法值回退）、OpenAPI / Swagger GraphQL 请求体映射（application/graphql 原始查询、JSON envelope query + variables、schema properties 识别、空示例占位查询与警告、普通 JSON 不误判）、加密 `.apilogue` 数据包（AES-256-GCM + PBKDF2-HMAC-SHA256 往返、随机盐 / nonce、错误密码 / 空密码 / 篡改密文 / 未来版本拒绝）、无障碍按钮标签映射（UX-14 集合 / 文件夹 / 请求 / 历史操作 id 前缀到中文标签）、WebSocket / SSE 客户端证书加载校验（缺失文件 / 无效 PKCS#12 / 传统 RSA·EC 私钥拒绝 / 缺少 CERTIFICATE 块）、SOCKS5 代理隧道（RFC 1928 无认证与用户名密码认证、域名 / IPv4 目标地址、本地 Mock SOCKS5 隧道到 WebSocket 与 SSE 服务）、WebSocket permessage-deflate 压缩协商（无上下文接管 / 跨消息上下文接管 / 压缩分片重组 / 非法扩展拒绝）、GraphQL WebSocket 订阅协议辅助（http(s)→ws(s) URL 转换 / 子协议选择 / subscribe 与 start 消息构造）、SSE 事件历史持久化转换与上限裁剪、AWS Signature Version 4 签名（官方 IAM 向量 / S3 负载与会话令牌 / 查询键排序 / 非法时间戳与缺失字段）、OAuth 1.0a HMAC-SHA1 签名（Twitter 官方参考向量 / realm / Query 与表单参数参与签名 / 非表单请求体忽略）、JWT Bearer 自定义前缀与模板变量解析、配置数据包 ZIP 格式往返 / manifest 与逐文件 SHA-256 校验 / 篡改与路径安全拒绝、HTTP Digest Access Auth（RFC 7616 MD5 向量 / SHA-256 / -sess / auth-int / 401 挑战重试）、SSE 搜索高亮匹配范围（大小写不敏感 / Unicode 边界安全）与自动滚动设置、GraphQL SDL 解析（类型 / 接口 / 输入 / 枚举 / 联合 / 标量 / schema / directive / extend、字段参数与描述、根类型与错误行列）、Hawk 认证签名（@hapi/hawk 官方 SHA-256 / SHA-1 向量 / 载荷哈希 / ext / 规范化字符串）、NTLMv2 认证（MD4 / HMAC-MD5 RFC 向量、Type2 解析、Type3 NTProofStr / LMv2 与 401 三步握手），共 466 个）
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
- **自动同步（DAV-10）**：WebDAV 页「同步范围与策略」下方新增「自动同步」卡片（`DAV-10 · 未开启 / 已开启 · 每 N 分钟 / 已暂停 / 运行中 · 触发来源`）：
  - 启用开关 `webdav-auto-sync-toggle`（开启时绿色强调，写入 `WebDavData.auto_sync_enabled`，默认关闭）；开启时若「启动时同步」已勾选则立即进入启动时同步（约 1 秒内执行一次），并清空暂停状态。
  - 定时同步间隔输入 `webdav_auto_sync_interval_input`（`auto_sync_interval_minutes`，1–1440 分钟，默认 15；失焦保存；非法值回退 15 并提示，越界钳制）；「启动时同步」开关 `webdav-auto-sync-startup`（`auto_sync_on_startup`，默认开启）；「暂停自动同步 / 继续自动同步」按钮 `webdav-auto-sync-pause`（`auto_sync_paused`，持久化）。
  - 调度器：`new()` 的 250ms 循环每 tick 调 `tick_auto_sync`，经纯函数 `auto_sync_tick_trigger(...)` 按优先级决定触发：① **启动时同步**（应用启动时 `auto_sync_startup_due=true` 或开启自动同步时）；② **本地变更后防抖**（任何 `persist` 保存后记录 `dirty_since`，连续修改重置计时，静默 2 秒 `AUTO_SYNC_DEBOUNCE_MS = 2000` 后触发）；③ **定时同步**（距上次同步完成 `activity_at` 超过间隔，间隔最小 1 分钟）。暂停、已在同步（`in_flight` 或 `SyncStatus::Busy`）、首次同步向导打开、未填写服务器地址或同步范围为空时不触发。
  - 自动同步复用双向同步执行（范围、冲突策略、首次同步向导、结果摘要、审计与日志一致）：触发前写日志「自动同步触发（启动时同步 / 本地变更 / 定时同步）：开始双向同步」，完成后写「自动同步完成（触发来源）：…」/「自动同步失败（…）：…」并弹出同名 Toast；同步结果应用（`apply_sync_snapshot_with_scope`）、上传 / 下载 / 双向回调末尾与自动同步设置变更期间的 `persist` 通过 `suppress_auto_sync` 抑制，不把同步结果或设置变更误当作本地变更再次触发（同步进行中产生的新本地修改保留到完成后再防抖同步）；`complete_sync_callback` 刷新定时基准与 in-flight 状态。
  - 暂停期间本地修改照常保存，但不自动触发；点击「继续自动同步」后按防抖（约 2 秒）同步暂停期间的变更。首次同步向导弹出后自动调度暂停触发直到用户处理；选「保留双方副本」或取消后按定时间隔再询问。
  - 状态文案：卡片底部状态条按状态显示「未开启 / 已暂停 / 进行中（来源）/ 等待防抖、启动时同步与定时说明」，说明文字注明调度规则。`WebDavData` 新增 `auto_sync_enabled` / `auto_sync_interval_minutes` / `auto_sync_on_startup` / `auto_sync_paused`（结构 `#[serde(default)]` 兼容旧状态；仅本机 `state.json`，不进入数据包 / WebDAV 同步）。
  - 实机验证（Node WebDAV mock `127.0.0.1:18970/dav`，Basic `alice` / `dav-secret-pass`，`auto_sync_enabled=true`、间隔 1 分钟、`initial_sync_confirmed=true`）：启动后 2 秒内自动完成「启动时同步」（日志「自动同步触发（启动时同步）」/「自动同步完成（启动时同步）：已同步 · 刚刚」、mock 收到 MKCOL + PUT workspace.json 7498 B + PUT manifest.json、状态卡已同步）；点击「工作区设置」范围 chip 后约 2 秒触发「本地变更」同步（server.log 新增 GET + PUT workspace.json 7533 B / manifest）；点击「暂停自动同步」后修改「历史记录」chip，3.6 秒内无任何请求、卡片显示已暂停；点击「继续自动同步」后 2 秒内恢复同步（本地与远端一致无需同步）；静置 64 秒后整点触发「定时同步」（15:17:44，对照上次 15:16:44，`GET manifest/workspace` → 「本地与远端一致，无需同步」）；审计卡记录每次自动同步条目，`state.json.webdav` 保持 auto_sync 字段。
  - 限制：自动同步仅在本应用运行且持有数据目录写锁时运行；使用与手动同步相同的全量快照，不做增量 / 删除同步（DAV-11/13 未实现）；本地变更防抖对任何 `persist`（含切换同步范围、保存 WebDAV 其他表单字段）生效；暂停不取消进行中的手动同步；定时同步间隔最小 1 分钟。
- **离线重试与指数退避（DAV-12）**：`AutoSyncTrigger` 新增 `Retry`（label「失败重试」）；`AUTO_SYNC_RETRY_BASE_MS = 2000` / `AUTO_SYNC_RETRY_MAX_MS = 60_000`，纯函数 `auto_sync_retry_delay_ms(attempt)`（1-based：2s、4s、8s、16s、32s、60s、之后封顶 60s）；`auto_sync_tick_trigger` 增加 `retry_due: bool` 参数，优先级变为 启动时同步 → 失败重试（到期）→ 本地变更防抖 → 定时同步。
  - App 字段 `webdav_auto_sync_retry_at: Option<Instant>` / `webdav_auto_sync_retry_attempt: u32` / `webdav_auto_sync_retry_delay_ms: u64`（会话内）；`tick_auto_sync` 在重试未到期（`now < retry_at`）时直接返回，不响应本地变更与定时触发（断网期间本地照常使用、变更留在本地 `state.json`，等待退避到期）；到期后以 `AutoSyncTrigger::Retry` 触发同一自动同步流程。自动同步失败时仅对 `SyncError::Transport` 与 `Status{429|5xx}` 进入退避重试：`schedule_auto_sync_retry` 递增失败次数、设置下次时间并写同步日志与 DATA-07 诊断日志「自动同步失败（…）：将在 N 秒后进行第 K 次重试（指数退避，上限 60 秒）」；配置错误 / 认证失败 / 冲突 / 校验失败不重试。自动同步成功（含向导、冲突策略处理完成）或手动「立即同步」开始时 `reset_auto_sync_retry` 清零失败计数；关闭自动同步或暂停 / 继续自动同步同样清空重试状态（暂停期间本地修改照常保存，恢复后由现有防抖机制同步）。
  - 手动重试：`webdav_auto_sync_status_text` 在存在待重试时显示「上次自动同步失败，等待约 N 秒后进行第 K 次重试（指数退避，上限 60 秒）；可点击「立即重试」。」；卡片标题显示 `DAV-10 · 已开启 · 等待重试（第 K 次）`，状态条变为琥珀 `warn_soft` + Clock，并在按钮行新增 Soft 小按钮 `webdav-auto-sync-retry-now`「立即重试」（Refresh 图标，点击 `retry_auto_sync_now` 跳过剩余退避立即触发 `AutoSyncTrigger::Retry` 并写日志「手动触发失败重试（跳过剩余退避等待）」）。
  - 测试：`auto_sync_trigger_prioritizes_startup_debounce_and_interval` 扩展 `retry_due` 参数、Retry 优先于到期本地变更 / 定时、启动优先于 Retry、退避序列 2s/4s/8s/16s/32s/60s 与封顶、`AutoSyncTrigger::Retry.label() == "失败重试"`。
  - 实机验证（Node WebDAV mock `127.0.0.1:18971/dav`，`allow_insecure=true`、`auto_sync_enabled=true`、`auto_sync_on_startup=true`、`initial_sync_confirmed=true`，启动时服务器未运行）：启动即失败并写审计 `[error] 网络请求失败…` 与诊断日志「将在 2.0 秒后进行第 1 次重试」；服务器启动后第 1 次重试成功（日志「自动同步触发（失败重试）」→「自动同步完成（失败重试）：已同步 · 刚刚」、`server.log` 收到 GET manifest → MKCOL → PUT workspace.json 7835 B → PUT manifest.json 204 B、结果摘要新增 7）；保持服务器离线第二次运行观察到卡片显示 `DAV-10 · 已开启 · 等待重试（第 3 次）`、状态条「上次自动同步失败，等待约 8 秒后进行第 3 次重试（指数退避，上限 60 秒）；可点击「立即重试」。」与「立即重试」按钮，同步日志按 2s → 4s → 8s → 16s 退避（「将在 16.0 秒后进行第 4 次重试」），审计逐次记录失败。
  - 限制：退避计数仅会话内保存（重启后从第 1 次重新开始）；仅对网络传输与 429 / 5xx 自动重试，配置 / 认证 / 冲突 / 校验错误需用户处理；退避等待期间暂停或关闭自动同步会清空待重试；仍为全量快照同步，不做增量与删除传播（DAV-13）。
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
- **增量同步与大集合分文件（DAV-13 / DAV-07）**：
  - 远端改为 **split 分片布局**（`manifest.layout = "split"`，schema 6）：`settings.json`（工作区设置块，集合/环境/全局变量/历史清空）、`globals.json`、每个集合 `collections/<0000>-<safe-id>.json`、每个环境 `environments/<0000>-<safe-id>.json`、启用历史同步时的 `history.json`；`0000` 为原始顺序索引，保证重建后的集合 / 环境顺序与本地一致。
  - 上传 `upload_tracked(client, snapshot, previous)`：对比上一次 split manifest 的 `parts{path → {sha256,size}}`，**仅上传哈希变化的分片**（未变分片跳过，`UploadReport { manifest, uploaded, reused }` 记录结果）；先写变更分片的内容寻址备份 `parts/<sha256>.json`，再提交 `manifest.json`（主清单为提交点），提交成功后写入 friendly 分片文件与 `manifest.backup.json`（DAV-14/15 的 guarded 上传同样复用此流程）；首次上传或旧 monolith 远端无分片历史时上传全部分片。`upload_with_previous` / `upload` 保持兼容；`sync_auto_with_remote` 自动复用远端旧 manifest 做增量上传与条件请求保护。
  - 每个变更分片同时写入内容寻址备份 `parts/<sha256>.json`（先用 `MKCOL` 创建 `collections/`、`environments/`、`parts/` 目录），清单备份与分片备份写入顺序在提交主清单之前；未变分片不重复上传备份。
  - 拉取 `fetch_remote` 按 manifest 的 `parts` 读取各分片（按 key 顺序重建集合 / 环境顺序，`settings.json` 提供其余字段，`history.json` 缺失即 `history = None`），逐分片校验 SHA-256，最后对重建的完整快照做整体 SHA-256 校验（与 `manifest.sha256` 一致）。
  - App：`webdav_upload` 使用 `upload_tracked`，审计与日志显示「增量 X 分片 / 复用 Y 分片」；`webdav_sync` 的「本地较新 → 上传」分支按前后 manifest 的 parts 差异列出变更分片并显示增量数量；「立即上传」与「立即同步」都只 PUT 变更分片。
  - 测试：sync `dav13_incremental_upload_only_transfers_changed_parts`（首次上传 5 个分片；仅改集合 → 仅上传该集合分片 + 清单，未变分片 PUT 次数不变；仅改环境 → 仅上传环境分片；新增 / 移除历史分片）；实机验证（Node WebDAV mock `127.0.0.1:18974/dav`）：首次同步生成 `settings.json` / `globals.json` / 4 个集合分片 / 2 个环境分片 / 8 个 `parts/<sha>.json` / `manifest.backup.json` / `manifest.json`（无 `workspace.json`）；修改本地第一个集合名称为 `Users v2` 后再次同步，服务端日志仅新增 `PUT collections/0000-col-users.json`、`PUT parts/<新哈希>.json`、`PUT manifest.backup.json`、`PUT manifest.json`，其余分片无 PUT。
  - 限制：每次同步仍会读取远端各分片重建快照用于比较 / 合并（未做基于 ETag / 时间戳的跳过下载）；删除实体或缩减集合后旧的远端分片文件与旧 `parts/*.json` 不会自动清理（清单不再引用，可手动清理）；分片按内容哈希复用，单分片内容变化即整分片重传。
- **多设备条件请求与锁保护（DAV-14 / DAV-15）**：
  - `RemoteBundle.manifest_etag` 记录拉取时 `GET manifest.json` 返回的 `ETag`；`upload_guarded(client, snapshot, previous, ManifestPrecondition::{None, IfMatch(etag), IfNoneMatch})` 在上传分片后对 `manifest.json` 的 PUT 发送 `If-Match: <etag>`（远端已有清单但服务器未给 ETag 时降级为无条件请求）或空远端时的 `If-None-Match: *`；服务器返回 **412 Precondition Failed** 时放弃提交并返回 `SyncError::PreconditionFailed`（中文「远端已被其他设备更新（HTTP 412 前置条件失败）：已放弃覆盖以避免覆盖他人修改，请重新同步合并后再试；本地数据未变」）。
  - 写入顺序：先上传变更分片的内容寻址备份 `parts/<sha256>.json`，再尝试获取 `manifest.json` 独占写锁（WebDAV `LOCK` 请求，`Lock-Token` 解析；PUT 主清单时带 `If: (<token>)`，结束后 `UNLOCK`）；不支持锁的服务器（`LOCK` 返回 400/403/405/409/501）自动降级为仅 ETag 条件请求，`423 Locked` 返回 `SyncError::Locked`；**只有主清单提交成功后**才写入 friendly 分片文件（`collections/…json` 等）与 `manifest.backup.json`，412 / 423 不会覆盖旧快照的分片文件。
  - 空远端竞争：两端同时首次上传时，先提交者的 `manifest.json` 存在后，后者 `If-None-Match: *` 得到 412 并保留对方数据；同步自动上传（`sync_auto_with_remote` 与 App「立即同步」）复用同一保护。
  - App 将 412 / 423 作为同步失败显示（不自动重试、不修改本地数据、不覆盖远端）；`SyncAuditEntry` 为该次操作记录 error 摘要。
  - 测试：sync `dav14_conditional_manifest_upload_detects_concurrent_device_changes`（旧 ETag 覆盖被 412 拒绝、对方数据保留、刷新后可上传、空远端 `If-None-Match: *`、`sync_auto_with_remote` 过期 bundle 也返回 412）；`dav15_lock_protocol_and_etag_fallback_protect_manifest`（不支持 LOCK 的 mock 返回 405 自动降级；支持 LOCK 的 mock 校验 `If: (<token>)` 与 `UNLOCK` 释放；其他客户端持锁时 423 且远端不变；错误 `If-Match` 412；重新同步成功）。
  - 实机验证（Node WebDAV mock `127.0.0.1:18975/dav`，支持 ETag、`If-Match`/`If-None-Match`、`LOCK`/`UNLOCK` 与请求头日志）：首次同步日志显示 `LOCK 200` → `PUT manifest.json | if-none-match=* if=(<token>)` → `UNLOCK 204` → 写入分片与备份；第二次只 PUT 变更分片并携带 `PUT manifest.json | if-match="<etag>" if=(<token>)`；强制 PUT 返回 412 时界面审计显示「远端已被其他设备更新（HTTP 412 前置条件失败）…本地数据未变」，远端仍为旧版本 v3、友好分片未被覆盖、本地保持 v4，去掉故障后重试成功（增量 1 分片 / 复用 7 分片）；强制 `LOCK` 返回 423 时显示「远端资源已被其他客户端锁定（HTTP 423）…」，远端仍为 v4，重试成功更新到 v5。
  - 限制：服务器不返回 ETag 时 412 保护退化为无前置条件（仍依赖内容哈希比较）；WebDAV 锁为上传期间短锁（不跨同步 / 应用运行期间持续持有）；未发送 `If-Unmodified-Since`、未处理 `If` 头复杂状态列表；未实现 DAV-14 的持久本机设备 id（继续使用主机名 `manifest.device` 与同步审计 `device`）。
- **数据完整性保护（DAV-23）**：
  - 远端保留冗余清单 `manifest.backup.json`（与 `manifest.json` 同内容；主清单损坏 / 缺失时回退），split 布局为每个分片写入内容寻址备份 `parts/<sha256>.json`（主分片缺失、SHA-256 不一致或 JSON 解析失败时回退并重新校验）。
  - 旧版 monolith 布局（schema ≤ 5 的 `workspace.json` + `snapshots/<sha256>.json`）仍可读取并按相同规则回退恢复；`IntegrityReport { manifest_recovered, snapshot_recovered, sha256, recovered_parts }` 记录恢复来源（`recovered_parts` 为 split 布局下从备份恢复的分片路径）。
  - 恢复成功时同步日志追加琥珀色 `!` 警告「完整性恢复：… · 已重新校验 SHA-256 <前 12 位>…，本地数据未受影响」，诊断日志记录 WARN（target `webdav`），同步审计文件操作追加 `RECOVER manifest.backup.json` 与每个被恢复分片的 `RECOVER <分片路径>`（legacy 为 `RECOVER snapshots/…json`）；主文件完好时静默通过。
  - 主分片 / 清单与对应备份都损坏或缺失时返回 `SyncError::Integrity`（中文「数据完整性保护：…；本地数据保持不变」）或「远端数据格式无效」，本次同步状态显示「同步失败」，**不修改本地任何数据**，也不触发自动同步重试。
  - 测试：sync `dav23_upload_writes_redundant_manifest_and_part_backups`、`integrity_recovers_corrupt_payload_and_manifest_without_touching_local_data`（篡改 / 缺失分片从 `parts/<hash>.json` 恢复、清单损坏回退 `manifest.backup.json`、分片与备份双损坏 / 备份缺失返回 Integrity、两份清单都坏报错）、`legacy_monolith_manifest_still_fetches_and_recovers`（旧 schema 5 `workspace.json` + `snapshots/<hash>.json` 兼容）；app `integrity_recovery_audit_ops_and_warn_log_level_are_formatted`（分片 / 旧快照 RECOVER 操作、WARN 日志级别与审计报告）。
  - 实机验证（Node WebDAV mock `127.0.0.1:18974/dav`）：篡改远端 `environments/0000-env-dev.json` 后同步，服务端日志显示 GET 该分片 → GET `parts/<hash>.json`，同步日志显示琥珀色「完整性恢复：分片文件 environments/0000-env-dev.json 损坏或缺失，已从内容寻址备份 parts/<hash>.json 恢复 · 已重新校验 SHA-256 …，本地数据未受影响」，审计记录 `RECOVER environments/0000-env-dev.json`，本地集合保持 `Users v2` 不变。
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
- **冲突差异预览（DAV-24）**：纯函数 `diff_sync_snapshots(local, remote, scope) -> Vec<SyncDiffEntry { kind, category, path, local, remote }>`（`SYNC_DIFF_LIMIT = 160`），按同步范围逐字段比较本地与远端 `SyncSnapshot`：集合名称 / 描述 / 授权 / 集合变量（按 key）/ 脚本、文件夹（按 id：名称 / 描述 / 父级 / 脚本）、请求（按 id：名称 / 方法 / URL / 文件夹 / 请求体模式 / 描述 / Headers / Body 摘要 / GraphQL / 表单字段 / 文件路径 / 路径变量 / Pre·Tests 脚本摘要 / 授权 / 请求设置 / 响应示例数）、环境名称与变量、全局变量、工作区设置（当前请求 URL / 方法 / Headers / Body 摘要 / 授权 / 设置 / 当前环境 / 脚本约束）；集合 / 请求 / 文件夹 / 变量按 id / key 报告「本地独有」「远端独有」或「字段不同」。敏感信息在展示前脱敏：授权 `token/password/api_key_value` 字面量显示 `***`（模板保留）、Secret 变量显示「已设置，Secret 已隐藏」、URL 凭据 / 敏感 Query 通过 `redact_sensitive_url` 遮蔽、Headers 经 `redact_diag_text`、Body / GraphQL / 脚本仅显示字符数摘要、表单文本值显示 `***`、代理 URL 脱敏；单元测试 `sync_diff_snapshots_reports_field_level_changes_without_leaking_secrets` 验证 13+ 差异项以及所有本地 / 远端 token、URL / 变量 / Header / Body 秘密均不泄漏，且范围过滤仅返回所选模块。App 字段 `merge_wizard_diff: Vec<SyncDiffEntry>`（会话内）在 `NeedsMergeWizard` 回调中用本地快照（同步前克隆）与远端快照计算（`webdav_sync_with_trigger`），向导关闭 / 取消 / 选择策略 / 切换页面时清空。首次同步向导弹窗在摘要卡与 4 个策略选项之间新增「字段级差异预览（N 处）」面板：标题行带 `Ic::Swap` 图标与右侧「范围：… · 凭据 / 敏感值已隐藏」，列表 `merge-wizard-diff-scroll`（max 156px 纵向滚动，最多展示 80 条并提示总数），每条显示类型标签（本地独有 / 远端独有 / 字段不同）、`[类别] 路径` 与并排「本地 / 远端」值（中间 Swap 图标）；无差异时显示「本地与远端在已勾选同步范围内没有字段级差异。」
- **同步结果摘要（DAV-05）**：每次上传 / 下载 / 双向同步完成后，右侧「同步状态」卡按钮下方显示四格摘要条（新增 / 更新 / 删除 / 冲突，冲突大于 0 时以红色警示），同步日志追加「结果摘要：新增 X · 更新 Y · 删除 Z · 冲突 C」：
  - 统计规则（`summarize_snapshot_diff(old, new, scope)`，只比较已勾选的同步范围）：集合 / 环境按 id 比较（新集合或新环境整体计 1 项，不展开其内部请求 / 变量；删除同理）；两个版本都存在的集合比较名称 / 描述 / 授权 / 脚本 / 收藏 / 文件夹与集合变量（按 key 新增 / 更新 / 删除），其请求按 id 新增 / 更新（同 id 内容不同）/ 删除；已存在环境比较名称与变量（按 key）；全局变量按 key 新增 / 更新 / 删除；历史按条数增减或内容变化计 1；工作区设置逐字段计更新；未勾选模块不计入。
  - 上传 / 双向上传以「合并后的远端快照相对原远端（远端为空时按空快照）」计算；下载 / 双向下载以「本地旧快照与远端快照」计算；「保留较新版本」触发 `Conflict` 或「保留双方副本」时冲突计 1；网络 / 认证等失败不改变摘要；数据包导入不更新摘要。
- **同步审计与诊断导出（DAV-20）**：
  - 每次 WebDAV 操作（连接测试 / 上传 / 下载 / 双向同步 / 首次同步向导）完成后在 `state.json.sync_audit` 追加一条结构化审计记录（最新在前，最多 50 条，仅本机、不进入数据包 / WebDAV 同步）：`timestamp_ms`、`device`（主机名）、`operation`（`test` / `upload` / `download` / `sync` / `wizard`）、`status`（`ok` / `error` / `conflict` / `wizard`）、`duration_ms`、脱敏后的 `remote_url`、`remote_dir`、`scope`、中文摘要与文件级 `files[]`（`action` / `path` / `bytes` / `note`，如 `PROPFIND /apilogue`、`GET manifest.json`、`MKCOL`、`PUT workspace.json · 7492 B`）。审计 URL 复用 `redact_sensitive_url`（userinfo 密码与敏感 Query 值替换为 `***`）。
  - WebDAV 页左列新增「同步审计与诊断」卡片（`DAV-20 · 最近 N / 50 条 · 本机记录`）：`webdav-copy-audit`「复制」、`webdav-export-audit`「导出审计日志」（保存对话框默认 `apilogue-sync-audit.log`）、`webdav-clear-audit`「清空」；列表每项显示 UTC 时间、操作类型、状态胶囊（成功绿 / 冲突琥珀 / 等待选择强调色 / 失败红）、耗时、设备、摘要、文件操作芯片与服务器 / 目录；最多滚动显示 20 条。
  - 导出 / 复制的报告（`build_sync_audit_report`）包含报告头（生成时间 UTC、当前服务器、远程目录、条数、本机设备、脱敏声明）、「同步审计（最新在前）」逐条记录及文件操作明细、「会话同步日志（最新在前，已脱敏）」；明确不包含 WebDAV 密码 / Token / Cookie，测试验证对 URL userinfo 与 `token=` 等敏感 Query 的脱敏。
  - 实机验证（Node WebDAV mock `127.0.0.1:18940/dav`，Basic `alice` / `dav-secret-pass`）：点击「测试连接」与「立即同步」后 `state.json.sync_audit` 记录 2 条（连接测试 PROPFIND 404、双向同步上传含 MKCOL / PUT workspace 7492 B / PUT manifest 204 B），页面卡片显示对应胶囊与文件芯片；点击「复制」后剪贴板得到完整报告文本（含条目、文件操作、会话日志，且不含 `dav-secret-pass`）。
- **同步内容（全选时）**：集合与全部已保存请求、当前工作区请求配置、全部环境（含当前激活环境）、全局变量、可选历史记录；**不参与同步**：主题、WebDAV 连接配置、Cookie Jar。
- **远端布局（DAV-07 / DAV-13 / DAV-23，自动 `MKCOL` 创建目录）**：
  - `<base>/<remote_dir>/manifest.json`：`schema_version`（当前为 6）、`app_version`、`updated_at`（Unix 毫秒）、`device`、`size`、`sha256`（整份快照的规范 JSON SHA-256）、`layout: "split"`、`parts: { "<相对路径>": { "sha256", "size" } }`（旧版 schema ≤ 5 清单无 `layout` / `parts`，按 monolith 读取）
  - `<base>/<remote_dir>/manifest.backup.json`：DAV-23 冗余清单（主清单损坏 / 缺失时回退恢复）
  - `<base>/<remote_dir>/settings.json`：工作区设置块（URL / 方法 / Headers / Body / 授权 / 设置 / 脚本约束 / 激活环境等；集合、环境、全局变量与历史字段清空）
  - `<base>/<remote_dir>/collections/<0000>-<safe-id>.json`：每个集合一个文件（索引为原集合顺序，`safe-id` 仅保留 ASCII 字母数字与 `-_.`）；`environments/<0000>-<safe-id>.json` 同理
  - `<base>/<remote_dir>/globals.json`：全局变量数组；`<base>/<remote_dir>/history.json`：仅在启用历史同步且 `history = Some(...)` 时存在
  - `<base>/<remote_dir>/parts/<sha256>.json`：每个已上传分片的内容寻址备份（DAV-23 恢复用）
  - 旧版 monolith 布局（schema ≤ 5）：`workspace.json`（完整 `SyncSnapshot`，`includes_settings` 标记设置块、`history` 可选；缺集合 / 请求体 / 脚本的旧快照按默认值兼容）与 `snapshots/<sha256>.json` 仍可读取并自动恢复。
- **增量上传与完整性校验**：上传先对比上次 split 清单的分片哈希（未变分片直接复用），仅对变更分片写入 `<路径>` 与 `parts/<sha256>.json`（需要时 `MKCOL collections/ environments/ parts/`），然后写 `manifest.backup.json`、`manifest.json`（主清单为提交点）；下载先读 `manifest.json`（失败回退 `manifest.backup.json`），逐分片校验 SHA-256（失败回退 `parts/<sha256>.json` 并重新校验）后重建快照并校验整体 SHA-256；恢复成功继续同步并在日志 / 审计标记 `RECOVER`，主文件 / 分片与备份均无效时报「数据完整性保护：…本地数据保持不变」或格式错误并拒绝应用；远端 schema 版本高于当前应用时提示升级；旧 monolith 布局按 `workspace.json` → `snapshots/<sha256>.json` 同规则回退。
  - 限制：旧分片文件、旧 `parts/*.json` 与旧 `snapshots/*.json` 不会自动清理；`manifest.backup.json` 与 `manifest.json` 同步更新，若两者都损坏则需重新上传或使用其他设备恢复。
- **冲突策略（DAV-09）**：「冲突时（双向同步内容不同）」提供 4 个可点击 chips（`conflict-policy-{newer|local|remote|both}`）与当前策略说明，选择立即持久化到 `state.json` 的 `webdav.conflict_policy`（旧状态默认 `newer`）：
  - **保留较新版本**（默认）：先将本地勾选模块与远端未勾选模块合并再比较；内容哈希一致 → 无需同步；远端为空 → 上传；远端 `updated_at` 晚于本地 `state.json` 修改时间 → 下载并按范围应用；本地较新 → 上传；时间相同但内容不同 → 提示冲突，需改用「仅上传」或「仅下载」；
  - **本地优先**：内容不同时始终上传本地版本覆盖远端；
  - **远端优先**：内容不同时始终下载远端版本覆盖本地；
  - **保留双方副本**：内容不同时不改动本地也不上传，把远端快照保存为数据目录下的 `sync-conflict-<Unix 毫秒>.json`（可通过数据包/手动迁移恢复），状态显示「冲突 · 已保留双方副本」，稍后可选择「仅上传」或「仅下载」；保存失败时状态报错且两端数据不变。
  - 内容一致 → 无需同步、远端为空 → 上传对全部策略一致；「仅上传」「仅下载」不受冲突策略影响。
- 状态卡、同步日志（时间 / 符号 / 内容，最多保留 50 条，可清空）均为真实结果；下载成功后按勾选范围更新集合树、已打开标签页、工作区输入、环境与全局变量及参数表（未勾选模块与编辑中内容保持不变）。

### 代理与网络设置（SEC-02 / SEC-03）

- 入口：设置侧栏「应用」分组下的 **代理与网络**（`nav-network` / `APILOGUE_START=network`）；设置保存在本机 `state.json` 的 `network` 字段，不随 `.apilogue` 数据包或 WebDAV 同步（代理地址与证书策略因设备而异）。
- **全局 HTTP 代理（SEC-02）**：
  - 模式二选一：**系统代理**（默认；优先使用 PAC 自动配置，其次按 `HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY` 环境变量与 `NO_PROXY` 解析，否则使用系统代理）或 **自定义代理**（填写主机、端口、可选用户名 / 密码，支持 IPv6）；主机只填主机名或 IP，不支持带协议 / 路径 / 空格。
  - 优先级：请求「设置」标签中的 HTTP 代理 > 全局自定义代理 > PAC 自动配置 > 环境变量代理 > 系统代理；`NO_PROXY` / 绕过列表命中时优先直连。
  - 代理认证：用户名 / 密码按 URL userinfo 规则百分号编码并以 Basic 代理认证发送（`Proxy-Authorization`）；只用用户名或同时提供密码，密码在 `state.json` 中加密保存（Windows DPAPI / 其他平台 AES-256-GCM），界面摘要不回显凭据。
  - 配置无效（未填主机、端口不是 1–65535、主机带协议 / 路径 / 空格）时，页面显示琥珀色警告、状态胶囊显示「自定义代理待修正」，发送请求时回退到系统 / 环境代理并在警告条中提示。
  - **绕过列表**：逗号分隔规则（`localhost`、`.internal` 子域、`host:port`、IPv4、`[IPv6]`、`*` 全部直连）；会追加到进程 `NO_PROXY` 规则之后并对其余规则保留，对全局代理、环境变量代理、请求级代理与系统代理均生效。单测覆盖合并与命中直连。
- **TLS / SSL 校验（SEC-03）**：全局开关默认开启，拒绝自签名、过期或主机名不匹配的 HTTPS 证书；关闭后单次发送与集合运行器的主请求都会接受无效证书（红色 `danger_soft` 警示与状态栏「TLS 校验已关闭」）。全局开启时仍可在单个请求「设置 → 校验 TLS / SSL 证书」中关闭；全局关闭时请求级开关无法恢复校验。请求级提示已同步说明全局开关关系。
- **生效范围**：单次发送、最终请求预览和集合运行器使用 `effective_proxy_for_request` + PAC 与 `verify_tls && network.verify_tls`；WebDAV 同步复用全局自定义代理 / PAC / 绕过列表（`WebDavClient::new_with_proxy`）；`pm.sendRequest` 与在线更新弹窗仍使用各自默认的系统 / 环境代理与 TLS 校验。
- **实机验证**：本地 mock 代理（127.0.0.1:18280，记录请求行与 `Proxy-Authorization`）与目标服务（127.0.0.1:18281）：在界面选择自定义代理并填写主机 / 端口 / `alice` / `s3cret:p@ss` → `state.json` 中密码为 `enc:v1:` 密文；清空 `NO_PROXY` 环境变量后发送 `http://127.0.0.1:18281/hello`，请求到达代理（`POST http://127.0.0.1:18281/hello HTTP/1.1`，`Basic YWxpY2U6czNjcmV0OnBAc3M=`），响应显示 `{"via":"proxy"}`；在绕过列表加入 `127.0.0.1` 后同一请求直连目标并显示 `{"via":"target"}`；全局 TLS 开关关闭 / 开启时状态栏与页面警示同步并持久化。

### 代理自动配置 PAC（SEC-10）

- **配置项**：「代理与网络」页全局代理卡新增 `PAC 自动配置（可选，留空自动读取系统 PAC）` 输入（`network_pac_input`）与「选择文件…」（`network-pac-pick` → `pick_network_pac_file`）；支持 `http(s)://` PAC URL（5 秒下载超时，本地缓存 60 秒）或本地 `.pac` / `.js` 文件路径。留空时在 Windows 上通过 `advapi32!RegGetValueW` 读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings` 的 `AutoConfigURL`。仅系统代理模式生效；`pm.sendRequest` 仍用系统栈默认。
- **解析与沙箱（`apilogue-script/src/pac.rs`）**：`evaluate_pac_script(script, url) -> Result<String, String>` 在全新 QuickJS 运行时中执行（16 MB 内存上限、3 秒中断超时），注入标准 PAC 辅助函数 `isPlainHostName` / `dnsDomainIs` / `localHostOrDomainIs` / `dnsDomainLevels` / `shExpMatch` / `dnsResolve` / `isResolvable` / `myIpAddress` / `isInNet` / `weekdayRange` / `dateRange` / `timeRange`，调用 `FindProxyForURL(url, host)` 返回原始指令字符串（缺少函数 / 语法错误 / URL 无法解析均返回中文错误）。
- **指令解析与缓存（`apilogue-http`）**：`parse_pac_result` 取第一条受支持指令：`DIRECT` → `PacDecision::Direct`，`PROXY` / `HTTP host:port` → `http://host:port`，`HTTPS host:port` → `https://host:port`；`SOCKS*` / 未知指令跳过，无可用指令返回含原因的错误。`fetch_pac_script` 读取本地文件或下载远程脚本；`url_bypasses_proxy(url, extra_bypass)` 复用 `NO_PROXY` / 绕过列表匹配；`reqwest_proxy_from_url` 供 WebDAV 复用（含 `user:pass@` 百分号解码 Basic 认证）。
- **请求应用（`app.rs`）**：`resolve_pac_script`（显式 `pac_url` 优先，否则 `system_pac_url`，缓存 60 秒）→ `apply_pac_script_to_prepared(script, bypass, prepared)`：已有请求 / 全局自定义代理或绕过列表命中时不覆盖；`DIRECT` 向 `proxy_bypass` 追加 `*` 强制直连（覆盖环境代理）；`Proxy` 写入 `prepared.proxy`；PAC 加载 / 执行 / 指令失败返回中文警告并回退系统 / 环境代理。`apply_network_pac` 接入 `send_request`、`build_request_preview`；集合运行器在 `run_next_runner_job` 预取 PAC 脚本并在后台 `execute_runner_request` 的 `prepare` 后按实际 URL 求值（警告写入 Runner Console）；`webdav_proxy_config` 供 WebDAV 构建 `WebDavProxyConfig { direct, proxy }`（绕过 → 全局自定义 → PAC → 默认）。
- **WebDAV 复用**：`apilogue-sync` 新增 `WebDavProxyConfig` 与 `WebDavClient::new_with_proxy(cfg, proxy_cfg)`（`direct` 调 `no_proxy()`，`proxy` 调 `apilogue_http::reqwest_proxy_from_url`）；`webdav_test / upload / download / sync` 在 UI 线程计算 `webdav_proxy_config` 后传入后台任务。
- **测试**：script `pac_helpers_and_find_proxy_for_url_are_evaluated`（`isPlainHostName` / `dnsDomainIs` / `shExpMatch` / `isInNet`、DIRECT / PROXY 结果、缺少 FindProxyForURL / 语法错误 / 非法 URL）；http `pac_directives_parse_fetch_and_bypass_matching`（PROXY / HTTP / HTTPS / DIRECT、SOCKS 跳过与无可用指令错误、本地 PAC 读取与缺失错误、绕过匹配）；app `pac_script_resolution_sets_proxy_or_direct_and_reports_warnings`（Proxied / DIRECT 追加 `*` / 显式代理优先 / 绕过跳过 / 非法脚本与 SOCKS 警告 / 本地 pac_url 解析）；sync `webdav_client_sends_requests_through_configured_proxy`（本地监听作为代理捕获 `PROPFIND http://dav.example.invalid/...` 绝对 URL、207 连接测试、非法代理地址 Config 错误）；storage 网络设置往返断言 `pac_url`。
- **实机验证**：本地 Node 脚本提供 PAC（`18510`，对 `http://127.0.0.1:18512/direct*` 返回 `DIRECT`，其余返回 `PROXY 127.0.0.1:18511`）、代理（`18511`）、目标（`18512`）与环境代理（`18513`）。预置 `network.pac_url = http://127.0.0.1:18510/proxy.pac` 并清空 `NO_PROXY`：发送默认 `POST /v1/users` 时 PAC 被拉取，代理日志出现 `POST http://127.0.0.1:18512/v1/users`，目标日志无 `/v1/users`；第二组预置 URL `http://127.0.0.1:18512/direct` 并设置 `HTTP_PROXY=http://127.0.0.1:18513`，PAC 返回 `DIRECT` 后请求直达目标（目标日志出现 `POST /direct`，环境代理日志为空）。网络页截图确认 PAC 输入框、选择文件按钮、当前生效配置 PAC 行与规则卡更新正常。
- **限制**：PAC 仅支持 `PROXY` / `HTTP` / `HTTPS` / `DIRECT`（不支持 SOCKS 代理）；`weekdayRange` / `dateRange` / `timeRange` 简化为恒真；PAC 远程脚本 60 秒缓存；在线更新弹窗仍为静态 UI，未接入真实下载代理。

### 危险协议保护（SEC-09）

- **默认拦截**：`apilogue_core::prepare` 仅接受 `http` / `https` URL；`file://`、`data://`、`javascript:` 等协议返回 `PrepareError::UnsupportedScheme`，中文文案「已拦截危险协议 `{scheme}://`（SEC-09）：默认仅允许 http / https 请求；如确需测试，请在「设置 → 代理与网络」开启「允许非 http / https 协议（不推荐）」」。发送请求与「最终请求预览」在准备阶段即显示该错误且不发出网络请求。
- **显式确认**：`NetworkSettingsData.allow_dangerous_protocols`（默认 `false`，仅本机 `state.json`）、`RequestSpec.allow_dangerous_protocols` 与「代理与网络」页「危险协议保护」卡片（`SEC-09`，开关 `network-allow-dangerous`）。开启后显示 `danger_soft` 红色警示与 Error Toast，发送 / 预览 / 集合运行器在 `prepare` 阶段放行并附 SEC-09 警告；`apilogue_http::send` 仍在传输层最终拒绝（`无法发送 \`{scheme}://\` 请求：底层 HTTP 客户端仅支持 http / https（SEC-09 危险协议防护）`），底部 HTTP 客户端始终不会访问本地协议。
- **脚本与重定向**：QuickJS 沙箱无文件系统 / 系统命令访问；`pm.sendRequest` 在任何网络设置下都经 `restricted_url_scheme` 拦截并返回中文错误（`SEC-09：已拦截危险协议 \`{scheme}://\`；pm.sendRequest 仅允许 http / https 请求`）。重定向目标为本地 / 内网地址时继续显示既有安全提示，非 http/https 重定向协议被拒绝。
- **测试**：core `prepare` 测试扩展（`file://` / `data://` 默认拒绝与中文文案、显式允许后放行并带警告、`restricted_url_scheme` 辅助）；http `dangerous_url_schemes_are_rejected_by_http_transport`；script `pm_send_request_blocks_dangerous_url_schemes`；storage 网络设置往返断言 `allow_dangerous_protocols`。
- **实机验证**：本地 Node mock（`127.0.0.1:18995/health`），预置 `file:///C:/Windows/win.ini` 与健康检查两个请求。默认状态下发送返回「已拦截危险协议 `file://`…」且「最终请求预览」显示同样的 `请求无法准备` 红条；在「代理与网络」页滚动到底部点击「危险协议保护」开关后 `state.json.network.allow_dangerous_protocols=true`、卡片变为红色警示与 Error Toast；回到工作区再次发送该请求，顶部出现 SEC-09 警告条，响应区显示传输层拒绝「无法发送 `file://` 请求：底层 HTTP 客户端仅支持 http / https（SEC-09 危险协议防护）」；第二个健康检查请求返回 200 并写入历史与 mock 日志。
- **限制**：显式开启仅解除应用层 `prepare` 拦截，底层客户端仍无法发送非 http/https 请求；`pm.sendRequest` 不受开关影响；WebDAV / WebSocket / SSE 页各自校验协议。

### 凭据加密存储（SEC-01 / DAV-03）

- `state.json` 中的敏感字面量在写盘前统一加密为 `enc:v1:<base64>`，加载时透明解密回内存使用：
  - WebDAV 密码；
  - 全局代理认证密码（SEC-02）；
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
- **重定向链 Set-Cookie 立即生效**：主请求（`apilogue-http::send_internal`）与脚本辅助请求 `pm.sendRequest`（`apilogue-script::native_send_request`）都在每一跳响应后解析 `Set-Cookie` 到本次请求链的临时 Cookie 罐（主请求还同步写入最终 `set_cookies` / 应用 Cookie Jar），在跟随重定向到下一跳前刷新 `Cookie` 头：
  - 同名 Cookie 用服务器最新值覆盖（包括此前手动或全局 Jar 注入的同名项），其它手动 `Cookie` 项保留，缺失名称追加；跨域重定向仍按原规则移除 `Authorization` / `Cookie` / `Proxy-Authorization` / `Host`，随后只按目标 URL 重新附加匹配的临时 Cookie（不泄漏原域 Cookie）；
  - `pm.sendRequest` 改用 `Policy::none()` 手动跟随最多 10 跳：支持 303 与 301/302 POST→GET、移除 body 与 Content-* 头、307/308 保留方法与 body、相对 Location 解析、拒绝非 http(s) 目标、总超时跨跳累计、跨域剥离敏感头，结束后再把临时罐同步回 `ScriptOptions.cookie_jar`；
  - 测试：http `redirect_hop_set_cookie_is_applied_to_the_next_hop`（302 返回 `sid=hop-cookie` / `theme=dark`，下一跳请求头包含两者且保留 `manual=keep`）；script `pm_send_request_applies_redirect_hop_set_cookie`（`pm.sendRequest` 重定向后下一跳 Cookie 含 `sid=hop-cookie` / `theme=dark` 且无 Authorization 泄漏）；
  - 实机验证：Node mock `127.0.0.1:18870/start` 返回 `302 Location: /next` + `Set-Cookie: sid=hop123; Path=/`，`/next` 返回请求 Cookie JSON；工作区发送后最终响应体包含 `{"cookie":"sid=hop123"}`。
- **已知限制**：脚本 `pm.sendRequest` 已复用 Cookie Jar 与超时配置、`pm.cookies` 可读取响应 Cookie（SCR-19），`pm.execution.setNextRequest` / `skipRequest` 流程控制在集合运行器中生效（SCR-09 / RUN-05）；重定向临时 Cookie 不写盘，仅用于本次请求链；`pm.sendRequest` 重定向最多 10 跳。

### 集合树与多标签页已可交互

- **内置示例集合**：首次启动（或从旧版 `state.json` 升级）会创建「用户服务（4）」「订单服务（3）」「认证接口（2）」共 9 个真实 HTTP 请求；旧版工作区 URL / Headers / Body / 授权 / 设置会迁移进「创建用户」请求，不丢失原有编辑内容。默认打开「创建用户 / 获取用户列表 / 获取用户详情」三个标签，当前激活「创建用户」。
- **集合树**：
  - 集合行：点击展开 / 折叠（箭头切换）、终端图标打开「集合配置」弹窗（脚本 / 变量 / 授权 / 描述四个标签，有脚本时图标高亮）、`+` 在该集合新增根级请求、文件夹图标新建根级文件夹、铅笔内联重命名、垃圾桶删除集合（同集合内已打开的标签一并关闭，自动切换到相邻标签）。
  - **集合配置（COL-06）**：弹窗顶部标签切换 **脚本 / 变量 / 授权 / 描述**，底部「保存配置」一次性写入 `CollectionData` 并持久化：
    - **脚本**：集合级 Pre-request 与 Tests/Post-response 脚本（执行顺序 集合 → 外层文件夹 → 内层文件夹 → 请求）；
    - **变量**：集合变量表（启用勾选、变量名、值、可切换 Secret 并掩码显示、说明、删除、添加变量），优先级 **全局 < 集合 < 环境**，请求 URL / Headers / Body / 授权 / 脚本均可通过 `{{变量名}}` 引用；脚本中 `pm.collectionVariables.get/set/unset/has/clear` 的修改会写回所属集合并持久化，`pm.variables.get` 优先级 local > iterationData > environment > collection > globals；内置示例集合自带 `user_id` / `order_id` / `refresh_token`（Secret）演示集合变量；
    - **授权**：无授权 / Bearer Token / Basic Auth / API Key（Header 或 Query）/ OAuth 2.0 / Digest Auth / Hawk / NTLM / JWT Bearer / OAuth 1.0a / AWS SigV4，字段支持 `{{变量}}`；请求的授权方式为 **「继承文件夹 / 集合」**（新建请求默认）时发送请求、集合运行器与「复制为 cURL」按 最近文件夹 → 上级文件夹 → 集合 的顺序解析；请求授权标签可切换为无授权或任意独立授权覆盖，并显示当前继承来源（文件夹 / 集合）与授权摘要；
    - **描述**：Markdown 文本说明（仅本地保存、随同步 / 数据包迁移，并导出到 Postman `info.description`）。
  - **授权继承（REQ-14）**：`FolderData.auth` 保存文件夹级授权（默认 `none` / `inherit` / 空均表示继承上级，兼容旧状态）；文件夹配置弹窗新增「授权」标签，提供「继承上级 / Bearer Token / Basic Auth / API Key / OAuth 2.0 / Digest Auth / Hawk / NTLM / JWT Bearer / OAuth 1.0a / AWS SigV4」选项，支持 OAuth2 交互式授权码 / 设备码流程与令牌缓存；解析规则为**请求显式授权 > 最近配置授权的文件夹（由内向外）> 集合授权**，嵌套文件夹、请求编辑器的继承摘要、发送 / 运行器 / 最终请求预览 / 代码片段 / cURL 导出全部使用同一解析。文件夹授权的凭据字段随 `state.json` 以 `enc:v1:` 加密，数据包脱敏与 Git 镜像同样清空；集合配置弹窗与文件夹配置弹窗的授权面板统一复用同一组输入与校验。新增单测：app `folder_auth_inheritance_resolves_nearest_folder_then_collection`、storage `folder_auth_roundtrips_encrypts_credentials_and_defaults_to_legacy_compat` 与 bundle `bundle_scrubs_and_keeps_folder_auth_credentials_with_export_option`。
  - 当活动请求所属集合的配置在弹窗中保存后，直接再次发送即可生效；集合变量 / 授权 / 描述随 `state.json`、WebDAV 同步、`.apilogue` 数据包与 Postman Collection 导出 / 导入完整保留。
  - **嵌套文件夹（COL-02，文件夹 CRUD）**：集合下按顺序渲染根级文件夹与根级请求；文件夹行显示箭头 / 文件夹图标 / 名称，可点击折叠 / 展开（`collapsed_folders`，持久化到 `layout.json`，COL-11），内部递归渲染子文件夹与所属请求（逐级缩进）。文件夹行按钮：终端（打开「文件夹配置」弹窗，含脚本 / 授权 / 描述三个标签，编辑文件夹级 Pre-request / Tests、覆盖授权与描述）、`+`（在文件夹内新增请求并打开）、文件夹图标（在文件夹内新建子文件夹）、铅笔内联重命名、垃圾桶删除文件夹（递归删除所有子文件夹与其中的请求，关闭对应标签并在当前请求被删时切到相邻标签）。名称冲突时新建文件夹自动追加序号；新建子文件夹自动展开父级；`RequestData.folder_id` 记录归属，文件夹与请求随 `state.json`、WebDAV 同步及 `.apilogue` 数据包导入导出。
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
- 工作区底部状态栏显示 `Ctrl+Enter 发送 · Ctrl+S 保存 · Ctrl+N 新建请求` 提示（绑定被自定义后随实际绑定动态更新）。

### 快捷键自定义（UX-06）

- **入口**：设置页侧栏「应用 → 快捷键」（`nav-shortcuts`）/ `APILOGUE_START=shortcuts`；页头显示「已自定义 N / 5」胶囊与「恢复全部默认」按钮，状态栏显示「快捷键 5 个 · 已自定义 N」。
- **可自定义动作（5 个）**：全局快捷键「全局搜索与命令面板」（默认 `Ctrl+K`）、「跨集合查找与替换」（默认 `Ctrl+Shift+F`）；工作区快捷键「发送当前请求」（默认 `Ctrl+Enter`）、「保存当前请求」（默认 `Ctrl+S`）、「新建请求」（默认 `Ctrl+N`）。Windows / Linux 主修饰键显示 `Ctrl`，macOS 显示 `Cmd`。
- **修改绑定（录制模式）**：点击动作行的「修改」进入录制（行高亮为薄荷绿 +「请按下新快捷键…」+「取消」按钮，反馈条显示当前绑定与提示）；按下新组合键即保存并弹出 Toast「快捷键已更新：{动作} → {新绑定}」，行变为「已自定义」并出现「恢复默认」按钮。按 Esc 取消；单独按修饰键 / CapsLock 会被忽略，缺少主修饰键、无效按键（如 Escape / 纯字母组合）在红条中给出中文原因并继续等待录制。
- **冲突检测**：新组合与其它动作当前绑定（含其默认值或已保存的自定义值）相同时拒绝保存并显示红色反馈条与错误 Toast「无法将「动作」设为 组合：该组合已被「其它动作」使用（当前 …）」，原绑定保持不变。
- **恢复默认**：行内「恢复默认」仅清除该动作的自定义；页头「恢复全部默认」清空全部自定义。切到默认组合会自动移除该项覆盖。
- **持久化**：自定义仅保存在本机 `state.json` 的 `shortcut_bindings`（动作 id → 规范化字符串如 `primary+shift+s`），不进入 `.apilogue` 数据包、WebDAV 同步或 Git 镜像；加载时清洗未知动作、非法值、等于默认值的项以及与其他动作冲突的覆盖（先到先得，其余保持默认）。
- **动态展示**：标题栏搜索框键帽提示、工作区状态栏提示、首次启动引导快捷键清单、跨集合查找替换弹窗页脚与数据页自动备份说明均读取当前生效绑定；工作区快捷键仅在工作区且无弹窗遮挡时生效，全局搜索 / 查找替换在任意页面可用。
- **实现**：`shortcuts.rs` 的 `ShortcutAction` / `KeyBinding`（`primary/shift/alt/key` 规范化、`canonical()`、`parse_canonical()`、`label_for(platform)`、`matches()`）、`find_binding_conflict`、`normalize_saved_bindings`；App 字段 `shortcut_bindings` / `shortcut_recording` / `shortcut_feedback` / `root_focus`，方法 `shortcut_binding` / `shortcut_display` / `start_shortcut_recording` / `cancel_shortcut_recording` / `apply_shortcut_binding` / `reset_shortcut_binding` / `reset_all_shortcuts` / `handle_shortcut_recording_key` / `run_shortcut_action`；根 `on_key_down` 在 IME 过滤之前优先捕获录制按键，并在录制开始时将焦点移至根（`.track_focus(&self.root_focus)`），保证点击「修改」按钮后按键可被捕获。设置页 `screens/shortcuts.rs` 卡片分组展示动作、说明、分段键帽与操作按钮，底部为绑定规则卡。
- **单测**：`shortcuts::tests::shortcut_bindings_normalize_format_parse_and_detect_conflicts`（默认绑定与平台标签、`Return` / 大小写归一化、规范化往返、非法绑定中文错误、修饰键精确匹配、默认 / 自定义冲突、持久化覆盖清洗）；storage `save_load_roundtrip` 断言 `shortcut_bindings` 往返。
- **实机验证**（`APILOGUE_START=shortcuts`，临时数据目录，Node mock `127.0.0.1:18960/health`）：
  - 初始页面 5 个动作按全局 / 工作区分组显示默认键帽，页头「已自定义 0 / 5」，状态栏「快捷键 5 个 · 已自定义 0」。
  - 点击「保存当前请求 → 修改」后按 `Ctrl+Shift+S`：Toast「快捷键已更新：保存当前请求 → Ctrl+Shift+S」，行显示 `Ctrl Shift S` /「已自定义」/「恢复默认」，`state.json.shortcut_bindings.save_request = "primary+shift+s"`。
  - 录制「发送当前请求」后按 `Ctrl+N`：红条与错误 Toast 提示与「新建请求」（当前 `Ctrl+N`）冲突，未写入 `send_request`、原绑定仍为 `Ctrl+Enter`。
  - 录制「全局搜索与命令面板」为 `Ctrl+Shift+K`，`state.json.shortcut_bindings.global_search = "primary+shift+k"`。
  - 重启进入工作区：状态栏显示 `Ctrl+Enter 发送 · Ctrl+Shift+S 保存 · Ctrl+N 新建请求`；点击 URL 输入框后按旧 `Ctrl+S` 无保存 Toast，按新 `Ctrl+Shift+S` 弹出「已保存当前请求与工作区」；按新 `Ctrl+Shift+K` 打开命令面板而旧 `Ctrl+K` 不再触发；按 `Ctrl+Enter` 发送成功（mock 返回 200 `{"ok":true,"via":"ux06"}`，服务器日志 `GET /health`）。
  - 回到快捷键页：单行「恢复默认」仅清除保存覆盖（保留全局搜索自定义）；「恢复全部默认」清空 `shortcut_bindings`，反馈「已将全部快捷键恢复为默认绑定」并弹出 Toast。
- **限制**：仅支持主修饰键 + 可选 Shift / Alt 与字母、数字、Enter、F1–F12（不支持纯功能键或双击组合、无冲突自动交换）；仅覆盖应用级 5 个动作，菜单栏动作（UX-21）与弹窗内局部按键不参与自定义；自定义为本机设置，不随数据包 / WebDAV 同步。

### 重复发送策略与取消请求（REQ-28 / RES-09）

- **重复发送策略**：请求「设置」标签底部新增「重复发送（同一请求仍在等待响应时）」两个 chip：`setting-duplicate-cancel`「取消前一次」（默认）与 `setting-duplicate-parallel`「并行发送」，选择持久化到本机 `state.json.duplicate_send_policy`（`cancel_previous` / `parallel`）。等待响应期间发送按钮保持可点击：取消前一次模式显示「重新发送」，并行模式显示「并行发送」。
  - **取消前一次（默认）**：再次点击发送会取消仍在等待的前一次请求（标记该次运行取消，结果被丢弃、不写历史、不执行 Tests、不更新响应），并立即开始新请求。
  - **并行发送**：允许同一请求同时发送多次；每次运行拥有独立 run id，仅最新一次发起且非取消的运行更新响应区、测试结果与 Console，较早发起的并行运行在完成时只写入历史（不覆盖响应、不执行 Tests 脚本）。
- **取消请求（RES-09）**：请求 Loading 时响应头部显示「取消请求」按钮（`res-cancel`），按 Esc（无其他弹窗/浮层时）也可取消当前标签页在途请求。取消后响应区进入「已取消」状态（琥珀色 pill + Stop 图标 +「请求已取消」卡片与提示），清理当前标签页测试结果；后台阻塞 HTTP 线程可能仍会在稍后结束，但结果与 Cookie 回写会被忽略，也不会写入历史。响应头取消按钮与响应区同时受当前请求标签页独立状态约束。
- **多标签页请求状态独立**：每个请求标签页单独保存响应 / 测试结果 / Console / 预览图 / 保存状态（`TabResponseState` 按请求 id 映射）。在标签 A 请求仍在等待时切换到标签 B，B 显示自己的响应状态（首次为示例空态）并可独立发送；切回 A 可看到其仍在加载或已完成的结果，A 在后台完成后若用户不在该标签，结果会写入 A 的缓存并在切回时展示，同时立即写入历史。
- **实现**：`DuplicateSendPolicy::{CancelPrevious, Parallel}`（`ALL / id / label / description / from_id`）；`send_result_disposition(cancelled, is_latest) -> SendResultDisposition::{Ignore, HistoryOnly, Apply}`；`send_request` 每次递增 `request_run_seq` 作为 run id，记录 `active_request_runs`（每标签最新 run）与 `cancelled_request_runs`；回调按 disposition 忽略取消结果 / 仅写历史 / 完整应用；切换与关闭标签时通过 `load_tab_into_editor` / `discard_tab_state` / `restore_tab_response` 保存、恢复或清理标签状态；关闭活动标签会取消该标签在途 run。
- **实机验证**（Node 延迟 mock `127.0.0.1:18920`，请求 A `/slow?ms=4000&tag=a`、请求 B `/slow?ms=100&tag=b`）：
  - 点击发送后 350ms 点击「取消请求」：响应显示「已取消 / 请求已取消」，`state.json` 历史保持 0 条；2.2 秒后保持取消（后台结果被忽略）。
  - 取消前一次：发送后 250ms 再次点击「重新发送」，服务器收到 2 个请求，最终响应显示第二次结果（`hit: 4`），历史仅 1 条。
  - 并行发送：设置页切换「并行发送」后 `state.json.duplicate_send_policy=parallel`；连续发送两次，服务器请求重叠执行（`recv hit 5/6`、`done 5/6`），历史 2 条，响应区显示最新一次结果（`hit: 6`）。
  - 多标签页：标签 A 发送（4000 ms 延迟）后切到标签 B，B 保持自己的示例响应而非 A 的加载态；B 发送 100 ms 请求成功；切回 A 仍显示加载中，随后 A 完成；再切回 B 仍保留 B 的成功响应（`tag: "b"`），历史 2 条。
- **限制**：阻塞式 HTTP 请求无法强行中断 TCP 连接，取消为逻辑取消（忽略后台返回结果，不写入历史 / 响应 / Cookie）；并行模式仅最新一次发起的结果更新响应区，较早结果只进历史；取消不产生历史条目。

### 环境与变量已可交互

- 左侧「环境」页进入（或工作区右上角环境快速查看器 →「管理环境」）；首次启动内置 3 个环境（开发环境 / 预发布环境 / 生产环境），侧栏列出全部环境与全局变量数。
- **环境 CRUD（ENV-01）**：侧栏环境标题 `+` 新建空环境并切换过去；环境行的铅笔内联重命名（Enter 或失焦提交）、复制图标或顶部「复制环境」按钮复制环境（含全部变量，名称加「副本」并切换过去）、垃圾桶删除环境（仅剩 1 个环境时隐藏删除按钮；点击后先弹出统一确认弹窗，显示环境名称与变量数量，确认后才删除并自动切到相邻环境）；新环境与全部环境一起随 `state.json`、WebDAV 同步。
- 点击环境行**切换当前激活环境**：变量表、作用域计数、实时预览、工作区 `{{变量}}` 解析立即按新环境生效并保存。
- 点击侧栏「全局变量」进入**全局变量编辑模式**（标题显示「全局作用域」）：同样可编辑 / 新增 / 删除 / 启用 / Secret 切换；全局变量在所有环境可用，同名变量会被环境变量覆盖。
- 变量表支持：这是可直接编辑的输入框（变量名 / **初始值（持久化）** / **当前值（本地）** / 说明）、启用勾选、点击类型标签切换「默认 / Secret」、点击垃圾桶删除、右上角「新增变量」或表尾「添加变量」。
- **初始值 / 当前值（ENV-10）**：
  - `VariableData` 新增 `initial_value: Option<String>`（serde default + 省略序列化；`None` 表示旧数据回退到 `value`），并提供 `initial()`（返回持久化初始值，缺失时回退当前值）与 `has_local_override()`。
  - 运行时 `{{变量}}` 解析、实时预览、脚本变量、运行器、作用域解析预览全部使用**当前值** `value`；`.env` / Postman Environment 导出、集合导出 Postman 变量与数据包 `.apilogue` / Git 友好镜像使用**初始值**（`initial_value`，缺失回退当前值），脱敏判断同样基于初始值；Secret 变量的初始值与当前值在 `state.json` 中均使用 `enc:v1:` 加密（`secrets.rs`），数据包脱敏 / Git 镜像会同时清空 Secret 的当前与初始值。
  - 环境页变量表拆分为「初始值（持久化）」与「当前值（本地）」两列（各 140px，Secret 行两者均掩码 + 眼睛按钮）；集合配置弹窗变量表同样拆分（各 110px）。`EnvVarRow` 新增 `initial: Entity<InputState>`；`rebuild_env_rows` / `push_collection_var_row` / `current_env_variables` / `current_collection_variables` 双字段读写并随 `Blur` 持久化。编辑当前值不影响初始值；编辑初始值直接更新持久化基线。
  - 批量编辑（ENV-03）：值被修改时同步写入 `value` 与 `initial_value`；保持 Secret 掩码占位不变时两者都保持不变。
  - 测试：app `env10_initial_value_is_used_for_exports_and_batch_edit_updates_it`（导出取初始值、Secret 掩码、旧数据回退、`has_local_override`、Postman / `.env` 导出、批量编辑更新初始值并保留掩码 Secret）；storage `variable_initial_and_current_values_roundtrip_and_secret_initial_is_encrypted`（Secret 当前 / 初始值密文落盘与解密往返、非 Secret 保留、旧 JSON 缺字段兼容）。
  - 实机验证（`APILOGUE_START=env`，预置 `base_url` 当前 `http://127.0.0.1:18993` / 初始 `https://api.example.com`、Secret `api_key` 当前 `current-secret-value` / 初始 `initial-secret-value`、旧数据 `legacy_var=legacy-current`）：变量表显示「初始值（持久化） / 当前值（本地）」两列，旧数据两列均显示 `legacy-current`，Secret 两列均掩码，右侧实时预览解析使用当前值 `http://127.0.0.1:18993/...`；点击「导出 .env」得到 `base_url=https://api.example.com`、`api_key=***`、`legacy_var=legacy-current`（使用初始值并默认脱敏，不含当前值）。
  - 限制：WebDAV / 同步快照与 `.apilogue` 应用仍直接携带并覆盖两字段（同步下载会用远端快照的值作为本地当前值，不单独保留本机当前值覆盖）；批量编辑只修改行值无法单独编辑初始值。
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

### 请求体边界处理（REQ-25）

- **多文件 form-data**：
  - form-data 文件字段支持一行一个文件，也可在同一行使用「选择」系统文件框一次选择多个文件：首个文件写入当前行，其余文件自动追加为**同名字段（key 相同）的后续文件行**，选中后弹出「已选择 N 个文件（追加为同名字段行）」Toast 并标记未保存。
  - 支持一次拖入多个文件：`drop_file_on_form_row` 在目标文件行写入首个文件并把其余文件插入为同名字段行；`drop_file_on_form_body` 优先填充首个文件行（多文件同样追加），无文件行时按拖入顺序创建同名字段 `file` 的多行。底层纯函数 `apply_form_file_paths(fields, index, paths)` 负责替换目标行并插入附加行（目标行置文件 / 启用），单测 `form_file_multi_selection_appends_same_name_rows` 覆盖。
  - 发送与最终请求预览复用 `prepare` 的 multipart 构建：同名字段可生成多个 `Content-Disposition: form-data; name="attachments"; filename="…"` part。
- **超大文件提示**：`apilogue-core` 新增 `LARGE_BODY_FILE_WARN_BYTES = 25 * 1024 * 1024` 与纯函数 `large_file_warning(subject, path, size)`；`prepare` 在读取 form-data 文件字段与 binary 请求体前通过 `metadata` 校验大小，超过 25 MB 时追加警告「文件字段 `name`：文件 `path` 较大（27.00 MB），已完整读入内存，上传可能较慢或失败」（二进制为「二进制请求体：文件 …」），仍照常读取发送；警告在发送后的顶部警告条与「最终请求」预览的黄色警告区展示（顶部警告条文案由「未定义变量：…」改为通用「警告：…」并用分号连接多条）。
- **缺失文件 / 路径失效提示**：空路径文件字段沿用警告「文件字段 `x` 未选择文件，已忽略」；binary 空路径返回 `PrepareError::EmptyFile`；缺失 / 不可读路径返回 `PrepareError::FileRead` 中文错误（含路径与原因）。
- **自定义 Content-Type 与重复 Header**：
  - `prepare` 仅在没有 `Content-Type` 头时自动补充默认类型；raw / form-data / urlencoded / binary 已存在自定义 Content-Type 时一律保留（例如 `multipart/form-data; boundary=custom-boundary` 不会被自动 boundary 覆盖，实际发送使用用户提供的 header）。
  - 重复 Header（如两行 `X-Tag: alpha` / `X-Tag: beta`）在 `prepare` 中按原顺序全部保留；`apilogue-http::header_map` 使用 `HeaderMap::append` 而非覆盖，传输层同样保留全部同名头。
- **测试**：core `large_body_file_warning_threshold_and_duplicate_headers_custom_content_type`（阈值边界与提示文案、重复 Header、自定义 Content-Type、多文件同名字段、urlencoded / binary 自定义 Content-Type）；http `header_map_preserves_duplicate_headers_and_custom_content_type`；app `form_file_multi_selection_appends_same_name_rows`。
- **实机验证**（Node mock `127.0.0.1:18950/upload`）：预置 form-data 请求含 `title=report` 与两个同名字段 `attachments`（27.0 MB `big.bin` + `small.txt`）、Headers `Content-Type: multipart/form-data; boundary=req25-boundary`、`X-Tag: alpha`、`X-Tag: beta`：点击「最终请求」预览显示自定义 Content-Type、两行 X-Tag、28,312,168 字节二进制 Hex 预览与黄色警告「文件字段 `attachments`：文件 `…\big.bin` 较大（27.00 MB），已完整读入内存，上传可能较慢或失败」；点击发送后服务器收到 `x_tags=["alpha","beta"]`、`content_type="multipart/form-data; boundary=req25-boundary"`、`custom_boundary=true`、`attachment_parts=2`、`has_big=true`、`has_small=true`，响应 200。
- **限制**：最终请求预览仍按需把文件读入内存以生成预览；多文件选择追加到同一字段的后续行，不会自动压缩为单行多文件；重复 Header 的显示 / 编辑仍为文本行（无独立表格批量编辑）。发送时的流式上传见下方 REQ-26。

### 大文件流式上传（REQ-26）

- **流式请求体模型（`apilogue-core`）**：`StreamPart::{Bytes(Vec<u8>), File { path, len }}` 与 `StreamBody { parts, total_len }`；`RequestSpec.stream_files: bool`（默认 `false` 保持预览 / 片段等调用方内存读取），`PreparedRequest.stream_body: Option<StreamBody>`。
- **`prepare` 流式分支**：`stream_files = true` 时对 `Body::Binary` 仅校验 `metadata.is_file()` 并记录路径 + 长度（`body = None`，不再 `fs::read` 整文件），对 `Body::FormData` 走 `build_stream_multipart`：文本字段为字节 part，文件字段只记录路径 + 长度，按 part 元数据（名称 / 文件名 / 文本 / 文件路径 + 长度）计算 FNV boundary，生成的 `StreamBody` 总长度即 `Content-Length`；缺失文件 / 目录仍返回 `PrepareError::FileRead`；大文件（>25 MB）警告文案改为「将使用流式上传（不整文件读入内存，可查看进度并取消）」。
- **传输层流式读取（`apilogue-http`）**：`UploadReader` 按 part 逐个读取（`Bytes` 直接拷贝 / `File` 懒打开并分块读取），通过 `reqwest::blocking::Body::sized(reader, total_len)` 发送并设置 `Content-Length`；每次读取累加 `UploadControl` 的 `uploaded`，检查 `cancel` 标志后立即以 `ErrorKind::Interrupted` 中止并映射为 `HttpError::Cancelled`（中文「上传已取消」）；重定向 307/308 可重建 reader 重发，303/GET 降级时清除流式 body。
- **进度 / 取消控制**：`UploadControl { total, uploaded, cancel, finished }` 提供 `new / total / uploaded / percent / is_cancelled / cancel / is_finished / finish` 与 `send_with_upload_control(req, control)`；原有 `send` / `send_with_limit` 签名不变，内部仍对 `stream_body` 流式发送。
- **App 接入（`app.rs`）**：`send_request` 设置 `spec.stream_files = true`（集合运行器 `execute_runner_request` 同样流式发送文件）；准备成功后若 `prepared.stream_body` 存在则创建 `UploadControl` 存入 `upload_control` / `upload_run_id`；后台任务调用 `send_with_upload_control` 并在结束时 `finish()`；额外轮询任务每 80 ms 刷新一次 Loading 状态驱动进度重绘（请求完成 / 取消 / 非当前运行自动退出）。`cancel_active_request` 与「取消前一次」重新发送会先调用 `control.cancel()` 使传输尽快中止；旧运行的取消结果仍按 REQ-28 `SendResultDisposition` 忽略且不写历史。并行发送时新请求覆盖进度句柄，旧请求继续流式完成且仅写历史。
- **加载面板 UI（`screens/workspace.rs::loading_panel`）**：存在上传控制且 `total > 0` 时显示 Upload 图标、标题「正在流式上传文件…」/ 上传满后「上传完成，等待服务器响应…」、36 段进度条、`N%` 与「已上传 X / Y · 分块读取，不占用整文件内存」以及取消提示「可按 Esc 或点击「取消请求」中止上传」；无上传时保持原「正在发送请求…」提示。取消按钮与 Esc 取消行为不变。
- **测试**：core `streaming_prepare_builds_lazy_binary_and_multipart_bodies`（binary 不读入 `body`、仅 `StreamPart::File` 与 total_len、自动 Content-Type；multipart 文本 + 两个文件 part、boundary 头、总长度等于重建字节、重建 multipart 含两份文件内容；缺失文件仍 FileRead）；http `streaming_upload_streams_files_reports_progress_and_cancels`（本地 TCP 捕获服务：约 18 万字节二进制精确到达且进度 100% / `uploaded == total`；multipart 文本 + 文件字节完整、Content-Length 与 total_len 一致；预取消返回 `HttpError::Cancelled` 且文案「上传已取消」）。
- **实机验证**（Node mock `127.0.0.1:18996`，每读取一块暂停 18 ms 限速；`big.bin` 12 MiB 确定性数据）：binary 模型请求点击发送后 Loading 面板显示「正在流式上传文件…」进度条，650 ms 时 17% / 2.10 MB / 12.00 MB，1.75 s 时 38% / 4.62 MB；完成后服务器日志 `len=12582912 ct=application/octet-stream`、`received=12582912 sha256=eef5b47a…` 与本地 `Get-FileHash` 完全一致，响应 200 + 5,944 ms；再次发送并在约 0.8 s 点击「取消请求」，服务器日志 `aborted received=4128555` / `closed-early 4128555/12582912`，界面显示「已取消」面板与 Toast，`state.json.history` 未新增记录；form-data 模型（`title=报告` + 文件 `attachments`）发送进度到 24%，服务器收到 `len=12583218 ct=multipart/form-data; boundary=----ApilogueFormBoundarye53928137b64488f`、`done received=12583218` 并返回 200 + 5,962 ms。
- **限制**：上传取消依赖读取分块时检查标志，已交给操作系统缓冲的小段数据可能仍到达服务器；运行器流式上传不显示进度条、停止运行器不会中断在途上传（逻辑停止后不再调度）；最终请求预览与代码片段生成仍按内存方式读取文件（预览截断显示）；重定向重发会重置进度计数；不提供断点续传。

### GraphQL 请求调试（REQ-11 / PRO-07 / PRO-11）

- **Body 类型**：Body 页签模式芯片在 无 / raw / form-data / x-www-form-urlencoded / binary 之后新增 `GraphQL`（`body-kind-graphql`，标签徽章 `graphql`）；请求数据新增 `graphql_query` / `graphql_variables`（`RequestData`、顶层编辑器镜像、WebDAV `SyncSnapshot`、`.apilogue` BundleSettings、草稿、历史快照与 Postman `graphql` body 双向映射），旧状态通过 `#[serde(default)]` 兼容。
- **编辑器**：左侧 Query 编辑器（等宽、行号、随代码字号缩放、实时语法校验徽章：待输入 / 语法有效 / 语法错误与红色错误条带行号列号）；右侧 Variables JSON 编辑器（等宽，实时 JSON 对象校验，非法时红色边框与「Variables JSON 语法错误：第 X 行第 Y 列…」）；下方 Schema 面板。
- **语法校验（`apilogue-core/src/graphql.rs`）**：`validate_graphql_query` 轻量词法 / 递归下降解析 executable document：operation（query / mutation / subscription，可选名称、变量定义、默认值、directives、shorthand selection set）、selection set（字段 / 别名 / 参数 / directives / 嵌套选择集 / fragment spread / inline fragment）、fragment 定义、值（变量 `$x`、整数 / 小数 / 字符串含块字符串 `"""`、布尔 / null / 枚举、列表、对象）、注释与逗号忽略；错误以 `GraphqlError { message, line, column }` 中文「GraphQL 语法错误：第 L 行第 C 列（…）」返回。`validate_graphql_variables` 要求空或 JSON 对象。
- **发送**：`RequestBodyKind::GraphQL` 在 `prepare` 中通过 `Body::GraphQL { query, variables }` 解析 `{{变量}}` 模板（Query 与 Variables 均支持，未定义变量沿用警告机制），严格校验后序列化为 `{"query":"…","variables":{…}}`（Variables 为空时省略 `variables` 字段）并自动补 `Content-Type: application/json`；语法错误返回 `PrepareError::InvalidGraphQL`（「GraphQL 请求错误：…」）并阻止 HTTP 发送，响应区与内联错误展示原因。请求预览、Runner、代码片段（解析变量后输出 Raw JSON 片段）、cURL 导出（`--data-raw` JSON）、变量引用扫描与未使用变量检测均支持 GraphQL 字段。
- **Schema introspection 与提示**：点击「拉取 Schema」（`graphql-fetch-schema`）向当前请求 URL 发送 POST introspection（`GRAPHQL_INTROSPECTION_QUERY`），复用当前请求的 Headers / 模板变量 / Path Variables / 授权（含集合继承）/ 超时 / 重定向 / 代理 / PAC / TLS 校验与自定义 CA / Cookie Jar；响应经 `parse_graphql_introspection` 解析为 `GraphqlSchema { query_type, mutation_type, subscription_type, types[{ name, kind, description, fields[{ name, description, type_text, args_text }] }] }`（跳过 `__*` 内省类型，枚举值列入字段）；成功显示「HTTP 200 · N 类型 · M 字段 · 根 Query」与成功 Toast，失败在面板红条与 Toast 展示中文原因（HTTP 错误、非 JSON、GraphQL errors、缺少 `data.__schema`）。
- **本地 SDL Schema（PRO-11）**：`apilogue-core/src/graphql_sdl.rs` 新增 `parse_graphql_sdl(source)`：自实现词法 / 递归下降解析 GraphQL SDL（`schema { query / mutation / subscription }`、`type`、`interface`、`input`、`enum`、`union`、`scalar`、`directive @… repeatable on …` 与 `extend type/interface/input/enum/union/scalar/schema`、块字符串 / 普通字符串描述、`implements A & B`、参数定义与默认值 / 指令跳过、嵌套列表 / 非空类型 `[Type!]!`），转换为与 introspection 相同的 `GraphqlSchema` / `GraphqlSchemaType` / `GraphqlSchemaField` 模型（类型按名称排序、描述写入、枚举值作为 `type_text: "enum"` 字段、输入类型字段、参数 `name: type` 拼接、未显式 `schema` 时自动识别 `Query` / `Mutation` / `Subscription`）；语法错误返回中文「GraphQL SDL 解析错误 / 词法错误：第 L 行第 C 列（…）」（未闭合括号 / 字符串、重复定义、extend 未定义类型、无类型定义等）。Schema 面板标题行新增 `graphql-load-sdl`「加载 SDL」按钮（File 图标，`panel_2` 背景）→ `load_graphql_sdl_file` 通过文件选择器读取本地 `.graphql` / `.gql` / `.graphqls` 并解析，成功显示「SDL · 文件名 · N 类型 · M 字段 · 根 Query」反馈与 Toast「已加载 GraphQL SDL Schema：…」，失败在反馈条与 Error Toast 显示原因；加载成功后复用既有 Schema 搜索列表、字段点击插入与上下文提示，且递增 `graphql_schema_generation` 使在途 introspection 拉取结果失效。
- **字段提示与插入**：Schema 面板包含搜索框（按类型名 / 字段名 / 签名过滤）与可滚动字段列表（`graphql-schema-field-{idx}`，最多显示 120 条，点击把字段插入 Query 光标处：替换当前部分标识符，带参数字段插入 `field()` 并把光标放在括号内，弹出「已插入字段 类型.字段」Toast）；Query 编辑器下方显示上下文提示条（最多 8 个胶囊 `graphql-hint-{idx}`），`graphql_field_hints` 解析当前光标所在选择集的父类型（根 Query / Mutation / Subscription、字段返回对象 / 列表元素对象、inline fragment 的 `... on Type`），按前缀优先过滤并显示 `字段: 返回类型`，点击同样插入；未知或非法上下文不提示。
- **WebSocket 订阅（PRO-11）**：`apilogue-app/src/graphql_ws.rs` 提供阻塞 worker：
  - URL / 子协议：`graphql_ws_url` 将端点 `http://` → `ws://`、`https://` → `wss://`（保留路径与查询，原样接受 `ws://` / `wss://`，拒绝其他 scheme）；握手携带 `Sec-WebSocket-Protocol: graphql-transport-ws, graphql-ws`，按服务器返回解析为 Modern（`graphql-transport-ws`）或 Legacy（`graphql-ws`），未选择或未知协议报中文错误；
  - 协议流程：连接后发送 `{"type":"connection_init","payload":{}}` 并等待 `connection_ack`（期间回应 WebSocket / JSON ping），随后按协议发送 `{"id":"1","type":"subscribe"|"start","payload":{query,variables}}`（变量复用 `graphql_payload` 校验）；Modern 将 `next` 负载、Legacy 将 `data` 负载格式化为 JSON 写入日志；处理 `error` / `connection_error` / `complete` / `ka` / `pong`；支持客户端 Stop（关闭帧 1000）与 4 MiB 单消息上限；
  - **自动重连 / 重新订阅**：`graphql_reconnect_delay_ms(attempt)` 指数退避 1s → 2s → 4s → 8s；`GraphqlSubCommand::SetAutoReconnect(bool)` 可在运行中切换；网络错误 / 服务器 Close / 握手连接断开时发送 `GraphqlSubEvent::Reconnecting { attempt, delay_ms, reason }`，等待期间每 50ms 检查 Stop / SetAutoReconnect(false)，重连成功后重新 `connection_init` → `connection_ack` → 重新发送订阅请求并记录「第 N 次重连成功，已重新订阅…」且重置退避计数；服务器 `complete` / `error`（操作终态）、不支持的子协议、`connection_error` 不触发重连，直接结束；关闭自动重连时断开即 `Failed`。
  - App / 存储：`App` 新增会话态 `graphql_sub_running / graphql_sub_auto_reconnect(默认 true) / graphql_sub_protocol / graphql_sub_feedback / graphql_sub_logs`（最多 200 条）与后台通道；`graphql_subscribe_toggle` 复用当前 URL / Headers / 模板变量 / Path Variables / 授权（含集合继承）/ 超时 / 重定向 / 代理 / PAC / TLS 校验 / 自定义 CA / 客户端证书（mTLS）/ Cookie Jar 生成 `WsConnectOptions`，不持久化订阅状态；`stop_graphql_subscription` 发送停止命令；`toggle_graphql_sub_auto_reconnect` 翻转并通过 `SetAutoReconnect` 通知运行中的 worker 并 Toast；`Reconnecting` 事件写 WARN 日志并更新反馈为「连接中断：…；N ms 后第 M 次重连并重新订阅…」。
  - 界面：GraphQL 编辑器右侧列改为可纵向滚动，Variables 下方新增「GraphQL 订阅」面板（`graphql-subscribe-toggle`「开始订阅 / 停止订阅」、标题显示协商子协议、`graphql-sub-reconnect-toggle`「断线自动重连（已开启）· 1s → 2s → 4s → 8s 退避并重新订阅 / 已关闭」勾选行、反馈条、112px 高可滚动事件日志 `graphql-sub-logs`，按 NEXT / ERROR / WARN / DONE / SYS 着色；未开始时提示自动协商两种子协议），Schema 面板位于其下并保持固定高度列表。
- **测试**：core 6 个单测（原有 4 个：语法校验各类文档与行列错误、变量校验与 payload、introspection schema 解析与上下文字段提示、`prepare` GraphQL JSON 构建 / 空 Variables / 错误；新增 SDL 2 个：`sdl_parses_types_fields_args_roots_descriptions_and_extensions` 覆盖 schema 根 / directive / scalar / interface / implements / enum 描述 / union / input / extend type / 字段描述与参数及字段提示，`sdl_reports_readable_errors_for_malformed_documents` 覆盖未闭合字段列表 / 重复类型 / extend 未定义类型 / 字符串未闭合 / 空文档 / 自动 Query 根）；app 单测 `graphql_body_maps_to_snippets_postman_runner_and_variable_references` 与 `graphql_ws_helpers_convert_urls_and_build_protocol_messages`（URL 转换 / 非法 scheme / 子协议解析 / subscribe 与 start 消息构造 / 空查询、非法语法、非法变量 / 重连退避 1s→2s→4s→8s）；storage / sync 往返覆盖新字段。
- **实机验证**：Node GraphQL mock `127.0.0.1:18900/graphql`：
  - 预置 `GraphQL` 请求（`query User($id: ID!) { user(id: $id) { id name } }` + `{"id":"u-42"}`，`Authorization: Bearer graphql-demo` + `X-Test: gql-header`）：点击「拉取 Schema」后服务器日志含 `Authorization` / `X-Test` / `content-type: application/json` 与 introspection query，界面显示 6 类型 / 10 字段与根 Query，提示条显示 `user: User`、`users: [User]`、`viewer: User`，Schema 面板列出类型与字段；点击「发送」后服务器收到 `{"query":"query User($id: ID!) …","variables":{"id":"u-42"}}`，界面显示 200 响应 `user: { id: "u-42", name: "林知夏", email: "lin@example.com" }`。
  - 点击 Schema 面板 `Post id` 字段后 Query 光标处的 `name` 被替换为 `id`，显示「已插入字段 Post.id」Toast、未保存圆点，提示条变为 `id: ID!`。
  - 预置非法 Query `query { user {` 与非法 Variables `{ bad json`：界面内联显示「语法错误」与「GraphQL 语法错误：第 1 行第 15 列（意外到达文档结尾，期望 `}`）」、「JSON 错误」与「Variables JSON 语法错误：第 1 行第 3 列（key must be a string）」；点击发送后服务器无请求，响应区显示「GraphQL 请求错误：GraphQL 语法错误：…」。
  - 本地 SDL 实机验证（`schema.graphql`：`schema { query: Query }`、`directive @auth(role: String = "user") repeatable on FIELD_DEFINITION | OBJECT`、`scalar DateTime`、`interface Node { id: ID! }`、`type User implements Node`、`type Post implements Node`、`type Query { viewer: User post(id: ID!): Post posts(limit: Int = 10): [Post!]! }`）：点击 Schema 行 `graphql-load-sdl`「加载 SDL」并选择文件后，顶部 Toast「已加载 GraphQL SDL Schema：schema.graphql」，反馈条显示「SDL · schema.graphql · 5 类型 · 11 字段 · 根 Query」，Schema 列表出现 `Node id: ID!` 等字段。
  - GraphQL 订阅自动重连实机验证（Node WebSocket mock `ws://127.0.0.1:18942/graphql`：第 1 次连接发送一条 `next`（seq 11）后 300ms 销毁 socket，第 2 次连接发送 seq 21 / 22 / 23；预置 `subscription Ticks { tick { seq room } }`）：点击「开始订阅」后服务器日志 `upgrade #1 ...`、`conn#1 recv type=subscribe id=1`、`conn#1 dropping socket after first event`、`upgrade #2 ...`、`conn#2 recv type=connection_init`、`conn#2 recv type=subscribe id=1`；界面标题 `GraphQL 订阅 · graphql-transport-ws`、勾选行「断线自动重连（已开启）· 1s → 2s → 4s → 8s 退避并重新订阅」、反馈「已收到 4 条订阅数据」、日志含 WARN 重连提示与后续 NEXT 事件（共 4 条数据：seq 11 / 21 / 22 / 23）。
  - GraphQL 订阅实机验证（Node WebSocket mock `ws://127.0.0.1:18941/graphql`，预置 `subscription Ticks($room: String!) { tick(room: $room) { seq room } }` + `{"room":"alpha"}` + `Authorization: Bearer graphql-sub` / `X-Test: sub-header`）：点击「开始订阅」后服务器日志 `upgrade path=/graphql protocols=graphql-transport-ws, graphql-ws auth=Bearer graphql-sub xtest=sub-header`、`recv type=connection_init`、`recv type=subscribe id=1 payload={"query":"subscription Ticks…","variables":{"room":"alpha"}}` 与 `subscribe protocol=graphql-transport-ws mode=subscribe queryHasSubscription=true room=alpha`，界面标题显示 `GraphQL 订阅 · graphql-transport-ws`、反馈「已收到 5 条订阅数据」、日志列表出现 NEXT JSON（`tick.seq` / `room: "alpha"`）；以 `GQL_PROTO=legacy` 重启服务后点击开始订阅，服务器日志 `recv type=start` 与 `subscribe protocol=graphql-ws mode=start`，界面同样收到推送；点击「停止订阅」后服务器日志 `close frame` / `socket closed`，界面反馈「订阅已停止」并恢复「开始订阅」按钮。
- **限制**：GraphQL 订阅按单连接单个操作实现（自动重连仅针对网络 / 连接中断，服务器 `complete` / `error` 与未协商协议为终态；自动重连开关与日志仅会话内保存最多 200 条）；不支持通过 SSE / multipart 传输的订阅；introspection 仅支持标准 `__schema`；SDL 仅支持选择本地文件（不自动从 HTTP 端点下载 SDL，不解析 `directive` 参数/类型实现用于校验，union 不展开成员字段）；字段提示基于语法上下文与 introspection / SDL 属性，不做变量类型 / 参数校验；不提供 GraphQL 专用查询格式化；cURL 导入 `--data-raw` JSON 不会自动识别为 GraphQL body（按 raw 保留）。

### 集合运行器（RUN-01 / 03 / 04 / 05 / 06 / 07 / 08 / 09 / 11 / 12 / 14）

- 入口：工作区侧栏集合标题右侧 ▶ 按钮，或 `APILOGUE_START=runner`；页面顶部标签可返回「请求工作区」。
- **运行配置（RUN-14 持久化）**：在一行点击集合芯片切换要运行的集合（显示请求数，运行 / 暂停中禁止切换）；「迭代」输入框支持 1–50 次（超出/非法回退 1）；「间隔」输入框为相邻请求之间的延迟毫秒数（0–60000，负数/非法回退 0）；「重试」输入框为失败请求的额外重试次数（0–10，非法回退 0，RUN-08）；「并发」输入框为同时执行的迭代数（1–20，非法 / 非正数回退 1，RUN-11，持久化到 `runner.concurrency`）；使用当前激活环境的变量与当前 `{{变量}}` 替换；`APILOGUE_BASE_URL` 覆盖同样作用于运行器（便于本地演示）。上次使用的集合、迭代次数、数据文件路径与请求间隔随 `state.json` 持久化（RUN-14），重启后自动恢复到运行器输入框与集合选择（运行结果 / 日志仍仅会话内保存）。
- **数据文件（CSV / JSON，RUN-03 / RUN-13）**：
  - 运行器页「数据文件」行可输入路径、点击「选择数据文件…」（系统文件选择框）或「加载」预览；解析成功显示 `文件名 · N 行 · 列：a, b`，失败在行内显示红色错误。
  - CSV 支持 RFC 4180 引号字段（逗号、`""` 转义、字段内换行）、CRLF/LF、UTF-8 BOM；首行为表头（去空白、空表头补 `column_N`、重复表头自动加 `_2`）；缺列补空、多余列截断、全空行跳过。
  - JSON 支持对象数组（也接受 `{"data": [...]}`）；标量直接字符串化，`null` 为空串，对象/数组存紧凑 JSON。
  - **编码（RUN-13）**：UTF-8（含 BOM）直接读取；不是合法 UTF-8 时按 **GBK / GB18030** 解码（兼容 Windows / Excel 导出的中文 CSV 与 JSON）；文件仍包含无法解码的字节时提示编码无法识别。
  - **大文件流式读取（RUN-13）**：运行器加载文件改用 `parse_runner_data_file(file_name, path) -> RunnerData { columns, rows, truncated }`——CSV 不整文件读入内存：先读取 64 KiB 样本判断编码（UTF-8 BOM / 合法 UTF-8 / 回退 GB18030），再以 8 KiB 分块经 `encoding_rs::Decoder` 增量解码，使用跨块 RFC 4180 状态机（支持引号内逗号、`""`、字段内换行、跨块 CRLF/转义引号）解析；只保留前 200 行（`RUNNER_DATA_MAX_ROWS`），读到第 201 条数据行即停止读取并置 `truncated = true`（JSON 仍整体解析后截断到 200 行并标记）；Unicode / GBK 非法字节报编码错误，小文件引号未闭合仍报「引号未闭合」。`RunnerDataInfo` 新增 `truncated`，数据文件行内提示显示 `文件名 · N 行（仅加载前 200 行，流式读取） · 列：…`；启动运行日志继续提示「数据文件超过 200 行，仅运行前 200 行」。CLI 仍使用全量 `parse_runner_data`。
  - 提供数据文件时，**迭代次数 = 数据行数**（忽略迭代输入，最多运行前 200 行并提示），每行作为一次迭代；所有请求都能用 `{{列名}}` 直接引用（优先于环境变量；列名映射即 CSV 表头 / JSON 键名，重复表头自动加 `_2`、空表头 `column_N`），脚本可用 `pm.iterationData.get/has/toObject`（`pm.variables.get` 优先级 local > iterationData > environment > collection > globals）。启动时会重新读取文件，文件缺失/格式错误则中止本次运行并在 Console 报错；队列底部显示「数据文件 … · 当前第 x/N 行」。
  - **测试**：core `streams_large_csv_files_and_marks_truncated`（450 行大 CSV 仅保留 200 行并标记截断、恰好 200 行不截断）、`streams_gbk_csv_across_chunks_with_quotes_and_newlines`（>8 KiB GB18030 中文 CSV 跨块解码、引号转义与字段内换行）、`streaming_json_caps_rows_and_unclosed_quotes_error`（JSON 截断、未闭合引号报错）；实机验证（`APILOGUE_START=runner`，预置 3.0 MB / 120,000 行 GBK CSV，表头 `姓名,备注`）：点击「加载」后行内显示 `large_gbk.csv · 200 行（仅加载前 200 行，流式读取） · 列：姓名, 备注`，页面副标题更新为「数据文件 large_gbk.csv（200 行，每行 1 次迭代）」。
  - **限制**：流式截断为常量内存但读到第 201 行即停止，不扫描剩余行（无法报告剩余大文件中的引号错误或精确总行数）；JSON 仍整体读入后截断；列名映射按表头 / 键名直接映射，暂不支持自定义别名替换。
- **开始 / 暂停 / 继续 / 停止（RUN-12）**：点击「开始运行」后按集合内请求顺序逐条执行（迭代次数 × 请求数），每条请求真实执行 `集合 Pre-request → 文件夹链 Pre-request → 请求 Pre-request` 脚本 → 准备请求（auth / 模板 / 请求体）→ 发送 HTTP → 执行 `集合 Tests → 文件夹链 Tests → 请求 Tests` 脚本；脚本对 environment / globals 的修改即时写回并影响后续请求与持久化。相邻请求之间按「间隔」延迟（首条立即执行；延迟期间暂停或停止会取消下一调度，恢复后从下一条继续）。
  - **暂停**：运行中点击「暂停」进入已暂停状态并记录日志；若当前有请求在途，会等待该请求完成并记录结果，但不再调度下一条；暂停在间隔等待期间则立即冻结调度。
  - **继续**：已暂停时按钮变为「继续」，恢复调度（在途请求未完成时等待其完成后再继续，否则立即执行下一条）。
  - **停止**：运行中或已暂停时点击「停止」会立刻标记停止、使在途结果失效并停止后续请求。
- **并行执行（RUN-11，多迭代并发）**：顶部「并发」输入框（`runner_concurrency_input`，1–20，默认 1；`parse_runner_concurrency` 非正数 / 非法回退 1、超界钳制 20）控制同时运行的迭代数；`runner.concurrency` 随 `state.json` 的 `runner` 持久化并在重启后恢复。
  - **调度模型**：并发度 1 沿用原有顺序调度；并发度 > 1 时启动独立的并行 lane 调度器（`RunnerLane { id, iteration, index, attempt, local_vars, running_request, scheduled }`）：最多同时存在 N 条 lane，每条 lane 负责一个迭代内的请求顺序 / `setNextRequest` 跳转 / 重试，完成当前迭代后释放槽位并认领下一个未分配迭代（`runner_next_iteration`），直到全部迭代完成；不会重复执行同一迭代。
  - **日志 / 结果**：开始日志追加 `· 并发 N`，并记录「并行执行已启用：最多同时运行 N 个迭代」；每条 lane 的结果仍按完成顺序写入结果明细 / Console / 统计，队列显示进度 `runner_done / runner_total`，`result.attempt` 与重试、停止条件（最大失败 / 最大时长 / 脚本错误 / 遇错继续）、Cookie Jar、SEC-07 脱敏与报告导出保持与顺序模式一致。
  - **暂停 / 继续 / 停止**：暂停后不再为已完成 lane 调度下一请求或认领新迭代，在途请求完成后保留结果（`runner_running_request` 反映任一在途 lane）；继续时重新调度等待中的 lane 并填充空槽位；停止递增 `run_id` 并清空全部 lane，使所有在途结果失效。
  - **与变量 / 流程控制的交互**：每条 lane 拥有独立的 `pm.variables` local 作用域（`lane.local_vars`），互不覆盖；但脚本对 environment / globals / collection 的修改与顺序模式一样写入共享状态，并发迭代间的可见顺序由完成顺序决定；`setNextRequest` 同迭代跳转在 lane 内生效，跨迭代 / `setNextRequest(null)` / 未知目标会结束该 lane 或按原语义停止整个运行。并行模式下不执行「每轮重置变量」（启动日志提示「并行模式下不逐轮重置变量：脚本变量变更在迭代间共享」），需严格隔离的脚本请使用 `pm.variables` local 作用域或保持并发 1。
  - **测试 / 实机验证**：app `runner_concurrency_parser_clamps_and_defaults_to_sequential`（空 / 非法 / 0 / 负数回退 1、3 / 20 保留、99 钳制 20）；Node mock `127.0.0.1:18850`（每个请求延迟 400 ms 并记录并发峰值，1 个请求 × 6 次迭代，并发 3）：开始后 6 个请求全部 200，服务端日志 `maxActive=3` 且共 6 次请求，结果明细 6 条（迭代 1–6，平均约 410 ms），状态「已完成 · 6/6」，`state.json.runner.concurrency=3`；界面顶部显示「并发 3 迭代」。
  - **限制**：并行仅按「迭代」粒度并发（单个迭代内请求仍顺序）；并发度上限 20；共享变量 / Cookie / 输出的跨迭代顺序不确定；暂停 / 停止不能中断已在途的阻塞 HTTP 请求；并行模式下 `runner_reset_variables` 不生效；数据文件行与迭代一一对应。
- **运行完成通知（AUTO-05）**：Runner 页「完成通知」行提供 `Webhook` 输入框（`runner_webhook_input`，placeholder「可选：http(s)://… 运行结束后 POST JSON 汇总」，失焦持久化到 `state.json` 的 `runner.webhook_url`，仅本机）。验证函数 `parse_runner_webhook_url`：空 / 纯空白关闭通知；仅接受 `http://` / `https://` 且不含空白字符，否则返回中文错误。
  - 每次运行自然完成（`Finished`，含并发 lane 全部结束）或按停止策略结束（`Stopped`：`setNextRequest(null)` / 未知目标 / 脚本错误 / 遇错继续 / 最大失败 / 最大时长 / 最大步数）时调用 `notify_runner_completion(status, ...)`（每个 `runner_run_id` 至多通知一次；手动点击「停止」不触发）：先弹出 Toast「集合运行完成：通过 X / 失败 Y / 跳过 Z」（无失败 Success，否则 Error）；若配置了 Webhook 则后台 `POST`（5 秒超时、`Content-Type: application/json`）`build_runner_completion_payload` 生成的 JSON，结果写入 Runner Console（成功绿色「完成通知 Webhook 已发送（HTTP N）」并弹信息 Toast，非 2xx / 网络错误写红色失败日志）。地址非法时写 Console「完成通知配置错误：…」且不发送。
  - **Webhook 载荷**：`{ event: "runner.completed", collection, environment, status: "finished" | "stopped", iterations, duration_ms, timestamp_ms, summary: { total, passed, failed, skipped, assertions_passed, assertions_total }, results: [{ iteration, attempt, request, method, status, ok, skipped, elapsed_ms, assertions_passed, assertions_total }] }`（结果按迭代时间正序，不包含 URL / Headers / 请求体 / 响应体 / 脚本日志 / 错误原文，避免凭据泄漏）。
  - **测试**：app `auto05_webhook_url_validation_and_completion_payload`（空关闭、trim、ftp 与空白字符拒绝；载荷事件 / 集合 / 环境 / 状态 / 汇总计数 / 断言计数、结果正序且不包含 URL / token / 错误原文）；storage `RunnerConfigData.webhook_url` 默认空且往返（sample 设 `https://hooks.example.com/apilogue-runner`）。
  - **实机验证**（Node mock：请求服务 `127.0.0.1:18850` 延迟 120 ms 返回 200；Webhook 接收器 `127.0.0.1:18860/hook` 记录方法 / 路径 / Content-Type / body；Runner 预置 1 请求 × 2 迭代、`webhook_url=http://127.0.0.1:18860/hook`）：点击「开始运行」后页面右上角同时出现「集合运行完成：通过 2 / 失败 0 / 跳过 0」与「完成通知已发送（HTTP 200）」Toast，Console 显示 `完成通知 Webhook 已发送（HTTP 200）`；`webhook.log` 收到 `POST /hook`、`application/json` 与完整 JSON（`summary.total=2 / passed=2 / failed=0`、`results` 迭代 1→2、无 URL）；`state.json.runner.webhook_url` 持久化保留。
  - **限制**：仅支持单条 Webhook（无重试 / 签名 / 自定义 Headers）；HTTP 由 `apilogue_http` 默认客户端发送（遵循系统 / 环境代理，不使用请求级代理与全局自定义 CA）；手动「停止」不发送通知；载荷不包含响应内容；Webhook 配置仅存本机 `state.json`，不进入 `.apilogue` 数据包 / WebDAV 快照。
- **运行选项（RUN-04，随 `state.json` 的 `runner` 持久化）**：标题下方「运行选项」行提供四个可点击 chip（运行 / 暂停中锁定、切换被忽略，下次运行前可修改）：
  - **遇错继续**（默认开启）：关闭后任一请求失败（请求错误或存在失败断言 / Tests 脚本错误）在记录结果后立即停止运行，日志记录「检测到请求失败，已按配置停止运行」并输出汇总；跳过结果与通过请求不触发停止；与 SCR-16「Runner 脚本错误时停止」可同时开启（脚本错误仍优先按脚本错误文案记录）。
  - **保存响应**（默认关闭）：开启后每个成功响应保存状态码、状态文本、响应头、响应体（最多 8000 字符，超出标记截断）与耗时；结果明细行显示「已保存响应 · HTTP 状态 · N 字符」与响应体单行预览，JSON / HTML / JUnit 报告同样包含（JUnit 写入 `<system-out>`）。
  - **每轮重置变量**（默认关闭）：从第 2 次迭代开始，每次进入新迭代的首个请求前把环境 / 全局 / 集合变量恢复为本次运行开始前的快照，日志记录「已重置变量到运行前状态（第 N 次迭代）」；同一次迭代内脚本的变量修改继续生效。
  - **保持会话变量**（默认开启）：关闭后运行完成、`setNextRequest(null)` / 未知目标停止、请求失败停止、达到最大步数或手动停止时，若脚本改写过环境 / 全局 / 集合变量则恢复为运行前快照并记录日志「已恢复运行前变量（未保持会话变量）」。
- **失败重试（RUN-08）**：顶部「重试」输入框（`runner_retries_input`，0–10 次，默认 0；非法回退 0，Blur 持久化到 `runner.retries`）。每个请求最多执行 `重试次数 + 1` 次尝试：
  - 首次尝试失败（HTTP / 准备错误、断言未通过或 Tests 脚本错误；被 `skipRequest` 跳过的结果不算失败）后若还有剩余重试次数，在相同请求与迭代上再次执行（不推进迭代或流程控制），Console 记录「请求「name」第 k/max 次尝试失败（原因），开始重试」；结果明细与执行队列对尝试次数 > 1 的结果显示「尝试 N」。
  - 重试耗尽后才进入停止策略（遇错继续 / Runner 脚本错误时停止）、`setNextRequest` 跳转或迭代推进；暂停期间当前尝试失败需要重试时，恢复后从同一请求的下一尝试继续；手动停止 / 新运行会重置尝试计数。
  - JSON 报告结果新增 `attempt`；HTML 结果表的迭代列与 JUnit `testcase` 名称在 `attempt > 1` 时追加「尝试 N」。
- **停止条件与随机延迟（RUN-12，随 `runner` 持久化）**：Runner 页「停止与延迟」行提供三个输入（`runner_delay_random_input` / `runner_max_failures_input` / `runner_max_duration_input`，Change 刷新、Blur 持久化）：
  - **随机延迟上限（ms，0–60000，0 = 固定）**：大于「间隔」时相邻请求的延迟在 `[间隔, 随机延迟上限]` 内随机取值（SplitMix64 混合后取模），否则按固定间隔；开始运行日志显示「请求间隔随机 A–B ms」；随机计算只在调度下一条请求时发生（重试与跳转同样适用）。
  - **最大失败次数（0 = 不限，0–10000）**：仅统计重试耗尽后的失败请求（非跳过；通过重试恢复的不计），达到配置值后在记录结果并输出失败日志后停止运行，Console 记录「已达到最大失败次数（N），已停止运行」；「遇错继续」关闭（即遇错立即停止）仍优先生效。
  - **最大时长（ms，0 = 不限，0–86400000）**：从点击「开始运行」起按实际耗时计（含暂停与等待），在记录每条结果后、调度下一条前以及延迟等待结束时检查；超过后停止运行并记录「已超过最大执行时长（N ms），已停止运行」；相邻请求延迟会被剩余时间预算截断，避免超时后仍长时间等待。
  - 停止时保留已完成结果、汇总日志与「保持会话变量」处理；下一次点击「开始运行」重置失败计数与计时；「遇错停止」由关闭「遇错继续」实现（RUN-04）。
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
- **脚本 API 自动补全（SCR-15）**：Pre-request / Tests 脚本编辑器在 `{{` 变量补全之外，输入 `pm.` 或 `pm.<前缀>` 会立即弹出现有补全浮层（标题「脚本 API 补全」，`Ic::Code` 图标，右侧显示 `14 个 pm API` / `「pm.te」· N 个匹配`）。候选来自 `SCRIPT_API_COMPLETIONS` 14 项（`pm.test`、`pm.expect`、`pm.sendRequest`、`pm.response`、`pm.request`、`pm.environment`、`pm.collectionVariables`、`pm.globals`、`pm.variables`、`pm.iterationData`、`pm.cookies`、`pm.execution`、`pm.info`、`pm.visualizer`），每项带中文说明与 `API` 标签；继续输入按前缀优先 / 包含过滤，↑↓ 选择、Enter 或点击将 `pm.<前缀>` 替换为完整 API 名称（如 `pm.te` → `pm.test`），Esc 或点击外部关闭，插入后自动标记未保存并保存草稿。`{{` 变量占位符检测优先于 `pm.` 补全；`pm.` 必须位于标识符边界且尾部仅为字母 / 数字 / 下划线（`pm.test(`、`pm.test\n`、`xpm.test` 不触发）。纯函数 `detect_script_api_completion(value, cursor)` 与 `script_api_completion_items()` 位于 `app.rs`；`VariableCompletionState` 新增 `mode: CompletionMode::{Variable, ScriptApi}`；`accept_variable_completion` 按模式插入 `{{name}}` 或 API 名称；浮层 `screens/workspace.rs::variable_completion_overlay` 按模式切换图标、标题、展示文本（API 不包 `{{}}`）、空态与计数文案。单测 `script_api_completion_detects_pm_prefix_and_filters_candidates`；实机验证：Requests Script 标签 Pre-request 编辑器输入 `pm.te` 弹出「脚本 API 补全 ·「pm.te」· 2 个匹配」（pm.test / pm.iterationData），Enter 插入 `pm.test`，补写 `pm.test("ok", () => {});` 后换行输入 `{{ap` 仍弹变量补全并显示 `{{api_token}} demo-token 环境`，Enter 插入为 `{{api_token}}`，Ctrl+S 后 `state.json` 的 `pre_request_script` 保存完整脚本。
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
  - 请求体：`raw`（JSON/XML/HTML/JS/Text 自动补 `Content-Type`）、`urlencoded`、`formdata`（文本 + `file` 类型取 `src`，多文件时取第一个并警告）、`file`（→ binary）、`graphql`（Query + Variables 映射为 GraphQL body 类型，`graphql_query` / `graphql_variables` 原样保留，Variables 非 JSON 对象时给出警告；导出时恢复为 Postman `graphql` body）。
  - 认证：Bearer / Basic / API Key（Header 或 Query）、`noauth` 覆盖；集合级 `auth` 写入新集合的集合授权，未声明自有授权的请求保存为「继承集合」；遇到 OAuth2 等暂不支持类型给出兼容性警告并降级为无认证。
  - 集合变量 `variable`（跳过 disabled）→ 写入新集合的**集合变量**（可在集合配置的「变量」标签查看编辑，`{{变量}}` 与 `pm.collectionVariables` 直接可用）；请求级脚本 `event`（`prerequest` / `test`）→ 保留到请求「脚本」标签；集合根级 `event` → 保留为集合脚本（随集合保存，按 集合 → 请求 顺序执行）。
- **预览与兼容性报告**：统计请求 / 文件夹 / 变量 / 脚本 / 兼容性提示数量；逐项说明文件夹重建为嵌套树、请求体、认证、脚本、集合变量与警告；列出前 8 个请求的方法 / 完整路径 / URL。
- **脚本兼容性分析（SCR-21 / IO-14）**：导入预览的兼容性报告由 `apilogue-script::analyze_script_compatibility` 扫描集合与各请求的 Pre-request / Tests 脚本（注释与字符串内容不参与 API 识别，`require('...')` 参数仍解析）：
  - 对照沙箱支持清单识别 `require()` 模块：`crypto-js` / `cryptojs` / `lodash`（含 `lodash/*`、`_`）/ `moment` / `uuid`（含 `uuid/v4`）/ `cheerio` / `xml2js` / `ajv` / `tv4`；
  - 标记暂未兼容 API：`CryptoJS.AES`、`CryptoJS.TripleDES`、`pm.visualizer`、`pm.vault`、`pm.execution.runRequest`；
  - 报告行显示「已扫描 N 段 · require 支持 X/Y」或「无脚本」，存在未兼容项时标为「需关注」并逐条列出（最多 4 条，其余提示在导入完成页保留）；确认导入后所有脚本兼容性警告并入 `ImportDone.warnings`（导入完成页警告数量与列表）。
  - 该扫描为静态兼容性提示，不替代实际执行；`pm.execution.setNextRequest` / `skipRequest`、`pm.sendRequest`、`pm.cookies` 等已支持 API 不会误报。
- **确认导入与冲突处理（IO-09）**：导入选项区可选择同名集合 / 环境的冲突处理方式——**同名重命名**（默认，追加 `(2)` 等序号）、**同名覆盖**（保留原集合 / 环境 id 并原地替换内容，集合覆盖会清理失效的打开标签并切到相邻标签；环境覆盖原地替换变量）、**同名跳过**（保留预览并提示已跳过，不修改数据）；**文件夹按原始路径重建为嵌套文件夹树**（相同路径复用同一文件夹，文件夹内请求保留原名称与归属），根级请求保留在集合根；导入完成页展示已导入请求数、集合变量数、脚本段数与警告，可直接「前往工作区」打开第一个导入请求，或「继续导入」。
- 导入后的集合（含描述、变量、授权、脚本）、请求（含描述、body 类型 / 表单字段 / 二进制路径 / 脚本原文 / 认证）全部写入 `state.json` 并参与 WebDAV 同步。
- **请求描述双向映射**：Postman item 的 `description` 支持纯字符串与 `{ "content": "…", "type": "text/markdown" }` 对象两种形式，也兼容个别导出器放在 `request.description` 上的文本（item 级优先）；解析写入 `PostmanRequest.description`，导入时写入 `RequestData.description`（在请求「描述」标签中以 Markdown 预览）；导出时 `collection_to_postman` 写回 `PostmanRequest.description`，`export_postman_collection` 仅在非空时输出 item 级 `description` 字段（空描述不写字段）。测试：core `postman_request_description_accepts_string_and_object_forms`（字符串 / 对象 / 请求内回退 / 导出字段与往返）、app `postman_request_description_roundtrips_through_collection_export`（集合导出→解析往返、空描述不输出）；实机验证（命令行打开 `desc.postman_collection.json`，含对象描述与字符串描述两条请求）：导入预览并点击「导入 2 个请求」后 `state.json` 新集合「描述导入集合」的两条请求 `description` 分别为 `## 获取用户\n返回用户详情。` 与 `普通描述文本`。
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
- **批量导出与导入 / 导出报告（IO-09）**：
  - 导入页右侧新增「批量导出与报告」卡（`batch-export-open`「批量导出…」、`batch-report-open`「查看报告」），显示最近一次操作标题、状态汇总与 UTC 时间。
  - **批量导出集合**（`batch_export_modal`，宽 640px）：勾选要导出的集合（默认全选，可单独切换 / 全选 / 清空）；选择「目标文件已存在时」的处理策略——**重命名**（追加 `-2` 等后缀）、**覆盖**（覆盖目标文件）、**跳过**（保留原文件并在报告中标记）；敏感值处理沿用导出卡的「包含敏感值」开关并在弹窗中显示当前状态。点击「选择目录并导出…」选择目标目录后，每个选中集合写入 `<集合名>.postman_collection.json`（导出逻辑与单个导出相同：先同步当前编辑、默认脱敏）；冲突判定为**大小写不敏感**（适配 Windows / macOS 文件系统）。完成后自动打开报告弹窗。
  - **导入冲突处理**：单集合与 Postman 备份导入共用 `import_conflict_policy`（导入选项区三个 chip：`import-conflict-rename / overwrite / skip`），对所有集合与备份环境生效；备份中的全局变量仍按 key 合并（同名覆盖）。
  - **结果报告**（`batch_report_modal`，宽 760px）：每次单集合导入、备份导入与批量导出都会生成 `BatchReport { title, timestamp_ms, entries: [{ name, target, status, detail }] }`，状态统计为「成功 / 重命名 / 覆盖 / 跳过 / 失败」；报告列出每个条目的目标与说明（请求 / 变量 / 脚本数量、敏感值是否掩码、冲突处理结果、警告数量），支持「复制报告」与「保存报告」（默认文件名 `apilogue-batch-report.txt`，纯文本含操作、时间、汇总与明细）。批量导出反馈条与 Toast 显示操作完成 / 部分失败。
  - 纯函数：`resolve_import_name(base, existing, policy) -> (Option<String>, BatchReportStatus)`、`plan_batch_export_file(base_file, existing_files, policy) -> (String, BatchReportStatus)`、`format_batch_report_text(&BatchReport) -> String`；`ConflictHandling::{Rename, Overwrite, Skip}`（`id/label/description/from_id`）。
  - 测试：app `batch_conflict_handling_resolves_names_files_and_formats_reports`（重命名序号、覆盖 / 跳过、文件后缀与大小写不敏感冲突、报告计数与文本格式）；实机验证（`APILOGUE_START=import`，Node 无需服务）：对含 `orders.postman_collection.json` 哨兵文件的目录分别执行跳过（Orders 跳过保留原文件、成功 2）、重命名（生成 `-2` 文件、重命名 3）、覆盖（哨兵被替换、覆盖 3；Auth 导出的字面量 Token 已被掩码为 ***）；复制报告写入剪贴板、保存报告写出 `report-skip.txt`；单文件导入选择跳过时显示 Toast「已跳过同名集合导入」且集合不变、报告「跳过 1」，切换覆盖后原地替换 `col-users`（保留 id、内容更新为导入版本）并删除失效标签，报告「覆盖 1」；Postman 备份导入选择覆盖时同时覆盖同名集合与同名环境、新增新集合 / 环境并合并全局变量，报告列出 5 条（成功 3 / 覆盖 2）。
- **OpenAPI 3.x / Swagger 2.0 导入（IO-07）**：切换到「OpenAPI / Swagger」标签后读取 `.yaml` / `.yml` / `.json` 文档，解析为与 Postman 相同的 `PostmanCollection` 进入预览 / 确认流程：
  - 版本：支持 Swagger `2.0` 与 OpenAPI `3.x`（3.0 / 3.1）；解析失败、顶层非对象、版本不支持、缺少 `paths` 给出中文错误；YAML / JSON 自动识别（YAML 由 `serde_yaml` 解析）。
  - 集合信息：`info.title` → 集合名，`info.description` + `info.version` + 规格写入描述；`servers[0].url`（替换 `servers[].variables` 的 `default`）或 Swagger `schemes[0]://host/basePath` → 集合变量 `base_url`（多个服务器仅用第一个并警告；缺失时 `base_url` 留空并警告）。
  - 路径与文件夹：遍历 `paths` 的 `get/post/put/patch/delete/head/options`；`tags[0]` 生成一级文件夹（统计去重标签数）；请求名依次取 `summary` → `operationId` → `METHOD /path`。
  - 参数与变量：路径级 + 操作级 `parameters`（支持 `$ref` 到 `#/components/parameters` 或 `#/parameters`，操作级同 `name+in` 覆盖路径级）；`path` 参数把 `{name}` 替换为 `{{name}}`，`query` 参数拼接为 `name={{name}}`，`header` 参数生成同名 Header 值 `{{name}}`；同时把参数加入集合变量（取 `example` / `x-example` / `default` / `enum[0]`，否则空串；同名变量保留已有非空值）；未在 `parameters` 中定义的 `{x}` 保留并写入兼容性警告。
  - 请求体：
    - OpenAPI 3 `requestBody.content`：优先 `application/graphql`（非 `+json` 原始查询），其次 `application/json`，再其次任意含 `json` 的媒体类型，否则第一个；`multipart/form-data` → FormData（`format: binary` 映射文件字段，其余为文本字段，取 example / 类型默认值），`application/x-www-form-urlencoded` → UrlEncoded，其余 → Raw（`content_type` 为媒体类型）；
    - Swagger 2：`in: formData` 参数生成 FormData / UrlEncoded（`type: file` 为文件字段），`in: body` 使用 `schema` + `consumes` 生成 Raw 或 GraphQL（`consumes` 含 `graphql`）；
    - **测试 / 实机验证**：core `openapi_and_swagger_graphql_request_bodies_are_mapped`（JSON envelope query + variables、`application/graphql` 原始查询、空示例占位查询与警告、普通 JSON 保持 Raw、Swagger `consumes: application/graphql`）；实机验证（命令行打开 `gql.yaml` 进入导入预览，兼容性报告显示「请求体：raw 0 · form-data 0 · urlencoded 0 · file 0 · GraphQL 2」，点击「导入 2 个请求」后 `state.json` 中新集合 `GraphQL API` 两条请求均为 `body_mode=graphql`：`query Users { users { id name } }` + `variables={"id":"1"}` 与 `query { ping }`）；
    - **GraphQL 请求体映射**：`graphql_body_from_media` / `graphql_body_from_value` / `graphql_payload_from_value`：① 媒体类型含 `graphql` 且非 `+json`（如 `application/graphql`）时把示例字符串作为 GraphQL 查询（`variables` 为空）；② `application/json` 等媒体在 `example` / `examples` 首值或 `schema`（解析 `$ref`）的 `properties` 同时含 `query` 与 `variables` / `operationName` 时识别为 GraphQL envelope，`query` 取字符串、`variables` 取对象（格式化 JSON）或字符串/空；③ 查询为空或生成示例仅为 `"string"` 时写入占位查询 `query { __typename }` 并在兼容性警告中提示「GraphQL 请求体…缺少有效查询示例」；④ 普通 JSON 请求体（仅 `name` 等字段）保持 Raw 不误判；Swagger 2 `consumes` 含 `graphql` 的 body 参数同样映射为 GraphQL；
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

### 配置数据包 `.apilogue`（IO-10 / IO-11 / IO-12 / IO-13 / IO-18）

- 入口：「导入与迁移」页右侧「配置数据包 .apilogue / ZIP」卡片（`导出数据包` / `导入数据包`）。
- **导出（IO-10）**：点击「导出数据包」打开选项弹窗：
  - 导出内容：全部集合与请求、环境与变量、全局变量、工作区设置（URL / 方法 / Headers / Body 类型与表单字段 / 二进制路径 / 请求级脚本 / 授权 / 超时 / 重定向）、WebDAV 配置（默认不含密码）、打开标签与激活项、外观主题；保存对话框默认文件名为 `apilogue-backup.apilogue`（pretty JSON，`format: "apilogue-bundle"`, `version: 1`, `schema_version: 2`, `checksum`（SHA-256）, `app_version`, `exported_at`）。导出反馈附加「schema v2 · SHA-256 校验和已写入」；自动备份文件同样带 schema 与校验和。
  - 可选「包含历史记录」（默认关闭；开启时写入当前历史条目）；可选「包含凭据（明文）」（默认关闭）。**默认安全导出**会剔除：工作区、所有请求与**集合级 Auth** 的字面量 Token / 密码 / API Key（`{{变量}}` 引用保留）、`secret: true` 的环境 / 全局 / **集合**变量值、WebDAV 密码；弹窗会明确提示当前是否含明文凭据。导出后卡片显示保存路径与集合 / 请求 / 环境 / 变量 / 历史数量及「已剔除凭据 / 已包含明文凭据」。
  - **数据包加密（可选）**：弹窗新增「加密密码（可选）」输入（`bundle_export_password_input`，掩码，默认空）；留空导出明文 `.apilogue` JSON，输入非空密码则先按正常流程生成 schema v2 + SHA-256 数据包，再用 `encrypt_bundle_json(plain, password)` 包裹为加密信封（`format: "apilogue-bundle-encrypted"`, `version: 1`, `encrypted: true`, `kdf: "pbkdf2-hmac-sha256"`, `iterations: 100000`, `salt` 16 字节随机 / `nonce` 12 字节随机 / `ciphertext`（含 16 字节 GCM tag）全部 Base64；PBKDF2-HMAC-SHA256 派生 32 字节密钥、AES-256-GCM 加密、AAD 固定 `apilogue-bundle-encrypted-v1`）；成功后弹窗关闭、密码输入清空，反馈追加「已使用 AES-256-GCM 加密（PBKDF2-HMAC-SHA256 100,000 次）」。
  - **ZIP 格式（IO-10）**：弹窗新增「导出格式」chips `bundle-format-json`（`JSON (.apilogue)`，默认）与 `bundle-format-zip`（`ZIP (.zip)`）；选择 ZIP 后保存对话框默认文件名 `apilogue-backup.zip`、按钮变为「导出 .zip」、密码提示变为「ZIP 格式暂不支持密码加密；请改用 JSON 格式或留空密码」（非空密码点击导出会报错并提示，不生成文件）。
    - **ZIP 容器（`apilogue-storage/src/bundle_zip.rs`）**：新增依赖 `flate2 = "1"` / `crc32fast = "1"`；自实现最小 ZIP 写入 / 读取（deflate 压缩 method 8、UTF-8 文件名标志 0x0800、固定 1980-01-01 时间戳、CRC32 校验、EOCD 扫描；读取同时支持 store / deflate，拒绝加密 ZIP、分卷 ZIP、> 10,000 条目、单条解压 > 128 MiB、总量 > 256 MiB、重复文件、包含 `..` / 绝对路径 / 反斜杠 / NUL 的不安全条目）。
    - 条目布局：`manifest.json`（`format: "apilogue-bundle-zip"`, `version: 1`, `schema_version: 2`, `app_version`, `exported_at`, `includes: { history, credentials, collections:[ids], environments:[ids], globals, settings }`, `checksums: { 相对路径: SHA-256 hex }`）+ `collections/0001-<safe-id>.json` + `environments/0001-<safe-id>.json` + `globals.json` + `settings.json` + 可选 `history.json`（仅 `includes_history` 为真时写入）；每个条目内容均为稳定 pretty JSON 并计入 manifest 的 SHA-256。
    - **ZIP 导入**：`import_bundle_file` 改为 `std::fs::read` 读取二进制；`is_zip_bundle` 识别 `PK\x03\x04` / `PK\x05\x06` 后进入 `parse_bundle_zip`：校验 manifest 格式 / 版本 / schema（仅支持当前 v2）/ 文件清单 / 所有条目 SHA-256 与 manifest 一致 / 未知文件拒绝 / CRC32，重建 `BundleData` 并计算包级 `checksum` 后仍经 `parse_bundle_json` 验证非空与 schema，再进入原有「导入配置数据包」预览弹窗与增量勾选 / 合并 / 覆盖 / 另存为副本流程；非 ZIP 非 UTF-8 文本给出中文错误且不改动本地数据。
    - **测试**：storage 新增 `bundle_zip::tests::zip_bundle_roundtrips_entries_manifest_and_checksums`（往返、manifest 字段、必选条目、globals/settings/history 内容与 checksum 长度）与 `bundle_zip_rejects_tampering_missing_manifest_and_unsafe_paths`（篡改 globals.json 触发 manifest 校验失败、缺 manifest、非 ZIP、`../evil.json` 路径拒绝、重复条目拒绝）；共 **452** 个单测（storage 54）。
    - **实机验证**（`APILOGUE_START=import`，集合 1 / 请求 1 / 环境 1 / 全局变量 3）：打开导出弹窗（截图确认 JSON / ZIP 两个格式 chip），选择 ZIP 后点击「导出 .zip」保存 `backup.zip`（2820 B）；`Expand-Archive` 得到 `manifest.json` + `collections/0001-col-enc.json` + `environments/0001-env-dev.json` + `globals.json` + `settings.json`，manifest 含 `format=apilogue-bundle-zip, version=1, schema_version=2, app_version=0.6.2, exported_at, includes{history:false, credentials:false, collections:[col-enc], environments:[env-dev], globals:true, settings:true}, checksums` 4 项 SHA-256；随后点击「导入数据包」选择 `backup.zip`，预览弹窗显示集合 1 / 请求 1 / 环境 1 / 全局变量 3、`Schema v2 · SHA-256 校验通过`，点击「另存为副本」后 `state.json` 集合变为 2（`加密测试集合` 与 `加密测试集合（副本）`）、环境 2、全局变量 6。反馈条显示「已导出配置数据包到 …backup.zip（…；ZIP 格式（manifest.json + collections/ + environments/ + globals.json + settings.json · 每文件 SHA-256 校验和））」。
- **导入（IO-11 / IO-12 / IO-18）**：选择 `.apilogue` 文件后先完整解析与校验（`format`、`version` 不超过当前支持版本、`schema_version` 不高于当前 `BUNDLE_SCHEMA_VERSION = 2`、schema v2+ 必须带 SHA-256 `checksum` 且与规范化载荷一致、至少包含集合 / 环境 / 全局变量之一；非法 JSON / 缺字段 / 新版本 / 未来 schema / 缺少校验和 / 校验和不匹配 / 空包给出中文错误，**校验失败不会改动任何本地数据**）。
- **加密数据包导入**：`import_bundle_file` 读取内容后先以 `is_encrypted_bundle_json` 识别加密信封（`format: "apilogue-bundle-encrypted"` 或带 `format: apilogue-bundle*` 且 `encrypted: true`）；命中时保存 `PendingEncryptedBundle { file_name, envelope, error }` 并打开「打开加密配置数据包」密码弹窗（`bundle-encrypted-panel`：Lock 图标、文件名、AES-256-GCM / PBKDF2 说明、掩码密码输入 `bundle_import_password_input`、`bundle-encrypted-submit`「解密并预览」/ `bundle-encrypted-cancel` / `bundle-encrypted-close-x`；Enter 提交；输入变化清除错误）。`submit_encrypted_bundle` 调用 `decrypt_bundle_json(envelope, password)`（错误如「请输入数据包解密密码」「数据包密码错误，或文件已损坏（无法解密）」「加密数据包版本 vN 高于当前支持版本…」「不支持的密钥派生算法」「格式无效：salt / Base64 / 长度」以红色错误条与 Error Toast 显示且保留弹窗），解密成功后把明文交给 `parse_bundle_json` 继续做 schema / SHA-256 校验与增量选择预览，成功清空密码并 Toast「数据包已解密并通过 SHA-256 校验」，随后进入正常「导入配置数据包」弹窗；命令行 / 第二实例打开加密 `.apilogue` 同样进入密码弹窗（Toast「已打开加密配置数据包：…（请输入密码）」）。**安全注意**：加密信封保护整个明文 JSON（集合 / 凭据 / 设置），密码仅用于本次导出 / 导入、不保存；忘记密码无法恢复。测试：storage `bundle_crypto::tests::encrypted_bundle_roundtrips_and_rejects_bad_password_or_tampering`（随机盐 / nonce、格式字段、同输入两次密文不同、解密往返、错误密码 / 空密码 / 非加密输入 / 篡改密文 / 未来版本 / 缺字段错误）。实机验证（`APILOGUE_START=import`，导出弹窗输入密码 `test-pass-123`）：保存 `secret.apilogue` 为 `format=apilogue-bundle-encrypted, encrypted=true, kdf=pbkdf2-hmac-sha256, iterations=100000, ciphertext` 密文；点击「导入数据包」选择该文件弹出密码弹窗；输入正确密码提交后 Toast「数据包已解密并通过 SHA-256 校验」并显示正常导入弹窗（Schema v2 · SHA-256 校验通过、集合 1 / 请求 1 / 环境 1 / 全局变量 3）。
  - **版本与校验（IO-12）**：`bundle_checksum` 对清空 `checksum` 与 `validation_notes` 后的数据包结构序列化计算 SHA-256 小写十六进制；`bundle_to_json` 写出前统一刷新 `schema_version = 2` 与校验和；`parse_bundle_json` 先检查原始 JSON 的 `schema_version` 与 `checksum` 类型/范围，再反序列化并校验校验和。旧版 schema v1 数据包（缺少 `schema_version` 或值为 1，且无校验和）按兼容规则接受并升级到 v2，生成 `validation_notes`（「旧版数据包 schema v1 已按兼容规则升级到 v2」「旧版数据包未包含 SHA-256 校验和，已通过向后兼容校验」）；schema v2 但缺少校验和、校验和被篡改或载荷字段被修改均拒绝；高版本 schema 提示升级。校验失败示例：「数据包校验和不匹配（SHA-256 校验失败：文件中为 d1b68b297b06…，实际应为 6dbfd3d354de…），文件可能已损坏或被修改」。
  - 成功则弹出预览弹窗展示集合 / 请求 / 环境 / 全局变量 / 历史 / 导出应用版本 / 是否含凭据，并新增完整性信息行：校验通过时绿色显示「Schema v2 · SHA-256 校验通过（前 12 位…）」；旧版数据包以琥珀色显示「Schema v2（已从旧版兼容升级）· 旧版数据包未包含校验和，已按兼容规则读取」并逐条列出 `validation_notes`（「兼容性提示：…」），随后选择三种模式：
  - **合并导入**：按 id 追加不冲突的集合与环境（跳过重复 id），按 key 追加不冲突的全局变量（重复 key 跳过），数据包含历史时追加不重复的历史（截断到 50 条）；不修改本地工作区设置与激活环境。
  - **另存为副本**：为导入的集合与环境生成新 id 和「（副本）」名称（同名再加 ` (2)`），文件夹与请求 id 全部重新生成并保持 `folder_id` 指向新文件夹；全局变量重名自动追加 `_2`/`_3` 后缀；不修改本地设置、历史与当前激活环境。
  - **覆盖本地**：用数据包完全替换集合、环境、全局变量、工作区设置、外观主题与 WebDAV 配置；仅当数据包 `includes_history` 为真时替换本地历史（否则保留本地历史）；空集合/空全局变量按数据包保持为空。
  - **增量配置导入（IO-13）**：预览弹窗新增「增量导入 · 选择要导入的项目」区域，按集合 / 环境逐项勾选（默认全选；支持「全选」「清空」，展示已选 / 总数、每项请求数 / 变量数与 id，长列表可滚动）：
    - 合并导入 / 另存为副本仅处理勾选的集合与环境；未勾选的集合与环境不参与冲突跳过计数，也不生成副本；全局变量与历史仍按原模式处理。
    - 覆盖本地在**全部勾选**时沿用完整覆盖语义；**部分勾选**（或只选部分环境）时按钮变为「覆盖所选」，只按 id 原地替换（或追加）所选集合 / 环境，未选中的本地集合、环境、全局变量、历史、工作区设置与主题保持不变。
    - 至少勾选一个集合或环境才可导入（仅含全局变量 / 设置的数据包除外）；全部清空后点击导入会保留弹窗并显示红色反馈「请至少选择一个集合或环境再导入」与错误 Toast，不修改本地数据。
  - 应用后卡片显示结果摘要（合并/新增/跳过数量、是否恢复设置与历史条数；部分覆盖显示「已按增量选择覆盖本地配置：…」）；数据包导出 / 导入的字段结构、凭据剔除规则、合并/覆盖/副本与增量选择语义由 `apilogue-storage::bundle` 单测覆盖。
  - **实机验证（IO-12）**：数据与备份页点击「立即备份」生成 `backups/apilogue-backup-*.apilogue`（`version: 1`、`schema_version: 2`、`checksum` 为 64 位 hex）；第二实例打开该备份文件，弹窗显示绿色「Schema v2 · SHA-256 校验通过（d1b68b297b06…）」；修改备份内集合名称但不更新校验和后打开，导入页显示错误反馈与 Toast「无法打开配置数据包：数据包校验和不匹配（SHA-256 校验失败：文件中为 d1b68b297b06…，实际应为 6dbfd3d354de…），文件可能已损坏或被修改」；删除 `schema_version` 与 `checksum` 模拟旧版 v1 后打开，弹窗正常展示并显示琥珀色旧版提示与两条兼容性提示。

### 响应示例保存与多示例管理（MOCK-01 / MOCK-09）

- 响应工具栏新增两个图标按钮：`res-example-save`（盒子图标，保存当前成功响应为示例）与 `res-examples-open`（文件图标，打开响应示例管理弹窗）；当前请求已有示例时打开按钮为强调色。未获得成功响应时点击保存会提示「仅成功的响应可以保存为示例」；当前请求有未保存编辑时保存示例会同步保存当前请求。
- 每个请求可保存最多 **20** 个示例（`MAX_RESPONSE_EXAMPLES`，最新在前）；示例保存状态码 / 状态文本、完整响应头、响应体（超过 20,000 字符按字符安全截断并标记 `body_clipped`）、耗时与保存时间（显示格式），名称自动生成「示例 N · 状态码 状态文本」（重名自动递增）。保存成功在响应底部状态条显示「已保存响应示例「…」」并弹出 Toast。
- **响应示例管理弹窗（`screens/examples.rs`）**：宽 920px 模态，头部显示请求路径与「已保存 N / 20 个示例 · 切换 / 重命名 / 删除」；左侧示例列表（状态码徽章、名称、耗时 / 时间、响应体单行摘要，选中高亮）点击切换并聚焦名称输入框；右侧详情显示可编辑名称 +「保存名称」按钮（Enter 亦可提交，空名称 / 重名给出 Toast 错误）、状态胶囊、耗时 / 时间 / 字符数标签、响应头列表（可滚动）、响应体等宽预览（可滚动，显示截断提示）与「删除示例」按钮；列表为空时显示引导空态；Esc / 遮罩 / 关闭按钮退出。
- 示例随请求保存在 `state.json`（`RequestData.examples`，serde default 兼容旧状态），参与 WebDAV 同步、`.apilogue` 数据包与 Git 友好镜像；Git 镜像写入时会脱敏示例中敏感响应头，文档导出仅读取授权类型不读取示例。
- **测试**：app 单测 `response_example_clips_long_body_and_keeps_metadata`（短响应 / 超长中文响应体按 20,000 字符截断与元数据保留）；storage `save_load_roundtrip` 覆盖示例往返；实机验证保存两次响应后 `state.json` 含 2 个示例（`示例 2 · 200 OK` / `示例 1 · 200 OK`，状态码 200、响应体 `{"via":"target","ok":true}`），打开弹窗切换、重命名、删除后剩余 1 个示例。

### 集合文档预览与导出（MOCK-04 / MOCK-05）

- 入口：侧栏集合行右键 →「查看集合文档」；集合描述在「集合配置 → 描述」、请求描述在请求「描述」标签、文件夹描述在「文件夹配置 → 描述」中编辑（文件夹配置现含「脚本 / 描述」两个标签）。
- **预览（MOCK-04）**：980px 模态文档视图按「集合描述 → 根文件夹递归（子文件夹在前、所属请求随后）→ 根级请求」顺序汇总；每个请求展示方法徽章、名称、URL 与授权类型标签（不显示任何 Token / 密码 / API Key 值）；集合 / 文件夹 / 请求的 Markdown 描述实时渲染标题、段落、粗体 / 斜体 / 行内代码、列表、引用、代码块与安全链接（仅 http/https/mailto/# 链接可点击，其余保留为文本）。空描述显示「未填写…描述」占位；顶部统计请求 / 文件夹 / 已填写描述数量。
- **导出（MOCK-05）**：
  - **Markdown**：H1 集合标题、概览引用（请求数与文件夹数）、集合描述、递归文件夹标题（H2 起按层级递增，最多 H5）与描述、请求标题 `METHOD 名称`（H3 起，最深 H6）+ 方法 / URL / 授权类型列表 + 请求描述、根级请求章节，结尾 `*由 Apilogue 生成*`；`{集合名}-docs.md`（文件名经非法字符清洗）。
  - **HTML**：独立自包含页面（内联 CSS、无外部资源、响应式 + 打印样式），包含 hero 概览、文件夹卡片、请求卡片（方法色标、URL、授权类型、渲染后的描述）；所有用户内容经 HTML 转义（`<b>raw</b>`、`<script>` 不执行），Markdown 描述转换为安全 HTML（标题 / 段落 / 粗体 / 斜体 / 行内代码 / 列表 / 引用 / 代码块 / 安全链接），`javascript:` 等危险链接只显示文本；`{集合名}-docs.html`。
  - 模态底部按钮：`docs-copy-md`「复制 Markdown」、`docs-export-md`「导出 Markdown」、`docs-export-html`「导出 HTML」、`docs-close`「关闭」；导出成功 / 失败在模态底部反馈条与 Toast 显示，并记录保存路径；导出内容不包含任何凭据值（仅授权类型）。
- **数据**：`FolderData` 新增 `description: String`（`#[serde(default)]`，旧状态兼容），随 `state.json`、WebDAV 同步、`.apilogue` 数据包与 Git 友好镜像保存；空描述不破坏既有数据。
- **测试**：`docs::tests::collection_doc_markdown_aggregates_descriptions_and_order`、`collection_doc_html_is_safe_and_self_contained`；实机验证预览层级、复制 Markdown、导出 `orders-docs.md` 与 `orders-docs.html`（未泄露测试用字面量 Token / API Key，原始 HTML 标签已转义）。

### 数据与备份：容量上限与清理（DATA-12）

- 入口：设置侧栏「数据」分组下的 **数据与备份**（`nav-data` / `APILOGUE_START=data`）；清理策略随 `state.json` 的 `cleanup` 字段保存在本机，不随 `.apilogue` 数据包 / WebDAV 同步。
- **策略字段（`CleanupPolicyData`，`normalized()` 自动钳制）**：
  - `history_max` 历史记录最大条数（1–500，默认 50）；`snapshot_max` 响应快照最大条数（1–100，默认 20）；`trash_max` 回收站最大条数（1–100，默认 50）；
  - `history_retention_days` / `snapshot_retention_days` 保留天数（0–3650，默认 0 = 不按时间清理）；
  - `runner_log_max`（20–2000，默认 200）与 `sync_log_max`（10–500，默认 50），仅限制当前会话 Runner Console / WebDAV 同步日志，不写入 `state.json`。
- **自动裁剪**：`save_state` 与 `load_state` 都会调用 `enforce_retention`（`save_state` 在克隆上裁剪后落盘）；每次保存 `state.json` 均按当前策略处理。历史 / 快照列表最新在前，先按天数移除早于截止时间的记录（时间戳为 0 的旧版记录不按天数删除），再按最大条数截断；回收站按最大条数截断；统计返回 `RetentionCleanup { history_removed, snapshots_removed, trash_removed }` 与 `total()`。`HistoryEntry.timestamp_ms` 与 `ResponseSnapshotData.saved_at_ms` 记录毫秒时间（旧数据 serde default 为 0）。
- **页面布局（`screens/data.rs`）**：
  - 左列 `data-main-scroll`：**存储概览**（集合 / 请求、历史、快照、回收站、Cookie、状态文件大小 6 个统计卡，数据目录等宽路径，「前往导入与迁移（.apilogue 数据包）」按钮）；**清理策略与容量上限**（7 个输入：历史 / 快照 / 回收站最大条数、历史 / 快照保留天数、Runner / 同步日志最大条数；范围提示、失焦自动保存策略；`data-cleanup-apply`「应用并立即清理」与 `data-cleanup-reset`「恢复默认」；绿 / 红反馈条）；**自动备份（DATA-05，见下）**；**手动清空**（`data-clear-history` / `data-clear-snapshots` / `data-clear-trash` / `data-clear-cookies`，均走统一确认弹窗并显示当前条数）。
  - 右列：**当前用量与上限**（历史 / 快照 / 回收站 / Runner 日志 / 同步日志 / Cookie Jar 六条 20 段用量条；接近或达到上限时变为琥珀色；显示保留天数）；**文件与目录**（`state.json` / `draft.json` / `layout.json` / Git 镜像目录大小 / 崩溃日志大小 / 自动备份文件数与大小）；**清理规则** 4 条说明。
- **应用与校验**：`parse_cleanup_limit` 对非数字回退默认值、越界钳制并给出中文警告；点击「应用并立即清理」会把规范化后的值写回输入框，立即裁剪内存中的历史 / 快照 / 回收站 / 当前会话日志，写盘并反馈「已清理：历史 -X、响应快照 -Y、回收站 -Z、日志 -W；当前历史 a/b，快照 c/d，回收站 e/f」（无记录时显示「已应用清理策略；当前没有需要清理的记录…」），同时 Toast「清理策略已应用」。`push_history` / `push_trash` / `save_response_snapshot` / `push_runner_log` / `push_sync_log` 也按策略上限截断即时生效。
- **测试**：storage `retention_policy_prunes_by_age_and_max_and_keeps_legacy_timestamps`（按天 / 按条数 / 旧数据保护 / 策略归一化）；app `cleanup_limit_parser_clamps_and_falls_back_with_warnings`。实机验证（预置 4 条历史 / 3 条快照 / 3 条回收站，含过期与旧无时间戳记录）：页面初始显示 4 / 3 / 3 与 5.1 KB 状态文件；将历史 / 快照 / 回收站最大条数改为 2 / 1 / 1、历史保留天数改为 1 后点击「应用并立即清理」，状态条与 `state.json` 变为历史 2（recent-1 / recent-2）、快照 1（snap-recent-1）、回收站 1（trash-1），反馈显示「已清理：历史 -2、响应快照 -2、回收站 -2、日志 -0…」，右侧用量条满额变琥珀色。

### 数据目录与便携模式（DATA-10）

- **解析优先级**（`apilogue_storage::default_data_dir_with_mode()` / `resolve_data_dir(env, exe_dir, base_dir)`）：
  1. 环境变量 `APILOGUE_DATA_DIR`（非空）→ `DataDirMode::EnvOverride`（测试 / 脚本最高优先级）；
  2. **便携模式**：可执行文件同目录存在 `apilogue.portable` → `<exe_dir>/data` → `DataDirMode::Portable`；
  3. **自定义目录**：平台默认目录下 `data-location.json`（`DataLocationData { data_dir }`）记录的目标路径 → `DataDirMode::Custom`；
  4. **默认目录**：`%APPDATA%\Apilogue`（Windows）或 `~/.apilogue` / `.apilogue` → `DataDirMode::Default`。
  - 支持含空格与中文路径（Rust `PathBuf` 原生处理；新增单测使用含空格与中文的临时目录）。
- **页面入口**：设置 → 数据与备份 → **数据目录与便携模式** 卡片（`screens/data.rs::data_dir_card`，位于存储概览下方）。
  - 模式胶囊（默认目录 / 环境变量覆盖 / 便携模式 / 自定义目录）与说明；当前生效目录等宽路径；便携标记与数据目录路径提示；`APILOGUE_DATA_DIR` 生效时的优先提示条；绿 / 红反馈条。
  - 按钮：`data-change-dir`「更改数据目录…」（系统目录选择框 → `apply_data_dir(path, true)`：创建目标目录 → `copy_data_dir` 递归迁移 `state.json` / `layout.json` / 草稿 / `backups/` / `git/` 等（跳过 `data-location.json`，并防止复制进自身子目录）→ 写入平台默认目录的 `data-location.json` → 切换并立即 `persist` 到新目录，反馈迁移文件数，原目录保留为备份）；`data-reset-dir`「恢复默认目录」（清除自定义指针并迁移回解析出的默认目录）；`data-portable-toggle`「启用便携模式 / 退出便携模式」（在可执行文件同目录写入 / 删除 `apilogue.portable` 并将数据迁移到 / 迁出 `<exe_dir>/data`；无写权限时显示中文错误）。
  - 当前目录模式在启动时由 `default_data_dir_with_mode()` 取得并保存到 `App.data_dir_mode`；每次切换后用 `data_dir_mode_for(...)` 重新计算。
  - 状态字段 `data_dir_mode` / `data_dir_feedback`（会话内）；`apply_data_dir` / `pick_data_directory` / `reset_data_directory` / `toggle_portable_mode`；`persist` 与 `persist_layout` 始终写入当前 `data_dir`。
- **崩溃日志与主程序一致**：`main.rs` 的 panic hook 与 `ApilogueApp::new` 都使用 `apilogue_storage::default_data_dir()`，因此便携模式与自定义目录下崩溃日志同样落在生效数据目录。
- **测试**：storage `data_dir_resolution_prefers_env_portable_and_custom_pointer`（四级优先级、空环境变量回退、自定义指针写入 / 读取 / 清除、便携标记、模式 id / 中文标签 / 描述、未知 id 回退）、`copy_data_dir_migrates_nested_files_with_unicode_and_skips_pointer`（嵌套目录 / 中文空格路径 / 跳过 `data-location.json` / 同目录 no-op / 不递归进自身子目录 / 缺失源创建目标目录）。
- **实机验证**（`APILOGUE_START=data`）：页面显示当前模式「环境变量覆盖」与目录；点击「启用便携模式」后在 `target/debug/` 生成 `apilogue.portable` 与 `data/`（含 `state.json` / `layout.json` / `backups/`，共迁移 3 个文件），胶囊变「便携模式」并 Toast「数据目录已切换」；点击「退出便携模式」删除标记并迁回原目录，反馈「已退出便携模式：…」；点击「恢复默认目录」在当前即默认时提示「当前已使用默认数据目录」；通过原生目录选择框选择含空格与中文的 `custom dir 中文` 后迁移 3 个文件、胶囊变「自定义目录」并写入指针；随后以独立 `APPDATA` 预置 `data-location.json` 重启（无 `APILOGUE_DATA_DIR`），应用直接以该自定义目录启动并加载 4 条历史 / 3 条快照 / 3 条回收站。

### 原子写入、校验和与损坏自动恢复（DATA-09）

- **写入安全**：所有 JSON 通过 `atomic_write`（同目录隐藏 `.<文件名>.tmp` → `fsync` → 原子 rename）；`state.json` 额外生成 SHA-256 校验和边车 `state.json.sha256`（`<hex>  state.json\n`）与最近一次有效状态的自动回滚副本 `state.json.bak` / `state.json.bak.sha256`。
- **保存流程**：先判断当前 `state.json` 是否校验通过且为有效 JSON，若是则轮转写入 `state.json.bak`（附带校验和）；随后原子写入新 `state.json` 与 `state.json.sha256`；首次保存（无旧文件）同时写入一份与主文件相同的备份，保证单次保存即具备恢复能力。
- **加载流程**：读取 `state.json` 并校验 UTF-8；若 `state.json.sha256` 存在则比对 SHA-256（捕获字段级篡改 / 位翻转）；校验通过（或旧版文件缺少边车）后进入原有解析 / 迁移流程。校验和不匹配、非法 UTF-8、缺失主文件或 JSON 解析失败时，尝试读取并校验 `state.json.bak`（校验备份边车 + 有效 JSON）：成功后原子写回 `state.json` 与校验和、写出 `recovery-notice.json`（`StateRecoveryNotice { timestamp_ms, reason, restored_from }`）并在启动时弹出 Error Toast「检测到 state.json 损坏（…），已从最近一次备份 state.json.bak 自动恢复」、写入 WARN 诊断日志（target `storage`）；提示一次性消费后删除。主文件与备份均无效时返回 `None`，按默认状态启动且不覆盖原文件。
- **只读模式**：`load_state_readonly` 在主文件损坏时可读取通过校验的备份来取得引导标记，但不写回主文件、不生成恢复提示。
- **迁移集成**：旧版本迁移重写 `state.json` 时同步刷新 `state.json.sha256`，避免校验和过期造成下次启动误判损坏。
- **测试**：storage `state_checksum_backup_and_automatic_recovery`（首次保存生成边车与备份、第二次保存轮转旧版本、字段篡改导致校验和不匹配后从备份恢复并写一次性提示、合法校验和的损坏 JSON 恢复、双损坏返回 None）、`legacy_state_without_checksum_loads_and_gains_backup_on_save`（旧文件无校验和可读、保存后补齐边车与备份并具备恢复能力）、`readonly_load_uses_backup_without_restoring_or_notice`（只读读取备份不写盘不写提示）。
- **实机验证**（`APILOGUE_DATA_DIR` 临时目录）：预置旧状态启动后点击 URL 输入框并按 `Ctrl+S`，生成 `state.json.sha256` / `state.json.bak` / `state.json.bak.sha256`；关闭应用后将 `state.json` 中 `"midnight"` 改为 `"oled"`（合法 JSON 但校验和不匹配），重启后弹出红色 Toast「检测到 state.json 损坏（SHA-256 校验和不匹配（文件中为 7bfb9aa901d5…，实际为 dc761aac8af9…）），已从最近一次备份 state.json.bak 自动恢复」，主文件恢复为备份原内容且校验和匹配、`recovery-notice.json` 已消费删除。
- **限制**：校验和与备份均为本地防损坏 / 无意修改，不防恶意同时篡改主文件与备份；自动恢复只保留一份最近有效备份（不是完整版本历史）；不会自动从 `backups/apilogue-backup-*.apilogue` 反解状态。

### 数据目录结构与迁移文档（DATA-13）

- **文档**：仓库新增 `docs/DATA_DIRECTORY.md`，完整记录：
  - 数据目录四级解析顺序（`APILOGUE_DATA_DIR` → 便携模式 `apilogue.portable` / `<exe_dir>/data` → 平台默认目录 `data-location.json` 自定义指针 → 平台默认目录）与各平台默认路径（含空格 / 中文路径说明）；
  - 目录树与每个文件的写入时机、命名规则与格式：`state.json`、`draft.json`、`layout.json`、`instance.lock` / `instance.json`、`crash.log` / `crash.pending`、`credentials.key`（非 Windows）、`response-preview.<ext>`、`sync-conflict-<unix_ms>.json`、`backups/apilogue-backup-YYYYMMDD-HHMMSS[-N].apilogue`、`git/collections/<sanitized-id>.json` / `environments/` / `globals.json` / `manifest.json` / `README.md`、`data-location.json` 与 `apilogue.portable`；
  - 写入约定：UTF-8、`\n`、2 空格缩进 + 单个结尾换行、原子写入（隐藏 `.<文件名>.tmp` → fsync → rename）、凭据 `enc:v1:` 加密、清理策略裁剪范围；
  - 备份方式（`.apilogue` 数据包 / 自动备份 / Git 镜像 / 整目录复制）与整目录迁移步骤（退出应用、复制目录、Windows DPAPI 跨平台限制、非 Windows 同时复制 `credentials.key`、`instance.*` 可删、指向新目录的四种方式）。
- **应用内入口**：设置 → 数据与备份 → 右列「文件与目录」卡右上角新增 `data-copy-structure`「复制结构说明」按钮，点击把与文档一致的 Markdown 摘要（当前数据目录路径、文件树、写入与备份 / 迁移规则、`docs/DATA_DIRECTORY.md` 引用）写入剪贴板并 Toast「已复制数据目录结构说明」；卡片底部说明同步提及 `docs/DATA_DIRECTORY.md`。
- **测试**：app `data_directory_structure_markdown_lists_files_and_migration_rules`（断言输出包含路径、state/draft/layout、锁文件、credentials.key、备份命名、Git 镜像路径、冲突副本、原子写入、`enc:v1:`、DPAPI 与文档引用）；实机验证 `APILOGUE_START=data`：文件与目录卡显示「复制结构说明」按钮且布局不溢出，点击后剪贴板得到 1328 字符 Markdown（含 `state.json` / `apilogue-backup-YYYYMMDD-HHMMSS` / `docs/DATA_DIRECTORY.md`），弹出成功 Toast。

### 自定义 CA 与客户端证书（SEC-04）

- **入口**：设置 → 代理与网络 → **自定义 CA 与客户端证书** 卡片；配置随 `state.json` 的 `network` 字段保存在本机（`NetworkSettingsData` 新增 `ca_cert_path` / `client_cert_path` / `client_cert_password`，仅本机、不随 `.apilogue` / WebDAV 同步）。
- **自定义根 CA（PEM）**：输入任意 PEM 文件路径或点击「选择文件…」（`network-ca-pick`）；文件可含多个 `-----BEGIN CERTIFICATE-----` 块，每块校验并加入 reqwest Client 根证书（`add_root_certificate`）。文件缺失、无 CERTIFICATE 块、块未闭合或解析失败都会在发送时返回中文错误（`无法读取自定义 CA 证书文件 …` / `未找到 CERTIFICATE PEM 块` / `……块未闭合` / `解析失败`），不会静默回退到忽略校验。
- **客户端证书（mTLS）**：输入路径或点击「选择文件…」（`network-cert-pick`）：
  - `.p12` / `.pfx`：按 PKCS#12 解析并配合「客户端证书密码」（保存时由 `secrets::protect_state` 加密为 `enc:v1:`）调用 `Identity::from_pkcs12_der`；
  - `.pem` / 其他：按合并 PEM 解析（至少一个 CERTIFICATE 块 + 一个 PKCS#8 `-----BEGIN PRIVATE KEY-----` 块，`split_client_pem` 拆分后调用 `Identity::from_pkcs8_pem`）；RSA/EC 传统私钥会提示先转换为 PKCS#8。
- **传递链路**：`PreparedRequest` 新增 `ca_cert_path` / `client_cert_path` / `client_cert_password`；`app.rs::apply_network_tls(prepared, network)` 在单次发送、最终请求预览与集合运行器的 `prepare` 成功后写入（密码仅在配置了客户端证书时传递）；`apilogue-http::client_for` 在存在自定义 TLS 配置时即使系统代理 + 全局校验证书开启也构建专用 Client（`add_root_certificate` / `identity`），并启用 reqwest `native-tls` 特性以支持客户端证书；代理 / 绕过 / HTTP 版本逻辑保持不变。WebDAV 仍使用 WebDAV 页独立 CA 配置，`pm.sendRequest` 使用系统证书。
- **界面**：`screens/network.rs::certs_card`（左列 TLS 卡片下方）包含三个输入、两个文件选择按钮与信息条；右侧「当前生效配置」卡新增「自定义 CA」「客户端证书（带密码）」行；规则卡新增第 5 条「自定义证书」。
- **测试**：http `custom_tls_certificate_helpers_split_pem_and_report_errors`（PEM 证书 / PKCS#8 私钥拆分、传统 RSA 私钥拒绝、未闭合 / 缺块错误、缺失 CA 文件、空 CA、未闭合 CA、无效 PKCS#12、无效 PEM、`client_for` 返回 `HttpError::RequestBuild` 中文错误）；app `network_tls_settings_copy_onto_prepared_request`（trim 传递、无客户端证书时忽略密码）；storage `network_settings_defaults_and_roundtrip_with_encrypted_proxy_password` 扩展 CA / 客户端证书路径往返与客户端证书密码加密断言。
- **实机验证**（Git 自带 OpenSSL 生成测试 CA、服务器证书 SAN `127.0.0.1`/`localhost`、客户端证书与 PKCS#12；Node HTTPS 18331 仅服务端 TLS、18330 要求客户端证书 `rejectUnauthorized: true`）：
  - 仅配自定义 CA 访问 `https://127.0.0.1:18331/hello` → 200；
  - 配置 CA + `client.p12` + 密码访问 `https://127.0.0.1:18330/secure` → 200，`state.json` 中客户端证书密码为 `enc:v1:` 密文；
  - 配置 CA + 合并 PEM（证书 + PKCS#8 私钥，无密码）访问同一 mTLS 地址 → 200；
  - 网络页截图确认新卡片、输入回填与右侧「当前生效配置」行正常显示。

### OAuth2 Token 缓存（SEC-06）

- **授权方式**：请求「授权」标签与集合配置「授权」标签新增 **OAuth 2.0**（`AuthKind::OAuth2` / `auth.kind = "oauth2"`，支持继承集合），字段：Token 端点 URL、Client ID、Client Secret、Scope（可选，空格分隔），均可引用 `{{变量}}`。
- **令牌缓存（持久化 + 加密）**：`AuthData` 新增 `oauth_token_url` / `oauth_client_id` / `oauth_client_secret` / `oauth_scope` / `oauth_access_token` / `oauth_refresh_token` / `oauth_expires_at_ms`（Unix 毫秒，0 表示未知有效期），旧状态经 `#[serde(default)]` 兼容；Client Secret、访问令牌与刷新令牌写入 `state.json` 时经 `secrets::protect_state` 加密（`enc:v1:`），随集合/请求/工作区/历史快照保存，历史快照、回收站等复用同一 `protect_auth` 通道；`.apilogue` 数据包（不含凭据时）、Git 镜像与 Postman 导出脱敏均清空/掩码这三个 OAuth 凭据字段，`collection_contains_credentials` 同样计入。
- **获取与刷新**（`apilogue-core::oauth`）：
  - `oauth_token_needs_refresh(access_token, expires_at_ms, now_ms)`：令牌为空，或 `expires_at_ms > 0` 且距到期 ≤ 30 秒；
  - `build_oauth_token_request(...)`：校验 http/https Token URL 与 Client ID；访问令牌为空/过期且存在 refresh token 时使用 `grant_type=refresh_token`（`refresh_token`、`client_id`、可选 `client_secret` / `scope`），否则使用 `grant_type=client_credentials`（`client_id`、`client_secret`、`scope`）；表单经 `application/x-www-form-urlencoded` 编码；
  - `parse_oauth_token_response(status, body, now_ms)`：非 2xx 提取 `error` / `error_description` 给出中文错误（`OAuth2 Token 端点返回 HTTP 401：invalid_client（bad secret）`），解析 `access_token`、可选 `refresh_token`、`expires_in`（数字或字符串 → 绝对到期时间）与 `token_type`（默认 Bearer）。
- **自动刷新与使用**：发送请求前若生效授权为 OAuth2 且令牌为空/已过期（提前 30 秒），先同步调用 Token 端点（15 秒超时，Blocking HTTP），成功后写回编辑器或集合授权缓存并 `persist`（状态与日志显示「已自动刷新 OAuth2 令牌：…」）；失败则中止发送，响应区显示「OAuth2 Token 获取失败：…」、写入失败历史并保留反馈；`apply_auth` 的 OAuth2 分支以 `Bearer <oauth_access_token>` 注入，令牌为空时警告「OAuth2 访问令牌为空，请先在「授权」标签获取 Token」，Headers 已有 Authorization 时跳过并提示。请求预览、代码片段生成与 curl 复制使用缓存令牌；集合运行器直接使用请求/集合中已缓存的令牌（过期时可在请求中发送一次或点击「获取 Token」刷新）。
- **界面**：`AuthKind` 胶囊新增 `auth-oauth2`「OAuth 2.0」，面板显示四个配置输入与「令牌缓存（加密保存在 state.json）」卡片（状态文字：未获取 / 已缓存 + 有效期 UTC / 已过期将在发送时自动刷新）、`req-oauth-fetch`「获取 Token」（`fetch_oauth_token`，继承集合时刷新集合授权缓存）、`req-oauth-clear`「清除令牌」（`clear_oauth_token`，同时清除 refresh token 与到期时间）与反馈条；集合配置弹窗使用同样布局（`cauth-kind-oauth2` / `cauth-oauth-fetch` / `cauth-oauth-clear`，方法 `fetch_collection_oauth_token` / `clear_collection_oauth_token`）。继承集合的授权摘要通过 `describe_auth` 显示「OAuth2（已缓存令牌 / 未获取令牌 / 令牌已过期）」。
- **测试**：core `oauth_request_builder_switches_grants_and_validates_inputs`、`oauth_token_response_parses_expiry_refresh_and_errors`（授权类型切换与表单编码、URL / ID 校验、expires_in 数字/字符串、错误体解析、30 秒提前过期判断）；app `oauth2_apply_auth_uses_access_token_and_warns_when_empty`（Bearer 注入、空令牌警告、手动 Authorization 优先、`AuthKind` id 往返）；storage `credentials_are_encrypted_at_rest_and_decrypted_on_load` 扩展验证 OAuth Client Secret / 访问令牌 / 刷新令牌不以明文落盘并可解密还原。
- **实机验证**（Node mock `127.0.0.1:18320`：`POST /token` 返回 `tok-N` / `ref-N` / `expires_in: 3600`，`GET /me` 校验 `Bearer tok-N`）：
  - 令牌为空时点击发送：自动以 `grant_type=client_credentials`、`client_id=demo-client`、`client_secret=demo-secret`、`scope=read profile` 获取 `tok-1` 并携带 `Authorization: Bearer tok-1` 请求 `/me` 返回 200，`state.json` 中访问令牌 / 刷新令牌 / Client Secret 均为 `enc:v1:` 密文，`oauth_expires_at_ms` 已更新；
  - 预置已过期访问令牌 `tok-stale` + 刷新令牌 `ref-old` 后发送：自动以 `grant_type=refresh_token`（`refresh=ref-old`）刷新得到 `tok-2` / `ref-2` 并用 `Bearer tok-2` 调用 `/me` 成功；
  - 授权标签点击「获取 Token」：状态更新为「已缓存访问令牌 · 有效期至 … UTC」，弹出 Toast「已获取 OAuth2 令牌」，`state.json` 中缓存更新为密文。

### OAuth 2.0 边界场景（REQ-29）

- **授权面板新增配置**（请求「授权」标签与集合配置「授权」标签各一组）：**授权端点 URL（授权码流程）**（`oauth_authorization_url`）、**设备授权端点 URL（设备码流程）**（`oauth_device_authorization_url`）、**回调端口（授权码流程）**（`oauth_redirect_port`，留空/0 = 默认 53682，合法范围 1024–65535）；`AuthData` 新增三字段（`#[serde(default)]` 兼容旧状态/旧快照，非凭据不额外加密）。面板在令牌卡上方新增「交互式授权流程（REQ-29）」按钮行：`req-oauth-authcode-open` / `req-oauth-device-open`（集合面板为 `cauth-oauth-authcode-open` / `cauth-oauth-device-open`），点击打开对应流程弹窗（目标为当前请求或集合授权）。
- **授权码流程（Authorization Code + 本地回环回调）**：弹窗 `oauth_flow_modal`（宽 700px）：
  - 点击「生成授权链接并开始等待」（`oauth-flow-start`）→ `begin_oauth_authorization_code`：解析授权端点 / Client ID / Scope（支持 `{{变量}}`）→ `resolve_oauth_redirect_port` → `oauth_flow::bind_oauth_callback_listener` 绑定 `127.0.0.1:<端口>`；**端口被占用时自动尝试后续 9 个端口**（`preferred..=min(preferred+9, 65535)`），实际端口变化时在弹窗显示琥珀色提示「回调端口 N 已被占用，已自动改用 M（本次 redirect_uri 为 http://127.0.0.1:M/callback）」；全部被占用给出中文错误与修改端口提示。生成随机 `state`（32 位十六进制）、构造授权 URL（`response_type=code` + `client_id` + `redirect_uri` + `state` + 可选 `scope`，保留授权端点已有 query），显示只读授权链接、回调地址与端口标签。
  - 弹窗按钮：`oauth-flow-copy-url`「复制授权链接」、`oauth-flow-open-browser`「打开浏览器」（Windows `rundll32 url.dll,FileProtocolHandler` / macOS `open` / Linux `xdg-open`，失败或浏览器未弹出时提示复制链接或手动粘贴）、`oauth-flow-copy-redirect`「复制回调地址」、`oauth-flow-cancel`「取消等待」、`oauth-flow-start`（等待中显示「重新生成授权链接」，重新生成会取消旧监听并递增 generation 使旧结果失效）。
  - 后台任务 `wait_oauth_callback` 阻塞等待（30ms 轮询 accept、180 秒超时、`AtomicBool` 取消）：`/favicon.ico` 等非 `/callback` 路径回 404 并继续等待；`GET /callback?...` 用 `parse_oauth_callback_input` 解析（支持完整 URL / 相对路径 / 查询串），校验 `code`、`state` 与 provider `error`，回 200 中文完成页或 400 错误页；回调成功后 UI 线程用 `build_oauth_authorization_code_token_request` + `post_oauth_form` 以 `grant_type=authorization_code`（`code`、`redirect_uri`、`client_id`、可选 `client_secret`）换取令牌并写回缓存（成功 Toast「OAuth2 授权码授权成功」、绿色反馈「授权成功：已缓存访问令牌 · 有效期至 … UTC」）；失败给出中文错误（如 `invalid_grant`）。
  - **PKCE（RFC 7636，S256）**：授权码流程始终启用 PKCE——生成 32 字节随机 `code_verifier`（43 位 base64url）与 `code_challenge = BASE64URL(SHA256(verifier))`；授权 URL 追加 `code_challenge` 与 `code_challenge_method=S256`（弹窗标签显示 `PKCE · S256`），换取令牌时表单附加 `code_verifier`（公共客户端不填 Client Secret 亦可）；成功后清除本次 verifier（授权码一次性），失败保留以便重试；弹窗关闭 / 重新发起时清理。core 新增 `OAuthPkce`、`oauth_pkce_pair()`、`oauth_pkce_challenge_s256()`、`build_oauth_authorization_url_pkce()` 与 `build_oauth_authorization_code_token_request_pkce()`（旧函数保持兼容，等价于不传 PKCE 参数）；verifier / challenge 按 RFC 7636 校验长度与 URL 安全字符集。
  - **手动粘贴回退**：同一弹窗下方「无法打开浏览器 / 回调未到达？手动粘贴回调 URL 或授权码」卡片（`oauth_flow_code_input` + `oauth-flow-manual-submit`「用授权码换取 Token」，Enter 也可提交）：`parse_oauth_callback_input` 接受完整回调 URL（校验 `state`，不匹配报「OAuth state 校验失败：回调中的 state 与本次授权不一致，请重新发起授权」）、相对路径/查询串或纯授权码（不能含空白）；成功时取消后台等待并换取令牌；纯 code 在未生成过授权链接时使用配置端口（默认 53682）的 redirect_uri；已验证的可重新粘贴 `code=...&state=...` 替换输入内容。
- **设备码流程（RFC 8628）**：弹窗内点击「开始设备码流程」（`oauth-flow-device-start`）→ `begin_oauth_device_flow`：解析设备授权端点 / Client ID / Scope → POST 设备授权端点（`client_id`、可选 `scope`，15 秒超时）→ `parse_oauth_device_authorization_response` 解析 `device_code`、`user_code`、`verification_uri`、可选 `verification_uri_complete`、`expires_in`（缺失默认 900）、`interval`（缺失默认 5，clamp 1–60）；弹窗显示大号用户码（26px 等宽 `accent_text`）、有效期标签、验证地址、「复制用户码与地址」（`oauth-flow-device-copy`）、「打开验证页」（`oauth-flow-device-open`）与轮询状态。后台任务 `poll_oauth_device_code` 每 interval 秒 POST Token 端点（`grant_type=urn:ietf:params:oauth:grant-type:device_code`、`device_code`、`client_id`、可选 `client_secret`），用 `classify_oauth_device_token_response` 分类：`authorization_pending` 继续、`slow_down` 间隔 +5 秒（上限 60）、成功保存令牌并 Toast「OAuth2 设备码授权成功」、`access_denied` → 「设备授权被拒绝（access_denied）：用户拒绝了授权请求」、`expired_token`/超过 `expires_in` → 「设备码已过期（expired_token）：请在 N 秒内完成授权后重试」、其他错误原样中文提示；轮询分段 50ms 睡眠保证「取消轮询」（`oauth-flow-cancel`）与关闭弹窗可及时中断。
- **第三方边界处理**：弹窗关闭 / 切换页面 / `Esc` / 遮罩点击调用 `cancel_oauth_flow_worker` 置取消标志并递增 generation，旧任务结果被忽略；打开弹窗时关闭搜索 / 查找替换 / 预览 / 右键菜单等浮层，弹窗打开时屏蔽工作区快捷键。
- **Token 刷新失败提示**：发送请求前 OAuth2 自动刷新失败时（如刷新令牌过期/撤销），响应区错误与 `oauth_feedback` 红色反馈条显示「OAuth2 Token 刷新失败：{错误}。刷新令牌可能已过期或被撤销，请重新授权（授权码 / 设备码流程）或点击「获取 Token」重新获取」（非刷新场景仍为「OAuth2 Token 获取失败：…」）；保留旧刷新令牌与缓存不清空，请求不发送并写入失败历史。
- **测试**：core `oauth_authorization_code_and_device_flow_helpers`（端口归一化、state 随机性、授权 URL 编码保留原 query、回调解析全 URL / 相对路径 / 查询串 / 裸码 / state 不匹配 / provider error / 缺 code / 空白、授权码换令牌表单、设备授权请求与响应解析 / 缺省 / 错误、设备轮询请求编码与 `Pending` / `SlowDown` / `Denied` / `Expired` / `Failed` / `Token` 分类）；core `oauth_pkce_s256_verifier_challenge_and_flow_parameters`（RFC 7636 Appendix B 参考向量、随机 verifier 43 位且两次不同、S256 challenge、授权 URL 条件包含 `code_challenge` / `code_challenge_method=S256`、非法 challenge / 长度拒绝、包含 `code_verifier` 的换令牌表单及公共客户端省略 `client_secret`、无 PKCE 旧函数兼容）；app `oauth_flow::tests::oauth_callback_listener_switches_port_and_handles_callback`（占用端口自动顺延至下一端口、忽略 `/favicon.ico` 并响应 `/callback` 200、state 不匹配报错、取消立即返回、超时含手动粘贴提示、拒绝非 http(s) 链接）。storage `save_load_roundtrip` 继续覆盖 AuthData 新字段的默认兼容。
- **实机验证**（Node mock `127.0.0.1:18980`：`POST /device` 返回 `device_code=dev-1` / `user_code=ABCD-1234` / `interval=1`，`POST /token` 支持 `authorization_code`（`code-callback` → `auth-code-token`、`manual-code` → `manual-token`、其他 `invalid_grant`）、`refresh_token`（`expired-refresh` → 400 `invalid_grant`）、`client_credentials` 与设备码（第 1 次 `authorization_pending`、第 2 次 `device-token`），`GET /api/me` 回显 Authorization）：
  - 预先占用 127.0.0.1:53682 后点击「授权码流程…」→「生成授权链接并开始等待」：弹窗出现琥珀色提示「回调端口 53682 已被占用，已自动改用 53683」，授权链接含 `response_type=code&client_id=demo-client&redirect_uri=http%3A%2F%2F127.0.0.1%3A53683%2Fcallback&state=<32hex>&scope=read+profile`，状态标签「等待中」；向 `http://127.0.0.1:53683/callback?code=code-callback&state=<state>` 发起请求返回 200 授权完成页，应用自动以 `authorization_code` + `redirect_uri=http://127.0.0.1:53683/callback` 换取令牌，弹窗显示绿色「授权成功：已缓存访问令牌 · 有效期至 … UTC」与 Toast「OAuth2 授权码授权成功」，`state.json` 中访问 / 刷新令牌为 `enc:v1:` 密文；随后发送请求携带 `Authorization: Bearer auth-code-token` 返回 200。
  - 手动粘贴回退：点击「复制授权链接」从剪贴板读取到含新 `state` 的链接 → 「取消等待」后在输入框粘贴错误 state 的回调 URL 并提交，显示红色反馈「OAuth state 校验失败：回调中的 state 与本次授权不一致，请重新发起授权」；替换为正确 state 的 `code=manual-code` 回调 URL 后提交成功（mock 收到 `grant_type=authorization_code&code=manual-code`，弹窗显示「授权成功：已缓存访问令牌 · 有效期至 … UTC」）。
  - 设备码流程：点击「设备码流程…」→「开始设备码流程」后显示用户码 `ABCD-1234`、60 秒有效期、验证地址 `http://127.0.0.1:18980/device?code=ABCD-1234`；后台两次轮询 `device_code=dev-1`（先 pending 后成功），弹窗显示绿色「设备码授权成功：已缓存访问令牌 · 有效期至 … UTC」与 Toast「OAuth2 设备码授权成功」，`state.json` 访问 / 刷新令牌更新为密文。
  - Token 刷新失败提示：将请求授权重置为过期访问令牌 `stale-token` + 刷新令牌 `expired-refresh` + `oauth_expires_at_ms=1` 后启动发送，mock 收到 `grant_type=refresh_token` 并返回 400 `invalid_grant`，响应区错误与授权面板红色反馈条均显示「OAuth2 Token 刷新失败：OAuth2 Token 端点返回 HTTP 400：invalid_grant（refresh token revoked）。刷新令牌可能已过期或被撤销，请重新授权（授权码 / 设备码流程）或点击「获取 Token」重新获取」，请求未发送、写入失败历史，旧刷新令牌保留（`state.json` 中仍为非空 `enc:v1:`）。
- **PKCE 实机验证**（Node mock `127.0.0.1:18976`：`/token` 校验 `code=pkce-code` 且 `BASE64URL(SHA256(code_verifier))` 等于预期 challenge 才返回 `pkce-access-token` / `pkce-refresh-token` / `expires_in=3600`）：预置 OAuth2 请求打开「授权码流程…」→ 生成授权链接，弹窗显示 `PKCE · S256` 标签与含 `code_challenge=<43 位>&code_challenge_method=S256` 的授权链接；点击「复制授权链接」解析出 challenge / state / redirect_uri 并写入 mock 预期值；请求 `http://127.0.0.1:53682/callback?code=pkce-code&state=<state>` 返回 200 完成页，mock 日志记录 `POST /token code=pkce-code verifier_len=43 challenge_match=true`；弹窗显示绿色「授权成功：已缓存访问令牌 · 有效期至 … UTC」与 Toast「OAuth2 授权码授权成功」，`state.json` 中访问 / 刷新令牌均 `enc:v1:` 密文，无明文令牌。
- **限制**：REQ-13 列出的 Digest / OAuth 1.0a / OAuth 2.0 / JWT Bearer / AWS SigV4 / Hawk / NTLM 均已实现（见下文各节）；Negotiate / Kerberos 等依赖系统凭据的认证仍未实现；PKCE 固定 S256 且始终开启（无关闭开关 / plain 方法）；授权 URL 为只读展示，不支持自定义额外授权参数；设备码流程的设备授权请求在 UI 线程同步执行（15 秒超时，轮询在后台）；本地回调服务器仅监听 `127.0.0.1` 临时端口且一次仅一个等待中的流程；手动粘贴的纯授权码使用当前配置端口的 `redirect_uri` 换令牌，若授权时 redirect_uri 不同需粘贴完整回调 URL 或在面板调整端口后重试；自定义客户端证书 / mTLS 与代理配置不作用于 OAuth Token 请求（沿用系统代理/默认证书）。

### NTLM（REQ-13）

- **授权方式**：请求「授权」标签与集合 / 文件夹配置「授权」面板新增 **NTLM**（`AuthKind::Ntlm`，`auth.kind = "ntlm"`，别名 `ntlmv2` / `ntlm_v2` / `ntlm-v2`，支持继承）；复用已有用户名 / 密码字段（静态加密与数据包脱敏沿用原有逻辑），用户名支持 `DOMAIN\user` 或 UPN `user@domain`（`split_ntlm_identity` 拆分域），支持 `{{变量}}`。
- **核心协议（`apilogue-core/src/ntlm.rs`）**：`NtlmCredentials`、`NtlmChallenge { flags, server_challenge, target_info }`；自实现 MD4（RFC 1320）与 HMAC-MD5（RFC 2202）；`ntlm_type1_message()` 生成 32 字节 NTLMSSP Type 1（Unicode / OEM / Request Target / NTLM / Always Sign / Extended Session Security / Target Info / 128 / 56 标志）；`parse_ntlm_type2(bytes)` 解析 Type 2（校验签名 / 类型 / 长度，提取服务端 8 字节 challenge、flags 与 TargetInfo，含 MsvAvTimestamp 解析）；`build_ntlm_type3(challenge, username, password, client_challenge, timestamp)` 计算 NT hash = MD4(UTF-16LE 密码)、NTLMv2 hash = HMAC-MD5(NT hash, 大写用户名 + 域)、LMv2 响应与 NTLMv2 blob（`01 01 00 00` + reserved + 8 字节时间戳（优先 TargetInfo 时间）+ 客户端 challenge + TargetInfo + 结束标记）、NTProofStr = HMAC-MD5(NTLMv2 hash, server_challenge + blob) 与 NT 响应（16 字节 proof + blob），组装 64 字节头部 + 域 / 用户名（UTF-16LE）/ 工作站 `APILOGUE` / LM / NT 响应的 Type 3；`ntlm_type3_message` 使用随机客户端 challenge。
- **HTTP 传输（`apilogue-http/src/lib.rs` + `RequestSpec.ntlm_auth` / `PreparedRequest.ntlm_auth`）**：`send_internal` 每个跳重试最多 3 次：收到 `401` 且 `WWW-Authenticate: NTLM`（无 token）时发送 `Authorization: NTLM <Base64(Type1)>`；收到 `WWW-Authenticate: NTLM <Base64(Type2)>` 时解析质询并发送 `Authorization: NTLM <Base64(Type3)>`（也支持首次即返回 Type2）；每次重试前 drain 401 响应体以尽量复用连接；手动 Authorization 头存在 / 流式上传 / 无 NTLM 凭据时不触发；跨域重定向沿用移除 Authorization 规则。
- **App / 界面**：`apply_ntlm_config` 解析用户名 / 密码模板（未定义变量 / 空用户名中文警告跳过，手动 `Authorization` 优先），设置 `RequestSpec.ntlm_auth` 并由 `prepare` 透传；在发送请求、最终请求预览、集合运行器、GraphQL Schema 拉取 / 订阅、代码片段 / cURL 预览路径调用；授权面板 chip 为 `auth-ntlm` / `cauth-kind-ntlm`「NTLM」，表单复用用户名 / 密码双列与说明；徽章显示 `NTLM`，继承摘要显示 `NTLM（NTLMv2）`，`auth_reference_texts` 收集用户名与密码，cURL / 代码片段预览不预生成动态 NTLM 头。
- **测试**：core 2 个单测 `md4_and_hmac_md5_match_rfc_vectors`（MD4 空串 / a / abc / message digest 与 HMAC-MD5 RFC 2202 用例）与 `ntlm_type2_parser_and_type3_builder_work`（构造 Type2 解析、Type1 结构、确定性 Type3 的字段偏移 / 域 / 用户名 / LMv2 / NTProofStr / blob 与用户名拆分、错误路径）；http `ntlm_handshake_sends_type1_then_type3_after_challenge`（本地服务三次请求：无认证 → `WWW-Authenticate: NTLM` → Type1 → Type2 质询 → Type3 → 200 `ntlm-ok`）；app `ntlm_auth_resolves_credentials_and_populates_prepared_request`（`DOMAIN\{{user}}` 模板解析、prepare 透传、不预置 Authorization、手动 Authorization 优先、缺失变量与空用户名警告）。
- **实机验证**：Node HTTP mock `127.0.0.1:18993`（内置独立 MD4 JS 实现并自检空串 `31d6cfe0…`，HMAC-MD5 用 Node crypto 重算 NTProofStr / LMv2）：预置 GET `http://127.0.0.1:18993/ntlm` 与 `ntlm` 授权（`DOMAIN\alice` / `Password123`）：点击发送后服务端日志 `request /ntlm stage=no-auth` → `request /ntlm stage=type1 len=32 flags=0xa0888207` → `request /ntlm stage=type3 user=alice domain=DOMAIN workstation=APILOGUE flags=0x888205 lmLen=24 ntLen=80 proofMatch=true lmMatch=true ok=true`；界面响应 200 显示 `ntlm: "ok"`、`stage: 3`、`username: "alice"`、`domain: "DOMAIN"`、`workstation: "APILOGUE"`、`proofMatch: true`、`lmMatch: true`，授权徽章 `NTLM`。
- **限制**：仅支持 NTLMv2（无 NTLMv1 / LMv1 降级）；不支持 NTLM 会话签名、加密或 SPNEGO / Negotiate 混合质询；真实 IIS 等要求同一 TCP 连接上的 NTLM 握手，客户端已尽力复用 keep-alive 连接但若代理强制断连需服务端容忍；流式文件上传不执行 NTLM 握手；cURL 导出 / 代码片段预览不包含动态 NTLM Authorization 头。

### Hawk（REQ-13）

- **授权方式**：请求「授权」标签与集合 / 文件夹配置「授权」面板新增 **Hawk**（`AuthKind::Hawk`，`auth.kind = "hawk"`，别名 `hawk_auth` / `hawk-auth`，支持继承）；字段：Auth ID、Auth Key、Algorithm（默认 `sha256`，支持 `sha256` / `sha1`）、ext（可选），均支持 `{{变量}}`；存储 `AuthData` 新增 `hawk_id / hawk_key / hawk_algorithm / hawk_ext`（`#[serde(default)]` 兼容旧状态），Auth Key 由 `secrets::protect_state` 加密为 `enc:v1:`，数据包与 Git 镜像脱敏清空。
- **签名实现（`apilogue-core/src/hawk.rs` + `lib.rs` + `model.rs`）**：`HawkCredentials { id, key, algorithm, ext }`；`hawk_timestamp_now()`（秒级 Unix 时间）、`hawk_nonce()`（15 字节随机 URL-safe Base64）、`hawk_payload_hash(algorithm, payload, content_type)`（`hawk.1.payload\n{content-type 去参数小写}\n{payload}\n` 的 SHA-256 / SHA-1 base64）、`hawk_normalized_string(method, url, hash, ext, ts, nonce)`（`hawk.1.header` 版本串 + ts / nonce / METHOD / resource（path + ?query）/ 小写 host / 端口（默认 80/443）/ hash / 转义 ext（`\\` → `\\\\`、换行 → `\n`））、`sign_hawk`（HMAC-SHA256 / HMAC-SHA1 base64，写入 `Authorization: Hawk id="…", ts="…", nonce="…"[, hash="…"][, ext="…"], mac="…"`；`body` 为 `Some` 时计算载荷哈希（空载荷也包含 hash），`None` 时省略 hash；Auth ID / Key 为空、非法 URL/算法/时间戳均中文报错）；`RequestSpec.hawk_auth` 由 `prepare` 在变量 / URL / Headers / Body 解析后签名，流式上传返回 `PrepareError::InvalidHawk`。
- **App / 界面**：`apply_hawk_config` 解析模板（缺失变量 / Auth ID 或 Key 为空 / 非 sha256·sha1 算法中文警告跳过，手动 `Authorization` 优先），在发送请求、最终请求预览、集合运行器、GraphQL Schema 拉取 / 订阅、代码片段 / cURL 预览路径调用；请求与集合 / 文件夹新增 `auth_hawk_{id,key,algorithm,ext}_input` 与 `collection_auth_hawk_*`（数据读写与订阅重绘完整接入）；授权面板 chip 行改为 `flex_wrap` 并新增 `Hawk`（`auth-hawk` / `cauth-kind-hawk`），表单为 Auth ID / Auth Key 双列、Algorithm（180px）/ ext 双列与说明；`AuthKind::badge` 显示 `Hawk`，继承摘要显示 `Hawk（algorithm）`，`auth_reference_texts` 收集四字段，`sync_diff_auth_summary` 输出脱敏 Hawk 摘要；cURL / 代码片段预览不预生成动态 Hawk 头。
- **测试**：core 2 个单测 `hawk_matches_official_hapi_sha256_and_sha1_vectors`（逐字符对照 @hapi/hawk 官方 SHA-256 / SHA-1 / 无 ext / 空载荷向量，含 hash `2QfCt3Gu…` 与 mac `q1CwFoS…` / `qbf1ZPG…` / `U5k16YE…`）与 `hawk_normalized_payload_hash_and_validation`（规范化字符串 / 载荷哈希 / GET 无 body 不含 hash / ext 转义 / 空凭据与非法算法、时间戳错误）；app `hawk_auth_resolves_credentials_and_signs_in_prepare`（模板解析、POST 含 hash、GET 不含 hash、手动 Authorization 优先、缺失变量 / 非法算法 / 空 ID 警告）；storage 加密断言覆盖 `hawk-secret-key-value`。
- **实机验证**：Node HTTP mock `127.0.0.1:18992`（按 @hapi/hawk 规则独立校验 payload hash 与 MAC）：预置 POST `http://127.0.0.1:18992/resource?a=1&b=2`、Body `something to write about`、Header `Content-Type: text/plain`、Auth `hawk`（`dh37fgj492je` / `werxhqb98rpaxn39848xrunpaw3489ruxnpa98w4rxn` / `sha256` / ext `some-app-ext-data`）：点击发送后服务端日志 `authorization=Hawk id="dh37fgj492je", ts="1798788317", nonce="-sRVMCkWPcnmPwLKKZ5Z", hash="2QfCt3GuY9HQnHWyWD3wX68ZOKbynqlfYmuO2ZBRqtY=", ext="some-app-ext-data", mac="KBIor7knSFQZhBmZst3HE7FAJ04Gweq3jySrN8tsGi0="`、`hawk ok ... expectedHash=2QfCt3GuY9HQnHWyWD3wX68ZOKbynqlfYmuO2ZBRqtY= actualHash=2QfCt3GuY9HQnHWyWD3wX68ZOKbynqlfYmuO2ZBRqtY= expectedMac=KBIor7knSFQZhBmZst3HE7FAJ04Gweq3jySrN8tsGi0= actualMac=KBIor7knSFQZhBmZst3HE7FAJ04Gweq3jySrN8tsGi0=`；界面响应 200 显示 `hawk: "ok"`、`id`、`algorithm: "sha256"`、`ext`、`hash`、`macMatch: true`、`receivedBody`，授权标签徽章 `Hawk`。
- **限制**：仅实现 `Hawk` Header 认证（不支持 Bewit / 响应 MAC 校验 / Server-Authorization / Oz `app` 与 `dlg` 字段）；流式文件上传不签名；cURL 导出 / 代码片段预览不包含动态 Hawk 头。

### Digest Auth（REQ-13）

- **授权方式**：请求「授权」标签与集合 / 文件夹配置「授权」面板新增 **Digest Auth**（`AuthKind::Digest`，`auth.kind = "digest"`，别名 `digest_auth` / `digest-auth`，支持继承）；复用已有用户名 / 密码字段（`AuthData.username` / `password`，静态加密与数据包脱敏沿用原有逻辑），支持 `{{变量}}`。
- **算法实现（`apilogue-core/src/digest.rs`，新增 `md-5 = "0.10"`）**：`DigestCredentials { username, password }`、`DigestChallenge { realm, nonce, opaque, algorithm, qop, stale }`、`DigestAlgorithm::{Md5,Md5Sess,Sha256,Sha256Sess}`；`parse_digest_challenge(header)` 解析 `Digest` scheme 的带引号 / 转义 / 无引号参数（realm / nonce / opaque / algorithm / qop 列表 / stale，忽略 charset / userhash 等未知参数；缺失 realm 或 nonce、非 Digest scheme、不支持的算法返回中文错误）；`digest_uri(url)` 取 path + `?query`；`digest_cnonce()` 生成 16 字节随机 hex；`build_digest_authorization(method, url, body, challenge, credentials, cnonce, nc)` 按 RFC 7616 计算 HA1（含 `-sess` 的 HA1 = H(H(user:realm:pass):nonce:cnonce)）、HA2（`auth` 为 H(method:uri)，`auth-int` 额外纳入请求体哈希；优先 `auth`，其次 `auth-int`，无 qop 时走 RFC 2069 旧格式）与 response，输出 `Digest username="…", realm="…", nonce="…", uri="…", response="…", algorithm=…` 以及可选 `qop=auth, nc=00000001, cnonce="…", opaque="…"`。
- **HTTP 传输（`apilogue-http/src/lib.rs` + `apilogue-core::RequestSpec.digest_auth` / `PreparedRequest.digest_auth`）**：`send_internal` 在 `builder.send()` 收到 `401` 且响应含 `WWW-Authenticate: Digest …` 时，若 `req.digest_auth` 存在、未手动设置 Authorization、非流式上传且本跳重试次数 < 2，解析质询并用新 cnonce / nc（1、2…）生成 `Authorization: Digest …` 插入请求头重发；`stale=true` 与新 nonce 可触发第二次重试；跨域重定向仍按既有规则移除 Authorization。
- **App / 界面**：`apply_digest_config` 解析用户名 / 密码模板（缺失变量 / 空用户名中文警告跳过，手动 `Authorization` 优先），设置 `RequestSpec.digest_auth` 并由 `prepare` 透传给 `PreparedRequest`；在发送请求、最终请求预览、集合运行器、GraphQL Schema 拉取 / 订阅、代码片段 / cURL 预览 6 个路径调用；授权面板 chip 为 `auth-digest` / `cauth-kind-digest`「Digest Auth」，表单复用用户名 / 密码输入与说明；徽章显示 `Digest`，继承摘要显示 `Digest Auth`，`auth_reference_texts` 收集用户名与密码，cURL / 代码片段预览不预生成动态 Digest 头。
- **测试**：core 2 个单测 `digest_matches_rfc7616_md5_reference_example`（RFC 7616 §3.9.1 `Mufasa` / `Circle of Life` MD5 向量：response `8ca523f5e9506fed4657c9700eebdbec` 与完整 Authorization 头）、`digest_parses_algorithms_sess_auth_int_stale_and_rejects_bad_input`（SHA-256-sess / auth-int / stale / RFC 2069 无 qop / 非法 scheme、缺 nonce、未知算法、空用户名、空 path URI）；http `digest_challenge_retries_once_with_valid_authorization`（本地服务首次 401 带 SHA-256 质询、第二次请求校验 `Digest username="alice"` / realm / nonce / uri `/secret?a=1` / algorithm=SHA-256 / qop=auth / nc=00000001 / cnonce / opaque / response 后返回 200 `digest-ok`）；app `digest_auth_resolves_credentials_and_populates_prepared_request`（模板解析、`prepare` 透传、手动 Authorization 优先、缺失变量与空用户名警告）。
- **实机验证**：Node HTTP mock `127.0.0.1:18991`（首次请求返回 `401 WWW-Authenticate: Digest realm="apilogue-test", qop="auth", algorithm=SHA-256, nonce="nonce-123", opaque="opaque-abc"`，第二次独立用 Node `crypto` 重算 SHA-256 校验）：预置 GET `http://127.0.0.1:18991/secret?a=1&b=2` 与 `digest` 授权（`Mufasa` / `Circle of Life`）：点击「发送」后服务端日志 `challenge GET /secret?a=1&b=2 no-authorization` → `digest ok method=GET uri=/secret?a=1&b=2 username=Mufasa algorithm=SHA-256 qop=auth nc=00000001 expected=a8cca2795abfb760286a15a605c0f96c9ff146abe30bc7a120519a94c3052989 actual=a8cca2795abfb760286a15a605c0f96c9ff146abe30bc7a120519a94c3052989`；界面响应 200 显示 `digest: "ok"`、`username: "Mufasa"`、`algorithm: "SHA-256"`、`qop: "auth"`、`uri: "/secret?a=1&b=2"`、`nonce: "nonce-123"` 与授权徽章 `Digest`。
- **限制**：支持 MD5 / MD5-sess / SHA-256 / SHA-256-sess 与 qop auth / auth-int（不支持 SHA-512-256、`userhash=true` 与 Negotiate/NTLM 混合质询）；流式文件上传不执行 Digest 重试；cURL 导出 / 代码片段预览不包含动态 Digest Authorization 头；每跳最多重试 2 次。

### JWT Bearer（REQ-13）

- **授权方式**：请求「授权」标签与集合 / 文件夹配置「授权」面板新增 **JWT Bearer**（`AuthKind::JwtBearer`，`auth.kind = "jwt_bearer"`，别名 `jwt` / `jwt-bearer`，支持继承）；字段复用 Token 输入作为 JWT Token（支持 `{{变量}}`），新增 `AuthData.jwt_prefix`（默认 `Bearer`，可自定义如 `JWT` / `Token`）；派生 / 存储的 `AuthData` 旧状态通过 `#[serde(default)]` 自动获得默认前缀。
- **注入逻辑**：App `apply_jwt_bearer_config` 在发送请求、最终请求预览、集合运行器、GraphQL Schema 拉取 / 订阅、代码片段 / cURL 预览 6 个路径解析 Token 与前缀模板，生成 `Authorization: <prefix> <token>`；前缀为空时回退 `Bearer`；Token 为空 / 缺失变量 / 手动 `Authorization` 已存在分别给出中文警告并跳过；代码片段 / cURL 预览的静态认证匹配也能识别 JWT Bearer 并注入当前前缀与 Token。
- **界面**：请求授权与集合 / 文件夹授权面板 chip 行新增 `JWT Bearer`（`auth-jwt-bearer` / `cauth-kind-jwt-bearer`）；表单为 JWT Token（自适应）+ Header 前缀（180px）与说明；`AuthKind::badge` 显示 `JWT`，继承摘要显示 `JWT Bearer（prefix）`，`auth_reference_texts` 同时收集 Token 与前缀，`sync_diff_auth_summary` 输出脱敏 `jwt_bearer · prefix=… · token=***`。
- **测试**：app 单测 `jwt_bearer_auth_uses_custom_prefix_and_resolves_token`（`{{jwt}}` 模板解析、自定义 `JWT` 前缀、空前缀回退 `Bearer`、手动 Authorization 优先、空 Token 与未定义变量警告）。
- **实机验证**：Node HTTP mock `127.0.0.1:18981/me` 校验 `Authorization: JWT eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJ1MSJ9.c2ln`：预置 GET 请求与 `jwt_bearer` 授权（Token 同上、前缀 `JWT`）后点击「发送」，服务端日志 `request GET /me authorization=JWT eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJ1MSJ9.c2ln jwtBearer=ok`，界面响应 200 显示 `jwtBearer: "ok"` 与授权徽章 `JWT`。
- **限制**：仅注入 Authorization Header（不支持放入 Query 参数）；不生成 / 刷新 / 校验 JWT 签名或解析 claims（可在 Pre-request Script 中生成令牌写入环境变量后用 `{{jwt}}` 引用）；不单独支持 `kid` 等头部配置。

### OAuth 1.0a（REQ-13）

- **授权方式**：请求「授权」标签与集合 / 文件夹配置「授权」面板新增 **OAuth 1.0a**（`AuthKind::OAuth1`，`auth.kind = "oauth1"`，支持继承），字段：Consumer Key、Consumer Secret、Access Token、Token Secret、Realm（可选），均支持 `{{变量}}`；存储 `AuthData` 新增 `oauth1_consumer_key / oauth1_consumer_secret / oauth1_token / oauth1_token_secret / oauth1_realm`（`#[serde(default)]` 兼容旧状态），Consumer Secret、Access Token 与 Token Secret 由 `secrets::protect_state` 加密为 `enc:v1:`，数据包与 Git 镜像脱敏同步清空。
- **签名实现（`apilogue-core/src/oauth1.rs` + `lib.rs` + `model.rs`）**：`OAuth1Config { consumer_key, consumer_secret, token, token_secret, realm }`；`RequestSpec.oauth1: Option<OAuth1Config>` 由 `prepare` 在变量 / URL / Headers / Body 解析后调用 `sign_oauth1(method, url, headers, body, config, timestamp, nonce)`（`oauth1_timestamp_now()` 秒级 Unix 时间戳、`oauth1_nonce()` 16 字节随机 URL-safe Base64）：
  - 按 RFC 5849 收集参数：URL Query 参数、`Content-Type: application/x-www-form-urlencoded` 时的请求体表单参数（非表单请求体不参与）、`oauth_consumer_key` / `oauth_nonce` / `oauth_signature_method=HMAC-SHA1` / `oauth_timestamp` / `oauth_token`（非空时）/ `oauth_version=1.0`，排除已有 `oauth_signature`；参数按 RFC 3986 编码（仅 `A-Za-z0-9-._~` 不编码）并按编码后 key / value 排序拼接；
  - Base URL 使用 `scheme://host[:port]/path`（默认端口省略）；签名基串为 `METHOD & encode(base_url) & encode(parameter_string)`，签名密钥为 `encode(consumer_secret) & encode(token_secret)`，`ring::hmac` HMAC-SHA1 后 Base64；
  - 写入 `Authorization: OAuth [realm="…", ]oauth_consumer_key="…", oauth_nonce="…", oauth_signature_method="HMAC-SHA1", oauth_timestamp="…", [oauth_token="…", ]oauth_version="1.0", oauth_signature="…"`（参数值 RFC 3986 编码）；缺少 Consumer Key / Consumer Secret / timestamp / nonce、非法 URL 返回中文错误；流式上传请求体返回 `PrepareError::InvalidOAuth1`；
  - App `apply_oauth1_config` 解析授权字段模板（未定义变量 / Consumer Key 或 Secret 为空中文警告并跳过），手动 `Authorization` 头优先；在发送请求、最终请求预览、集合运行器、GraphQL Schema 拉取 / 订阅、代码片段 / cURL 预览路径与 AWS SigV4 一并接入。
- **界面**：请求授权与集合 / 文件夹授权面板 chip 行新增 `OAuth 1.0a`（`auth-oauth1` / `cauth-kind-oauth1`）；表单为 Consumer Key / Consumer Secret 双列、Access Token / Token Secret 双列、Realm（可选，240px）与说明；`AuthKind::badge` 显示 `OAuth 1.0a`，继承摘要显示 `OAuth 1.0a（HMAC-SHA1）`。
- **测试**：core 3 个单测 `oauth1_matches_twitter_hmac_sha1_reference_vector`（Twitter 官方 OAuth 1.0a 示例：表单参数 + Query 参数，签名 `hCtSmYh%2BiHYCEqBWrE7C7hYmtUk%3D`）、`oauth1_handles_realm_query_params_non_form_body_and_http_default_port`（Realm / 非表单请求体忽略 / 2-legged 无 Token / 不同 nonce 签名不同 / 随机 nonce 与时间戳）、`oauth1_rejects_missing_credentials_and_invalid_url`；app 单测 `oauth1_auth_resolves_credentials_and_signs_in_prepare`（模板变量解析、prepare 生成 `Authorization: OAuth …` 各字段、手动 Authorization 优先与缺失变量跳过）；storage 加密测试补充断言 Consumer Secret / Token / Token Secret 不以明文写入 `state.json`。
- **实机验证**：Node HTTP mock `127.0.0.1:18971`（独立用 Node `crypto` 重算 HMAC-SHA1 签名）：预置 POST `http://127.0.0.1:18971/1.1/statuses/update.json?include_entities=true`、Body `status=Hello%20Ladies%20%2B%20Gentlemen`、Header `Content-Type: application/x-www-form-urlencoded`、Auth `oauth1`（`ck-demo` / `cs-secret` / `tok-demo` / `ts-secret` / Realm `Example`）：点击「发送」后服务端日志 `content-type=application/x-www-form-urlencoded authorization=OAuth realm="Example", oauth_consumer_key="ck-demo", oauth_nonce="Au35B43YmNWmNpZ45-wQCQ", oauth_signature_method="HMAC-SHA1", oauth_timestamp="1798786091", oauth_token="tok-demo", oauth_version="1.0", oauth_signature="mmEFopa6Tm2GeChnNc3XbNGvHZA%3D"` 与 `oauth1 ok realm=Example consumer=ck-demo token=tok-demo method=HMAC-SHA1 ... expected=mmEFopa6Tm2GeChnNc3XbNGvHZA= actual=mmEFopa6Tm2GeChnNc3XbNGvHZA=`；界面响应 200 显示 `oauth1: "ok"`；授权标签截图确认 5 个字段与 `OAuth 1.0a` 徽章。
- **限制**：仅支持 HMAC-SHA1（未提供 PLAIN / RSA-SHA1 选项与交互式 request token 获取流程）；cURL 导出 / 代码片段预览不包含动态 OAuth 1.0a 签名头（发送、最终请求预览与运行器由 `prepare` 签名）；流式文件上传不支持签名。

### AWS Signature Version 4（REQ-13）

- **授权方式**：请求「授权」标签与集合 / 文件夹配置「授权」面板新增 **AWS SigV4**（`AuthKind::AwsSigV4`，`auth.kind = "aws_sigv4"`，支持继承集合 / 文件夹），字段：Access Key ID、Secret Access Key、Region（默认 `us-east-1`）、Service（默认 `execute-api`，如 `s3` / `ec2`）、Session Token（可选），均支持 `{{变量}}`；存储 `AuthData` 新增 `aws_access_key_id / aws_secret_access_key / aws_session_token / aws_region / aws_service`（旧状态 `#[serde(default)]` 兼容），Secret Access Key 与 Session Token 由 `secrets::protect_state` 加密为 `enc:v1:`，数据包默认脱敏与 Git 镜像脱敏同样清空这两个字段。
- **签名实现（`apilogue-core/src/sigv4.rs` + `lib.rs` + `model.rs`）**：`AwsSigV4Config { access_key, secret_key, session_token, region, service }`；`RequestSpec.aws_sigv4: Option<AwsSigV4Config>` 由 `prepare` 在变量 / URL / Headers / Body 全部解析完成后调用 `sign_aws_sigv4(method, url, headers, payload, config, timestamp)`（`aws_sigv4_timestamp_now()` 用 UTC `OffsetDateTime` 生成 `YYYYMMDDTHHMMSSZ`）：
  - 校验时间戳格式、Access Key / Secret Key / Region / Service 非空；URL 缺失主机报错；
  - Canonical URI 保留已有 `%XX` 编码并编码其他非 unreserved 字节；Canonical Query 解码后按 AWS 规则重新编码并按 key / value 排序；Canonical Headers 包含 `host`、`content-type`（如有）与所有 `x-amz-*` 头，按名称排序、空白折叠为单空格；
  - Payload 以 SHA-256 十六进制计入 Canonical Request；使用 `ring::hmac` 按 `AWS4 + secret → date → region → service → aws4_request` 逐级派生签名密钥，输出 `Authorization: AWS4-HMAC-SHA256 Credential=…/date/region/service/aws4_request, SignedHeaders=…, Signature=…`；
  - 自动写入 `X-Amz-Date` 与 `Authorization`；Session Token 非空写入 `X-Amz-Security-Token`；`service == "s3"` 追加 `X-Amz-Content-Sha256`；流式上传请求体返回 `PrepareError::InvalidAwsSigV4`「流式上传请求体暂不支持 AWS SigV4 签名」；
  - App `apply_aws_sigv4_config` 解析授权字段模板（缺失变量 / 凭据为空 / Region 或 Service 为空时中文警告并跳过），手动 `Authorization` 头优先（警告跳过）；在发送请求、最终请求预览、集合运行器、GraphQL Schema 拉取 / 订阅、代码片段 / cURL 预览 6 个 `apply_auth` 路径全部接入。
- **界面**：请求授权与集合 / 文件夹授权面板 chip 行新增 `AWS SigV4`（`auth-aws-sigv4` / `cauth-kind-aws_sigv4`）；表单依次为 Access Key ID / Secret Access Key 双列、Region / Service 双列、Session Token（可选）单列与说明；`AuthKind::badge` 显示 `AWS SigV4`，继承摘要显示 `AWS SigV4（service · region）`。
- **测试**：core 3 个单测 `aws_sigv4_matches_official_iam_example`（AWS 官方 IAM ListUsers 向量：`SignedHeaders=content-type;host;x-amz-date`、签名 `5d672d79c15b13162d9279b0855cfba6789a8edb4c82c400e06b5924a6f2b5d7`）、`aws_sigv4_signs_s3_payloads_session_tokens_and_query_pairs`（S3 Content-Sha256、Session Token、查询排序与路径编码）、`aws_sigv4_rejects_invalid_timestamp_and_missing_fields`；app 单测 `aws_sigv4_auth_resolves_credentials_and_signs_in_prepare`（模板变量解析、prepare 后 Authorization / X-Amz-Date / X-Amz-Security-Token、手动 Authorization 优先与缺失变量跳过）；storage 加密测试补充断言 Secret Access Key / Session Token 不以明文写入 `state.json`。
- **实机验证**：Node HTTP mock `127.0.0.1:18961`（独立重算 SigV4 签名）：预置 POST `http://127.0.0.1:18961/v1/items?b=2&a=1`、Body `{"hello":"sigv4"}`、Header `Content-Type: application/json`、Auth `aws_sigv4`（`AKIAEXAMPLE` / `test-secret-key` / `session-token-123` / `us-east-1` / `execute-api`）：点击「发送」后服务端日志 `request POST /v1/items?b=2&a=1 body={"hello":"sigv4"}`、`headers host=127.0.0.1:18961 content-type=application/json x-amz-date=20270101T064221Z token=session-token-123`、`sigv4 ok accessKey=AKIAEXAMPLE scope=20270101/us-east-1/execute-api/aws4_request signedHeaders=content-type;host;x-amz-date;x-amz-security-token expected=94bf822f... actual=94bf822f...`、`canonicalQuery=a=1&b=2`；界面响应 200 显示 `sigv4: "ok"`；授权标签截图确认 5 个字段与 `AWS SigV4` 徽章。
- **限制**：cURL 导出 / 代码片段预览不包含动态 AWS SigV4 签名头（发送、最终请求预览与运行器由 `prepare` 签名）；流式文件上传不支持签名；不支持 S3 分块上传（chunked payload）与自定义 `X-Amz-Content-Sha256`（仅 `s3` 自动添加）。

### 日志与历史脱敏（SEC-07）

- **统一日志脱敏 `redact_log_text(input, secrets)`**（`app.rs`，复用 DATA-07 `diag_log::redact_diag_text`）：遮蔽行首 `Authorization / Proxy-Authorization / Cookie / Set-Cookie / X-Api-Key / Api-Key / X-Auth-Token` 头值、URL `user:pass@` 密码、敏感 Query 参数（`token / access_token / refresh_token / id_token / api_key / apikey / secret / client_secret / password / passwd / pwd / authorization / session / signature / sig`）与 `Bearer / Basic / Token` 凭据，并替换当前作用域所有启用 Secret 变量的字面值（`collect_secret_literals` 仅取长度 ≥ 3、按长度降序去重；`secret_values_for_redaction` 覆盖全局 / 全部环境 / 当前编辑环境行 / 全部集合变量）；`{{变量}}` 模板与普通文本保留；掩码统一为 `***`（`LOG_SECRET_MASK`）。
- **脚本 Console / 断言脱敏**：`redact_console_entries` 对 `ConsoleEntry.message` 应用 `redact_log_text`，`redact_test_results` 对断言 `name` 与 `error` 应用同一脱敏；单次发送在 Pre-request 与 Tests 脚本结果写回 / 展示前执行（`outcome.logs / tests / error` 原地脱敏），脚本错误文本同样脱敏；集合运行器在回调中对 `result.logs / result.tests / result.error` 以及 Runner Console 的请求行、脚本行、通过 / 失败 / 重试 / 跳过日志统一脱敏（干扰后导出的 JSON / HTML / JUnit 报告中的脚本日志与断言错误同样不含明文凭据）。
- **历史快照脱敏**：`push_history(..., cx)` 始终执行 `redact_history_headers`（复用 IO-15 `redact_headers_text_for_export` 遮蔽敏感请求头字面值，保留 `X-Api-Key: {{api_key}}` 等模板与注释行；`redact_auth_for_export` 遮蔽请求 Auth / OAuth 字面量，持久化时再经 SEC-01 加密）与 `redact_history_secret_values`（用当前 Secret 变量字面值替换历史快照的 URL、Headers、Body、表单字段值、路径变量、GraphQL Query / Variables、Binary 路径、描述与脚本中的明文），`HistoryEntry.url` 也替换 Secret 字面值；随后按 SEC-08 开关执行 `redact_history_request`（敏感头存在时清除请求体）。展示层历史列表继续用 `redact_sensitive_url` 遮蔽 Query / userinfo。
- **测试**：app `sec07_log_redaction_scrubs_credentials_and_secret_literals`（Secret 字面量收集与最短长度过滤、头 / Query / userinfo / Bearer 脱敏且不泄漏、模板保留、Console 与断言 / 错误脱敏）、`sec07_history_redacts_sensitive_headers_auth_and_secret_values`（敏感头遮蔽、模板与注释保留、Auth 字面量遮蔽、URL / Body / 脚本 / 表单 / 路径变量中的 Secret 值替换、空 Secrets 无操作）。
- **实机验证**（Node mock `127.0.0.1:18840`，环境含 Secret `api_secret=my-super-secret-123`、`api_key=key-secret-777`，请求头 `Authorization: Bearer literal-token-999` / `Cookie: sid=cookie-secret-555` / `X-Api-Key: {{api_key}}`、URL `?token=my-super-secret-123`、Auth Bearer 字面量 `auth-literal-888`、Pre-request 与 Tests 脚本 Console 输出敏感值）：发送后 `state.json` 的 `history[0]` 为 `url=...?token=***`、`headers_text` 含 `Authorization: ***` / `Cookie: ***` / 保留 `X-Api-Key: {{api_key}}`、`body_mode=none` 且请求认证密文非明文；响应「测试」标签 Console 4 条分别显示 `Authorization: ***`、`secret=***`、`url ?token=***`、`test secret=***`，断言 1 通过。
- **限制**：仅替换长度 ≥ 3 的 Secret 字面值；脚本源码、描述与 UI 当前正在编辑的内容（以及 `state.json` 顶层编辑器镜像字段）不做就地脱敏；不支持任意自定义密钥名称或二进制负载识别；日志中未被常见模式识别的自由文本凭据需脚本自行避免输出。

### 历史脱敏（SEC-08）

- **开关**：设置 → 数据与备份 → **历史记录与隐私** 卡片（`data-history-redact-toggle`），标题「不记录含敏感头的请求体」，默认开启（`AppStateData.history_redact_sensitive`，`#[serde(default)]` 旧状态自动取默认 `true`，仅本机 `state.json`，不写入 `.apilogue` 数据包 / WebDAV 快照）；卡片显示当前历史条数（`SEC-08 · 现有历史 N 条`）。
- **规则**（`app.rs::redact_history_request(&mut RequestData, enabled) -> bool`，在 `push_history` 写入历史前统一应用）：
  - 开关关闭时不做任何处理；
  - 开关开启且快照的 `headers_text` 含敏感请求头（`header_name_is_sensitive`：Authorization、Proxy-Authorization、Cookie、Set-Cookie、X-Api-Key、Api-Key，或名称含 token / secret / apikey / api-key / password）时，清空 `body_text`、`form_fields`、`binary_path` 并把 `body_mode` 置为 `"none"`；请求头与 URL 保留（其中字面值凭据已由 SEC-07 `redact_history_headers` / `redact_history_secret_values` 遮蔽，模板保留；展示层仍由 SEC-11 脱敏）；
  - 无敏感请求头（注释行里的 `# Authorization: ...` 不算）或本来没有请求体时保持原样；仅影响之后新增的历史记录，已有历史不会被改写。
- **切换**：`toggle_history_redact_sensitive(cx)` 翻转并立即 `persist`，Toast 提示「已开启历史脱敏：敏感请求不记录请求体」/「已关闭历史脱敏：历史将记录完整请求体」。
- **测试**：app `history_redaction_strips_body_only_for_sensitive_headers_when_enabled`（敏感头 raw / form-data / binary 均清除并返回 `true`、敏感头保留、关闭开关与无敏感头保持原样、注释中的 Authorization 不算、无请求体返回 `false`）；storage `save_load_roundtrip` 断言默认 `history_redact_sensitive = true` 与 `false` 往返。
- **实机验证**（本地 mock `127.0.0.1:18310` 返回 200 JSON，预置含 `Authorization: Bearer super-secret-token` 与 raw 请求体的工作区请求）：
  - 开关开启时点击发送：`state.json` 历史 `history[0].request` 的 `body_mode="none"`、`body_text=""`，`headers_text` 仍含 `Authorization: ***`（模板保留）与 `X-Tenant-Id`；
  - 开关关闭后重新发送：`history[0].request` 的 `body_mode="raw"`、`body_text` 为完整的 `{"secret":"body-secret"}`；
  - 数据页点击「历史记录与隐私」开关：卡片变为绿色「不记录含敏感头的请求体（已开启）」并弹出 Toast，`state.json` 中 `history_redact_sensitive` 由 `false` 更新为 `true`。

### 本地 Mock 服务（MOCK-02 / MOCK-03 / MOCK-07 / MOCK-08）

- **新增 crate `apilogue-mock`**（仅依赖 `apilogue-core` 与 `native-tls`）：
  - `MockRoute { id, name, method, path, status, headers, body, delay_ms, variables }`、`MockTlsConfig { p12_path, password }`、`MockServerConfig { port, auto_port, cors_enabled, routes, tls }`、`MockRequestLog { id, timestamp_ms, method, path, status, elapsed_ms, matched, route_name, note }`、`MockServer::{start, local_addr, base_url, shutdown, logs, clear_logs}`；
  - 后台线程基于 `std::net::TcpListener` 仅监听 `127.0.0.1`，最小 HTTP/1.1 解析（请求行 / 头 / `Content-Length` 丢弃请求体），支持 `:param` 路径段与末尾 `*` 通配；响应模板通过 `apilogue_core::resolve_template` 渲染（路由基础变量 + 路径参数 + query 参数覆盖，支持 `{{$guid}}` 等动态变量），`HEAD` 保留 Content-Length 不输出体，`OPTIONS` 预检 204 + CORS 头，未匹配返回 404 JSON；路由 `delay_ms` 在连接线程睡眠不阻塞 accept；
  - 端口占用且 `auto_port=true` 自动尝试 `port+1..=port+20`，否则返回中文错误；`port=0` 由系统分配；`shutdown()` 幂等，日志最新在前最多 200 条、`clear_logs` 不重置 id；可选 HTTPS 读 PKCS#12 并用 `native_tls::TlsAcceptor` 握手（缺失 / 无效证书返回中文错误）；7 个集成测试覆盖路由 / 模板 / CORS / 日志 / 停服 / 端口自动切换 / TLS 错误。
- **存储**：`MockSettingsData { port(默认 18080), auto_port, cors_enabled, default_delay_ms, environment_id, https_enabled, identity_path, identity_password, rules }`（`normalized()` 钳制端口 1–65535 / 延迟 0–60000 / 规则最多 200 条 / 状态码 0 或 100–599）；`MockRuleData { id, name, collection_id, request_id, example_name, method, path, status, delay_ms, enabled }`；`identity_password` 经 `secrets::protect_state` 加密，仅本机 `state.json`，不进入数据包 / WebDAV。
- **应用集成（`app.rs` + `screens/mock.rs` + `screens/settings_common.rs`）**：
  - 设置侧栏「应用」新增「本地 Mock 服务」入口（`nav-mock`，Terminal 图标，`SettingsTab::Mock`，`APILOGUE_START=mock`），状态栏显示「Mock 服务未运行」或「Mock 运行中 · http://127.0.0.1:端口」；
  - App 状态 `mock` / `mock_port_input` / `mock_delay_input` / `mock_identity_input` / `mock_identity_pass_input` / `mock_server: Option<MockServer>` / `mock_base_url` / `mock_feedback` / `mock_selected_rule` 与规则编辑 6 个输入；`mock_setting(cx)` 解析端口 / 延迟并保留开关 / 环境 / 规则；`mock_variables(cx)` 合并全局 + 选定环境（空 = 跟随当前激活环境）；`build_mock_routes(cx)` 按规则启用状态解析请求 / 示例（`find_example_for_rule`：空 = 最新示例，否则名称精确优先、再大小写不敏感包含匹配）/ 方法 / 路径（`derive_mock_path` 解析变量、去 scheme/host/query、未解析 `{{name}}` → `:name`）/ 状态码（规则 0 = 示例状态码）/ 延迟（规则 0 = 全局默认）/ Headers（过滤 Content-Length / Connection / Transfer-Encoding / Keep-Alive，缺省补 Content-Type）；缺失请求 / 示例生成跳过警告；
  - 按钮与动作：`mock-add-rules`「从响应示例添加规则」为每个带响应示例且尚无规则的请求创建规则并选中首条；`mock-rule-select-{i}` 载入规则表单，`mock-rule-toggle-{i}` 直接启用 / 停用，`mock-rule-del-{i}` 删除，`mock-rule-save` 校验状态码 100–599 / 延迟 0–60000 后保存并提示需重启生效；`mock-start` / `mock-stop` 启停服务并写入反馈条与 Toast（启动时反馈含实际端口 / 路由数 / 跳过原因）；`mock-toggle-auto-port` / `mock-toggle-cors` / `mock-toggle-https` / `mock-env-active` / `mock-env-{id}` 环境选择 / `mock-identity-pick` 证书选择；`mock-logs-refresh` 重绘拉取实时日志、`mock-logs-clear` 清空日志；
  - 页面布局（`screens/mock.rs`）：左列 **Mock 服务** 卡（状态条、端口 / 默认延迟 / 自动换端口 / CORS、环境 chips、HTTPS 开关与 PKCS#12 路径 + 密码、启动 / 停止与反馈条）+ **Mock 规则** 卡（说明 + 添加按钮、规则列表（启用勾选、方法 / 路径 tag、请求 / 示例 / 状态 / 延迟摘要、删除）、选中规则的编辑表单（规则名称 / 方法覆盖 / 路径覆盖 / 示例名 / 状态码覆盖 / 延迟 / 保存规则））；右列 **运行概览** 卡（状态、监听地址、端口、路由数、环境、传输与 CORS、默认延迟）+ **请求日志** 卡（实时拉取 `server.logs()`，按 HTTP 状态着色，显示方法 / 路径 / 状态 / 耗时 / 命中路由或未匹配说明，最新在前，空态引导）。
- **测试**：`apilogue-mock` 7 个集成测试（见上）；storage `mock_settings_roundtrip_encrypts_identity_password_and_normalizes`；app `mock_route_path_derivation_and_example_lookup_handle_overrides`；全仓共 315 个单测。
- **实机验证**（预置含 2 个示例（200 / 404）的请求与环境变量 `tenant_id=acme-mock`）：
  - `APILOGUE_START=mock` 打开页面并截图；点击「从响应示例添加规则」生成规则（`GET /v1/users/:id` 自动推导）→ 重启服务加载 1 条路由；
  - `GET http://127.0.0.1:18080/v1/users/42?x=9` → `200 OK`，`{"id":"42","tenant":"acme-mock","guid":"<uuid>","fixed":"ok"}`（路径参数、环境变量与 `{{$guid}}` 动态变量生效，CORS 头存在）；`OPTIONS` 预检 → `204` + 完整 CORS 头；`POST /v1/users/42` → 404 method 不匹配；`GET /nope` → 404 JSON；日志卡实时显示「GET /v1/users/7 200 50 ms · 命中路由 · 获取用户」；
  - 将规则覆盖为 `example_name=404` / `status=410` / `method=POST` / `path=/custom/:id` / `delay_ms=20` 后启动：`POST /custom/7` → `410 Gone`、`X-Error: not-found`、`{"error":"not found","id":"7"}`；`GET /custom/7` → 404（方法覆盖生效）。

### 单实例与写锁（DATA-11）

- **写锁文件**：启动时在生效数据目录获取 `instance.lock` 独占文件锁（Rust 标准库 `File::try_lock`，不引入额外依赖）；持有期间把 `{ pid, acquired_at_ms }` 元数据写入同目录的 `instance.json`（因 Windows 字节区间锁会阻塞其他句柄读取，元数据与锁文件分离）。锁随进程退出 / RAII `InstanceLock` 释放，`Drop` 时先移除 `instance.json` 再解锁；异常退出残留的元数据会在下一次成功获取时覆盖。
- **只读回退**：若同一数据目录已被其他 Apilogue 实例持有写锁（`LockError::Locked { info }`）或无法创建 / 打开锁文件（`LockError::Io`），第二个实例仍可打开查看数据，但进入 **只读模式**：`persist` / `persist_layout` / 自动草稿 `save_active_draft` / 丢弃草稿 `clear_draft` / 脚本设置与首次同步标记写入 / 手动「立即备份」全部跳过，不写 `state.json`、`layout.json`、`draft.json`、`backups/` 与 `git/`；启动时弹出错误 Toast「数据目录被 PID N 占用，已进入只读模式」（I/O 失败时为「无法获取数据目录写锁，已进入只读模式」）。
- **重试与切换**：设置 → 数据与备份 → **单实例与写锁** 卡片（`DATA-11 · instance.lock`）显示状态胶囊（已持有写锁 / 只读模式）、本进程 PID、获取时间（UTC）、锁文件路径或占用实例 PID / I/O 错误、反馈条与 `data-lock-retry`「重试获取写锁」；占用实例退出后点击即可获取写锁、立即 `persist` 并把当前内存状态写盘，Toast「已获取数据目录写锁，恢复正常写入」。切换数据目录（DATA-10）会先释放旧目录锁、复制数据后在目标目录重新获取写锁，目标被占用时保持只读并在反馈中注明。
- **同步写入与本地编辑互斥**：同一实例内的所有写盘（请求保存、草稿、布局、备份、Git 镜像、WebDAV 下载应用）在 UI 线程串行执行；WebDAV 下载应用远端前会先把未保存编辑保留为草稿 / 冲突副本（DAV-21），避免覆盖本地修改。数据目录复制迁移时跳过 `instance.lock` / `instance.json` / `data-location.json`。
- **测试**：storage `instance_lock_is_exclusive_reports_holder_and_releases_on_drop`（独占获取、元数据可读、二次获取返回 `Locked` 且能读到持有者 PID、释放后可重取、所有者文件清理、不可写路径返回 `Io` 错误）；实机验证：实例 A 启动后卡片显示「已持有写锁」、PID 6660、`instance.json` 记录 A；同数据目录启动实例 B 后立即只读并弹出占用 Toast，卡片显示「只读模式」与占用实例 PID 6660，点击「重试获取写锁」仍失败且不写盘；优雅关闭 A 后（`instance.json` 被清理）在 B 点击「重试获取写锁」成功，`instance.json` 更新为 B 的 PID 10164、`state.json` 落盘、卡片恢复「已持有写锁」并 Toast「已获取数据目录写锁，恢复正常写入」；关闭 B 后 `instance.json` 移除、`instance.lock` 保留。

### 自动备份（DATA-05）

- 入口：设置 → 数据与备份 → **自动备份（配置数据包快照）** 卡片；配置随 `state.json` 的 `auto_backup` 字段保存在本机（`AutoBackupData { enabled, interval_minutes, max_files, include_history, include_credentials, last_backup_ms }`，默认关闭 / 30 分钟 / 10 个 / 含历史 / 不含凭据）。
- **备份文件**：写入 `<data_dir>/backups/apilogue-backup-YYYYMMDD-HHMMSS.apilogue`（UTC 时间戳；同一秒重复备份追加 `-2`、`-3` 后缀），复用 `.apilogue` 配置数据包格式（`bundle_from_state`，2 空格缩进 + 结尾换行）。
- **内容选项**：`include_history` 默认开启，包含最多 50 条历史；`include_credentials` 默认关闭，备份自动剔除 Auth Token / 密码 / API Key 字面量、Secret 环境/全局/集合变量值与 WebDAV 密码（`{{变量}}` 模板保留），开启时显示红色警告并保留明文（模式同 `.apilogue` 导出）。
- **触发与保留**：启用开关时立即创建首个备份并将 `last_backup_ms` 置 0 强制触发；此后每次 `persist`（Ctrl+S、发送请求、修改环境 / 设置等）检查距上次备份是否达到 `interval_minutes`（1–1440，默认 30），到期时写入新备份并更新 `last_backup_ms`。每次写入后按 `max_files`（1–100，默认 10）只保留最新文件，删除最旧的备份（文件名按时间戳 + 后缀排序）。「立即备份」（`data-backup-now`）不受开关与间隔限制，可随时手动创建。备份间隔 / 保留数量支持失焦与 `parse_cleanup_limit` 校验（非法回退 / 越界钳制并记录反馈）。
- **页面**：卡片包含启用开关（`data-auto-backup-toggle`）、间隔（1–1440）与保留数量（1–100）两个输入、包含历史（`data-auto-backup-history`）/ 包含凭据（`data-auto-backup-credentials`）两个选项、`backups/` 目录路径、最近备份时间与当前文件数、最近 3 个备份文件名与大小、绿 / 红反馈条（最近一次自动 / 手动备份结果）与「立即备份」按钮；右列「文件与目录」卡增加自动备份文件数与占用大小。
- **测试**：app `auto_backup_writes_scrubbed_bundle_prunes_old_files_and_formats_stamp`（策略归一化、时间戳格式、脱敏备份不含凭据、含凭据模式、同秒后缀不与旧文件冲突、按上限清理旧文件、`list_backup_files` 排序）；实机验证：点击立即备份生成 `apilogue-backup-20261228-145946.apilogue`（18.5 KB），开启自动备份后立即生成第二个备份（`state.json` 中 `auto_backup.enabled=true`、`last_backup_ms` 更新），将保留数量改为 1 后再次点击「立即备份」只保留最新 1 个文件，右列「自动备份 backups/ · 1 个文件 · 18.5 KB」与反馈条同步更新。

### 数据版本迁移与迁移保护（DATA-02 / UPD-19）

- **版本号**：`STATE_SCHEMA_VERSION = 2`，`state.json` 的 `schema_version` 随每次保存写回当前版本；旧字段继续由 `serde(default)` 兼容。
- **加载流程（`apilogue-storage::load_state`）**：
  1. 读取 `state.json` 并以 `serde_json::Value` 解析；解析失败记录错误并返回 `None`（不覆盖损坏文件）。
  2. 读取原始 `schema_version`；缺失时按旧版 v1 处理。
  3. **未来版本保护**：`schema_version > 2` 时拒绝加载并保持原文件不变，写入一次性迁移提示（`status = "future"`）与 `migration.log`。
  4. **迁移前自动备份**：旧版本（v0/v1）先将原始 `state.json` 文本原子写入 `backups/state-pre-migration-v{from}-to-v{to}-{unix_ms}[-N].json`；备份失败则中止迁移，按旧数据兼容解析返回并写入失败提示（原文件不变）。
  5. **迁移链**：`migrate_state_value` 按版本逐级执行（v0→v1 补版本说明；v1→v2）：
     - 主题别名规范化：`light/daylight → daylight`、`dark/空 → midnight`、`high_contrast/high-contrast/contrast → high_contrast`、`warm/warm_paper → warm`、`oled/oled_black → oled`、`system/auto → midnight + follow_system_theme = true`、未知主题回退 `midnight`。
     - 更新通道未知值回退 `stable`；`update.interval_minutes` 钳制 30–10080；`cleanup` 策略与 `auto_backup` 策略按 `normalized()` 归一化；`websocket` 设置（Ping 间隔 / 消息上限 / 保存列表）归一化；网络字段（代理 / PAC / CA 路径等）去除首尾空白。
  6. 迁移后的 JSON 先做 `AppStateData` 反序列化校验并稳定序列化，再原子写回 `state.json`；若校验或写入失败，原文件保持不变并回退解析旧内容，写入失败提示（`status = "failed"`）。
  7. 成功后写入 `migration-notice.json`（`MigrationNotice { from_version, to_version, status, backup_path, notes, error, timestamp_ms }`），并向 `migration.log` 追加 `时间戳 vX -> vY migrated/failed/future 路径/错误`。
- **启动提示**：`ApilogueApp::new` 先使用 `load_state_readonly` 读取引导标记（不加锁、不迁移、不写入），获取写锁与迁移后的状态后调用 `take_migration_notice` 读取并删除一次性提示：迁移成功显示信息 Toast「已完成数据迁移 v1 → v2（N 项规范化），已备份旧数据到 backups/…」；失败显示错误 Toast「数据迁移失败，已回退到 vN 旧数据：…」；未来版本显示错误 Toast 说明拒绝加载。Toast 现支持自动换行（`paragraph`）以完整显示较长迁移 / 错误信息。
- **测试**（`apilogue-storage/src/migrate.rs` 6 个单测）：`v1_state_is_backed_up_migrated_to_v2_and_notice_is_one_shot`（主题 / 通道 / 更新间隔 / 清理 / 自动备份 / WebSocket / 网络全部规范化、原文件备份内容一致、`schema_version=2`、提示只消费一次、日志记录）；`missing_schema_is_treated_as_v1_and_system_theme_becomes_explicit`；`future_schema_is_rejected_without_touching_data`；`backup_failure_aborts_migration_and_rolls_back_to_old_state`（`backups` 被占用为文件时旧状态仍可读取、原文件未改、失败提示）；`v2_state_loads_without_migration_or_notice`；`migration_chain_rejects_non_object_state`。
- **实机验证**：构造 v1 `state.json`（`theme=light`、`update_channel=weird`、`update.interval_minutes=1`、`cleanup.history_max=9999`、`auto_backup` 越界、`websocket` 越界、`pac_url` 带空格）启动应用：约 0.9 秒截屏显示信息 Toast「已完成数据迁移 v1 → v2（6 项规范化），已备份旧数据到 backups/state-pre-migration-v1-to-v2-…json」；`state.json` 变为 `schema_version=2`、`theme=daylight`、`update_channel=stable`、`interval_minutes=30`、`history_max=500`、`auto_backup.interval_minutes=1 / max_files=100`、`websocket.ping_interval_ms=600000 / max_message_bytes=1024`、`network.pac_url` 已 trim；`backups/state-pre-migration-v1-to-v2-*.json` 与启动前原文完全一致；`migration.log` 记录 `v1 -> v2 migrated …`；`migration-notice.json` 启动后已删除。

### Git 友好存储与稳定序列化（AUTO-04 / AUTO-06）

- 入口：设置 → 关于 Apilogue → 本地数据 →「Git 友好存储（分文件 JSON 镜像）」开关（`about-git-store-toggle`）。
- 开启后每次保存（Ctrl+S、发送请求、修改环境/变量、切换设置等调用 `persist` 的操作）都会把当前工作区写出到 `<data_dir>/git/`：
  - `collections/<id>.json`：每个集合一个文件（嵌套文件夹、请求、集合变量、授权、描述、脚本）；
  - `environments/<id>.json`：每个环境一个文件（变量、Secret 标记、启用状态、说明）；
  - `globals.json`：全局变量数组；
  - `manifest.json`：格式 `apilogue-git-store`、版本 1 与排序后的文件清单（无时间戳/设备名，避免无意义改动）；
  - `README.md`：说明源数据为上一级 `state.json`，并提示请求体/脚本不做脱敏。
- 稳定输出（AUTO-06）：2 空格缩进、结构体固定字段顺序、`\n` 换行与单个结尾换行；相同工作区数据重复写入字节完全一致。`state.json`、`layout.json`、`.apilogue` 数据包与 Postman / Postman Environment 导出也采用稳定 pretty JSON + 结尾换行，减少 Git diff 噪声。
- 脱敏：集合 / 请求 Auth 的 Token、密码、API Key 字面量清空（`{{变量}}` 模板保留）；Secret 集合 / 环境 / 全局变量值清空；敏感请求头（Authorization / Cookie / X-Api-Key 等）的非模板值替换为 `***`；URL userinfo 密码与敏感查询参数值（token / api_key / secret / password 等）替换为 `***`。请求体、脚本源码与描述不做静态脱敏（README 中提示）。
- 陈旧清理：集合 / 环境被删除或 id 变化后，旧 `<id>.json` 会在下次写入时移除并更新 manifest；写入使用原子替换；结果在关于页显示（集合 / 环境 / 全局变量数量、文件数与清理数量）。
- 手动维护：开启后可点击「立即写入镜像」强制刷新；关闭后不再自动更新，已有 `git/` 目录文件保留；本开关仅保存在 `state.json`（本机），不随 `.apilogue` 或 WebDAV 同步，真实数据源始终是 `state.json`，镜像文件不会回写应用。
- 测试：`apilogue-storage` 单测 `stable_pretty_json_is_deterministic_and_newline_terminated` 与 `git_store_writes_redacted_stable_files_and_cleans_stale_items`。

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
  - `描述`（请求描述，REQ-17）：左右两栏 Markdown 文档编辑与实时预览（`reqtab-description`，标签有内容时显示 `MD` 徽章）：左侧宽 50% 源码编辑器（等宽字体，绑定 `description_input`，修改即标记未保存并写入草稿）；右侧实时预览（`description-preview-scroll` 可纵向滚动）支持标题 `#`–`######`、段落（软换行合并）、无序 / 有序列表（按缩进嵌套）、**任务列表**（`- [ ]` / `- [x]` / `- [X]`，缩进沿用列表缩进，已勾选显示薄荷绿勾选框与弱化文字）、引用块（左侧强调色竖条）、**GFM 表格**（表头 + 分隔行 `:---` / `:---:` / `---:` 决定左 / 中 / 右对齐，单元格支持行内 Markdown 与 `\|` 转义竖线，缺列补空、卡片边框 + 交替行分隔线、横向自适应列宽）、围栏代码块（``` / ~~~，显示语言名，最多预览 200 行）、分隔线 `---` / `***` / `___`，以及行内 **粗体**、*斜体*、***粗斜体***、~~删除线~~、**嵌套强调**（如 `**粗体 *斜体* 尾**`、`*斜体 **粗体** 尾*`、`~~**删除粗体**~~`，按组合输出 `InlineSpan::Styled`）、`` `行内代码` ``、`[链接](url)`（链接显示强调色并附 URL）与反斜杠转义；空描述显示「暂无描述」空态并显示块数 / 字符数统计。描述保存在 `RequestData.description`，随 `state.json`、自动草稿、历史请求快照、`.apilogue` 数据包与 WebDAV 集合同步；切换请求自动回填 / 清空，未保存保护与历史恢复同样覆盖描述字段；Postman 请求级 `description` 已双向映射（见导入导出章节），集合文档导出（`docs.rs`）同步支持表格（`<table>` + 对齐样式）、任务列表（`<ul class="task-list">` + 禁用勾选框）、`<del>` / `<strong><em>` / 组合样式并按 HTML 转义所有文本。测试：core `markdown_parses_tables_task_lists_and_nested_emphasis`；app `markdown_to_html_renders_tables_task_lists_and_nested_emphasis`；实机验证（`APILOGUE_START=workspace` 预置含表格 / 任务列表 / 嵌套强调 / 删除线的请求描述）：描述标签右侧预览渲染表头（数量右对齐）、两行数据、空 / 勾选任务项、粗体 + 嵌套斜体 + 删除线与粗斜体，标签显示 `MD` 徽章与「6 个块 · 172 字符」。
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
  - **网络时间线（RES-13）**：`PreparedRequest.collect_timeline` 为真时（工作区发送请求默认开启），传输层在计时请求前做一次 best-effort 连接探测：DNS 解析（`ToSocketAddrs`）→ TCP 连接（`connect_timeout`，探测预算 min(请求超时, 3 秒)）→ HTTPS 的 `native-tls` 握手（遵守 `verify_tls` 与自定义 CA）；随后用真实 `ttfb_ms` 减去连接阶段得到「等待响应」`wait_ms`，以及真实 `download_ms`、`total_ms`，产出 `NetworkTimeline { dns_ms, tcp_ms, tls_ms, wait_ms, ttfb_ms, download_ms, total_ms, note }`（`tls_ms=None` 表示明文 HTTP 未探测）。显式/环境代理连接跳过探测并写 `note`，探测失败只写 `note` 不影响发送；跟随重定向时 `note` 标注分段来自初始 URL。`Headers` 标签在大小/耗时条下方新增「网络时间线」卡片：标题行 `总 N ms · 首字节 N ms · 下载 N ms`、按阶段权重的 5 色分段条（DNS / TCP / TLS / 等待 / 下载）、每段 `N ms` 与百分比图例（未探测阶段显示 `— 未探测`）及提示条。`HttpResponseData.timeline: Option<NetworkTimeline>` 默认 `None`，因此库调用方 / Runner / 现有测试不增加额外连接。限制：分段来自独立连接探测而非实际复用连接（TLS 会话复用 / Keep-Alive 下不代表真实握手）；代理连接、SOCKS 不提供连接分段；客户端证书（mTLS）场景 TLS 探测可能失败并写入 `note`。
  - **Hex / ASCII 视图（RES-12）**：`Body` 工具栏新增 `Hex`，按 `offset + 16 字节十六进制 + ASCII` 显示原始响应字节（最多显示前 6 KB 并提示截断），适合 binary / 图片 / 乱码响应；搜索框仅作用于 Pretty / Raw。
  - **复制原始响应头（RES-10）**：`Headers` 标签工具栏的复制按钮把 `HTTP/x.y code text` 状态行 + 全部 Header 行写入剪贴板（底部提示「已复制到剪贴板」）。
  - **大响应保护与二进制检测（RES-11 / RES-18）**：
    - 响应体按流式读取（手动解压 gzip / deflate / brotli / zstd 后）最多保留 **20 MB**，超出即截断并标记 `body_truncated`，避免解压炸弹或超大响应耗尽内存；界面显示「响应体已截断」徽章、底部「已截断（上限 20.00 MB）」提示与说明文字；文本/JSON/XML 响应先截取前 200 KB 解码文本，最多索引 20,000 行，再按每页 400 行分页展示（Body Pretty / Raw 可翻页查看，见下）；Preview 文本与旧版 `body_to_lines` 路径仅显示前 400 行并追加截断提示。
    - 按 Content-Type（`image/*`、`audio/*`、`video/*`、`font/*`、octet-stream、pdf/zip/gzip/protobuf）、常见魔数（PNG/JPEG/GIF/WebP/PDF/ZIP）及前 4 KiB 控制字符检测二进制响应；二进制响应显示「二进制」徽章、底部「二进制响应 · 可切换 Hex」提示，Body 文本视图提示切换到 Hex 查看原始字节。
  - **响应视图设置（RES-17）**：响应工具栏右侧设置按钮（`response-view-settings`）打开浮层（点击空白处关闭），提供：
    - **自动换行**：长行按可用宽度折行（ASCII 占 1 列、中文等宽字符占 2 列，沿用语法配色），续行在行号栏显示 `↪`；
    - **字体大小**：11 / 12 / 13 / 14 px，同时作用于 Pretty / Raw / Hex / Preview 文本并相应调整行高；
    - **Pretty JSON 缩进**：2 空格 / 4 空格两档；
    - **代码行高**：`150% / 170% / 190% / 210% / 230%` 五档（存储 `line_height_percent`，120–260 钳制，非法回退 190；响应代码区行高 = `max(font_size * percent / 100, font_size + 4)`）；
    - **等宽字体**：`默认（全局等宽） / Consolas / Cascadia Code / JetBrains Mono / Courier New` 五档（存储 `font_family`，未知值回退 `default`；`code_scroll` 构建响应代码区前临时切换线程本地 `fonts::MonoFont`，其它界面保持全局等宽字体）；
    - **按内容类型自动切换视图**：开启 `auto_view_mode` 后每次成功响应按 Content-Type 与内容自动选择 Body 视图——`image/*` / `text/html` / `application/xhtml*` → `Preview`，二进制（`is_binary`）→ `Hex`，JSON / XML（Content-Type 含 `json` / `xml` 或正文以 `{` / `[` / `<` 开头）→ `Pretty`，其余文本 → `Raw`；
    - **恢复默认**：关闭换行、12px、2 空格、190% 行高、默认字体、关闭自动切换视图（保留当前代码字号）。
    设置实时生效并保存到 `state.json` 的 `response_view`，重启后保留。测试：app `response_view_settings_normalize_invalid_values`（行高 / 字体族钳制与回退）、`response_auto_view_mode_picks_view_from_content_type_and_body`；storage `response_view_settings_default_and_roundtrip` 覆盖新字段默认值与往返。实机验证（Node mock `127.0.0.1:18880/html` 返回 `text/html`，预置 `auto_view_mode=true`）：发送后 Body 自动选中 `Preview` 并安全渲染 HTML 文本；点击响应视图设置（`response-view-settings`）浮层显示行高与等宽字体选项，选择 `230%` 与 `JetBrains Mono` 后 `state.json.response_view.line_height_percent=230`、`font_family=jetbrains_mono`。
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
- **更新通道与更新源**：稳定版 / 测试版 / 夜间版 chips（`about-channel-{id}`），当前选中为 `accent_soft` + Check；点击调用 `set_update_channel` 持久化到 `state.json` 的 `update_channel`（默认 `stable`，未知值回退稳定版）、重置已检查的更新状态并 Toast「更新通道已切换为…」。卡内提供「检查更新」按钮（`about-check-update`）、自动检查更新开关（`about-update-auto-toggle`，默认开启）、检查间隔（30–10080 分钟，默认 360）、自定义清单 URL、下载镜像源、当前生效清单 URL、状态 / 最近检查时间 / 清单来源标签、跳过版本提示与「清除跳过」按钮（`about-update-clear-skip`）；详细行为见「在线更新（M16）」。
- **崩溃捕获与诊断（DATA-08）**：`main.rs` 启动时安装全局 panic hook，捕获到未处理 panic 时把消息、位置（文件:行:列）、完整 `Backtrace` 与时间戳写入数据目录的 `crash.log`，并写入 `crash.pending` 标记；下次启动读取标记并弹出错误 Toast「检测到上次运行异常退出，已写入崩溃日志（草稿已恢复）」后移除标记（`crash.log` 保留）。关于页右侧「崩溃与诊断」卡显示当前 `crash.log` 状态（存在字节数 / 暂无）与完整路径，并提供「导出诊断报告」（`about-export-diagnostics`）保存 `apilogue-diagnostics.txt`：包含生成时间、版本 / 构建号 / commit / 分支、平台、数据目录、崩溃日志路径与全文，明确不包含令牌 / 密码 / Cookie 值 / 请求体。限制：仅文本日志与 Rust 回溯，不生成 minidump / 不自动上传。
- **开源许可与本地数据**：列出主要第三方组件许可摘要（gpui / gpui-kit、reqwest / hyper / tokio、rquickjs / QuickJS、serde 系列、flate2 / brotli / zstd、ring、time / regex / url / base64、encoding_rs）；本地数据卡以等宽自动换行路径显示当前 `data_dir` 并说明 `state.json`、`draft.json` 与 `layout.json` 的作用；页面同时注明 Apilogue 项目自身 License 尚未在仓库中声明。

### 诊断日志与诊断包（DATA-07）

- **模块 `diag_log.rs`**：`DiagLevel::{Trace,Debug,Info,Warn,Error}`（`as_str` / `parse` 兼容 `warning`、`err` / 中文 `label`）、`DiagEntry { timestamp_ms, level, target, message }`（`DiagEntry::new` 自动当前时间并先脱敏）、JSON lines 写入 `<data_dir>/logs/apilogue.log`；内存环形缓冲保留最近 500 条，启动 `init_diag_log(data_dir, writable)` 回填已有日志（只读实例仅内存不落盘）；`collect_diag_entries` 从文件回读最多 2000 行（缺失时回退内存环），`recent_diag_count` 供关于页显示数量。
- **脱敏 `redact_diag_text`**：逐行遮蔽 `Authorization / Proxy-Authorization / Cookie / Set-Cookie / X-Api-Key / Api-Key / X-Auth-Token` 头值、URL `user:pass@` 密码、`token / access_token / refresh_token / id_token / api_key / apikey / secret / client_secret / password / passwd / pwd / authorization / session / signature / sig` 等号值、`Bearer / Basic / Token` 凭据；`{{变量}}` 模板保持原样，不记录完整请求头 / 请求体。
- **日志事件**：应用启动（版本 / 数据目录 / 可写或只读）、上次崩溃提示（Warn）、发送请求与响应（方法 + `redact_sensitive_url` 脱敏 URL + 状态码 / 耗时 / 失败原因）、取消在途请求、Pre-request 脚本失败（Error）、请求准备失败（Error）、导出诊断包。
- **结构化诊断包 `build_diagnostics_package` / `export_diagnostics_package`**：关于页「崩溃与诊断」卡新增「诊断日志 · N 条（logs/apilogue.log，分级 + 脱敏）」行与「导出诊断包（JSON）」按钮（`about-export-diag-package`）；导出 `apilogue-diagnostics-package.json`，结构为 `format: "apilogue-diagnostics"`、`version: 1`、`generated_at_ms`、`app { version, build_number, commit, branch, platform }`、`data_dir`、`log_file`、`crash_log`（脱敏）、`logs [{ timestamp_ms, level, target, message }]`、`state_summary`（集合 / 请求 / 环境 / 全局变量 / 历史 / 快照 / 回收站 / 标签 / 主题 / 缩放 / 字号 / 字体 / 更新通道 / 脱敏开关 / Cookie 设置 / 脚本开关 / 网络代理模式 / TLS 校验 / 危险协议 / PAC 配置等计数与布尔值，无任何变量值或凭据）与 `notes` 声明；写入后 Toast「已导出诊断包到 …」。
- **数据目录文档**：`docs/DATA_DIRECTORY.md` 与 `data_directory_structure_markdown` 新增 `logs/apilogue.log`（JSON lines / 只追加 / 回读上限 2000 行 / 脱敏说明）。
- **测试**：`diag_log::tests::diagnostic_levels_and_redaction_scrub_secrets`（级别解析 / 中文标签 / 头、userinfo、Query、client_secret、Bearer 脱敏且不泄漏，`{{token}}` 保留，JSON 往返）；app `diagnostic_package_contains_sanitized_logs_and_state_summary`（日志列表 / 级别 / 脱敏消息、崩溃日志脱敏、状态计数与主题 / 缩放 / 通道摘要、无 token 字段与敏感值泄漏、结尾换行）。
- **实机验证**：工作区发送 `GET http://127.0.0.1:18998/api/items?token=supersecret&ok=1`（带 `Authorization: Bearer super-secret-token`）后 `logs/apilogue.log` 记录 3 条 JSON：启动、发送请求、响应 200 OK · 4 ms，URL 中 `token` 已掩码为 `***`；预置含 `token=crash-secret-token` 与 `Authorization: Bearer crash-bearer-token` 的 `crash.log` 后以 `APILOGUE_START=about` 启动，关于页「崩溃与诊断」卡显示「已记录崩溃日志（77 字节）」「诊断日志 · 4 条（logs/apilogue.log，分级 + 脱敏）」与两个导出按钮；点击「导出诊断包（JSON）」保存后 JSON 解析为 `format=apilogue-diagnostics version=1 logs=4 collections=1 requests=1`，`crash_log` 为 `panic: token=*** / Authorization: ***`，全文不包含 `supersecret` / `super-secret-token` / `crash-secret-token` / `crash-bearer-token`；导出后卡片计数更新为 5 条并弹出成功 Toast。
- **限制**：应用级自研日志（非 `tracing` crate 订阅器）；仅记录选定的关键事件（尚未覆盖 WebDAV / 更新 / 导入所有分支）；诊断包为单个 JSON 文件（非 ZIP 归档），不包含系统事件日志或 state 快照；日志文件不自动轮转，当前仅通过回读上限控制导出大小。

### 在线更新（M16）

- **核心模块 `apilogue-update`**：`ReleaseManifest { schema, channel, version, release_date, security, notes, url, size, sha256, signature }`；`parse_manifest` 校验 schema = 1、SemVer（容忍 `v` 前缀）、下载地址与 64 位 hex SHA-256 并统一小写；`compare_versions` / `VersionRelation::{Newer,Same,Older}`；`evaluate_manifest(manifest, current, channel, skipped)` 检查清单通道与当前通道一致、高于当前版本 → `Available`、等于已跳过版本 → `Skipped`、与当前相同 → `UpToDate`、低于当前版本 → `UpdateError::Downgrade`（拒绝降级）。
- **网络安全配置**：`UpdateNetConfig { proxy, direct, verify_tls, ca_cert_path }`；`validate_update_url` 仅允许 HTTPS，本机回环（`127.0.0.1` / `localhost` / `::1`）允许 HTTP 仅用于本地 Mock 验证；`build_client` 支持禁用证书校验、自定义 PEM CA 根证书（`load_ca_certificates`）、`direct → no_proxy()` 与自定义代理（复用 `apilogue_http::reqwest_proxy_from_url`，含 Basic 认证）；`fetch_manifest` 15 秒超时，HTTP 非 2xx 带状态码与响应摘要。
- **下载与校验**：`download_and_verify` 流式下载到 `.part` 临时文件（64 KiB 块，实时报告 `(downloaded, total)` 进度），支持 `AtomicBool` 取消；完成后先校验 SHA-256（失败或签名失败 / 取消均删除临时文件并返回明确中文错误），再读取文件以 `verify_ed25519`（`ring` Ed25519，内置 32 字节公钥 `EMBEDDED_PUBLIC_KEY_B64`，开发 / 本地验证可用 `APILOGUE_UPDATE_PUBLIC_KEY` 覆盖）验签，最后原子重命名到 `data/updates/<安全文件名>`；`installer_file_name` 清洗文件名，`resolve_download_url` 支持相对地址与镜像源（用镜像前缀 + 安装包文件名替换下载来源）。
- **持久化（`apilogue-storage`）**：`UpdateSettingsData { auto_check(默认 true), interval_minutes(360，归一化 30–10080), manifest_url, mirror_url, skipped_version(去除 v 前缀), last_check_ms, log }`；`UpdateLogEntry { timestamp_ms, kind, level, version, message }` 与 `UPDATE_LOG_MAX = 50`（`normalized` 截断保留最新在前，旧状态缺 `log` 字段兼容）；`AppStateData.update` serde default 兼容旧状态，仅本机持久化（不进入数据包 / WebDAV）。
- **App 集成（`app.rs`）**：状态 `update_auto_check / update_interval_input / update_manifest_input / update_mirror_input / update_last_check_ms / update_skipped_version / update_phase / update_feedback / update_check_generation / update_download_generation / update_download_control`；`UpdatePhase::{Idle,Checking,Available{manifest,skipped},Skipped,UpToDate,Downloading{manifest,downloaded,total,speed_bps,started,dest},Downloaded{manifest,path,bytes,sha256},Error{message,manifest}}` 带 `is_busy / manifest / status_label / has_pending_update`；`update_settings_snapshot` 钳制间隔并合成设置；`persist_update_fields` 只更新 `state.json` 的 `update` 与 `update_channel`，不触碰编辑器 / 草稿 / 历史；`toggle_update_auto_check`、`clear_skipped_update_version`、`update_manifest_url`（默认按通道 `default_manifest_url`：stable 指向 releases/latest/download/latest.json，beta / nightly 指向对应标签）与 `update_net_config`（绕过 → 直连；自定义代理 → 代理；PAC 求值 → 直连 / 代理；TLS 校验取 `request && global`；自定义 CA 传递）。
- **检查流程**：`maybe_auto_check_update` 由 250ms 收尾循环调用，开启自动检查且不在引导/忙碌/Available/Downloaded 状态、距上次检查超过间隔（或从未检查 `last_check_ms == 0`）时触发静默检查；`check_for_update(manual)` 后台拉取清单并评估，失败只写反馈不打扰；发现新版本时设置 `Available`、打开弹窗并弹 Toast「发现新版本 vX」；手动检查在已最新 / 已跳过 / 失败时也打开弹窗并反馈；`open_update_modal` 供状态栏版本号点击（Idle/UpToDate/Skipped/无清单 Error 会自动重新检查）；手动入口包括关于页「检查更新」、状态栏版本号、原生菜单「检查更新…」（`MenuCheckUpdate` / `MenuCommand::CheckUpdate`）与命令面板「检查更新」（`SearchAction::CheckUpdate`）。
- **下载流程与 UI**：`start_update_download` 解析下载地址 → 校验 URL → `data/updates/<file>` → `Downloading` 阶段后台 `download_and_verify` + 80ms 轮询更新进度 / 平均速度，完成后 `Downloaded` 并 Toast「更新包已下载并通过 SHA-256 与 Ed25519 校验」，取消回到 `Available`，失败进入 `Error{manifest: Some(..)}` 可「重试下载」；`cancel_update_download` 置取消标记；`skip_update_version` 持久化跳过版本并关闭弹窗；`reveal_downloaded_update` 在资源管理器定位安装包；`run_downloaded_update` 按平台启动安装包（Windows `.exe` 直接启动 / `.msi` 走 `msiexec /i` / 其他交给 shell，macOS `open`，Linux 赋可执行权限后启动）。`screens/update.rs::render(app, t, cx)` 动态渲染各阶段：检查中、发现新版本（安全更新红色提示条、版本 / 日期 / 大小 / SHA-256 摘要胶囊、Markdown 发布说明滚动区、强制校验说明）、已跳过提示、已最新（含最近检查时间）、下载进度（百分比 / 已下载 / 总大小 / 速度 / 进度条 / 预计剩余时间 / 目标目录）、下载完成（成功卡 + 安装包路径 / 大小 / SHA-256 / 签名标签 + 平台安装与重启恢复提示 + 打开文件夹 / 运行安装包 / 稍后）、失败（错误信息 + 重新检查 / 重试下载）；状态栏版本号前显示待更新徽章（`status-update-badge`：发现 vX / 下载更新 N% / 更新 vX 已就绪，点击打开弹窗）。
- **离线更新包导入（UPD-14）**：`apilogue-update::verify_offline_update_package(manifest_text, package_bytes, current_version, channel, public_key_b64) -> Result<OfflinePackageCheck { manifest, sha256 }, UpdateError>` 复用在线更新规则：`parse_manifest` → `evaluate_manifest(..., skipped = "")`（通道不匹配 / 降级拒绝；同版本重装与显式导入跳过列表版本允许）→ `manifest.size > 0` 时校验包长度 → `verify_sha256_hex` → `verify_ed25519`。App 方法 `import_offline_update_package(window, cx)`：点击关于页「导入离线更新包」（`about-import-offline-update`）或更新弹窗头部 `update-import-offline` → 文件选择框选择 `latest.json`；后台任务读取清单并在同目录按 `installer_file_name(manifest, manifest.url)` 查找安装包（缺失给中文提示，要求清单与安装包同目录且文件名与 `url` 一致）、读取字节并校验；成功后把安装包经 `updates/<name>` + `.part` 临时文件复制 / 重命名到 `data/updates/`，进入 `UpdatePhase::Downloaded`（显示原有路径 / 大小 / SHA-256 / 签名标签与「运行安装包」）、写入更新日志「已导入离线更新包 vX（SHA-256 与 Ed25519 校验通过）→ 路径」并 Toast「离线更新包已导入并通过校验」；任何解析 / 校验 / 读取 / 复制失败进入 `UpdatePhase::Error{manifest: None|Some}`、写 `rollback` error 更新日志并 Toast「导入离线更新包失败：…」；校验阶段完全不发起网络请求。
- **更新日志与诊断（UPD-15）**：App 状态 `update_log: Vec<UpdateLogEntry>`（`new()` 从 `saved.update.log` 恢复，`update_settings_snapshot` 写回 `log`，`persist_update_fields` 仅保存 `update` / `update_channel` 不触碰编辑器 / 草稿 / 历史）；`record_update_log(kind, level, version, message)` 生成脱敏消息、最新在前插入并截断 50 条，同时写入 DATA-07 诊断日志（target `update`）并持久化。事件覆盖：检查开始 / 发现新版本 / 跳过列表 / 已是最新 / 检查失败（`check`，error 级别为红）、下载开始 / 下载完成 / 下载失败 / 请求取消（`download`）、取消后回滚清理与 SHA-256·Ed25519 校验失败清理（`rollback`，warn / error）、跳过版本 / 清除跳过（`skip`）、启动安装包成功 / 失败（`install`）。关于页新增「更新日志」卡片：标题右侧「最近 N / 50 条 · 本机保存 · 随诊断包导出」，逐条显示 UTC 时间、类型标签（检查 / 下载 / 安装 / 跳过 / 回滚，按类型与级别着色）、版本号与脱敏消息（最多展示 12 条），空态与说明明确回滚仅清理未完成的临时下载、不自动回退已安装版本；「导出诊断包（JSON）」新增 `update_log` 数组（含全部更新事件）。说明：版本号 / 构建号 / commit / 分支 / 通道继续在关于页 hero、构建信息卡与更新通道卡展示；诊断信息通过「导出诊断报告」「导出诊断包（JSON）」导出。
- **测试**：`apilogue-update` 4 个单测 / 集成测试（清单解析 / SemVer / 跳过 / 防降级 / 通道不一致 / 非法清单；本地 TCP 服务下载 SHA-256 与 Ed25519 校验成功、哈希不匹配删除文件、签名错误删除文件、取消清理、HTTPS 强制与本机回环例外；清单拉取、镜像与相对 URL 解析、安装包文件名、无效 CA / 非法代理 / direct 客户端构建；`offline_update_package_enforces_checksum_signature_and_version` 离线包验签通过 / 同版本重装 / 篡改字节 ChecksumMismatch / 大小不匹配 InvalidManifest / 错误公钥 SignatureInvalid / 降级 Downgrade / 通道不匹配）；app `update_phase_labels_pending_flags_and_default_channels` 与诊断包测试断言 `update_log` 内容；storage `save_load_roundtrip` 断言默认值、更新日志往返、`log` 截断到 50 条与旧状态缺字段兼容。
- **实机验证**：本地 Node Mock（`127.0.0.1:18600`）提供 `latest.json`（v0.7.0 安全更新、中文 Markdown 说明、3 MB 包）与限速 45ms / 64 KiB 分块下载；预置 `state.json.update.manifest_url` 与 `auto_check=true` 并设置 `APILOGUE_UPDATE_PUBLIC_KEY=<测试公钥>` 启动：约 250ms 后自动检查打开弹窗「发现新版本 v0.7.0」（含安全更新提示、Markdown 说明、SHA-256 摘要与下载并校验按钮）；点击「下载并校验」后抓取 35% 进度状态（`1.1 / 3.0 MB · 1.3 MB/s`、`预计剩余约 1 秒`、状态栏 `下载更新 35%`），完成后弹出「v0.7.0 已下载并通过校验」并生成 `data/updates/Apilogue-0.7.0.zip`（SHA-256 与清单一致）；将清单改为 v0.7.1 后点击「跳过此版本」，`state.json.update.skipped_version = "0.7.1"` 且关于页卡片显示黄色「已跳过版本 v0.7.1」提示与「清除跳过」按钮；改用签名不匹配的清单 v0.7.2 下载，弹窗显示错误「更新包 Ed25519 签名校验失败…已删除下载文件」，`data/updates` 下无残留文件。**UPD-15 实机验证**（Node Mock `127.0.0.1:18999`，`latest.json` v0.9.0 + 22 字节 `pkg.bin`，SHA-256 故意不匹配）：`APILOGUE_START=about` 页面「更新日志」初始显示「最近 0 / 50 条 · 本机保存 · 随诊断包导出」与空态；点击「检查更新」后卡片显示 2 条（`检查 v0.9.0 发现新版本 v0.9.0` / `检查 开始检查更新（手动 · 通道 stable）`）；点击「下载并校验」后下载完成 SHA-256 失败被清理，卡片变为 4 条并出现红色 `回滚 v0.9.0 校验失败并回滚清理临时文件：更新包 SHA-256 校验失败（期望 00000000…，实际 7f7ee317…），已删除下载文件`、蓝色 `下载 v0.9.0 开始下载更新包 v0.9.0（22 字节）→ pkg.bin` 等；`logs/apilogue.log` 同步记录 4 条 target `update` 日志（rollback 为 error 级别）。**UPD-14 实机验证**（Node `crypto.generateKeyPairSync('ed25519')` 生成密钥对，`APILOGUE_UPDATE_PUBLIC_KEY` 指向测试公钥；目录内 `latest.json` v0.9.1 + 1053 字节 `Apilogue-0.9.1.zip`，清单含 SHA-256 与 Ed25519 签名）：关于页点击「导入离线更新包」选择 `latest.json` 后不发起网络请求即完成校验，弹窗显示「v0.9.1 已下载并通过校验」与路径 `data/updates/Apilogue-0.9.1.zip`、大小 1.0 KB、SHA-256 `b9ecfa83…b2dc`、签名「已通过」及「运行安装包」按钮；`state.json.update.log` 新增 `download [info] v0.9.1: 已导入离线更新包 v0.9.1（SHA-256 与 Ed25519 校验通过）→ …`，`logs/apilogue.log` 同步记录；状态栏显示待更新徽章。
- **限制**：不执行静默自替换 / 静默安装与自动重启（仅校验后启动或定位安装包，重启后会话与草稿由现有草稿 / 标签机制恢复）；无回滚已安装版本、差分更新与灰度发布（UPD-13/16/17；UPD-15 的 `rollback` 日志仅记录取消 / 校验失败后的临时下载文件清理）；开发环境通过环境变量替换公钥仅用于本地验证，正式发布须替换内置公钥并参考 `docs/ci-examples/update-release.md` 完成清单生成、离线签名与发布检查（UPD-18）；自定义清单、更新设置与更新日志仅本机保存，不随数据包 / WebDAV 同步。

### WebSocket 调试（PRO-04 / PRO-09）

- **核心客户端 `apilogue-websocket`**：阻塞式 RFC 6455 客户端，不依赖异步运行时（由 UI 后台线程驱动）。`connect(&WsConnectOptions)` 支持 `ws://` / `wss://`、自定义 Headers、子协议（`Sec-WebSocket-Protocol` 协商并校验服务器返回值）、`permessage-deflate` 压缩扩展（RFC 7692：`WsConnectOptions.permessage_deflate` 默认 true，握手发送 `Sec-WebSocket-Extensions: permessage-deflate; client_max_window_bits`，解析服务器返回的 `server_no_context_takeover` / `client_no_context_takeover` / `server_max_window_bits` / `client_max_window_bits`（8–15），未知扩展、重复参数或非法参数直接握手失败；数据帧首帧置 RSV1，出站经 `FlateCompress(Z_SYNC_FLUSH)` 压缩并去除尾部 `00 00 ff ff`，入站补回尾部后解压，支持上下文接管与分片压缩消息重组；`client_max_window_bits < 15` 时客户端改用 stored blocks 避免超出窗口的回引用；`ConnectedWs::permessage_deflate_enabled()` 报告协商结果）、连接超时、`verify_tls`、PEM 自定义 CA（`certificate` 块逐个加载）、客户端证书 mTLS（`WsConnectOptions.client_cert_path` / `client_cert_password`：`.p12`/`.pfx` 走 `Identity::from_pkcs12`，PEM 需合并 CERTIFICATE 块 + PKCS#8 PRIVATE KEY 走 `Identity::from_pkcs8`，传统 RSA/EC 私钥与缺块给出中文错误）、HTTP `CONNECT` 代理（`http://user:pass@host:port`，自动生成 `Proxy-Authorization: Basic`）、SOCKS5 代理（`socks5://` / `socks5h://`，RFC 1928 无认证与用户名密码认证、目标支持 IPv4 / IPv6 / 域名、回复地址按 ATYP 丢弃）与直连；严格校验 `Sec-WebSocket-Accept = base64(SHA1(key + GUID))`；非 `101` 返回带状态码的错误、拒绝 `http://` 等非法协议与含换行的 Header。
- **帧处理**：客户端帧使用随机掩码；读取端支持任意大小负载（7 位 / 16 位 / 64 位长度）、服务端未掩码帧、分片数据帧（Continuation 重组）、文本 UTF-8 校验、`Ping` / `Pong` / `Close` 控制帧（含状态码与原因解析）；permessage-deflate 下 RSV1 仅允许数据首帧、控制帧 / Continuation / 未协商时置 RSV1 均报协议错误，解压后按 `max_message_bytes` 限制（压缩输出超限立即中止，防解压炸弹）；`set_read_timeout` 供工作线程轮询控制命令；`max_message_bytes` 超限返回 `MessageTooLarge`；`WsMessage::{Text,Binary,Ping,Pong,Close}` 与中文 `WsError`。
- **工作线程与自动重连（`src/ws.rs`）**：`ws_worker_main(options, cmd_rx, evt_tx)` 在后台线程维护连接；接收 `WsCommand::{SendText,SendBinary,SendPing,Shutdown}`，发送 `WsEvent::{Connected{protocol,compression},Reconnecting,Message,Sent,Error,Closed}`（`compression` 来自 `permessage_deflate_enabled()`）；自动回复服务器 Ping 为 Pong；按 `ping_interval_ms` 周期发送 `apilogue-ping`（0 关闭）；遇到断线 / 服务器 Close 且 `auto_reconnect=true` 时按 1s → 2s → 4s → 8s 退避重连，连接成功重置次数，等待期间可响应 Shutdown；纯函数 `decode_hex_input`（连续或分隔十六进制、`0x` 前缀）、`parse_ws_ping_interval`（0–600000 ms、非法回退 30000）、`parse_ws_max_message`（1024–16777216 字节、非法回退 1 MiB）、`ws_request_name`、`filter_ws_logs`、`truncate_chars`、`hex_preview`。
- **持久化（`apilogue-storage`）**：新增 `WebSocketSavedRequestData { id, name, url, headers_text, subprotocol }` 与 `WebSocketSettingsData { url, headers_text, subprotocol, ping_interval_ms(默认 30000), max_message_bytes(默认 1 MiB), auto_reconnect(默认 false), permessage_deflate(默认 true), saved(最多 50) }`；`AppStateData.websocket` serde default，仅本机 `state.json`。
- **App 集成（`app.rs`）**：`MainScreen::WebSocket`（`APILOGUE_START=websocket|ws` 直达；标题栏插头图标 `tb-websocket`、命令面板「打开 WebSocket 调试」`SearchAction::OpenWebSocket`、原生菜单 `MenuOpenWebSocket`、状态栏显示 `WebSocket · 状态`）。状态字段 `ws_url_input / ws_headers_input / ws_subprotocol_input / ws_ping_input / ws_max_message_input / ws_auto_reconnect / ws_permessage_deflate / ws_message_input / ws_filter_input / ws_send_format / ws_status / ws_logs(最多 500 条) / ws_feedback / ws_saved`；会话内 `ws_control_tx / ws_event_rx / ws_generation`。`ws_connect` 用当前集合作用域变量解析 URL 与 Headers（未定义 / 循环引用写入 WARN 日志），校验 Ping 与最大消息配置，复用全局代理 / PAC / TLS / 自定义 CA（`update_net_config`）生成 `WsConnectOptions`；`ws_disconnect` 发送 Shutdown 并清理通道；80ms 轮询事件（仅有事件时重绘，空闲不触发全窗刷新）；`ws_handle_event` 写入消息记录（方向 / 类型 / 大小 / 文本或 Hex）、更新状态与反馈；`ws_toggle_connection / ws_toggle_auto_reconnect / ws_toggle_permessage_deflate / ws_set_send_format`；`WsEvent::Connected` 的压缩标记用于反馈「已连接 WebSocket（permessage-deflate 压缩）」。`消息发送 `ws_send_message(window, cx)`：文本帧支持 `{{变量}}`；JSON 模式先用 `serde_json` 校验再发送；二进制 Hex 模式解码后发送二进制帧；成功后清空输入框并反馈；未连接 / 空内容 / 非法 JSON / 非法 Hex 均给出中文提示。`ws_send_ping`、`ws_clear_logs`、`ws_save_request`（按当前 URL / Headers / 子协议保存，重名追加 `(2)`，完全相同提示已保存）、`ws_load_saved(id, window, cx)`、`ws_delete_saved`；输入 Blur 时 `persist_websocket_fields` 只写 `state.json.websocket`，不触碰草稿与编辑器。
- **界面（`screens/websocket.rs`）**：页头显示标题 / 说明 / 连接状态胶囊 / 清空记录；左列「连接」卡（URL 输入 + 连接 / 断开按钮 + 反馈条）、「消息记录」卡（计数、方向与类型彩色标签、时间、字节数、等宽消息文本、过滤输入、清空按钮、空状态）、「发送消息」卡（文本 / JSON / 二进制（Hex）格式 chips、Ping 与发送按钮、多行输入、格式提示、未连接提示）；右列「连接设置」卡（Headers 多行输入、子协议、Ping 间隔、单条消息上限、自动重连开关、permessage-deflate 压缩开关 `ws-permessage-deflate-toggle` 与代理 / TLS 说明）与「已保存的请求」卡（保存当前、载入 / 删除已保存连接）。
- **测试**：`apilogue-websocket` 9 个集成测试（RFC 6455 Accept 向量；本地 TCP 服务握手 / 自定义 Header / 子协议 / 文本与分片消息 / 二进制回显 / Ping-Pong / Close / 超限；非法 URL、Header 注入拒绝、403 握手错误与消息大小上限；HTTP CONNECT 代理 + Basic 认证隧道握手与回显；`client_certificate_loader_validates_pkcs12_and_pem_inputs` 缺失文件 / 无效 PKCS#12 / 传统 RSA 私钥 / 缺少 CERTIFICATE 块错误；`socks5_proxy_with_auth_tunnels_websocket_connection` 本地 SOCKS5 代理校验用户名密码 `alice` / `p%40ss` 解码为 `p@ss`、CONNECT 目标端口与隧道 WebSocket 消息 `socks-ws`；`permessage_deflate_roundtrips_and_reassembles_fragments` 协商 `client_no_context_takeover` / `server_no_context_takeover` 后校验出站 RSV1 + 独立 inflate、服务器压缩回复、压缩分片重组与控制帧不压缩；`permessage_deflate_preserves_context_takeover_across_messages` 双向持久 compressor / decompressor 连续 600 字节消息；`permessage_deflate_rejects_unoffered_or_malformed_extensions` 非法窗口位 / 未知扩展 / 未开启选项收到扩展 / 参数带值均握手失败）；`apilogue-app` 单元测试 `websocket_helpers_decode_hex_parse_limits_names_and_filter_logs`。
- **实机验证**：本地 Node WebSocket 服务（`127.0.0.1:18700`）实现握手 / 回声 / 服务器 Ping / 主动关闭；预置 `state.json.websocket`（URL `/echo`、Header `X-Test: ws-token`、子协议 `chat, json`、Ping 间隔 3000）启动进入 WebSocket 页：点击连接后服务器记录 `upgrade path=/echo proto=chat x-test=ws-token`，客户端自动回复服务器 Ping（服务器日志 `recv pong srv-ping`），点击发送文本 `hello-ws` 收到 `echo:hello-ws`，JSON `{"ping":1,"name":"apilogue"}` 与二进制 `48 65 6c 6c 6f` 均正确回显（服务器记录 opcode=1 / opcode=2 `48656c6c6f`）；每 3 秒周期 Ping 在服务器日志出现 `recv ping apilogue-ping`；手动点击 Ping 收到 `PONG apilogue-ping`；点击「保存当前」写入 `websocket.saved`（`name=127.0.0.1:18700/echo`）；预置 `auto_reconnect=true` 与 `/reconnect`（服务器第一次连接返回 Close `1011 server restart`）后界面显示「重连中（第 1 次，1000 ms）」与状态栏提示，约 1 秒后自动重连成功并记录第二条 `CONNECTED`，服务器日志出现 `reconnect connection #2`。模拟输入 JSON 非法时反馈「JSON 格式无效」。截图确认深色布局、状态胶囊、日志颜色与保存列表正常。
- **客户端证书（mTLS）**：`ws_connect` 读取全局 `network_config(cx)` 的 `client_cert_path` / `client_cert_password` 写入 `WsConnectOptions`，wss TLS 构造时加载身份；实机验证（Node HTTPS `127.0.0.1:18910` `requestCert: true, rejectUnauthorized: true` 并处理 `/ws` upgrade；全局配置 CA `ca.pem` + `client.p12` / 密码 `clientpass`）：点击连接后服务端日志 `ws upgrade /ws client=apilogue-client authorized=true`，界面「已连接 WebSocket」并收到 `mtls-ws`。
- **SOCKS5 代理与环境变量回退**：`open_proxy_tunnel` 支持 `http://` / `https://` `CONNECT` 与 `socks5://` / `socks5h://`；App `ws_connect` 在无显式自定义代理 / PAC 代理且 `net.direct == false` 时调用 `environment_socks_proxy(url)` 从 `HTTPS_PROXY`（wss）/ `HTTP_PROXY` / `ALL_PROXY` 中选取 `socks5://` / `socks5h://` 值（`NO_PROXY` 经 `url_bypasses_proxy` 绕过），HTTP 代理仍由全局设置 / PAC 提供；实机验证（Node 目标 `127.0.0.1:18921/ws` + 自写最小 SOCKS5 代理 `127.0.0.1:18920`，启动应用前设置 `ALL_PROXY=socks5://127.0.0.1:18920` 且清空 `NO_PROXY`）：服务端日志 `socks greeting methods=0` → `socks connect 127.0.0.1:18921` → `target ws upgrade /ws`，界面连接成功并收到 `socks-ws`。
- **permessage-deflate 压缩（RFC 7692）**：`WebSocketSettingsData.permessage_deflate` 默认开启，连接设置卡新增开关 `ws-permessage-deflate-toggle`（持久化到 `state.json.websocket.permessage_deflate`）；握手响应协商成功后 `WsEvent::Connected.compression = true`，界面反馈与日志显示「已连接 WebSocket（permessage-deflate 压缩）」，服务器未返回扩展时自动保持未压缩；实机验证（本地 Node 服务 `ws://127.0.0.1:18931/ws` 响应 `permessage-deflate; client_no_context_takeover; server_no_context_takeover`）：服务端日志 `upgrade ... extensions=permessage-deflate; client_max_window_bits`，发送 `hello-deflate` 后服务端记录 `frame rsv1=true op=1 fin=true payloadBytes=15 decoded="hello-deflate"` 并压缩回显 `echo:hello-deflate` / `deflate-ws`，界面收到两条压缩回复且状态条显示压缩已启用。
- **限制**：WebSocket 扩展仅支持 `permessage-deflate`（不支持其他扩展；握手响应含未知扩展或非法参数会失败）；SOCKS5 代理仅通过环境变量（`ALL_PROXY` / `HTTPS_PROXY` / `HTTP_PROXY`）或未来显式选项启用，全局自定义代理 UI 仍只生成 `http://`；保存的 WebSocket 请求保存在 `state.json.websocket.saved`，不写入集合树与 `.apilogue` / WebDAV 同步；同一时间仅维护一个连接；客户端证书仅读取全局「代理与网络」配置，WebSocket 页不单独保存证书路径。

### Postman 备份 / 数据目录导入（IO-05）

- **核心解析（`apilogue-core/src/postman_dump.rs`）**：
  - `looks_like_postman_dump(text)`：合法 JSON 对象、顶层含 `collections` / `environments` 数组或带 `info` 的 `globals`，且不是单个 Collection（同时含 `info` 与 `item` 数组）；`parse_postman_dump(text) -> Result<PostmanDump, String>` 解析 Postman「Export Data」备份：逐个 `collections[]` 交给 `parse_postman_collection`（坏集合计入 `skipped_collections` 并写中文警告），`environments[]` / 旧版 `environment[]` 交给 `parse_postman_environment`，`globals` 支持单个 `{values:[...]}` 对象或数组（缺省名「全局变量」）；无任何可导入内容时返回中文错误。
  - `PostmanDump { collections, environments, globals, skipped_collections, skipped_environments, warnings }` 与统计方法（`total_requests` / `total_collection_variables` / `total_environment_variables` / `total_global_variables` / `merge`）。
- **数据目录与单文件加载（`crates/apilogue-app/src/import_backup.rs`）**：`load_postman_backup(path)`：文件路径直接按备份解析（单个 Collection / 环境 / cURL 文件给出切换到对应功能的提示；非法 / 过大 50 MB 上限给出中文错误）；目录路径扫描根目录 `*.json` 及 `backup/`、`storage/`（含其下一层子目录）、`collections/`、`environments/`，最多 200 个文件，合并所有合法备份（按修改时间倒序，警告带文件名）；目录内没有备份 dump 时回退把单个 Collection JSON（含 `item`）与 `{values:[...]}` 环境文件分别加入集合 / 环境（`scope=globals` 进全局变量）；无有效内容时列出扫描文件数并提示未找到。`synthetic_preview_collection(dump, source_name)` 把所有集合的请求与变量合并成预览用 `PostmanCollection`（名称 = 文件/目录名，schema `Postman Data Dump`，描述含备份统计）。
- **导入页集成**：`ImportSource::PostmanBackup`（来源标签 `import-src-postman-backup`「Postman 备份」，`Ic::Package`，位于 HAR 抓包之后；页面副标题增加「Postman 备份 / 数据目录（Export Data）」并换行显示）；来源卡标题「Postman 备份 / 数据目录（Export Data 全量备份）」与说明，新增「选择目录…」按钮（`import-pick-dir` → `pick_import_directory`，目录选择框 → 写入路径并走同一后台解析任务）；路径为空提示、`pick_import_file` 标题、解析中来源标签均支持。误选标签时按内容提示切换（Postman / OpenAPI / HAR 标签读到备份文件 → 提示切到「Postman 备份」；备份标签读到单个 Collection / OpenAPI / HAR → 对应提示）；`apply_launch_request` 打开文件时自动识别备份 JSON 进入该来源。预览复用统计 / 兼容性 / 请求列表，并在摘要下方新增绿色备份摘要卡（`backup_summary`：`Postman 备份：N 个集合 · M 个环境 · K 个全局变量块（共 R 个请求）`），右侧「将导入的内容」显示新集合数、请求数、脚本、集合变量及「环境」「全局变量块」计数；footer 按钮变为「导入备份（R 个请求）」。`ImportDone` 新增 `backup: bool`，完成页对备份显示专用说明「备份中的环境（首个「X」）已追加到环境列表，全局变量已按 key 合并到全局作用域；当前激活环境保持不变…」。
- **批量导入（`submit_postman_backup_import`）**：对每个备份集合临时构造单集合 `ImportPreview` 并复用 `submit_import` 完整管线（固定文件夹树、请求体/GraphQL/Auth/脚本映射、同名集合追加 `(n)`、兼容性扫描与警告），汇总请求 / 变量 / 脚本 / 警告与首个请求 id；备份环境逐个转换为 `EnvironmentData`（Secret 标记保留、禁用保留、同名追加 `(2)`、说明「从 Postman 备份导入」；原本没有环境时激活首个导入环境）；全局变量块按 key 合并到 `globals`（存在则更新值/Secret/启用/说明，不存在则追加）；`sync_viewed_scope` 先保存当前环境编辑，全部完成后 `rebuild_env_rows`、写盘并展示完成页（`collection_name` 如 `backup.json（2 个集合）` 或 `postman-data：Support API`）。
- **测试**：core `postman_dump::tests::postman_dump_detection_and_parsing`（备份检测与单集合排除、坏集合跳过、环境 Secret、globals 对象与数组、错误输入）；app `import_backup::tests::postman_backup_file_and_directory_are_loaded`（单文件解析、目录扫描合并备份并忽略无关 JSON、无备份时回退单集合、缺失路径 / 空目录 / 单集合误选提示、合成预览统计）。
- **实机验证**（`APILOGUE_START=import`，临时数据目录预置 `onboarding_completed=true`）：
  - 备份文件：`backup.json` 含 2 个集合（Users API 2 请求 + 1 变量、Orders API 1 请求）、2 个环境（Staging 2 变量含 1 Secret、Prod 1 变量）与 globals（tenant、api_secret Secret）；切到「Postman 备份」标签并粘贴文件路径 → 「读取并预览」显示解析成功、3 请求 / 1 变量，绿色摘要「Postman 备份：2 个集合 · 2 个环境 · 1 个全局变量块（共 3 个请求）」，右侧新集合 2 / 环境 2 / 全局变量块 1，按钮「导入备份（3 个请求）」；点击后 `state.json` 新增集合 `Users API`（2 请求、1 变量）与 `Orders API`（1 请求），环境 `Staging`（`token` 加密为 `enc:v1:` 且 `secret=true`）与 `Prod`，全局变量新增 `tenant` 与加密的 `api_secret`，原激活环境仍为 `dev`，完成页显示备份说明。
  - 数据目录：`postman-data/backup/backup-2026.json` 含 `Support API` 1 请求与 `BackupEnv` 1 环境 → 输入目录路径读取并预览后导入成功，集合新增 `Support API`、环境新增 `BackupEnv`，全局变量保持 5 个（备份无 globals 不改变）。
  - 同名去重：再次导入 `backup.json` → 新集合 `Users API (2)` / `Orders API (2)`、环境 `Staging (2)` / `Prod (2)`，全局变量仍为 5 个（同名 key 更新而非追加）。
  - 误选提示：在「Postman Collection」标签读取 `backup.json` → 红条「不是有效的 Postman Collection 文件：缺少 item 数组（检测到 Postman 数据备份文件，请切换到「Postman 备份」标签后再读取）」。
- **限制**：备份中不含请求的集合被跳过并警告；仅导入集合 / 环境 / 全局变量，不导入 Postman 的 headerPresets、proxy 设置、证书或历史；数据目录扫描最多 200 个文件、单文件上限 50 MB，不解析 Postman 的二进制 / 加密存储文件；未启用变量按原 enabled 标记保留；全局变量同名以 key 合并（后导入的覆盖值 / Secret / 启用状态）。

### HAR 1.2 抓包导入（IO-08）

- **核心解析（`apilogue-core/src/har.rs`）**：`looks_like_har(text) -> bool` 检测 JSON 是否包含 `log.entries[]`；`parse_har_document(text) -> Result<PostmanCollection, String>` 把浏览器 HAR 1.2 归档转换为与 Postman / OpenAPI 共用的导入模型（`schema = "HAR 1.2"`）。校验顶层 JSON 对象、`log` 对象与 `log.entries` 数组，`log.entries` 为空返回「没有可导入的请求」，全部条目无效返回「没有可导入的有效请求」，JSON 语法错误带行列号。
- **映射规则**：
  - 集合名优先取 `log.pages[0].title`，否则 `creator.name + " HAR"`，再回退「HAR 导入」；集合描述记录 `HAR 版本 · 导出工具名/版本 · 请求数`。
  - 按 `entry.pageref` 关联 `log.pages[].id → title` 生成文件夹路径（预览中重建为嵌套文件夹），`folders` 统计去重后的页面数。
  - 请求方法转为大写（缺省 `GET`）；URL 保留原始查询串，若 URL 不含 `?` 且存在 `queryString[]`（跳过 `disabled: true`）则按 `application/x-www-form-urlencoded` 规则补全；请求名取 URL 路径末段（根路径回退主机名，最多 60 字符，无效 URL 截断原文）。
  - Headers 跳过空名、HTTP/2 伪首部（`:` 开头）与 `host` / `content-length` / `connection` / `accept-encoding` / `transfer-encoding` / `keep-alive` / `proxy-connection` / `upgrade` 等传输头，保留 `Accept` / `Content-Type` / `Authorization` / `Cookie` / 自定义头。
  - 请求体：`postData.mimeType` 含 `application/json` 或文本以 `{` / `[` 开头 → Raw JSON；`application/x-www-form-urlencoded` 优先用 `params[]`，否则解码 `text` 的 `a=1&b=...`；`multipart/form-data` 用 `params[]`（含 `fileName` 的字段标记为文件字段，并给出「HAR 仅保存文件名，需重新选择本地文件」警告）；其他文本按 `mimeType`（缺省 `text/plain`）作为 Raw 并给出提示。
  - 缺少 `request` 或请求 URL 的条目跳过并写入中文警告，末尾汇总跳过数量。
- **导入页集成**：`ImportSource::Har`（来源标签 `import-src-har`「HAR 抓包」，`Ic::Wifi`）；来源卡标题「HAR 抓包文件（浏览器 Network → Export HAR，HAR 1.2）」与说明；空路径提示、系统文件选择框标题、后台解析任务的来源标签均支持 HAR。`parse_import_document_text(ImportSource::Har, text)` 调用 `parse_har_document`，若误选标签会根据内容提示切换到「Postman Collection」或「OpenAPI / Swagger」；Postman / OpenAPI 标签读到 HAR 时也会提示切换到「HAR 抓包」。预览、兼容性报告、右侧汇总、文件夹重建、`submit_import` 与导入完成页复用现有流程。启动参数打开 `.har/.json` 文件时自动识别为 `ImportSource::Har` 并读取预览。
- **测试**：core `har_import_maps_pages_methods_headers_and_bodies`（多页面文件夹、GET query、JSON POST、params 与 text 两种 urlencoded、multipart 文本 + 文件字段警告、跳过无 URL 条目）、`har_import_appends_query_string_and_handles_minimal_documents`、`har_import_rejects_invalid_or_empty_documents`（6 类错误输入）；app `har_import_source_parses_and_suggests_correct_tab`（HAR 标签解析成功、Postman/OpenAPI 误选提示、HAR 标签读取 Postman JSON 提示切换）。
- **实机验证**：生成 `sample.har`（2 个页面、GET 用户列表、带 Bearer 的 JSON POST 创建用户、urlencoded 订单、multipart 上传含 `contract.pdf` 文件字段），以 `apilogue-app.exe sample.har` 启动（预置 `onboarding_completed=true` 与关闭自动更新检查）：自动进入「导入与迁移」页并选中「HAR 抓包」标签，2.2 秒内显示解析成功、4 请求 / 2 文件夹、兼容性报告（1 条 multipart 文件字段警告）与请求预览；点击「导入 4 个请求」后 `state.json` 新增集合「用户接口抓包」（4 请求、2 文件夹）：GET URL 保留 `?page=2&size=20`、Headers 仅 `Accept` / `X-Trace-Id`、JSON POST 为 `raw` 且保留 `Authorization: Bearer har-demo-token`、订单 POST 为 `urlencoded` 2 字段、上传 POST 为 `form_data` 2 字段，文件夹为「用户接口抓包」「订单接口抓包」。
- **限制**：HAR 仅包含 HTTP 请求快照，不导入响应体 / 响应示例、Cookie 响应、WebSocket 帧或时间线；文件字段只保留文件名；不还原 `Set-Cookie` 与认证方案（保留为原始 Header）；不支持 HAR 之外的浏览器导出格式。

### SSE 事件流调试（PRO-05 / PRO-12）

- **核心客户端 `apilogue-sse`**：`SseParser::new(max_bytes)` 增量解析 WHATWG `text/event-stream`：支持注释行（`:` 开头忽略）、`event:` / `data:`（多行以 `\n` 合并；无冒号字段视为空值；`data:` 值为空也参与合并）、持久 `id:`（跨事件保留；空 `id:` 或含 NUL 时按规范重置 / 忽略）、`retry:`（纯数字毫秒，上限 600000）、UTF-8 BOM 去除、`\r\n` / `\n` / `\r` 与跨块切分、可选行尾未换行在 `finish()` 时派发；超限返回 `SseError::MessageTooLarge { limit, actual }`；`last_event_id()` / `last_retry_ms()` 供重连使用。`SseConnectOptions { url, headers, last_event_id, connect_timeout_ms, read_timeout_ms, max_event_bytes, verify_tls, ca_cert_path, client_cert_path, client_cert_password, proxy, direct }`（默认超时 10s、读取 250ms、事件上限 1 MiB、verify_tls=true）；`SseConnection::connect` 支持 `http://` / `https://`、Header 注入校验（拒绝换行）、可选 `Last-Event-ID`（用户 Header 优先）、URL userinfo Basic 认证、默认 `Accept: text/event-stream` / `Cache-Control: no-cache` / `Accept-Encoding: identity`、HTTP `CONNECT` 代理（Basic 认证）、SOCKS5 代理（`socks5://` / `socks5h://`，RFC 1928 无认证与用户名密码认证、IPv4 / IPv6 / 域名目标）、native-tls 自定义 CA、客户端证书 mTLS（`.p12/.pfx` 或 PEM 证书 + PKCS#8 私钥，错误中文提示）与校验证书开关；响应非 2xx 返回 `HttpStatus { status, detail }`；`read_events()` 支持 `Transfer-Encoding: chunked` 增量解码（分块大小行、扩展、分块 CRLF 容错）与 `Content-Length` / 关闭定界，短读超时返回空数组供 UI 轮询取消，EOF 先派发 parser 尾部事件后返回 `Closed`。
- **客户端证书（mTLS）**：`sse_connect` 同样读取全局 `network_config(cx)` 的客户端证书路径与密码传入 `SseConnectOptions`，`SseConnection::connect` 的 TLS builder 加载身份；实机验证（同一 Node mTLS 服务 `https://127.0.0.1:18910/events`，同时测 PKCS#12 与 PEM 合并证书）：服务端日志 `http GET /events client=apilogue-client authorized=true`，界面收到事件 `hello / id 1 / mtls-sse` 并显示 `Last-Event-ID 1`。
- **SOCKS5 代理与环境变量回退**：`sse_connect` 同样在无显式 / PAC 代理时调用 `environment_socks_proxy(url)` 读取 `HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY` 中的 `socks5://` / `socks5h://` 并遵守 `NO_PROXY`；`open_proxy_tunnel` 支持 SOCKS5 无认证与用户名密码认证；实机验证（同一 Node 目标 `127.0.0.1:18921/events` + SOCKS5 `127.0.0.1:18920`，`ALL_PROXY=socks5://127.0.0.1:18920`）：日志 `socks greeting methods=0` → `socks connect 127.0.0.1:18921` → `target http GET /events`，界面收到事件 `hello / id 9 / via-socks-sse`。
- **测试（`apilogue-sse` 6 个）**：`parser_handles_comments_crlf_bom_multiline_data_ids_and_retry`；`parser_handles_arbitrary_chunk_splits_cr_and_empty_fields`；`connection_streams_events_over_local_http`（本地 TCP SSE 服务器验证请求路径 / Accept / Cache-Control / Authorization / Last-Event-ID / X-Trace、事件类型、多行 data、id、retry）；`connection_validates_urls_headers_and_http_errors`（非法协议、Header 注入、HTTP 500 错误）；`client_certificate_loader_validates_pkcs12_and_pem_inputs`（缺失文件 / 无效 PKCS#12 / 传统 EC 私钥 / 缺少 CERTIFICATE 块）；`socks5_proxy_tunnels_sse_connection`（本地 SOCKS5 无认证 greet / CONNECT 到 SSE 服务器并收到事件 `via-socks`）。
- **App 集成（`src/sse.rs` + `app.rs` + `screens/sse.rs`）**：存储 `SseSettingsData { url, headers_text, auto_reconnect(默认 true), auto_scroll(默认 true), retry_ms(默认 0=使用服务器 retry / 3000), max_event_bytes(默认 1 MiB), saved(≤50), events(≤500) }`、`SseEventData { time, event, data, id, retry_ms, bytes }` 与 `SseSavedRequestData { id, name, url, headers_text }`，`AppStateData.sse` serde default（仅本机 `state.json`）。`src/sse.rs`：`SseStatus::{Disconnected,Connecting,Connected,Reconnecting{attempt,delay_ms}}`（`label/is_active`）、`SseLogEntry { time, event, data, id, retry_ms, bytes }`、`SseWorkerEvent::{Connected{content_type},Reconnecting{attempt,delay_ms},Message,Error,Closed}`；`parse_sse_retry_ms`（空/0=0；100–600000 钳制；非法回退 0 + 警告）、`parse_sse_max_event_bytes`（1024–16 MiB；非法回退 1 MiB）、`filter_sse_events`（事件类型 / id / data 大小写不敏感）、`sse_history_from_logs` / `sse_logs_from_history`（会话事件 ↔ `SseEventData` 互转并按上限裁剪）、`match_ranges`（大小写不敏感搜索命中字节范围，按小写字符边界映射回原串，保持 UTF-8 边界安全）；`sse_worker_main(options, auto_reconnect, retry_override_ms, cancel, tx)` 连接后转发事件并记录 `Last-Event-ID` / 服务器 `retry:`，断开或错误时按 `auto_reconnect` 自动重连（延迟优先用户覆盖 > 服务器 retry > 3000 ms，100–600000 钳制；`cancel` 中断等待）并在新连接携带 `Last-Event-ID`。App 字段 `sse_url_input / sse_headers_input(Textarea) / sse_retry_input / sse_max_event_input / sse_auto_reconnect / sse_auto_scroll / sse_scroll_handle(ScrollHandle) / sse_paused / sse_filter_input / sse_status / sse_events / sse_feedback / sse_last_event_id / sse_saved / sse_cancel / sse_event_rx / sse_generation / sse_history_dirty / sse_last_history_persist_ms`；启动时 `sse_logs_from_history(&saved_sse.events)` 恢复历史事件，`sse_settings_snapshot` 通过 `sse_history_from_logs` 写入 `events`、`persist_sse_fields` 保存并重置节流时间、`toggle_sse_auto_reconnect`、`toggle_sse_auto_scroll`（翻转并持久化 `auto_scroll`、Toast）、`toggle_sse_pause`（暂停 / 继续事件列表更新，保持连接）、`sse_clear_events`（清空并立即持久化）、`sse_toggle_connection`、`sse_connect`（URL / Headers 解析 `{{变量}}` 并记录未定义 / 循环警告，读取重连间隔与事件上限警告，复用 `update_net_config` 获取全局代理 / PAC / TLS / CA → `SseConnectOptions`，`SSE_STREAM_READ_TIMEOUT_MS=250`，启动线程与 70ms 事件轮询，空闲不重绘；连接时重置暂停）、`sse_disconnect`（停止并立即持久化）、`sse_handle_event`（Connected / Reconnecting / Message：仍更新 `Last-Event-ID`，暂停时跳过入列；正常时写入事件列表：数据截断 8000 字符、事件 / id / retry / 字节数，最多 500 条并标记 dirty，`sse_auto_scroll` 开启时调用 `sse_scroll_handle.scroll_to_top_of_item(0)` 滚动到最新事件；Error；Closed 清理状态并立即持久化）、`sse_save_request` / `sse_load_saved` / `sse_delete_saved`。事件历史采用 1 秒节流落盘（70ms 轮询中检查 dirty 且距上次写入 ≥1000ms），停止 / 关闭 / 清空时立即落盘。入口：`MainScreen::Sse`（`APILOGUE_START=sse|eventsource`）、标题栏 `tb-sse`（`Ic::Rss`，同步 `docs/design/mockups/icons.js` 的 `i-rss`）、命令面板「打开 SSE 事件流调试」（共 13 条命令）、原生菜单 `MenuOpenSse`（共 17 个菜单动作）、状态栏左「SSE · 状态」与右「SSE · text/event-stream」。UI `screens/sse.rs::render`：页头标题 / 说明 / 状态胶囊 / `sse-pause-toggle` 暂停（`Ic::Pause`，Secondary）/ 继续接收（`Ic::Play`，Primary）/ 清空事件；左列连接卡（RSS 图标 + URL 输入 + `sse-connect` 开始监听 / 停止监听 + 反馈条 + `Last-Event-ID` 标签）、事件记录卡（计数 `filtered / total`、暂停时琥珀色「已暂停」标签或「本地历史」标签、筛选输入、清空按钮、事件行：时间 / 事件类型 tag / `id:` tag / `retry:` tag / 字节数与等宽多行 data — 筛选词在 data 中以 `StyledText` 高亮 `accent_soft` 背景 + `accent_text` 文字；滚动容器绑定 `sse-events-scroll` + `track_scroll(&sse_scroll_handle)`；空态与筛选无匹配态）；右列连接设置卡（Headers Textarea、重连间隔 144px + 单条事件上限、`sse-auto-reconnect-toggle`、`sse-auto-scroll-toggle` 自动滚动开关、代理 / TLS 说明）与已保存的请求卡（`sse-save-request` / `sse-load-{id}` / `sse-del-{id}`，0/50 计数）。
- **实机验证**：本地 Node HTTP 服务（`127.0.0.1:18800`，默认 chunked 响应）：
  - `/events`（预设 `Authorization: Bearer sse-demo`、`X-Test: sse-header`）：点击「开始监听」后服务器日志 `GET /events authorization=Bearer sse-demo x-test=sse-header`；界面收到 4 条事件：`update`（id 1，多行 `hello\nworld`）、`message`（`second`，显示 `retry: 900 ms`）、`notice`（id 2，`third`）、`update`（id 3，`line1\nline2`）；连接卡显示 `Last-Event-ID 3` 与「已接收事件 [update] · 11 字节」；状态栏「SSE · 监听中」。
  - `/reconnect`（服务器首次连接发送 `retry: 800` + `id: e1` 事件后主动结束；第二次连接保持）：自动重连后服务器日志第二跳为 `GET /reconnect ... last-event-id=e1`，界面显示 `first` 与 `second-after-reconnect` 两条事件、`Last-Event-ID e2`，状态恢复监听中。
  - 截图确认深色布局、事件标签 / retry / 多行 data、连接设置与已保存区域正常。
  - 事件历史持久化与暂停（`APILOGUE_START=sse`，Node SSE 服务 `127.0.0.1:18951/events` 每 800ms 推送 `hist-N`，预置 `auto_reconnect=false`）：点击「开始监听」约 3 秒后界面收到 5 条事件，`state.json.sse.events` 同步写入 5 条（首条 `hist-5` / 末条 `hist-1`）；点击「暂停」后按钮变为「继续接收」，事件记录头部显示「已暂停」标签，反馈「已暂停事件列表更新（连接保持，新事件仍由后台接收但不写入列表）」，`Last-Event-ID` 仍随服务器推进到 `hist-19` 而记录条数保持 15（暂停前网络继续推送至 15 条），`state.json.sse.events` 保持 15 条；点击「停止监听」后服务器日志 `client closed`，界面状态「未监听」；结束进程后以同一数据目录重启，界面自动恢复 15 条事件并显示「本地历史」标签（`hist-15` 在首、`hist-1` 在末）；点击「清空事件」后 `state.json.sse.events` 清空为 0 条。
  - 搜索高亮与自动滚动（Node SSE 服务 `127.0.0.1:18952/events` 每 900ms 轮换 `first plain` / `needle found` / `Needle again` / `another plain`）：点击「开始监听」事件滚动显示（`sse-auto-scroll-toggle` 为「自动滚动（已开启）」）；点击「自动滚动」行切换为「自动滚动（已关闭）」并 Toast，`state.json.sse.auto_scroll=false`；筛选输入 `needle` 后事件记录计数从 `56 / 56` 过滤为 `28 / 56`，事件 data 中 `needle` 与 `Needle` 均以 `accent_soft` 背景高亮。
- **限制**：不支持 `permessage-deflate` 等压缩扩展（SSE 无扩展）；SOCKS5 代理仅通过环境变量或未来显式选项启用（全局自定义代理 UI 仍生成 `http://`）；事件历史持久化在 `state.json.sse.events`（最多 500 条，单条 data 截断 8000 字符，写入节流 1 秒并在停止 / 关闭 / 清空时立即落盘；不持久化筛选词与暂停状态）；保存的 SSE 请求仅存 `state.json.sse.saved`，不进入集合 / 数据包 / WebDAV；搜索高亮仅覆盖事件 data（event / id 标签仅筛选不高亮），事件按最新在前排列；客户端证书仅读取全局「代理与网络」配置，SSE 页不单独保存证书路径。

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
| 标题栏插头图标 `tb-websocket` / 命令面板「打开 WebSocket 调试」 | 打开 WebSocket 调试页（PRO-04 / PRO-09） |
| 标题栏 RSS 图标 `tb-sse` / 命令面板「打开 SSE 事件流调试」 | 打开 SSE 事件流调试页（PRO-05 / PRO-12） |
| 主题卡片（深邃午夜 / 晨光白 / 高对比度 / 暖色护眼 / OLED 纯黑 / 跟随系统） | **实时切换主题**（全局生效；跟随系统监听系统深浅色变化） |
| 状态栏版本号 `v0.6.2` | 打开「06 在线更新弹窗」并检查更新（支持下载 / 校验 / 跳过 / 重试；状态栏显示待更新徽章） |

### 开发调试开关

启动时可通过环境变量直达指定界面或主题（仅静态原型阶段使用）：

```powershell
$env:APILOGUE_START  = "workspace|env|runner|import|webdav|appearance|about|update|network|mock|data|websocket|sse"
$env:APILOGUE_THEME  = "dark|light|system"
cargo run -p apilogue-app
```

窗口截图（用于回归对比，需先 `cargo build -p apilogue-app`）：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/shot.ps1 -Start workspace -Theme dark -Out shot.png
```

### 无障碍语义（UX-14）

- **AccessKit 语义标注**：基于 GPUI / AccessKit 为自绘可交互元素补充角色、可访问名称与稳定 AutomationId（Windows UIA AutomationId / macOS AXIdentifier / AT-SPI AccessibleId）：
  - 应用标题栏：`tb-search`（`Role::Button`，「全局搜索与命令面板」+ `aria_keyshortcuts` 当前绑定）、`tb-websocket`（「WebSocket 调试」）、`tb-sse`（「SSE 事件流调试」）、`status-version`（「检查更新」）；
  - 侧栏：`seg-collections` / `seg-env` / `seg-history`（`Role::Tab` + `aria_selected` + `aria_label`，AutomationId `sidebar-tab-collections` / `sidebar-tab-environment` / `sidebar-tab-history`）；集合行 `col-toggle-*`（`Role::TreeItem` + `aria_expanded` +「集合 名称，N 个请求」）、文件夹行 `folder-toggle-*`（`TreeItem` + `aria_expanded` +「文件夹 名称」）、请求行 `req-open-*`（`TreeItem` + `aria_selected` +「请求 方法 名称」）；集合 / 文件夹 / 请求行内图标按钮经 `tree_btn` 统一设置 `Role::Button` 与 `aria_label`（纯函数 `app::tree_button_a11y_label(id)` 按 id 前缀映射「集合配置 / 在集合中新建请求 / 在集合中新建文件夹 / 重命名集合 / 删除集合 / 文件夹配置 / 新建子文件夹 / 在文件夹中新建请求 / 重命名文件夹 / 删除文件夹 / 复制请求 / 重命名请求 / 删除请求 / 将历史另存为请求 / 删除历史记录 / 操作」）；
  - 标签页：请求标签 `tab-open-*`（`Role::Tab` + `aria_selected` +「请求标签 方法 名称」，关闭按钮 `Role::Button` +「关闭标签 名称」）；请求编辑标签 `reqtab-*` 与响应标签 `rtab-*`（`Tab` + `aria_selected` + 标签名）；响应 Body 模式按钮（`Button` +「响应视图 Pretty/Raw/Preview/Hex」+ `aria_selected`）；Headers 视图切换（`Button` + 列表 / 原始 + `aria_selected`）；响应工具栏动作（复制响应体 / 保存响应体到文件 / 保存请求与响应快照 / 打开快照列表 / 保存为响应示例 / 打开响应示例列表 / 响应对比 / 拖出响应文本 / 响应视图设置 / 切换上下左右分栏）；请求工具栏动作（撤销 / 重做 / 格式化请求体 / 压缩 JSON 请求体 / 查看最终请求预览 / 复制为 cURL / 生成代码片段 / 保存当前请求）；
  - 对话框：统一确认弹窗（`Role::AlertDialog`「确认操作」）、最终请求预览（`Dialog`）、代码片段、Cookie 管理器、首次启动引导、WebDAV 合并向导（`Dialog` + 标题）；
  - 设置页侧栏：`nav-appearance` / `nav-network` / `nav-shortcuts` / `nav-mock` / `nav-webdav` / `nav-data` / `nav-about`（`Role::Tab` + `aria_selected` + `aria_label` + AutomationId `settings-nav-*`）；
  - 环境页：侧栏分段标签（`env-seg-collections` / `env-seg-current` / `env-seg-history`，`Tab` + `aria_selected`）、环境行 `env-row`（`Tab` + `aria_selected` +「环境 名称」）、全局变量入口 `global-vars-row`（`Tab` + `aria_selected` +「全局变量」）；
  - 搜索命令面板结果行 `search-hit-*`（`Role::ListItem` + `aria_selected` +「标题 — 副标题」）。
- **测试**：app `ux14_tree_button_labels_cover_collection_folder_and_request_actions`（全部 id 前缀映射与未知回退）。
- **实机验证（Windows UIAutomation）**：启动 `APILOGUE_START=workspace` 后用 `UIAutomationClient` 枚举窗口后代：共 54 个元素且全部有可访问名称，其中 `ControlType.TabItem` 15（侧栏 3 + 标签 1 + 请求标签 7 + 响应标签 4）、`Button` 34、`TreeItem` 2、`Edit` 3；`sidebar-tab-collections` / `sidebar-tab-environment` / `sidebar-tab-history` 均可在 UIA 树中按 AutomationId 找到且类型为 TabItem、名称长度 2（集合 / 环境 / 历史）；集合 TreeItem 名称为「集合 无障碍测试，1 个请求」、请求 TreeItem 为「请求 GET 示例请求」，图标按钮名称为「集合配置 / 在集合中新建请求 / … / 删除请求」。
- **限制**：本轮覆盖自绘主要控件与模态的 AccessKit 语义与可访问名称；自绘 `div` 按钮尚未全部加入 Tab 焦点遍历（键盘可达主要依赖已实现的全局快捷键、输入控件原生焦点与屏幕阅读器 Invoke），模态焦点陷阱 / roving tabindex 与全量图标 tooltip `aria_description` 仍为后续项。

### 平台快捷键与右键菜单（UX-21）

- **平台主修饰键（`shortcuts.rs`）**：`PlatformKind::{Windows, Linux, MacOs}`（`current()` 按目标系统判定），`primary_label()` 在 macOS 返回 `Cmd`，Windows / Linux 返回 `Ctrl`；`shortcut_label("Shift+F")` / `shortcut_label_for(kind, suffix)` 生成 `Ctrl+Shift+F` / `Cmd+Shift+F`。按键匹配继续使用 GPUI `modifiers.secondary(cx)`（macOS 为 Cmd，其他平台为 Ctrl）。标题栏搜索提示、状态栏「… 发送 · … 保存 · … 新建请求」、首次启动快捷键清单、查找替换页脚与自动备份说明中的快捷键标签全部改为动态生成（macOS 显示 `Cmd+K` / `Cmd+Enter` 等）。
- **应用菜单栏**：`shortcuts.rs` 使用 `actions!` 定义 `MenuOpenSearch / MenuOpenFindReplace / MenuSaveRequest / MenuNewRequest / MenuSendRequest / MenuToggleTheme / MenuOpenImport / MenuOpenRunner / MenuOpenEnvironment / MenuOpenWebdav / MenuOpenData / MenuOpenAppearance / MenuOpenAbout / MenuQuit`；`menus()` 返回「Apilogue / 文件 / 编辑 / 视图」四组 `Menu`。`main.rs` 在 `gpui_kit::init` 后调用 `shortcuts::register_global_menu_handlers(cx)`（App 级 action handler 将动作转换为 `MenuCommand` 推入进程内线程安全队列并 `refresh_windows()`）与 `cx.set_menus(shortcuts::menus())`（macOS 显示系统菜单栏；Windows / Linux 由窗口内工具栏与右键菜单承载）。`ApilogueApp::new` 的 250ms 轮询任务同时消费队列并调用 `apply_menu_command(command, window, cx)`：打开搜索 / 查找替换、保存、新建、发送、切换深/浅主题、跳转导入 / 运行器 / 环境 / WebDAV / 数据 / 外观 / 关于、退出应用，与窗口内按钮和快捷键行为一致。
- **右键菜单扩展（`context_menu.rs` + `workspace.rs` + `app.rs`）**：`ContextMenuTarget` 新增 `Tab(String)` / `History(usize)` / `Response`（收藏相关方法对它们返回 `false` / no-op）。
  - 标签页右键（`tab-wrap-{id}`）：关闭标签、复制为 cURL、关闭其他标签、关闭全部标签；`close_other_tabs` / `close_all_tabs` 对未保存活动请求走统一未保存确认弹窗，`PendingAction` 新增 `CloseOtherTabs(String)` / `CloseAllTabs`（提示文案「关闭其他标签 / 关闭全部标签」）。
  - 历史行右键（`hist-wrap-{idx}`）：恢复到编辑器、另存为请求、复制 URL（Toast「已复制历史 URL」）、删除记录。
  - 响应区右键（`response-context-zone`，仅成功响应显示条目）：复制响应体、复制原始响应头、保存响应体到文件…、保存请求 / 响应快照；Pretty JSON 行上的右键字段提取菜单保持优先（阻止冒泡）。
  - 集合 / 文件夹 / 请求的原有右键菜单（COL-05）保持完整。
- **测试**：`shortcuts::tests::platform_primary_modifier_labels_use_ctrl_except_cmd_on_macos`（三平台标签、`shortcut_label_for`、当前平台判定、四组菜单与条目数、`MenuCommand` 队列先进先出）；app 单测更新 `onboarding_shortcuts_cover_core_workspace_actions` 使用平台标签。
- **实机验证**：工作区右键第一个标签显示四项菜单；点击「关闭其他标签」后 `state.json` 的 `open_tabs` 只剩 `req-users-create` 且 `active_request=req-users-create`；向本地 Node mock 发送请求得到 200 后在响应区右键显示「复制响应体 / 复制原始响应头 / 保存响应体到文件… / 保存请求 / 响应快照」四项菜单；Windows 状态栏仍显示「Ctrl+Enter 发送 · Ctrl+S 保存 · Ctrl+N 新建请求」。限制：GPUI 在 Windows 不提供系统级菜单栏，菜单栏仅在 macOS 可见（Windows/Linux 由工具栏与上述右键菜单覆盖）；macOS Cmd 行为由纯函数标签与 `secondary(cx)` 保证，未在 macOS 实机运行。

### 高 DPI 与多显示器（UX-18）

- **逻辑像素与系统 DPI**：全部界面尺寸 / 字体 / 图标继续使用 GPUI 逻辑像素（`px()` + UX-10 应用内缩放），由 GPUI 按当前显示器 DPI 换算为物理像素；150% / 200% 系统缩放（`scale_factor = 1.5 / 2.0`）下布局、文字与命中区域保持一致，无需单独维护物理像素常量。窗口最小尺寸统一为逻辑 `1360×860`（`window_state::window_min_size()`，同时用于 `WindowOptions.window_min_size` 与恢复时钳制）。
- **跨显示器 / DPI 变化**：`ApilogueApp` 新增 `display_scale_factor` 与 `display_logical_size`（当前显示器 `visible_bounds` 逻辑尺寸），通过 `cx.observe_window_display` 监听窗口跨屏移动 / 显示器属性变化：更新显示器指标、刷新 `window_placement`、写入 `layout.json` 并 `cx.notify()` 触发正确重绘；`cx.observe_window_bounds` 回调也同步刷新显示器指标。外观页「显示与语言」卡底部新增状态行（`Ic::Max`）：「当前显示器：{W}×{H} 逻辑像素 · 系统缩放 {N}% · 窗口最小 1360×860 · 跨显示器 / DPI 变化自动重绘」（无显示器信息时省略尺寸）。
- **窗口状态与多屏**：沿用 UX-09 的 `resolve_window_placement`（按显示器可见区域最大交集选屏、越界 / 标题栏不可达居中、超大窗口收缩适配、多屏 / 混合 DPI 逻辑坐标）；`display_scale_percent(1.25/1.5/2.0)` 分别格式化为 125% / 150% / 200%。测试补充混合 DPI 布局：2560×1440@150% 显示器的逻辑区域 `1707×960` 位于 `(1920, 0)`，在其上的保存位置保持不变；超大窗口收缩到 `1707×960`；拔掉副屏后越界窗口在主屏居中（`x` 在屏内、`y=70`）；`window_min_size() == 1360×860`。
- **实机验证**：`APILOGUE_START=appearance` 页面底部状态行显示「当前显示器：2560×1392 逻辑像素 · 系统缩放 100% · 窗口最小 1360×860 · 跨显示器 / DPI 变化自动重绘」，布局无溢出。
- **限制说明**：自动化测试环境只有单台 100% DPI 显示器，无法切换系统 DPI 或真实跨屏拖拽；150% / 200% 与跨屏行为依赖 GPUI 逻辑像素与上述纯函数测试覆盖。GPUI 0.3 未提供公开的编程式移动窗口 API，运行中拔掉显示器时不会立刻强制移动窗口（下次启动时按 `resolve_window_placement` 自动居中）；窗口缩放最小尺寸由平台强制。

### 中文输入法与字体（UX-17）

- **CJK 字体回退链（`fonts.rs`）**：为 UI 文本与等宽文本分别配置显式 `FontFallbacks`（GPUI `Font.fallbacks`）：界面 `Microsoft YaHei UI → Microsoft YaHei → Segoe UI → PingFang SC → Noto Sans CJK SC → SimSun`；等宽 `Sarasa Mono SC → NSimSun → SimSun → Microsoft YaHei UI → PingFang SC → Noto Sans Mono CJK SC`，优先中文等宽字体保证代码区 / Console 中文 2 列宽度与 ASCII 列对齐。`ui::txt / paragraph / paragraph_muted` 使用 `fonts::ui_text_font()`，`ui::mono` 与代码处使用 `fonts::mono_text_font()` / `mono_family()`，根容器设置 `ui_text_font()` 使 Input / Textarea 等子控件继承 CJK 回退。
- **等宽字体切换**：`MonoFont::{Consolas, CascadiaCode, JetBrainsMono, CourierNew}`（id / label / family / from_id，未知值回退 Consolas，默认 Consolas）；`AppStateData.mono_font: String`（默认 `"consolas"`，随 `state.json` 持久化，旧状态 serde default 兼容）；`App.mono_font` 在 `render` 开头通过 `set_mono_font` 写入线程局部，`mono_family()` 在渲染期间返回当前字体族名，覆盖请求 / 响应 / 脚本 / 描述 / Console / 片段预览 / 表格输入等全部等宽区域。外观页「等宽字体」由静态下拉改为 4 个可点击 chip（`display-mono-{id}`，激活 `accent_soft` + `accent_line`，标签按各自字体渲染）并显示「当前 X · 中文回退 Microsoft YaHei / NSimSun」；点击调用 `set_mono_font` 立即持久化并弹 Toast「等宽字体已切换为 …」。
- **中文输入法（IME）兼容**：GPUI Windows 通过 `WM_IME_STARTCOMPOSITION` / `WM_IME_COMPOSITION` 与输入控件组合输入并上屏候选词；应用根 `on_key_down` 对 `event.prefer_character_input` 直接放行（不触发 Ctrl+K / Ctrl+Shift+F / 工作区快捷键、变量补全导航或 Esc 关闭浮层），避免死键 / AltGr / 输入法组合态按键被全局快捷键截获。代码区换行（`wrap_code_lines`）继续按非 ASCII 字符占 2 列计算与软换行，保证中文在等宽代码区视觉宽度一致。
- **测试**：`fonts::tests::mono_font_registry_roundtrips_and_fallbacks_cover_cjk`（四个字体 id 往返 / 未知值与大小写、标签与族名非空、切换后 `mono_family` 与 `mono_text_font().family` 同步、UI / 等宽回退链包含 Microsoft YaHei / NSimSun / PingFang SC / Noto Sans Mono CJK SC）；storage `save_load_roundtrip` 断言 `mono_font` 默认 `consolas` 与 `cascadia_code` 往返。实机验证：外观页显示 4 个等宽字体 chip 与当前说明；点击 Cascadia Code 后 Toast 提示并写入 `state.json`（`mono_font=cascadia_code`）；工作区在 Cascadia Code 下英文代码字形切换、中文（林知夏 / 响应字段说明等）通过 CJK 回退正常渲染且无豆腐块。

### 单实例与文件关联（UX-19）

- **命令行参数（`launch.rs`）**：`apilogue-app.exe` 支持通过系统文件关联 / “打开方式” / 命令行传入：
  - `<文件.apilogue>`、`--open/--file/--import <文件>` → `LaunchRequest::OpenBundle`：读取 `.apilogue`，成功后切到导入页并打开数据包导入预览弹窗（可选择合并 / 副本 / 覆盖），失败在导入页显示 `bundle_feedback` 与错误 Toast；
  - `<集合.json | .yaml | .yml>` → `LaunchRequest::OpenCollection`：按内容自动识别 OpenAPI / Swagger（`looks_like_openapi` 且非 Postman）或 Postman Collection，切到导入页、填入路径并复用既有后台解析 / 进度 / 取消 / 预览流程；
  - `--curl <命令>` / `-c <命令>` 或裸 cURL、HTTP 报文、URL 参数 → `LaunchRequest::ImportCurl`：用 `detect_pasted_request` 解析后作为新请求加入当前集合并打开（Toast「已从命令行导入请求」；无法识别时红色 Toast）；未知 `--flag` 忽略，`--` 强制后续参数按位置参数解析。
  - 带启动参数时不会弹出首次启动引导；引导仍只在全新无参数启动时出现。
- **单实例转发**：`main()` 在打开窗口前先尝试获取数据目录写锁。若已有实例持有锁（`LockError::Locked`），第二进程把解析出的启动请求原子写入 `<data_dir>/instance-request.json`（`{ "request": { "kind": ..., "value": ... } }`），调用 `focus_existing_window(pid)`（Windows：`EnumWindows` 按 PID 找可见窗口，`ShowWindow(SW_RESTORE/SW_SHOW)` + `BringWindowToTop` + `AttachThreadInput` 临时附加前台线程后 `SetForegroundWindow` / `SwitchToThisWindow`，非 Windows 为 no-op）唤起已有窗口后立即退出（退出码 0），不再创建只读窗口；无参数的第二次启动同样只唤起已有窗口并退出。
- **运行中接收**：第一个实例启动后由 `cx.spawn_in` 启动 250ms 轮询任务检查 `<data_dir>/instance-request.json`；`take_forward_request` 读取后立即删除文件（损坏内容也消费忽略），在 UI 线程调用 `apply_launch_request` 执行打开文件 / 导入 cURL（无需重启，保留已有窗口与状态）。文件采用原子写入避免读到半截 JSON。
- **文件关联说明**：应用已完整处理由操作系统 / “打开方式”传入的 `.apilogue` 与集合文件路径以及 cURL / URL 参数；当前未在安装器中写入 Windows 注册表文件关联项（便携 / 免安装形态，可用系统“打开方式”或命令行指定）。
- **测试**：`launch::tests::launch_args_parse_files_curl_and_urls`（各参数形式、`--curl`、裸 cURL / URL、未知 flag、`--` 强制位置参数、大小写扩展名）与 `launch::tests::forward_request_roundtrip_is_one_shot_and_corrupt_safe`（转发文件写入 / 一次性消费 / 删除 / 损坏容错）；实机验证：带 `bundle.apilogue` 启动直接打开导入数据包预览弹窗；带 Postman JSON 启动切到导入页并完成预览（标题「CLI Open Collection」，1 个请求）；实例 A 运行中启动实例 B 传入 `curl -X POST http://127.0.0.1:18500/api/items -H X-Cli:yes -d name=from-cli`，B 约 1 秒内退出（退出码 0），A 在 1.2 秒内新增请求 `POST http://127.0.0.1:18500/api/items`（Headers `X-Cli: yes`、Body `name=from-cli`）并在工作区打开、弹出 Toast「已从命令行导入请求（cURL 命令）」，`instance.json` 仍指向 A；再向 A 转发 `.apilogue` 路径，导入页显示「已打开配置数据包：bundle.apilogue」与数据包导入弹窗。

### 拖拽体验（UX-20）

- **文件拖入导入区**：`screens/import.rs` 在导入页外层 `import-drop-zone` 与主要滚动区 `import-body-scroll` 上绑定 `on_drop::<ExternalPaths>` 与 `drag_over::<ExternalPaths>`（拖入时 `accent_soft` 底色 + `accent` 边框提示）。放下后调用 `ApilogueApp::accept_import_drop(paths, window, cx)`：取第一个可用的拖入路径（`first_dropped_file` 优先选择存在的普通文件，否则回退第一个路径），写入 `import_path_input`，复用 `preview_postman_path` 的异步解析 / 进度 / 取消流程，并弹出 Toast「已拖入文件：文件名」；导入页副标题提示「支持直接把文件拖入本页解析」。
- **文件拖入 form-data 字段**：`form_body_editor` 外层 `form-data-drop-zone` 与 `form-table-scroll` 绑定 `on_drop` / `drag_over`，任意文件行（`form-row-{idx}`）同样绑定；拖入后调用 `drop_file_on_form_body`（有文件字段则填第一个文件字段，否则自动追加一个名为 `file` 的文件字段并填入路径）或 `drop_file_on_form_row(index, ...)`，写入字段值、清空 `body_format_feedback`、`mark_dirty`（自动草稿）并 Toast「已拖入文件：文件名」；文件字段页脚提示「文件字段支持直接拖入文件」。**binary** 请求体输入行 `binary-drop-zone` 同样支持拖入文件，调用 `drop_file_on_binary` 写入 `binary_path_input` 并 `mark_dirty`。
- **拖出文本**：响应工具栏新增 `res-drag-text`（Upload 图标，悬浮提示「按住拖动：把响应文本导出为文件，可拖到资源管理器或编辑器」；非成功响应时置灰）。响应成功时按住并拖出：`on_drag` 将当前响应 `body_text` 写入系统临时目录 `apilogue-drag-out/response-body.txt` 并显示「拖出响应文本」浮标，`external_drag_payload` 通过 `ExternalDragPayload::Files(FileDragPaths)` 交给系统原生拖拽；拖到资源管理器 / 编辑器即得到该文本文件。
- **集合拖拽**：沿用 COL-04 的请求 / 文件夹拖拽排序、跨集合 / 文件夹移动与目标行高亮。
- **测试**：app 单测 `dropped_file_picker_prefers_existing_files_and_falls_back`（存在文件优先、仅有目录时回退、空列表返回 `None`）；实机验证：响应工具栏显示新的拖出按钮与悬浮提示；发送到本地 Node mock 获得 200 JSON 后在 `res-drag-text` 上按住拖动，指针出现「拖出响应文本」浮标，`%TEMP%\apilogue-drag-out\response-body.txt` 生成且内容与响应体一致 `{"ok":true,"message":"drag-out-text"}`；导入页与 form-data / binary 拖放目标布局与提示文案截图确认正常。限制：GPUI 0.3 的 `ExternalDragPayload` 仅支持文件，因此「拖出文本」以 `response-body.txt` 文件形式导出（不是 OS 文本剪贴板 DnD）；拖入文件沿用 GPUI `on_drop::<ExternalPaths>` 标准接口。

### 窗口状态持久化（UX-09）

- **保存内容**：`layout.json` 新增 `window: Option<WindowStateData>`（`x` / `y` / `width` / `height` / `maximized`，默认 `24, 24, 1568, 968, false`）；与折叠状态、侧栏宽度、侧栏页签一起组成 `WorkspaceLayoutData`，不写入 `state.json`，不会触碰未保存编辑或自动草稿。最后打开的标签（`open_tabs` / `active_request`）仍由 `state.json` 持久化并在启动时恢复。
- **捕获与节流**：`ApilogueApp::new` 通过 `cx.observe_window_bounds` 监听窗口移动 / 缩放 / 最大化；`placement_from_window_bounds` 从 `WindowBounds::{Windowed, Maximized, Fullscreen}` 提取位置与大小（最大化时使用 GPUI 给出的还原尺寸并置 `maximized=true`），变化后立即更新内存并在 300ms 防抖后写入 `layout.json`（`persist_layout` 同时带出最新窗口状态）。窗口最小尺寸保持 1360×860。
- **启动恢复（`window_state.rs`）**：`main.rs` 在打开窗口前读取 `layout.json` 的 `window` 字段，结合 `cx.displays()` 的可见区域调用 `resolve_window_placement(saved, displays)`：
  - 无存档 → 原始默认窗口（24,24 / 1568×968，普通状态）；
  - 尺寸归一化到 1360×860 … 10000，超出目标显示器大小则收缩适配；
  - 完全离屏（与所有显示器无交集）→ 居中到最佳 / 主显示器；
  - 标题栏不可达或横向可见不足 160px → 居中到该显示器；仍可操作则保留原位置；
  - 多显示器按与各显示器可见区域的最大交集选择目标屏；
  - 最大化状态以 `WindowBounds::Maximized(还原 bounds)` 恢复，取消最大化回到上次窗口尺寸与位置。
- **测试**：storage `workspace_layout_roundtrip_and_corrupt_fallback` 断言默认 `window=None`、`WindowStateData::normalized` 钳制与 `layout.json` 窗口字段往返；app 单测 `window_state::tests::window_state_restores_clamps_and_recovers_from_offscreen_positions` 覆盖默认值、有效位置往返、最大化往返、尺寸钳制、完全离屏居中、次显示器识别、右缘 / 左缘部分可见、标题栏越界居中、超大窗口适配与无显示器信息回退。
- **实机验证**：首次启动窗口位于默认位置；通过 Win32 `MoveWindow` 移到 `(140,110)` 并改大小为 `1480×920`，约 1 秒后 `layout.json` 写入 `{"x":148,"y":114,"width":1464,"height":912,"maximized":false}`；最大化后写入 `maximized: true` 且保留还原尺寸；关闭重启后以最大化启动，`ShowWindow(RESTORE)` 后窗口恢复为 `140,110,1480×920`；退出后把 `layout.json` 窗口位置改为 `9999,9999` 再启动，窗口自动居中到主显示器（实测 `522,242`，约 1500×900）。

### 字体与界面缩放（UX-10）

- **外观与语言 → 显示与语言**：界面缩放 4 档 chips（`display-scale-90 / 100 / 110 / 125`，默认 100%，选中高亮）与代码字号步进器（`display-font-dec` / `display-font-inc`，范围 10–18 px，默认 13 px）；修改后即时生效并持久化到 `state.json`（`ui_scale` / `code_font_size`），界面缩放切换时弹出 Toast「界面缩放已设为 N%」。
- **界面缩放（`scale.rs`）**：UI 模块统一通过 `scale::px` 构造尺寸（显式导入遮蔽 `gpui_kit::px`），`ApilogueApp::render` 在构建元素树前调用 `set_ui_scale`，使文字、图标、间距、面板与弹窗整体缩放；指针拖拽（侧栏宽度、上下 / 左右分栏）、右键菜单 / JSON 字段菜单定位与响应换行列宽按当前缩放换算为设计像素（`to_logical` / `logical_viewport_width`）。窗口尺寸不随缩放变化；缩放后外观页可纵向滚动，主题卡片在窄宽度下自动换行（125% 为 2×2）。
- **代码字号**：`code_font_size` 同时同步 `response_view.font_size`，作用于请求 URL / Headers / Body / Pre-request 与 Tests 脚本 / 描述编辑器、集合脚本与描述、cURL 导入、响应 Pretty / Raw / Hex 与 Preview 代码区、响应测试 Console、生成代码片段预览、Runner Console 与外观页实时预览代码块（行高随字号联动）。响应视图设置中的字号按钮与该值共享同一设置。
- **数据与测试**：`AppStateData` 新增 `ui_scale: u32`（默认 100）与 `code_font_size: u32`（默认 13），`save_load_roundtrip` 断言默认值与 125 / 15 往返；app 单测 `scale::tests::ui_scale_and_code_font_size_helpers_normalize_and_scale` 覆盖缩放归一化、代码字号步进钳制、设计像素 ↔ 窗口像素换算与视口宽度；实机验证：外观页在 125% 下整体放大、主题卡 2×2 换行并可滚动，点击 125% 后 `state.json` 为 `ui_scale=125` 并弹 Toast；点击字号 `+` 两次后 `code_font_size=15`、`response_view.font_size=15`，`APILOGUE_START=workspace` 下请求 Body 与响应 JSON 字号同步放大且布局无溢出。

### 首次启动引导（UX-22）

- **触发**：首次启动（`state.json` 不存在或 `onboarding_completed=false`）且未设置 `APILOGUE_START` 直达环境变量时，在默认工作区上方弹出欢迎引导；完成 / 跳过（点击「开始使用」「跳过引导」「打开示例集合」「导入 Postman / OpenAPI」「粘贴 cURL / URL」、点击遮罩或按 Esc、点 ×）后写入 `state.json` 的 `onboarding_completed=true`，后续启动不再自动弹出。
- **内容（`screens/onboarding.rs`，780px 宽面板 + `onboarding-scroll` 滚动区）**：
  - 头部：Logo 图标 +「欢迎使用 Apilogue」+ 说明；
  - 本地优先提示条：本地优先 · 无云端账号胶囊 + 示例集合摘要（读取当前集合 / 请求数量，展示「用户服务 / 订单服务 / 认证接口」与请求总数）；
  - 四张快捷开始卡片（2 列）：**示例集合**（`onboarding-open-workspace`「打开示例集合」）、**导入已有数据**（`onboarding-import`「导入 Postman / OpenAPI」跳转导入页、`onboarding-curl`「粘贴 cURL / URL」切回工作区并打开智能粘贴弹窗）、**基础快捷键**（`onboarding_shortcuts()` 6 项 keycap 列表：Ctrl+K 全局搜索与命令面板、Ctrl+Enter 发送当前请求、Ctrl+S 保存当前请求、Ctrl+N 新建请求、Ctrl+Shift+F 跨集合查找与替换、Esc 关闭弹窗 / 浮层）、**数据与隐私**（本地数据、凭据加密 DPAPI/AES-256-GCM、清理 / 自动备份 / 便携模式 / Mock / CLI 提示）；
  - 底部提示与 `onboarding-skip`「跳过引导」/ `onboarding-start`「开始使用」。
- **重新查看**：关于 Apilogue 页头新增 `about-onboarding-open`「欢迎引导」按钮 → `open_onboarding(cx)` 重新打开引导（不重置完成标记）；引导打开时屏蔽工作区快捷键并在根 Esc 处理中优先关闭。
- **数据与测试**：`AppStateData.onboarding_completed: bool`（默认 false，仅本机 `state.json`，不进入数据包 / WebDAV；`save_load_roundtrip` 补充断言）；app 单测 `onboarding_shortcuts_cover_core_workspace_actions`；实机验证：全新临时数据目录默认启动弹出引导（背景为示例工作区，且关闭前未写 `state.json`）→ 点击「开始使用」后关闭并生成 `state.json`（`onboarding_completed=true`，3 个集合）→ 同目录重启不再弹出引导 → `APILOGUE_START=about` 点击页头「欢迎引导」重新打开 → 点击「导入 Postman / OpenAPI」跳转导入页且完成标记保持 true。

## CLI Runner 与 CI 集成（AUTO-01 / AUTO-02 / AUTO-03）

- **新增二进制 crate `apilogue-cli`**（`crates/apilogue-cli`，依赖 `apilogue-core` / `apilogue-http` / `apilogue-script` / `apilogue-storage` / `serde_json` / `base64`）：
  - `apilogue-cli run --data-dir <dir> --collection <id或名称> [--environment <id或名称>] [--iterations <N>] [--data <csv|json>] [--delay-ms <ms>] [--retries <0-10>] [--stop-on-error] [--report-json <file>] [--report-junit <file>]`：读取本地 `state.json`（自动解密），按所选集合顺序执行请求；支持数据文件（CSV / JSON，UTF-8 / GBK）按行迭代、脚本（集合 → 文件夹祖先链 → 请求的 Pre-request / Tests 继承，`pm.*` 变量变更仅内存生效）、认证注入（Bearer / Basic / API Key / OAuth2 缓存令牌 / 继承集合）、raw / form-data / urlencoded / binary 请求体、变量优先级（全局 < 集合 < 环境 < 数据文件当前行 < `APILOGUE_BASE_URL`）、请求间隔与失败重试（`--retries`，100ms 后重试，记录实际 `attempt`）、`--stop-on-error` 遇失败停止。
  - `apilogue-cli list --data-dir <dir>` 列出集合 / 请求 / 环境；`--help` / `--version`。
  - **报告**：`--report-json` 写出 `{app, version, collection, environment, iterations, summary:{total, passed, failed, assertions_total, assertions_passed, avg_elapsed_ms}, results:[{iteration, attempt, request, method, url, status, ok, elapsed_ms, error, assertions:[{name, passed, skipped, error}]}]}`；`--report-junit` 写出标准 JUnit XML（`testsuites` / `testsuite` / `testcase`，失败内嵌 `<failure>`，全部 XML 转义，时间保留三位小数秒）；stdout 逐条打印进度与最终汇总。
  - **退出码**：`0` 全部通过；`1` 存在失败请求或断言；`2` 用法 / 状态读取 / 集合或环境不存在 / 数据文件解析 / 报告写入等配置错误（stderr 中文错误）。
- **CI 集成示例（AUTO-03）**：`docs/ci-examples/` 提供 `github-actions.yml`（编译 CLI → 运行集合 → 上传 JSON / JUnit 产物）、`gitlab-ci.yml`（JUnit 通过 `artifacts:reports:junit` 展示）、`users.csv` 数据文件示例与 `README.md`（state.json 准备、避免提交明文凭据、CI 环境变量注入与报告说明）。
- **测试**：`apilogue-cli` 2 个单元测试 + 10 个集成测试（帮助 / 版本、成功运行含 Pre-request 注入变量、集合授权继承与 Tests 断言、JSON / JUnit 报告结构、失败退出码 1 与 `--stop-on-error`、CSV / JSON 数据文件多迭代与变量优先级、重试后成功 attempt=2、脚本继承顺序与 `pm.test.skip`、Pre-request 脚本报错、HTTP 连接失败、错误路径退出码 2、`list` 输出），见 `crates/apilogue-cli/tests/cli.rs`。
- **实机验证**（本地 Node mock `127.0.0.1:18400` 返回 200 JSON + 临时 `state.json`）：`--version` 输出 `apilogue-cli 0.1.0`；`list` 列出 2 个集合 / 3 个请求 / CI 环境；运行「CI 示例」集合：第一条请求 Pre-request 设置 `token` 后通过断言，第二条断言失败，stdout 打印进度与「总计 2 · 通过 1 · 失败 1 · 断言 1/2」，退出码 1，JSON 报告 `failed=1`，JUnit 含 `<failure>`；运行「全部通过」集合并传 `items.csv`（`alpha` / `beta` 两行）：迭代 2 次均通过，退出码 0，JSON 报告 `iterations=2` 且 URL 展开为 `/item/alpha`、`/item/beta`；不存在的集合退出码 2 且 stderr 列出可用集合。

## 静态原型包含的页面

| # | 界面 | 主题（设计稿） | 需求覆盖 |
|---|---|---|---|
| 01 | 请求工作区 | 深色 | 集合树、多标签、请求构建、响应查看、测试结果、WebDAV 状态 |
| 02 | 环境与变量 | 亮色 | 环境管理、Secret 掩码、作用域解析、变量预览、变量引用 |
| 03 | WebDAV 同步设置 | 深色 | 连接配置、同步范围/冲突策略、远端目录布局、状态与日志 |
| 04 | 集合运行器与测试 | 深色 | 真实集合运行：集合选择 / 迭代 / 开始停止、实时队列与进度、结果明细与断言失败原因、Console |
| 05 | 导入与迁移 | 亮色 | Postman Collection v2.0 / v2.1 真实读取、解析预览、兼容性报告与集合/变量/脚本导入 |
| 06 | 在线更新弹窗 | 深色 | 版本说明、签名校验、下载进度、默认检查提示 |
| WebSocket 调试 | 深色 | 连接表单、消息记录、发送区、连接设置与已保存请求（PRO-04 / PRO-09） |
| 07 | 外观与语言 | 深色 | 主题卡片、实时预览、显示与语言、主题 Token、后续主题计划 |

全部界面支持 5 套内置主题（`deep` 深邃午夜、`daylight` 晨光白、`high_contrast` 高对比度、`warm` 暖色护眼、`oled` OLED 纯黑）与「跟随系统」外观模式（见 `docs/design/DESIGN.md` §3.5）。

### 主题管理与跟随系统外观（M18）

- **主题资源**：`crates/apilogue-app/themes/<id>.json` 声明 `id`、`name`（zh-CN / en-US）、`mode`（dark / light）、全部语义 `tokens` 与 `syntax` 高亮色；`build.rs` 自动嵌入注册表，新增主题只需新增 JSON 文件。
- **主题模式**：`ThemeMode::{Dark, Light, HighContrast, Warm, Oled}`，`ThemeMode::ALL` 列出内置 5 套，`id()` / `from_id()` 往返，未知 id 回退 `midnight`；`is_dark()` 由资源 `mode` 决定。
- **跟随系统（THM-07）**：`AppStateData.follow_system_theme: bool`（默认 false）；`system_theme_from_window(window)` 按 `WindowAppearance` 在深浅色间选择；`cx.observe_window_appearance` 在跟随模式下实时切换主题并重绘；`set_follow_system_theme` 持久化；`APILOGUE_THEME=system` 可直达该模式。
- **外观页（THM-05）**：主题卡以 `ThemeMode::ALL` 渲染 5 张主题卡（`theme-dark / theme-light / theme-high-contrast / theme-warm / theme-oled`，各自缩略预览与真实名称 / 明暗标签 / 选中对勾）与「跟随系统」卡（`theme-auto`，激活时显示「当前系统：{主题名}」）；右侧卡片展示当前主题 Token 色板、语法高亮、主题架构、内置主题清单与对比度基线。
- **对比度基线（THM-10）**：`theme::tests::builtin_theme_registry_covers_all_modes_and_contrast_baseline` 校验 5 套主题主文本与背景对比度 ≥ 4.5:1、名称非空、`from_id` 往返与未知回退。
- **数据包 / 同步**：数据包与 WebDAV 快照保存主题 id；覆盖导入时重置为明确主题（`follow_system_theme=false`）。

### 自定义主题导入 / 导出（THM-12）

- **主题文件格式**：`.apilogue-theme.json`（`format: "apilogue-theme"`、`schema_version: 1`、`id`、`name_zh` / `name_en`、`mode: dark|light`、45 个 `tokens`、5 个 `syntax` 颜色、`checksum`）；`checksum` 为 JSON 载荷（清空 `checksum` 后、`BTreeMap` 稳定键序）的 SHA-256 小写十六进制。文件上限 256 KB。
- **导入校验（`theme.rs`）**：`parse_theme_file` 校验 JSON、`format`、`schema_version`（缺失 / 0 / 超过当前版本 v1 给中文升级提示）、`checksum` 存在且匹配（失败提示文件与实际前 12 位）、`id`（小写字母 / 数字 / `_` / `-`，≤48 字符，禁止与内置主题及别名 / `system` 冲突）、`mode`（`dark` / `light`）、`name_zh` 非空（`name_en` 空时回退）、全部 Token / 语法颜色为 `#RRGGBB` 或 `#RRGGBBAA`。`custom_theme_data_from_file` 转为 `CustomThemeData`，`tokens_from_custom` 解析回 `Tokens`。
- **本地存储（`apilogue-storage`）**：`AppStateData.custom_themes: Vec<CustomThemeData>`（`#[serde(default)]`，仅本机 `state.json`，不进入 `.apilogue` 数据包 / WebDAV / Git 镜像）；`theme` 字段可保存自定义主题 id。App 字段 `active_custom_theme` / `custom_themes` / `theme_feedback` / `pending_theme_import`；`current_tokens()` / `current_theme_name()` / `current_theme_mode_label()` / `current_theme_is_dark()` / `current_theme_id()` 统一决定全界面 Token，启动时恢复自定义主题、`APILOGUE_THEME` 仍强制内置；`toggle_theme` 与命令面板切主题基于当前自定义主题明暗判断。
- **导入 / 覆盖 / 导出 / 删除**：外观页主题卡工具栏新增 `theme-import-open`「导入主题」（`open_theme_import`，文件选择框 → 校验 → 直接应用并持久化；同名自定义主题已存在时弹出统一确认弹窗 `ConfirmAction::OverwriteCustomTheme`，确认后原地覆盖，取消清除待导入文件）与 `theme-export-current`「导出当前主题」（`export_current_theme` → `export_theme_file`，`prompt_for_new_path` 默认文件名 `{id}.apilogue-theme.json`，写入带 schema 与校验和的格式化 JSON 并反馈）；自定义主题区列出已导入卡片（`theme-custom-{id}`，点击 `activate_custom_theme` 应用；`theme-custom-export-{id}` 导出；`theme-custom-delete-{id}` → 确认弹窗 `ConfirmAction::DeleteCustomTheme`，删除当前激活主题时恢复 `midnight` 默认深色并移除；空态引导与 `theme_feedback` 绿 / 红反馈条）。右侧 Token 色板按实际 Token 动态计算 hex，标题与实时预览显示当前主题名称 / 模式；「内置主题与扩展」将自定义主题导入 / 导出标记为「已支持」。
- **测试**：theme `theme_file_roundtrip_and_checksum_validation`（5 套内置导出 → 改自定义 id 重注册校验和往返 → `CustomThemeData` → `Tokens` 相等、重新导出一致、自定义主题修改主色）、`theme_file_rejects_tampering_future_schema_and_bad_payloads`（篡改载荷校验和失败、缺少校验和、未来 schema、保留内置 id、非法 mode / 颜色 / 缺失 Token / 非法 JSON / 过大 / 非法 id / 空名称）与 THM-14 `theme_template_file_is_valid_and_editable`（模板合法 / 解析往返 / 修改后重算校验和可导入）；storage `custom_themes_default_empty_and_roundtrip_locally`（默认空、保存加载往返、旧状态缺字段兼容）。
- **实机验证**：外观页初始显示工具栏、空自定义区与「自定义主题导入 / 导出 · 已支持」；导入 `ocean.apilogue-theme.json`（id `ocean_breeze`、主色 `#38BDF8`）后整体主题切换为暖色基底 + 蓝色主色，Toast「已导入自定义主题「海风」」、底部绿色反馈含 schema v1 与 SHA-256 校验通过；导入被篡改的 `tampered.apilogue-theme.json` 显示红色反馈与 Error Toast（校验和前后 12 位），本地主题不变；导入同 id 的 `ocean-v2.apilogue-theme.json` 弹出「覆盖自定义主题？」确认弹窗，点击覆盖后主题名变为「海风·午夜」主色 `#A78BFA` 且自定义主题数仍为 1；「导出当前主题」写出 `exported-ocean.apilogue-theme.json`（45 tokens / 5 syntax，Node 重算 SHA-256 与文件中 checksum 一致）；重启后仍以自定义主题启动；点击卡片「删除」弹出确认弹窗，确认后 `state.json.theme=midnight`、`custom_themes=[]` 并恢复正常深色主题。
- **限制**：自定义主题不支持外部主题包签名验证（仅 SHA-256 完整性校验，用于发现损坏 / 误改）；导入后仅本机保存，不同步到 WebDAV / 数据包；自定义主题卡片固定宽度，数量较多时在卡片内换行滚动由外层页面承担；不提供可视化 Token 编辑器（通过修改主题文件后重新导入）。

### 主题开发模板与文档（THM-14）

- **主题开发指南**：新增 `docs/THEMES.md`（中文），系统说明 `.apilogue-theme.json` 文件结构与字段约束、全部 45 个语义 Token 与 5 个语法色按用途分组表格、SHA-256 校验和计算顺序与可直接运行的 Node.js 重算脚本、导入 / 覆盖 / 删除 / 回退流程、常见错误信息对照表、安全与可访问性建议（THM-13 / THM-10，说明校验和并非签名、对比度基线、不可执行脚本、256 KB 上限）、内置主题位置与测试方式。
- **模板文件**：新增 `docs/themes/theme-template.apilogue-theme.json`（基于默认 `midnight` Token，`id = my_theme`、`name_zh = 我的主题`、`name_en = My Theme`、`mode = dark`，含有效 SHA-256 校验和 `bda98639…a2dc`），可直接导入或复制后修改颜色并重算校验和。
- **应用内生成模板**：`theme::theme_template_file()` 基于 `midnight` 构造带正确校验和的 `my_theme` 模板；App `export_theme_template(window, cx)` 通过 `prompt_for_new_path` 默认文件名 `apilogue-theme-template.apilogue-theme.json` 导出，写入主题反馈「已导出主题开发模板到 …（id: my_theme · schema v1 · SHA-256 校验和已写入；修改后请参考 docs/THEMES.md 重新计算校验和再导入）」、Toast「已导出主题开发模板」并记录 DATA-07 诊断日志（target `theme`）；外观页主题工具栏新增 `theme-export-template`「主题模板」按钮（Code 图标，位于导入主题 / 导出当前主题之后）。导出模板与仓库模板文件字节一致、可被 `parse_theme_file` 正常导入。
- **测试**：theme `theme_template_file_is_valid_and_editable`（模板 id / 名称 / mode / 45 tokens / 5 syntax、序列化后可通过 `parse_theme_file` 校验、修改 id 与 `accent` 为 `#22D3EE` 并重算校验和后仍可导入且解析为主色）；文档与模板文件均随仓库发布。
- **实机验证**（`APILOGUE_START=appearance`，临时数据目录）：外观页工具栏显示「导入主题 / 导出当前主题 / 主题模板」；点击「主题模板」另存为 `exported-template.apilogue-theme.json`，解析得到 `id=my_theme / name=我的主题 / mode=dark / checksum=bda9863905ce4d7d18fbf8b750874629bd711b10d1ea78e90258ac3c8823a2dc`，Node 对 `{..., checksum: ""}` 重算 SHA-256 一致；随后通过「导入主题」重新选择该模板，Toast「已导入自定义主题「我的主题」」，自定义主题区出现「我的主题（自定义 · 深色）」卡片且 `state.json.theme=my_theme`、`custom_themes` 1 项。
- **限制**：模板仅提供静态 Token / 架构说明与文档，不包含交互式 Token 编辑器或实时对比度检查；不提供热重载（需重新导入主题文件）；校验和仍需手动重算（文档提供 Node 脚本）。

## 工程结构

```
apilogue/
├─ crates/apilogue-core/        # 无 UI / 无网络的核心层
│  └─ src/{lib,model,template,query,curl,postman,postman_env,openapi,runner_data,dotenv}.rs # 请求模型、{{变量}}/动态变量替换、Query 解析/构造、cURL 解析/导出、Postman v2.1 解析与导出（含集合级脚本/授权/变量）、Postman Environment 导入导出、OpenAPI 3.x / Swagger 2.0（YAML/JSON）解析（openapi.rs，serde_yaml）、CSV/JSON 运行数据文件解析、.env 解析导出、multipart/urlencoded/binary 请求体构建、请求准备与校验、演示数据（78 个单测；CSV/JSON 运行数据文件支持 UTF-8 / GBK）
├─ crates/apilogue-http/        # HTTP 传输层（reqwest blocking）
│  └─ src/lib.rs                # 发送、超时、逐跳重定向与 RedirectHop / 重定向安全提示、代理解析（自定义/HTTP(S)_PROXY/ALL_PROXY/NO_PROXY/代理 Basic 认证）、响应头/首字节/下载耗时/大小测量、手动解压 gzip/deflate/br/zstd 与 20 MB 上限、压缩前后字节统计/失败回退、手动字符集重解码、二进制检测、错误分类、charset 解码、自定义 CA / 客户端证书（PKCS#12 / PEM）、响应解析
├─ crates/apilogue-mock/        # 本地 Mock Server 核心（MOCK-02/03/07/08）
│  └─ src/lib.rs + tests/       # 127.0.0.1 HTTP/HTTPS 服务、路由匹配 (:param / *)、模板渲染与动态变量、CORS、延迟、请求日志、端口占用自动切换（7 个集成测试）
├─ crates/apilogue-cli/         # CLI Runner（AUTO-01 / AUTO-02）
│  └─ src/main.rs + tests/      # run / list / --help / --version、环境与数据文件、脚本继承、重试、JSON / JUnit 报告与退出码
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
│  ├─ apilogue-update/           # 在线更新核心：清单 / SemVer / SHA-256 / Ed25519 / 流式下载
│  ├─ apilogue-websocket/        # WebSocket 客户端：RFC 6455 握手 / 掩码帧 / 分片 / Ping-Pong / CONNECT 代理
│  ├─ apilogue-sse/              # SSE 客户端：text/event-stream 解析 / chunked 流式读取 / Last-Event-ID
│     ├─ screens/               # 7 个页面 + 共用设置侧栏 + about.rs（关于页：构建信息 / 更新源与自动检查 / 开源许可）
│     └─ (app.rs 内含授权注入 / Headers 解析 / 集合种子数据 / cURL 辅助 / 运行报告 / 历史辅助 / .env 合并 / 脚本层级拼接 / 文件夹链与导入路径 / 集合导出映射 / 文件名清洗 / 数据包摘要 / 全局搜索排序与脱敏 / 运行器 HTML 与 JUnit 报告 / 运行器间隔解析 / 原始 Headers、HTML 安全预览与 Hex dump 、响应搜索辅助、响应视图设置归一化与侧栏宽度钳制、草稿恢复、收藏排序、集合树筛选、回收站恢复、全局搜索选中索引循环、请求/响应快照构建与大响应裁剪、响应 JSON 字段级对比、JSONPath 路径构造与特殊 key 转义、跨集合查找匹配与字面量替换 / 大小写处理、正则查找替换（捕获组 / 无效正则 / 零长度忽略）、工作区快捷键映射、Pretty JSON 折叠隐藏行计算、XML/HTML 格式化与元素折叠、大响应分页窗口与原始行号映射、Toast 通知延迟映射、Path Variables 模板解析与编码替换、Cookie Jar 匹配 / 手动 Cookie 头合并、Set-Cookie 捕获与表单域名校验、代码片段请求构建（变量 / 路径变量 / 授权 / 请求体解析）、脚本 Cookie Jar 选项与运行器预脚本 Cookie 联动、脚本代码片段合并、请求描述草稿恢复、变量循环引用警告、环境 / 全局变量快速查看器变量计数与 Secret 掩码、环境批量编辑文本解析与合并（元数据 / Secret 掩码保留）、未使用变量扫描与传递依赖展开、变量补全触发检测与过滤、作用域优先级解析与覆盖来源、最终请求预览文本格式化、脚本超时 / 内存解析与 Runner 脚本错误识别、Runner 流程控制解析（线性推进 / 名称或 id 跳转 / 停止 / 未知目标）与跳过结果报告、RUN-04 运行选项（保存响应截断与 JSON/HTML/JUnit 报告输出、环境/全局/集合变量基线恢复）、Postman 集合脚本兼容性收集（集合级 + 请求级 Pre-request / Tests、未兼容模块与 API 警告）、运行器重试解析与 should_retry 判定、敏感 URL 脱敏与 cURL/集合凭据提醒检测、Runner local 变量隔离（模板替换与 Tests 读取、不写入环境变量）、关于页更新通道往返与构建元数据常量、诊断报告构建（含与不含崩溃日志）、智能粘贴请求构建（cURL / HTTP 报文 / URL）、导出脱敏（集合 Auth / 敏感 Headers / 敏感 Query / 变量掩码与模板保留、Postman Environment 与 .env 文本构建）、WebDAV 已打开标签差异检测（远端更新 / 删除、活动标签排除、名称预览）、WebDAV 首次同步向导触发条件与合并策略等 81 个单元测试；core 103 + http 20 含请求网络设置传递、最大重定向限制、重定向安全提示/危险协议拒绝与代理自动配置解析)
├─ scripts/shot.ps1             # 启动指定界面并抓图（Windows）
└─ docs/                        # 需求、设计规范、设计稿源文件与导出图
```

## 当前范围说明

- 已实现：7 个页面的静态布局与视觉、页面导航、深/亮主题实时切换（含持久化）、更新弹窗开关；**集合树与多标签页**（示例集合、集合/请求/嵌套文件夹增删改、展开折叠、**拖拽排序与跨文件夹/集合同步移动**、**集合/文件夹/请求右键菜单（含收藏置顶）**、**集合 / 文件夹 / 请求收藏置顶与星标**、**集合树快速筛选（名称 / 方法 / URL）**、标签打开/切换/关闭、**未保存保护（保存 / 不保存 / 取消弹窗）与自动草稿恢复**、**未保存标签圆点与标签溢出菜单**、**删除请求 / 文件夹 / 集合时移入回收站（可恢复、永久删除、清空，持久化并加密凭据）**、**集合 / 文件夹折叠状态、侧栏宽度拖拽（260–420px）与侧栏标签持久化到 `layout.json`**、每个请求独立配置、集合/文件夹/标签持久化）；**主工作区真实请求链路**（URL / Path Variables 路径变量与 Query Params 表格 / Headers / 请求体类型（无 / raw / form-data 文本与文件 / x-www-form-urlencoded / binary 文件）/ 授权 / 请求设置编辑、方法切换、变量替换与未定义变量警告、发送/加载/成功/错误状态、真实响应头/耗时/大小/版本、charset 解码、响应 Body/Headers/Cookies 与 Pretty/Raw 切换、复制响应体、JSON 高亮与滚动）；**环境与变量管理**（多环境新建 / 复制 / 重命名 / 删除 / 切换、全局变量编辑、变量增删改、启用/Secret、掩码切换、实时预览与引用统计、**顶部环境快速切换器与当前变量值查看器（ENV-09：环境列表实时切换、启用/总数、Secret 默认掩码与本次显示切换、管理环境入口）**、**全局变量快速查看与独立编辑入口（ENV-13：环境变量 / 全局变量作用域标签、全局变量计数与列表、编辑全局变量直达全局作用域）**、**未使用变量检测与批量清理（ENV-14：全集合请求/脚本/生效授权扫描、变量值传递依赖、行内「未使用」标记、清理确认与反馈）**、**变量表文本批量编辑（ENV-03：`KEY=VALUE` 行解析、元数据保留、Secret 掩码保留、行号错误提示）**、**请求变量高亮与悬停查看（ENV-07 / ENV-16：URL 栏下变量提示条、已定义/未定义/Secret 胶囊、悬停来源与当前值、切换环境即时刷新）**、**变量自动补全（ENV-06：输入 `{{` 弹出作用域变量与动态变量列表，↑↓ / Enter / 点击插入，Esc / 点击外部关闭）**、**作用域解析预览（ENV-11：输入变量名查看最终命中的 Environment / Collection / Global / Dynamic 作用域、当前值与覆盖来源）**、**最终请求预览（REQ-21：变量 / 路径变量 / 授权 / Cookie Jar 应用后的 URL、Headers、Body 与警告，不发送请求，可复制预览）**、**请求设置扩展（REQ-16：最大重定向 1–50、TLS 证书校验开关、HTTP 代理、HTTP 版本自动/1.1/2）**、**脚本运行约束（SCR-16：全局启用开关、可配单脚本超时 50–600000 ms、QuickJS 内存上限 0–4096 MB、Runner 脚本错误停止策略）**、`.env` 与 Postman Environment 导入导出、`{{$guid}}` 等动态变量，驱动请求变量解析）；**cURL 导入 / 导出与请求复制**（弹窗粘贴解析、复制为 cURL、复制请求副本）；**代码片段生成（REQ-20）**（工具栏「生成代码」弹窗，Rust reqwest / JS fetch·axios / Python requests / Go net/http / Java OkHttp 六种代码片段；解析变量、路径变量、Headers 模板与授权，支持 raw / form-data 文件 / urlencoded / binary 请求体与超时 / 重定向设置，警告未定义变量，一键复制代码并 Toast 反馈）；**Postman Collection v2.0 / v2.1 与 OpenAPI 3.x / Swagger 2.0 导入**（来源标签切换、文件读取与预览、兼容性报告、请求体/认证/参数变量/集合变量/脚本映射、新集合与集合变量/授权写入；OpenAPI 支持 YAML/JSON、servers→`base_url`、tags→文件夹、`$ref`/allOf/oneOf、JSON/form-data/urlencoded 请求体、状态码测试生成与 Bearer / Basic / API Key 安全方案映射）；**Postman Collection 导出**（本地集合导出为标准 v2.1 JSON，导入迁移页点击下载）；**配置数据包 `.apilogue`**（全量备份导出：默认剔除凭据与 Secret、可选历史与明文凭据；导入前校验与预览，支持合并 / 覆盖 / 另存为副本，覆盖含主题与 WebDAV 配置）；**脚本执行与断言**（`apilogue-script` QuickJS 沙箱：Pre-request 变量改写与中止、Tests 断言、Console、`pm.sendRequest` 回调/Promise、**`pm.sendRequest` 复用 Cookie Jar 与超时配置（SCR-19）**、`pm.cookies` 读取响应 Cookie（SCR-09）、异步 await/定时器、`require()` 内置 crypto-js/lodash/moment/uuid 与 `btoa/atob`、Postman 旧语法 `postman.*`/`tests[]`/`responseBody`、集合 → 文件夹链 → 请求脚本继承与集合/文件夹脚本弹窗、5s 超时、响应「测试」标签与底部测试条）；**脚本代码片段库（SCR-11）**（Script 标签右侧 11 个 Pre-request / Tests 片段一键插入对应编辑器，空行分隔、自动聚焦、标记未保存写入草稿并显示最近插入提示）；**请求体格式化与压缩（REQ-27 / REQ-07）**（工具栏「格式化」自动识别 JSON / XML 并保留键序与词法，JSON「压缩」显示字符数变化；语法错误不改原文，在编辑区反馈条与 Toast 中显示第 X 行第 Y 列及原因）；**请求编辑器撤销 / 重做与 Tab 缩进（REQ-27）**：请求工具栏新增 `撤销`（`req-undo`，`Ic::Undo`）与 `重做`（`req-redo`，`Ic::Redo`）图标按钮（悬停提示 `Ctrl+Z` / `Ctrl+Y · Ctrl+Shift+Z`），由 `EditorField` 跟踪当前 / 最近聚焦的 URL、Headers、Body、Pre-request、Tests、描述、GraphQL Query / Variables 编辑器，点击按钮会重新聚焦最近编辑器并向窗口派发原生 `Undo` / `Redo` 动作（无历史时 Info Toast 提示先输入）；多行编辑器内 `Tab` 插入 2 空格（`EDITOR_TAB_WIDTH`），选中多行时每行行首插入 2 空格并保持选区覆盖原文本（选区恰好结束于下一行行首或被选中的尾随换行不会误缩进下一行），`Shift+Tab` 删除每个受影响行首最多 2 个空格或 1 个制表符并按删除量调整光标 / 选区（无前导空白时原样返回）；纯函数 `apply_tab_indent(text, range, outdent, width)` 处理 UTF-8 字符边界与多字节偏移；`Ctrl+Z` / `Ctrl+Y` 与新增的 `Ctrl+Shift+Z`（`Redo`，`Input` 上下文）由 GPUI 输入引擎原生作用于当前聚焦输入框并记录撤销历史；Tab 拦截只在请求编辑器多行输入聚焦时生效，其它焦点位置仍可用于焦点切换。实现位于 `app.rs`（`EditorField`、`EDITOR_TAB_WIDTH`、`apply_tab_indent`、`set_editor_focused` / `set_editor_blurred`、`undo_request_editor` / `redo_request_editor`、`indent_focused_editor`、根 `on_key_down` Tab 分支）、`screens/workspace.rs`（工具栏按钮与 `TextTip`）、`icons.rs` / `icons.js`（`Undo` / `Redo` SVG）、`main.rs`（`ctrl-shift-z` 重做绑定）；测试 `editor_tab_indent_inserts_indents_selection_and_outdents_lines`；实机验证（`APILOGUE_START=workspace` 预置 raw 请求）：Body 内 `Ctrl+Home` 后 `Tab` 插入 2 空格，`Enter` + `Tab` + 输入 `x` 得到两行缩进文本；点击工具栏撤销回退输入、点击重做恢复；`Ctrl+A` 后 `Shift+Tab` 两行同时取消缩进，`Ctrl+Z` 撤销、`Ctrl+Y` 与 `Ctrl+Shift+Z` 均重做成功；**请求描述（REQ-17）**（「描述」标签左右分栏 Markdown 编辑器与实时预览，支持标题 / 列表 / 引用 / 围栏代码块 / 分隔线 / 粗体 / 斜体 / 行内代码 / 链接，描述随请求、草稿、历史、数据包与 WebDAV 同步）；**集合运行器**（集合选择、1–50 次迭代或 CSV/JSON 数据文件每行一次迭代（UTF-8 / GBK / GB18030）、`pm.iterationData` 与 `{{列名}}`、请求间隔 0–60000 ms、开始 / 暂停 / 继续 / 停止、上次集合 / 迭代 / 数据文件 / 间隔配置持久化、实时队列与进度、结果明细、断言统计、Console、脚本变量改写持久化、导出 JSON / HTML / JUnit XML 报告）；**WebDAV 同步核心**（连接配置、连接测试、上传 / 下载 / 双向同步、manifest + SHA-256 校验、状态与日志、集合同步）；**请求历史**（请求快照记录 / 搜索 / 完整恢复 / 另存为请求 / 单条删除 / 清空）、**全局搜索与命令面板**（标题栏点击 / Ctrl+K，搜索请求 / 文件夹路径 / URL / 方法 / 环境 / 变量名 / 内置命令，↑↓ 选择 / Enter 打开选中项 / Esc 关闭并自动滚动，Secret 值不参与搜索，结果序号 / 总数展示）、**响应增强**（Body 搜索过滤、保存响应体到文件、Body Preview 安全预览 HTML / 图片 / 文本、Hex 十六进制视图、Headers 列表 / 原始视图与复制原始响应头、重定向历史、Header / Body / 总计大小分解与首字节 / 下载耗时、流式读取 20 MB 解压上限、手动解压 gzip/deflate/br/zstd 与压缩前后大小、手动切换解码字符集（自动 / UTF-8 / GBK / GB18030 / Big5 / Shift_JIS / Latin-1）、解码失败回退提示与二进制响应检测）、**请求 / 响应快照（RES-16）**（响应工具栏相机图标保存当前请求与响应快照，快照弹窗分栏查看请求/响应详情、切换/删除/清空，快照持久化到 `state.json` 并加密请求凭据）、**响应对比（RES-20）**（对比当前响应与快照或两个快照，JSON 字段级新增/删除/修改 diff 与 JSONPath 路径、摘要计数、左右源切换/交换，非 JSON 回退文本行对比）、**JSONPath / 字段提取（RES-21）**（Pretty JSON 响应行右键弹出字段提取菜单，一键复制 JSONPath、字段值或格式化片段，底部状态条提示复制结果）、**Pretty JSON 折叠（RES-02）**（非空对象 / 数组起始行 gutter 折叠箭头，按 JSONPath 折叠隐藏子行并显示 `… N 行` 提示，嵌套折叠独立保留，搜索时临时展开、清空恢复，新请求清空，工具栏「全部折叠 / 全部展开」批量操作）、**XML / HTML Pretty 格式化与折叠（RES-02）**（标签缩进与语法高亮、处理指令 / 注释 / CDATA / DOCTYPE、HTML void 元素与 script / style 原文保护，元素起始标签 gutter 折叠与 `… N 行` 提示）、**大响应分页预览（RES-11）**（Body / Raw 每页 400 行，保留原始行号，上一页 / 下一页与页码范围栏，折叠后按可见行重新分页，搜索命中自动切换页并滚动定位；最多索引 20,000 行）、**跨集合查找与替换（COL-14）**（`Ctrl+Shift+F` 或命令面板打开弹窗，按集合 / 文件夹 / 请求名称、URL、Headers、Body、脚本与变量实时预览匹配，支持区分大小写、`.* 正则` 模式与 `$1` / `${name}` 捕获组替换、非法正则提示与 Toast 反馈，并刷新编辑器与本地配置）、**自动 Cookie Jar 与 Cookie 管理器（REQ-15）**（响应 Set-Cookie 与重定向各跳自动捕获、按域名 / 路径 / Secure / 过期匹配合并 Cookie 请求头、会话 Cookie 仅内存 / 持久 Cookie 加密写入 `state.json`、手动 Cookie 头同名优先、Cookie 管理器列表 / 筛选 / 显示隐藏值 / 添加编辑删除 / 清除会话 / 清空全部确认 / 自动开关，单次发送与集合运行器共用）、**工作区快捷键（UX-05）**（`Ctrl+Enter` 发送、`Ctrl+S` 保存并清草稿、`Ctrl+N` 新建请求；弹窗 / 浮层打开时屏蔽；状态栏显示快捷键提示）、**统一二次确认弹窗（UX-11）**（删除请求 / 文件夹 / 集合、删除环境、永久删除 / 清空回收站、删除 / 清空快照、清空历史前统一确认，Esc / 遮罩 / 取消可退出）、**统一 Toast 通知（UX-11）**（右上角成功 / 信息 / 错误 Toast，点击关闭，成功 / 信息 2.8s、错误 5s 自动消失，最多 4 条，覆盖保存 / 复制 / 收藏 / 查找替换 / 快照 / 导出 / 删除确认等反馈）、**响应视图设置**（自动换行 / 字号 11–14px / Pretty 缩进 2 或 4 空格，持久化到 `state.json`）、**请求 / 响应上下或左右分栏切换与可拖拽分隔条**、**工作区布局持久化（折叠状态 / 侧栏宽度拖拽 260–420px / 侧栏标签写入 `layout.json`，不干扰未保存草稿）**、**回收站（软删除请求 / 文件夹 / 集合，支持恢复、永久删除与清空，随 `state.json` 持久化）**、**凭据静态加密**（WebDAV 密码 / Auth 凭据 / Secret 变量在 `state.json` 中以 Windows DPAPI（其他平台 AES-256-GCM）加密为 `enc:v1:` 密文，加载时透明解密，旧明文自动迁移）与**本地持久化**（原子写入、损坏回退）。
- 尚未实现（后续迭代）：`require()` 兼容模块的剩余部分（CryptoJS.AES / TripleDES 与更多 npm 模块）、真实浏览器级 HTML 渲染 / PDF 预览、主密码保护与系统 keyring 多平台适配（当前凭据加密已接入 Windows DPAPI / AES-256-GCM）、外部 `$ref`、XML / HTML 完整标准解析（当前为轻量词法格式化，省略闭合标签的 HTML 缩进较保守）、cURL / Postman 导出保留 `:name` 路径占位符原文（不嵌入已填路径变量值）、在线更新的静默自替换 / 回滚 / 差分与灰度发布（已实现清单检查、跳过版本、后台下载、SHA-256 + Ed25519 校验与安装包启动）、WebSocket 扩展压缩 / SOCKS 代理 / 客户端证书与集合树集成（已实现 PRO-04 与大部分 PRO-09）、SSE 压缩扩展（已实现 PRO-05 与 PRO-12，含客户端证书 / SOCKS / 持久化事件历史 / 暂停 / 搜索高亮 / 自动滚动）、GraphQL 从远端 HTTP 自动下载 SDL、SDL 指令参数校验（已实现 REQ-11 与大部分 PRO-07 / PRO-11，含本地 SDL 文件加载、WebSocket `graphql-transport-ws` / `graphql-ws` 订阅与自动重连 / 重订阅）、真正中断阻塞网络 I/O 的请求取消与跨标签页共享请求进度（当前取消为逻辑取消，忽略后台返回结果）、配置数据包签名（当前仅 SHA-256 完整性校验，不提供来源签名）等。
- 主题系统已按 M18 资源化：`crates/apilogue-app/themes/<id>.json` 提供 Token 与语法配色，由 `build.rs` 自动嵌入注册表；新增主题只需添加 JSON 文件（并在设置页加入对应入口/卡片）。
