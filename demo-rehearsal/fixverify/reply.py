import json, sys
for f in sys.argv[1:]:
    j = json.load(open(f))
    print("==", f.split("/")[-1])
    print("  top-level:", {k: v for k, v in j.items() if k != "trace"})
    t = j.get("trace") or {}
    print("  trace keys:", list(t.keys()), "error:", t.get("error"))
    n = 0; tot = []; other = {}

    def walk(x, depth):
        global n
        if isinstance(x, dict):
            a = x.get("action")
            if isinstance(a, dict) and "method" in a:
                n += 1
                tot.append((depth, a.get("sender"), a.get("service"), a.get("method"), x.get("totalTime"), x.get("error")))
            for k, v in x.items():
                if isinstance(v, (int, float, str)) and any(s in k.lower() for s in ("time", "bill", "cpu", "elapsed", "usage", "cost", "fuel")) and k != "totalTime":
                    other.setdefault(k, []).append(v)
                walk(v, depth + 1)
        elif isinstance(x, list):
            for v in x: walk(v, depth)
    walk(t, 0)
    print("  action traces:", n, "; with an error:", [a for a in tot if a[5]])
    top = [a for a in tot if a[0] == min(d[0] for d in tot)] if tot else []
    for a in top: print("  top action: %s -> %s::%s totalTime=%s error=%s" % a[1:])
    for a in tot:
        if a[3] in ("newAccount", "accept", "transfer") and a[1] != "transact": print("    %s -> %s::%s totalTime=%s" % a[1:5])
    big = sorted(tot, key=lambda a: -(a[4] or 0))[:4]
    print("  largest totalTime:", [(a[2] + "::" + a[3], a[4]) for a in big])
    print("  other time/billing fields anywhere in the reply:", {k: v[:6] for k, v in other.items()} or "none")
