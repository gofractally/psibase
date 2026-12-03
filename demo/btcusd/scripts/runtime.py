#!/usr/bin/env python3
"""Puts this tree's packages into a package directory (a runtime's, or psitest's) and corrects its index.
   runtime.py <packages dir> [Name=<file.psi> ...] [--supervisor <dist dir> <supervisor.wasm> <postinstall.json>] [--common-lib <file>]
A whole package replaces the one there (the old one is moved to <packages dir>/../replaced-<time>/)."""
import zipfile, json, hashlib, os, sys, shutil, time
pk = sys.argv[1]; args = sys.argv[2:]
old = os.path.join(os.path.dirname(pk.rstrip('/')), 'replaced-%d' % int(time.time())); os.makedirs(old, exist_ok=True)
index = json.load(open(os.path.join(pk, 'index.json')))
def entry(name):
    path = os.path.join(pk, name + '.psi')
    meta = json.loads(zipfile.ZipFile(path).read('meta.json'))
    meta['file'] = name + '.psi'; meta['sha256'] = hashlib.sha256(open(path, 'rb').read()).hexdigest()
    found = [i for i, e in enumerate(index) if e['name'] == name]
    if found:
        was = index[found[0]]
        # keep the index's own shape: only fields it already has, plus the new hash
        index[found[0]] = {**was, **{k: v for k, v in meta.items() if k in was}, 'sha256': meta['sha256']}
        print(name, was['sha256'][:12], '->', meta['sha256'][:12])
    else:
        index.append(meta); print(name, 'added', meta['sha256'][:12])
def keep(name):
    src = os.path.join(pk, name + '.psi')
    if os.path.exists(src) and not os.path.exists(os.path.join(old, name + '.psi')): shutil.copy2(src, os.path.join(old, name + '.psi'))
def rewrite(name, replace, drop_prefix=None, add=None):
    keep(name)
    src = os.path.join(pk, name + '.psi'); tmp = src + '.new'
    zin = zipfile.ZipFile(src); zout = zipfile.ZipFile(tmp, 'w', zipfile.ZIP_DEFLATED); done = set()
    for item in zin.infolist():
        if drop_prefix and item.filename.startswith(drop_prefix): continue
        if item.filename in replace:
            zout.writestr(zipfile.ZipInfo(item.filename, date_time=(1980,1,1,0,0,0)), open(replace[item.filename],'rb').read(), zipfile.ZIP_DEFLATED); done.add(item.filename)
        else:
            zout.writestr(item, zin.read(item.filename), zipfile.ZIP_DEFLATED)
    for arc, path in (add or {}).items():
        zout.writestr(zipfile.ZipInfo(arc, date_time=(1980,1,1,0,0,0)), open(path,'rb').read(), zipfile.ZIP_DEFLATED)
    assert done == set(replace), (name, set(replace) - done)
    zout.close(); os.replace(tmp, src)
i = 0
while i < len(args):
    a = args[i]
    if a == '--supervisor':
        dist, wasm, post = args[i+1:i+4]; i += 4
        site = {}
        for d, _, files in os.walk(dist):
            for f in files:
                full = os.path.join(d, f); site['data/supervisor/' + os.path.relpath(full, dist)] = full
        site['data/supervisor/supervisor.wasm'] = wasm
        assert 'data/supervisor/host.html' in site
        rewrite('Supervisor', {'script/postinstall.json': post}, drop_prefix='data/supervisor/', add=site); entry('Supervisor')
    elif a == '--common-lib':
        lib = args[i+1]; i += 2
        z = zipfile.ZipFile(os.path.join(pk, 'CommonApi.psi')); arc = [n for n in z.namelist() if n.endswith('/common-lib.js')]; z.close()
        assert len(arc) == 1, arc
        rewrite('CommonApi', {arc[0]: lib}); entry('CommonApi')
    else:
        name, path = a.split('=', 1); i += 1
        keep(name); shutil.copyfile(path, os.path.join(pk, name + '.psi')); entry(name)
json.dump(index, open(os.path.join(pk, 'index.json'), 'w'))
