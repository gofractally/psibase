#!/bin/sh
# A service is the same module, byte for byte, wherever the source tree is
# (gofractally/psibase#2518).
#
#   reproducible-wasm.sh <source tree> <cargo-psibase> <psitest> <work directory>
#
# Copies the Rust sources of the tree into two directories of different
# length and depth, builds the same services in each from nothing, and
# compares the files:
#   profiles, r-profiles         a service and its query service, from the
#                                workspace packages/user (psibase and psio
#                                are path crates outside it; profiles-core
#                                is a crate of the workspace both hold)
#   repro-dup                    rust/test_reproducible: its graph holds one
#                                crate in two versions, which must not get
#                                the same crate id (the build fails if
#                                they do)
# The two builds differ in more than the directory:
#   first     no rustc wrapper configured; the target directory OUTSIDE the
#             sources, as the CMake build has it (in the build directory)
#   second    a rustc wrapper already configured, which must be started
#             for every compiler call and must not change the result; the
#             target directory inside the sources
# Then the first is built again: nothing may be compiled a second time.
#
# Two files being equal says nothing of a path both builds would put in (the
# home directory, a user name) or of one that happens not to reach these
# three services, so two more checks:
#   - no module holds either tree's path, the home directory, or the user's
#     name as a part of a path;
#   - CARGO_MANIFEST_DIR and OUT_DIR (the paths no remapping reaches: `env!`
#     puts them in as strings) appear in the sources that are compiled into
#     services, OUTSIDE their test modules, only where
#     tests/manifest-dir-uses.allow says, with a reason.
#
# Last, the guard itself (it must not go silent):
#   repro-nested                 rust/test_reproducible/nested: its build
#                                script starts a cargo of its own for the
#                                service target. Strict: the build fails and
#                                shows why. Not strict: it passes and says
#                                NOT REPRODUCIBLE, and says it again in a
#                                build that compiles nothing. Strict again,
#                                in that target directory, where everything
#                                is now up to date: it fails all the same.
#   a cargo that fails on the crate cargo-psibase generates around a
#   service: what it printed is shown.
#
# KEEP_WORK, if set, keeps the two trees and the logs of a run that passed
# (a run that fails always keeps them).
# PREVIOUS_WRAPPER, if set, is the wrapper configured for the second build
# (sccache), in place of the script this test writes.
#
# The builds run with PSIBASE_RUSTC_WRAPPER_STRICT (a crate that cannot be
# given a path-free value is an error) and offline, and must leave
# packages/user/Cargo.lock as it is (what --locked would check). On a machine
# whose cargo home does not hold the crates yet, the test fails with cargo's
# "attempting to make an HTTP request, but --offline was specified": build
# the packages once first (`cargo fetch --manifest-path
# packages/user/Cargo.toml` is enough).
#
# What it does not cover: the other services, the packages (.psi), plugin
# builds (cargo component; cargo-psibase does not wrap them), a build on
# another machine, host or toolchain, Windows, a workspace reached through a
# symbolic link, and C++ services. (Another host was
# tried by hand once, 2026-12-12: the x86_64-apple-darwin toolchain of the
# same release gave the same three files as the aarch64-apple-darwin one.)
set -e

if [ $# -ne 4 ]; then
    echo "usage: $0 <source tree> <cargo-psibase> <psitest> <work directory>" >&2
    exit 2
fi
src=$1
cargo_psibase=$2
psitest=$3
work=$4

[ -d "$src/external/psio/rust/psio" ] || { echo "no $src/external/psio/rust/psio" >&2; exit 1; }
[ -x "$cargo_psibase" ] || { echo "no $cargo_psibase" >&2; exit 1; }
[ -x "$psitest" ] || { echo "no $psitest" >&2; exit 1; }

if command -v sha256sum >/dev/null 2>&1; then
    sum() { sha256sum "$1" | cut -c1-64; }
else
    sum() { shasum -a 256 "$1" | cut -c1-64; }
fi

export PSIBASE_RUSTC_WRAPPER_STRICT=1
export CARGO_NET_OFFLINE=true

mkdir -p "$work"
work=$(cd "$work" && pwd)
first=$work/a
first_target=$work/a-target
second=$work/a-second-tree/with-a-longer-name/and/deeper
second_target=$second/target

# Everything this test writes in its work directory.
clean()
{
    rm -rf "$work/a" "$work/a-target" "$work/a-second-tree" \
        "$work/previous-wrapper" "$work/previous-wrapper.log" \
        "$work/first.log" "$work/second.log" "$work/again.log" \
        "$work/nested-strict.log" "$work/nested-1.log" "$work/nested-2.log" \
        "$work/nested-strict-2.log" "$work/other-strict.log" \
        "$work/failing-cargo" "$work/failing-cargo.log" "$work/selfcheck"
}
clean

# A wrapper as a developer may have one: starts what it is given.
if [ -n "$PREVIOUS_WRAPPER" ]; then
    previous=$PREVIOUS_WRAPPER
else
    previous=$work/previous-wrapper
    cat > "$previous" <<EOF
#!/bin/sh
echo "\$1" >> "$work/previous-wrapper.log"
exec "\$@"
EOF
    chmod +x "$previous"
fi

# The sources: what is under version control is not asked of git (the tree
# may be an archive, and external/psio is a repository of its own), so the
# directories that builds write are left out by name.
#
# repro-dup has no lock file in the tree: it gets the one of packages/user,
# which holds every crate it uses but its own three (cargo adds those and
# drops the rest), so the two workspaces resolve to the same versions and
# cannot drift apart.
copy()
{
    mkdir -p "$1/external/psio"
    for dir in packages rust external/psio/rust; do
        mkdir -p "$1/$dir"
        (cd "$src/$dir" && tar -c -f - \
            --exclude node_modules --exclude target --exclude dist \
            --exclude .git --exclude .caches --exclude .svelte-kit .) |
            (cd "$1/$dir" && tar -x -f -)
    done
    cp "$src/packages/user/Cargo.lock" "$1/rust/test_reproducible/service/Cargo.lock"
    cp "$src/packages/user/Cargo.lock" "$1/rust/test_reproducible/nested/Cargo.lock"
}

# build <tree> <target directory> <log>: the three services, both
# workspaces in one target directory (they have the same lock file and
# profile, so the second one finds the crates they share already built).
build()
{
    "$cargo_psibase" --psitest "$psitest" \
        --manifest-path "$1/packages/user/Cargo.toml" --target-dir "$2" \
        -p profiles -p r-profiles build > "$3" 2>&1 &&
    "$cargo_psibase" --psitest "$psitest" \
        --manifest-path "$1/rust/test_reproducible/service/Cargo.toml" --target-dir "$2" \
        -p repro-dup build >> "$3" 2>&1 ||
        { cat "$3"; echo "FAILED: the build in $1" >&2; exit 1; }
    cmp -s "$src/packages/user/Cargo.lock" "$1/packages/user/Cargo.lock" ||
        { echo "FAILED: the build changed packages/user/Cargo.lock in $1" >&2; exit 1; }
}

copy "$first"
copy "$second"

# No wrapper for the first tree, whatever this environment has.
(unset CARGO_BUILD_RUSTC_WRAPPER; RUSTC_WRAPPER= build "$first" "$first_target" "$work/first.log")
(RUSTC_WRAPPER="$previous" build "$second" "$second_target" "$work/second.log")

status=0

if grep -q "NOT REPRODUCIBLE" "$work/first.log" "$work/second.log"; then
    grep -h "NOT REPRODUCIBLE" "$work/first.log" "$work/second.log" | sort -u >&2
    echo "FAILED: a crate kept cargo's own metadata" >&2
    status=1
fi

if [ -n "$PREVIOUS_WRAPPER" ]; then
    echo "the configured wrapper was $PREVIOUS_WRAPPER"
elif [ ! -s "$work/previous-wrapper.log" ]; then
    echo "FAILED: the wrapper that was configured before was not started" >&2
    status=1
else
    echo "the configured wrapper was started $(wc -l < "$work/previous-wrapper.log" | tr -d ' ') times"
fi

for file in profiles.wasm r-profiles.wasm repro-dup.wasm
do
    a=$first_target/wasm32-wasip1/release/$file
    b=$second_target/wasm32-wasip1/release/$file
    if [ ! -f "$a" ] || [ ! -f "$b" ]; then
        echo "FAILED: $file was not built" >&2
        status=1
    elif cmp -s "$a" "$b"; then
        echo "equal      $file  $(wc -c < "$a" | tr -d ' ') bytes  sha256 $(sum "$a")"
    else
        echo "DIFFERENT  $file  $(wc -c < "$a" | tr -d ' ') bytes $(sum "$a")  /  $(wc -c < "$b" | tr -d ' ') bytes $(sum "$b")" >&2
        status=1
    fi
done

# No path of this machine in a module. (Searched as bytes: a path in a
# module is in its data, as it is.)
user=$(id -un)
for file in profiles.wasm r-profiles.wasm repro-dup.wasm
do
    for module in "$first_target/wasm32-wasip1/release/$file" "$second_target/wasm32-wasip1/release/$file"
    do
        [ -f "$module" ] || continue
        for needle in "$first" "$second" "$work" "$src" "$HOME" "/$user/"
        do
            [ -n "$needle" ] && [ "$needle" != "//" ] || continue
            if LC_ALL=C grep -a -F -q -e "$needle" "$module"; then
                echo "FAILED: $module holds the path $needle" >&2
                status=1
            fi
        done
    done
done
[ $status -eq 0 ] && echo "no module holds a path of this machine"

# CARGO_MANIFEST_DIR and OUT_DIR in the sources that are compiled into
# services, outside their test modules.
#
# non_test_uses <tree>: "<lines>:<file>" for every source file with such a
# line that is not inside a `#[cfg(test)] mod ... { }` (the module's lines,
# from the attribute at the start of a line to the `}` at the start of a
# line, are taken out before the lines are counted; a test module that is
# not written that way is counted, which errs on the side of failing).
non_test_uses()
{
    (
        cd "$1"
        for dir in rust/psibase rust/psibase_names rust/psibase_service rust/psibase_macros \
            external/psio/rust
        do
            [ -d "$dir" ] || continue
            find "$dir" -type f -name '*.rs' -path '*/src/*' -not -path '*/target/*' -not -path '*/tests/*'
        done | sort -u | while read -r file
        do
            lines=$(awk '
                skipping && /^}/ { skipping = 0; next }
                skipping { next }
                pending && /^(pub )?mod [A-Za-z_0-9]+ *[{]/ { skipping = 1; pending = 0; next }
                { pending = 0 }
                /^#\[cfg\(test\)\]/ { pending = 1; next }
                { print }
            ' "$file" | grep -c -e CARGO_MANIFEST_DIR -e OUT_DIR || true)
            if [ "$lines" -gt 0 ]; then
                echo "$lines:$file"
            fi
        done
    )
}

# The check checked: a use inside a test module does not count, one outside
# does, and trading one for the other (the same number of lines in the file)
# is seen.
selfcheck=$work/selfcheck
mkdir -p "$selfcheck/rust/psibase/src"
cat > "$selfcheck/rust/psibase/src/lib.rs" <<'END'
pub fn f() {}

#[cfg(test)]
mod tests {
    #[test]
    fn t() {
        let _ = concat!(env!("CARGO_MANIFEST_DIR"), "/vectors.json");
        let _ = env!("OUT_DIR");
    }
}
END
in_tests=$(non_test_uses "$selfcheck")
cat > "$selfcheck/rust/psibase/src/lib.rs" <<'END'
pub fn f() -> &'static str {
    env!("CARGO_MANIFEST_DIR")
}

#[cfg(test)]
mod tests {
    #[test]
    fn t() {
        let _ = env!("OUT_DIR");
    }
}
END
swapped=$(non_test_uses "$selfcheck")
cat > "$selfcheck/rust/psibase/src/lib.rs" <<'END'
pub fn f() -> Option<&'static str> {
    option_env!("OUT_DIR")
}
END
out_dir=$(non_test_uses "$selfcheck")
if [ -z "$in_tests" ] && [ "$swapped" = "1:rust/psibase/src/lib.rs" ] && [ "$out_dir" = "1:rust/psibase/src/lib.rs" ]; then
    echo "the source check tells a use in a test module from one outside it, and sees OUT_DIR"
else
    echo "FAILED: the source check's own check: in tests '$in_tests', swapped '$swapped', OUT_DIR '$out_dir'" >&2
    status=1
fi

allow=$src/rust/cargo-psibase/tests/manifest-dir-uses.allow
found=$(non_test_uses "$src" | sort)
allowed=$(grep -v '^#' "$allow" | grep -v '^[[:space:]]*$' | sort)
if [ "$found" = "$allowed" ]; then
    echo "CARGO_MANIFEST_DIR and OUT_DIR are used outside tests only where manifest-dir-uses.allow says ($(echo "$allowed" | wc -l | tr -d ' ') files)"
else
    echo "FAILED: the uses of CARGO_MANIFEST_DIR and OUT_DIR outside tests in the service-side sources are not the ones in $allow" >&2
    echo "in the tree (<lines>:<file>):" >&2
    echo "$found" >&2
    echo "allowed:" >&2
    echo "$allowed" >&2
    echo "A use outside a test puts the checkout's path into every service; if it is harmless, add it to the list with the reason." >&2
    status=1
fi

# The same tree again: cargo must find everything up to date.
(unset CARGO_BUILD_RUSTC_WRAPPER; RUSTC_WRAPPER= build "$first" "$first_target" "$work/again.log")
if grep -q "Compiling\|Creating" "$work/again.log"; then
    grep "Compiling\|Creating" "$work/again.log" >&2
    echo "FAILED: a second build in one directory compiled again" >&2
    status=1
else
    echo "a second build in one directory compiled nothing"
fi

# The guard. The service whose build script runs its own cargo, in the first
# tree and its target directory (the crates it shares are built).
nested()
{
    "$cargo_psibase" --psitest "$psitest" \
        --manifest-path "$first/rust/test_reproducible/nested/Cargo.toml" \
        --target-dir "$first_target" -p repro-nested build
}
expect()
{
    # expect <log> <text> <what it means>
    if grep -q -e "$2" "$1"; then
        echo "$3"
    else
        cat "$1"
        echo "FAILED: not in the output: $2 ($3)" >&2
        status=1
    fi
}
unset CARGO_BUILD_RUSTC_WRAPPER
export RUSTC_WRAPPER=
if nested > "$work/nested-strict.log" 2>&1; then
    echo "FAILED: strict, a build script's own cargo for the service target was let through" >&2
    status=1
else
    expect "$work/nested-strict.log" "NOT REPRODUCIBLE: .repro-inner. .*is not in the table" \
        "strict: a build script's own cargo fails, and the reason is shown"
fi
if (unset PSIBASE_RUSTC_WRAPPER_STRICT; nested > "$work/nested-1.log" 2>&1) &&
   (unset PSIBASE_RUSTC_WRAPPER_STRICT; nested > "$work/nested-2.log" 2>&1); then
    expect "$work/nested-1.log" "warning.*NOT REPRODUCIBLE: .repro-inner." \
        "not strict: the build passes and says NOT REPRODUCIBLE"
    if grep -q "Compiling\|Creating" "$work/nested-2.log"; then
        cat "$work/nested-2.log"
        echo "FAILED: the second build of repro-nested compiled again" >&2
        status=1
    else
        expect "$work/nested-2.log" "warning.*NOT REPRODUCIBLE: .repro-inner." \
            "not strict: a build that compiles nothing says it again"
    fi
    # Strict after not strict, in the same target directory: cargo compiles
    # nothing (the variable is not a reason for it to), so the wrapper is
    # never asked; cargo-psibase must refuse what the build uses.
    if nested > "$work/nested-strict-2.log" 2>&1; then
        cat "$work/nested-strict-2.log"
        echo "FAILED: strict passed with a crate an earlier build left unreproducible" >&2
        status=1
    elif grep -q "Compiling" "$work/nested-strict-2.log"; then
        cat "$work/nested-strict-2.log"
        echo "FAILED: the strict build after the others compiled something (it was to find all up to date)" >&2
        status=1
    else
        expect "$work/nested-strict-2.log" "error.*NOT REPRODUCIBLE: .repro-inner." \
            "strict after not strict, nothing compiled: it fails, and the reason is shown"
    fi
    # The record is of repro-nested's build script. Another workspace built
    # in the same target directory does not use it, and is not refused.
    if "$cargo_psibase" --psitest "$psitest" \
        --manifest-path "$first/rust/test_reproducible/service/Cargo.toml" \
        --target-dir "$first_target" -p repro-dup build > "$work/other-strict.log" 2>&1 &&
        ! grep -q "NOT REPRODUCIBLE" "$work/other-strict.log"; then
        echo "strict: another workspace in that target directory is not refused for it"
    else
        cat "$work/other-strict.log"
        echo "FAILED: a build that does not use repro-nested was told of its nested crate" >&2
        status=1
    fi
else
    cat "$work/nested-1.log" "$work/nested-2.log" 2>/dev/null || true
    echo "FAILED: repro-nested does not build without the strict variable" >&2
    status=1
fi

# A cargo that cannot build the crate generated around a service (the only
# use cargo-psibase makes of `cargo rustc`), and says why on stderr.
real_cargo=${CARGO:-cargo}
cat > "$work/failing-cargo" <<END
#!/bin/sh
if [ "\$1" = rustc ]; then
    echo "error: the reason only cargo's stderr has" >&2
    exit 101
fi
exec "$real_cargo" "\$@"
END
chmod +x "$work/failing-cargo"
rm -f "$first_target/wasm32-wasip1/release/repro-nested.wasm.from"
if (unset PSIBASE_RUSTC_WRAPPER_STRICT; CARGO="$work/failing-cargo" nested > "$work/failing-cargo.log" 2>&1); then
    echo "FAILED: a cargo that fails on the generated crate was not noticed" >&2
    status=1
else
    expect "$work/failing-cargo.log" "the reason only cargo's stderr has" \
        "a failure on the generated crate shows what cargo said"
fi

# Nothing is left behind when it passed; everything when it did not.
if [ $status -eq 0 ] && [ -z "$KEEP_WORK" ]; then
    clean
fi
exit $status
