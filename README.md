# Pangu Agent 盘古智能体

> 一个在显式边界内自主设定目标、使用插件、并对结果负责的 AI agent 运行时。

[![License](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![CI](https://github.com/pangu-cn/PanguAgent/actions/workflows/ci.yml/badge.svg)](https://github.com/pangu-cn/PanguAgent/actions/workflows/ci.yml)

> **状态**：v0.1 开发中。架构设计已完成（见 [`DESIGN.md`](DESIGN.md)），crate 骨架已建立；核心功能实现进行中。

## 它是什么 / 它不是什么

**是什么**：一个把"自主"拆成可审计步骤的运行时。模型只能**提议**——提议目标拆解、提议插件调用、提议记忆；所有副作用在 L1–L4 全部通过后由 `VerifiedAction` 触发。每次 run 自动把工作区拷贝到隔离副本，变更以 git 式 unified diff 备案进 Journal，支持显式回档。插件生态支持静态插件（Rust 结构）与动态插件（`cdylib` 原生库 / WASM 组件），全部走同一条 L1–L4 链。

**不是什么**（这些边界是刻意的，不是缺陷）：

- 不是 OS 沙箱本身：workspace 副本是**文件级隔离**；OS 级隔离由 `execution.runtime` 负责，`local` 下无 OS 隔离
- 不是无校验的插件平台：动态插件**默认关闭**，加载前做 hash / 签名 / ABI 版本 / spec 合法性校验；原生 `cdylib` 在进程内运行、无 OS 隔离，只有 WASM 插件受沙箱保护
- 不是 `.rlib` 加载器：`.rlib` 是编译期静态库，**不能被运行时 `load`**；动态插件必须是 `cdylib`（`.dll`/`.so`/`.dylib`）或 `.wasm`
- 不是备份工具：diff 备案用于审计与回档，不是全量备份；完整快照是 opt-in 的 checkpoint
- 不是多智能体编排框架：委派是受限 opt-in，深度 1，子 contract 不能加宽
- 不是"安全模式"：`--dangerously-unattended` 只是明确放弃人工确认

## 设计目标

十个能力按**核心 / 支撑**分组。核心三项是"能否自主"和"能否被信任"的分界线；支撑七项让核心能力可落地、可约束。G1–G5（诚实 / 可审计 / 不越界 / 成本有界 / 可嵌入）是贯穿所有能力的验收原则。

| # | 能力 | 级别 | 对应模块 | 验收标准 |
|---|---|---|---|---|
| ① | 自主目标生成与拆解 | **核心** | `pangu-goal` | 目标契约在 run 开始冻结，模型不能修改 |
| ③ | 世界模型与因果推理 | **核心** | `pangu-world` | 行动前可做反事实推演并记录依据 |
| ⑥ | 可解释决策与责任追溯 | **核心** | `pangu-audit` | 每个决策可回溯到规则、证据、置信度 |
| ② | 长期记忆与持续学习 | 支撑 | `pangu-memory` | 记忆是"提议"，接受/撤销由操作者完成 |
| ④ | 插件编排与具身行动 | 支撑 | `pangu-plugin` / `pangu-tools` | 插件调用必过 L1–L4，失败降级不 panic |
| ⑤ | 多智能体协作与谈判 | 支撑 | `pangu-collab` | 子 contract 从父派生，预算钳制，不可加宽 |
| ⑦ | 价值对齐与动态伦理约束 | 支撑 | `pangu-boundary` | 越界/不确定时 fail-closed，拒绝结果回灌模型 |
| ⑧ | 自我监控与元认知 | 支撑 | `pangu-metacog` | 超能力边界时主动求助或交还控制权 |
| ⑨ | 资源管理与经济性 | 支撑 | `pangu-budget` | 五闸门任一触顶即停，缺失价格不算免费 |
| ⑩ | 人机接口适应性 | 支撑 | `pangu-interface` | 关键决策点透明化，常规执行低打扰 |

## 有效边界：L1–L4

```text
GoalContract (L1)
      │
      ▼
Policy (L2) ──deny──▶ ToolBlocked + tool_result(is_error)
      │ allow/ask
      ▼
Sandbox (L3) ──拒绝──▶ ToolBlocked + tool_result(is_error)
      │ 通过
      ▼
Approval (L4) ──拒绝/超时──▶ ToolBlocked + tool_result(is_error)
      │ 明确允许
      ▼
ToolExecutor::execute(&VerifiedAction)   ← 静态 / 动态插件都在这里执行
      │
      ▼
证据回灌模型 → 下一次回合
```

> 这条链是整个系统的核心。README 里所有"默认关闭"的特性，要么是这条链的**扩展**（新插件、新 Provider、新审批模式），要么是这条链的**旁路**（workspace diff 查看、完整 checkpoint/rollback、eval、session replay）。没有任何特性可以绕过 L1–L4 直接产生副作用——**动态插件也不例外**。

- **L1** `GoalContract`：冻结工作区、roots、预算、审批模式、环境/网络限制。模型不能修改。
- **L2** `Policy`：deny 优先；非 deny 按配置顺序匹配；无匹配即 deny。
- **L3** `Sandbox`：canonical path、symlink、forbidden glob、roots、argv、出站 host。
- **L4** `Approval`：`Never` / `DestructiveAndAbove` / `Always`；`NoAnswer` 永不等于同意。

完整说明见 [`DESIGN.md#effective-boundary`](DESIGN.md#effective-boundary)。

## 工作区沙箱与差异审计

每次 run 开始时，Pangu 把声明的 workspace 拷贝到一个隔离副本，所有插件的 I/O 在副本内执行（L3 的 roots 指向副本）。副本内的每次变更以 unified diff 记录进 Journal，形成类似 git 的审计差异链。

- **自动拷贝**：run 开始 → workspace 副本（默认 `.pangu/workspace-<run>/`，遍历跳过 `.git/`、`.pangu/`、`target/`）
- **diff 备案**：每次 `write_file` 或命令副作用 → unified diff 事件 → Journal
- **查看**：`pangu workspace diff [--run RUN]` 只读展示
- **回档**：`pangu workspace revert --to <diff-seq>` 还原到某个备案点
- **合并**：`pangu workspace apply` 把副本变更合并回原工作区（需人工确认）

这层是**核心路径，默认开启**。它提供的是**文件级隔离 + 差异审计**，不是 OS 级隔离——后者由 `execution.runtime` 负责。两者正交。

**与完整 checkpoint/rollback 的区别**：workspace 副本 + diff 备案是核心、自动、每次运行都做；完整 checkpoint/rollback（快照、事务性回滚、CAS 校验、外部副作用账本）是 opt-in 的实验性增强，用于跨运行的恢复场景。两者不互相替代。

## 插件生态

**插件（plugin）** 是 Pangu 的能力单元：声明 schema、风险等级、资源需求，通过 `ToolExecutor` 协议执行副作用。插件有两种加载时机、三种形态，统一在 `PluginHost` 抽象下，**全部走 L1–L4**，且**默认拒绝**——操作者要写 policy 规则才算授权。

### 三种形态

| 形态 | 构建产物 | 加载方式 | 适用 | 沙箱强度 |
|---|---|---|---|---|
| **静态插件** | Rust 结构 | 编译进二进制，`ToolSet` 构造期注册 | 内置插件、操作者自编译插件 | 依赖 L1–L4；进程内 |
| **动态插件（原生）** | `cdylib`：`.dll` / `.so` / `.dylib` | `libloading` + 稳定 ABI 层 | 第三方分发、独立版本 | 依赖 L1–L4；进程内，无 OS 隔离 |
| **动态插件（WASM）** | `.wasm` 组件 | `wasmtime` + WIT 接口 | 不受信插件、跨平台统一分发 | L1–L4 + WASM 沙箱 |

三种形态对模型**完全透明**：模型看到的都是同一份 `ToolSpec`，调用都走 `ToolExecutor::execute(&VerifiedAction)`。

### 为什么不是 `.rlib`

`.rlib` 是 Rust 的**静态库**格式，设计目标是在**编译期**被 `rustc` 读取元数据并链接进最终二进制。它**不包含**可被操作系统动态加载器（`dlopen` / `LoadLibrary`）打开的入口点。因此：

- **`.rlib` 不能被运行时 `load`**——动态插件必须是 `cdylib` 或 `.wasm`
- `.rlib` 可以作为**源码形态**存在（便于集成测试、被其他 crate 依赖），再通过薄包装层编译成 `cdylib`
- 插件 crate 的 `Cargo.toml` 通常同时声明两者：

```toml
[lib]
crate-type = ["cdylib", "rlib"]
```

### 稳定 ABI 层

Rust 没有稳定 ABI。动态插件的边界**不使用 Rust trait object**，而是引入一个稳定层：

- **首选 `abi_stable`**（Rust-to-Rust）：`#[derive(StableAbi)]` + `#[export_root_module]`，加载期递归校验类型布局；不同 rustc 版本也能安全交互
- **备选**手写 C ABI vtable：`extern "C"` 入口返回 `#[repr(C)]` 函数表；支持任意语言编写插件
- **WASM**：通过 WIT 定义同一组接口，Component Model 提供类型化契约

### 全平台支持

`PluginHost` 把三种目标统一在一个接口下，平台差异在加载层消化：

| 平台 | 原生 `cdylib` | 加载器 | WASM |
|---|---|---|---|
| Windows | `.dll` | `libloading` | `wasmtime` |
| Linux | `.so` | `libloading` | `wasmtime` |
| macOS | `.dylib` | `libloading` | `wasmtime` |

### 加载校验

动态插件**默认关闭**（`plugins.allow_dynamic = false`）。加载前按顺序校验，任一失败即拒绝并记 `PluginRejected` 事件：

1. **hash**：文件 SHA-256 与 lock 记录一致
2. **签名**（可选）：配置 ed25519 公钥时校验；未配置则如实标注 `unsigned`
3. **ABI 版本**：不匹配**拒绝**而非尝试兼容
4. **spec 合法性**：同名 / 描述空泛 / schema 开放 / spec-capability 不一致 → 拒绝
5. **风险声明**：进 `ToolSpec`，调用时照常过 L2/L4

### 与 Skill 的关系

**Skill 是调用插件的模板**：它承载"如何组合使用已有插件"的判断，不实现任何能力本身。

- Skill 必须声明它依赖的插件（`## Toolchain first` 段点名）；**不得成为任何能力的唯一实现路径**
- Skill 点名的是**插件名**，不是插件形态——静态、原生 `cdylib`、WASM 对 Skill 透明
- Skill 是只读文本，模型经 `read_skill` 读取；**没有执行原语**——模型执行任何动作仍走插件 + L1–L4
- Skill 安装生成逐文件 SHA-256 的 lock，运行时重算 hash，被改的包拒载并发 `Note` 事件

一句话：**插件是能力，Skill 是能力的用法**。

## 能力模块分层

| 层 | crate | 职责 | 依赖 |
|---|---|---|---|
| **L0 基础** | `pangu-core` | 消息、事件、错误、JSON/glob、ID | — |
| | `pangu-journal` | append-only 哈希链日志、回放、篡改检测 | core |
| | `pangu-workspace` | workspace 副本、diff 备案、revert/apply | core, journal |
| **L1 认知** | `pangu-goal` | 目标生成/拆解/优先级、`GoalContract` | core |
| | `pangu-world` | 世界模型、因果推理、反事实预测 | core |
| | `pangu-memory` | 长期记忆、经验提炼、技能迁移 | core, journal |
| **L2 治理** | `pangu-boundary` | L1–L4 边界链、价值对齐、动态请示 | goal, core |
| | `pangu-budget` | 资源管理、经济性、五闸门 | core |
| | `pangu-metacog` | 自我监控、元认知、置信度、能力边界 | memory, core |
| **L3 行动** | `pangu-plugin` | 插件 trait、`PluginHost` 抽象、注册表、构造期校验 | boundary, core |
| | `pangu-plugin-abi` | 稳定 ABI 契约（`abi_stable` 类型 / C vtable / WIT）、版本协商 | core |
| | `pangu-plugin-host` | 动态加载器（`libloading` + `wasmtime`）、hash/签名校验 | plugin-abi, core |
| | `pangu-tools` | 内置静态插件实现（read_file 等） | plugin, boundary, core |
| | `pangu-skill` | Skill 模板、索引注入、hash 锁定、只读读取 | plugin, core |
| | `pangu-agent` | 运行循环、`VerifiedAction`、Provider 协议 | plugin, tools, budget, metacog, world, workspace |
| | `pangu-collab` | 多智能体协作、谈判、信任 | agent |
| **L4 审计接口** | `pangu-audit` | 可解释决策、责任追溯、`explain` 报告 | journal, agent |
| | `pangu-interface` | 人机接口、透明度调节、低打扰 | audit, agent |
| **L5 应用** | `pangu` (CLI) | 配置加载、子命令 | 全部 |
| | `pangu-desktop` | egui 桌面端，同一 L1–L4 链 | 全部 |
| | `pangu-tool-example` | 静态插件 + 动态 `cdylib` 插件示例 | agent, plugin-host |

**架构不变量**：

1. `pangu-agent` 是**唯一**的模型回合编排和 `VerifiedAction` 创建入口。
2. 任何副作用适配器只能接收 `VerifiedAction`，不能接收裸 `ToolCall`；**静态插件、原生 `cdylib` 插件、WASM 插件三者无一例外**。
3. `pangu-audit` 只读 `journal`，不参与决策；解释是**事后投影**，不是事前授权。

完整分层与职责边界见 [`DESIGN.md#architecture`](DESIGN.md#architecture)。

## 快速开始

需要 Rust ≥ 1.82。四条命令覆盖"看边界 → 导配置 → 跑 demo → 真实运行"：

```bash
# 1. 查看编译进程序的默认边界、预算和规则（不发模型请求、不执行插件）
cargo run -q -p pangu -- doctor

# 2. 导出可编辑配置
cargo run -q -p pangu -- config --file boundary.toml

# 3. 无 API key 的 scripted demo（读取 Cargo.toml 并完成）
cargo run -q -p pangu -- --demo

# 4. 真实运行（配置中需填 model 与价格）
OPENAI_API_KEY=... cargo run -q -p pangu -- --config boundary.toml run "列出项目根目录下的 Rust 文件"
```

默认运行写入 `.pangu/journal-<timestamp>.jsonl`（脱敏、哈希链）与 `.pangu/workspace-<run>/`（副本 + diff 备案）。`--dry-run` 只打印有效配置。

## 能力矩阵

| 能力 | 默认 | 开关 | 状态 |
|---|---|---|---|
| L1–L4 边界链 | 开 | — | 骨架（目标：核心） |
| workspace 副本 + diff 备案 | 开 | — | 骨架（目标：核心） |
| 内置静态插件（read/list/search/write/http/run/git/verify） | 开 | — | 骨架（目标：核心） |
| 上下文组装（强制集 + 摘要 + omit） | 开 | — | 骨架（目标：核心） |
| 静态插件（Rust 结构） | 开 | `ToolSet` 注册 | 骨架（目标：稳定） |
| 动态插件（原生 `cdylib`） | 关 | `plugins.allow_dynamic` | 骨架（目标：稳定） |
| 动态插件（WASM） | 关 | `plugins.allow_dynamic` | 骨架（目标：稳定） |
| 对话持久化 | 关 | `conversation.enabled` | 骨架（目标：稳定） |
| 验证命令 `verify` | 关 | `[verify] command` | 骨架（目标：稳定） |
| Plan/Act 逐步审批 | 关 | `goal.plan_first` | 骨架（目标：稳定） |
| OS 级沙箱 | 关（local 默认） | `execution.runtime` | 骨架（目标：稳定） |
| 内置浏览器 | 关 | `browser.enabled` | 骨架（目标：稳定） |
| Skill 注册表 | 关 | `skills.enabled` | 骨架（目标：稳定） |
| 记忆候选队列 | 关 | `memory.enabled` | 骨架（目标：稳定） |
| 子 Agent 委派 | 关 | `boundary.allow_delegation` | 骨架（目标：稳定） |
| Provider fallback | 关 | `[[model.fallback]]` | 骨架（目标：稳定） |
| 交付物验收 | 关 | `[[goal.deliverable]]` | 骨架（目标：稳定） |
| 评测 profile | 关 | `[eval] profile` | 骨架（目标：稳定） |
| 完整 checkpoint/rollback | 关 | `checkpoint.enabled` | 类型骨架（目标：实验性 opt-in） |

当前代码处于 **Rust 结构骨架阶段**：上表括号内的“目标”是 v0.1 设计成熟度，不是当前完成声明。基础主链与局部安全机制已有测试，未接线执行器显式失败；权威状态说明同步维护在 [`DESIGN.md#capability-matrix`](DESIGN.md#capability-matrix)。

## 内置插件

| 插件 | 作用 | 声明风险 | 备注 |
|---|---|---|---|
| `read_file` | 读取有界 UTF-8 文件 | `read_only` | 读取前经 L3 |
| `list_dir` | 列出目录 | `read_only` | 跳过越界/禁止项 |
| `search` | 搜索 UTF-8 文本 | `read_only` | 有深度/结果/输出上限 |
| `write_file` | 创建或替换工作区副本内文件 | `reversible` | 变更以 diff 备案；不是备份 |
| `http_fetch` | 有界 HTTP `GET` | `needs_human` | 仅 allow-list host；禁重定向和私网 |
| `run_command` | 无 shell 的只读命令 allow-list | `needs_human` | 不提供通用 shell |
| `git_diff` | 只读 `git diff/status/log/show` | `read_only` | 白名单子命令 + 相对路径 |
| `verify` | 运行预声明验证命令 | `needs_human` | 命令来自 `[verify] command` |
| `commit_lint` | 检查提交信息草稿 | `read_only` | 纯文本、无 I/O、确定性 |
| `redact` | 用运行时同一脱敏器检查文本 | `read_only` | "没有命中"不等于"安全" |
| `begin_act` | 结束只读 plan 阶段 | 控制调用 | 不执行动作、不过闸门 |
| `submit_plan` | 记录任务清单 | 控制调用 | 纯数据、不授权 |
| `finish` | 提交运行状态 | 控制调用 | `complete` 需成功证据 |

`run_command` 仅允许 `pwd/cat/ls/head/tail/grep/wc/sort/uniq/diff/md5sum/sha256sum` 及受限参数。`http_fetch` 当前仅 GET。`verify` 的整条命令在启动时冻结进 contract，每次调用需人工批准。

## 配置模型

最小配置（`boundary.toml`）：

```toml
[workspace]
root = "."

[model]
provider = "deepseek"        # 使用注册表预设（`pangu models list` 查看）
model = "deepseek-chat"      # 已知模型自动获得价格与能力

[execution]
profile = "local"            # local（默认）| container | remote
runtime = "local"            # local / auto / oci / gvisor / firecracker

[boundary]
allow_delegation = false

[plugins]
allow_dynamic = false        # 动态插件默认关闭

[budget]
max_turns = 30
max_cost_usd = 1.0
```

`profile` 是审计声明（"我认为它跑在容器里"），`runtime` 是强制（"它真的跑在哪个边界里"）。声明非 `local` 后 Pangu 会**真正探测**，失败即拒绝执行，**不存在退回宿主机**的路径。

规则：**价格表只在 `model.provider` 显式命名时生效**；显式配置永远覆盖预设；未知 provider / 缺 key / 不支持工具 / 预算超 context 均在启动时 fail-closed。

完整配置见 [`DESIGN.md#config`](DESIGN.md#config)；各 opt-in 能力配置见 [`GUIDES.md`](GUIDES.md)。

## 扩展点

### 静态插件

```rust
let tools = ToolSet::new(vec![Arc::new(MyPlugin::new())])?
    .with_executor(Arc::new(toolkit))?;
let agent = Agent::new(contract, policy, sandbox, provider, Arc::new(tools), approval, sink)?;
```

插件声明自己的 schema 与风险，调用照常走 L1–L4，且**默认拒绝**——操作者要写 policy 规则才算授权。模板见 [`crates/pangu-tool-example`](crates/pangu-tool-example)。

### 动态插件

```bash
pangu plugin install ./my_plugin.so --lock plugins.lock
pangu plugin list
pangu plugin verify --lock plugins.lock
```

加载时按 hash → 签名（可选）→ ABI 版本 → spec 合法性 → 风险声明 顺序校验。原生 `cdylib` 在进程内运行、**无 OS 隔离**；WASM 插件受 WASM 沙箱约束。两种形态加载后与静态插件在 `ToolSet` 里无差别对待。

完整步骤见 [`GUIDES.md#custom-plugin`](GUIDES.md#custom-plugin)、[`GUIDES.md#plugin-abi`](GUIDES.md#plugin-abi)、[`GUIDES.md#wasm-plugin`](GUIDES.md#wasm-plugin)。

### Provider

当前实现 `OpenAiCompatibleProvider`（`POST {base_url}/chat/completions`）。CLI 的 API key 只从 `model.api_key_env` 环境变量读取，不接受 TOML 明文。Provider fallback 默认关闭，声明后按序尝试，每次切换发 `ProviderSwitched` 事件，**永不静默**。

### Skill / 记忆 / 委派

三者都是 opt-in，且都遵守同一条原则——**模型只能提议，操作者决定是否接受**。Skill 是调用插件的模板，必须点名依赖的插件；记忆候选队列的接受/撤销只能由 `pangu memory` 完成；子 Agent 的 contract 从父派生且不能加宽。

## 审计与可观测性

- **Journal**：append-only JSONL，带序号、前向哈希、篡改检测。`pangu events read PATH --verify` 重算哈希链，失败在打印任何记录前以非零退出。
- **workspace diff**：`pangu workspace diff` 只读展示副本内变更；`pangu workspace revert` 显式回档到某个备案点——**不能由模型用自然语言或裸路径触发**。
- **插件事件**：`PluginLoaded` / `PluginRejected` / `PluginUnloaded` 进同一 Journal，带插件名、形态（static / native / wasm）、hash、签名状态、ABI 版本。
- **`pangu explain`**：不执行任何副作用，回答"如果发起这个动作，边界会怎么判"。永远带 `advisory: true` / `authoritative: false`——真实运行会重新求值一切。
- **`pangu session tree / replay`**：只读导航与对话重建，**不恢复工作区**（那是 `workspace revert` 或 `rollback` 的职责）。
- **`pangu artifact inspect`**：只读检查器，不创建/修复/删除/重试，只报可验证状态与事故证据。

`pangu events` 是稳定 NDJSON 投影（`pangu-stream/1`），每条带 `derived: true` / `authoritative: false`，只通过 `origin` 回指 Journal。审计权威始终是带哈希链的 Journal。

完整说明见 [`DESIGN.md#audit`](DESIGN.md#audit)。

## 开发与验证

```bash
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo run -q -p pangu -- --demo
./scripts/check-map.sh
./scripts/check-anchors.sh
```

Provider 集成测试使用本地 TCP mock server，不依赖外部网络或 API key；CI 在 Linux 和 Windows 执行同一组验证命令。

添加插件时实现 `ToolExecutor::specs/assess/execute`：`assess` 只能解析和声明资源，`execute` 必须使用传入的 `VerifiedAction`，并为成功结果提供有界 evidence。**不要**尝试加载 `.rlib`——它不是可运行时加载的格式。不要让 provider 或外部调用者直接执行未验证的模型调用。

## 文档

| 主题 | 文档 |
|---|---|
| 用户入口 | 本文件 |
| 设计文档 | [`DESIGN.md`](DESIGN.md) |
| 操作指南 | [`GUIDES.md`](GUIDES.md) |
| 安全边界 | [`SECURITY.md`](SECURITY.md) |
| 代码地图 | [`AGENT-MAP.md`](AGENT-MAP.md) |
| AI 工作规则 | [`AGENTS.md`](AGENTS.md) |
| 贡献流程 | [`CONTRIBUTING.md`](CONTRIBUTING.md) |
| 变更记录 | [`CHANGELOG.md`](CHANGELOG.md) |

## License

MIT License - see [LICENSE](LICENSE)

**维护者**：pangu-cn　**版本**：v0.1.0（开发中）
