# pangu-tool-example — 代码地图

- **层**：L5
- **一句话职责**：静态插件 + cdylib/rlib 双 crate-type 与 C vtable 导出模板
- **crate 依赖**：`pangu-agent`, `pangu-boundary`, `pangu-core`, `pangu-goal`, `pangu-plugin`, `pangu-plugin-abi`, `pangu-plugin-host`
- **相关锚点**：`DESIGN.md#plugin-ecosystem`、`GUIDES.md#custom-plugin`、`GUIDES.md#plugin-abi`

> 当前阶段：Rust 结构骨架（接口与基础安全机制已落盘，未完成执行器返回显式错误，不伪装成功）。

## 关键文件
- `crates/pangu-tool-example/Cargo.toml`
- `crates/pangu-tool-example/src/lib.rs`
- `crates/pangu-tool-example/tests/example_loop.rs`

## 不变量
- 只依赖同层或更低层（L5）允许依赖，绝不反向依赖更高层。
- 副作用路径只能消费 `VerifiedAction`（若本 crate 不涉及执行则保持纯数据/只读）。
- 本 crate 的契约边界由 `lib.rs` 顶部 `//!` 承诺/不承诺定义；扩展行为须同步本文件与 DESIGN。

## 常见错误
- 绕过 `pangu-agent` 直接构造执行凭证，或在 `assess` 中做文件/网络/进程副作用。
- 在 map 中写入超出当前代码事实的能力声明，导致 `DESIGN.md#capability-matrix` 与实现漂移。
- 新增依赖时让低层 crate 反向依赖高层 crate；提交前必须跑架构不变量测试。

## 不要改什么
- 不要删除或放宽本 crate `lib.rs` 顶部契约中的安全承诺，除非先同步 `DESIGN.md` 演进规则评审。
- 不要引入 `.rlib` 运行时加载、默认放行策略、`NoAnswer` 同意语义或任何绕过 L1–L4 的旁路。
- 不要把派生投影改成无 `derived` / `authoritative` 标记的自证权威格式。
