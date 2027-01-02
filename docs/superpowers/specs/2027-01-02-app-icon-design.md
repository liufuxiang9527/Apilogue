# Apilogue 系统图标设计(方向 1:终端提示符)

> 日期:2027-01-02 · 状态:待批准

## 意图与背景

Apilogue 目前没有任何应用图标:窗口与系统托盘使用 Windows 默认图标(`crates/apilogue-app/src/tray.rs` 中 `LoadIconW(0, IDI_APPLICATION)`)。本次交付「系统图标」设计资产(源文件 + Windows `.ico` + 各尺寸预览);把图标接入窗口 / 托盘 / EXE 的代码集成是后续独立任务,不在本次范围。

## 已确认方向

方向 1:**终端提示符 `>_`**(用户 2027-01-02 选定)。贴合品牌语言 "Calm Midnight Console"(深夜蓝墨底色 + 终端薄荷绿主操作色),与 UI 发送按钮语义一致,小尺寸可读性好。

已否决的备选:几何发送箭头(与 Postman 纸飞机撞车)、字母 A 变体(信息量低、小尺寸辨识度弱)。

## 设计规格

- **画布**:SVG viewBox `0 0 24 24`(与 `docs/design/DESIGN.md` §3.3 的 24×24 图标网格一致),输出宽高 1024×1024。
- **底板**:满幅圆角方形,圆角半径 5.3(约 22%);填充 135° 对角线性渐变 `#182642 → #0B1322`(深邃午夜蓝,微层次);内描边 `rgba(148,163,184,0.22)`、宽 0.12(大尺寸下的精细边缘,小尺寸不可见、无害)。
- **主图形**:终端提示符 Chevron `>` + 下划线光标 `_`,圆头圆角,描边宽 2.4,薄荷绿渐变 `#45E0AC → #2ECF97`(与 DESIGN.md 主按钮渐变一致)。
- **几何坐标**(24 网格):
  - Chevron:`M 6 6.2 L 11.6 12 L 6 17.8`
  - 下划线光标:`M 13.8 17.8 L 18 17.8`(与 Chevron 底点同基线 y=17.8)
  - 图形视觉包围盒 x∈[4.8,19.2]、y∈[5.0,19.0],画布内居中;图形占底板约 60%。
- **交付尺寸**:`.ico` 含 16 / 24 / 32 / 48 / 64 / 128 / 256 七档(PNG 条目,Vista+ 通用)。

## 实现方案(本机无 Python / Node / ImageMagick)

- 栅格化沿用仓库既有模式(`docs/design/render.ps1`):Chrome `C:\Program Files\Google\Chrome\Application\chrome.exe` headless 截图,逐尺寸渲染,保证 PNG 与 SVG 源完全一致。
- ICO 容器用 PowerShell 二进制写入(ICONDIR + ICONDIRENTRY + PNG 字节),约 30 行,确定性输出。
- 渲染脚本随资产提交,保证可复现。

## 交付物

| 文件 | 说明 |
|---|---|
| `docs/design/icon/apilogue-icon.svg` | 主源文件(1024×1024) |
| `docs/design/icon/apilogue.ico` | Windows 多尺寸图标 |
| `docs/design/icon/preview/*.png` | 1024 / 256 / 48 / 32 / 16 渲染图,供验收 |
| `docs/design/icon/render-icon.ps1` | 可复现渲染 + 打包脚本 |

## 非目标

- 不做应用代码集成(窗口图标 / 托盘图标 / EXE 资源嵌入)
- 不做 macOS `.icns`、favicon
- 不做动效

## 验收标准

1. SVG 在浏览器中渲染正确,颜色与 DESIGN.md token 一致。
2. 16 / 24 px 预览下 Chevron + 下划线仍清晰可辨。
3. `.ico` 文件头可被解析(用 System.Drawing 加载验证七档齐全)。

## 构建者自决项

渐变具体角度与描边透明度可在验收预览基础上微调;渲染尺寸档位不变。