#!/usr/bin/env python3
# trace-find.py <method>: from `psibase push --trace json` on stdin, every trace of <method>: retval and error
import json,sys
def walk(x):
    if isinstance(x,dict):
        a=x.get("action")
        if isinstance(a,dict) and a.get("method")==sys.argv[1]:
            print(json.dumps({"sender":a.get("sender"),"retval":x.get("retval"),"error":x.get("error")}))
        for v in x.values(): walk(v)
    elif isinstance(x,list):
        for v in x: walk(v)
t=json.load(sys.stdin)
if isinstance(t,dict) and t.get("error"): print("transaction error:",str(t["error"])[:400])
walk(t)
