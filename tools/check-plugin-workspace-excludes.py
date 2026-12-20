#!/usr/bin/env python3
"""Cargo finds the plugins' workspace from every one of its members.

`packages/Cargo.toml` is the workspace of the old-style plugins. Some of its
members sit under a folder that holds a workspace of its own
(`packages/system/Cargo.toml`, `packages/user/Cargo.toml`). Cargo started
from such a member's own manifest walks up and stops at the first
`[workspace]` that does not turn the member away, and then fails:

    error inheriting `psibase-plugin-workspace-hack` from workspace root
    manifest's `workspace.dependencies.psibase-plugin-workspace-hack`
    `dependency.psibase-plugin-workspace-hack` was not found in
    `workspace.dependencies`

A nearer workspace turns a member away in one of two ways, and this check
asks for one of them, as cargo does:

  - the member is under a line of that workspace's `exclude`, and under no
    line of its `members` (cargo takes everything under a member's folder
    for the workspace's, whatever `exclude` says); or
  - the member's own manifest names its workspace
    (`workspace = "../../.."` in `[package]`), and that is `packages/`.

The build is not touched by a gap (it starts cargo from
`packages/Cargo.toml` with `-p`), so nothing else says when a member is
added without its line. And one gap breaks more than its own member: cargo
started from ANY member under that folder has by then read the nearer
workspace, and takes it for the root of the member it does not turn away.

Reads manifests only and builds nothing.

usage: check-plugin-workspace-excludes.py SOURCE_DIR
       (the root of the repository)

Exit 0: no gap. 1: a gap (each is printed with the line that closes it).
3: this Python has no `tomllib` (it came with 3.11); not run.
"""
import os
import sys

try:
    import tomllib
except ModuleNotFoundError:
    print('not run: this Python has no tomllib (it came with 3.11)')
    sys.exit(3)


def manifest_of(folder):
    """The parsed `Cargo.toml` of a folder, or None when it has none."""
    path = os.path.join(folder, 'Cargo.toml')
    if not os.path.isfile(path):
        return None
    with open(path, 'rb') as f:
        return tomllib.load(f)


def parts(path):
    return [p for p in path.replace('\\', '/').split('/') if p not in ('', '.')]


def under(lines, rel):
    """Whether `rel` is one of `lines` or inside one (whole path parts)."""
    return any(rel[:len(at)] == at for at in map(parts, lines) if at)


def gaps(packages_dir):
    """What to print for each member a nearer workspace does not turn away."""
    root = (manifest_of(packages_dir) or {}).get('workspace')
    if root is None:
        raise SystemExit(f'no [workspace] in {packages_dir}/Cargo.toml')
    found = []
    for member in root.get('members', []):
        at = parts(member)
        own = manifest_of(os.path.join(packages_dir, *at))
        if own is None:
            found.append(f'packages/Cargo.toml: member "{member}" has no Cargo.toml')
            continue
        up = '/'.join(['..'] * len(at))
        named = own.get('package', {}).get('workspace')
        if named is not None:
            # Said by name: cargo does not walk up at all.
            says = os.path.normpath(os.path.join(packages_dir, *at, named))
            if says != os.path.normpath(packages_dir):
                found.append(f'packages/{"/".join(at)}/Cargo.toml: `workspace = "{named}"` is not '
                             f'packages/ (which lists it as a member); "{up}" is')
            continue
        # Each folder between packages/ and the member that holds a workspace.
        for depth in range(1, len(at)):
            nearer = (manifest_of(os.path.join(packages_dir, *at[:depth])) or {}).get('workspace')
            if nearer is None:
                continue
            where = '/'.join(['packages'] + at[:depth] + ['Cargo.toml'])
            rel = at[depth:]
            if under(nearer.get('members', []), rel):
                found.append(f'packages/{"/".join(at)}/Cargo.toml: `[package]` lacks `workspace = "{up}"` '
                             f'(it is under a member of {where}, where `exclude` does not count)')
            elif not under(nearer.get('exclude', []), rel):
                found.append(f'{where}: `exclude` lacks "{"/".join(rel)}" '
                             f'(member "{member}" of packages/Cargo.toml)')
    return found


def main(argv):
    if len(argv) != 2:
        print(__doc__)
        return 2
    found = gaps(os.path.join(argv[1], 'packages'))
    for line in found:
        print(line)
    if found:
        print(f'{len(found)} to mend: cargo started from a plugin\'s own manifest under '
              'these folders takes the nearer workspace for a root and fails.')
        return 1
    print('cargo finds packages/Cargo.toml from every one of its members')
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))
