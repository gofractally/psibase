#!/usr/bin/env python3
"""Live test: a transaction reaches the leader from wherever it is pushed,
on a network that is not a full mesh.

Three producers (CFT, the default) or four (`--nodes 4 --consensus bft`)
in a line:

    a --- b --- c [--- d]

`a` boots the chain; each next node is started with `--peer` the one
before it, and nothing else connects them (the test reads every node's
count of peers before and after: 1, 2, [2,] 1). A service hands a
transaction to the other producers with a producer message
(RTransact: sendProds). The cases, one for each node, are a client that
pushes transfers to that node and waits for each to be in a block; a case
is named by how many connections the node is from the leader:

  leader     the node that makes the blocks
  neighbour  a node connected to the leader
  far        a node that is not connected to the leader (2 or 3 away)

What SHOULD hold, and what the checks state: every pushed transfer is in
a block, wherever it was pushed, and in the blocks once (the test reads
every block made during the cases and counts each transfer's memo). The
test also prints the p2p messages each node received and sent for each
transfer (above what an idle chain exchanges), how often each node logged
"Wrong message type", and how often it logged that it has no route to a
producer.

With four in a line under BFT the consensus messages themselves go over
more than one connection (three of four must prepare and commit); the
test states whether blocks became irreversible and whether the term moved.

With packages whose RTransact hands a transaction on from its origin only
(claude/rtransact-relay) and a node that does not carry a producer message
past a neighbour, the case `far` fails: the test is red. It goes green
when the node forwards those messages.

  relay_line_live.py --build <prefix with rust/release/psibase and share/psibase/packages>
                     --psinode-rs <binary> --work <empty dir> [--transfers 20]

Nothing listens on TCP. The interpreter needs the modules of
programs/psinode/tests/requirements.txt.
"""
import argparse
import json
import os
import re
import signal
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))
sys.path.insert(0, HERE)
from state_deltas_live import wait  # noqa: E402
import delta_join_live  # noqa: E402
from bank_bench import unix_request  # noqa: E402


class Line(delta_join_live.Live):
    def counts(self, nodes):
        out = {}
        for n in nodes:
            s = n.status()
            out[n.name] = (s['messagesReceived'], s['messagesSent'], s['peers'], time.time())
        return out

    def leader_of(self, nodes):
        """The node that started block production for the highest term
        (its log: "Starting block production for term N as NAME")."""
        best = (-1, None)
        for n in nodes:
            with open(n.log_path, errors='replace') as f:
                terms = [int(t) for t in re.findall(r'Starting block production for term (\d+) as %s\b' % re.escape(n.name), f.read())]
            if terms and max(terms) > best[0]:
                best = (max(terms), n)
        return best[1]

    def push(self, node, case, number, limit):
        """One transfer pushed to `node`; True if the node answered that it
        is in a block within `limit` seconds, else why not. (The transfer
        lives at most 8 seconds after the node's head block, whatever the
        limit: gofractally/psibase#2512.)"""
        import psinode
        api = node.api()
        own = lambda account: {"trustee": account, "beneficiary": account, "kind": 0, "tag": "0"}
        action = psinode.Action('alice', 'tokens', 'transfer', {
            "token_id": 1, "from": own('alice'), "to": own('bob'), "amount": {"value": 1},
            "memo": "line %s %03d." % (case, number), "data": "", "flags": 0, "terms": 0})
        packed = api.pack_signed_transaction(psinode.Transaction(api.get_tapos(timeout=min(limit, 8)), actions=[action], claims=[]), [])
        try:
            status, body = unix_request(node.socket, 'POST', '/push_transaction?wait_for=block', host='transact.psibase.localhost',
                                        body=bytes(packed), content_type='application/octet-stream', timeout=limit + 3)
        except Exception as e:
            return 'no answer in %d s (%s)' % (limit + 3, type(e).__name__)
        if status != 200:
            return 'HTTP %s: %s' % (status, body[:120].decode(errors='replace'))
        try:
            trace = json.loads(body)
        except ValueError:
            return True
        return True if not trace.get('error') else trace['error'][:120]

    def run(self):
        a_ = self.args
        self.chain('line')
        self.packages = ['Minimal', 'Explorer', 'TestUsers']
        a = self.node('a', producer=True).start()
        self.boot(a)
        nodes = [a]
        for name in 'bcd'[:a_.nodes - 1]:
            nodes.append(self.node(name, producer=True, peers=[nodes[-1].socket]).start())
        names = [n.name for n in nodes]
        line = [1] + [2] * (len(nodes) - 2) + [1]
        wait('all are at a\'s head', lambda: min(n.head()[0] for n in nodes) >= a.head()[0] - 1, limit=180)
        peers = lambda: [n.status()['peers'] for n in nodes]
        self.check(peers() == line, 'the nodes are a line: %s have %s peers (%s: nothing else connects them)' % (', '.join(names), peers(), line))
        mode = 'BftConsensus' if a_.consensus == 'bft' else 'CftConsensus'
        a.api().push_action('producers', 'producers', 'setConsensus',
                            {'consensus': {mode: {'producers': [{'name': n.name, 'auth': {'service': '', 'rawData': ''}} for n in nodes]}}})
        wait('%d producers' % len(nodes), lambda: self.producers_are(a, names), limit=240)
        head = a.head()[0]
        wait('ten blocks under %d producers (%s)' % (len(nodes), a_.consensus), lambda: a.head()[0] >= head + 10, limit=180)
        leader = self.leader_of(nodes)
        if len(nodes) == 3:
            self.check(leader is not None and leader is not nodes[1],
                       'the leader is an end of the line: %s (with the middle node leading there is no node away from the leader)' % (leader and leader.name))
            if leader is nodes[1]:
                return
        else:
            self.check(leader is not None, 'there is a leader: %s' % (leader and leader.name))
        if leader is None:
            return
        at = nodes.index(leader)
        first_block = a.head()[0]
        first_status = {n.name: n.status() for n in nodes}
        commit = lambda n: n.api().get_block_header()['commitNum']
        self.note('leader %s; term %s; head %s, irreversible %s' % (
            leader.name, first_status[leader.name].get('term'), leader.head()[0], commit(leader)))

        # what an idle chain exchanges, a second
        before = self.counts(nodes)
        time.sleep(8)
        after = self.counts(nodes)
        idle = {n.name: [(after[n.name][i] - before[n.name][i]) / (after[n.name][3] - before[n.name][3]) for i in (0, 1)] for n in nodes}
        self.note('idle: messages a second received/sent: %s' % ', '.join('%s %.1f/%.1f' % (k, v[0], v[1]) for k, v in idle.items()))

        results = {}
        order = sorted(nodes, key=lambda n: abs(nodes.index(n) - at))
        for node in order:
            away = abs(nodes.index(node) - at)
            case = {0: 'leader', 1: 'neighbour'}.get(away, 'far')
            if case in results:
                case = '%s-%s' % (case, node.name)
            before = self.counts(nodes)
            answers = [self.push(node, case, i, a_.limit) for i in range(a_.transfers)]
            after = self.counts(nodes)
            ok = len([x for x in answers if x is True])
            why = {}
            for x in answers:
                if x is not True:
                    why[x] = why.get(x, 0) + 1
            per = {}
            for n in nodes:
                seconds = after[n.name][3] - before[n.name][3]
                per[n.name] = [(after[n.name][i] - before[n.name][i] - idle[n.name][i] * seconds) / a_.transfers for i in (0, 1)]
            results[case] = {'pushed_to': node.name, 'connections_from_leader': away, 'pushed': a_.transfers, 'in_a_block': ok, 'not': why,
                             'messages_per_transfer_received_sent': per}
            self.check(ok == a_.transfers,
                       'pushed to %s (%s): %d of %d transfers are in a block%s' % (
                           node.name, 'the leader' if away == 0 else '%d from the leader' % away,
                           ok, a_.transfers, '' if ok == a_.transfers else '; the others: %s' % why))
            self.note('p2p messages a transfer, received/sent above idle: %s' % ', '.join('%s %.1f/%.1f' % (k, v[0], v[1]) for k, v in per.items()))
        wrong = {n.name: len(re.findall(r'Wrong message type', open(n.log_path, errors='replace').read())) for n in nodes}
        self.note('"Wrong message type" in the logs: %s' % wrong)
        unrouted = {n.name: len(re.findall(r'this node has no route to', open(n.log_path, errors='replace').read())) for n in nodes}
        self.note('"this node has no route to" in the logs: %s' % unrouted)
        self.check(peers() == line, 'still a line at the end: %s peers' % peers())

        # every transfer is in the blocks once
        wait('the last transfer is in a\'s chain', lambda: min(n.head()[0] for n in nodes) >= leader.head()[0] - 1, limit=60)
        last_block = a.head()[0]
        found = {}
        for number in range(first_block, last_block + 1):
            status, body = unix_request(a.socket, 'GET', '/native/admin/rs/state-delta/%d/block' % number, host='x-admin.psibase.localhost', timeout=20)
            if status != 200:
                self.check(False, 'block %d read from a: HTTP %s' % (number, status))
                break
            for memo in re.findall(rb'line [a-z-]+ \d{3}\.', body):
                found.setdefault(memo.decode(), []).append(number)
        answered = sum(r['in_a_block'] for r in results.values())
        more = {k: v for k, v in found.items() if len(v) != 1}
        self.check(not more and len(found) >= answered,
                   'blocks %d to %d hold %d different transfers, each once (%d were answered as in a block)%s' % (
                       first_block, last_block, len(found), answered, '' if not more else '; more than once: %s' % more))
        last_status = {n.name: n.status() for n in nodes}
        moved = {k: (first_status[k].get('term'), last_status[k].get('term')) for k in last_status}
        behind = {n.name: n.head()[0] - commit(n) for n in nodes}
        self.check(max(behind.values()) <= 10, 'blocks become irreversible on every node: head minus irreversible is %s' % behind)
        self.note('term at the start and the end: %s; head minus irreversible at the end: %s' % (moved, behind))
        results['in_blocks'] = {'first': first_block, 'last': last_block, 'transfers': len(found), 'more_than_once': more}
        results['term'] = moved
        results['wrong_message_type'] = wrong
        results['no_route_logged'] = unrouted
        results['leader'] = leader.name
        print(json.dumps(results), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True)
    parser.add_argument('--psinode-rs', required=True)
    parser.add_argument('--work', required=True)
    parser.add_argument('--transfers', type=int, default=20, help='pushed to each node, one after another')
    parser.add_argument('--limit', type=int, default=8, help='seconds a transfer is valid and is waited for')
    parser.add_argument('--pythonpath', default=os.path.join(ROOT, 'external', 'psio', 'python', 'src'),
                        help="where PSIO's Python package is")
    parser.add_argument('--rate', type=int, default=3000000)
    parser.add_argument('--nodes', type=int, default=3, choices=[3, 4], help='producers in the line')
    parser.add_argument('--consensus', default='cft', choices=['cft', 'bft'])
    args = parser.parse_args()
    args.build = os.path.abspath(args.build)
    args.psinode_rs = os.path.abspath(args.psinode_rs)
    args.work = os.path.abspath(args.work)
    os.makedirs(args.work, exist_ok=True)
    if os.listdir(args.work):
        sys.exit('--work must be empty')
    sys.path.insert(0, args.pythonpath)
    sys.path.insert(0, os.path.join(ROOT, 'programs', 'psinode', 'tests'))
    live = Line(args)

    def bail(signum, frame):
        raise KeyboardInterrupt()
    signal.signal(signal.SIGTERM, bail)
    try:
        live.run()
    finally:
        live.stop_all()
    if live.failures:
        print('\nFAILED (%d):' % len(live.failures))
        for f in live.failures:
            print('  ' + f)
        sys.exit(1)
    print('\nall checks hold')


if __name__ == '__main__':
    main()
