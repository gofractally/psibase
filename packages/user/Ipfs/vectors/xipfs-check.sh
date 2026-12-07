#!/bin/bash
# The ids x-ipfs's own uploader (packages/local/XIpfs/tools/upload.py) computes for the
# inputs generate.mjs left in <scratch dir>, beside the ids in vectors.json. The uploader
# talks to a node: a stand-in that answers every request "complete" is started for it on
# <port> (nothing is stored anywhere).
#   xipfs-check.sh <scratch dir> <port>
here="$(cd "$(dirname "$0")" && pwd)"; scratch="$1"; port="$2"
python3 -c "
import http.server, sys
class H(http.server.BaseHTTPRequestHandler):
    def _ok(self):
        n = int(self.headers.get('Content-Length') or 0)
        while n > 0: n -= len(self.rfile.read(min(n, 1 << 20)))
        self.send_response(200); self.send_header('Content-Length', '8'); self.end_headers(); self.wfile.write(b'complete')
    do_GET = do_PUT = _ok
    def log_message(self, *a): pass
http.server.HTTPServer(('127.0.0.1', int(sys.argv[1])), H).serve_forever()" "$port" &
server=$!; sleep 1
python3 - "$here" "$scratch" "$port" <<'PY'
import json, subprocess, sys
here, scratch, port = sys.argv[1:]
same = True
for v in json.load(open(f'{here}/vectors.json'))['vectors']:
    out = subprocess.run([sys.executable, f'{here}/../../../local/XIpfs/tools/upload.py', f'http://127.0.0.1:{port}', f'{scratch}/in-{v["size"]}.bin'], capture_output=True, text=True).stdout.split()
    theirs = out[-1] if out else 'no answer'
    print(v['size'], v['chunks'], 'same' if theirs == v['cid'] else f'DIFFERENT: x-ipfs {theirs}, the IPFS tools {v["cid"]}')
PY
kill $server
