# AGENTS.md

## 仓库现状

- 处于**静态 UI 原型 + 集合与多标签页 + 环境 CRUD + cURL 导入导出 + 请求体类型（raw/form-data/urlencoded/binary） + 核心请求链路 + 本地持久化**阶段：`docs/` 是需求与设计稿；代码有 5 个 crate：
  - `crates/apilogue-app`：Rust + GPUI 的 7 个页面（`screens/*.rs` 对应设计稿 01–07）；`app.rs` 内含授权注入 / Headers 解析 / 集合种子数据 / cURL 辅助等 10 个单元测试；
  - `crates/apilogue-core`：无 UI/无网络 —— 请求模型、`{{变量}}` 替换、Query 解析/构造、cURL 解析/导出（`curl.rs`）、multipart/urlencoded/binary 请求体构建、请求准备/校验、演示数据（33 个单测）；
  - `crates/apilogue-http`：reqwest blocking 传输 —— 发送、超时、重定向开关、错误分类、charset 解码（9 个单测）；
  - `crates/apilogue-storage`：本地 `state.json` 持久化 —— 原子写入、损坏回退、历史上限、环境/变量/授权/WebDAV 配置/集合与请求数据结构（7 个单测）；
  - `crates/apilogue-sync`：WebDAV 同步核心 —— PROPFIND/MKCOL/PUT/GET、manifest + SHA-256、上传/下载/双向同步（8 个单测，内置进程内 Mock WebDAV 服务器）。
- `docs/FEATURES.md` §5 里的 `apilogue-script / updater / cli` 仍未创建。
- 可交互范围：页面导航、深/浅主题切换（持久化）、更新弹窗开关；**主工作区**（01）：
  - **集合树与多标签页**：首次启动 / 旧状态升级时用 `default_collections()` 生成 3 个示例集合（用户服务 4 / 订单服务 3 / 认证接口 2，共 9 个请求），并把旧版工作区编辑内容迁移进「创建用户」；默认打开 `req-users-create / req-users-list / req-users-detail` 三个标签。集合行可展开折叠（`collapsed_collections`，仅会话内）、`+` 新增请求、铅笔内联重命名、垃圾桶删除集合（同时关闭其已打开标签并切到相邻标签）；请求行可点击打开/切换标签、复制图标复制请求（`duplicate_request`，名称加「副本」插入原请求之后并打开）、铅笔内联重命名（Enter/失焦提交）、垃圾桶删除请求；侧栏标题终端图标打开「导入 cURL」弹窗、`+` 新建集合；标签栏 `+` 在当前激活请求所在集合新建请求并打开；标签 `×` 关闭（请求保留在集合）；标签栏右侧 `+` 与新标签为动态渲染。切换标签前自动 `persist` 保存当前请求并加载目标请求的完整配置（URL/参数/Headers/Body/授权/超时/重定向）；`dirty` 标志驱动面包屑「未保存/已保存」，面包屑显示「集合 / 请求」；`open_tabs / active_request / collections` 全部持久化；
  - **cURL 导入 / 导出**：工具栏「复制为 cURL」→ `app.curl_request_from_editor` 组装 `apilogue_core::CurlRequest`（Bearer 转为 Authorization 头、Basic 转 `-u`、API Key 按 Header/Query 位置导出、非 30000ms 超时导出 `--max-time`、`follow_redirects` 决定 `-L`；raw → `body`、form-data → `form_fields`（`-F name=value` / `-F name=@path`）、urlencoded → `urlencoded_fields`（`--data-urlencode`）、binary → `binary_path`（`--data-binary '@path'`））→ `apilogue_core::export_curl` 写入剪贴板并置 `curl_copied`（编辑或切换请求时重置）。侧栏终端图标 → `open_curl_import` 打开模态框（`workspace::curl_import_modal`，`Textarea` 绑定 `curl_input`）；`submit_curl_import` 调 `apilogue_core::parse_curl`，建立新 `RequestData`（`-F` → `body_mode=form_data` + `form_fields`；`--data-urlencode` → `urlencoded`；`--data-binary @path` → `binary` + `binary_path`；其余 raw/none；Basic `-u` 写入 `AuthData`，`-L` 缺失时 `follow_redirects=false`，`--max-time` 转毫秒，名称由 `curl_name_from_url` 取 URL 末段/主机名）追加到当前请求所在集合（无集合则建「导入的请求」）并 `open_request`；解析失败把中文错误写入 `curl_error` 显示在弹窗内；
  - URL 输入（可编辑、`{{变量}}`、未定义变量警告、回车发送）、方法按钮循环切换（`cycle_method`）；
  - 请求标签页：`参数`（Query Params 表格，启用/参数名/参数值可编辑、增删，与 URL 查询字符串双向实时同步，支持 `{{变量}}` 占位不转义）、`授权`（无授权 / Bearer Token / Basic Auth / API Key→Header 或 Query，字段支持 `{{变量}}`，发送时由 `apply_auth` 注入，手动 Authorization 不覆盖）、`Headers`（每行 `Name: Value`，`#` 注释，支持变量）、`Body`（顶部模式切换 `无 / raw / form-data / x-www-form-urlencoded / binary`：raw 多行 Textarea 自动识别 JSON/Text 并补 Content-Type；form-data 可编辑表格含启用勾选、文本/文件类型切换、字段名/值、系统文件选择、增删行，发送时自动生成 multipart boundary 与文件 part（Content-Type 按扩展名推断，缺失文件忽略并警告、读取失败报错）；urlencoded 同表格按文本键值 URL 编码发送；binary 单文件路径 + 系统文件选择，发送原始字节并按扩展名推断 Content-Type）、`设置`（超时毫秒输入、跟随 3xx 重定向开关；非法超时回退上次有效值并警告）、`脚本`（占位说明）；
  - 发送请求、Loading/成功/错误响应；响应标签 `Body`（Pretty/Raw 切换、JSON 高亮、滚动、截断提示）/`Headers`（列表）/`Cookies`（解析 Set-Cookie）；复制响应体到剪贴板；
  - 左侧「历史」：记录每次发送（方法/URL/状态/耗时/时间，最多 50 条）、点击恢复 URL+方法、清空；
  - 本地持久化：主题、方法、URL、Headers、Body、历史、环境/变量与当前激活环境、集合与请求、打开标签与当前激活请求、WebDAV 配置写入 `state.json`（`APILOGUE_DATA_DIR` → `%APPDATA%\Apilogue` → `$HOME/.apilogue`）。
- **环境与变量页（02）**：3 个内置环境（开发/预发布/生产，定义在 `app.rs::default_environments`）+ 全局变量（`default_globals`）；**环境 CRUD（ENV-01）**：侧栏环境标题 `+` → `add_environment`（新建空环境并切换），环境行铅笔内联重命名（`RenameTarget::Environment`）、复制图标 / 顶部「复制环境」→ `duplicate_environment`（含变量副本，名称加「副本」并切换）、垃圾桶 → `delete_environment`（仅剩 1 个环境时隐藏按钮；删除当前环境切到相邻环境）；环境列表随 `state.json` 与 WebDAV 同步；点击侧栏环境切换激活环境；点击「全局变量」进入全局编辑模式（`viewing_global`，标题显示「全局作用域」，作用域卡高亮 Global）；变量表可编辑 key/value/description（每行独立 `InputState` 实体）、勾选启用、点击类型切换 Secret、眼睛切换掩码显示（`reveal_secrets`）、删除、新增；实时预览与变量引用计数为真实计算结果；作用域 Global < Environment（只取启用变量）。工作区右上角环境选择器显示当前环境名并可跳转本页。
- **WebDAV 同步页（03）**：服务器地址 / 远程目录 / 用户名 / 密码输入（保存到本地 `state.json`，keyring 待接）；「测试连接」真实 PROPFIND；同步方向 双向/仅上传/仅下载（可点击切换）；「立即同步」按方向执行；「保存配置」写盘；状态卡（Idle/Busy/Ok/Error）与同步日志（最多 50 条，可清空）动态；下载成功会把远端快照应用到集合树/打开标签/当前请求/工作区输入/环境/全局变量/参数表。同步内容 = 集合与已保存请求 + 工作区请求配置 + 环境 + 全局变量；不含历史、主题、WebDAV 配置。标题栏 / 状态栏 / 侧栏底部 / 设置页的同步状态指示均由 `sync_status` 驱动（不再有静态“已同步 · 14:32”）。
- 其余页面与按钮仍是静态展示（Runner、导入、外观页显示/语言控件等未接真实逻辑）。

## 构建与运行

- 工具链：Rust stable **≥ 1.101**（`gpui-macros 0.3` 需要 `trim_prefix_suffix`，1.96 会 E0658）；Windows 需 MSVC BuildTools。
- 本机首次 `cargo fetch/build` 若访问 crates.io 超时，先设 `$env:CARGO_HTTP_PROXY='http://127.0.0.1:7890'`（系统代理端口）；依赖现已缓存。
- 命令：`cargo build -p apilogue-app`、`cargo run -p apilogue-app`（dev profile 为依赖开 `opt-level=3`，见根 `Cargo.toml`）；测试：`cargo test --workspace`（67 个单测：app 10 + core 33 + http 9 + storage 7 + sync 8，含本地 TCP mock server 的真实 HTTP 收发/超时/重定向开关/GBK 解码、Query 解析/构造、cURL 解析/导出往返、multipart/urlencoded/binary 请求体构建、授权注入、环境与集合序列化、原子写入与 Mock WebDAV 同步流程）。
- 演示真实发送：`APILOGUE_BASE_URL=http://127.0.0.1:<port>` 可覆盖内置环境变量 `{{base_url}}`（默认 `https://api.apilogue.dev` 是示例域名，直接发会连接失败——正常）。
- 数据目录：`APILOGUE_DATA_DIR` 可覆盖本地持久化目录（`scripts/shot.ps1` 已用独立临时目录保证截图确定）；默认 Windows 为 `%APPDATA%\Apilogue\state.json`。
- 默认值：URL `{{base_url}}/{{api_version}}/users`、Headers `Accept: application/json` + `X-Tenant-Id: {{tenant_id}}`、Body 为 `apilogue_core::DEFAULT_BODY_JSON`（均定义在 `app.rs` / `core`），发送时 Header 未填 Content-Type 则按 Body 自动补充。
- 视觉回归：`powershell -ExecutionPolicy Bypass -File scripts/shot.ps1 -Start <workspace|env|runner|import|webdav|appearance|update> -Theme <dark|light> -Out <png>`；它启动 exe 并用 `PrintWindow` 截图（必须先 `cargo build`）。
- 直达调试：`APILOGUE_START`、`APILOGUE_THEME` 环境变量可指定初始界面 / 主题（见 `app.rs::new`）。

## 代码结构与约定（crates/apilogue-app）

- `src/main.rs`：1568×968 无边框窗口（`appears_transparent: true`），初始化 `gpui_kit::init` + `AllAssets`。
- `src/app.rs`：`ApilogueApp` 状态（`view`、`theme`、`show_update`、`url_input: Entity<InputState>`、`headers_input/body_input: Entity<TextareaState>`、`method`、`request_tab/sidebar_tab/response_tab/body_mode`、`response: ResponseState::{Sample,Loading,Success,Error}`、`warnings`、`history`、`data_dir`、`copied`、`environments: Vec<EnvironmentData>`、`globals: Vec<VariableData>`、`active_environment`、`env_rows: Vec<EnvVarRow>`、`reveal_secrets`、`viewing_global`、`param_rows: Vec<ParamRow>`、授权状态 `auth_kind/auth_location` + `auth_token_input/auth_user_input/auth_pass_input/auth_key_name_input/auth_key_value_input`、`timeout_input/timeout_ms/follow_redirects`、WebDAV 配置输入 `webdav_url_input/webdav_dir_input/webdav_user_input/webdav_pass_input`、`sync_direction/sync_status/sync_logs`、集合与标签 `collections: Vec<CollectionData>` / `open_tabs: Vec<String>` / `active_request: Option<String>` / `collapsed_collections: Vec<String>` / `dirty: bool` / `rename_target: Option<RenameTarget::{Collection,Request,Environment}>` / `rename_input: Entity<InputState>`、cURL 导入 `show_curl_import/curl_input: Entity<TextareaState>/curl_error/curl_copied`、请求体 `request_body_kind: RequestBodyKind::{None,Raw,FormData,UrlEncoded,Binary}` / `form_rows: Vec<FormRow { enabled, is_file, key/value: Entity<InputState> }>` / `binary_path_input: Entity<InputState>`）；`View::Main(MainScreen::{Workspace,Environment,Runner,Import})` / `View::Settings(SettingsTab::{WebDav,Appearance})`；渲染标题栏、状态栏、弹窗层并分发 `screens::*::render`；`persist()` 原子写 `state.json`，`restore_history()`、`copy_response()` 也在此。
- 环境逻辑（均在 `app.rs`）：`EnvVarRow { enabled, secret, key/value/desc: Entity<InputState> }` 是当前激活环境的编辑源；`rebuild_env_rows(window,cx)` 在启动/切换环境/增删变量时重建实体并订阅 `Change`（notify 刷新预览/引用）与 `Blur`（persist）；`current_env_variables(cx)` 读取实体快照；`sync_viewed_scope` 按 `viewing_global` 写回 `globals` 或当前环境；`switch_environment/switch_to_globals/add_env_variable/delete_env_variable/toggle_env_variable_enabled/toggle_env_variable_secret/toggle_reveal_secrets`；`add_environment`（新建空环境并切换）、`duplicate_environment`（克隆变量列表、id `new_id("env")`、名称加「副本」、插在原环境后并切换）、`delete_environment`（`environments.len() <= 1` 直接返回；删除当前环境用 `next_tab_index` 选相邻环境并 `rebuild_env_rows`）；`active_variable_map(cx)` = 全局（启用）叠加当前环境启用变量；`send_request` 用它替代旧 `default_variables()`（`APILOGUE_BASE_URL` 仍可覆盖 `base_url`）。`screens/environment.rs` 的环境行由 `env_btn`（20px 图标按钮：铅笔/复制/垃圾桶，兄弟节点避免嵌套点击）与 `rename_inline_env`（绑定 `rename_input`）构成，侧栏底部 WebDAV 卡片按 `sync_status` 动态显示。
- 请求体类型（`apilogue-core` + `app.rs` + `screens/workspace.rs`）：
  - `Body` 枚举：`Raw { content_type, content }`、`FormData { fields: Vec<FormField> }`、`UrlEncoded { fields }`、`Binary { path, content_type }`；`FormField { name, value, is_file, enabled }`（`FormField::text/file` 构造）；`guess_content_type(path)` 按扩展名返回 MIME（json/xml/txt/html/js/csv/png/jpg/jpeg/gif/webp/svg/pdf/zip/gz/mp3/mp4/wasm，默认 `application/octet-stream`）。
  - `apilogue_core::prepare`：`FormData` → 解析字段名/值模板（未定义变量写 warnings），文本 part 与文件 part（`is_file` 时读取文件，空路径 warning 忽略，读取失败 `PrepareError::FileRead`），boundary 由 part 内容 FNV 哈希生成 `----ApilogueFormBoundary{hash}`，无 Content-Type 头时补 `multipart/form-data; boundary=…`；`UrlEncoded` → `url::form_urlencoded::Serializer` 编码 enabled 字段并补 `application/x-www-form-urlencoded`；`Binary` → 解析 path 模板，空路径 `PrepareError::EmptyFile { field: "binary" }`，读文件失败 `FileRead`，无 Content-Type 时用 `content_type` 或 `guess_content_type(path)`。`apilogue-http` 无需改动（仍是发送 PreparedRequest.body 字节 + headers）。
  - App：`current_form_fields(cx)` / `form_spec_fields(cx)` 读取 `form_rows` 实体；`rebuild_form_rows(fields, window, cx)` 重建行实体并订阅 `Change`（`mark_dirty` + notify）与 `Blur`（persist）；`set_request_body_kind`、`add_form_row(is_file, …)`、`delete_form_row`、`toggle_form_row_enabled`、`toggle_form_row_file`（均改内存字段后 rebuild + mark_dirty + persist）；`pick_binary_file` / `pick_form_file(index, …)` 用 `cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt })` → `rx.await` 得到 `Result<Result<Option<Vec<PathBuf>>>, Canceled>`（匹配 `Ok(Ok(Some(paths)))`）→ `cx.spawn_in` / `update_in` 里 `set_value(path)` + mark_dirty + persist。`resolve_body_kind(mode, body_text)` 把空 mode 的旧数据按 body_text 是否为空解析为 Raw/None。`load_request_into_editor` 设置 kind、binary_path_input 并 `rebuild_form_rows(&req.form_fields, …)`；`send_request` 按 `request_body_kind` 组装 `spec.body`（FormData/UrlEncoded 仅在存在启用且非空 key 字段时发送；Binary 总是构造以便空路径给出可读错误）。
  - `screens/workspace.rs::body_editor`：顶部模式 chips（`body-kind-none/raw/form/urlencoded/binary`），内容分支 `raw_body_editor` / `form_body_editor(app,t,cx,allow_files)`（共享 `form_row`：启用勾选、文本/文件类型切换、字段名/值 Input、文件行「选择」按钮、删除；footer「添加文本字段/添加文件字段/添加字段」）/ `binary_body_editor`（路径输入 + 「选择文件…」+ MIME 提示）；`form_rows` 为空时显示空态；Tab 徽章：`none` / `raw` / `raw · JSON` / `raw · Text` / `form-data N` / `urlencoded N` / `binary`。
- cURL 模块（`apilogue-core/src/curl.rs`）：`CurlRequest { method, url, headers: Vec<KeyValue>, body, form_fields: Vec<CurlFormField { name, value, is_file }>, urlencoded_fields: Vec<KeyValue>, binary_path: Option<String>, basic_auth, follow_redirects, timeout_ms }`；`parse_curl(&str)` 先 `normalize_continuations`（去掉 `$ `/`PS> `/`> ` 提示符，合并 `\`/`` ` ``/`^` 续行）再 `tokenize`（单/双引号、`\` 转义），解析短/长选项（`-X/-H/-d/-F/-u/-A/-e/-b/-m/-G/-I/-L`、`--data-raw/--data-binary/--data-urlencode`、`--form/--form-string`、`--json`、`--url`、`--max-time`、`--user` 等；`-XPOST` 紧贴值；未知长选项忽略、已知带值选项消费参数；`-H 'Name:'` 删除头跳过、`-H 'Name;'` 空值）；`-F name=@path`（或 `<`）→ 文件字段（去掉 `;type=` 后缀）；`--data-binary @path` → `binary_path`；`--data-urlencode name=value` → `urlencoded_fields`（无 `=` 或以 `@` 开头回退为普通 data）；无 `-X` 时按 `-I`→HEAD、`-G`→GET（data 拼到 URL query）、有 raw/结构化 body→POST、否则 GET；错误为中文 `String`（非 curl / 缺 URL / 缺参数 / 引号未闭合 / 非法超时）。`export_curl(&CurlRequest)` 生成 POSIX 单引号转义命令（`'` → `'\''`；GET 无 body 且无结构化 body 时不带 `-X`；`--max-time` 秒数保留至多 3 位小数；分别输出 `-F`、`--data-urlencode`、`--data-binary '@path'`、`--data-raw`）。改选项支持时同步更新 `curl.rs` 单测并与 `app.rs::curl_request_from_editor` / `submit_curl_import` 对齐。
- `src/theme.rs` + `themes/*.json` + `build.rs`：`build.rs` 自动嵌入 `themes/*.json` 生成注册表；`tokens(ThemeMode)` 解析为 `Tokens`。**新增主题 = 新增 JSON，勿把颜色写回代码**；改 token 后两个主题都要重新截图检查。
- `src/ui.rs`：共享原语（`txt/mono/paragraph/button/pill/tag/method_tag/icon_btn/card/section_label/...`）。所有组件颜色取 `Tokens` 字段，不要硬编码色值（极少数主题色板/预览缩略图除外）。
- `src/icons.rs`：自绘内联 SVG（`Ic` 枚举 → `Icon::default().data(svg)`），与 `docs/design/mockups/icons.js` 对应；不要用 emoji 当图标。
- `src/screens/*.rs`：每个文件对应一张设计稿（`workspace`=01、`environment`=02、`webdav`=03、`runner`=04、`import`=05、`update`=06、`appearance`=07）；`settings_common.rs` 提供设置页侧栏与 `page_head`。
- 请求链路：`app.rs::send_request` 读取三个输入（`url_input.read(cx).value()` / `headers_input` / `body_input`）→ `parse_headers_text`（逐行 `Name: Value`，错误行进入 warnings）构造 `RequestSpec` → `apilogue_core::prepare(&RequestSpec, &vars)`（返回 `PreparedRequest` + warnings）→ `cx.background_spawn(async move { apilogue_http::send(&prepared) })` → `cx.spawn` 里 `this.update(cx, ...)` 写入历史、`ResponseState`、`persist(cx)`、`cx.notify()` → `workspace.rs::response_panel` 按 `response`/`response_tab`/`body_mode` 分发渲染。
- 注意 `apilogue-http` 用的是 **reqwest::blocking**（内部自带 Tokio runtime），不要改成 async reqwest 直接 `.await` 在 GPUI 执行器里（会因缺少 Tokio reactor 报错/panic）；如要换 async 需配独立 Tokio runtime。
- `workspace.rs` 的输入控件：URL 用 `Input::new(&app.url_input)`，Headers/Body 用 `Textarea::new(&app.body_input / &app.headers_input)`，均在 `ApilogueApp::new(window, cx)` 创建并 `.appearance(false).bordered(false)` 嵌进自定义编辑器；事件通过 `cx.subscribe_in` 监听（URL `PressEnter` 发送、`Blur` 保存；Textarea `Change` → `notify` 刷新行号/徽章，`Blur` → 保存）。
- 请求标签页：`RequestTab` + `req_tab_btn`（带 id 的点击切换）；`body_editor`/`headers_editor`/`placeholder_editor` 分支；徽章动态计算（`query_param_count`、Headers 有效行数、Body JSON/Text 识别）。
- 响应标签页：`ResponseTab` + `res_tab_btn`；`Body` 根据 `BodyMode` 用 `body_to_lines(..., pretty)` → `code_scroll`（`overflow_y_scroll`，大响应截断上限 `MAX_BODY_CHARS`/`MAX_RENDER_LINES`）；`Headers`/`Cookies` 用 `headers_panel`/`cookies_panel`；`Sample` 状态的响应来自 `SAMPLE_RESPONSE_TEXT`/`SAMPLE_RESPONSE_RAW` 常量。
- 历史与持久化：`apilogue_storage::{AppStateData, HistoryEntry, EnvironmentData, VariableData, load_state, save_state, default_data_dir}`；`MAX_HISTORY=50`；`persist(cx: &App)` 从各输入读取当前文本并把 `current_env_variables(cx)` 合并进 environments 后再写盘；`restore_history` 用 `url_input.update(cx, |s, cx| s.set_value(url, window, cx))`。存储文件用 `#[serde(default)]` 兼容旧字段，损坏文件 `load_state` 返回 `None`；旧状态没有 environments 时用 `default_environments()/default_globals()` 兜底。
- Query Params 双向同步（`app.rs` + `apilogue_core::{parse_query, build_url_with_query}`）：`param_rows: Vec<ParamRow { enabled, key/value: Entity<InputState> }>`；参数输入 `Change` → `sync_url_from_params(window,cx)` 用 `build_url_with_query` 重写 `url_input`（`set_value` 不触发 Change，避免回环）；URL 输入 `Change` → `on_url_changed` 比较解析结果，变化则 `rebuild_param_rows_from_url` 重建实体与订阅；`restore_history` 后也重建参数行；`toggle_param_enabled`/`delete_param_row`/`add_param_row` 维护 URL 与持久化。
- 全局变量模式：`switch_to_globals(window,cx)` 把 `viewing_global=true` 并 `rebuild_env_rows` 读取 `globals`；`sync_viewed_scope`/`persist` 按 `viewing_global` 写回 `globals` 或当前环境；`active_variable_map` 在两种模式下都保证 Global < Environment 优先级（全局编辑时环境值取自 `environments` 状态）。
- 授权与请求设置（`app.rs` + `workspace.rs` 的 `auth_editor`/`settings_editor`）：`AuthKind::{None,Bearer,Basic,ApiKey}`、`AuthLocation::{Header,Query}`；`set_auth_kind/set_auth_location/toggle_follow_redirects` 修改后 `persist`；`send_request` 用 `timeout_setting(cx)` 解析超时（无效→`timeout_ms` 并 warning），把 `spec.follow_redirects = self.follow_redirects`，并在 `prepare` 前调用 `apply_auth(spec, kind, location, token, username, password, key_name, key_value, &vars, &mut pre_warnings)`：Bearer 注入 `Authorization: Bearer`，Basic 用 `base64`（`base64` crate `STANDARD`）编码 `user:pass`，API Key 可加 Header 或追加 `parse_query/build_url_with_query` 到 URL；`apply_auth` 对未定义变量/空值/已存在同名 Header 跳过注入并写入 warnings。`AuthData`（storage）持久化这些字段与 `timeout_ms`/`follow_redirects`。
- `RequestSpec`/`PreparedRequest` 新字段 `follow_redirects: bool`（默认 true；构造器 `.with_follow_redirects(false)`）；`apilogue-http` 用两个静态 Client（FOLLOW/NO_FOLLOW，Policy::limited(10) / Policy::none()) 实现关闭重定向；改签名时同步更新测试里的 `PreparedRequest` 字面量。
- 集合与多标签页（`app.rs` + `screens/workspace.rs` + `apilogue_storage::{RequestData, CollectionData}`）：
  - 数据：`collections: Vec<CollectionData { id, name, requests: Vec<RequestData> }>` 是请求配置的唯一来源（`RequestData` 字段与编辑器一致：id/name/method/url/headers_text/body_text/auth/timeout_ms/follow_redirects）；`AppStateData` 顶层 `method/url/headers_text/body_text/auth/timeout_ms/follow_redirects` 仍写入（当前编辑器镜像，保证旧状态兼容）；`open_tabs` 存请求 id 顺序，`active_request` 为当前标签请求 id（`None` 表示没有打开标签时的草稿）。
  - 同步编辑器 ↔ 当前请求：`sync_active_request_from_editor(cx)` 把当前输入/授权/超时/重定向写回 `collections` 中 `active_request` 对应请求；`mark_dirty(cx)` 设 `dirty = true` 并调用它（在输入 `Change` / `cycle_method` / 参数表变化时调用）；`persist(&mut self, cx: &App)` 先调用 `sync_active_request_from_editor`、清 `dirty`，再读 `current_env_variables` 写盘（注意签名已由 `&self` 改为 `&mut self`）；`load_request_into_editor(req, window, cx)` 用 `set_value` 回填所有输入 + 授权 + 超时/重定向并重建参数行。
  - 动作：`open_request(id, window, cx)`（先 `persist` 保存当前，再加载并加入 `open_tabs`）、`close_tab(id, ...)`（关闭活动标签后按 `next_tab_index(len_after, pos)` 选相邻/前一个标签，无标签则 `active_request=None` 保留草稿）、`add_collection` / `delete_collection`（清理 `open_tabs` 并切换活动标签）、`add_request(collection_id, ...)` / `add_request_in_active_collection(...)` / `delete_request`、`toggle_collection`、`begin_rename(target, ...)` / `commit_rename(cx)`（`RenameTarget::{Collection,Request,Environment}`，Enter/失焦提交，空名忽略）；id 用 `new_id(prefix)`（毫秒 + 自增计数）。
  - `screens/workspace.rs`：`tabstrip` 遍历 `app.open_tabs` 渲染 `tab()`（标签主体点击 `open_request`，`×` 独立按钮 `close_tab`，两者是兄弟节点避免嵌套可点击元素；标签栏 `overflow_x_scroll`）；侧栏集合分支遍历 `app.collections` 渲染 `collection_group` 与 `request_leaf`（行内 `+ / 复制 / 铅笔 / 垃圾桶` 由 `tree_btn(... handler)` 生成；重命名时把名称替换为 `rename_inline(app)` 绑定的 `app.rename_input`）；请求工具栏含「复制为 cURL」（`req-copy-curl`，`copy_curl`，`curl_copied` 时显示「已复制 cURL」）；`curl_import_modal(app, t, cx)` 由 `app.rs::render` 在 `show_curl_import` 时叠加渲染（`Textarea::new(&app.curl_input)`、错误条、取消 / 导入为请求）；`crumbs()` 读取 `app.active_request_names()` 与 `app.dirty`；侧栏底部 WebDAV 卡片和标题栏/状态栏同步状态均按 `sync_status` 动态显示。
- WebDAV 同步（`apilogue-sync` + `app.rs` + `screens/webdav.rs`）：
  - `WebDavClient::new(&WebDavData)` 校验 http/https 并把目录拆段；`url_for`/`ensure_remote_dir` 用 `Url::path_segments_mut()` 且必须先 `pop_if_empty()`（否则 base 尾部斜杠会产生 `/dav//Apilogue` 双斜杠）；`test_connection`（PROPFIND Depth 0：207/200=目录存在，404=可达但未建目录，401/403=认证失败）、`ensure_remote_dir`（逐级 MKCOL，200/201/204/405 视为成功）、`put`、`get`（404→None）。
  - `SyncSnapshot`（url/method/headers/body/**body_mode/form_fields/binary_path**/auth/timeout/follow/active_environment/environments/globals/**collections**；`SNAPSHOT_SCHEMA_VERSION = 3`，schema 1/2 旧快照缺失字段仍可反序列化）；`AppStateData` 顶层与 `RequestData` 均持久化 `body_mode/form_fields/binary_path`（`FormFieldData { key, value, is_file, enabled }`，空 `body_mode` 兼容旧状态）；远端 `manifest.json`（schema_version、app_version、`updated_at` 为 **Unix 毫秒**、device、size、sha256）与 `workspace.json`（快照原文）；`upload` 先 PUT workspace 再 PUT manifest；`fetch_remote` 校验 sha256 与 schema_version；`sync_auto(client, local, local_mtime_ms)`：哈希相同→`UpToDate`，远端空→`Uploaded`，远端 `updated_at` 更新→`Downloaded`，本地更新→`Uploaded`，同毫秒且不同→`Conflict`。
  - App 端 `build_sync_snapshot(&mut self, cx)` 先 `sync_active_request_from_editor` 再汇总当前输入/集合/环境/全局；`apply_sync_snapshot(snapshot, window, cx)` 用 `set_value` 回填所有 InputState，替换 `collections`（空则 `default_collections()` 兜底）、按有效请求 id 过滤 `open_tabs`、修复 `active_request`（保留有效本地的，否则首个打开标签/首个请求），若当前请求存在则 `load_request_into_editor` 覆盖编辑器，并重建 env_rows/param_rows；`webdav_test / webdav_upload / webdav_download / webdav_sync / sync_action` 均用 `cx.background_spawn`（阻塞 WebDAV）+ `cx.spawn_in(window, async move |this, cx| { ... this.update_in(cx, |this, window, cx| { ... }) })`，因为下载后回填需要 `&mut Window`；本地时间戳用 `state_path(&data_dir)` 的 `file_modified_millis`。改 WebDAV UI 时注意保持 `webdav.rs` 的动态状态/日志渲染（不再有静态假日志）。
- 环境页 `screens/environment.rs`：侧栏渲染 `app.environments`（点击 `switch_environment`）与「全局变量」行（点击 `switch_to_globals`）；变量表每行动态绑定 `app.env_rows[idx]` 的实体（`var_input`），Secret 隐藏时显示掩码 + 眼睛按钮 `toggle_reveal_secrets`，类型标签点击 `toggle_env_variable_secret`，垃圾桶 `delete_env_variable`；预览卡用 `resolve_template` 实时解析，引用卡统计 URL/Headers/Body 中 `{{key}}` 出现次数。

## GPUI 易踩坑

- 可点击元素必须 `.id("唯一id")` 后再 `.cursor_pointer().on_click(cx.listener(|this, _, _, cx| { ...; cx.notify(); }))`；没有 `.id()` 调 `on_click` 编译不过。`.id()` 返回 `Stateful<Div>`，条件分支里一端有 `.id()` 一端没有时，应各自 `.into_any_element()` 汇成 `AnyElement`（或让辅助函数返回 `AnyElement`），否则报 `expected Div, found Stateful<Div>`。避免父子嵌套 `on_click`（标签主体与关闭 `×`、请求行主体与行内操作按钮都做成兄弟节点）。
- 布局/样式：`.w/h/size(px(…))`、`.px()/.py()/.p()/.gap()` 接受 `px(…)`；border 有 `.border_1()` + `.border_color()`、`.border_b_1()` 等；下划线/左侧高亮条用 `position: absolute` 子元素，不要依赖不存在的分边颜色。
- Flex 子项里的 `nowrap` 文本（`txt/normal/semibold`）会把 `min-width: auto` 撑到内容宽度：固定宽度列里的换行/截断容器必须加 `.min_w(px(0.))`（参考 `import.rs` 的 `aside` 与 tip 卡），否则右栏会溢出窗口。
- 需要换行的中文用 `paragraph()`（不设 nowrap）；单行截断用 `.overflow_hidden() + .text_ellipsis()` 并放在 `.min_w(px(0.))` 的 flex 容器里。
- 字体：界面 `Microsoft YaHei UI`（根节点 `font_family` 继承），等宽 `Consolas`（`ui.rs::MONO_FONT`）；图标尺寸通过 `Icon::with_size(px(…))`。
- 多段富文本一行内混排用多个 `row()` 子节点（或 `paragraph(format!(...))` 整段），不要在一个 `txt()` 里拼接多色。
- 写颜色透明度用 `rgba(0xRRGGBBAA)` / `alpha_hex(0xRRGGBB, a)`，`Tokens` 里已是 `Rgba`（可 `.into()` 为 `Hsla`）。
- 点击发送等异步提交统一在 `cx.background_spawn`（阻塞任务）→ `cx.spawn(async move |this, cx| { let r = task.await; this.update(cx, |this, cx| { ...; cx.notify(); }); })` 模式，见 `app.rs::send_request`；若异步结果需要 `&mut Window`（如 `InputState::set_value`、重建实体行），改用 `cx.spawn_in(window, ...)` + `this.update_in(cx, |this, window, cx| { ... })`，见 `webdav_*` 方法。
- GPUI `Input` 用 `.appearance(false).bordered(false).focus_bordered(false)`，`Textarea` 用 `.appearance(false).bordered(false)`，嵌进自定义容器并显式设置 `.text_size/.font_family/.text_color`；当前版本 `InputState`/`TextareaState` 的 `value()` 不需要参数（`state.read(cx).value()`）。
- `InputState::set_value(value, window, cx)` 需要 `&mut Window`，在 `on_click` 回调里通过第三个参数 `window` 传入（见 `restore_history`）。
- 数值格式化/时间：`now_display()` 用 `time::macros::format_description!`（`time` crate 需同时启用 `formatting` 与 `macros` feature）。
- `apilogue-core` 未定义模板变量时保留 `{{name}}` 并在 URL 解析时被 percent-encode（`{{x}}` → `%7B%7Bx%7D%7D`），同时返回 warning；修改相关逻辑时同步更新 `apilogue-core` 单测。
- **写 `apilogue-app` 的单元测试时不要 `use super::*;`**：`app.rs` 顶部的 `use gpui_kit::*;` 会把 gpui 的 `test` 宏带入，遮蔽内置 `#[test]` 导致 `recursion limit reached while expanding #[test]`；在 `mod tests` 中只显式 `use super::{...}` 需要的项（见 `app.rs::tests`）。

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
