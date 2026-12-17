#!/usr/bin/env bash
set -Eeuo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPOSITORY_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd)"
TEMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/maniaforge-ci-recovery.XXXXXX")"
trap 'rm -rf -- "$TEMP_DIR"' EXIT

cd "$REPOSITORY_ROOT"

run_step() {
    local label="$1"
    shift

    printf '\n==> %s\n+ ' "$label"
    printf '%q ' "$@"
    printf '\n'

    if "$@"; then
        printf '<== PASS: %s\n' "$label"
    else
        local status=$?
        printf '<== FAIL: %s (exit %s)\n' "$label" "$status" >&2
        return "$status"
    fi
}

run_logged_step() {
    local label="$1"
    local output_file="$2"
    shift 2

    printf '\n==> %s\n+ ' "$label"
    printf '%q ' "$@"
    printf '\n'

    if "$@" 2>&1 | tee "$output_file"; then
        printf '<== PASS: %s\n' "$label"
    else
        local status=$?
        printf '<== FAIL: %s (exit %s)\n' "$label" "$status" >&2
        return "$status"
    fi
}

validate_cli_json() {
    python3 - "$1" <<'PY'
import json
import math
import sys

with open(sys.argv[1], encoding="utf-8") as report_file:
    report = json.load(report_file)

if not isinstance(report, dict):
    raise SystemExit("CLI report must be a JSON object")
if report.get("object_count") != 64:
    raise SystemExit("synthetic alternating chart should contain 64 objects")
rating = report.get("star_rating")
if not isinstance(rating, (int, float)) or not math.isfinite(rating):
    raise SystemExit("CLI report must contain a finite star_rating")

print(f"Validated synthetic CLI report: {report['object_count']} objects, {rating:.4f} stars")
PY
}

run_step "CI Rust tests" cargo test --workspace
run_step "CI Rust clippy" cargo clippy --workspace --all-targets -- -D warnings
run_step "CI Rust formatting check" cargo fmt --check

CLI_REPORT="$TEMP_DIR/maniaforge-difficulty.json"
run_logged_step \
    "Local maniaforge difficulty CLI smoke" \
    "$CLI_REPORT" \
    cargo run -q -p mania-cli -- difficulty --synthetic alternating --json
run_step "Validate local CLI JSON output" validate_cli_json "$CLI_REPORT"

printf '\nRust CI validation and local CLI smoke passed.\n'
