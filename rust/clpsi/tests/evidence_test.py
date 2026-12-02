#!/usr/bin/env python3
"""Evidence in a client plugin's transaction, against a real node: a client
plugin publishes an ETH bridge deposit with its proof (`host.submit_with`).

The chain, the bridge, its relay, the signers and the fixtures are
bridge_test.py's (see the head of that file for what it needs built). What
is different: the deposit's proof is NOT published by the relayer binary
but by a client plugin, through clpsi: the echo test plugin loaded as the
app `ethbridge` (`prove`), which adds the bridge's own action `deposit`
and one piece of evidence: the claim `verify-eth` checks, and the witness.

  V1  the chain says which verify services are the app's (its package's)
  V2  refused by the client before anything is signed: a key verifier; a
      verify service that is not of the app's package; the same evidence
      from another app's plugin
  V3  without the evidence the chain refuses the action (so it is the
      evidence that makes it pass)
  V4  with it: applied; clpsi says what it carried; the bridge has the deposit

  CLPSI, CLPSI_NODE, BRIDGE_TARGET as bridge_test.py; CLPSI_ECHO: the echo
  plugin's directory [/tmp/clpsi-dev/echo]; CLPSI_PORT [8775] (and the
  next), CLPSI_CHAIN [/tmp/evidence-chain].
"""
import json
import os
import subprocess
import sys
import time

os.environ.setdefault('CLPSI_PORT', '8775')
os.environ.setdefault('CLPSI_CHAIN', '/tmp/evidence-chain')
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bridge_test as b  # noqa: E402
w, check = b.w, b.w.check
ECHO = os.environ.get('CLPSI_ECHO', '/tmp/clpsi-dev/echo')


def claim_of(witness):
    """The claim of a witness, as the relayer computes it (verify-eth's commitment of the fact)."""
    path = b.WORK + '/witness.json'
    json.dump(witness, open(path, 'w'))
    return json.loads(subprocess.check_output([b.RELAYER, 'inspect', path], text=True))['claim']


def prove(user, app, arguments, verify, claim, proof):
    """`prove` of the echo plugin loaded as `app`: the finished process."""
    saved = user.dev
    user.dev = ['--dev', app + '=' + ECHO]
    try:
        args = {'method': 'deposit', 'arguments': arguments, 'verify': verify, 'claim': claim, 'proof': proof}
        return user.clpsi('call', app, 'prove', json.dumps(args), ok=False)
    finally:
        user.dev = saved


def main():
    for path in [w.CLPSI, w.PSIBASE, b.RELAYER, b.DAEMON, b.BEACON, ECHO + '/client-plugin.wasm',
                 b.TARGET + '/wasm32-wasip1/release/packages/EthBridge.psi', b.TARGET + '/wasm32-wasip1/release/packages/Signing.psi']:
        if not os.path.exists(path):
            sys.exit('missing: %s (see the head of this file and of bridge_test.py)' % path)
    b.boot()
    try:
        network = {'genesis_root': '01' * 32, 'genesis_time': int(time.time()) // 12 * 12 - 9000 * 12,
                   'forks': [{'epoch': 0, 'version': '05000000', 'electra': True}]}
        for name in b.PROVIDERS + ['treasury', 'publisher']:
            b.account(name)
        b.start_node(b.PROOF_MS)
        init, proof, error, updated = b.e0_watchdog(network)
        alice = b.Alice('alice')
        alice.dev = ['--dev', 'ethbridge=' + ECHO]
        alice.create()
        b.setup(network, init, proof, applied=error is None)
        # The relay is brought to a finalized slot after the deposit's block: by the relayer, as before.
        if not updated:
            finalized = int(json.loads(b.get('/snapshot'))['relay']['finalized_slot'])
            b.until('the next beacon slot', lambda: b.slot_now(network) > finalized, 30)
            update = b.beacon(b.EVM['deposit']['block'], b.slot_now(network), network)
            b.submit([b.act('publisher', 'ethrelay', 'update', {'fact_json': json.dumps(update['fact'])})], [update])

        print('V   evidence in a client plugin\'s transaction')
        witness = b.FIXTURE['proofs']['deposit']
        arguments = [b.EVM['deposit']['block']['hash'], json.dumps(witness['fact'])]
        claim, proof = claim_of(witness['witness']), json.dumps(witness['witness'], separators=(',', ':'))
        check(len(claim) == 64 and len(proof) > 1000, 'the deposit\'s claim is 32 bytes and its witness %d bytes' % len(proof))
        before = json.loads(b.get('/snapshot'))

        # V2: refused by the client, in words, before anything is signed.
        refused = prove(alice, 'ethbridge', arguments, 'verify-sig', claim, proof)
        check(refused.returncode != 0 and 'checks the signatures of accounts' in refused.stderr, 'V2 a key verifier is never named in evidence: ' + refused.stderr.strip()[-90:])
        refused = prove(alice, 'ethbridge', arguments, 'tokens2', claim, proof)
        check(refused.returncode != 0 and "tokens2 is not a verify service of ethbridge's" in refused.stderr,
              'V2 a service that is not of the app\'s package is refused: ' + refused.stderr.strip()[-110:])
        # V1: what the chain said, in the client's log.
        said = [line for line in w.log_of(alice).splitlines() if 'evidence may name the verify services' in line]
        check(said and 'verify-eth' in said[-1] and 'ethbridge' in said[-1] and 'tokens2' not in said[-1] and 'verify-sig' not in said[-1],
              'V1 the chain says which verify services are ethbridge\'s: ' + (said[-1].split('verify services ')[-1] if said else 'nothing'))
        refused = prove(alice, 'tokens2', arguments, 'verify-eth', claim, proof)
        check(refused.returncode != 0 and "verify-eth is not a verify service of tokens2's" in refused.stderr,
              'V2 another app\'s plugin cannot name the bridge\'s verify service: ' + refused.stderr.strip()[-110:])
        check(json.loads(b.get('/snapshot'))['config'] == before['config'], 'V2 nothing reached the chain')

        # V3: the action alone, with no evidence: the chain refuses it.
        alone = prove(alice, 'ethbridge', arguments, '', '', '')
        check(alone.returncode != 0 and 'clpsi: chain:' in alone.stderr, 'V3 without its evidence the chain refuses the deposit: ' + alone.stderr.strip()[-110:])

        # V4: with it.
        done = prove(alice, 'ethbridge', arguments, 'verify-eth', claim, proof)
        sent_by = int(time.time())
        check(done.returncode == 0 and len(json.loads(done.stdout)) == 64, 'V4 the plugin\'s transaction with the proof is applied: ' + (done.stderr.strip()[-200:] if done.returncode else done.stdout.strip()))
        check('carries evidence: a proof of %d bytes for verify-eth' % len(proof.encode()) in done.stderr, 'V4 clpsi says what the transaction carried')
        applied = [line for line in done.stderr.splitlines() if 'applied in block' in line]
        block = int(applied[-1].split('applied in block ')[1].split()[0]) if applied else 0
        b.until('the bridge has the deposit', lambda: json.loads(b.get('/snapshot'))['config'] != before['config'], 30)
        after = json.loads(b.get('/snapshot'))
        check(after['config'] != before['config'], 'V4 the bridge has the deposit (block %d): %s' % (block, json.dumps(after['config'])[:160]))
        # A SECOND transaction, not the first one pushed again. A transaction's
        # id is its bytes': two identical calls whose expiration (the clock's
        # second + 30) and reference block are the same are ONE transaction,
        # and a node answers a push of one it has applied as applied, so the
        # service would never be asked. The expiration is in whole seconds:
        # the second call is made in a later second than the first ended in,
        # which makes it another transaction whatever the node's head is.
        while int(time.time()) <= sent_by:
            time.sleep(0.05)
        again = prove(alice, 'ethbridge', arguments, 'verify-eth', claim, proof)
        check(again.returncode != 0 and 'already credited' in again.stderr, 'V4 the same deposit a second time is the service\'s to refuse: ' + again.stderr.strip()[-80:])
        print('\n%d checks passed' % w.checks)
    finally:
        for user in w.USERS:
            try:
                user.clpsi('vault', 'stop', ok=False)
            except Exception:
                pass
        if '--keep' not in sys.argv:
            w.stop()


if __name__ == '__main__':
    main()
