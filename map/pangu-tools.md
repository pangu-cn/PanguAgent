# pangu-tools — 代码地图

- **层**：L3
- **一句话职责**：内置静态插件 schema、assess 资源声明与 VerifiedAction 执行
- **crate 依赖**：`pangu-boundary`, `pangu-core`, `pangu-plugin`
- **相关锚点**：`DESIGN.md#capability-matrix`、`GUIDES.md#custom-plugin`、`GUIDES.md#verify`、`GUIDES.md#browser`

> 当前阶段：Rust 结构骨架（接口与基础安全机制已落盘，未完成执行器返回显式错误，不伪装成功）。

## 关键文件
- `crates/pangu-tools/Cargo.toml`
- `crates/pangu-tools/src/browser.rs`
- `crates/pangu-tools/src/control.rs`
- `crates/pangu-tools/src/fs_tools.rs`
- `crates/pangu-tools/src/lib.rs`
- `crates/pangu-tools/src/net_exec.rs`
- `crates/pangu-tools/src/text_tools.rs`
- `crates/pangu-tools/src/util.rs`

## 不变量
- 只依赖同层或更低层（L3）允许依赖，绝不反向依赖更高层。
- 副作用路径只能消费 `VerifiedAction`（若本 crate 不涉及执行则保持纯数据/只读）。
- `assess` 只解析参数；文件工具二次校验根目录并拒绝 `.pangu/`。
- `http_fetch` 禁重定向；`run_command` 无 shell；`verify` 命令为空时不生成 ToolSpec。

## 常见错误
- 绕过 `pangu-agent` 直接构造执行凭证，或在 `assess` 中做文件/网络/进程副作用。
- 在 map 中写入超出当前代码事实的能力声明，导致 `DESIGN.md#capability-matrix` 与实现漂移。
- 新增依赖时让低层 crate 反向依赖高层 crate；提交前必须跑架构不变量测试。

## 不要改什么
- 不要删除或放宽本 crate `lib.rs` 顶部契约中的安全承诺，除非先同步 `DESIGN.md` 演进规则评审。
- 不要引入 `.rlib` 运行时加载、默认放行策略、`NoAnswer` 同意语义或任何绕过 L1–L4 的旁路。
- 不要把派生投影改成无 `derived` / `authoritative` 标记的自证权威格式。
