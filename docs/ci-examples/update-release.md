# 在线更新发布与签名（M16 / UPD-01 / UPD-07 / UPD-18）

Apilogue 的在线更新检查读取 `latest.json` 清单，并在下载后强制校验 SHA-256 与 Ed25519 签名。本说明给出清单格式、签名步骤与发布注意事项（密钥私钥必须离线保管，禁止提交到仓库）。

## 1. `latest.json` 清单格式

```json
{
  "schema": 1,
  "channel": "stable",
  "version": "0.7.0",
  "release_date": "2026-12-29",
  "security": false,
  "notes": "## 本次更新\n\n- 修复若干问题\n- 新增功能",
  "url": "https://github.com/await-ll/Apilogue/releases/download/v0.7.0/Apilogue-0.7.0-setup.exe",
  "size": 3145751,
  "sha256": "<64 位十六进制 SHA-256>",
  "signature": "<安装包原始字节的 Ed25519 签名，标准 Base64>"
}
```

- `schema` 目前固定为 `1`；`version` 使用 SemVer（允许 `v` 前缀，应用内会规范化）。
- `channel` 可选，填写时需与当前更新通道（`stable` / `beta` / `nightly`）一致。
- `security: true` 时更新弹窗显示红色「安全更新」提示条。
- `url` 可以是绝对地址，也可以相对清单地址；下载镜像源配置后会使用「镜像前缀 + 安装包文件名」。
- `sha256` 为安装包字节的 SHA-256（小写或大写十六进制均可）。
- `signature` 为使用离线 Ed25519 私钥对**安装包完整文件字节**签名后的标准 Base64（64 字节签名）。缺少签名会直接拒绝下载。

## 2. 生成签名与清单（Node.js 示例）

```js
const crypto = require('crypto');
const fs = require('fs');

const file = process.argv[2];            // 例如 Apilogue-0.7.0-setup.exe
const privPem = fs.readFileSync('private-ed25519.pem'); // 离线保管
const data = fs.readFileSync(file);
const priv = crypto.createPrivateKey(privPem);
const sha256 = crypto.createHash('sha256').update(data).digest('hex');
const signature = crypto.sign(null, data, priv).toString('base64');
console.log(JSON.stringify({ sha256, signature, size: data.length }, null, 2));
```

内置公钥位于 `crates/apilogue-update/src/lib.rs` 的 `EMBEDDED_PUBLIC_KEY_B64`（base64 编码的 32 字节 Ed25519 公钥）。发布前需用正式发布公钥替换之。开发 / 本地 Mock 验证可通过环境变量 `APILOGUE_UPDATE_PUBLIC_KEY` 临时覆盖公钥。

从 PEM 公钥提取 32 字节裸公钥：

```bash
openssl pkey -pubin -in public-ed25519.pem -outform DER | tail -c 32 | base64 -w0
```

## 3. 更新通道与默认地址

应用根据通道选择默认清单 URL：

| 通道 | 默认清单地址 |
|---|---|
| stable | `https://github.com/await-ll/Apilogue/releases/latest/download/latest.json` |
| beta | `https://github.com/await-ll/Apilogue/releases/download/beta/latest.json` |
| nightly | `https://github.com/await-ll/Apilogue/releases/download/nightly/latest.json` |

也可以在「关于 Apilogue → 更新通道与更新源」填写自定义清单 URL 与下载镜像源。

## 4. 发布检查清单

1. 版本号必须高于当前发布版本；低于当前版本的清单会被应用拒绝（防降级）。
2. 安装包仅在 HTTPS 下下载（本机回环地址除外，仅用于本地测试）。
3. 上传安装包与 `latest.json` 到对应 Release；`sha256`、`size` 与签名必须匹配。
4. **macOS 注意**：当前无 Apple Developer 账号，仅发布未签名 ZIP，请在更新说明与下载页提示 Gatekeeper 手动放行方式。
5. 正式发布前使用测试通道验证一次「检查 → 下载 → 校验 → 启动安装包」完整流程；更新失败不会改动本地数据。
