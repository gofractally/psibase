import os
s = open("signup-dev.py").read()


def rep(a, b, n=1):
    global s
    assert s.count(a) == n, (a, s.count(a))
    s = s.replace(a, b)


# every push: the whole reply to a file, status and seconds printed
rep("""def send(actions, claim, sign):
""", """PUSHES = []
def send(actions, claim, sign):
""")
rep("""    r = call('POST', 'invite', '/proxy/transact/push_transaction?wait_for=block',
             headers={'Content-Type': 'application/octet-stream'}, data=s.content, timeout=60)
    return r
""", """    t0 = time.time()
    r = call('POST', 'invite', '/proxy/transact/push_transaction?wait_for=block',
             headers={'Content-Type': 'application/octet-stream'}, data=s.content, timeout=60)
    dt = time.time() - t0
    PUSHES.append(r)
    f = '%s.push%d-%s.reply.json' % (out, len(PUSHES), actions[0]['method'])
    open(f, 'w').write(r.text)
    print('  [push %d: %s] HTTP %d, %.3f s, %d bytes, Content-Type %s, whole reply in %s' % (len(PUSHES), actions[0]['method'], r.status_code, dt, len(r.content), r.headers.get('Content-Type'), f))
    return r
""")
open("signup-dev-fix.py", "w").write(s)
os.chmod("signup-dev-fix.py", 0o700)
