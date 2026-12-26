#!/usr/bin/env python3
"""A provider's daemon signs on proof, against a real network
(gofractally/psibase#2732, step 4).

The network: four producers, a, b, c and d (BFT), each signing its blocks
and commits with a secp256k1 key of its own, and a fifth node, e, that
makes no blocks: it only receives them. `a` boots the chain alone, with a
block key, as a chain begins; the four take office in the chain's first
change of producers. Nothing listens on TCP.

The signing app is deployed from its folder (signing.app). A provider's
REAL daemon (offchain/daemon) asks node e and no other node, with the
chain's id in its configuration: it signs a request only when it has
proven, from block headers and the producers' commits, that the request
was made in a final block.

What the daemon PUBLISHES it gives to a producer (b). A node that makes
no blocks drops what its services send to the producers, so a
transaction given to e is never in a block: it expires. A producer is
believed about nothing by being given a transaction.

What the run states (each line is "ok" or "FAIL"):

  first   a daemon new to the chain follows the producers from the
          chain's first block through the first change, proves the app's
          request and signs it. The signature on the chain verifies
          against the key on the chain, and the journal says where the
          daemon stands and in which block the request was shown
  again   every producer's key is changed in one change of producers. A
          second daemon is started from the point after it that its
          provider names (start) and is asked for a request made before
          that point: no proof leads back, so nothing is signed. Anyone
          asks the service to say it again (sayAgain): it is proven in a
          block of today and signed
  rotate  the first daemon, which stood before that change, is asked for
          a request made after it: it proves it through the change, signs
          and stands after it
  other   a daemon whose configuration names another chain's id signs
          nothing: the line the node shows is not that chain's, and what
          was handed is in its journal with the reason
  three   with one producer stopped (three of four), a request is still
          proven and signed

  proven_live.py --build <prefix with rust/release/psibase and share/psibase/packages>
                 --psinode-rs <binary>
                 --app <apps/signing, built: signing.app and the daemon>
                 --work <empty dir> [--root <the repository>]

The interpreter needs the modules of programs/psinode/tests/requirements.txt.
"""
import argparse
import hashlib
import json
import os
import re
import signal
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))


def retval(trace, method):
    """The answer of one action, out of the trace of its transaction."""
    if isinstance(trace, dict):
        action = trace.get('action')
        if isinstance(action, dict) and action.get('method') == method and trace.get('retval') is not None:
            return trace['retval']
        for value in trace.values():
            found = retval(value, method)
            if found is not None:
                return found
    elif isinstance(trace, list):
        for value in trace:
            found = retval(value, method)
            if found is not None:
                return found
    return None


def make(live_module, attest_module, wait):
    class Run(attest_module.Live):
        # ---- the chain's command line, through one node's socket ----
        def cli(self, node, arguments, stdin=None, limit=300):
            return subprocess.run([self.psibase] + arguments + node.node_args(), input=stdin,
                                  capture_output=True, text=True, timeout=limit)

        def did(self, what, node, arguments, stdin=None):
            r = self.cli(node, arguments, stdin)
            self.check(r.returncode == 0, what + ('' if r.returncode == 0 else ': ' + (r.stdout + r.stderr)[-300:]))
            return r.returncode == 0

        def push(self, node, actions):
            r = self.cli(node, ['push', '--trace', 'error', '-'], json.dumps(actions))
            return r.returncode == 0, (r.stdout + r.stderr)[-300:]

        def answer(self, node, sender, method, data):
            r = self.cli(node, ['push', '--trace', 'json', '-'],
                         json.dumps([{'sender': sender, 'service': 'signhash', 'method': method, 'data': data}]))
            try:
                return retval(json.loads(r.stdout), method)
            except ValueError:
                return None

        # ---- a daemon ----
        def daemon_config(self, name, node, **more):
            """A daemon that asks `node` and publishes through
            `self.publisher`, a producer."""
            folder = os.path.join(self.w, name)
            os.makedirs(folder, mode=0o700)
            config = {'node_url': 'unix:' + node.socket, 'host': 'signhash.psibase.localhost',
                      'chain_url': 'http://psibase.localhost/', 'cli_proxy': 'unix:' + self.publisher.socket,
                      'cli': self.psibase, 'provider': 'prova',
                      'key_path': os.path.join(self.w, 'secrets', 'signer-0.key'),
                      'auth_key_path': os.path.join(self.w, 'provider-account.key'),
                      'deployment': self.deployment, 'journal': os.path.join(folder, 'journal.json')}
            config.update(more)
            path = os.path.join(folder, 'daemon.json')
            with open(path, 'w') as out:
                json.dump(config, out)
            return path

        def once(self, config):
            """One pass of the daemon: its status and what it said."""
            r = subprocess.run([self.daemon, 'once', config], capture_output=True, text=True, timeout=120)
            return r.returncode, [line for line in (r.stdout + r.stderr).splitlines() if line.strip()]

        def until(self, config, test, tries=60, pause=1.5):
            """Passes of the daemon until `test` holds: whether it did, the
            different lines the daemon said on the way, and the seconds."""
            said, started = [], time.time()
            for _ in range(tries):
                _, lines = self.once(config)
                for line in lines:
                    if line not in said:
                        said.append(line)
                if test():
                    return True, said, time.time() - started
                time.sleep(pause)
            return False, said, time.time() - started

        def need(self, ok, what, said=()):
            """A check the rest of the run stands on: when it fails, what
            the daemon said on the way is printed and the run ends."""
            self.check(ok, what)
            if not ok:
                for line in list(said)[-12:]:
                    self.note('the daemon said: ' + line[:300])
                raise RuntimeError('stopped after: ' + what)

        def journal(self, config):
            with open(config) as f:
                path = json.load(f)['journal']
            if not os.path.exists(path):
                return {}
            with open(path) as f:
                return json.load(f)

        # ---- what the app asks, and what the chain holds ----
        def ask(self, node, path, text):
            digest = hashlib.sha256(text.encode()).hexdigest()
            return self.answer(node, 'walkapp', 'requestHash', {'key': 1, 'path': path, 'hash': digest}), digest

        def request(self, node, number):
            return self.answer(node, 'walkapp', 'getRequest', {'request': number}) or {}

        def signed(self, node, number):
            r = self.request(node, number)
            return bool(r.get('complete')) and len(r.get('signature', '')) == 128

        def verifies(self, node, number, digest):
            """The signature on the chain, against the key on the chain,
            checked here with another library than the daemon's."""
            from cryptography.hazmat.primitives import hashes
            from cryptography.hazmat.primitives.asymmetric import ec, utils
            r = self.request(node, number)
            try:
                key = ec.EllipticCurvePublicKey.from_encoded_point(ec.SECP256K1(), bytes.fromhex(r['public_key']))
                signature = bytes.fromhex(r['signature'])
                key.verify(utils.encode_dss_signature(int.from_bytes(signature[:32], 'big'), int.from_bytes(signature[32:], 'big')),
                           bytes.fromhex(digest), ec.ECDSA(utils.Prehashed(hashes.SHA256())))
                return r['hash'] == digest
            except Exception as e:
                self.note('not verified: %r' % e)
                return False

        def block_id(self, node, number):
            return node.api().get_block_header(number + 1)['previous'].lower()

        def leader_of(self, nodes):
            best = (-1, None)
            for n in nodes:
                with open(n.log_path, errors='replace') as f:
                    terms = [int(t) for t in re.findall(r'Starting block production for term (\d+) as %s\b' % re.escape(n.name), f.read())]
                if terms and max(terms) > best[0]:
                    best = (max(terms), n)
            return best[1]

        def final_past(self, node, number, limit=120):
            wait('block %d is final' % number, lambda: node.api().get_block_header()['commitNum'] >= number, limit=limit)

        # ---- the run ----
        def run(self):
            import psinode
            a_ = self.args
            self.daemon = os.path.join(a_.app, 'offchain', 'daemon', 'target', 'release', 'signing-daemon')
            folder = os.path.join(a_.app, 'signing.app')
            self.chain('proven')
            self.w = os.path.join(a_.work, 'provider')
            os.makedirs(self.w, mode=0o700)
            self.signers = {}

            # a boots the chain, alone, with a block key
            first_key = psinode.PrivateKey(psinode.PrivateKey().wif(compressed=True))
            wif = os.path.join(self.w, 'a-block.wif')
            with open(os.open(wif, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as out:
                out.write(first_key.wif() + '\n')
            a = self.node('a', producer=True, extra=['--key', first_key.wif()]).start()
            # (the harness hands these words to `psibase boot` as they are)
            self.packages = ['--block-key', wif, 'Minimal', 'Explorer', 'TestUsers', 'AuthSig']
            self.boot(a)
            chain = self.block_id(a, 2)
            self.note('the chain: %s' % chain)

            # the app, its provider and an app that asks, while a is alone
            self.did('the account signhash is made', a, ['create', '-i', 'signhash'])
            self.did('the app\'s folder is uploaded', a, ['files', 'upload', folder, '-S', 'signhash'])
            self.did('the app is deployed from its folder', a, ['files', 'deploy', folder, '-S', 'signhash'])
            ok, why = self.push(a, [{'sender': 'signhash', 'service': 'http', 'method': 'setPublic', 'data': {'isPublic': True}}])
            self.check(ok, 'FOR THIS THROW-AWAY CHAIN ONLY: signhash\'s host answers the daemon, which has no session' + ('' if ok else ': ' + why))
            with open(os.path.join(folder, 'server', 'service.schema.json')) as f:
                schema = json.load(f)
            ok, why = self.push(a, [{'sender': 'signhash', 'service': 'packages', 'method': 'setSchema', 'data': {'schema': schema}}])
            self.check(ok, 'signhash registers its schema' + ('' if ok else ': ' + why))
            account_key = os.path.join(self.w, 'provider-account.key')
            r = subprocess.run([self.psibase, 'key', 'generate', '-o', account_key], capture_output=True, text=True)
            made = r.returncode == 0 and self.cli(a, ['create', '-k', account_key, 'prova']).returncode == 0 \
                and self.cli(a, ['create', '-i', 'walkapp']).returncode == 0
            self.check(made, 'a provider (prova, with an account key of its own) and an app (walkapp) exist')
            r = subprocess.run([self.daemon, 'generate', os.path.join(self.w, 'secrets')], capture_output=True, text=True)
            self.check(r.returncode == 0, 'the daemon makes the provider\'s custody secret' + ('' if r.returncode == 0 else ': ' + r.stderr[-200:]))
            self.deployment = json.loads(r.stdout)['deployment']
            ok, why = self.push(a, [{'sender': 'signhash', 'service': 'signhash', 'method': 'init',
                                     'data': {'deployment': self.deployment, 'providers': ['prova']}}])
            self.check(ok, 'signhash names its provider' + ('' if ok else ': ' + why))

            # b, c and d; e only receives blocks
            producers = [a]
            for name in 'bcd':
                producers.append(self.node(name, producer=True, peers=[p.socket for p in producers]).start())
            b, c, d = producers[1:]
            e = self.node('e', peers=[b.socket, c.socket]).start()
            everyone = producers + [e]
            self.publisher = b
            wait('all at a\'s head', lambda: min(n.head()[0] for n in everyone) >= a.head()[0] - 2, limit=300)
            first_claim = {'service': first_key.claim()['service'], 'rawData': first_key.claim()['rawData'].hex().upper()}
            self.signers[first_claim['rawData']] = first_key
            keys = {'a': first_claim}
            for p in producers[1:]:
                keys[p.name] = self.new_key(p)
            names = [p.name for p in producers]
            auth = lambda claims: [{'name': n, 'auth': claims[n]} for n in names]
            self.set_keyed(a, auth(keys), [keys['a']])
            wait('four producers', lambda: self.producers_are(a, names), limit=300)
            head = a.head()[0]
            wait('ten blocks under the four', lambda: a.head()[0] >= head + 10, limit=180)
            self.final_past(e, head + 5)
            self.check(self.producers_are(e, names) and 'e' not in names,
                       'four producers with keys of their own (BFT): %s; e makes no blocks and is at block %d, final %d'
                       % (', '.join(names), e.head()[0], e.api().get_block_header()['commitNum']))

            # ---- first ----
            one = self.daemon_config('daemon-1', e, chain=chain)
            self.check(self.answer(a, 'walkapp', 'newKey', {'provider': 'prova'}) == 1, 'first: the app asks prova for a key: key 1')
            published = lambda: bool((self.answer(a, 'walkapp', 'getKey', {'key': 1}) or {}).get('public_root'))
            ok, said, seconds = self.until(one, published)
            self.need(ok, 'first: the daemon publishes the key\'s public half (%.0f s)' % seconds, said)
            number, digest = self.ask(a, [0, 9], 'the first request')
            self.check(number == 1, 'first: the app asks for a signature of a digest: request 1')
            ok, said, seconds = self.until(one, lambda: self.signed(a, 1))
            for line in said:
                self.note('daemon: ' + line[:200])
            self.need(ok, 'first: a daemon new to the chain, asking node e alone, proves the request and signs it (%.0f s after it was asked)' % seconds, said)
            self.check(self.verifies(a, 1, digest), 'first: the signature on the chain verifies against the key on the chain')
            journal = self.journal(one)
            stands = journal.get('stands') or {}
            asked_in = self.request(a, 1).get('requested_block')
            kept = (journal.get('requests') or {}).get('1') or {}
            self.check(stands.get('chain') == chain and stands.get('changes') == 1,
                       'first: the journal says where the daemon stands: this chain, after 1 change of producers (%s)' % {k: str(v)[:16] for k, v in stands.items()})
            self.check(asked_in is not None and kept.get('block') == self.block_id(a, asked_in) and kept.get('hash') == digest,
                       'first: the journal keeps the request as proven, with the id of block %s, in which it was asked' % asked_in)

            # ---- again ----
            # a request made before the change, with no daemon running
            before, before_digest = self.ask(a, [1], 'asked before the change')
            self.check(before == 2, 'again: request 2 is asked, and no daemon runs')
            self.final_past(e, self.request(a, 2).get('requested_block') or 0)
            new = {p.name: self.new_key(p) for p in producers}
            old = [keys[n] for n in names]
            signed_by = [self.signers[k['rawData']] for k in old]
            a.api().register_candidates(auth(new), provers=[p.api() for p in producers], keys=signed_by)
            pushed = a.head()[0]
            a.api().push_action('producers', 'producers', 'setConsensus', {'consensus': {'BftConsensus': {'producers': auth(new)}}}, keys=signed_by)
            wait('the change is under way or over', lambda: a.head()[0] >= pushed + 6, limit=120)
            wait('the change is over', lambda: a.api().get_producers() == (names, []), limit=300)
            changed = a.head()[0]
            wait('blocks after the change', lambda: a.head()[0] >= changed + 8, limit=180)
            self.final_past(e, changed + 4)
            # the point a provider reads from its node: a block after the
            # change, the hash its header names, and the count of changes
            point = self.header_of(e, changed + 4)
            self.check(bool(point), 'again: every producer\'s key is changed in one change of producers; a provider reads a point after it from node e (block %d)' % (changed + 4))
            two = self.daemon_config('daemon-2', e, chain=chain,
                                     start={'consensus': point['consensusState'], 'changes': 2, 'block': point['id']})
            rc, lines = self.once(two)
            for line in lines:
                self.note('daemon 2: ' + line[:220])
            self.check(not self.signed(a, 2) and any('Request 2 is not signed' in line for line in lines),
                       'again: a daemon started from that point is asked for request 2, made before it: it signs nothing and says why')
            ok, why = self.push(a, [{'sender': 'alice', 'service': 'signhash', 'method': 'sayAgain', 'data': {'request': 2}}])
            said_at = a.head()[0]
            self.check(ok, 'again: alice, who owns nothing here, asks the service to say request 2 again' + ('' if ok else ': ' + why))
            ok, said, seconds = self.until(two, lambda: self.signed(a, 2))
            self.check(ok and self.verifies(a, 2, before_digest), 'again: the same daemon proves it in a block of today and signs it (%.0f s); the signature verifies' % seconds)
            for line in said:
                self.note('daemon 2: ' + line[:200])
            kept = (self.journal(two).get('requests') or {}).get('2') or {}
            first_block = self.request(a, 2).get('requested_block')
            self.check(bool(kept.get('block')) and kept.get('block') != self.block_id(a, first_block),
                       'again: the block the journal keeps for it is not block %s, in which it was first asked (it was said again about block %d)' % (first_block, said_at))
            stands = self.journal(two).get('stands') or {}
            self.check(stands.get('changes') == 2 and stands.get('started_at') == point['id'],
                       'again: that daemon stands after 2 changes, and its journal keeps the block its provider named')

            # ---- rotate ----
            number, digest = self.ask(a, [2], 'asked after the change')
            self.check(number == 3, 'rotate: request 3 is asked after the change')
            ok, said, seconds = self.until(one, lambda: self.signed(a, 3))
            self.check(ok and self.verifies(a, 3, digest), 'rotate: the first daemon, which stood before the change, proves request 3 through it and signs (%.0f s)' % seconds)
            for line in said:
                self.note('daemon 1: ' + line[:200])
            stands = self.journal(one).get('stands') or {}
            self.check(stands.get('changes') == 2 and stands.get('consensus', '').lower() == point['consensusState'].lower(),
                       'rotate: it stands after 2 changes now, with the producers the provider of the second daemon read from the node')

            # ---- other ----
            number, digest = self.ask(a, [3], 'asked of a daemon of another chain')
            self.check(number == 4, 'other: request 4 is asked')
            self.final_past(e, self.request(a, 4).get('requested_block') or 0)
            three = self.daemon_config('daemon-3', e, chain='11' * 32)
            rc, lines = self.once(three)
            for line in lines:
                self.note('daemon 3: ' + line[:220])
            refused = self.journal(three).get('refused') or []
            self.check(rc != 0 and not self.signed(a, 4) and len(refused) == 1 and 'why' in refused[0] and 'line' in refused[0],
                       'other: a daemon whose configuration names another chain\'s id signs nothing and stops; what the node handed is in its journal with the reason: %s'
                       % (refused[0].get('why') if refused else 'nothing kept'))
            ok, said, seconds = self.until(one, lambda: self.signed(a, 4))
            self.check(ok and self.verifies(a, 4, digest), 'other: the daemon of this chain signs request 4 (%.0f s)' % seconds)

            # ---- three ----
            leader = self.leader_of(producers)
            stopped = d if leader is not d else c
            stopped.kill()
            head = a.head()[0]
            wait('blocks with one producer stopped', lambda: a.head()[0] >= head + 6, limit=240)
            number, digest = self.ask(a, [4], 'asked while one producer is stopped')
            self.check(number == 5, 'three: %s is stopped (the leader is %s); request 5 is asked' % (stopped.name, leader and leader.name))
            ok, said, seconds = self.until(one, lambda: self.signed(a, 5), tries=120)
            self.check(ok and self.verifies(a, 5, digest), 'three: with three of four producers the request is proven and signed (%.0f s)' % seconds)
            for line in said:
                self.note('daemon 1: ' + line[:200])
            self.check(not any(line for line in e.log_text().splitlines() if 'Starting block production' in line),
                       'node e never made a block')

        def header_of(self, node, number):
            """A block's id and the hash its header names for its
            producers, as a node says them."""
            try:
                found = node.api().graphql('explorer', 'query { block(blockNum: %d) { id header { consensusState } } }' % number)['block']
                return {'id': found['id'].lower(), 'consensusState': found['header']['consensusState'].lower()}
            except Exception as e:
                self.note('header of block %d: %r' % (number, e))
                return None

    return Run


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True)
    parser.add_argument('--psinode-rs', required=True)
    parser.add_argument('--app', required=True, help='apps/signing, built: signing.app and offchain/daemon/target/release/signing-daemon')
    parser.add_argument('--work', required=True)
    parser.add_argument('--root', default=os.path.abspath(os.path.join(HERE, '..', '..', '..')), help='the repository')
    parser.add_argument('--keep', action='store_true', help='keep the node directories after a run that passed')
    parser.add_argument('--rate', type=int, default=3000000)
    args = parser.parse_args()
    for name in ('build', 'psinode_rs', 'app', 'work', 'root'):
        setattr(args, name, os.path.abspath(getattr(args, name)))
    os.makedirs(args.work, exist_ok=True)
    if os.listdir(args.work):
        sys.exit('--work must be empty')
    live = os.path.join(args.root, 'rust', 'node', 'psinode', 'live')
    sys.path.insert(0, os.path.join(args.root, 'external', 'psio', 'python', 'src'))
    sys.path.insert(0, os.path.join(args.root, 'programs', 'psinode', 'tests'))
    sys.path.insert(0, live)
    import delta_attest_live
    import delta_join_live
    import socket_paths
    from state_deltas_live import wait
    run = make(delta_join_live, delta_attest_live, wait)(args)

    def bail(signum, frame):
        raise KeyboardInterrupt()
    signal.signal(signal.SIGTERM, bail)
    try:
        try:
            run.run()
        except Exception as e:
            run.check(False, 'the run: %r' % e)
    finally:
        run.stop_all()
    socket_paths.finish(args.work, not run.failures, args.keep)
    if run.failures:
        print('\nFAILED (%d):' % len(run.failures))
        for failure in run.failures:
            print('  ' + failure)
        sys.exit(1)
    print('\nall checks hold')


if __name__ == '__main__':
    main()
