# 数据目录结构与迁移（DATA-13）

本文档记录 Apilogue 本地数据目录的解析规则、完整文件结构、文件命名、写入格式、备份方式与整目录迁移步骤。需求见 `docs/FEATURES.md` 的 `DATA-10` / `DATA-11` / `DATA-12` / `DATA-13`。

## 1. 数据目录解析顺序

启动时按以下优先级确定本次生效的数据目录（`apilogue-storage` 的 `default_data_dir_with_mode()`）：

1. **环境变量 `APILOGUE_DATA_DIR`**（非空时）：测试、脚本与截图使用；重启后仍最高优先。
2. **便携模式**：可执行文件同目录存在标记文件 `apilogue.portable` → 使用 `<exe_dir>/data`。
3. **自定义目录**：平台默认目录下的 `data-location.json` 指向路径（设置 → 数据与备份 → 更改数据目录 时写入）。
4. **平台默认目录**：
   - Windows：`%APPDATA%\Apilogue`
   - macOS / Linux：`~/.apilogue`（或环境回退 `.apilogue`）

路径支持空格与中文；文件读写全部使用 UTF-8（`state.json` / 数据包等 JSON 文件不带 BOM，换行统一为 `\n`）。

## 2. 目录结构

以 Windows 默认目录 `C:\Users\<用户>\AppData\Roaming\Apilogue\` 为例：

```text
Apilogue/
├── state.json                         # 主状态（集合/请求/环境/全局变量/历史/快照/回收站/Cookie/设置）
├── state.json.sha256                  # DATA-09：state.json 的 SHA-256 校验和（`<hex>  state.json`）
├── state.json.bak                     # DATA-09：最近一次有效 state.json 的自动回滚备份（保存前轮转）
├── state.json.bak.sha256              # DATA-09：回滚备份的 SHA-256 校验和
├── recovery-notice.json               # DATA-09：一次性损坏恢复提示（启动时读取并删除）
├── draft.json                         # 当前未保存请求的自动草稿（保存成功后自动删除；Auth 字段加密）
├── layout.json                        # 工作区布局（侧栏宽度、折叠状态、侧栏页签、窗口位置与大小；与请求编辑解耦）
├── instance.lock                      # 单实例独占写锁文件（进程退出后保留空文件）
├── instance.json                      # 当前写锁持有者元数据 {"pid": 1234, "acquired_at_ms": 179...
├── instance-request.json              # 第二实例转发的启动请求（打开文件 / 导入 cURL；主实例读取后立即删除）}
├── crash.log                          # 最近一次崩溃的 panic 报告（存在崩溃时才有）
├── crash.pending                      # 待提示崩溃标记（启动提示后自动删除）
├── migration-notice.json              # 一次性数据迁移结果提示（启动后读取并删除）
├── migration.log                      # 数据迁移历史记录（时间戳 / 版本 / 状态 / 备份路径或错误）
├── credentials.key                    # 仅非 Windows 平台：ring AES-256-GCM 凭据密钥（Unix 0600）
├── response-preview.<ext>             # 图片响应预览临时文件（png / jpg / gif / webp，按需生成）
├── sync-conflict-<unix_ms>.json       # WebDAV 冲突保留副本（保留较新冲突 / 首次同步选择保留双方时写出）
├── logs/apilogue.log                  # DATA-07 诊断日志（JSON lines：时间戳 / 级别 / 目标 / 脱敏消息；仅追加）
├── backups/                           # 自动 / 手动备份与迁移前备份目录（DATA-05 / UPD-19）
│   ├── apilogue-backup-YYYYMMDD-HHMMSS[-N].apilogue
│   └── state-pre-migration-v1-to-v2-<unix_ms>.json   # 旧版本 state.json 原始备份
└── git/                               # Git 友好镜像目录（AUTO-04，可关闭）
    ├── collections/
    │   └── <sanitized-id>.json        # 每个集合一个文件（脱敏）
    ├── environments/
    │   └── <sanitized-id>.json        # 每个环境一个文件（Secret 值清空）
    ├── globals.json                   # 全局变量数组（Secret 值清空）
    ├── manifest.json                  # 无时间戳清单（格式 / 版本 / 文件列表）
    └── README.md                      # 镜像说明
```

平台默认目录下还可能存在：

- `data-location.json`：仅在设置中选择了自定义数据目录时写入，内容 `{ "data_dir": "<绝对路径>" }`，用于下次启动定位自定义目录。
- 可执行文件同目录的 `apilogue.portable`：启用便携模式时由「启用便携模式」写入（内容 `portable`）；数据随程序保存在 `<exe_dir>/data/`。

## 3. 文件说明与命名规则

| 文件 / 目录 | 写入方与写入时机 | 命名与格式 | 说明 |
|---|---|---|---|
| `state.json` | 每次保存（Ctrl+S、发送请求、修改环境 / 设置、切换清理策略等） | 稳定 pretty JSON：2 空格缩进、结构体固定字段顺序、`\n` 换行、单个结尾换行 | 写入前按清理策略裁剪历史 / 快照 / 回收站；凭据字段加密为 `enc:v1:<base64>`；`schema_version` 当前为 `2`，旧版本启动时自动备份并迁移（见下节），旧字段同时由 `serde(default)` 兼容；`sync_audit`（DAV-20 同步审计）仅本机保存、加载时截断到 50 条，不进入数据包 / WebDAV 同步；保存时同步写 `state.json.sha256`，替换前把当前有效主文件轮转至 `state.json.bak` |
| `state.json.sha256` / `state.json.bak.sha256` | 每次保存 / 轮转备份时原子写入 | 文本 `<64 位 SHA-256 hex>  <文件名>\n` | DATA-09：加载时若存在校验和则先校验原始字节；不匹配视为损坏。缺失校验和的旧文件 / 手写文件按兼容规则读取，下次保存补齐 |
| `state.json.bak` | 每次成功保存前：若当前 `state.json` 校验通过且为有效 JSON，则复制为备份；首次保存时同时写入一份与主文件相同的备份 | 与 `state.json` 相同的稳定 JSON（加密字段保持密文） | DATA-09：保存后若主文件校验失败 / JSON 损坏，自动恢复该备份并写回主文件与校验和；启动 Toast「检测到 state.json 损坏（原因），已从最近一次备份 state.json.bak 自动恢复」，诊断日志记录 WARN（target `storage`） |
| `recovery-notice.json` | 自动从 `state.json.bak` 恢复后写入 | `StateRecoveryNotice` JSON（`timestamp_ms`、`reason`、`restored_from`） | 启动时由 `take_state_recovery_notice` 读取并立即删除（一次性提示）；只读启动只读取备份不写回、不生成提示 |
| `backups/state-pre-migration-v{from}-to-v{to}-<unix_ms>[-N].json` | 启动加载旧版本 `state.json` 时、迁移之前 | 原始 `state.json` 文本逐字节备份；Unix 毫秒时间戳，同毫秒重复追加 `-2`… | 备份失败则中止迁移并回退旧状态；不会被自动备份保留策略清理 |
| `migration-notice.json` | 迁移成功 / 失败 / 拒绝未来版本时写入 | `MigrationNotice` JSON（`from_version`、`to_version`、`status`、`backup_path`、`notes`、`error`、`timestamp_ms`） | 启动时由 `take_migration_notice` 读取并立即删除（一次性提示），随后在右上角显示 Info / Error Toast |
| `migration.log` | 每次迁移 / 失败 / 未来版本拒绝时追加一行 | 文本：`<timestamp_ms> v<from> -> v<to> <migrated|failed|future> <备份路径或错误>` | 仅追加，用于排查历史版本迁移问题 |
| `draft.json` | 请求编辑器任意输入变更时（`mark_dirty`）写入；显式保存 / 丢弃后删除 | 同上稳定 JSON；`request.auth` 加密 | 只保留最后编辑的请求；下次启动自动恢复并标记未保存 |
| `layout.json` | 折叠集合 / 文件夹、调整侧栏宽度、切换侧栏页签、窗口移动 / 缩放 / 最大化（约 300ms 防抖）时 | 同上稳定 JSON；含 `window { x, y, width, height, maximized }` | 独立于 `state.json`，拖拽 / 折叠 / 调整窗口不会触发请求保存或清空草稿；窗口离屏时启动会居中到主显示器 |
| `state.json` 内 `history[].timestamp_ms` / `snapshots[].saved_at_ms` | 发送请求 / 保存快照时写入 Unix 毫秒 | 旧版记录为 `0` | 清理策略按天数清理时不会删除时间戳为 `0` 的旧记录 |
| `instance.lock` / `instance.json` | 启动获取写锁时 / 正常退出释放时删除 `instance.json` | `instance.json` 为稳定 JSON `{ pid, acquired_at_ms }` | 第二实例无法获取锁时把启动请求写入 `instance-request.json`、唤起已有窗口并立即退出；仅当 I/O 异常等无法转发时才可能以只读模式启动；文件随进程退出释放 |
| `instance-request.json` | 第二实例启动并成功转发打开文件 / cURL 请求时原子写入 | 临时 JSON `{ "request": { "kind": "OpenBundle|OpenCollection|ImportCurl", "value": ... } }` | 主实例每 250ms 轮询读取并立即删除，只执行一次；损坏内容会被消费忽略 |
| `backups/apilogue-backup-<stamp>[-N].apilogue` | 开启自动备份后按间隔触发、点击「立即备份」；每次写入后按保留数量清理最旧文件 | UTC 时间戳 `YYYYMMDD-HHMMSS`；同一秒重复备份追加 `-2`、`-3`…；文件为 `.apilogue` 配置数据包（稳定 JSON，`schema_version: 2`，含 `checksum` SHA-256 载荷校验和） | 默认包含历史、不包含凭据；开启「包含凭据」才写入明文凭据；可用导入页「配置数据包」恢复；IO-12 导入时校验 schema 与 checksum，旧版 v1 无校验和数据包按兼容规则读取 |
| `git/collections/<id>.json` 等 | 开启「Git 友好存储」后每次保存 | 文件名按集合 / 环境 id 转小写白名单 `[a-z0-9._-]`、非法或空回退 `unnamed`、截断 80 字符、大小写冲突追加 `-2`；全部 2 空格缩进 + `\n` | 仅单向生成（不回写），凭据 / Secret / 敏感头 / URL 敏感参数已脱敏；不进入 `.apilogue` 或 WebDAV 同步 |
| `crash.log` | 全局 panic hook | 纯文本：时间戳（Unix ms）/ Message / Location / Backtrace | 只保留最近一次；关于页可查看大小并导出诊断报告 |
| `logs/apilogue.log` | 启动、发送请求 / 响应 / 取消、请求准备失败、Pre-request 脚本错误、导出诊断包等事件（只读实例仅内存记录不落盘） | JSON lines：`{"timestamp_ms":…,"level":"trace|debug|info|warn|error","target":"app|http|script|diagnostics","message":"已脱敏文本"}`；单文件仅追加，读取上限 2000 行，内存环形缓冲 500 条 | 消息落盘前脱敏 Authorization / Cookie / API Key 头、URL userinfo 密码、Query / 表单敏感参数与 Bearer / Basic / Token 凭据（`{{变量}}` 模板保留）；不记录请求头 / 请求体；诊断包同样不含凭据 |
| `sync-conflict-<unix_ms>.json` | WebDAV 冲突策略为「保留较新」遇到冲突且内容不同，或首次同步向导选择「保留双方副本」 | Unix 毫秒时间戳 + `.json`，内容为远端快照 pretty JSON | 不自动清理，可手动删除或作为参考合并 |
| `credentials.key` | 非 Windows 首次加密凭据时生成 | 32 字节随机密钥 | 与 `state.json` 必须一起迁移，否则加密凭据无法解密（Windows 使用当前用户 DPAPI，无需该文件） |

### 写入安全

- 所有 JSON 文件通过 `atomic_write` 写入：同目录隐藏临时文件 `.<文件名>.tmp` → `fsync` → 原子 rename；写入失败会清理临时文件，不会留下半截 JSON。
- `state.json` 损坏（无法读取 / 非法 UTF-8 / SHA-256 校验和不匹配 / JSON 解析失败）时，若 `state.json.bak` 通过校验且为有效 JSON，则自动恢复主文件与 `state.json.sha256` 并写 `recovery-notice.json`，启动后以 Toast 提示一次；若备份同样无效则忽略损坏文件按默认状态启动（不覆盖原文件直到下次保存）。只读模式启动（`load_state_readonly`）可读取有效备份但不写回、不生成 `recovery-notice.json`。`state.json.bak` 始终保留最近一次有效状态（首次保存即为同内容备份），不会被自动清理。
- 清理策略（DATA-12）只裁剪 `state.json` 内列表与会话日志；除 `backups/apilogue-backup-*.apilogue` 自动按保留数量轮转外，不会自动删除 `draft.json` / `layout.json` / `git/` / `crash.log` / `sync-conflict-*.json` / `state-pre-migration-*.json`。

### 数据版本迁移（DATA-02 / UPD-19）

`state.json` 的 `schema_version` 当前为 `2`。启动加载时：

1. 原始 `schema_version` 缺失按旧版 `v1` 处理；`v1` 先备份原始文件到 `backups/state-pre-migration-v1-to-v2-<unix_ms>.json`，再执行迁移并原子写回：
   - 主题别名规范化（`light → daylight`、`dark/空 → midnight`、`system → midnight + follow_system_theme=true`、未知回退 `midnight`）；
   - 更新通道未知值回退 `stable`；`update.interval_minutes` 钳制 `30–10080`；
   - `cleanup` / `auto_backup` / `websocket` 设置按 `normalized()` 归一化；网络字符串路径字段去除首尾空白。
2. 迁移后的 JSON 先校验可反序列化为 `AppStateData` 再写回；写入或校验失败时原 `state.json` 保持不变，回退按旧数据兼容解析并在下次保存时写为 v2，同时通过 Toast 提示失败原因（备份文件保留）。
3. 若 `schema_version` 高于当前支持版本（如 `99`），应用拒绝加载以避免数据损坏，不修改原文件，并提示错误。
4. 每次迁移结果写入 `migration.log`；成功 / 失败 / 未来版本的提示在启动时以 Toast 显示一次后删除 `migration-notice.json`。
5. 注意：`load_state_readonly` 在获取单实例写锁之前仅用于读取引导标记，不触发迁移、不写任何文件；迁移只在持有写锁的实例中执行。

## 4. 备份方式

1. **配置数据包 `.apilogue`（IO-10 / IO-11）**：导入页「配置数据包」卡片可导出全部或勾选历史 / 凭据，默认剔除字面量凭据与 Secret 变量值；可 Merge / Copy / Replace 导入恢复。
2. **自动备份（DATA-05）**：数据与备份页开启后，每次保存时若距上次备份超过间隔，就在 `backups/` 写入一份 `.apilogue` 备份并保留最近 `max_files` 份；「立即备份」不受开关与间隔限制。
3. **迁移前备份（UPD-19）**：旧版本 `state.json` 首次被新版本打开时自动保留原始 `backups/state-pre-migration-v{from}-to-v{to}-<unix_ms>.json`，便于手工回退到旧版本应用。
4. **Git 友好镜像（AUTO-04）**：开启后 `git/` 下为脱敏、稳定排序的分文件 JSON，可直接纳入仓库版本管理。
5. **整目录快照**：关闭应用后直接复制整个数据目录（见下节），作为最完整的离线备份。

## 5. 整目录迁移（直接复制目录即可）

1. 在旧机器退出 Apilogue（确保 `state.json` 写入完成并释放 `instance.lock`）。
2. 复制整个数据目录（含 `state.json`、`layout.json`、`backups/`、`git/` 等）到新机器。
   - Windows → 非 Windows 迁移时，加密凭据（Auth Token / 密码 / Secret 变量 / WebDAV 密码 / 代理密码 / 客户端证书密码 / Cookie 值）由旧系统 DPAPI 加密，无法在新系统解密：请先在导入页重新填写，或使用不含凭据的 `.apilogue` 数据包迁移后重新录入凭据。
   - 非 Windows → 非 Windows 迁移时必须同时复制 `credentials.key`。
3. 在新机器任选一种方式指向该目录：
   - 启动后在 设置 → 数据与备份 →「更改数据目录…」选择复制后的目录（会再复制一份到所选目录并写入 `data-location.json`）；或
   - 直接把复制目录放到平台默认位置（Windows `%APPDATA%\Apilogue`）；或
   - 便携模式：把程序放到新目录，在同目录创建 `apilogue.portable`（或在数据与备份页点击「启用便携模式」），并将复制内容放到 `<exe_dir>/data/`；或
   - 启动时设置环境变量 `APILOGUE_DATA_DIR=<该目录>`。
4. 启动后检查集合、环境、历史数量与备份目录；如同时迁移了 `instance.lock` / `instance.json` / `instance-request.json` 可删除（应用会自动重建），避免旧 PID 元数据或遗留转发请求造成误解。

> 不要直接复制包含 `sync-conflict-*.json` 的文件当作配置使用；它们是参考副本，需要手动合并或删除。

## 6. 相关入口

- 设置 → 数据与备份：当前目录、模式、清理策略、自动备份、数据目录结构复制（`data-copy-structure`）、手动清空、用量统计（DATA-10 / DATA-12 / DATA-05）。
- 设置 → 代理与网络：代理 / TLS / 自定义 CA 与客户端证书（SEC-02 / SEC-03 / SEC-04，仅本机 `state.json`）。
- 设置 → WebDAV 同步：同步范围 / 冲突策略 / 自签 CA（DAV-04 / DAV-09 / DAV-16）。
- 关于页：本地数据目录、Git 友好存储开关、崩溃诊断导出（UX-16 / DATA-08）。
