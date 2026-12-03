#!/bin/bash
# What an account has left as fuel (PSI, in ten-thousandths), read as the account itself: fuel.sh <maker|taker|issuer>
. "$(dirname "$0")/../env.sh"
echo "[{\"sender\":\"$1\",\"service\":\"tokens2\",\"method\":\"getEscrow\",\"data\":{\"token_id\":1,\"address\":{\"trustee\":\"vserver\",\"beneficiary\":\"$1\",\"kind\":2,\"tag\":\"\"}}}]" \
  | P push -s $D/keys/$1.key --trace json --console=false - | python3 -c "
import json,sys
def walk(x):
    if isinstance(x,dict):
        a=x.get('action')
        if isinstance(a,dict) and a.get('method')=='getEscrow' and a.get('sender')=='$1' and x.get('retval') is not None: print(x['retval']); sys.exit(0)
        for v in x.values(): walk(v)
    elif isinstance(x,list):
        for v in x: walk(v)
walk(json.load(sys.stdin))"
