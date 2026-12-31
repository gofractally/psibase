#!/bin/bash
# Whether the workspace-hack crates and the lock files that embed them are current.
#
#   tools/check-workspace-hack.sh           check; exit 1 and say what is stale
#   tools/check-workspace-hack.sh --write   regenerate and refresh instead
#
# The four workspaces that have a hack crate (rust, packages, packages/system, packages/user)
# make every member build its dependencies with one set of features, so a crate is compiled
# once per target and not once per package. A hack crate goes stale whenever a member's
# dependencies change; run this with --write in the same commit.
#
# Workspaces that stand alone and depend on a crate of the tree by path have that crate's
# dependency list in their own Cargo.lock (the hack crate's list, or a library's own); some are
# built with --locked (rust/node), so every such lock file is checked and refreshed too.
#
# Needs cargo-hakari (cargo install cargo-hakari --locked). Works offline.
set -u
cd "$(dirname "$0")/.."
write=0
[ "${1:-}" = "--write" ] && write=1
command -v cargo-hakari >/dev/null || { echo "cargo-hakari is not installed: not checked"; exit 2; }
stale=0
for w in rust packages packages/system packages/user; do
    if [ $write = 1 ]; then
        (cd "$w" && cargo hakari generate) || exit 1
        # packages/user has members outside its directory, which manage-deps cannot handle.
        [ "$w" = packages/user ] || (cd "$w" && cargo hakari manage-deps -y) || exit 1
    fi
    (cd "$w" && cargo hakari generate --diff >/dev/null 2>&1 && cargo hakari verify >/dev/null 2>&1) \
        || { echo "stale: the workspace-hack crate of $w"; stale=1; }
done
for lock in $(git ls-files '*Cargo.lock' | grep -vxE '(rust|packages|packages/system|packages/user)/Cargo.lock' | grep -v '^external/'); do
    d=$(dirname "$lock")
    (cd "$d" && cargo metadata --locked --offline --format-version 1 >/dev/null 2>&1) && continue
    # A copy is tried first: a workspace that does not resolve at all (a dependency of its
    # own is missing) is another matter and is only named.
    tmp=$(mktemp) && cp "$lock" "$tmp"
    if (cd "$d" && cargo metadata --offline --format-version 1 >/dev/null 2>&1); then
        if [ $write = 1 ]; then
            echo "refreshed: $lock"
        else
            cp "$tmp" "$lock"; echo "stale: $lock"; stale=1
        fi
    else
        cp "$tmp" "$lock"; echo "does not resolve, not checked: $lock"
    fi
    rm -f "$tmp"
done
[ $stale = 0 ] && echo "workspace-hack crates and dependent lock files are current"
exit $stale
