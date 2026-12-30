# Apilogue 主题开发指南（THM-14 / THM-12 / THM-13）

本文档面向自定义主题作者：说明主题文件格式、全部 Token 含义、校验和计算方式、导入 / 导出流程、常见错误与安全注意事项。

- 模板文件：[`docs/themes/theme-template.apilogue-theme.json`](themes/theme-template.apilogue-theme.json)（可直接导入，`id = my_theme`）。
- 应用内入口：**设置 → 外观与语言** → 主题卡工具栏「导入主题 / 导出当前主题 / 主题模板」。
- 在线校验逻辑位于 `crates/apilogue-app/src/theme.rs`（`parse_theme_file` / `normalize_theme_payload` / `theme_file_checksum`）。

## 1. 文件格式

主题文件扩展名为 `.apilogue-theme.json`，UTF-8 编码，最大 256 KB。顶层字段固定顺序（校验和按此顺序的紧凑 JSON 计算）：

```json
{
  "format": "apilogue-theme",
  "schema_version": 1,
  "id": "my_theme",
  "name_zh": "我的主题",
  "name_en": "My Theme",
  "mode": "dark",
  "tokens": { "bg": "#0B1322", "...": "..." },
  "syntax": { "key": "#93C5FD", "string": "#86EFAC", "number": "#FCD34D", "boolean": "#C4B5FD", "punct": "#94A3B8" },
  "checksum": "<64 位小写 SHA-256>"
}
```

| 字段 | 要求 |
|---|---|
| `format` | 必须为 `apilogue-theme` |
| `schema_version` | 当前仅支持 `1`；`0` 或非法值报错，`> 1` 提示「请升级 Apilogue 后再导入」 |
| `id` | 小写字母 / 数字 / `_` / `-`，1–48 字符；禁止与内置主题 id（`midnight`、`daylight`、`high_contrast`、`warm`、`oled`）及别名（`light`、`high-contrast`、`contrast`、`warm_paper`、`oled_black`、`system`）冲突 |
| `name_zh` / `name_en` | `name_zh` 必填非空；`name_en` 为空时回退 `name_zh` |
| `mode` | `dark` 或 `light`（决定 `is_dark` 与部分组件的阴影 / 明暗假设） |
| `tokens` | 必须包含下表全部 45 个 Token，值为 `#RRGGBB` 或 `#RRGGBBAA`（不区分大小写） |
| `syntax` | 必须包含 `key` / `string` / `number` / `boolean` / `punct` 五个语法高亮色，颜色格式同上 |
| `checksum` | 必填；见第 3 节。缺失、格式错误或与内容不匹配都会拒绝导入 |

## 2. Token 参考

颜色均为 8 位 `#RRGGBBAA` 或 6 位 `#RRGGBB`（6 位表示不透明）。建议从模板或「导出当前主题」复制一套基准色，再只修改需要区分的部分。

### 2.1 背景与面板

| Token | 用途 |
|---|---|
| `bg` | 应用最底层背景（工作区中间区域） |
| `bg_2` | 次级背景（卡片内信息块 / 输入行 / 空态底色） |
| `sidebar` | 左侧栏背景 |
| `panel` | 卡片 / 面板背景 |
| `panel_2` | 悬浮层 / 次级面板 / hover 背景 |
| `panel_3` | 选中 / 强调面板 / 进度槽填充 |
| `chrome` | 标题栏与窗口边框背景 |
| `input` | 输入框 / 内嵌编辑区背景 |
| `line` / `line_2` / `line_3` | 三级边框（普通分隔 / 强调分隔 / 圆点与勾选框边框） |
| `sel` | 列表选中行背景（淡色） |

### 2.2 文本与强调色

| Token | 用途 |
|---|---|
| `text` | 主文本（需与 `bg` 保持对比度 ≥ 4.5:1） |
| `text_2` | 正文 / 次要文本 |
| `text_muted` | 辅助说明 / 标签 |
| `text_faint` | 弱化提示 / 时间戳 / 占位 |
| `accent` | 主操作色（默认薄荷绿 `#34D399` 风格） |
| `accent_text` | 强调文字 / 图标（比 `accent` 更亮或更易读） |
| `accent_soft` | 强调淡底（选中 chip / 标签 / 状态胶囊） |
| `accent_line` | 强调描边 / 聚焦边框 |
| `on_accent` | 主色背景上的文字 / 图标（通常深色） |

### 2.3 代码与语法高亮

| Token | 用途 |
|---|---|
| `code_bg` | 代码 / 响应 / Script 编辑器背景 |
| `code_gutter` | 行号栏背景 |
| `code_fg` | 代码默认文字 |
| `syntax.key` | JSON key / 属性名（`syn_key`） |
| `syntax.string` | 字符串值（`syn_str`） |
| `syntax.number` | 数字 / 偏移（`syn_num`） |
| `syntax.boolean` | 布尔值 / 控制字（`syn_bool`） |
| `syntax.punct` | 标点 / 括号（`syn_punc`） |

### 2.4 方法色与状态色

| Token | 用途 |
|---|---|
| `m_get` / `m_get_bg` | GET 方法徽章前景 / 背景 |
| `m_post` / `m_post_bg` | POST 方法徽章 |
| `m_put` / `m_put_bg` | PUT 方法徽章 |
| `m_del` / `m_del_bg` | DELETE 方法徽章 |
| `m_patch` / `m_patch_bg` | PATCH 方法徽章 |
| `m_ws` / `m_ws_bg` | WebSocket / 其他扩展方法徽章 |
| `ok` / `ok_text` / `ok_soft` | 成功状态（图标 / 文字 / 淡底） |
| `warn` / `warn_text` / `warn_soft` | 警告 / 跳过 / 重试状态 |
| `danger` / `danger_text` / `danger_soft` | 危险 / 错误 / 关闭 TLS 警示 |

## 3. 校验和（SHA-256）

`checksum` 是针对「清空 `checksum` 后的载荷」的 SHA-256 小写十六进制字符串（64 字符）。载荷使用固定字段顺序（如上）与**按键名升序排列**的 `tokens` / `syntax` 对象，通过 `serde_json::to_string`（紧凑 JSON、无空格、UTF-8 原文、不转义中文与 `/`）序列化。

等价的 JavaScript 计算方式（Node.js 20+）：

```js
const crypto = require("crypto");
const file = JSON.parse(require("fs").readFileSync("my_theme.apilogue-theme.json", "utf8"));
const payload = {
  format: file.format,
  schema_version: file.schema_version,
  id: file.id,
  name_zh: file.name_zh,
  name_en: file.name_en,
  mode: file.mode,
  tokens: Object.fromEntries(Object.keys(file.tokens).sort().map((k) => [k, file.tokens[k]])),
  syntax: Object.fromEntries(Object.keys(file.syntax).sort().map((k) => [k, file.syntax[k]])),
  checksum: "",
};
file.checksum = crypto.createHash("sha256").update(JSON.stringify(payload)).digest("hex");
require("fs").writeFileSync("my_theme.apilogue-theme.json", JSON.stringify(file, null, 2) + "\n");
```

也可以先导入 / 导出一次主题文件，修改颜色后在 Node 中执行上述脚本重算校验和；应用内「导出当前主题 / 主题模板」总是写入正确校验和。

## 4. 导入、覆盖与回退

1. 在 **外观与语言 → 主题** 点击「导入主题」（或「主题模板」先导出模板）。
2. 校验通过后主题立即应用并写入本机 `state.json` 的 `custom_themes`（仅本机保存，不同步到 `.apilogue` / WebDAV）。
3. 若存在相同 `id` 的自定义主题，会弹出「覆盖自定义主题？」确认框；取消不会修改现有主题。
4. 删除自定义主题时弹出确认；若删除的是当前激活主题，会恢复默认 `midnight` 深色主题。
5. 校验失败不会改动当前主题，失败原因在主题卡底部红色反馈条与错误 Toast 中显示（含文件中与实际校验和前 12 位）。
6. 旧版 / 损坏的已保存数据：`state.json` 中自定义主题若被手工改坏导致 Token 无法解析，应用会安全回退到内置主题；启动时可用 `APILOGUE_THEME=dark|light|system` 强制内置主题（THM-13 回退策略）。

常见错误提示：

| 错误 | 原因 |
|---|---|
| `主题文件不是有效的 JSON：…` | JSON 语法错误（含行列号） |
| `主题文件过大（… KB），上限为 256 KB` | 超过 `THEME_FILE_MAX_BYTES` |
| `主题文件 format 必须为 apilogue-theme` | `format` 拼写错误 |
| `主题文件 schema 版本 vN 高于当前支持版本 v1…` | 更高版本应用导出的文件 |
| `主题文件缺少 checksum 校验和字段` / `校验和不匹配` | 未计算校验和，或修改后忘记重算 |
| `自定义主题 id \`x\` 与内置主题 / 保留 id 冲突` | 使用了内置主题或保留 id |
| `Token \`accent\` 颜色无效：…` | 颜色不是 `#RRGGBB` / `#RRGGBBAA` |
| `主题文件缺少 Token \`key\`` | 删除或漏写了必填 Token |

## 5. 安全与可访问性建议（THM-13 / THM-10）

- 校验和仅用于发现损坏 / 误改，**不是数字签名**；只导入来源可信的主题文件。恶意主题无法执行脚本（文件为纯声明式 JSON），但可通过低对比度颜色影响可读性。
- 请保持 `text` 与 `bg`、`danger_text` 与 `danger_soft`、`ok_text` 与 `ok_soft` 的对比度（正文 ≥ 4.5:1）。
- 状态同时以图标 + 文字表达；不要仅靠修改颜色让成功 / 失败难以区分。
- 主题文件上限 256 KB，应用不会从网络自动下载主题；导入失败始终回退当前主题不变。
- 自定义主题不跨设备同步；如需分享，导出 `.apilogue-theme.json` 文件即可（文件不含任何用户数据 / 凭据）。

## 6. 内置主题与测试

- 内置 5 套主题位于 `crates/apilogue-app/themes/{midnight,daylight,high_contrast,warm,oled}.json`，由 `build.rs` 编译时嵌入；修改内置资源后运行 `cargo test -p apilogue-app theme` 验证对比度基线与注册表。
- 自定义主题单测：`theme_file_roundtrip_and_checksum_validation`、`theme_file_rejects_tampering_future_schema_and_bad_payloads`、`theme_template_file_is_valid_and_editable`。
- 本机 `APILOGUE_START=appearance` 可直达外观页；`scripts/shot.ps1 -Start appearance` 可生成界面截图。
