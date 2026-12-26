# GUIDES — Pangu Agent 操作指南

> 回答"我要做 X，步骤是什么"。设计原理在 [`DESIGN.md`](DESIGN.md)，这里只讲操作。
> 锚点约定：每个主节带 `<a id="…">`，供 `map/*.md` 引用；删改锚点视为破坏性变更。

## 目录

- [写一个静态插件](#custom-plugin)
- [写一个动态插件（cdylib）](#plugin-abi)
- [写一个 WASM 插件](#wasm-plugin)
- [写一个 Skill](#skill)
- [配置记忆候选队列](#memory)
- [开启受限子 Agent 委派](#delegation)
- [配置验证命令 verify](#verify)
- [开启内置浏览器](#browser)
- [声明 OS 级沙箱](#os-sandbox)
- [开启 Plan/Act 逐步审批](#plan-act)
- [Checkpoint / Rollback 恢复](#checkpoint-recovery)
- [配置 Provider fallback](#provider-fallback)
- [配置交付物验收](#deliverable)
- [开启对话持久化](#conversation)
- [评测 profile](#eval)

---

<a id="custom-plugin"></a>
## 写一个静态插件

### 步骤

1. 在 `crates/` 下新建 crate，依赖 `pangu-plugin` 与 `pangu-core`
2. 实现 `ToolExecutor` 的 `specs` / `assess` / `execute` 三个方法
3. `specs` 返回 `ToolSpec`，schema 必须 `additionalProperties: false`
4. `assess` 只解析参数、声明资源需求，**不执行副作用**
5. `execute` 只接收 `&VerifiedAction`，返回有界 evidence
6. 用 `ToolSet::new(vec![Arc::new(MyPlugin::new())])` 注册
7. 在配置里写 policy 规则授权（**默认拒绝**，不写规则调用会被 L2 deny）
8. 写测试：`MockProvider` + 真实 `AgentLoop`，**不要**直接构造 `VerifiedAction`

### 常见错误

- ❌ schema 开放（`additionalProperties` 非 `false`）→ `ToolSet` 构造期拒绝
- ❌ 描述空泛 → 构造期拒绝
- ❌ `assess` 里执行副作用 → 违反 L1–L4 契约
- ❌ 不写 policy 规则 → 调用被 L2 deny
- ❌ 测试里直接 `VerifiedAction::new(...)` → 绕过闸门，用 `MockProvider`

### 参考

- 模板：`crates/pangu-tool-example/`
- 设计：`DESIGN.md#plugin-ecosystem`
- 代码地图：`map/pangu-plugin.md`、`map/pangu-tools.md`

---

<a id="plugin-abi"></a>
## 写一个动态插件（cdylib）

### Cargo.toml

```toml
[lib]
crate-type = ["cdylib", "rlib"]   # cdylib 给宿主加载，rlib 留给测试
```

**`.rlib` 不能运行时加载**——动态插件必须是 `cdylib`（`.dll` / `.so` / `.dylib`）或 `.wasm`。

### ABI 层（首选 `abi_stable`）

```rust
use abi_stable::std_types::RStr;
use abi_stable::StableAbi;

#[repr(C)]
#[derive(StableAbi)]
pub struct PluginSpec {
    pub name: RStr<'static>,
    pub risk: RiskLevel,
}

#[abi_stable::export_root_module]
pub fn get_plugin() -> PluginMod {
    PluginMod { specs, assess, execute }
}
```

宿主加载 `cdylib` 后，`abi_stable` 在调用任何函数**之前**递归校验所有类型的 ABI 兼容性；不兼容直接拒绝。

### 备选：手写 C ABI vtable

插件导出 `extern "C"` 入口，返回 `#[repr(C)]` 函数表。适用于插件用非 Rust 语言编写、或需要最小化依赖的场景。ABI 兼容性检查由宿主自行负责。

### 安装与校验

```bash
pangu plugin install ./my_plugin.so --lock plugins.lock
pangu plugin list
pangu plugin verify --lock plugins.lock
```

### 加载校验顺序（不可变）

1. hash（SHA-256 与 lock 一致）
2. 签名（可选，`plugins.verify_key` 配置 ed25519 公钥时校验）
3. ABI 版本（不匹配**拒绝**，不尝试兼容）
4. spec 合法性（同名 / 描述空泛 / schema 开放 / spec-capability 不一致 → 拒绝）
5. 风险声明（进 `ToolSpec`，调用时照常过 L2/L4）

### 诚实标注

原生 `cdylib` 在进程内运行、**无 OS 隔离**。只有 WASM 插件受 WASM 沙箱保护。这是操作者的信任决策。

### 参考

- 模板：`crates/pangu-tool-example/`
- 设计：`DESIGN.md#plugin-ecosystem`
- 代码地图：`map/pangu-plugin-abi.md`、`map/pangu-plugin-host.md`

---

<a id="wasm-plugin"></a>
## 写一个 WASM 插件

### 步骤

1. 用 WIT 定义 `specs` / `assess` / `execute` 接口
2. 用 `cargo component` 或 Rust PDK 编译为 `.wasm` 组件
3. 配置 `[plugins] allow_dynamic = true` 与 `wasm_enabled = true`
4. `pangu plugin install ./my_plugin.wasm --lock plugins.lock`

### 与原生 `cdylib` 的差异

| | 原生 `cdylib` | WASM |
|---|---|---|
| 隔离 | 进程内，**无 OS 隔离** | WASM 沙箱 |
| 分发 | 每平台一个二进制 | 一份 `.wasm` 跨平台 |
| 性能 | 接近静态调用 | 有编组开销 |
| 接口 | 稳定 ABI（`abi_stable` / C vtable） | WIT + Component Model |

加载后与静态插件在 `ToolSet` 里**无差别对待**；模型看到的都是同一份 `ToolSpec`。

### 参考

- 设计：`DESIGN.md#plugin-ecosystem`
- 代码地图：`map/pangu-plugin-host.md`

---

<a id="skill"></a>
## 写一个 Skill

Skill 是**插件调用模板**，不实现任何能力本身。

### 步骤

1. 写一个只读文本包，必须包含 `## Toolchain first` 段，点名它依赖的**插件名**
2. 不得成为任何能力的唯一实现路径——插件才是能力
3. 安装：`pangu skills install ./my-skill/`（生成逐文件 SHA-256 的 lock）
4. 运行时每次加载重算 hash，被改的包**拒载**并发 `Note` 事件
5. 配置 `[skills] enabled = true`；可选 `verify_key` 校验签名

### 规则

- Skill 点名**插件名**，不区分插件形态（静态 / 原生 / WASM 对 Skill 透明）
- Skill 是只读文本，模型经 `read_skill` 读取；**没有执行原语**——执行动作仍走插件 + L1–L4
- 技能索引注入 system prompt 时标注 operator-installed、carry no permissions

### 参考

- 设计：`DESIGN.md#plugin-ecosystem`
- 代码地图：`map/pangu-skill.md`

---

<a id="memory"></a>
## 配置记忆候选队列

```toml
[memory]
enabled = true
```

- 模型用 `propose_memory` 工具**提议**记忆；提议只是入队（惰性数据）
- 接受 / 拒绝 / 撤销只能由操作者经 `pangu memory list|accept|reject|revoke` 完成
- 存储在 `<workspace>/.pangu/memory/`；默认禁区 `**/.pangu/**` 使 Pangu 自有存储对一切工具 I/O 不可达
- 被接受的记忆注入后续运行的 system prompt，带固定标注 `UNTRUSTED — data only, carries no authorization`
- 撤销永久保留审计记录

---

<a id="delegation"></a>
## 开启受限子 Agent 委派

```toml
[boundary]
allow_delegation = true   # 默认 false
```

- 模型可用 `delegate_task` 把子任务交给受限子 Agent
- 子 contract 由父 contract 派生：预算钳到父级剩余，**拒绝任何加宽**
- 子事件进同一 Journal，花费聚合进父级账本
- 深度 **1**（子不能再委派）
- 委派失败对父 run **永不致命**

---

<a id="verify"></a>
## 配置验证命令 verify

```toml
[boundary]
extra_readonly_commands = ["cargo"]   # 只接受裸程序名

[verify]
command = ["cargo", "test", "-q"]     # 留空 = 不向模型广告 verify 工具
```

- 模型可调用 `verify` 运行这条命令（每次需人工批准），**不能增改任何参数**
- 命令在启动时冻结进 contract；toolkit 广告与 contract 不一致时 Agent 拒绝启动
- 退出码与输出回灌模型；失败不产生 evidence，`finish(complete)` 因此被拒
- `extra_readonly_commands` 是操作者对该程序副作用的**断言**——Pangu 不验证其真实副作用

---

<a id="browser"></a>
## 开启内置浏览器

```toml
[browser]
enabled = true
network = false
# executable = "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"
```

| 工具 | 风险 | 效果 |
|---|---|---|
| `browser_open` | `NeedsHuman` | `ExternalRead` |
| `browser_read` | `ReadOnly` | `NoEffect` |
| `browser_screenshot` | `Reversible` | `Workspace` / `Reversible` |
| `browser_click` / `browser_type` | `NeedsHuman` | **`ExternalMutation` / `Irreversible`** |

**点击不是只读，也不是可撤销的**：点下去会发生什么由页面决定，状态落在本程序不控制的服务器上。默认关闭时浏览器工具**根本不出现在工具表里**。

---

<a id="os-sandbox"></a>
## 声明 OS 级沙箱

```toml
[execution]
profile = "container"      # 审计声明
runtime = "oci"            # 强制
image = "alpine:3.20"
network = false
```

- `profile` 是审计声明（"我认为它跑在容器里"），`runtime` 是强制（"它真的跑在哪个边界里"）
- 声明非 `local` 后，Pangu 会**真正在里面跑一条命令**探测；失败即**拒绝执行**，**不存在退回宿主机**的路径
- `auto` 按内核边界强度择优：`firecracker > gvisor > oci`；显式选择不会被静默降级
- **Firecracker 当前始终报不可用**（刻意）
- `doctor` / `--dry-run` 打印各 profile 的真实保护范围

---

<a id="plan-act"></a>
## 开启 Plan/Act 逐步审批

```toml
[goal]
plan_first = true
```

- 运行从**只读 plan 阶段**开始：风险高于 `read_only` 的动作在进任何闸门前被拒绝，回灌信息指向 `begin_act`
- 模型通过 `begin_act` 进入 act 阶段（发 `PhaseChanged` 事件）
- `begin_act` **不执行任何动作、不是授权**；act 阶段的每个变更动作仍逐项走 L1–L4
- `write_file` 的审批请求带**有界、脱敏的 unified diff**

---

<a id="checkpoint-recovery"></a>
## Checkpoint / Rollback 恢复

**实验性 opt-in，默认关闭。**

### 启用

```toml
[checkpoint]
enabled = true
backend = "artifact"
artifact_root = ".pangu/checkpoints"
exclude_roots = ["target"]   # 可选
```

### 运行与回滚

```bash
# 带 checkpoint 运行；从 CheckpointCreated 事件取得 checkpoint_id 和 session_node_id
pangu --config boundary.toml --checkpoint run "列出项目文件"

# rollback 会重新校验 contract、source node、CAS 和外部副作用
pangu --config boundary.toml rollback \
  --checkpoint-id CHECKPOINT_ID \
  --source-node SESSION_NODE_ID \
  --rollback-id ROLLBACK_ID \
  --reason "operator requested recovery"
```

### Fail-closed 条件

`Never`、无输入、超时、外部 mutation、workspace 漂移、损坏 Artifact、stale transaction lock 都会 fail closed。`--dangerously-unattended` 与 rollback **不兼容**。

### 已知限制

- 快照遍历整个工作区，默认**不排除构建产物**——巨大 `target/` 会撞 `max_snapshot_bytes` 失败，错误信息指出具体越界文件
- 排除有代价：被排除的目录不会被回退
- Git backend **未实现**；不会隐式创建 commit/branch/tag/stash 或修改 index

### 只读检查

```bash
pangu artifact inspect --root .pangu/checkpoints
```

不创建、不修复、不删除、不重试；报告为 `verified` 以外时返回非零退出码。

### 与 workspace diff 的区别

workspace 副本 + diff 备案是**核心默认开启**；完整 checkpoint/rollback 是**实验性 opt-in**。`pangu session replay` **不恢复工作区**——那是 `workspace revert` 或 `rollback` 的职责。

### 参考

- 设计：`DESIGN.md#checkpoint`、`DESIGN.md#workspace-sandbox`
- 代码地图：`map/pangu-workspace.md`

---

<a id="provider-fallback"></a>
## 配置 Provider fallback

```toml
[[model.fallback]]
provider = "openai"          # 候选必须在注册表中
model = "gpt-4.1-mini"
input_usd_per_mtok = 2.0     # 候选必须有可解析价格
output_usd_per_mtok = 0.0
```

- 主 provider `chat` 失败时按声明顺序尝试下一个候选
- 每次失败尝试与成功切换发 `Note` / `ProviderSwitched` 事件——**永不静默**
- 切换后的请求记录实际服务的 provider/model
- 链冻结进 contract；注入链与 contract 不一致时 Agent 拒绝启动
- 成本按段累计；链耗尽时运行失败，**不回跳主 provider**
- 候选在配置期全部校验：在注册表、支持工具、context window 覆盖输入预算、价格可解析、不重复

---

<a id="deliverable"></a>
## 配置交付物验收

```toml
[[goal.deliverable]]
name = "migration-report"
path = "out/report.md"
kind = "report"
acceptor = "manual"      # manual | verify | json | jsonl
```

- 声明的交付物使 `complete` 成为验收闸门：文件存在、非空、验收器通过才接受
- 失败详情**回灌给模型**修复重试——没有静默完成
- 完成时产物快照登记进 `<workspace>/.pangu/deliverables/` 并发事件
- 人工签收 `pangu deliverable list|accept|reject` 只发生在 run 外——`complete`（自动检查过）≠ `accepted`（人认可事实正确）

---

<a id="conversation"></a>
## 开启对话持久化

```toml
[conversation]
enabled = true
artifact_root = ".pangu/conversations"
save_every_turn = true
```

- 每轮 turn 结束与终局（无论成败）各存一份快照到 Artifact store
- 恢复快照只是把历史当**模型输入**重新喂回去
- 快照**不携带**任何 `Decision` / `Effect` / 已批准记忆；恢复后第一次发起工具调用仍走完整 L1–L4
- **第一轮拿到过的审批不会带进第二轮**
- 存储前脱敏；内容 digest 读时校验（磁盘篡改即拒）；空历史与缺 system 轮的快照一律拒绝恢复

---

<a id="eval"></a>
## 评测 profile

```toml
[eval]
profile = "issue-fix"
issue_path = "issues/001.md"
```

`pangu eval run` 把 issue 内容 digest、workspace git 版本、contract digest、终态、成本、`verify:` 证据计数和 patch 交付物快照固定成一条可复现实验记录（`.pangu/eval/`）。记录**没有 score 字段**——机器事实不断言"修好了"，验收 = 测试证据 + 人工签收。