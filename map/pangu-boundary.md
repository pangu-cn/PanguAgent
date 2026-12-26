# pangu-boundary — 代码地图

- **层**：L2
- **一句话职责**：L1–L4 边界链、配置模型、Policy deny-first、Sandbox 与 Approval
- **crate 依赖**：`pangu-core`, `pangu-goal`
- **相关锚点**：`DESIGN.md#effective-boundary`、`DESIGN.md#approval`、`DESIGN.md#config`

> 当前阶段：Rust 结构骨架（接口与基础安全机制已落盘，未完成执行器返回显式错误，不伪装成功）。

## 关键文件
- `crates/pangu-boundary/Cargo.toml`
- `crates/pangu-boundary/src/approval.rs`
- `crates/pangu-boundary/src/config.rs`
- `crates/pangu-boundary/src/gate.rs`
- `crates/pangu-boundary/src/lib.rs`
- `crates/pangu-boundary/src/policy.rs`
- `crates/pangu-boundary/src/runtime.rs`
- `crates/pangu-boundary/src/sandbox.rs`
- `crates/pangu-boundary/tests/boundary.rs`

## 不变量
- 只依赖同层或更低层（L2）允许依赖，绝不反向依赖更高层。
- 副作用路径只能消费 `VerifiedAction`（若本 crate 不涉及执行则保持纯数据/只读）。
- deny 优先，非 deny 按配置顺序，无匹配即 deny；allow 的 path/host 目标必须全部匹配。
- `NoAnswer` / `TimedOut` 永不等于同意；非 local runtime 探测失败不回退宿主机。
- Policy 评估不执行副作用；本 crate 不构造 VerifiedAction。

## 常见错误
- 绕过 `pangu-agent` 直接构造执行凭证，或在 `assess` 中做文件/网络/进程副作用。
- 在 map 中写入超出当前代码事实的能力声明，导致 `DESIGN.md#capability-matrix` 与实现漂移。
- 新增依赖时让低层 crate 反向依赖高层 crate；提交前必须跑架构不变量测试。

## 不要改什么
- 不要删除或放宽本 crate `lib.rs` 顶部契约中的安全承诺，除非先同步 `DESIGN.md` 演进规则评审。
- 不要引入 `.rlib` 运行时加载、默认放行策略、`NoAnswer` 同意语义或任何绕过 L1–L4 的旁路。
- 不要把派生投影改成无 `derived` / `authoritative` 标记的自证权威格式。
