# 剪记 ClipNote

> Windows 剪贴板管理器 · 本地历史 · 全文搜索 · 贴边快贴

[下载 Windows x64 安装包（0.4.2）](https://github.com/00x421/clipnote/releases/download/v0.4.2/ClipNote_0.4.2_x64-setup.exe) · [快捷键](#快捷键) · [隐私与备份](SECURITY.md) · [更新记录](CHANGELOG.md)

| 历史（浅色） | 右侧快贴 |
| --- | --- |
| ![历史](docs/ui/history.png) | ![右侧快贴](docs/ui/right.png) |

首次使用时，复制两段测试文字，按 **Alt + C** 打开历史，搜索第一段中的关键词。按 **Ctrl + 反引号** 体验快贴面板。默认快捷键被占用时请检查设置。

> 0.2.1 及更早版本在 DPAPI 失败时可能以明文保存；升级不会自动清除已有数据库、快照和备份中的历史副本。

**ClipNote** is a local-first clipboard manager for Windows: history for text, images, files,
rich text and code; full-text search; sensitive-content detection with DPAPI encryption;
and incremental WebDAV sync. Everything is stored in a local SQLite database — history sync skips
flagged sensitive entries. Full backups include the database and attachments. The interface is
Chinese-only for now.

剪记是一款 Windows 平台的剪贴板管理工具，支持文本 / 图片 / 文件 / 富文本 / 代码片段的历史记录、全文搜索、隐私保护与多设备云同步。所有数据默认存储在本地 SQLite 数据库，不依赖任何第三方服务。

## 功能

| 功能 | 说明 |
| --- | --- |
| 剪贴板历史 | 自动记录文本 / 图片 / 文件 / HTML / RichText，支持置顶、标签、使用次数统计 |
| 全文搜索 | 基于 SQLite FTS5（trigram 分词）的中文友好搜索 |
| 快捷短语 | 分组管理常用文本片段（默认预置 Claude Code / OpenCode 命令） |
| 文件收藏 | 收藏常用文件 / 文件夹，支持拖拽 |
| 标签系统 | 自定义标签颜色、拖拽排序、按标签过滤 |
| 隐私保护 | 自动识别密码 / API Key / 私钥 / 身份证 / 银行卡等敏感内容并加密存储，UI 前后缀遮盖 |
| Snap 快贴 | `Ctrl + `` ` 唤出贴边快贴面板，支持顶部 / 右侧贴边（底部因与任务栏冲突已移除） |
| 云同步 | 基于 WebDAV 的多设备增量同步（独立协议，无需服务端逻辑） |
| 实时同步（可选） | 自建同步服务端（`sync-server/`），多设备约 1 秒内互相同步，见 [实时同步设计](docs/live-sync.md) |
| 备份恢复 | [本地自动备份、坚果云加密备份与恢复中心](docs/backup-recovery.md) |
| OCR | 调用 Windows.Media.Ocr 提取图片文字 |
| 自动更新 | Tauri Updater + GitHub Releases 签名发布 |

## 界面预览

以下截图均使用模拟数据，不含真实剪贴板内容。逐页说明见 [界面走查](docs/ui/README.md)。

| 深色主题 | 顶部快贴 |
| --- | --- |
| ![深色主题](docs/ui/dark-history.png) | ![顶部快贴](docs/ui/top.png) |

| 快捷短语 | 文件收藏 |
| --- | --- |
| ![快捷短语](docs/ui/snippets.png) | ![文件收藏](docs/ui/files.png) |

| 标签管理 | 设置 |
| --- | --- |
| ![标签管理](docs/ui/tags.png) | ![设置](docs/ui/settings.png) |

## 搜索后直接使用

输入 `会议 预算` 可查找同时包含两词的记录，词序不限。输入 `"会议 预算"` 按连续短语查找。最多拆分 16 个词，更长的输入整体查询。图片需先识别文字才能按文字搜索。

主窗口和快贴面板中，搜索结果出现后可按 ↑ / ↓ 选择，未选择时默认使用第一条。按 Enter 粘贴，Ctrl + Enter 仅复制，Shift + Enter 以纯文本粘贴文字类记录。复制和粘贴使用完整内容。

## 快捷键

| 快捷键 | 作用 |
| --- | --- |
| `Alt + C`（可配置） | 显示 / 隐藏主窗口 |
| `Ctrl + `` ` | 切换 Snap 快贴面板 |

## 数据存储

- **数据库**：`%LOCALAPPDATA%\ClipNote\clipnote.db`（SQLite，WAL 模式）
- **图片附件**：`%LOCALAPPDATA%\ClipNote\attachments\`
- **自定义数据目录**：在 `%LOCALAPPDATA%\ClipNote\datapath.txt` 写入目标路径即可重定向（应用启动时读取，路径需已存在）

Windows 上，已标记的敏感历史正文、预览、HTML 和富文本通过 DPAPI 加密。加密失败时取消该次写入。WebDAV 增量同步与自建实时同步跳过已标记的敏感历史，未识别的内容仍可能同步。WebDAV 还会同步短语等数据。

**完整备份包含数据库和附件**，包括敏感记录。本地 ZIP 未加密，当前源码通过恢复中心上传的新云备份使用独立密码加密。更换电脑或 Windows 账户后可能无法解密受保护字段。详见 [安全策略](SECURITY.md)。

## 架构

```
前端 (src/)                          后端 (src-tauri/src/)
├─ React 19 + Vite + TS              ├─ commands/         Tauri 命令层（薄壳）
├─ store/AppContext  (Reducer)       ├─ services/         业务服务
├─ hooks/        自定义 Hook         │   ├─ pipeline/     剪贴板处理流水线
│   ├─ useDataLayer                   │   │   (discovery → transform →
│   ├─ useClipboardActions           │   │    validation → persistence →
│   └─ ...                            │   │    distribution)
├─ components/                       │   ├─ cloud_sync/   WebDAV 增量同步
│   ├─ clipboard/ settings/ snap/    │   ├─ sensitive_detector
│   └─ ...                            │   └─ ocr / tray / top_snap ...
└─ utils/ (含单元测试)                ├─ domain/            领域模型 + 窗口状态机
                                      ├─ infrastructure/   SQLite 仓储 + 加密
                                      └─ global_state.rs   跨线程共享状态
```

**剪贴板处理流水线**：操作系统剪贴板事件 → `discovery`（提取原始内容）→ `transform`（类型识别 / 来源应用 / HTML 清洗）→ `validation`（去重 / 回声防止 / 黑名单）→ `persistence`（加密入库）→ `distribution`（通知前端）。

**窗口归属**：主窗口的状态（普通 / 贴边展开 / 已收起 / 顶部吸附）由 `domain::window_mode` 单一持有，并配一张合法迁移表。任何会移动或显示窗口的路径都必须经过 `transition()`，非法迁移会被拒绝并记录日志。

**云同步协议**：每个设备拥有独立 device_id，增量变更写入 `devices/<id>/ops/<seq>.json`，删除记录写入 tombstones；下载端按 `sync_applied_ops` 游标幂等应用，全量快照周期性对齐 settings / tags / snippets。

## 开发

### 环境要求

- [Node.js](https://nodejs.org/) 20.19+（或 22.12+；Vite 7 的最低要求）
- [Rust](https://www.rust-lang.org/)（stable）+ cargo
- Windows 10/11（构建目标为 NSIS 安装包）
- WebView2 运行时（Windows 11 自带，Windows 10 通常已随系统更新安装）

### 常用命令

```bash
# 前端开发（localhost:1420）
npm run dev

# 全栈开发（Tauri，需要 Rust）
npm run tauri dev

# 类型检查 + 前端构建
npm run build

# 测试
npm test              # 前端 vitest
cargo test --lib      # 后端 Rust 测试（在 src-tauri/ 下）
```

实时同步服务端与协议是独立 crate（`sync-server/`、`sync-protocol/`），不进安装包，测试由 CI 的 `sync` job 在 Linux 上执行，详见 [docs/live-sync.md](docs/live-sync.md)。更多开发约定与自行构建/发布步骤见 [CONTRIBUTING.md](CONTRIBUTING.md)。

### 发布

发布流程依赖签名密钥（`.env` 中配置 `TAURI_SIGNING_PRIVATE_KEY` 与 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`）和已登录的 [GitHub CLI](https://cli.github.com/)（`gh auth login`）。脚本校验签名后生成 `latest.json`，并把安装包、`.sig`、`latest.json` 与 `SHA256SUMS` 上传到当前版本对应的 GitHub Release：

```bash
# 只检查已有安装包和签名，不构建、不发布
npm run publish -- --check

# 1. 确认 package.json / tauri.conf.json / Cargo.toml 的 version 一致
# 2. 一键发布（构建签名安装包 + 创建/更新 vX.Y.Z 的 GitHub Release）
npm run publish -- "release notes 文本"
```

发布前先给当前版本打标签并推送：`git tag v0.4.3 && git push origin v0.4.3`。仓库启用了不可变发布（Immutable Releases），脚本会先创建草稿 Release、上传全部资产后再正式发布；已发布 Release 的资产不能再修改，需要重发时请先删除旧 Release。已有构建产物时可用 `node scripts/publish.mjs --skip-build "release notes 文本"` 跳过测试与构建直接上传。

自动更新清单托管在 [github.com/00x421/clipnote/releases/latest/download/latest.json](https://github.com/00x421/clipnote/releases/latest/download/latest.json)，全部版本见 [Releases](https://github.com/00x421/clipnote/releases)。

如果要在自己的 fork 里构建或发布，需要换成自己的签名密钥与发布位置，步骤见 [CONTRIBUTING.md](CONTRIBUTING.md#自行构建与发布)。

## 技术栈

- **前端**：React 19、TypeScript、Vite、react-virtuoso、shiki、dnd-kit
- **后端**：Rust、Tauri 2、rusqlite（WAL + FTS5）、arboard、windows-rs
- **插件**：tauri-plugin-updater / autostart / global-shortcut / dialog / drag / process

## 参与贡献

提交问题或 PR 前请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)，其中说明了这个项目**明确接受的边界**（仅 Windows、不为 UI 与 Win32 调用编写单元测试）、必须保留的若干不变量，以及自行构建与发布的方法。

版本变更记录见 [CHANGELOG.md](CHANGELOG.md)。

发现安全问题请按 [SECURITY.md](SECURITY.md) 私下报告，不要开公开 issue。

## 许可

本项目以 **GNU General Public License v3.0 或更高版本**（SPDX：`GPL-3.0-or-later`）发布，完整条款见 [LICENSE](LICENSE)。

- 你可以自由使用、修改和再分发，包括商业用途。
- **Copyleft（传染性）**：对外分发本项目或基于它的修改版、衍生作品时（包括 fork、二次开发版本、重新打包的安装包），整个衍生作品必须同样以 `GPL-3.0-or-later` 开源，并提供对应的完整源代码。
- 分发时必须保留原有的版权声明与许可声明，不得附加额外限制（例如禁止逆向、附加商业限制等）。
- 仅自己使用、修改而不对外分发时不触发开源义务；一旦对外分发（发布安装包、二进制或修改后的代码），上述义务即生效。

© 2026 ClipNote
