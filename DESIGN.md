# DESIGN — Pangu Agent 设计文档

> 单文件设计文档。给维护者与 AI 助手读。用户入口在 [`README.md`](README.md)，操作指南在 [`GUIDES.md`](GUIDES.md)，安全边界在 [`SECURITY.md`](SECURITY.md)，代码定位在 [`AGENT-MAP.md`](AGENT-MAP.md)。
>
> **锚点约定**：每个主章节带显式 `<a id="…">`。`AGENT-MAP.md` 和 `map/*.md` 里的引用必须指向已存在的锚点；删改锚点视为破坏性变更。
>
> **设计决策的理由内联在对应章节**——不再单独维护决策记录文件。每节的"为什么"和"是什么"在同一个地方。

## 目录

- [设计目标](#design-goals)
- [有效边界：L1–L4](#effective-boundary)
- [L4 审批模式](#approval)
- [工作区沙箱与差异审计](#workspace-sandbox)
- [插件生态](#plugin-ecosystem)
- [架构分层](#architecture)
- [能力矩阵与状态](#capability-matrix)
- [Checkpoint / Rollback](#checkpoint)
- [受限子 Agent 委派](#delegation)
- [配置模型与启动期校验](#config)
- [审计与可观测性](#audit)
- [演进规则](#evolution-rules)
- [已知限制与非目标](#non-goals)

---

<a id="design-goals"></a>
## 设计目标

五个目标 G1–G5 贯穿所有章节，是验收原则而非宣传语。

| ID | 目标 | 验收标准 | 主要机制 |
|---|---|---|---|
| **G1** | 诚实 | 无成功证据不能 `complete` | `finish` 控制调用 + 交付物验收闸门 |
| **G2** | 可审计 | 事件带序号、前向哈希、篡改检测 | Journal JSONL + `events --verify` |
| **G3** | 自主不越界 | 工具必过 L1–L4，拒绝结果回灌模型 | `GoalContract` / `Policy` / `Sandbox` / `Approval` |
| **G4** | 成本有界 | 五个预算闸门任一触顶即停 | turns / input / output / cost / wall-clock |
| **G5** | 可嵌入 | 无全局状态 | `pangu-agent` 库 API + `Agent::new(...)` 显式注入 |

十个能力按**核心 / 支撑**分组，核心三项是"能否自主"和"能否被信任"的分界线：

| # | 能力 | 级别 | 对应 crate |
|---|---|---|---|
| ① | 自主目标生成与拆解 | **核心** | `pangu-goal` |
| ③ | 世界模型与因果推理 | **核心** | `pangu-world` |
| ⑥ | 可解释决策与责任追溯 | **核心** | `pangu-audit` |
| ② | 长期记忆与持续学习 | 支撑 | `pangu-memory` |
| ④ | 插件编排与具身行动 | 支撑 | `pangu-plugin` / `pangu-tools` |
| ⑤ | 多智能体协作与谈判 | 支撑 | `pangu-collab` |
| ⑦ | 价值对齐与动态伦理约束 | 支撑 | `pangu-boundary` |
| ⑧ | 自我监控与元认知 | 支撑 | `pangu-metacog` |
| ⑨ | 资源管理与经济性 | 支撑 | `pangu-budget` |
| ⑩ | 人机接口适应性 | 支撑 | `pangu-interface` |

---

<a id="effective-boundary"></a>
## 有效边界：L1–L4

**为什么这样设计**：模型只能"提议"，不能"决定"。任何副作用必须经过四层闸门，且每层的拒绝都以 `tool_result(is_error)` 回灌给模型——这样模型能感知拒绝并调整，而不是撞墙无反馈。整个系统"自主"的承诺是**有界自主**，不是"尽量完成"。

所有默认关闭的特性，要么是这条链的**扩展**（新插件、新 Provider、新审批模式），要么是这条链的**旁路**（workspace diff 查看、完整 checkpoint/rollback、eval、session replay）。没有任何特性可以绕过 L1–L4 直接产生副作用——**动态插件也不例外**。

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
ToolExecutor::execute(&VerifiedAction)
      │
      ▼
证据回灌模型 → 下一次回合
```

### L1 — GoalContract

一次 run 开始时冻结，**模型不能修改**：

- workspace 根目录与 roots
- 预算（五闸门初值）
- 审批模式
- 环境与网络限制
- 冻结的验证命令、技能索引、插件集

**为什么冻结**：如果模型能在运行时改 contract，"边界"就没有意义。冻结发生在 run 开始，之后任何试图修改的代码路径都是 bug。

### L2 — Policy

- **deny 规则优先**
- 非 deny 规则按配置顺序匹配
- **没有匹配规则就是 deny**
- allow 规则的多 path / host 目标必须**全部**匹配
- 模型不能声明"我允许"，策略由操作者配置

**为什么 deny 优先 + 无匹配即 deny**：默认拒绝比默认允许更安全。操作者需要显式授权每一条能力；忘记配置不会意外放行。

### L3 — Sandbox

相对路径以 workspace 为基准（指向 workspace 副本，不是原工作区）。检查项：

- canonical path、symlink 解析
- forbidden glob
- roots 边界
- argv（程序名 + flag 白名单）
- 环境变量
- 出站 host

路径比较**必须**先 canonical；用未 canonical 的路径做比较是安全 bug。

**为什么 L3 指向副本**：如果工具直接在原工作区操作，失败不可恢复。副本 + diff 备案（见下）让每次 run 的变更可追溯、可回档。

### L4 — Approval

细节见下一节。

### 执行

模型只能产生 `ToolCall`；副作用适配器只能接收 `VerifiedAction`。

**不变量**：`pangu-agent` 是唯一的 `VerifiedAction` 创建入口；任何副作用适配器只能接收 `VerifiedAction`，不能接收裸 `ToolCall`。

---

<a id="approval"></a>
## L4 审批模式

| 模式 | 语义 |
|---|---|
| `Never` | 不需要人工确认；但 L2/L3 仍然运行 |
| `DestructiveAndAbove` | 仅破坏性及以上风险需确认 |
| `Always` | 每个需审批的动作都确认 |

**关键规则**：

- `NoAnswer` **永不等于同意**——无人值守时的超时/无输入一律 fail-closed
- `--dangerously-unattended` 把模式设为 `Never`，使用 fail-closed 的 `Unattended` handler，并在 `RunStarted` 元数据记 `unattended=true`
- 它不是安全模式，只是明确放弃人工确认；读-only 动作仍须通过其它闸门

**为什么 `NoAnswer` 永不等于同意**：默认同意会在无人值守场景下让所有破坏性动作静默通过——这是最危险的失效模式。fail-closed 让"忘记审批"变成"拒绝执行"而不是"放行"。

**桌面端的 L4**：`pangu-desktop` 的确认由界面模态完成——拒绝 / 允许一次，**没有"全部允许"**；关闭窗口视为拒绝；超时 fail closed。没有"全部允许"是刻意的——单次审批不能泄漏到后续动作。

**Plan/Act 逐步审批**（opt-in，`goal.plan_first = true`）：

- 运行从**只读 plan 阶段**开始：风险高于 `read_only` 的动作在进任何闸门前被拒绝，回灌信息指向 `begin_act`
- 模型通过 `begin_act` 进入 act 阶段（发 `PhaseChanged` 事件）
- `begin_act` **不执行任何动作、不是授权**；act 阶段的每个变更动作仍逐项走 L1–L4
- `write_file` 的审批请求带**有界、脱敏的 unified diff**

**为什么 plan/act 分离**：让模型先只读探索、形成计划、再开始变更。`begin_act` 不是"一键授权所有"，只是"进入可以请求变更的阶段"——每个变更动作仍然逐项审批。

---

<a id="workspace-sandbox"></a>
## 工作区沙箱与差异审计

**为什么这样设计**：文件级隔离 + 差异审计应该是**核心路径**，而不是 opt-in 增强。如果每次 run 的变更没有可追溯的 diff 链，失败后无法回档、审计无法回答"这一步改了什么"。这层默认开启，与 OS 级沙箱（`execution.runtime`）正交。

每次 run 开始时，Pangu 把声明的 workspace 拷贝到一个隔离副本，所有插件的 I/O 在副本内执行（L3 的 roots 指向副本）。副本内的每次变更以 unified diff 记录进 Journal，形成类似 git 的审计差异链。

### 核心行为（默认开启）

- **自动拷贝**：run 开始 → workspace 副本（`.pangu/workspace-<run>/`）；副本遍历默认跳过 `.git/`、`.pangu/` 与 `target/`，避免自复制与构建产物膨胀
- **diff 备案**：每次 `write_file` 或命令副作用 → unified diff 事件 → Journal
- **查看**：`pangu workspace diff [--run RUN]` 只读展示
- **回档**：`pangu workspace revert --to <diff-seq>` 还原到某个备案点
- **合并**：`pangu workspace apply` 把副本变更合并回原工作区（需人工确认）

**回档不能由模型用自然语言或裸路径触发**——只能由操作者显式调用 CLI 或 typed API。模型可以请求"查看 diff"，但不能请求"回档"。

### 隔离的边界（诚实标注）

这层提供的是**文件级隔离 + 差异审计**，**不是 OS 级隔离**。后者由 `execution.runtime` 负责。两者正交：

| 组合 | 文件隔离 | OS 隔离 |
|---|---|---|
| workspace 副本 + `local` runtime | ✓ | ✗ |
| workspace 副本 + `oci` runtime | ✓ | ✓ |
| workspace 副本 + `gvisor` runtime | ✓ | ✓（更强） |
| workspace 副本 + `firecracker` | ✓ | ✓（但当前刻意不可用） |

### 与完整 checkpoint/rollback 的区别

| | workspace 副本 + diff 备案 | 完整 checkpoint/rollback |
|---|---|---|
| 触发 | 每次 run 自动 | 显式 `--checkpoint` 或配置 |
| 范围 | 文件级差异 | 快照 + CAS + 事务性回滚 + 外部副作用账本 |
| 状态 | **核心，默认开启** | **实验性 opt-in** |
| 用途 | 审计与回档 | 跨运行的恢复场景 |

两者不互相替代。完整 checkpoint/rollback 见下方同名章节。

---

<a id="plugin-ecosystem"></a>
## 插件生态

**为什么这样设计**：能力的第一形态是插件，Skill 只是插件的调用模板。插件分三形态是因为"全平台 + 可信度"有两个不同维度——静态插件（编译期注册）适合内置；原生 `cdylib` 适合第三方但无隔离；WASM 适合不受信但一份字节码跨平台。三者统一在 `PluginHost` 下，对模型完全透明。

**插件（plugin）** 是 Pangu 的能力单元：声明 schema、风险等级、资源需求，通过 `ToolExecutor` 协议执行副作用。

### 三种形态

| 形态 | 构建产物 | 加载方式 | 适用 | 沙箱强度 |
|---|---|---|---|---|
| **静态插件** | Rust 结构 | 编译进二进制，`ToolSet` 构造期注册 | 内置插件、操作者自编译插件 | 依赖 L1–L4；进程内 |
| **动态插件（原生）** | `cdylib`：`.dll` / `.so` / `.dylib` | `libloading` + 稳定 ABI 层 | 第三方分发、独立版本 | 依赖 L1–L4；进程内，**无 OS 隔离** |
| **动态插件（WASM）** | `.wasm` 组件 | `wasmtime` + WIT 接口 | 不受信插件、跨平台统一分发 | L1–L4 + **WASM 沙箱** |

三种形态对模型**完全透明**：模型看到的都是同一份 `ToolSpec`，调用都走 `ToolExecutor::execute(&VerifiedAction)`。

### 为什么不是 `.rlib`

`.rlib` 是 Rust 的**静态库**格式，设计目标是在编译期被 `rustc` 读取元数据并链接进最终二进制。它**不包含**可被操作系统动态加载器（`dlopen` / `LoadLibrary`）打开的入口点。

- **`.rlib` 不能被运行时 `load`**——动态插件必须是 `cdylib` 或 `.wasm`
- `.rlib` 可以作为**源码形态**存在（便于集成测试、被其他 crate 依赖），再通过薄包装层编译成 `cdylib`
- 插件 crate 的 `Cargo.toml` 通常同时声明两者：

```toml
[lib]
crate-type = ["cdylib", "rlib"]
```

### 稳定 ABI 层

Rust 没有稳定 ABI：`repr(Rust)` 布局未指定，符号修饰是编译器特有的。因此动态插件的边界**不使用 Rust trait object**，而是引入一个稳定层。两种方案，语义等价：

**首选：`abi_stable`（Rust-to-Rust）**

- 用 `#[derive(StableAbi)]` 为类型断言 FFI 安全
- 插件用 `#[export_root_module]` 导出含函数表的稳定模块
- 宿主在调用任何函数**之前**递归校验所有类型的 ABI 兼容性；不兼容直接拒绝
- 即使宿主和插件用不同版本的 rustc 编译也能安全交互

**备选：手写 C ABI vtable**

- 插件导出 `extern "C"` 入口，返回 `#[repr(C)]` 函数表
- 宿主用 `libloading` 找到符号，完成注册
- 插件可用任意支持 C ABI 的语言编写
- ABI 兼容性检查由宿主自行负责

**WASM**：通过 WIT 定义同一组接口，Component Model 提供类型化契约；`wasmtime` 负责编组与沙箱。

三者在语义上等价：`specs` / `assess` / `execute` / `free`。

### 全平台支持

`PluginHost` 把三种目标统一在一个接口下，平台差异在加载层消化：

| 平台 | 原生 `cdylib` | 加载器 | WASM |
|---|---|---|---|
| Windows | `.dll` | `libloading` | `wasmtime` |
| Linux | `.so` | `libloading` | `wasmtime` |
| macOS | `.dylib` | `libloading` | `wasmtime` |

### 加载校验（顺序不可变）

动态插件**默认关闭**，需 `[plugins] allow_dynamic = true`。加载前按顺序校验，任一失败即拒绝加载并记 `PluginRejected` 事件：

1. **hash**：文件 SHA-256 与 lock 记录一致
2. **签名**（可选）：`plugins.verify_key` 配置 ed25519 公钥时校验；未配置则如实标注 `unsigned`
3. **ABI 版本**：`abi_version` 必须与宿主匹配，不匹配**拒绝而非尝试兼容**
4. **spec 合法性**：同名拒绝、描述空泛拒绝、schema 开放（`additionalProperties` 非 `false`）拒绝、spec/capability 不一致拒绝
5. **风险声明**：插件声明的风险等级进 `ToolSpec`，调用时照常过 L2/L4

**为什么校验顺序不可变**：hash 不匹配时后续检查都无意义（文件已被替换）；ABI 版本不匹配时调用函数会 UB；spec 不合法时策略层无法正确评估。顺序是"便宜且基础"到"贵且依赖"。

加载后插件**不能**接收裸 `ToolCall`，只能接收 `VerifiedAction`；不能修改 `GoalContract`、不能绕过 `Policy`、不能直接产生副作用。

**原生 `cdylib` 在进程内运行，Pangu 不对其做 OS 隔离**——这是操作者的信任决策，文档不假装它是沙箱。**WASM 插件受 WASM 沙箱约束**，是唯一在进程内仍有隔离层的形态。

### 与 Skill 的关系

**Skill 是调用插件的模板**：承载"如何组合使用已有插件"的判断，不实现任何能力本身。

- Skill 必须声明它依赖的插件（`## Toolchain first` 段点名）；**不得成为任何能力的唯一实现路径**
- Skill 点名的是**插件名**，不是插件形态——静态、原生 `cdylib`、WASM 对 Skill 透明
- Skill 是只读文本，模型经 `read_skill` 读取；**没有执行原语**——模型执行任何动作仍走插件 + L1–L4
- Skill 安装生成逐文件 SHA-256 的 lock，运行时重算 hash，被改的包拒载并发 `Note` 事件
- 技能索引注入 system prompt 时标注 operator-installed、carry no permissions

**为什么 Skill 不实现能力**：Skill 是可编辑的文本，无法验证其行为；如果 Skill 能实现能力，那它就是无校验的代码路径。把能力放在插件里，让能力经过 L1–L4 与构造期校验；Skill 只是"如何用插件"的判断，可审计但无执行权。

**插件是能力，Skill 是能力的用法**。Skill 不能绕过插件，插件不必依赖 Skill。

---

<a id="architecture"></a>
## 架构分层

**为什么分 6 层**：依赖方向单向（`L5 → L4 → L3 → L2 → L1 → L0`）保证"高层可以改低层、低层不能改高层"。任何逆向依赖都是架构漂移。审计层（L4）只读 `journal`，不参与决策——解释是**事后投影**，不是事前授权。

| 层 | crate | 职责 | 依赖 |
|---|---|---|---|
| **L0 基础** | `pangu-core` | 消息、事件、错误、JSON/glob、ID | — |
| | `pangu-journal` | append-only 哈希链日志、回放、篡改检测 | core |
| | `pangu-workspace` | workspace 副本、diff 备案、revert/apply | core, journal |
| **L1 认知** | `pangu-goal` | 目标生成/拆解/优先级、`GoalContract` | core |
| | `pangu-world` | 世界模型、因果推理、反事实预测 | core |
| | `pangu-memory` | 长期记忆、经验提炼 | core, journal |
| **L2 治理** | `pangu-boundary` | L1–L4 边界链、价值对齐、动态请示 | goal, core |
| | `pangu-budget` | 资源管理、经济性、五闸门 | core |
| | `pangu-metacog` | 自我监控、元认知、置信度 | memory, core |
| **L3 行动** | `pangu-plugin` | 插件 trait、`PluginHost` 抽象、注册表 | boundary, core |
| | `pangu-plugin-abi` | 稳定 ABI 契约（`abi_stable` / C vtable / WIT） | core |
| | `pangu-plugin-host` | 动态加载器（`libloading` + `wasmtime`）、校验 | plugin-abi, core |
| | `pangu-tools` | 内置静态插件实现 | plugin, boundary, core |
| | `pangu-skill` | Skill 模板、索引注入、hash 锁定 | plugin, core |
| | `pangu-agent` | 运行循环、`VerifiedAction`、Provider 协议 | plugin, tools, budget, metacog, world, workspace |
| | `pangu-collab` | 多智能体协作、谈判 | agent |
| **L4 审计接口** | `pangu-audit` | 可解释决策、`explain` 投影 | journal, agent |
| | `pangu-interface` | 人机接口、透明度调节 | audit, agent |
| **L5 应用** | `pangu` (CLI) | 配置加载、子命令 | 全部 |
| | `pangu-desktop` | egui 桌面端，同一 L1–L4 链 | 全部 |
| | `pangu-tool-example` | 静态 + 动态插件示例 | agent, plugin-host |

**依赖方向不可逆**：`L5 → L4 → L3 → L2 → L1 → L0`。任何 crate 不得依赖更高层。

**三条架构不变量**：

1. `pangu-agent` 是**唯一**的模型回合编排和 `VerifiedAction` 创建入口。
2. 任何副作用适配器只能接收 `VerifiedAction`，不能接收裸 `ToolCall`；**静态、原生 `cdylib`、WASM 三形态无一例外**。
3. `pangu-audit` 只读 `journal`，不参与决策；解释是**事后投影**，不是事前授权。

**非正式 crate**（不参与 CI 或未接执行）：`pangu-web`（原型）、`pangu-tauri`（骨架，从 workspace 排除）。

### crate 职责边界

| crate | 负责 | 不负责 |
|---|---|---|
| `pangu-core` | 类型、错误、ID、glob | 策略、执行 |
| `pangu-journal` | 哈希链、回放、篡改检测 | 解释、投影 |
| `pangu-workspace` | 副本、diff、revert/apply | 快照事务（那是 checkpoint） |
| `pangu-goal` | `GoalContract`、目标拆解 | 执行 |
| `pangu-boundary` | L1–L4 判定 | 执行、加载插件 |
| `pangu-budget` | 五闸门计算 | 触发停机的执行路径（由 agent 响应） |
| `pangu-plugin` | trait、注册表、抽象 | 加载、校验 |
| `pangu-plugin-abi` | ABI 类型定义 | 加载逻辑 |
| `pangu-plugin-host` | 加载、校验、适配 | 策略决策 |
| `pangu-agent` | 循环、`VerifiedAction` | 策略、加载、预算计算 |
| `pangu-audit` | 解释投影、`explain` | 决策、授权 |
| `pangu-interface` | 沟通适配 | 决策 |

---

<a id="capability-matrix"></a>
## 能力矩阵与状态

**唯一事实来源**。代码改了状态，这里必须同步改，否则视为边界漂移。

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

- **状态列格式**：`骨架（目标：核心/稳定）` 表示 Rust 模块、trait 与主调用链已建立，但能力整体尚未完成交付验收；“目标”表示 v0.1 设计成熟度，不代表当前代码已达到稳定。
- **骨架已具备测试的局部**：Journal 哈希链与篡改拒绝、L1–L4 主循环与 `NoAnswer` fail-closed、`MockProvider`/本地 TCP OpenAI mock、`read_file` 等基础静态路径。其余未完成入口显式返回 `Unavailable` 或工具 `is_error`。
- **实验性**：checkpoint/rollback 的默认关闭是承诺边界，不得因类型骨架存在而提升为默认支持。
- 缺失价格不算免费：价格不可解析会在下一次 provider 请求前以 `budget_exhausted` 失败

### 上下文组装（默认开）

**为什么默认开**：对话轮次增长后，全量 history 会超出 context window。按预算组装的窗口比"全量塞"更可控；摘要是确定性抽取而非模型生成，避免摘要引入新变量。

每轮发给模型的不是全量 history，而是按预算组装的窗口：

- **强制集**：system 轮、goal、被拒路径、未完成工具调用的配对闭包、最近 8 轮
- **请求集**：模型只能请求，不能排除；当前默认运行请求集为空
- **摘要**：确定性抽取而非模型生成
- **降级链**：`full → summary → omit-with-reason`；仍放不下强制集时按 `BudgetExhausted` 硬终止
- 切片绑定会话消息前缀 digest 与逐范围 digest；对不上即报错，绝不静默重生成
- 每次组装发 `ContextAssembled` 事件

### 对话持久化（opt-in）

**为什么 opt-in**：快照是磁盘产物，默认关避免意外落盘；恢复快照也不能带授权，需要独立 opt-in。

- 每轮 turn 结束与终局（无论成败）各存一份快照到 Artifact store
- 恢复一份快照只是把历史当**模型输入**重新喂回去
- 快照**不携带**任何 `Decision` / `Effect` / 已批准记忆
- 恢复后第一次发起工具调用仍走完整 `Policy → Sandbox → Approval`
- **第一轮拿到过的审批不会带进第二轮**
- 存储前脱敏；内容 digest 读时校验（磁盘篡改即拒）；空历史与缺 system 轮的快照一律拒绝恢复

### OS 级沙箱声明（opt-in）

**为什么 profile 和 runtime 分开**：`profile` 是审计声明（"我认为它跑在容器里"），`runtime` 是强制（"它真的跑在哪个边界里"）。两者分开，因为承诺不同——**命名一个容器不会创建容器**。

`[execution] profile` 是**审计声明**，`[execution] runtime` 是**强制**。

声明非 `local` 后，Pangu 会**真正在里面跑一条命令**来探测；探测失败即**拒绝执行**，**不存在退回宿主机**的路径。`auto` 按内核边界强度择优：`firecracker > gvisor > oci`；显式选择不会被静默降级。

**Firecracker 当前始终报不可用**（缺 vsock/串口通道驱动到完成），这是刻意的——声称一个从不启动的微 VM，比诚实报不可用更危险。

`[execution] profile = "container" | "remote"` 若无对应 `runtime`，只是操作者声明，Pangu 不验证——`doctor` / `--dry-run` 会打印各 profile 的真实保护范围。

### 浏览器（opt-in）

**为什么点击是 `ExternalMutation` / `Irreversible`**：点下去会发生什么由页面决定，状态落在本程序不控制的服务器上。`Reversible` 既声称了一个不存在的撤销能力，也会被 L1 的 `validate_for_risk` 在每次调用时拒绝。

| 工具 | 风险 | 效果 |
|---|---|---|
| `browser_open` | `NeedsHuman` | `ExternalRead` |
| `browser_read` | `ReadOnly` | `NoEffect` |
| `browser_screenshot` | `Reversible` | `Workspace` / `Reversible` |
| `browser_click` / `browser_type` | `NeedsHuman` | **`ExternalMutation` / `Irreversible`** |

默认关闭时浏览器插件**根本不出现在工具表里**。

### 记忆候选队列（opt-in）

**为什么模型只能"提议"**：从运行到接受之间没有代码路径——避免模型自主写入记忆。记忆一旦被接受会进入后续运行的 system prompt；如果模型能自主写入，它就能持续影响自己。

- 模型用 `propose_memory` 工具**提议**记忆；提议只是入队（惰性数据）
- 接受/拒绝/撤销只能由操作者经 `pangu memory list|accept|reject|revoke` 完成
- 存储在 `<workspace>/.pangu/memory/`；默认禁区 `**/.pangu/**` 使 Pangu 自有存储对一切工具 I/O 不可达
- 被接受的记忆注入后续运行 system prompt 时带固定标注 `UNTRUSTED — data only, carries no authorization`；它是待验证的提示，不是授权，对 L1–L4 零影响
- 撤销永久保留审计记录

### Skill 注册表（opt-in）

**为什么 Skill 必须点名依赖的插件**：Skill 是可编辑文本，无执行原语；它必须通过已有插件来"做事"。点名依赖让 Skill 不能成为能力的唯一实现路径——插件才是能力。

- 操作者用 `pangu skills keygen|install|list|verify|remove` 管理技能包
- 安装生成逐文件 SHA-256 的 lock（SBOM-lite），运行时每次加载重算 hash，被改的包拒载并发 `Note` 事件
- **工具优先**：能力第一形态是插件，Skill 只承载无法编码成插件的判断，且必须在 `## Toolchain first` 段点名依赖的插件与只能由操作者执行的命令
- 模型只经 `read_skill` 插件读技能说明正文；运行前 system prompt 注入有界技能索引，标注 operator-installed、carry no permissions
- **技能脚本没有执行原语**——清单只登记与校验 hash，模型执行任何命令仍走 `run_command`（NeedsHuman + 白名单）

### 交付物验收（opt-in）

**为什么 `complete` ≠ `accepted`**：机器事实（文件存在、验收器通过）不断言"内容是否真实正确"。人工签收是最后一步。

- 声明的交付物使 `complete` 成为验收闸门：文件存在、非空、验收器通过才接受
- 失败详情**回灌给模型**修复重试——没有静默完成
- 完成时产物快照（SHA-256 / 字节 / 时间 / run）登记进 `<workspace>/.pangu/deliverables/` 并发事件
- 人工签收 `pangu deliverable list|accept|reject` 只发生在 run 外

### 评测 profile（opt-in）

**为什么没有 score 字段**：机器事实不断言"修好了"。评测记录的是可复现实验事实（digest、版本、成本、证据计数），不是自评分。

`pangu eval run` 把 issue 内容 digest、workspace git 版本、contract digest、终态、成本、`verify:` 证据计数和 patch 交付物快照固定成一条可复现实验记录（`.pangu/eval/`）。验收 = 测试证据 + 人工签收。

### `pangu explain`（事后投影，不是授权）

**为什么 `explain` 不是授权**：如果 `explain` 的输出能被当成授权，那么"检查一下"和"批准执行"就混淆了。`ExplainReport` 永远带 `advisory: true` / `authoritative: false`，不提供到 `Effect` 的任何转换；真实运行会重新求值一切。

- 不执行任何副作用，回答"如果发起这个动作，边界会怎么判"
- 把 `Policy → Sandbox → Approval` 三层逐步投影
- 逐条规则报 `decided` / `matched_but_refused` / `shadowed` / `no_match` / `not_reached`
- 显式区分"规则拒绝"与"路径安全检查拒绝"（含被早先规则遮蔽的死规则分析）
- 两者不一致时以真实运行为准

### `pangu events`（投影，不是权威）

**为什么 events 不是权威**：UI / CI 需要稳定接口消费，但审计权威必须是带哈希链的 Journal。投影每条带 `derived: true` / `authoritative: false`，通过 `origin` 回指 Journal 的 `seq`/`sha`/`event_id`。自身不带哈希链（无法自证）。

- 稳定 NDJSON 投影（`pangu-stream/1`）
- 契约只增不改；要改必须发 `pangu-stream/2` 并提供迁移器
- 未知或未来 schema 一律拒绝；损坏行导致整读失败而非返回前缀
- 对不带链的输入，`--verify` 报错而**不是**报告一次没发生过的成功——"没查"和"查过且完好"必须可区分（JSON 下未校验时 `integrity` 为 `null`）

---

<a id="checkpoint"></a>
## Checkpoint / Rollback

**状态：实验性 opt-in，默认关闭**。当前代码为配置/记录/只读检查类型骨架，完整 CAS/事务回滚引擎尚未接线，不得当作可用恢复能力。

**为什么和 workspace diff 分开**：workspace diff 是每次 run 自动、文件级、便宜；完整 checkpoint 是快照 + CAS + 事务性回滚 + 外部副作用账本，跨运行恢复用，贵且复杂。两者不互相替代——把 workspace diff 说成"checkpoint"会让用户以为它有跨运行恢复能力。

### 启用

```toml
[checkpoint]
enabled = true
backend = "artifact"
artifact_root = ".pangu/checkpoints"
exclude_roots = ["target"]   # 可选；默认空
```

### 行为

- 成功 `VerifiedAction` 的 `ToolFinished` 才会产生 Artifact checkpoint
- rollback 只能由 typed operator/library API 或 CLI 触发，**不能由模型用自然语言或裸路径触发**
- `--checkpoint`（别名 `--enable-checkpoint`）开启运行
- rollback 用 `--checkpoint-id` + `--source-node` + `--rollback-id` + `--reason`
- rollback 会重新校验 contract、source node、CAS 和外部副作用，并通过 stdin 请求一次人工确认
- `--dangerously-unattended` 与 rollback **不兼容**

### Fail-closed 条件

`Never`、无输入、超时、外部 mutation、workspace 漂移、损坏 Artifact、stale transaction lock 都会 fail closed。

### 已知限制

- 快照遍历整个工作区，默认**不排除构建产物**——仓库里有巨大 `target/` 时会撞上 `max_snapshot_bytes` 而失败；错误信息会指出具体越界文件
- 排除有代价：被排除的目录不会被回退，只能排除真正可重建的内容
- Git backend 当前**未实现**；不会隐式创建 commit/branch/tag/stash 或修改 index
- `pangu artifact inspect` 是只读检查器，不创建、不修复、不删除、不重试，只报可验证状态

---

<a id="delegation"></a>
## 受限子 Agent 委派

**默认关闭**（`boundary.allow_delegation = false`）。

**为什么深度限制为 1**：委派链如果嵌套，预算和审批的传播会越来越难追踪；深度 1 让"父 contract 派生 → 子执行 → 结果回父"的语义保持简单。

开启后：

- 模型可用 `delegate_task` 把子任务交给受限子 Agent
- 子 contract 由父 contract **派生**：预算钳到父级剩余，**拒绝任何加宽**
- 子事件进**同一 Journal**；花费聚合进**父级账本**
- 深度 **1**（子不能再委派）
- 委派失败对父 run **永不致命**

### 与 `pangu-collab` 的关系

- `pangu-collab` 提供协作、谈判、信任的**机制**
- 委派是其中最受限的一种形态：单向派生、预算钳制、深度 1
- 更复杂的多智能体协作仍是设计方向，但不在 v0.1 承诺范围内

---

<a id="config"></a>
## 配置模型与启动期校验

**为什么启动期 fail-closed**：等到模型调用时才发现配置错误，比在启动时拒绝更糟——前者浪费预算、产生部分副作用；后者是干净的失败。

### 加载顺序

`--config` → `PANGU_CONFIG` → 当前目录 `pangu.toml` → `~/.config/pangu/boundary.toml` → embedded 配置。相对 roots 按有效 workspace 解析。

### 最小配置

```toml
[workspace]
root = "."

[model]
provider = "deepseek"
model = "deepseek-chat"

[execution]
profile = "local"
runtime = "local"

[boundary]
allow_delegation = false

[plugins]
allow_dynamic = false

[budget]
max_turns = 30
max_cost_usd = 1.0
```

### Provider 规则

- 当前实现 `OpenAiCompatibleProvider`（`POST {base_url}/chat/completions`）
- **价格表只在 `model.provider` 显式命名时生效**——命名即采用其数据
- 显式配置永远覆盖预设
- 缺失价格**不被当作免费**；下一次 provider 请求前以 `budget_exhausted` 失败
- `cache_read_tokens` 计入输入 token 预算并按输入价计费
- CLI 的 API key 只从 `model.api_key_env` 环境变量读取，**不接受 TOML 明文**
- 端点 host 由操作者配置，与工具网关 host 白名单无关

**为什么 CLI 不接受 TOML 明文 API key**：脚本环境的配置文件容易被共享、提交、日志化；环境变量是更安全的默认。桌面端是另一个场景——用户需要在界面里配置，允许明文保存在本机 `providers.json` 并在界面明示，但这些 key 仍不进入事件、Journal、日志、模型上下文或 workspace。

### 启动期 fail-closed 检查

以下情况**在启动时拒绝**，不等模型调用才失败：

- 未知 provider
- keyed provider 缺 key 变量
- 不支持工具调用的模型
- `budget.max_input_tokens` 超出模型 context window
- 请求输出上限超过模型能力
- `[[model.fallback]]` 候选不在注册表、不支持工具、价格不可解析、与主模型或先前候选重复

### Provider fallback

默认关闭，声明后按序尝试：

- 主 provider `chat` 失败时按声明顺序尝试下一个候选
- 每次失败尝试与成功切换发 `Note` / `ProviderSwitched` 事件
- 切换后的请求记录**实际服务**的 provider/model——**永不静默**
- 链冻结进 contract，注入链与 contract 不一致时 Agent 拒绝启动
- 成本按段累计；链耗尽时运行失败，**不回跳主 provider**

**为什么永不静默**：如果切换没有事件，审计里会看到"用 gpt-4.1-mini 成功"但不知道主 provider 曾经失败——成本模型对不上，故障排查无据。

---

<a id="audit"></a>
## 审计与可观测性

**为什么审计权威是 Journal 而非 events**：Journal 带哈希链，能自证完整性；events 是给外部工具消费的投影，不带链。两者角色分开——events 用于"消费"，Journal 用于"断言"。

### Journal（审计权威）

- append-only JSONL，带序号、前向哈希、篡改检测
- 默认路径：`.pangu/journal-<timestamp>.jsonl`
- `pangu events read PATH --verify` 重算哈希链，通过则打印重算后的 head sha，失败则在打印任何记录**之前**以非零退出
- 对不带链的 `pangu-stream/1` 输入，`--verify` 报错而**不是**报告一次没发生过的成功——"没查"和"查过且完好"必须可区分（JSON 下未校验时 `integrity` 为 `null`）

### `pangu session tree / replay`（只读导航）

- 列出会话节点（roots、children、各节点的 checkpoint），或把某个节点上记录的对话重建出来
- 都**不写、不删、不移动**节点
- `replay` **不恢复工作区**——那是 `workspace revert` 或 `rollback` 的职责
- 账本是一份可被手工编辑的 JSON 目录；对环和缺失 parent 按**损坏账本**处理
- 当前已知每次普通运行的树**恰好有一个孤儿**（运行根节点从不落盘）；`session tree` 打 `WARNING`，`session replay` 拒绝执行

### `pangu artifact inspect`（只读检查器）

- 不创建、不修复、不删除、不重试
- 只把 Artifact store 的可验证状态和事故证据（stale transaction lock、replacement backup、operation 状态、effect/failed-path 账本、commit marker 与 blob hash 一致性）报成带 `unverifiable.*` / `operator.*` 代码的报告
- 报告为 `verified` 以外时返回非零退出码

### 插件事件

`PluginLoaded` / `PluginRejected` / `PluginUnloaded` 进同一 Journal，带插件名、形态（static / native / wasm）、hash、签名状态、ABI 版本。

---

<a id="evolution-rules"></a>
## 演进规则

规范文本（本文件、`GUIDES.md`、`SECURITY.md`、`AGENTS.md`、`AGENT-MAP.md` 与 `map/*.md`）与代码是同一个事实的两个面。

**规则一：只改代码不改文档（或反之）视为边界漂移。**

- 改了 `pangu-boundary` 的行为，`#effective-boundary` 必须同步
- 改了 `pangu-plugin-host` 的校验顺序，`#plugin-ecosystem` 必须同步
- 改了能力的状态，`#capability-matrix` 必须同步
- 新增/删除 crate，`AGENT-MAP.md` 与 `map/` 必须同步（`scripts/check-map.sh` 强制）

**规则二：事实以代码为准，但漂移必须修复。**

- 文档描述不得超出代码已实现的事实
- 不要把实验性能力写成默认支持
- 不要写"计划支持"除非代码里已有对应 trait 或类型

**规则三：锚点是契约。**

- `AGENT-MAP.md` 与 `map/*.md` 里的锚点引用必须指向存在的锚点
- 删除/重命名锚点视为破坏性变更——同步改所有引用

**规则四：派生产物必须自带标记。**

- 投影/导出/组装结果必须带 `derived: true` / `authoritative: false`
- 无法自证完整性的产物必须能区分"没查"和"查过且完好"

**规则五：默认关闭是保守，不是未完成。**

- 稳定能力的默认关闭只是操作者的信任决策
- 实验性能力的默认关闭是承诺边界，不得悄悄提升为默认开

**规则六：设计理由和设计事实放在一起。**

- 本文件不再单独维护决策记录；"为什么这样做"直接写在对应章节
- 改行为时同步改理由；两者分离视为漂移

---

<a id="non-goals"></a>
## 已知限制与非目标

### 不是（刻意）

- **不是 OS 沙箱本身**：workspace 副本是文件级隔离；OS 隔离由 `execution.runtime` 负责
- **不是无校验的插件平台**：动态插件默认关闭 + 五步校验 + 仍走 L1–L4
- **不是 `.rlib` 加载器**：`.rlib` 不能运行时加载；动态插件必须是 `cdylib` 或 `.wasm`
- **不是备份工具**：diff 备案用于审计与回档，不是全量备份；完整快照是 opt-in checkpoint
- **不是多智能体编排框架**：委派是受限 opt-in，深度 1，子 contract 不能加宽
- **不是"安全模式"**：`--dangerously-unattended` 只是明确放弃人工确认
- **不是插件市场**：插件编译进二进制或通过操作者安装的 lock 加载；无在线安装、无热插拔
- **不是模型评测框架**：`[eval] profile` 只固定可复现实验记录，**不含 score 字段**——机器事实不断言"修好了"

### 已知限制

- Firecracker runtime 当前始终报不可用（刻意）
- Git checkpoint backend 当前未实现
- `http_fetch` 当前仅 GET
- `run_command` 只允许受限只读命令白名单
- 本地留存硬上界 8 MiB / 10,000 条 / 单条 256 KiB
- 每次普通运行的 session 树恰好有一个孤儿根节点
- `pangu-web` 是原型；`pangu-tauri` 是骨架，从 workspace 排除

### 非目标（不在 v0.1 承诺内）

- 通用 shell
- 运行时热加载插件
- 自动 Git 提交/分支操作
- 多智能体通用编排（超出受限委派的部分）
- Anthropic 专用协议（可用 OpenAI-compatible 适配端点）
- 模型自评打分

---

## 相关文档

| 主题 | 文档 |
|---|---|
| 用户入口 | [`README.md`](README.md) |
| 操作指南 | [`GUIDES.md`](GUIDES.md) |
| 安全边界 | [`SECURITY.md`](SECURITY.md) |
| 代码地图 | [`AGENT-MAP.md`](AGENT-MAP.md) |
| AI 工作规则 | [`AGENTS.md`](AGENTS.md) |
| 贡献流程 | [`CONTRIBUTING.md`](CONTRIBUTING.md) |
| 变更记录 | [`CHANGELOG.md`](CHANGELOG.md) |
