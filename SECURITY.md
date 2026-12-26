# SECURITY — 安全边界与漏洞报告

## 报告漏洞

**不要**在公开 issue 里报告安全问题。发送到维护者邮箱（见 `Cargo.toml` 的 `authors` 字段），标题以 `[SECURITY]` 开头。

包含：影响范围、复现步骤、受影响版本、是否已公开。我们会在 72 小时内确认收到，并在修复后披露。

## 安全边界是什么

Pangu 的安全承诺是**显式边界**：模型只能提议，副作用在 L1–L4 全部通过后由 `VerifiedAction` 触发。

- **L1** `GoalContract` 在 run 开始冻结，模型不能修改
- **L2** `Policy` deny 优先；无匹配即 deny
- **L3** `Sandbox` 检查 canonical path / symlink / glob / roots / argv / 出站 host
- **L4** `Approval` 的 `NoAnswer` 永不等于同意
- **Journal** append-only 哈希链，带篡改检测

## 安全边界不是什么

这些是**刻意**的边界，不是缺陷：

- **不是 OS 沙箱本身**：`execution.runtime = "local"`（默认）只有应用层闸门，**无 OS 隔离**
- **原生 `cdylib` 插件在进程内运行、无 OS 隔离**：插件崩溃可能拖垮宿主，恶意插件可直接访问宿主内存。这是操作者的信任决策
- **WASM 插件是唯一在进程内仍有隔离层的形态**
- **动态插件默认关闭**：`plugins.allow_dynamic = false`；加载前做 hash → 签名 → ABI 版本 → spec 合法性 → 风险声明五步校验
- **不是 `.rlib` 加载器**：`.rlib` 不能运行时加载
- **`--dangerously-unattended` 不是安全模式**：它只是明确放弃人工确认
- **`pangu explain` 不是授权**：它永远带 `advisory: true` / `authoritative: false`；真实运行会重新求值一切
- **`pangu events` 不是审计权威**：它是投影（`derived: true` / `authoritative: false`）；审计权威是带哈希链的 Journal
- **workspace 副本是文件级隔离，不是 OS 隔离**
- **Firecracker runtime 当前刻意不可用**：声称一个从不启动的微 VM 比诚实报不可用更危险

## 关键信任假设

- **操作者配置即授权**：policy 规则、`extra_readonly_commands`、`plugins.verify_key` 都是操作者的断言，Pangu 不验证其真实性
- **插件来源可信度由操作者承担**：原生 `cdylib` 无隔离；不受信插件应使用 WASM 形态
- **模型不可信**：模型只能产生 `ToolCall`，不能修改 `GoalContract`、不能绕过 `Policy`、不能直接产生副作用
- **审批不可复用**：对话快照恢复后，第一轮拿到过的审批不会带进第二轮

## 支持的版本

安全修复只对最新 minor 版本提供。v0.1.x 期间只维护最新 patch。

## 相关文档

- 边界规范：[`DESIGN.md#effective-boundary`](DESIGN.md#effective-boundary)
- 非目标与已知限制：[`DESIGN.md#non-goals`](DESIGN.md#non-goals)
- 插件 ABI 与隔离：[`GUIDES.md#plugin-abi`](GUIDES.md#plugin-abi)