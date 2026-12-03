#!/bin/bash
# Puts the demo branch's builds into the runtime's package directory (a copy of ~/psibase-bh9-rt, a head-level build):
# Supervisor (site + supervisor.wasm + postinstall), common-lib, Tokens2 (whole), Profiles (its client plugin), Exchange (added).
set -eu
W=$HOME/psibase-exchange-demo; T=$HOME/psibase-exchange-demo-target; D=$HOME/exchange-demo; U=$W/packages/user
PK=$D/runtime/share/psibase/packages
S=$D/build-out; mkdir -p $S
[ -d $S/supervisor-dist ] && { mkdir -p /tmp/trash; mv $S/supervisor-dist /tmp/trash/exchange-demo-supervisor-dist-$$; }
cp -R $U/Supervisor/ui/dist $S/supervisor-dist
cp $T/broker-size/wasm32-unknown-unknown/release/psibase_broker.wasm $S/supervisor.wasm
cp $U/CommonApi/common/packages/common-lib/dist/common-lib.js $S/common-lib.js
cp $T/wasm32-wasip1/release/packages/Tokens2.psi $T/wasm32-wasip1/release/packages/Exchange.psi $S/
cp $T/wasm32-wasip1/release/profiles_client_plugin.wasm $S/profiles-client-plugin.wasm
python3 $D/scripts/runtime.py $PK --supervisor $S/supervisor-dist $S/supervisor.wasm $U/Supervisor/postinstall.json \
    --common-lib $S/common-lib.js Tokens2=$S/Tokens2.psi Exchange=$S/Exchange.psi
python3 - $PK $S/profiles-client-plugin.wasm <<'PY'
import sys, zipfile, json, hashlib, os
pk, wasm = sys.argv[1:3]; src = pk + '/Profiles.psi'; tmp = src + '.new'
zin = zipfile.ZipFile(src); zout = zipfile.ZipFile(tmp, 'w', zipfile.ZIP_DEFLATED); done = False
for item in zin.infolist():
    if item.filename == 'data/profiles/client-plugin.wasm':
        zout.writestr(zipfile.ZipInfo(item.filename, date_time=(1980,1,1,0,0,0)), open(wasm,'rb').read(), zipfile.ZIP_DEFLATED); done = True
    else: zout.writestr(item, zin.read(item.filename), zipfile.ZIP_DEFLATED)
assert done; zout.close(); os.replace(tmp, src)
index = json.load(open(pk + '/index.json'))
for e in index:
    if e['name'] == 'Profiles': e['sha256'] = hashlib.sha256(open(src,'rb').read()).hexdigest(); print('Profiles ->', e['sha256'][:12])
json.dump(index, open(pk + '/index.json', 'w'))
PY
git -C $W rev-parse HEAD > $S/COMMIT
echo assembled from $(cat $S/COMMIT)
