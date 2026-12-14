#!/usr/bin/env python3
# reads `psibase push --trace json` on stdin; prints the return value of the named method
import json,sys
t=json.load(sys.stdin)
def walk(a):
    if a.get('action',{}).get('method')==sys.argv[1]: print(json.dumps(a.get('retval')))
    for i in a.get('innerTraces',[]):
        it=i.get('inner',{}).get('ActionTrace')
        if it: walk(it)
if t.get('error'): print('error:',t['error'])
for a in t['actionTraces']: walk(a)
