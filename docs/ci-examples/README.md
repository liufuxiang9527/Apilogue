# CI 集成示例（AUTO-03）

本目录提供可直接复制的 CI 模板与示例数据文件，配合 `apilogue-cli`（AUTO-01 / AUTO-02）在流水线中运行 Apilogue 集合：

- `github-actions.yml`：GitHub Actions 工作流模板（编译 `apilogue-cli`、运行集合、上传 JSON / JUnit 报告）。
- `gitlab-ci.yml`：GitLab CI 作业模板（JUnit 报告通过 `artifacts:reports:junit` 展示在 MR 测试页）。
- `users.csv`：数据文件示例（`--data` 每行注入变量，可与 `{{id}}` / `{{tenant_id}}` 配合）。

## CLI 用法

```bash
# 查看帮助与退出码说明
cargo run -p apilogue-cli -- --help

# 列出状态文件中的集合、请求与环境
cargo run -p apilogue-cli -- list --data-dir ./ci-data

# 运行集合（环境 + 数据文件 + 重试 + 报告）
cargo run -p apilogue-cli -- run \
  --data-dir ./ci-data \
  --collection "用户服务" \
  --environment "预发布环境" \
  --data ./ci-data/users.csv \
  --retries 1 \
  --delay-ms 0 \
  --report-json artifacts/apilogue-runner-report.json \
  --report-junit artifacts/apilogue-runner-junit.xml
```

- `--data-dir` 省略时使用默认数据目录（`APILOGUE_DATA_DIR` / `%APPDATA%\Apilogue` / `~/.apilogue`）。
- 变量优先级：全局 < 集合 < 环境 < 数据文件当前行 < `APILOGUE_BASE_URL` 环境变量。
- 退出码：`0` 全部通过；`1` 存在失败请求或断言；`2` 用法 / 状态读取 / 数据文件 / 报告写入等配置错误。
- 脚本：集合、文件夹祖先链与请求的 Pre-request / Tests 脚本按桌面 Runner 的继承顺序执行；`pm.environment.set` 等变量变更在本轮运行中对后续请求生效（仅内存，不写回 `state.json`）。
- 重试：`--retries N` 对失败请求最多重试 N 次；`--stop-on-error` 遇失败立即停止。

## 在 CI 中准备数据

1. 从本地 Apilogue 复制一份 `state.json` 到仓库/私有配置目录（如 `ci-data/state.json`），必要时同时保留环境与集合变量。
2. **不要提交真实凭据**：把 Auth Token / 密码 / API Key / Secret 变量写成 `{{变量}}` 占位，或仅放入受保护分支 / 受保护的 CI 变量中；CLI 不会把运行期脚本修改写回 `state.json`。
3. `state.json` 在持久化时由桌面端加密落盘的凭据（DPAPI / AES）在 CI 中无法解密，请在 `ci-data/state.json` 中使用未加密的模板变量，或用 CI 脚本在运行前生成/替换对应字段，并通过 `--environment` 指向对应的 CI 环境。
4. 把 `users.csv` / `users.json` 作为 `--data` 传入即可按行迭代（CSV 支持 UTF-8 与 GBK / GB18030）。
5. JSON 报告适合自定义看板 / 断言统计；JUnit XML 可直接被 GitHub Actions、GitLab CI、Jenkins 等测试报告面板解析。
