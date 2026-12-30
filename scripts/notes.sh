#!/usr/bin/env bash
# Prints the part of CHANGELOG.md about one version, for the release page.
set -euo pipefail
cd "$(dirname "$0")/.."
notes=$(awk -v v="## $1," 'index($0, "## ") == 1 { on = index($0, v) == 1; next } on' CHANGELOG.md | sed -e '/./,$!d')
[ -n "$notes" ] || { echo "CHANGELOG.md has no section '## $1, DATE'" >&2; exit 1; }
printf '%s\n' "$notes"
