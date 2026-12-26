# AGENT-MAP — Pangu Agent 代码导航

> 入口规则见 `AGENTS.md`：先定位 crate，再读对应 `map/<crate>.md` 的“关键文件”和“不变量”，最后跳读相关锚点。

## 当前实现状态

Rust workspace 已按本图生成 **21 个正式 crate**。当前是**结构骨架 + 基础安全机制**：冻结契约 digest、Journal 哈希链、L2/L3 纯判定、L4 fail-closed、五闸门账本、`pangu-agent` 循环（含 Mock/OpenAI-compatible Provider、上下文组装、对话快照、交付物检查）、`read_file` 等静态工具已可编译运行，`--demo` 走真实 AgentLoop。

以下仍属于后续实现，**不得当作已完成能力**：WASM WIT guest 调用绑定（`wasm-runtime` 可选编译）、完整 checkpoint CAS/事务回滚引擎、浏览器 CDP 运行时、session 完整业务账本生产与部分细粒度审批 UI 流程。骨架中这些入口显式返回 `Unavailable` 或 `is_error`，不伪造成功。能力成熟度以 `DESIGN.md#capability-matrix` 的“当前”列为准。

## 按任务快速定位

| 任务 | 先改哪个 crate | 接着看 |
|---|---|---|
| 改消息、风险、ID 或事件枚举 | `pangu-core` | `map/pangu-core.md` |
| 改哈希链、`events --verify` | `pangu-journal` | `map/pangu-journal.md`、`DESIGN.md#audit` |
| 改 workspace 副本、diff 回档、实验性 checkpoint | `pangu-workspace` | `map/pangu-workspace.md`、`DESIGN.md#workspace-sandbox` |
| 改冻结契约、预算钳制或子契约派生 | `pangu-goal` | `map/pangu-goal.md` |
| 改 L2 Policy、L3 Sandbox、L4 Approval 或 TOML 配置 | `pangu-boundary` | `map/pangu-boundary.md`、`DESIGN.md#effective-boundary` |
| 改五闸门与缺价格失败 | `pangu-budget` | `map/pangu-budget.md` |
| 加静态工具或改内置工具 schema | `pangu-tools` / `pangu-plugin` | `GUIDES.md#custom-plugin`、`DESIGN.md#plugin-ecosystem` |
| 改动态插件 ABI、hash/签名校验或 WASM | `pangu-plugin-abi` / `pangu-plugin-host` | `GUIDES.md#plugin-abi`、`GUIDES.md#wasm-plugin` |
| 改模型循环、Provider、fallback、上下文或对话恢复 | `pangu-agent` | `map/pangu-agent.md`、`DESIGN.md#config` |
| 改 Skill 模板与 hash lock | `pangu-skill` | `GUIDES.md#skill` |
| 改记忆提议或操作者队列 | `pangu-memory` | `GUIDES.md#memory` |
| 改 explain 或只读审计投影 | `pangu-audit` | `DESIGN.md#audit` |
| 改 CLI 子命令或桌面单次审批 | `pangu` / `pangu-desktop` | `map/pangu.md`、`map/pangu-desktop.md` |


## 分层与 crate 表

| 层 | crate | 一句话职责 |
|---|---|---|
| L0 | `pangu-core` | 消息、事件、错误、ID、风险、预算与派生标记共享类型 |
| L0 | `pangu-journal` | append-only JSONL 哈希链、回放与篡改检测（审计权威） |
| L0 | `pangu-workspace` | workspace 副本、unified diff 备案、revert/apply 与实验性 checkpoint 类型 |
| L1 | `pangu-goal` | GoalContract 冻结契约、digest、子 contract 收窄与目标拆解 |
| L1 | `pangu-world` | 世界状态、因果依据与反事实预测 |
| L1 | `pangu-memory` | 模型提议、操作者接受/拒绝/撤销的记忆候选队列 |
| L2 | `pangu-boundary` | L1–L4 边界链、配置模型、Policy deny-first、Sandbox 与 Approval |
| L2 | `pangu-budget` | turns / input / output / cost / wall-clock 五闸门 |
| L2 | `pangu-metacog` | 置信度、失败趋势与求助/交还控制权建议 |
| L3 | `pangu-plugin` | ToolExecutor、ToolSet 构造期校验、PluginHost trait 与 VerifiedAction 载体 |
| L3 | `pangu-plugin-abi` | abi_stable 元数据、C vtable 与 WIT 契约及 ABI 版本 |
| L3 | `pangu-plugin-host` | 动态插件五步校验、原生 cdylib 加载适配与可选 WASM 运行时 |
| L3 | `pangu-tools` | 内置静态插件 schema、assess 资源声明与 VerifiedAction 执行 |
| L3 | `pangu-skill` | Toolchain first 解析、逐文件 hash 锁、只读 read_skill 与索引标注 |
| L3 | `pangu-agent` | 模型回合编排、唯一 VerifiedAction 签发、Provider/fallback、上下文与对话快照 |
| L3 | `pangu-collab` | 深度 1 受限委派、预算钳制、非致命失败与信任数据结构 |
| L4 | `pangu-audit` | 只读 Journal 投影与带 advisory/authoritative 标记的 explain |
| L4 | `pangu-interface` | 透明度、低打扰通知与单次审批桥接 |
| L5 | `pangu` | CLI 配置加载、doctor/config/demo、操作者子命令与 StdinApproval |
| L5 | `pangu-desktop` | 桌面审批 broker 与可选 egui 窗口骨架 |
| L5 | `pangu-tool-example` | 静态插件 + cdylib/rlib 双 crate-type 与 C vtable 导出模板 |

非正式 crate：`crates/pangu-web`（原型）与 `crates/pangu-tauri`（骨架）各自带独立 `[workspace]`，从主 workspace 和 CI 排除，**不建 map 文件**。

## 三条架构不变量

1. `pangu-agent` 是唯一的模型回合编排与 `VerifiedAction` 创建入口；代码里只有 `crates/pangu-agent/src/gate.rs` 调用 `VerifiedAction::issue`。
2. 副作用适配器（静态、`cdylib`、WASM）只接收 `VerifiedAction` 或其单向导出的 envelope，绝不接收裸 `ToolCall` 执行。
3. `pangu-audit` 只读 Journal 做投影，不参与决策、不调用审批器；解释恒带 `advisory: true` / `authoritative: false`。

## 关键事实速查

- 插件动态形态只能是 `.dll/.so/.dylib`（`cdylib`）或 `.wasm`；`.rlib` 不能运行时加载，示例 crate 用 `crate-type = ["cdylib", "rlib"]`（后者供测试）。
- `plugins.allow_dynamic` 默认 `false`；校验顺序 hash → 签名（可选）→ ABI → spec → 风险声明。
- 原生 `cdylib` 在宿主进程内运行，无 OS 隔离；WASM 才有进程内 WASM 沙箱。
- workspace 副本 + diff 备案默认开；完整 checkpoint/rollback 为实验性 opt-in。
- Skill 只点名插件，不实现能力；记忆与 Skill 只能由模型提议，接受/安装由操作者完成。
- `pangu events` 是 `pangu-stream/1` 投影（`derived: true` / `authoritative: false`）；审计权威是带哈希链的 Journal。
- `profile` 是审计声明，`runtime` 是强制；非 `local` 探测失败拒绝，无宿主机回退；Firecracker 刻意不可用。
- CLI API key 只从 `api_key_env` 环境变量读取；模型价格只在 provider 显式命名且注册表可解析时生效，缺价格按 `budget_exhausted` 拒绝。

## 验证命令

```bash
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo run -q -p pangu -- --demo
./scripts/check-map.sh
./scripts/check-anchors.sh
```

相关锚点：`DESIGN.md#architecture`、`DESIGN.md#evolution-rules`、`DESIGN.md#non-goals`。
