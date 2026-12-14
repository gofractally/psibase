#!/bin/bash
# one line: epoch, sum of tasks written bytes (OS accounting), database memory, db dir size
S=$HOME/claude-linux-drift/demo-rehearsal/db-k8/socket
curl -sS --max-time 5 --unix-socket $S "http://x-admin.psibase.localhost/native/admin/perf" | python3 -c "
import json,sys,time
j=json.load(sys.stdin); print(int(time.time()), sum(t.get(\"written\",0) for t in j[\"tasks\"]), j[\"memory\"][\"database\"])"
