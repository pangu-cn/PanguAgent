# pangu-core — 代码地图

- **层**：L0
- **一句话职责**：消息、事件、错误、ID、风险、预算与派生标记共享类型
- **crate 依赖**：无内部 crate 依赖
- **相关锚点**：`DESIGN.md#architecture`、`DESIGN.md#effective-boundary`

> 当前阶段：Rust 结构骨架（接口与基础安全机制已落盘，未完成执行器返回显式错误，不伪装成功）。

## 关键文件
- `crates/pangu-core/Cargo.toml`
- `crates/pangu-core/src/budget.rs`
- `crates/pangu-core/src/error.rs`
- `crates/pangu-core/src/event.rs`
- `crates/pangu-core/src/id.rs`
- `crates/pangu-core/src/lib.rs`
- `crates/pangu-core/src/message.rs`
- `crates/pangu-core/src/projection.rs`
- `crates/pangu-core/src/risk.rs`
- `crates/pangu-core/src/sink.rs`
- `crates/pangu-core/src/spec.rs`
- `crates/pangu-core/src/util.rs`

## 不变量
- 只依赖同层或更低层（L0）允许依赖，绝不反向依赖更高层。
- 副作用路径只能消费 `VerifiedAction`（若本 crate 不涉及执行则保持纯数据/只读）。
- `ProjectionFlags` 字段私有，外部只能构造 `derived: true, authoritative: false`。
- `RiskLevel` 排序从低到高：ReadOnly < Reversible < NeedsHuman < Destructive。

## 常见错误
- 绕过 `pangu-agent` 直接构造执行凭证，或在 `assess` 中做文件/网络/进程副作用。
- 在 map 中写入超出当前代码事实的能力声明，导致 `DESIGN.md#capability-matrix` 与实现漂移。
- 新增依赖时让低层 crate 反向依赖高层 crate；提交前必须跑架构不变量测试。

## 不要改什么
- 不要删除或放宽本 crate `lib.rs` 顶部契约中的安全承诺，除非先同步 `DESIGN.md` 演进规则评审。
- 不要引入 `.rlib` 运行时加载、默认放行策略、`NoAnswer` 同意语义或任何绕过 L1–L4 的旁路。
- 不要把派生投影改成无 `derived` / `authoritative` 标记的自证权威格式。
