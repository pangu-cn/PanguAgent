# Changelog

## [Unreleased]

### Added
- 按新分层重建 21 个正式 Rust crate 的 workspace 骨架、插件 ABI/WIT、CLI/桌面审批模型与 `pangu-tool-example`（`cdylib` + `rlib`）。
- 补齐 `AGENT-MAP.md`、21 份 `map/*.md`、跨 crate 依赖方向与 `VerifiedAction` 唯一签发点架构测试。
- 能力矩阵区分“目标成熟度”与“当前骨架”，未接线能力显式 fail-closed。

## [0.1.0] - 2026-XX-XX

### Added
- L1–L4 边界链（GoalContract / Policy / Sandbox / Approval）
- Journal 哈希链 + `events --verify`
- workspace 副本 + diff 备案 + revert/apply
- 静态插件 + 动态插件（原生 `cdylib` / WASM）三形态
- `abi_stable` / C vtable / WIT 稳定 ABI 层
- 内置插件（read_file 等）
- `pangu explain` 只读边界投影
- 完整 checkpoint/rollback（实验性 opt-in）