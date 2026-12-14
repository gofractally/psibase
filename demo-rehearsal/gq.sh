#!/bin/bash
# gq.sh <service> '<graphql>' : a GraphQL query over the rehearsal socket
R=$(cd "$(dirname "$0")" && pwd)
curl -sS --unix-socket $R/db/socket -X POST "http://$1.psiber.net/graphql" -H 'Content-Type: application/graphql' -d "$2"; echo
