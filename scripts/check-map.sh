#!/usr/bin/env bash
set -euo pipefail

fail=0
for toml in crates/*/Cargo.toml; do
  [ -e "$toml" ] || continue
  crate=$(basename "$(dirname "$toml")")
  case "$crate" in
    pangu-web|pangu-tauri) continue ;;
  esac
  map="map/${crate}.md"
  if [[ ! -f "$map" ]]; then
    echo "MISSING: $map (crate: $crate)" >&2
    fail=1
    continue
  fi
  for section in "## 关键文件" "## 不变量" "## 常见错误" "## 不要改什么"; do
    if ! grep -q "^${section}" "$map"; then
      echo "INCOMPLETE: $map 缺少 ${section}" >&2
      fail=1
    fi
  done
done

for map in map/*.md; do
  [ -e "$map" ] || continue
  crate=$(basename "$map" .md)
  if [[ ! -f "crates/${crate}/Cargo.toml" ]]; then
    echo "ORPHAN: $map 对应的 crate 不存在" >&2
    fail=1
  fi
done

exit $fail