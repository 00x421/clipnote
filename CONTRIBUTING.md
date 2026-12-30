# 参与贡献

感谢你愿意帮忙。这个项目体量不大，但有几条约定希望先达成一致，能省下双方不少来回。

## 项目定位

ClipNote 是**仅面向 Windows 的本土优先工具**，这一点是设计选择而非临时限制：

- 剪贴板监听走 Win32 `WM_CLIPBOARDUPDATE`（`services/clipboard_listener.rs`）
- 敏感内容加密依赖 Windows DPAPI（`infrastructure/encryption.rs`）
- 贴边面板、停靠、托盘行为全部建立在 Win32 窗口样式之上（`WS_EX_LAYERED` / `WS_EX_NOACTIVATE` / `WS_EX_TRANSPARENT`）

因此 **PR 不需要考虑跨平台**，也不接受把上述逻辑抽象成跨平台 trait 的重构——那会显著增加复杂度却换不到实际收益。macOS / Linux 支持属于另一个项目的范畴。

## 环境

- Node.js 20.19+（或 22.12+；Vite 7 的最低要求）
- Rust stable + cargo
- Windows 10 / 11
- WebView2 运行时（系统自带）

## 开发命令

```powershell
npm run dev                     # 仅前端（localhost:1420）
npm run tauri dev               # 全栈开发
npm run build                   # tsc + vite build
npx tsc --noEmit                # 类型检查
cargo check --manifest-path src-tauri/Cargo.toml
npm test                        # 前端 vitest
cargo test --lib --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path sync-protocol/Cargo.toml  # 同步协议（独立 crate）
cargo test --manifest-path sync-server/Cargo.toml    # 自建同步服务端（独立 crate）
```

**提交前必须全绿**：`npx tsc --noEmit` 与 `cargo check` 是底线；改动了有测试覆盖的逻辑时，`npm test` / `cargo test --lib` 也要跑。

## 代码约定

改动前请先确认下面的不变量——它们不是风格偏好，而是修复过真实缺陷后的结论。最容易踩到的几条：

- **敏感条目的加解密只走仓储层**（`ClipboardRepo::parse_row` / `encrypt_entry_with_conn` 等）。命令层不允许直接 `UPDATE` 这四个字段：`content`、`preview`、`html_content`、`rich_content`。
- **不可信富文本只能渲染在沙箱 `<iframe srcDoc>` 内**（`buildSandboxedSrcDoc`），或作为 `<img src="data:image/svg+xml,…">` 快照。禁止 `dangerouslySetInnerHTML`——正则清洗是可以绕过的。
- **`clip_fts_update` 的 `WHEN` 子句与 `idx_clipboard_pin_ts` 索引必须保留**。删掉它们会让每次粘贴都重新分词、每页排序落入临时 B 树。
- **主窗口归属只有一个答案**：`domain::window_mode`。新增任何会移动/显示/隐藏主窗口的路径，都要通过 `transition()`，并在显示前调用 `commands::snap::reveal_main_window` 或 `force_opaque`。
- **图片视觉哈希来自流水线的内存 RGBA 缓冲**，不要从落盘的 PNG 重新计算——那会重新读取并完整解码文件。

注释请写**为什么**，不写**是什么**。这个仓库里大部分非平凡注释都在解释某个取舍背后的失败场景，这也是它们存在的唯一理由。

## 提交信息

英文、简洁、动词开头，推荐 Conventional Commits 前缀：

```
fix(snap): stop the panel resizing the window on exit
feat(search): search the whole history from the snap panel
refactor(sync): extract the op applier
```

一个提交只做一件事。涉及行为变化的提交请在正文说明**旧行为与原因**，而不只是新行为。

正文格式要求：

- 标题写一行，不超过 72 个字符，句末不加句号；写清「修了什么 / 加了什么」，避免「更新代码」这类空话。
- 标题与正文之间空一行；正文需要说明多件事时**分点写**，每行以 `- ` 开头，不要把所有内容挤成一整段，也不要把 `\n` 当转义写进提交信息里。
- 单个提交的正文尽量精简：能在 2–5 条内说清就不写长篇，细节放到代码注释或文档里。

## 测试

- 仓储、迁移、敏感检测、处理管线、窗口状态机、前端工具与 reducer 优先使用纯逻辑测试。
- 快贴键盘事件、搜索及窗口切换时序可用 Vitest + jsdom 做交互回归。只在需要的测试文件启用 jsdom，模拟 Tauri 边界，不读写真实剪贴板。
- 改动同步协议或服务端时，额外跑 `sync-protocol` 与 `sync-server` 两个 crate 的 `cargo test`（对应 CI 的 `sync` job）。
- 涉及窗口行为时，PR 请注明手动验证步骤和未测环境。jsdom 无法验证 Win32 前台焦点、实际粘贴目标、窗口尺寸和跨屏 DPI。

## 提交 PR

1. Fork 并基于 `main` 开分支。
2. 说明你解决的实际问题——最好是能复现的现象，而不是抽象的重构理由。
3. 列出你验证过的手动步骤（尤其是窗口、托盘、剪贴板相关）。
4. 确认 `npx tsc --noEmit`、`cargo check`、相关测试全部通过。

对于较大的改动（新增依赖、新表/迁移、协议变更、重构跨模块抽象），**请先开 issue 讨论**再动手，避免白做。

## 自行构建与发布

日常开发（`npm run dev`、`npm run tauri dev`、`npm run build`）不需要签名密钥。

### 本地打包安装包

`tauri.conf.json` 固定了官方更新公钥，打包 NSIS 安装包时必须用匹配的私钥签名，否则构建会在打包后停在 `A public key has been found, but no private key`。本地自测请生成自己的密钥并写入 `.env`：

```powershell
npx tauri signer generate -w src-tauri/.tauri/clipnote-updater.key
# 把生成的 .key 文件内容填进 .env 的 TAURI_SIGNING_PRIVATE_KEY（该密钥密码可留空）
npm run build:signed
```

`.env`、`.env.local` 与 `src-tauri/.tauri/*.key` 都在 `.gitignore` 中，不要提交。PR 里请不要修改 `plugins.updater.pubkey`、`plugins.updater.endpoints`，也不要提交自己的公钥替换官方 `.pub` 文件。用自备密钥构建的安装包可以本地安装，但 `npm run publish -- --check` 会因密钥 ID 与官方公钥不匹配而拒绝——这是预期行为，不是你的构建有问题。

### 在自己的 fork 里发布

发布产物（安装包、`.sig`、`latest.json`、`SHA256SUMS`）以 GitHub Release 的形式托管：`scripts/publish.mjs` 通过已登录的 `gh` CLI 创建/更新 Release 并上传资产，自动更新 endpoint 指向 `/releases/latest/download/latest.json`。要在自己的 fork 里发布，换成你自己的密钥与仓库即可：

1. 用新密钥替换官方公钥：`npx tauri signer generate -w src-tauri/.tauri/clipnote-updater.key`，把生成的 `.key.pub` 文件的**原文**填进 `src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey`（不要再次 base64 编码，否则更新校验会失败）。
2. 把 `plugins.updater.endpoints` 改成 `https://github.com/<你的用户名>/<仓库名>/releases/latest/download/latest.json`。
3. 修改 `scripts/publish.mjs` 顶部的 `REPO`，并同步修改 `README.md` 里的安装包下载链接与 `latest.json` 链接。
4. 安装并登录 GitHub CLI（`gh auth login`，需要 `repo` 权限），先打并推送标签（如 `git tag v0.4.3 && git push origin v0.4.3`），再执行 `npm run publish -- "release notes"`。`.env` 只留在本地，不要提交。

## 许可

本项目以 [GNU GPL v3.0 或更高版本（`GPL-3.0-or-later`）](LICENSE) 发布，采用 inbound = outbound 规则：你提交的贡献将以同一许可证分发。提交 PR 即表示：

- 你有权以 `GPL-3.0-or-later` 提交你的贡献（不是抄来的、不与你的雇佣合同冲突）；
- 你同意你的贡献以及基于本项目的衍生作品在对外分发时，必须同样以 `GPL-3.0-or-later` 开源，并保留原有版权与许可声明。

fork 本仓库并二次发布时，请保留 `LICENSE` 与原有版权声明，不能改为闭源或附加更严格的许可证。

## 关于响应速度

这是个人维护的项目，维护者有自己的工作节奏。issue 和 PR 可能不会立刻得到回复，但**不会被无视**：每条都会看，需要时会说明为什么暂时不做。
