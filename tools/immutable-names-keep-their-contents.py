#!/usr/bin/env python3
"""immutable-names-keep-their-contents.py <new package directory> <earlier package directory> [--quiet]

THE CHECK: no file that a site serves as one that never changes has new contents under its old name.

A site's `_immutable.txt` names the files its build named by their contents; the node serves those with
`Cache-Control: max-age=31536000, immutable`, so a browser that has one never asks for it again. A build step
that writes into such a file AFTER its name was chosen gives new contents under the old name: browsers that had
the earlier package keep the earlier file for a year, beside new pages that expect the new one. (The vault's
frame was such a file: its build wrote the address of another file into it after naming it.)

For every package (`*.psi`) present in both directories and every site file that EITHER package lists in its
`_immutable.txt`: if both packages hold a file of that name, their contents must be the same. Contents are
compared as stored; where the stored (`.br`) bytes differ they are compared decompressed with the `brotli`
command, and without that command a difference in the stored bytes counts as a difference.

Prints one line per file that changed under its name, then the totals. Exit status 1 if any did; 2 if the two
directories have no package in common; 0 otherwise. Run it on a build against the package set a network runs,
before that set is replaced."""
import sys, os, glob, re, shutil, subprocess, zipfile

BROTLI = shutil.which("brotli")

def plain(data, name):
    if not name.endswith(".br") or not BROTLI: return data
    r = subprocess.run([BROTLI, "-d", "-c"], input=data, capture_output=True)
    return r.stdout if r.returncode == 0 else data

def sites(package):
    """{account: (names listed immutable, {site path: archive name})}"""
    z = zipfile.ZipFile(package)
    out = {}
    for n in z.namelist():
        m = re.match(r"^site/([-a-z0-9]+)/(.+[^/])$", n)
        if not m: continue
        account, path = m.groups()
        listed, files = out.setdefault(account, (set(), {}))
        if path in ("_immutable.txt", "_immutable.txt.br"):
            listed.update(l.strip().lstrip("/") for l in plain(z.read(n), n).decode().splitlines() if l.strip())
        files[path[:-3] if path.endswith(".br") else path] = n
    return z, out

def main():
    args = [a for a in sys.argv[1:] if a != "--quiet"]; quiet = "--quiet" in sys.argv
    if len(args) != 2: sys.exit(__doc__)
    new_dir, old_dir = args
    both = sorted(set(map(os.path.basename, glob.glob(f"{new_dir}/*.psi"))) & set(map(os.path.basename, glob.glob(f"{old_dir}/*.psi"))))
    if not both:
        print(f"no package is in both {new_dir} and {old_dir}"); sys.exit(2)
    compared = changed = 0
    for package in both:
        nz, new = sites(f"{new_dir}/{package}"); oz, old = sites(f"{old_dir}/{package}")
        for account in sorted(set(new) & set(old)):
            (new_listed, new_files), (old_listed, old_files) = new[account], old[account]
            for path in sorted((new_listed | old_listed) & set(new_files) & set(old_files)):
                compared += 1
                a, b = nz.read(new_files[path]), oz.read(old_files[path])
                if a == b and new_files[path] == old_files[path]: continue
                if plain(a, new_files[path]) == plain(b, old_files[path]) and (BROTLI or new_files[path] == old_files[path]): continue
                changed += 1
                print(f"CHANGED UNDER ITS NAME: {package} {account}/{path}" + ("" if BROTLI else "  (stored bytes differ; no `brotli` command to compare the contents)"))
        if not quiet: print(f"{package}: compared")
    print(f"{len(both)} packages in both, {compared} files served as never changing compared, {changed} changed under an unchanged name")
    sys.exit(1 if changed else 0)

if __name__ == "__main__":
    main()
