#!/usr/bin/env python3 -I
# repack-site.py <package.psi> <service> <dist dir> [<file>=<name in site> ...]
# Replaces data/<service>/ of a static-site package (Supervisor.psi, Vault.psi) with the files of <dist dir>,
# as the tree's rule packs them (psibase_package ... DATA GLOB <ui>/dist/* /), plus the named extra files;
# meta.json and script/ are kept as they are. The borrowed package is rewritten in place (it is this scratch
# area's own copy).
import os, sys, zipfile
psi, service, dist = sys.argv[1:4]
extra = dict(reversed(a.split("=", 1)) for a in sys.argv[4:])
prefix = f"data/{service}/"
kept = []
with zipfile.ZipFile(psi) as z:
    for info in z.infolist():
        if not info.filename.startswith("data/"):
            kept.append((info.filename, z.read(info.filename)))
tmp = psi + ".new"
with zipfile.ZipFile(tmp, "w", zipfile.ZIP_DEFLATED) as z:
    for name, body in kept:
        if not name.endswith("/"):
            z.writestr(name, body)
    n = 0
    for root, _, files in os.walk(dist):
        for f in sorted(files):
            full = os.path.join(root, f)
            z.write(full, prefix + os.path.relpath(full, dist)); n += 1
    for name, src in extra.items():
        z.write(src, prefix + name); n += 1
os.replace(tmp, psi)
print(f"{os.path.basename(psi)}: {n} site files, {os.path.getsize(psi)} bytes")
