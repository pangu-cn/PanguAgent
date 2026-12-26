# AGENTS.md — AI 助手在本仓库的工作规则

适用于所有在本仓库工作的 AI 编码助手（pi、Claude Code、Cursor、Copilot 等）。

## 必读顺序（改代码前先读这些）

1. **本文件**——工作规则与约束
2. **`AGENT-MAP.md`**——按任务定位到 crate，再打开对应 `map/<crate>.md`
3. **对应 `map/<crate>.md`**——读"关键文件"和"不变量"两节，再动手
4. **`DESIGN.md`**——按任务跳读相关锚点（地图里的"相关锚点"列已给出）
5. **`GUIDES.md`**——写插件 / 改 ABI / 改 checkpoint 时读
6. **相关 crate 的 `lib.rs` 顶部 `//!` 注释**——API 级契约，不读这里不要改这个 crate

**不要**先读 `DESIGN.md` 全文（3000+ 行）。路径是：`AGENT-MAP.md` → `map/<crate>.md` → `DESIGN.md` 锚点。

## 硬性规则：不要在仓库根目录创建无关文件

**不得在仓库根目录新建任何文件**，除非该文件属于以下白名单之一且改动有明确目的：

```text
.gitignore  Cargo.toml  Cargo.lock  LICENSE  README.md  AGENTS.md
DESIGN.md  GUIDES.md  SECURITY.md  CONTRIBUTING.md  CHANGELOG.md
AGENT-MAP.md  map/  scripts/  crates/  config/  src/  tests/  .github/
```

具体要求：

- 一次性脚本、临时配置、调试输出、草稿、修复文档用的补丁脚本，一律**不要**写进根目录，也不要提交进版本库。
  - 历史教训：`f7doc.py`、`ck-e2e.toml`、`ck-root.toml` 曾被提交到根目录，均无引用，已清理。不要重复这类行为。
- 临时产物写到系统临时目录；确需放在仓库内时，写入 `target/`（已被 `.gitignore` 忽略），并在任务结束时清理。
- 需要长期保留的内容放对位置：**设计文档进 `DESIGN.md`；操作指南进 `GUIDES.md`；安全边界进 `SECURITY.md`；代码索引进 `map/<crate>.md`；测试夹具放对应 crate 的 `tests/`；配置样例放 `config/`**。
- 如果认为根目录确实需要新文件，先说明理由，征得维护者同意后再创建。
- 每次任务结束前检查 `git status`：根目录不应出现白名单之外的未跟踪文件；有则删除或在答复中说明。

## 代码布局速查

| 层 | crate | 一句话职责 |
|---|---|---|
| L0 | `pangu-core` | 消息、事件、错误、ID |
| L0 | `pangu-journal` | append-only 哈希链日志 |
| L0 | `pangu-workspace` | workspace 副本 + diff 备案 + revert |
| L1 | `pangu-goal` / `pangu-world` / `pangu-memory` | 目标、世界模型、记忆 |
| L2 | `pangu-boundary` / `pangu-budget` / `pangu-metacog` | 边界链、预算、元认知 |
| L3 | `pangu-plugin` / `pangu-plugin-abi` / `pangu-plugin-host` | 插件抽象、ABI 契约、加载器 |
| L3 | `pangu-tools` / `pangu-skill` / `pangu-agent` / `pangu-collab` | 内置插件、Skill、运行循环、协作 |
| L4 | `pangu-audit` / `pangu-interface` | 审计投影、人机接口 |
| L5 | `pangu` (CLI) / `pangu-desktop` / `pangu-tool-example` | 应用层 |

**依赖方向不可逆**：`L5 → L4 → L3 → L2 → L1 → L0`。任何 crate 不得依赖更高层。

**三条架构不变量**（改任何 crate 前确认没违反）：

1. `pangu-agent` 是**唯一**的模型回合编排和 `VerifiedAction` 创建入口。
2. 任何副作用适配器只能接收 `VerifiedAction`，不能接收裸 `ToolCall`；**静态、原生 `cdylib`、WASM 三形态无一例外**。
3. `pangu-audit` 只读 `journal`，不参与决策；解释是**事后投影**，不是事前授权。

## 关键事实速查（不要和代码事实相悖）

- **插件必须是 `cdylib` 或 `.wasm`，`.rlib` 不能运行时加载**。插件 crate 的 `Cargo.toml` 用 `crate-type = ["cdylib", "rlib"]`（`rlib` 只为测试）。
- **动态插件默认关闭**（`plugins.allow_dynamic = false`），加载前校验顺序：hash → 签名（可选）→ ABI 版本 → spec 合法性 → 风险声明。
- **原生 `cdylib` 在进程内运行、无 OS 隔离**；只有 WASM 插件受 WASM 沙箱保护。
- **workspace 副本 + diff 备案是核心默认开启**；完整 checkpoint/rollback 是实验性 opt-in。
- **Skill 是插件调用模板，不实现能力**；Skill 点名插件名，不区分插件形态。
- **模型只能"提议"**；接受/撤销由操作者完成（记忆、Skill 安装、策略授权）。
- **`pangu events` 是投影**（`derived: true` / `authoritative: false`）；审计权威是带哈希链的 Journal。
- **`profile` 是审计声明，`runtime` 是强制**；声明非 `local` 后探测失败即拒绝，**不存在退回宿主机**的路径。

完整速查见 [`AGENT-MAP.md`](AGENT-MAP.md)。

## 验证命令（改代码后必须跑）

```bash
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo run -q -p pangu -- --demo
./scripts/check-map.sh
./scripts/check-anchors.sh
```

Provider 集成测试用本地 TCP mock server，不依赖外部网络或 API key。CI 在 Linux 和 Windows 执行同一组命令。

## 常见陷阱

- **不要把实验性能力写成默认支持**。`DESIGN.md#capability-matrix` 的"状态"列是唯一事实来源；代码改了状态，矩阵必须同步改，否则视为边界漂移。
- **不要绕过 `pangu-agent` 创建 `VerifiedAction`**。即使测试代码也不允许——测试用 `MockProvider` + 真实 `AgentLoop`。
- **不要在 `pangu-plugin-host` 里做策略决策**。它只负责加载、校验、适配到 `ToolExecutor`；策略在 `pangu-boundary`。
- **不要跳过 map 文件直接改代码**。`AGENT-MAP.md` 的"按任务快速定位"表是入口；map 文件的"不变量"节是硬约束。
- **不要为 `pangu-web` / `pangu-tauri` 创建 map 文件**——它们是非正式 crate，从 workspace 排除。
- **不要用 `docs/` 目录**。已删除。文档按"设计 → `DESIGN.md` / 指南 → `GUIDES.md` / 安全 → `SECURITY.md` / 代码索引 → `map/<crate>.md`"分流。
- **派生产物必须带 `derived: true` / `authoritative: false`**；文档描述不得超出代码已实现的事实。

## 改动规范文本前

读 `DESIGN.md#evolution-rules`：只改代码不改文档（或反之）视为边界漂移。改动安全相关代码前读 [`SECURITY.md`](SECURITY.md)。

## 新增 crate 时

1. 新建 `crates/<crate>/`，`Cargo.toml` 的 `rust-version` 对齐 workspace
2. `src/lib.rs` 顶部写 `//!` 契约（承诺 / 不承诺 / 不变量）
3. **必须**新建 `map/<crate>.md`，四节必填（`scripts/check-map.sh` 强制）
4. 在 `AGENT-MAP.md` 层表里加一行
5. 依赖方向不可逆，违反即边界漂移