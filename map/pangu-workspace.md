# pangu-workspace — 代码地图

- **层**：L0
- **一句话职责**：workspace 副本、unified diff 备案、revert/apply 与实验性 checkpoint 类型
- **crate 依赖**：`pangu-core`, `pangu-journal`
- **相关锚点**：`DESIGN.md#workspace-sandbox`、`DESIGN.md#checkpoint`、`GUIDES.md#checkpoint-recovery`

> 当前阶段：Rust 结构骨架（接口与基础安全机制已落盘，未完成执行器返回显式错误，不伪装成功）。

## 关键文件
- `crates/pangu-workspace/Cargo.toml`
- `crates/pangu-workspace/src/checkpoint.rs`
- `crates/pangu-workspace/src/copy.rs`
- `crates/pangu-workspace/src/diff.rs`
- `crates/pangu-workspace/src/lib.rs`

## 不变量
- 只依赖同层或更低层（L0）允许依赖，绝不反向依赖更高层。
- 副作用路径只能消费 `VerifiedAction`（若本 crate 不涉及执行则保持纯数据/只读）。
- `OperatorConfirmation` 只能由操作者代码路径显式构造，绝不作为工具参数。
- workspace 副本默认跳过 `.git`、`.pangu`、`target`，与 checkpoint 的 `exclude_roots` 规则独立。

## 常见错误
- 绕过 `pangu-agent` 直接构造执行凭证，或在 `assess` 中做文件/网络/进程副作用。
- 在 map 中写入超出当前代码事实的能力声明，导致 `DESIGN.md#capability-matrix` 与实现漂移。
- 新增依赖时让低层 crate 反向依赖高层 crate；提交前必须跑架构不变量测试。

## 不要改什么
- 不要删除或放宽本 crate `lib.rs` 顶部契约中的安全承诺，除非先同步 `DESIGN.md` 演进规则评审。
- 不要引入 `.rlib` 运行时加载、默认放行策略、`NoAnswer` 同意语义或任何绕过 L1–L4 的旁路。
- 不要把派生投影改成无 `derived` / `authoritative` 标记的自证权威格式。
