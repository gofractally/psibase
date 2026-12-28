#!/usr/bin/env python3
"""What a node does with a kept-alive connection at its idle timeout, measured.

  keepalive_sweep.py --psinode EXE --label NAME --out DIR [--reps N]
                     [--phases idle,busy] [--lo MS --hi MS --step MS]

Boots one node (EXE: psinode-rs or the C++ psinode) on a unix socket the
way the node tests do (programs/psinode/tests/psinode.py; http-timeout = 4)
and talks to it over raw sockets.

idle  For every gap around the idle timeout (--lo..--hi in --step ms,
      --reps times each; GET and a pushed transaction; alone and beside
      three connections that keep the node busy): connect, GET, wait the
      gap from the end of the reply, look at the socket as urllib3 does
      before it reuses a connection, send the next request.
        served        a reply came
        seen-closed   the look saw the node's close: a client reconnects
        lost          the look saw an open connection and no reply came:
                      "Remote end closed connection without response"
      For a lost push the account it creates is looked for afterwards
      (`processed`): a node must not execute a request it does not answer.
busy  Connections with gaps of 0 to 1 s, queries and pushes mixed, a
      WebSocket open, and short connections that leave without reading
      their reply. A lost reply here is a connection dropped that was not
      idle: a fault of the node, whatever the idle timeout does.

Prints a table (gap -> served / seen-closed / lost) per kind of request,
every lost request, and writes NAME.json and the node's log NAME.node.log
to DIR. Environment as for the node tests: PYTHONPATH with PSIO's Python
package, PATH with the build's `psibase`, PSINODE_RS_PREFIX for psinode-rs
(rust/node/psinode/ci/rust_node_ci.py, step_node_test, sets the same).
A live test: it starts a node.

Measured on 2026-12-07 (12 repetitions of 41 gaps, 3800 to 4200 ms, four
kinds: 1968 requests a node; a machine under load), lost replies:
  Rust node before its idle close looked at the socket   11, at 4000-4070 ms,
                                                          all sent and unread
  Rust node, the close reads what tokio has first          8, at 4000-4060 ms
  Rust node, and asks the socket itself (bytes_waiting)    1, at 4000 ms: the
                                                          send met a closed
                                                          socket (EPIPE)
  C++ node                                                 1, at 4000 ms
No lost push was executed. The busy phase lost nothing on the Rust node
(3500 requests, 5700 short connections); the C++ node ended in it with an
uncaught exception (remote_endpoint: Invalid argument) on a connection
whose client had left.
"""
import argparse, base64, json, os, random, select, socket, sys, threading, time

ap = argparse.ArgumentParser()
ap.add_argument('--psinode', required=True)
ap.add_argument('--label', required=True)
ap.add_argument('--out', required=True)
ap.add_argument('--tests', default=os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..', '..', 'programs', 'psinode', 'tests'),
                help='the directory of psinode.py')
ap.add_argument('--reps', type=int, default=20)
ap.add_argument('--phases', default='idle,busy')
ap.add_argument('--lo', type=int, default=3800)
ap.add_argument('--hi', type=int, default=4200)
ap.add_argument('--step', type=int, default=10)
ap.add_argument('--busy-seconds', type=int, default=60)
args = ap.parse_args()
sys.path.insert(0, args.tests)
import psinode
from psibase import Action, Transaction

os.makedirs(args.out, exist_ok=True)
HOST = 'psibase.localhost'


def read_reply(s):
    """(status, body, bytes received) or (None, why, bytes received)."""
    data = b''
    try:
        while b'\r\n\r\n' not in data:
            chunk = s.recv(65536)
            if not chunk:
                return None, 'eof', len(data)
            data += chunk
        head, _, body = data.partition(b'\r\n\r\n')
        length = 0
        for line in head.split(b'\r\n')[1:]:
            k, _, v = line.partition(b':')
            if k.strip().lower() == b'content-length':
                length = int(v)
        while len(body) < length:
            chunk = s.recv(65536)
            if not chunk:
                return None, 'eof-in-body', len(data)
            body += chunk
            data += chunk
        return int(head.split(b' ', 2)[1]), (head, body), len(data)
    except OSError as e:
        return None, type(e).__name__, len(data)


def get_request(target='/common/tapos/head', host='homepage.' + HOST):
    return [('GET %s HTTP/1.1\r\nHost: %s\r\nAccept-Encoding: identity\r\nConnection: keep-alive\r\n\r\n' % (target, host)).encode()]


def post_request(target, host, body, ctype):
    # http.client sends the head and the body with two sends
    return [('POST %s HTTP/1.1\r\nHost: %s\r\nContent-Type: %s\r\nContent-Length: %d\r\nConnection: keep-alive\r\n\r\n'
             % (target, host, ctype, len(body))).encode(), body]


def exchange(s, parts, precheck=True):
    """('served', status) | ('seen-closed', '') | ('lost', why)"""
    if precheck:
        r, _, _ = select.select([s], [], [], 0)
        if r:
            return 'seen-closed', ''
    try:
        for p in parts:
            s.sendall(p)
    except OSError as e:
        return 'lost', 'send:' + type(e).__name__
    status, what, n = read_reply(s)
    if status is None:
        return 'lost', '%s after %d bytes' % (what, n)
    return 'served', status


def connect(path):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(60)
    s.connect(path)
    return s


names_lock = threading.Lock()
name_counter = [random.randrange(26 ** 4) * 26 ** 3]


def new_name():
    with names_lock:
        name_counter[0] += 1
        i = name_counter[0]
    letters = ''
    for _ in range(8):
        letters = chr(ord('a') + i % 26) + letters
        i //= 26
    return 'ka' + letters


api_lock = threading.Lock()


def packed_push(node, name):
    with api_lock:
        tapos = node.get_tapos()
        trx = Transaction(tapos, actions=[Action('root', 'accounts', 'newAccount',
                                                 {'name': name, 'authService': 'auth-any', 'mode': 2})], claims=[])
        return node.pack_signed_transaction(trx, [])


def push_parts(node, name):
    return post_request('/push_transaction?wait_for=block', 'transact.' + HOST, packed_push(node, name),
                        'application/octet-stream')


def account_exists(node, name):
    with api_lock:
        try:
            node.push_action('root', 'accounts', 'newAccount', {'name': name, 'authService': 'auth-any', 'mode': 2})
            return False
        except psinode.TransactionError as e:
            return 'already exists' in str(e)
        except Exception as e:
            return 'unknown: %r' % (e,)


def rs_threads(node):
    try:
        with api_lock:
            with node.get('/native/admin/rs/threads', service='x-admin') as r:
                if r.status_code != 200:
                    return None
                return r.json()
    except Exception:
        return None


def counters(node):
    t = rs_threads(node)
    if not t:
        return None
    out = {}
    def walk(v):
        if isinstance(v, dict):
            for k, x in v.items():
                if isinstance(x, bool):
                    continue
                if isinstance(x, (int, float)):
                    out[k] = out.get(k, 0) + x
                else:
                    walk(x)
        elif isinstance(v, list):
            for x in v:
                walk(x)
    walk(t)
    return out


def idle_sweep(node, method, results, lost_log, load=0):
    gaps = list(range(args.lo, args.hi + 1, args.step))
    loading = [True]
    # (a question of the producers, asked as nobody: `http` compiles the
    # text and the service refuses the field; it is load, and its answer
    # is not read)
    gql = json.dumps({'query': '{ network { producers { account } } }'}).encode()

    def background():
        # what a test does beside the request that meets the timer: other
        # requests, on connections of their own
        s = connect(node.socketpath)
        while loading[0]:
            parts = get_request() if random.random() < 0.5 else post_request('/graphql', 'producers.' + HOST, gql, 'application/json')
            if exchange(s, parts, precheck=False)[0] != 'served':
                s.close()
                s = connect(node.socketpath)
            time.sleep(random.random() * 0.002)
        s.close()
    loaders = [threading.Thread(target=background) for _ in range(load)]
    for t in loaders:
        t.start()
    label = method + ('+load' if load else '')

    def one(gap_ms):
        try:
            s = connect(node.socketpath)
        except OSError as e:
            results.append((label, gap_ms, None, 'connect-failed', str(e)))
            return
        try:
            name = None
            if method == 'POST':
                name = new_name()
                parts = push_parts(node, name)
            else:
                parts = get_request()
            first = exchange(s, get_request(), precheck=False)
            t0 = time.monotonic()
            if first[0] != 'served':
                results.append((label, gap_ms, None, 'first-' + first[0], first[1]))
                return
            target = t0 + gap_ms / 1000
            while True:
                left = target - time.monotonic()
                if left <= 0:
                    break
                time.sleep(left if left > 0.002 else 0)
            actual = time.monotonic() - t0
            outcome, why = exchange(s, parts)
            processed = None
            if outcome == 'lost':
                if name is not None:
                    time.sleep(2.5)
                    processed = account_exists(node, name)
                lost_log.append({'method': label, 'gap_ms': gap_ms, 'actual_ms': round(actual * 1000, 2), 'why': why,
                                 'wall': time.time(), 'processed': processed})
            results.append((label, gap_ms, round(actual * 1000, 2), outcome, why))
        finally:
            s.close()

    for rep in range(args.reps):
        threads = []
        order = gaps[:]
        random.shuffle(order)
        for g in order:
            t = threading.Thread(target=one, args=(g,))
            t.start()
            threads.append(t)
            time.sleep(0.03)
        for t in threads:
            t.join()
    loading[0] = False
    for t in loaders:
        t.join()


def busy(node, seconds, stats, lost_log):
    stop = time.monotonic() + seconds
    # (a question of the producers, asked as nobody: `http` compiles the
    # text and the service refuses the field; it is load, and its answer
    # is not read)
    gql = json.dumps({'query': '{ network { producers { account } } }'}).encode()

    def worker(kind):
        s = None
        fresh = True
        last = None
        while time.monotonic() < stop:
            if s is None:
                s = connect(node.socketpath)
                fresh, last = True, None
            which = kind if kind != 'mixed' else random.choice(['get', 'gql', 'push'])
            name = None
            if which == 'get':
                parts = get_request()
            elif which == 'gql':
                parts = post_request('/graphql', 'producers.' + HOST, gql, 'application/json')
            else:
                name = new_name()
                parts = push_parts(node, name)
            gap = None if last is None else time.monotonic() - last
            outcome, why = exchange(s, parts, precheck=not fresh)
            last = time.monotonic()
            with names_lock:
                stats[(which, outcome)] = stats.get((which, outcome), 0) + 1
                if outcome == 'served' and why != 200:
                    stats[(which, 'status-%s' % why)] = stats.get((which, 'status-%s' % why), 0) + 1
            if outcome != 'served':
                processed = None
                if outcome == 'lost' and name is not None:
                    time.sleep(2.5)
                    processed = account_exists(node, name)
                lost_log.append({'phase': 'busy', 'kind': which, 'outcome': outcome, 'why': why, 'fresh': fresh,
                                 'gap_ms': None if gap is None else round(gap * 1000, 2), 'wall': time.time(),
                                 'processed': processed})
                s.close()
                s = None
                continue
            fresh = False
            time.sleep(random.choice([0, 0, 0.001, 0.01, 0.05, 0.2, 0.5, 1.0]) * random.random())
        if s is not None:
            s.close()

    def churn():
        # short connections that leave without reading: their table entries
        # and socket numbers are reused while replies for them are on the way
        while time.monotonic() < stop:
            try:
                s = connect(node.socketpath)
                kind = random.choice(['get', 'gql', 'push', 'none'])
                if kind == 'get':
                    parts = get_request()
                elif kind == 'gql':
                    parts = post_request('/graphql', 'producers.' + HOST, gql, 'application/json')
                elif kind == 'push':
                    parts = push_parts(node, new_name())
                else:
                    parts = []
                for p in parts:
                    s.sendall(p)
                if random.random() < 0.5:
                    time.sleep(random.random() * 0.01)
                s.close()
            except OSError:
                pass
            with names_lock:
                stats[('churn', 'done')] = stats.get(('churn', 'done'), 0) + 1
            time.sleep(random.random() * 0.02)

    ws_state = {}

    def websocket():
        s = connect(node.socketpath)
        key = base64.b64encode(os.urandom(16)).decode()
        s.sendall(('GET /subscribe HTTP/1.1\r\nHost: x-events.%s\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n'
                   'Sec-WebSocket-Key: %s\r\nSec-WebSocket-Version: 13\r\n\r\n' % (HOST, key)).encode())
        head = s.recv(4096)
        ws_state['handshake'] = head.split(b'\r\n')[0].decode(errors='replace')
        s.settimeout(1)
        closed = False
        while time.monotonic() < stop:
            try:
                d = s.recv(65536)
                if not d:
                    closed = True
                    break
            except socket.timeout:
                pass
            except OSError:
                closed = True
                break
        ws_state['closed_by_node'] = closed
        s.close()

    threads = [threading.Thread(target=worker, args=(k,)) for k in ['get', 'get', 'gql', 'gql', 'push', 'push', 'mixed', 'mixed', 'mixed', 'mixed']]
    threads += [threading.Thread(target=churn) for _ in range(3)]
    threads.append(threading.Thread(target=websocket))
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    return ws_state


def main():
    report = {'label': args.label, 'psinode': args.psinode}
    with psinode.Cluster(executable=args.psinode, database_cache_policy='disabled',
                         log_filter='Severity >= debug') as cluster:
        (a,) = cluster.complete('aaaaaaa123')
        try:
            a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
            try:
                a.install_local(['XEvents'])
            except Exception as e:
                report['xevents'] = repr(e)[:200]
            # what the node says about keep-alive
            s = connect(a.socketpath)
            s.sendall(get_request()[0])
            status, (head, body), _ = read_reply(s)
            s.close()
            report['reply_headers'] = [l.decode() for l in head.split(b'\r\n')
                                       if l.lower().startswith((b'connection', b'keep-alive', b'http/'))]
            print(args.label, 'reply headers:', report['reply_headers'], flush=True)
            # a push works at all
            name = new_name()
            s = connect(a.socketpath)
            parts = push_parts(a, name)
            for part in parts:
                s.sendall(part)
            status, what, _ = read_reply(s)
            s.close()
            error = None
            if status is not None:
                try:
                    psinode.reply_trace(json.loads(what[1]))
                except psinode.TransactionError as e:
                    error = e.trace['error']
                except Exception as e:
                    error = 'body: %r' % what[1][:200]
            time.sleep(1.5)
            report['push_check'] = [status, error, account_exists(a, name)]
            print('push check: status %s, error %r, the account exists afterwards: %s' % tuple(report['push_check']), flush=True)
            report['counters_start'] = counters(a)
            lost_log = []
            if 'idle' in args.phases:
                results = []
                for load in (0, 3):
                    for method in ('GET', 'POST'):
                        idle_sweep(a, method, results, lost_log, load)
                        print(args.label, method, 'load', load, 'sweep done', time.strftime('%H:%M:%S'), flush=True)
                report['counters_after_idle'] = counters(a)
                table = {}
                for method, gap, actual, outcome, why in results:
                    row = table.setdefault(method, {}).setdefault(gap, {})
                    row[outcome] = row.get(outcome, 0) + 1
                report['idle'] = table
                report['idle_raw'] = results
                for method in table:
                    print('%s %s: gap ms -> served / seen-closed / lost (of %d)' % (args.label, method, args.reps))
                    for gap in sorted(table[method]):
                        row = table[method][gap]
                        other = {k: v for k, v in row.items() if k not in ('served', 'seen-closed', 'lost')}
                        print('  %5d  %3d %3d %3d %s' % (gap, row.get('served', 0), row.get('seen-closed', 0), row.get('lost', 0), other or ''))
            if 'busy' in args.phases:
                stats = {}
                ws = busy(a, args.busy_seconds, stats, lost_log)
                report['busy'] = {'%s/%s' % k: v for k, v in sorted(stats.items())}
                report['busy_ws'] = ws
                report['counters_after_busy'] = counters(a)
                print(args.label, 'busy:', report['busy'], ws, flush=True)
            report['lost'] = lost_log
            print(args.label, 'lost:', json.dumps(lost_log, indent=0)[:6000], flush=True)
            print(args.label, 'counters:', report.get('counters_start'), report.get('counters_after_idle'), report.get('counters_after_busy'))
        finally:
            with open(os.path.join(args.out, args.label + '.json'), 'w') as f:
                json.dump(report, f, indent=1)
            try:
                import shutil
                shutil.copy(a.logpath, os.path.join(args.out, args.label + '.node.log'))
            except Exception as e:
                print('log copy failed', e)


main()
