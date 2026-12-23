#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd)"
API_MANIFEST="$REPO_ROOT/Cargo.toml"
INTERFACE_MANIFEST="$REPO_ROOT/crates/interface/Cargo.toml"
INTERFACE_LIB="$REPO_ROOT/crates/interface/src/lib.rs"

offline=false
static_only=false

while (($# > 0)); do
    case "$1" in
        --offline)
            offline=true
            shift
            ;;
        --static-only)
            static_only=true
            shift
            ;;
        -h|--help)
            cat <<'EOF'
Usage: ./scripts/check-hardening.sh [--offline] [--static-only]

Options:
  --offline      Pass --offline to Cargo and Clippy invocations.
  --static-only  Run formatting, manifest/source hardening checks, and shell
                 syntax checks without compiling or fetching Cargo dependencies.
EOF
            exit 0
            ;;
        *)
            echo "unknown option: $1" >&2
            exit 1
            ;;
    esac
done

echo "==> Checking shell script syntax"
bash -n "$REPO_ROOT/scripts/check-hardening.sh"
bash -n "$REPO_ROOT/scripts/test-check-hardening.sh"

echo "==> Checking compile-time hardening guardrails in manifests and onchain src/"
python3 - "$REPO_ROOT" "$API_MANIFEST" "$INTERFACE_MANIFEST" "$INTERFACE_LIB" <<'PY'
import os
import sys
import tomllib
from collections import Counter

repo_root, api_manifest_path, interface_manifest_path, interface_lib_path = sys.argv[1:5]

def lint_level(table: dict, name: str):
    value = table.get(name)
    if isinstance(value, str):
        return value
    if isinstance(value, dict):
        return value.get("level")
    return None

allowed_levels = {"deny", "forbid"}
required_clippy_lints = [
    "unwrap_used",
    "expect_used",
    "panic",
    "todo",
    "unimplemented",
    "indexing_slicing",
    "as_conversions",
    "arithmetic_side_effects",
    "wildcard_enum_match_arm",
]

with open(api_manifest_path, "rb") as f:
    api_manifest = tomllib.load(f)

release_profile = api_manifest.get("profile", {}).get("release", {})
if release_profile.get("overflow-checks") is not True:
    raise SystemExit("Cargo.toml must set [profile.release] overflow-checks = true")

for label, manifest_path in [
    ("Cargo.toml", api_manifest_path),
    ("crates/interface/Cargo.toml", interface_manifest_path),
]:
    with open(manifest_path, "rb") as f:
        manifest = tomllib.load(f)
    lints = manifest.get("lints", {})
    rust_lints = lints.get("rust", {})
    clippy_lints = lints.get("clippy", {})

    if lint_level(rust_lints, "unsafe_code") not in allowed_levels:
        raise SystemExit(f"{label} must set [lints.rust] unsafe_code = 'deny' or 'forbid'")

    for lint_name in required_clippy_lints:
        if lint_level(clippy_lints, lint_name) not in allowed_levels:
            raise SystemExit(
                f"{label} must set [lints.clippy] {lint_name} = 'deny' or 'forbid'"
            )


def tokenize_rust(source: str):
    tokens = []
    n = len(source)
    i = 0
    line = 1

    def is_ident_start(ch: str) -> bool:
        return ch == "_" or ch.isalpha()

    def is_ident_continue(ch: str) -> bool:
        return ch == "_" or ch.isalnum()

    def scan_raw_string(start: int, prefix_len: int):
        nonlocal line
        j = start + prefix_len
        hashes = 0
        while j < n and source[j] == "#":
            hashes += 1
            j += 1
        if j >= n or source[j] != '"':
            return None
        j += 1
        closing = '"' + ("#" * hashes)
        end = source.find(closing, j)
        if end == -1:
            line += source[start:].count("\n")
            return n
        line += source[start : end + len(closing)].count("\n")
        return end + len(closing)

    while i < n:
        ch = source[i]
        if ch in " \t\r\n":
            if ch == "\n":
                line += 1
            i += 1
            continue

        # Line comment
        if ch == "/" and i + 1 < n and source[i + 1] == "/":
            nl = source.find("\n", i + 2)
            if nl == -1:
                break
            line += 1
            i = nl + 1
            continue

        # Nested block comment
        if ch == "/" and i + 1 < n and source[i + 1] == "*":
            depth = 1
            i += 2
            while i < n and depth > 0:
                if source[i] == "\n":
                    line += 1
                    i += 1
                elif source[i] == "/" and i + 1 < n and source[i + 1] == "*":
                    depth += 1
                    i += 2
                elif source[i] == "*" and i + 1 < n and source[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    i += 1
            continue

        # Raw strings and raw identifiers
        if ch == "r":
            end = scan_raw_string(i, 1)
            if end is not None:
                tokens.append(("LIT", '""', line))
                i = end
                continue
            if i + 2 < n and source[i + 1] == "#" and is_ident_start(source[i + 2]):
                tok_line = line
                j = i + 3
                while j < n and is_ident_continue(source[j]):
                    j += 1
                tokens.append(("IDENT", source[i:j], tok_line))
                i = j
                continue

        if ch in ("b", "c"):
            if i + 1 < n and source[i + 1] == "r":
                end = scan_raw_string(i, 2)
                if end is not None:
                    tokens.append(("LIT", '""', line))
                    i = end
                    continue
            if i + 1 < n and source[i + 1] == '"':
                tok_line = line
                i += 2
                while i < n:
                    if source[i] == "\\":
                        if i + 1 < n and source[i + 1] == "\n":
                            line += 1
                        i += 2
                        continue
                    if source[i] == "\n":
                        line += 1
                    if source[i] == '"':
                        i += 1
                        break
                    i += 1
                tokens.append(("LIT", '""', tok_line))
                continue
            if ch == "b" and i + 1 < n and source[i + 1] == "'":
                tok_line = line
                i += 2
                if i < n and source[i] == "\\":
                    i += 2
                    while i < n and source[i] != "'":
                        if source[i] == "\n":
                            line += 1
                        i += 1
                    if i < n:
                        i += 1
                else:
                    while i < n and source[i] != "'":
                        if source[i] == "\n":
                            line += 1
                        i += 1
                    if i < n:
                        i += 1
                tokens.append(("LIT", "''", tok_line))
                continue

        # Normal string literal
        if ch == '"':
            tok_line = line
            i += 1
            while i < n:
                if source[i] == "\\":
                    if i + 1 < n and source[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if source[i] == "\n":
                    line += 1
                if source[i] == '"':
                    i += 1
                    break
                i += 1
            tokens.append(("LIT", '""', tok_line))
            continue

        # Char literal vs lifetime
        if ch == "'":
            tok_line = line
            if i + 1 < n and source[i + 1] == "\\":
                i += 2
                while i < n and source[i] != "'":
                    if source[i] == "\\":
                        i += 2
                        continue
                    if source[i] == "\n":
                        line += 1
                    i += 1
                if i < n:
                    i += 1
                tokens.append(("LIT", "''", tok_line))
                continue
            if i + 2 < n and source[i + 1] != "'" and source[i + 1] != "\n" and source[i + 2] == "'":
                tokens.append(("LIT", "''", tok_line))
                i += 3
                continue
            tokens.append(("PUNCT", "'", tok_line))
            i += 1
            continue

        if is_ident_start(ch):
            tok_line = line
            j = i + 1
            while j < n and is_ident_continue(source[j]):
                j += 1
            tokens.append(("IDENT", source[i:j], tok_line))
            i = j
            continue

        if ch.isdigit():
            tok_line = line
            j = i + 1
            while j < n and (source[j].isalnum() or source[j] == "_"):
                j += 1
            tokens.append(("NUM", source[i:j], tok_line))
            i = j
            continue

        tokens.append(("PUNCT", ch, line))
        i += 1

    return tokens


def match_bracket(tokens, open_idx: int):
    depth = 0
    for idx in range(open_idx, len(tokens)):
        kind, text, _ = tokens[idx]
        if kind == "PUNCT" and text == "[":
            depth += 1
        elif kind == "PUNCT" and text == "]":
            depth -= 1
            if depth == 0:
                return idx
    return len(tokens) - 1


def strip_cfg_test_items(tokens):
    out = []
    i = 0
    n = len(tokens)
    while i < n:
        if (
            tokens[i][0] == "PUNCT"
            and tokens[i][1] == "#"
            and i + 1 < n
            and tokens[i + 1][0] == "PUNCT"
            and tokens[i + 1][1] == "["
        ):
            attrs = []
            j = i
            while (
                j + 1 < n
                and tokens[j][0] == "PUNCT"
                and tokens[j][1] == "#"
                and tokens[j + 1][0] == "PUNCT"
                and tokens[j + 1][1] == "["
            ):
                close_idx = match_bracket(tokens, j + 1)
                inner = [t[1] for t in tokens[j + 2 : close_idx]]
                attrs.append((j, close_idx, inner))
                j = close_idx + 1

            if any(inner == ["cfg", "(", "test", ")"] for _, _, inner in attrs):
                depth = 0
                while j < n:
                    kind, text, _ = tokens[j]
                    if kind == "PUNCT":
                        if text in "{([":
                            depth += 1
                        elif text in "})]":
                            if depth == 0:
                                break
                            depth -= 1
                            if depth == 0 and text == "}":
                                j += 1
                                break
                        elif text == ";" and depth == 0:
                            j += 1
                            break
                    j += 1
                i = j
                continue

            out.extend(tokens[i:j])
            i = j
            continue

        out.append(tokens[i])
        i += 1
    return out


def format_attr(inner: bool, inner_tokens):
    prefix = "#![" if inner else "#["
    parts = [t[1] for t in inner_tokens]
    return prefix + "".join(parts) + "]"


# Require #![forbid(unsafe_code)] at crate root of ambient-auction-interface.
with open(interface_lib_path, "r", encoding="utf-8") as f:
    interface_lib_tokens = strip_cfg_test_items(tokenize_rust(f.read()))

has_interface_forbid_unsafe = False
idx = 0
while idx + 2 < len(interface_lib_tokens):
    if (
        interface_lib_tokens[idx][0] == "PUNCT"
        and interface_lib_tokens[idx][1] == "#"
        and interface_lib_tokens[idx + 1][0] == "PUNCT"
        and interface_lib_tokens[idx + 1][1] == "!"
        and interface_lib_tokens[idx + 2][0] == "PUNCT"
        and interface_lib_tokens[idx + 2][1] == "["
    ):
        close_idx = match_bracket(interface_lib_tokens, idx + 2)
        inner = [t[1] for t in interface_lib_tokens[idx + 3 : close_idx]]
        if inner == ["forbid", "(", "unsafe_code", ")"]:
            has_interface_forbid_unsafe = True
            break
        idx = close_idx + 1
        continue
    idx += 1

if not has_interface_forbid_unsafe:
    raise SystemExit(
        "crates/interface/src/lib.rs must contain #![forbid(unsafe_code)]"
    )

# Pre-existing non-safety style/IDL lint allowances in ambient-auction-api only.
# No panic-freedom or unsafe lint may ever be allowed; ambient-auction-interface has zero allowances.
allowed_allow_counts = {
    ("src/idl.rs", "#![allow(dead_code)]"): 1,
    ("src/instruction/finalize_bundle_verification_v2.rs", "#[allow(non_upper_case_globals)]"): 1,
    ("src/instruction/finalize_bundle_verification_v2.rs", "#[allow(clippy::too_many_arguments)]"): 1,
    ("src/state/bundle_escrow_v2.rs", "#[allow(clippy::too_many_arguments)]"): 2,
    ("src/state/bundle_escrow_v2.rs", "#[allow(non_upper_case_globals)]"): 1,
    ("src/state/bundle_verification_dispute_v2.rs", "#[allow(non_upper_case_globals)]"): 1,
}
seen_allow_counts = Counter()

violations = []
scan_dirs = [
    os.path.join(repo_root, "src"),
    os.path.join(repo_root, "crates", "interface", "src"),
]

for scan_dir in scan_dirs:
    for root, _, files in os.walk(scan_dir):
        for name in sorted(files):
            if not name.endswith(".rs"):
                continue
            full_path = os.path.join(root, name)
            rel_path = os.path.relpath(full_path, repo_root).replace(os.sep, "/")
            with open(full_path, "r", encoding="utf-8") as f:
                source = f.read()

            tokens = strip_cfg_test_items(tokenize_rust(source))
            n = len(tokens)
            i = 0
            while i < n:
                kind, text, lineno = tokens[i]

                if kind == "PUNCT" and text == "#":
                    is_inner = False
                    bracket_idx = None
                    if i + 1 < n and tokens[i + 1][0] == "PUNCT" and tokens[i + 1][1] == "[":
                        bracket_idx = i + 1
                    elif (
                        i + 2 < n
                        and tokens[i + 1][0] == "PUNCT"
                        and tokens[i + 1][1] == "!"
                        and tokens[i + 2][0] == "PUNCT"
                        and tokens[i + 2][1] == "["
                    ):
                        is_inner = True
                        bracket_idx = i + 2

                    if bracket_idx is not None:
                        close_idx = match_bracket(tokens, bracket_idx)
                        inner_tokens = tokens[bracket_idx + 1 : close_idx]
                        for k in range(len(inner_tokens) - 1):
                            if (
                                inner_tokens[k][0] == "IDENT"
                                and inner_tokens[k][1] in ("allow", "expect")
                                and inner_tokens[k + 1][0] == "PUNCT"
                                and inner_tokens[k + 1][1] == "("
                            ):
                                attr_str = format_attr(is_inner, inner_tokens)
                                key = (rel_path, attr_str)
                                seen_allow_counts[key] += 1
                                max_allowed = allowed_allow_counts.get(key, 0)
                                if seen_allow_counts[key] > max_allowed:
                                    violations.append(
                                        f"{rel_path}:{lineno}: disallowed lint override attribute {attr_str}"
                                    )
                                break
                        i = close_idx + 1
                        continue

                if kind == "IDENT" and text == "unsafe":
                    violations.append(f"{rel_path}:{lineno}: disallowed `unsafe` keyword")

                if (
                    kind == "PUNCT"
                    and text == "."
                    and i + 2 < n
                    and tokens[i + 1][0] == "IDENT"
                    and tokens[i + 1][1] in ("unwrap", "expect")
                    and tokens[i + 2][0] == "PUNCT"
                    and tokens[i + 2][1] == "("
                ):
                    violations.append(
                        f"{rel_path}:{tokens[i + 1][2]}: disallowed `.{tokens[i + 1][1]}()` call"
                    )

                if (
                    kind == "IDENT"
                    and text in ("panic", "todo", "unimplemented", "unreachable")
                    and i + 2 < n
                    and tokens[i + 1][0] == "PUNCT"
                    and tokens[i + 1][1] == "!"
                    and tokens[i + 2][0] == "PUNCT"
                    and tokens[i + 2][1] in ("(", "[", "{")
                ):
                    violations.append(f"{rel_path}:{lineno}: disallowed `{text}!` macro")

                i += 1

if violations:
    details = "\n  ".join(violations)
    raise SystemExit(f"hardening violations in onchain src/:\n  {details}")
PY

echo "==> Checking Rust formatting"
(cd "$REPO_ROOT" && cargo fmt --all --check)

if $static_only; then
    echo "PASS: static hardening guardrails succeeded."
    exit 0
fi

echo "==> Running negative self-tests for hardening guardrails"
"$REPO_ROOT/scripts/test-check-hardening.sh"

cargo_args=(--locked)
if $offline; then
    cargo_args+=(--offline)
fi

echo "==> Running strict Clippy (default features)"
(cd "$REPO_ROOT" && cargo clippy "${cargo_args[@]}" --workspace --all-targets -- -D warnings)

echo "==> Running strict Clippy (all features)"
(cd "$REPO_ROOT" && cargo clippy "${cargo_args[@]}" --workspace --all-targets --all-features -- -D warnings)

echo "==> Running workspace tests (default features)"
(cd "$REPO_ROOT" && cargo test "${cargo_args[@]}" --workspace)

echo "==> Running workspace tests (all targets, all features)"
(cd "$REPO_ROOT" && cargo test "${cargo_args[@]}" --workspace --all-targets --all-features)

echo "PASS: all hardening guardrails and tests succeeded."
