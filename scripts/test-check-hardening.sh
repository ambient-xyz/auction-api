#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd)"

tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT

copy_repo() {
    local dest="$1"
    mkdir -p "$dest"
    cp "$REPO_ROOT/Cargo.toml" "$dest/Cargo.toml"
    cp "$REPO_ROOT/Cargo.lock" "$dest/Cargo.lock"
    cp -R "$REPO_ROOT/src" "$dest/src"
    cp -R "$REPO_ROOT/crates" "$dest/crates"
    cp -R "$REPO_ROOT/tests" "$dest/tests"
    cp -R "$REPO_ROOT/examples" "$dest/examples"
    cp -R "$REPO_ROOT/scripts" "$dest/scripts"
    chmod +x "$dest/scripts/check-hardening.sh" "$dest/scripts/test-check-hardening.sh"
}

assert_pass() {
    local name="$1"
    local dir="$2"
    if ! "$dir/scripts/check-hardening.sh" --static-only >/dev/null 2>&1; then
        echo "FAIL: expected PASS for '$name', but check-hardening.sh failed" >&2
        "$dir/scripts/check-hardening.sh" --static-only >&2 || true
        exit 1
    fi
    echo "  ok (pass): $name"
}

assert_fail() {
    local name="$1"
    local dir="$2"
    local expected_substr="$3"
    local output
    if output="$("$dir/scripts/check-hardening.sh" --static-only 2>&1)"; then
        echo "FAIL: expected FAILURE for '$name', but check-hardening.sh passed" >&2
        exit 1
    fi
    if [[ "$output" != *"$expected_substr"* ]]; then
        echo "FAIL: '$name' failed, but output did not contain '$expected_substr':" >&2
        echo "$output" >&2
        exit 1
    fi
    echo "  ok (reject): $name"
}

run_case() {
    local mode="$1"
    local name="$2"
    local expected_substr="$3"
    local mutator="$4"
    local case_dir="$tmp_dir/$(printf '%s' "$name" | tr -cs 'A-Za-z0-9_-' '_')"
    copy_repo "$case_dir"
    "$mutator" "$case_dir"
    if [[ "$mode" == "pass" ]]; then
        assert_pass "$name" "$case_dir"
    else
        assert_fail "$name" "$case_dir" "$expected_substr"
    fi
}

mut_noop() { :; }

mut_cfg_test_allowed() {
    cat <<'RS' >> "$1/src/lib.rs"

#[cfg(test)]
mod guardrail_self_test_only {
    #[test]
    fn allows_unwrap_inside_cfg_test() {
        let _ = Some(1u8).unwrap();
    }
}
RS
}

mut_single_line_allow_api() {
    cat <<'RS' >> "$1/src/lib.rs"

#[allow(clippy::unwrap_used)]
pub fn bad_allow() {}
RS
}

mut_multi_line_allow_api() {
    cat <<'RS' >> "$1/src/lib.rs"

#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions
)]
pub fn bad_multiline_allow() {}
RS
}

mut_expect_attr_api() {
    cat <<'RS' >> "$1/src/lib.rs"

#[expect(clippy::unwrap_used)]
pub fn bad_expect_attr() {}
RS
}

mut_cfg_attr_allow_api() {
    cat <<'RS' >> "$1/src/lib.rs"

#[cfg_attr(all(), allow(clippy::unwrap_used))]
pub fn bad_cfg_attr_allow() {}
RS
}

mut_allow_in_interface() {
    cat <<'RS' >> "$1/crates/interface/src/lib.rs"

#[allow(clippy::unwrap_used)]
pub fn bad_interface_allow() {}
RS
}

mut_copy_allowlisted_attr_elsewhere() {
    cat <<'RS' >> "$1/src/lib.rs"

#[allow(non_upper_case_globals)]
pub const BAD_ALLOWLIST_COPY: u8 = 0;
RS
}

mut_unwrap_api() {
    cat <<'RS' >> "$1/src/lib.rs"

pub fn bad_unwrap(x: Option<u8>) -> u8 {
    x.unwrap()
}
RS
}

mut_unwrap_interface() {
    cat <<'RS' >> "$1/crates/interface/src/lib.rs"

pub fn bad_interface_unwrap(x: Option<u8>) -> u8 {
    x.unwrap()
}
RS
}

mut_expect_call_api() {
    cat <<'RS' >> "$1/src/lib.rs"

pub fn bad_expect(x: Option<u8>) -> u8 {
    x.expect("boom")
}
RS
}

mut_panic_macro_api() {
    cat <<'RS' >> "$1/src/lib.rs"

pub fn bad_panic() {
    panic!("boom");
}
RS
}

mut_unreachable_interface() {
    cat <<'RS' >> "$1/crates/interface/src/lib.rs"

pub fn bad_unreachable() {
    unreachable!();
}
RS
}

mut_unsafe_api() {
    cat <<'RS' >> "$1/src/lib.rs"

pub fn bad_unsafe() {
    unsafe {}
}
RS
}

mut_comment_cfg_test_spoof() {
    cat <<'RS' >> "$1/src/lib.rs"

// #[cfg(test)]
pub fn spoofed_test_fn(x: Option<u8>) -> u8 {
    x.unwrap()
}
RS
}

mut_code_after_cfg_test() {
    cat <<'RS' >> "$1/src/lib.rs"

#[cfg(test)]
mod trailing_dummy_test {}

pub fn after_cfg_test(x: Option<u8>) -> u8 {
    x.unwrap()
}
RS
}

mut_remove_overflow_checks() {
    python3 - "$1/Cargo.toml" <<'PY'
import sys
p = sys.argv[1]
with open(p, "r", encoding="utf-8") as f:
    text = f.read()
with open(p, "w", encoding="utf-8") as f:
    f.write(text.replace("overflow-checks = true", "overflow-checks = false"))
PY
}

mut_downgrade_api_clippy_lint() {
    python3 - "$1/Cargo.toml" <<'PY'
import sys
p = sys.argv[1]
with open(p, "r", encoding="utf-8") as f:
    text = f.read()
with open(p, "w", encoding="utf-8") as f:
    f.write(text.replace('unwrap_used = "deny"', 'unwrap_used = "warn"'))
PY
}

mut_downgrade_api_unsafe_lint() {
    python3 - "$1/Cargo.toml" <<'PY'
import sys
p = sys.argv[1]
with open(p, "r", encoding="utf-8") as f:
    text = f.read()
with open(p, "w", encoding="utf-8") as f:
    f.write(text.replace('unsafe_code = "deny"', 'unsafe_code = "warn"'))
PY
}

mut_downgrade_interface_clippy_lint() {
    python3 - "$1/crates/interface/Cargo.toml" <<'PY'
import sys
p = sys.argv[1]
with open(p, "r", encoding="utf-8") as f:
    text = f.read()
with open(p, "w", encoding="utf-8") as f:
    f.write(text.replace('indexing_slicing = "deny"', 'indexing_slicing = "warn"'))
PY
}

mut_remove_interface_forbid_unsafe() {
    python3 - "$1/crates/interface/src/lib.rs" <<'PY'
import sys
p = sys.argv[1]
with open(p, "r", encoding="utf-8") as f:
    text = f.read()
with open(p, "w", encoding="utf-8") as f:
    f.write(text.replace("#![forbid(unsafe_code)]\n", ""))
PY
}

echo "==> Running hardening guardrail self-tests"
run_case pass "clean repository" "" mut_noop
run_case pass "cfg(test) module excluded cleanly" "" mut_cfg_test_allowed
run_case fail "single-line #[allow(clippy::unwrap_used)] in src/" "disallowed lint override attribute" mut_single_line_allow_api
run_case fail "multi-line #[allow(...)] in src/" "disallowed lint override attribute" mut_multi_line_allow_api
run_case fail "#[expect(clippy::unwrap_used)] in src/" "disallowed lint override attribute" mut_expect_attr_api
run_case fail "#[cfg_attr(all(), allow(...))] in src/" "disallowed lint override attribute" mut_cfg_attr_allow_api
run_case fail "#[allow(clippy::unwrap_used)] in crates/interface/src/" "disallowed lint override attribute" mut_allow_in_interface
run_case fail "allowlisted attr copied to another file" "disallowed lint override attribute" mut_copy_allowlisted_attr_elsewhere
run_case fail ".unwrap() in src/" "disallowed \`.unwrap()\` call" mut_unwrap_api
run_case fail ".unwrap() in crates/interface/src/" "disallowed \`.unwrap()\` call" mut_unwrap_interface
run_case fail ".expect() in src/" "disallowed \`.expect()\` call" mut_expect_call_api
run_case fail "panic!() in src/" "disallowed \`panic!\` macro" mut_panic_macro_api
run_case fail "unreachable!() in crates/interface/src/" "disallowed \`unreachable!\` macro" mut_unreachable_interface
run_case fail "unsafe block in src/" "disallowed \`unsafe\` keyword" mut_unsafe_api
run_case fail "// #[cfg(test)] comment spoof" "disallowed \`.unwrap()\` call" mut_comment_cfg_test_spoof
run_case fail "production fn after #[cfg(test)] mod" "disallowed \`.unwrap()\` call" mut_code_after_cfg_test
run_case fail "disabled [profile.release] overflow-checks" "overflow-checks = true" mut_remove_overflow_checks
run_case fail "downgraded Cargo.toml [lints.clippy] unwrap_used" "unwrap_used = 'deny' or 'forbid'" mut_downgrade_api_clippy_lint
run_case fail "downgraded Cargo.toml [lints.rust] unsafe_code" "unsafe_code = 'deny' or 'forbid'" mut_downgrade_api_unsafe_lint
run_case fail "downgraded crates/interface/Cargo.toml indexing_slicing" "indexing_slicing = 'deny' or 'forbid'" mut_downgrade_interface_clippy_lint
run_case fail "removed #![forbid(unsafe_code)] in crates/interface/src/lib.rs" "#![forbid(unsafe_code)]" mut_remove_interface_forbid_unsafe

echo "PASS: all 21 hardening guardrail self-tests succeeded."
