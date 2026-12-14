import os
s = open("run-demo-invites.sh").read()


def rep(a, b, n=1):
    global s
    assert s.count(a) == n, (a, s.count(a))
    s = s.replace(a, b)


rep("""REDUCE_DISK_BUDGET=${REDUCE_DISK_BUDGET:-yes}
""", """REDUCE_DISK_BUDGET=${REDUCE_DISK_BUDGET:-yes}
# --- additions of run-demo-fix.sh (a copy of run-demo-invites.sh; nothing else differs) ---
#   ARTIFACTS   the node's compiled-module cache directory (psinode-rs --artifacts; its default is <DB>/native-aot-rs)
#   PSIBASE_NATIVE_AOT_CACHE  passed through to the node process if set (psinode-rs itself does not read it)
#   TLS_CERT, TLS_KEY, TLS_CA  for LISTEN=https://...: --tls-cert/--tls-key for the node; TLS_CA for this script's own curl
ARTIFACTS=${ARTIFACTS:-}
TLS_CERT=${TLS_CERT:-}; TLS_KEY=${TLS_KEY:-}; TLS_CA=${TLS_CA:-}
NODE_EXTRA=()
[ -n "$ARTIFACTS" ] && NODE_EXTRA+=(--artifacts "$ARTIFACTS")
[ -n "$TLS_CERT" ] && NODE_EXTRA+=(--tls-cert "$TLS_CERT" --tls-key "$TLS_KEY")
[ -n "${PSIBASE_NATIVE_AOT_CACHE:-}" ] && export PSIBASE_NATIVE_AOT_CACHE
""")
rep("""PORT=${LISTEN##*:}; PORT=${PORT%/}
""", """PORT=${LISTEN##*:}; PORT=${PORT%/}
SCHEME=${LISTEN%%://*}
# a visitor's request through the port: path first, then curl arguments
VIS() { local p=$1; shift
    if [ "$SCHEME" = https ]; then curl -sS --cacert "$TLS_CA" --resolve "x-signup.$HOST:$PORT:127.0.0.1" "https://x-signup.$HOST:$PORT$p" -H "X-Forwarded-For: 203.0.113.9" "$@"
    else curl -sS "http://127.0.0.1:$PORT$p" "${VISITOR[@]}" "$@"; fi; }
""")
rep("""    curl -sS "http://127.0.0.1:$PORT/status" "${VISITOR[@]}"; echo""", """    VIS /status; echo""")
rep("""curl -sS -o /dev/null -w "%{http_code}\\n" "http://127.0.0.1:$PORT$path" "${VISITOR[@]}\"""",
    """VIS "$path" -o /dev/null -w "%{http_code}\\n\"""")
rep("""curl -sS -o /dev/null -w "%{http_code}\\n" -X POST "http://127.0.0.1:$PORT/inviter/accept" "${VISITOR[@]}" -H""",
    """VIS /inviter/accept -o /dev/null -w "%{http_code}\\n" -X POST -H""")
rep("""        --http-timeout "$HTTP_TIMEOUT" --database-max-size "$DB_MAX" > "$LOGS/node.log" 2>&1 &""",
    """        --http-timeout "$HTTP_TIMEOUT" --database-max-size "$DB_MAX" "${NODE_EXTRA[@]}" > "$LOGS/node.log" 2>&1 &""")
open("run-demo-fix.sh", "w").write(s)
os.chmod("run-demo-fix.sh", 0o700)
