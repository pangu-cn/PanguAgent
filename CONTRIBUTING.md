# CONTRIBUTING

## 加一个 crate

1. 在 `crates/` 新建，`Cargo.toml` 的 `rust-version` 对齐 workspace
2. `src/lib.rs` 顶部写 `//!` 契约（承诺 / 不承诺 / 不变量）
3. **必须**新建 `map/<crate>.md`，四节必填（`scripts/check-map.sh` 强制）
4. 在 `AGENT-MAP.md` 的层表里加一行
5. 依赖方向不可逆：`L5 → L4 → L3 → L2 → L1 → L0`

## 改规范文本

先读 `DESIGN.md#evolution-rules`。只改代码不改文档（或反之）视为边界漂移。

## 加插件

读 `GUIDES.md#custom-plugin`。内置插件是静态插件，走同一条 L1–L4。

## 提交前

```bash
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
./scripts/check-map.sh
./scripts/check-anchors.sh