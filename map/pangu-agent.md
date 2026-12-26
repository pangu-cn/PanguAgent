# pangu-agent — 代码地图

- **层**：L3
- **一句话职责**：模型回合编排、唯一 VerifiedAction 签发、Provider/fallback、上下文与对话快照
- **crate 依赖**：`pangu-boundary`, `pangu-budget`, `pangu-core`, `pangu-goal`, `pangu-memory`, `pangu-metacog`, `pangu-plugin`, `pangu-tools`, `pangu-workspace`, `pangu-world`
- **相关锚点**：`DESIGN.md#effective-boundary`、`DESIGN.md#capability-matrix`、`DESIGN.md#config`、`GUIDES.md#conversation`、`GUIDES.md#provider-fallback`

> 当前阶段：Rust 结构骨架（接口与基础安全机制已落盘，未完成执行器返回显式错误，不伪装成功）。

## 关键文件
- `crates/pangu-agent/Cargo.toml`
- `crates/pangu-agent/src/context.rs`
- `crates/pangu-agent/src/conversation.rs`
- `crates/pangu-agent/src/deliverable.rs`
- `crates/pangu-agent/src/gate.rs`
- `crates/pangu-agent/src/lib.rs`
- `crates/pangu-agent/src/provider.rs`
- `crates/pangu-agent/src/run.rs`
- `crates/pangu-agent/tests/agent_loop.rs`
- `crates/pangu-agent/tests/openai_compatible.rs`

## 不变量
- 只依赖同层或更低层（L3）允许依赖，绝不反向依赖更高层。
- 副作用路径只能消费 `VerifiedAction`（若本 crate 不涉及执行则保持纯数据/只读）。
- 全仓库唯一调用 `VerifiedAction::issue` 的位置是 `crates/pangu-agent/src/gate.rs`。
- 无成功 evidence 时 `finish(complete)` 必拒绝；被拒和失败都回灌 `is_error=true`。
- 对话快照不含 Decision/Approval，恢复后第一轮重新走 L1–L4。

## 常见错误
- 绕过 `pangu-agent` 直接构造执行凭证，或在 `assess` 中做文件/网络/进程副作用。
- 在 map 中写入超出当前代码事实的能力声明，导致 `DESIGN.md#capability-matrix` 与实现漂移。
- 新增依赖时让低层 crate 反向依赖高层 crate；提交前必须跑架构不变量测试。

## 不要改什么
- 不要删除或放宽本 crate `lib.rs` 顶部契约中的安全承诺，除非先同步 `DESIGN.md` 演进规则评审。
- 不要引入 `.rlib` 运行时加载、默认放行策略、`NoAnswer` 同意语义或任何绕过 L1–L4 的旁路。
- 不要把派生投影改成无 `derived` / `authoritative` 标记的自证权威格式。
