# Apilogue 多语言术语表（M17）

本文件是 `crates/apilogue-app/locales/*.json` 的统一术语约定；新增 / 修改文案时请保持同一英文术语。

| 简体中文 | English | 说明 |
| --- | --- | --- |
| 集合 | Collection | 顶层 API 集合 |
| 文件夹 | Folder | 集合内嵌套分组 |
| 请求 | Request | 单个 HTTP / GraphQL 请求 |
| 环境 | Environment | 变量环境（开发环境等） |
| 全局变量 | Global Variables | 跨环境全局作用域变量 |
| 集合变量 | Collection Variables | 集合级变量 |
| 变量 | Variable | 通用变量节点 |
| 工作区 | Workspace | 本地多工作区（COL-01） |
| 历史 | History | 请求历史记录 |
| 回收站 | Trash | 软删除项目 |
| 响应快照 | Response Snapshots | 保存的请求 / 响应快照 |
| 响应示例 | Response Example | 请求保存的 Mock / 文档响应示例 |
| 运行器 | Runner | 集合运行器（Runner / Collection Runner 首次出现后可简称 Runner） |
| 定时监控 | Scheduled Monitors | RUN-10 定时运行监控 |
| 导入与迁移 | Import & Migrate | 主页面名称 |
| 数据与备份 | Data & Backup | 设置页名称 |
| 外观与语言 | Appearance & Language | 设置页名称 |
| 代理与网络 | Proxy & Network | 设置页名称 |
| 在线更新 | Online Update | 设置页 / 更新弹窗 |
| 本地 Mock 服务 | Local Mock Server | MOCK 模块 |
| 主密码 | Master Password | SEC-01 应用级锁定 |
| 危险协议 | Dangerous Protocols | SEC-09 |
| 端到端加密 | End-to-end Encryption | DAV-17 |
| 灰度发布 | Gradual Rollout | UPD-17 |
| 差量更新 | Delta Update | UPD-16 |
| 自动备份 | Automatic Backup | DATA-05 |
| 清理策略 | Cleanup Policy | DATA-12 |
| 界面语言 | Interface Language | 设置项 |
| 跟随系统语言 | Follow system language | I18N-10 |

## 资源约定

- `zh-CN.json` 为默认语言与回退语言；`en-US.json` 必须保持 key 集合一致。
- 占位符使用 `{}`（位置参数）或 `{name}`（命名参数），两种语言占位符必须一致；`{{变量}}` 是请求模板语法，不参与 i18n 校验。
- 运行时格式化字符串可使用模板条目（如 `集合「{}」` / `Collection "{}"`），匹配时优先更长的字面量模板。
- 用户创建的名称、URL、脚本、响应体等以 `raw_*` 文本原语渲染，不经过翻译映射（I18N-08）。
- 缺失翻译回退到 `zh-CN` 并仅在 stderr 警告一次；`cargo test -p apilogue-app i18n` 校验资源解析、key 对等、占位符对等与回退行为。
- `APILOGUE_PSEUDO_LOCALE=1`（或 `true/on/yes`）启用伪本地化预览：拉丁字母变为重音字符并包裹 `⟦…⟧`，未翻译中文保持可见，用于截图回归与截断检查。
