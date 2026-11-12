# 剪记 ClipNote

> 本地优先的剪贴板管理器 · Tauri 2 + React 19

**ClipNote** is a local-first clipboard manager for Windows: history for text, images, files,
rich text and code; full-text search; sensitive-content detection with DPAPI encryption;
and incremental WebDAV sync. Everything is stored in a local SQLite database — no third-party
service is involved, and sensitive entries never leave the machine. The interface is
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
| 备份恢复 | 本地备份 + WebDAV 远程备份 |
| OCR | 调用 Windows.Media.Ocr 提取图片文字 |
| 自动更新 | Tauri Updater + GitHub Pages 签名发布管道 |

## 快捷键

| 快捷键 | 作用 |
| --- | --- |
| `Alt + C`（可配置） | 显示 / 隐藏主窗口 |
| `Ctrl + `` ` | 切换 Snap 快贴面板 |

## 数据存储

- **数据库**：`%LOCALAPPDATA%\ClipNote\clipnote.db`（SQLite，WAL 模式）
- **图片附件**：`%LOCALAPPDATA%\ClipNote\attachments\`
- **自定义数据目录**：在 `%LOCALAPPDATA%\ClipNote\datapath.txt` 写入目标路径即可重定向（应用启动时读取，路径需已存在）

敏感内容通过 Windows DPAPI 加密后入库，绑定当前用户账户，仅本机本账户可解密。**被判定为敏感的条目不会参与云同步**——在端到端加密同步就绪之前，这类内容只留在本机。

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

- [Node.js](https://nodejs.org/) 18+
- [Rust](https://www.rust-lang.org/)（stable）+ cargo
- Windows 10/11（构建目标为 NSIS 安装包）

### 常用命令

```bash
# 前端开发
npm run dev

# 全栈开发（Tauri，需要 Rust）
npm run tauri dev

# 类型检查 + 前端构建
npm run build

# 测试
npm test              # 前端 vitest
cargo test --lib      # 后端 Rust 测试（在 src-tauri/ 下）
```

### 发布

发布流程依赖签名密钥（`.env` 中配置 `TAURI_SIGNING_PRIVATE_KEY` 与 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`），构建签名产物并推送到 GitHub Pages 仓库供自动更新：

```bash
# 1. 确认 package.json / tauri.conf.json / Cargo.toml 的 version 一致
# 2. 一键发布（构建签名安装包 + 生成 latest.json + 推送 Pages 仓库）
npm run publish -- "release notes 文本"
```

发布清单托管在 [00x421.github.io/clipnote-release/latest.json](https://00x421.github.io/clipnote-release/latest.json)。

## 技术栈

- **前端**：React 19、TypeScript、Vite、Tailwind CSS、react-virtuoso、shiki、dnd-kit
- **后端**：Rust、Tauri 2、rusqlite（WAL + FTS5）、arboard、windows-rs
- **插件**：tauri-plugin-updater / autostart / global-shortcut / dialog / drag / process

## 参与贡献

提交问题或 PR 前请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)，其中说明了这个项目**明确接受的边界**（仅 Windows、不为 UI 与 Win32 调用编写单元测试）以及必须保留的若干不变量。

版本变更记录见 [CHANGELOG.md](CHANGELOG.md)。

发现安全问题请按 [SECURITY.md](SECURITY.md) 私下报告，不要开公开 issue。

## 许可

本项目以 [GNU General Public License v3.0](LICENSE) 发布。你可以自由使用、修改和再分发，但衍生作品必须以同一许可证开放源代码。

© 2026 ClipNote
