#!/usr/bin/env python3
"""Live test: a transaction reaches the leader from wherever it is pushed,
on a network that is not a full mesh.

Three producers (CFT) in a line:

    a --- b --- c

`a` boots the chain and stays the leader; `b` is started with `--peer a`,
`c` with `--peer b`, and nothing else connects them (the test reads every
node's count of peers before and after: 1, 2, 1). A service hands a
transaction to the other producers with a producer message
(RTransact: sendProds). The cases, each a client that pushes transfers to
one node and waits for each to be in a block:

  leader     the node that makes the blocks
  neighbour  the node connected to the leader
  far        the node that is not connected to the leader

What SHOULD hold, and what the checks state: every pushed transfer is in
a block, wherever it was pushed. The test also prints the p2p messages
each node received and sent for each transfer (above what an idle chain
exchanges), and how often the middle node logged "Wrong message type".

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
        is in a block within `limit` seconds, else why not."""
        import psinode
        api = node.api()
        own = lambda account: {"trustee": account, "beneficiary": account, "kind": 0, "tag": ""}
        action = psinode.Action('alice', 'tokens', 'transfer', {
            "token_id": 1, "from": own('alice'), "to": own('bob'), "amount": {"value": 1},
            "memo": "line %s %d" % (case, number), "data": "", "flags": 0, "terms": 0})
        packed = api.pack_signed_transaction(psinode.Transaction(api.get_tapos(timeout=limit), actions=[action], claims=[]), [])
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
        b = self.node('b', producer=True, peers=[a.socket]).start()
        c = self.node('c', producer=True, peers=[b.socket]).start()
        nodes = [a, b, c]
        wait('b and c are at a\'s head', lambda: min(n.head()[0] for n in nodes) >= a.head()[0] - 1, limit=180)
        peers = lambda: [n.status()['peers'] for n in nodes]
        self.check(peers() == [1, 2, 1], 'the nodes are a line: a, b and c have %s peers (1, 2, 1: nothing joined a and c)' % peers())
        a.api().push_action('producers', 'producers', 'setConsensus',
                            {'consensus': {'CftConsensus': {'producers': [{'name': n.name, 'auth': {'service': '', 'rawData': ''}} for n in nodes]}}})
        wait('three producers', lambda: self.producers_are(a, ['a', 'b', 'c']), limit=240)
        head = a.head()[0]
        wait('ten blocks under three producers', lambda: a.head()[0] >= head + 10, limit=120)
        leader = self.leader_of(nodes)
        self.check(leader is not None and leader is not b,
                   'the leader is an end of the line: %s (with the middle node leading there is no node away from the leader)' % (leader and leader.name))
        if leader is None or leader is b:
            return
        far = c if leader is a else a
        self.note('leader %s, its neighbour b, the node not connected to it %s; term %s' % (leader.name, far.name, leader.status().get('term')))

        # what an idle chain exchanges, a second
        before = self.counts(nodes)
        time.sleep(8)
        after = self.counts(nodes)
        idle = {n.name: [(after[n.name][i] - before[n.name][i]) / (after[n.name][3] - before[n.name][3]) for i in (0, 1)] for n in nodes}
        self.note('idle: messages a second received/sent: %s' % ', '.join('%s %.1f/%.1f' % (k, v[0], v[1]) for k, v in idle.items()))

        results = {}
        for case, node in [('leader', leader), ('neighbour', b), ('far', far)]:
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
            results[case] = {'pushed_to': node.name, 'pushed': a_.transfers, 'in_a_block': ok, 'not': why,
                             'messages_per_transfer_received_sent': per}
            self.check(ok == a_.transfers,
                       'pushed to %s (%s): %d of %d transfers are in a block%s' % (
                           node.name, {'leader': 'the leader', 'neighbour': 'connected to the leader', 'far': 'not connected to the leader'}[case],
                           ok, a_.transfers, '' if ok == a_.transfers else '; the others: %s' % why))
            self.note('p2p messages a transfer, received/sent above idle: %s' % ', '.join('%s %.1f/%.1f' % (k, v[0], v[1]) for k, v in per.items()))
        wrong = {n.name: len(re.findall(r'Wrong message type', open(n.log_path, errors='replace').read())) for n in nodes}
        self.note('"Wrong message type" in the logs: %s' % wrong)
        self.check(peers() == [1, 2, 1], 'still a line at the end: %s peers' % peers())
        results['wrong_message_type'] = wrong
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
