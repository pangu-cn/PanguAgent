#!/usr/bin/env bash
set -euo pipefail

fail=0

# 收集所有文档里的显式锚点
collect_ids() {
  grep -rhoE '<a id="[^"]+"></a>' "$@" 2>/dev/null \
    | sed -E 's/<a id="([^"]+)"><\/a>/\1/' | sort -u
}

DESIGN_IDS=$(collect_ids DESIGN.md)
GUIDES_IDS=$(collect_ids GUIDES.md)

check_refs() {
  local file="$1"
  while IFS= read -r ref; do
    [ -z "$ref" ] && continue
    local doc="${ref%%#*}"
    local anchor="${ref##*#}"
    case "$doc" in
      DESIGN.md)
        if ! echo "$DESIGN_IDS" | grep -qx "$anchor"; then
          echo "DEAD ANCHOR: $file -> $ref" >&2
          fail=1
        fi
        ;;
      GUIDES.md)
        if ! echo "$GUIDES_IDS" | grep -qx "$anchor"; then
          echo "DEAD ANCHOR: $file -> $ref" >&2
          fail=1
        fi
        ;;
      *)
        ;;
    esac
  done < <(grep -rhoE '(DESIGN|GUIDES)\.md#[a-z0-9-]+' "$file" 2>/dev/null | sort -u)
}

for f in AGENT-MAP.md map/*.md README.md AGENTS.md; do
  [ -f "$f" ] || continue
  check_refs "$f"
done

exit $fail