#!/usr/bin/env python3
"""Writes doc/consensus/vectors/delta-attest-rules.json from a model of the
rules of delta-set-attestation.md, section 9 ("The rules, as a block is
applied"), written here from the document and not from the node's code.
The Rust test rust/node/psinode-native/tests/delta_attest_rules.rs holds
the node to the file.

  delta-attest-rules.py <repository root> [<fresh chain json>]

(`freshChain` is not made by the model: it is kept from the file as it
is, or taken from the second argument.) Needs the `cryptography` package
(43 or later, for RFC 6979).

Signatures are deterministic (RFC 6979): the file is the same each time.
"""
import copy
import hashlib
import json
import os
import sys

root = sys.argv[1]
sys.path.insert(0, os.path.join(root, 'programs', 'psinode', 'tests'))
from name import account_to_number  # noqa: E402
from cryptography.hazmat.primitives.asymmetric import ec, utils  # noqa: E402
from cryptography.hazmat.primitives.hashes import SHA256  # noqa: E402
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat  # noqa: E402

PATH = os.path.join(root, 'doc', 'consensus', 'vectors', 'delta-attest-rules.json')
ORDER = 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141
old = json.load(open(PATH)) if os.path.exists(PATH) else {}

sha = lambda b: hashlib.sha256(b).digest()
NAMES = ['alice', 'bob', 'carol', 'dave', 'erin', 'frank', 'grace', 'heidi', 'ivan']
SEVEN = NAMES[:7]


def set_id(n):
    return sha(b'delta-attest-rules set %d' % n).hex()


def commit_hash(set_hex, producer, through):
    return sha(bytes.fromhex(set_hex) + account_to_number(producer).to_bytes(8, 'little') + through.to_bytes(4, 'little')).hex()


def signed_bytes(producer, through, commit_hex):
    return b'psibase.dcommit\0' + account_to_number(producer).to_bytes(8, 'little') + through.to_bytes(4, 'little') + bytes.fromhex(commit_hex)


def key_of(name):
    secret = sha(b'delta-attest-rules key ' + name.encode())
    private = ec.derive_private_key(int.from_bytes(secret, 'big'), ec.SECP256K1())
    public = private.public_key()
    return {
        'secret': secret.hex(),
        'public': public.public_bytes(Encoding.X962, PublicFormat.CompressedPoint).hex(),
        'claim': {'service': 'verify-k1', 'rawData': public.public_bytes(Encoding.DER, PublicFormat.SubjectPublicKeyInfo).hex()},
    }, private


KEYS, PRIVATE = {}, {}
for name in NAMES + ['alice-old']:
    KEYS[name], PRIVATE[name] = key_of(name)
SIGNATURES = []


def sign(key, message):
    # (RFC 6979: the same signature each time)
    r, s = utils.decode_dss_signature(PRIVATE[key].sign(sha(message), ec.ECDSA(utils.Prehashed(SHA256()), deterministic_signing=True)))
    if s > ORDER // 2:
        s = ORDER - s
    return (r.to_bytes(32, 'big') + s.to_bytes(32, 'big')).hex()


def commit(producer, through, set_number, signed_by=None, spoil=None, key=None):
    """A commit of `producer` to the set `set_number` at `through`.
    `signed_by`: whose key signs (the producer's own). `spoil`: 'byte' (a
    byte of the signature is changed) or 'through' (the signature is of
    the commit for another checkpoint). `key`: the key the block is held
    to for this producer (the producer's own)."""
    h = commit_hash(set_id(set_number), producer, through)
    message = signed_bytes(producer, through, h)
    signer = signed_by or producer
    proof = sign(signer, signed_bytes(producer, through + 1, commit_hash(set_id(set_number), producer, through + 1)) if spoil == 'through' else message)
    if spoil == 'byte':
        proof = proof[:-2] + '%02x' % (int(proof[-2:], 16) ^ 1)
    held_to = key or producer
    verifies = signer == held_to and spoil is None
    entry = {'signed': message.hex(), 'key': held_to, 'proof': proof, 'verifies': verifies}
    if entry not in SIGNATURES:
        SIGNATURES.append(entry)
    return {'producer': producer, 'through': through, 'set': set_id(set_number), 'commit': h, 'proof': proof, 'key': held_to, 'verifies': verifies}


def row(producer, through, set_number):
    return {'producer': producer, 'through': through, 'commit': commit_hash(set_id(set_number), producer, through)}


def ref(through, set_number):
    return {'through': through, 'id': set_id(set_number)}


def attest(revealed=None, revealed_at=0, attested=None, attested_at=0, changes=()):
    return {'revealed': revealed, 'revealedAt': revealed_at, 'attested': attested, 'attestedAt': attested_at, 'changes': [list(c) for c in changes]}


# ---- the model: section 9, "The rules, as a block is applied" ----
class Refused(Exception):
    pass


def apply(state, block):
    commits = {(c['through'], c['producer']): c['commit'] for c in state['commits']}
    a = copy.deepcopy(state['attest']) if state['attest'] else attest()
    written = state['attest'] is not None
    num, irreversible = block['num'], block['irreversible']
    current, nxt = block['producers'], block['nextProducers']
    # step 1, C8
    if a['revealed'] is not None and a['attested'] != a['revealed'] and a['revealedAt'] <= irreversible:
        a['attested'], a['attestedAt'] = a['revealed'], a['revealedAt']
        written = True
    # step 2, C9
    if block['previousWithinChange'] and num > 0:
        within = num - 1
        if a['changes'] and a['changes'][-1][1] + 1 == within:
            a['changes'][-1][1] = within
            written = True
        elif a['changes'] and a['changes'][-1][1] >= within:
            pass
        else:
            a['changes'].append([within, within])
            written = True
    # step 3, C2 and C1
    if block['deltaCommits'] is not None:
        if not block['deltaCommits']:
            raise Refused('deltaCommits is an empty list')
        seen = []
        for c in block['deltaCommits']:
            if c['producer'] in seen:
                raise Refused('two commits of one producer in the block')
            seen.append(c['producer'])
            if not c['verifies']:
                raise Refused('C1: the signature does not verify')
            if c['through'] > irreversible:
                raise Refused('C2: the checkpoint is not irreversible')
            if a['revealed'] is not None and a['revealed']['through'] >= c['through']:
                raise Refused('C2: a set at or after the checkpoint has been revealed')
            if any(first <= c['through'] <= last for first, last in a['changes']):
                raise Refused('C9: the checkpoint is within a change of the producers')
            if c['producer'] not in current and (nxt is None or c['producer'] not in nxt):
                raise Refused('C2: not a producer of the block')
            if (c['through'], c['producer']) in commits:
                raise Refused('C2: the state has a commit of that producer for that checkpoint')
            own = sorted(k for k in commits if k[1] == c['producer'])
            if len(own) >= 16:
                for k in own[:len(own) + 1 - 16]:
                    del commits[k]
            commits[(c['through'], c['producer'])] = c['commit']
    # step 4, C5, then C3 and C6
    s = block['deltaSet']
    if s is not None:
        if a['revealed'] is not None and a['revealed']['through'] >= s['through']:
            raise Refused('C5: not after the set revealed last')
        for producers in [current] + ([nxt] if nxt is not None else []):
            need = len(producers) * 2 // 3 + 1
            have = sum(1 for p in dict.fromkeys(producers)
                       if commits.get((s['through'], p)) == sha(bytes.fromhex(s['id']) + account_to_number(p).to_bytes(8, 'little') + s['through'].to_bytes(4, 'little')).hex())
            if not producers or have < need:
                raise Refused('C5: fewer than two thirds of a set of producers match')
        commits = {k: v for k, v in commits.items() if k[0] > s['through']}
        a['revealed'], a['revealedAt'] = {'through': s['through'], 'id': s['id']}, num
        a['changes'] = [c for c in a['changes'] if c[1] > s['through']]
        written = True
    return {
        # in key order: by checkpoint, then by the producer's number (the key has both big-endian)
        'commits': [{'producer': p, 'through': t, 'commit': h}
                    for (t, p), h in sorted(commits.items(), key=lambda kv: (kv[0][0], account_to_number(kv[0][1])))],
        'attest': a if written else None,
    }


CASES = []


def case(name, rule, state_commits, state_attest, num, irreversible, commits=None, reveal=None, producers=SEVEN, nxt=None, within=False):
    state = {'commits': sorted(state_commits, key=lambda c: (c['through'], account_to_number(c['producer']))), 'attest': state_attest}
    block = {'num': num, 'irreversible': irreversible, 'previousWithinChange': within, 'producers': list(producers),
             'nextProducers': None if nxt is None else list(nxt), 'deltaCommits': commits, 'deltaSet': reveal}
    entry = {'name': name, 'rule': rule, 'state': state, 'block': block}
    try:
        entry['outcome'] = 'accepted'
        entry['after'] = apply(state, block)
    except Refused as why:
        entry['outcome'] = 'refused'
        entry['why'] = str(why)
    assert name not in [c['name'] for c in CASES], name
    CASES.append(entry)
    return entry


def accepted(*args, **kw):
    entry = case(*args, **kw)
    assert entry['outcome'] == 'accepted', (entry['name'], entry.get('why'))
    return entry


def refused(why, *args, **kw):
    entry = case(*args, **kw)
    assert entry['outcome'] == 'refused' and entry['why'].startswith(why), (entry['name'], entry.get('why'))
    return entry


five = lambda through, n, names=SEVEN[:5]: [row(p, through, n) for p in names]

# ---- C8 ----
accepted('C8: the revealing block is irreversible', 'C8', [], attest(ref(40, 1), 45), 47, 45)
accepted('C8: the revealing block is not yet irreversible', 'C8', [], attest(ref(40, 1), 45), 47, 44)
accepted('C8: a newer set takes the place of the attested one', 'C8', [], attest(ref(44, 2), 49, ref(40, 1), 45), 52, 50)
accepted('C8: nothing revealed, no row is written', 'C8', [], None, 47, 45)
# ---- C9, the record ----
accepted('C9: the block before is within a change; no row before', 'C9', [], None, 3, 2, within=True)
accepted('C9: the range is extended', 'C9', [], attest(changes=[(10, 12)]), 14, 12, within=True)
accepted('C9: a new range', 'C9', [], attest(changes=[(10, 12)]), 20, 18, within=True)
accepted('C9: the block before is in the last range already', 'C9', [], attest(changes=[(10, 13)]), 14, 12, within=True)
accepted('C9: no change pending, the ranges stay', 'C9', [], attest(changes=[(10, 13)]), 20, 18)
# ---- C2 ----
accepted('C2: a commit is a row', 'C2', [], None, 50, 48, commits=[commit('alice', 44, 1)])
accepted('C2: the checkpoint is the irreversible block', 'C2', [], None, 50, 48, commits=[commit('alice', 48, 1)])
refused('C2: the checkpoint is not irreversible', 'C2: the checkpoint is after the irreversible block', 'C2', [], None, 50, 48, commits=[commit('alice', 49, 1)])
refused('C2: a set at or after', 'C2: the set at the checkpoint has been revealed', 'C2', [], attest(ref(44, 1), 46, ref(44, 1), 46), 50, 48,
        commits=[commit('alice', 44, 1)])
refused('C2: a set at or after', 'C2: a set after the checkpoint has been revealed', 'C2', [], attest(ref(48, 1), 50, ref(48, 1), 50), 54, 52,
        commits=[commit('alice', 44, 2)])
accepted('C2: the checkpoint after the revealed one', 'C2', [], attest(ref(44, 1), 46, ref(44, 1), 46), 54, 52, commits=[commit('alice', 48, 2)])
refused('C2: not a producer', 'C2: not a producer of the block', 'C2', [], None, 50, 48, commits=[commit('heidi', 44, 1)])
accepted('C2: a producer of the next set, during a change', 'C2', [], None, 50, 30, commits=[commit('heidi', 28, 1)],
         nxt=SEVEN[:6] + ['heidi'], within=True)
accepted('C2: a producer of the current set only, during a change', 'C2', [], None, 50, 30, commits=[commit('grace', 28, 1)],
         nxt=SEVEN[:6] + ['heidi'], within=True)
refused('C2: the state has a commit', 'C2: the state has a commit of that producer for that checkpoint', 'C2', [row('alice', 44, 1)], None, 50, 48,
        commits=[commit('alice', 44, 1)])
refused('C2: the state has a commit', 'C2: the state has a commit of that producer for that checkpoint, to another set', 'C2', [row('alice', 44, 2)], None, 50, 48,
        commits=[commit('alice', 44, 1)])
accepted('C2: a second producer for the same checkpoint, to another set', 'C2', [row('alice', 44, 1)], None, 50, 48, commits=[commit('bob', 44, 2)])
accepted('C2: the same producer for another checkpoint, in a later block', 'C2', [row('alice', 44, 1)], None, 54, 52, commits=[commit('alice', 48, 2)])
refused('two commits of one producer', 'one commit of a producer in a block', 'C10', [], None, 54, 52, commits=[commit('alice', 44, 1), commit('alice', 48, 2)])
refused('two commits of one producer', 'one commit of a producer in a block: the second after another producer', 'C10', [], None, 54, 52,
        commits=[commit('alice', 44, 1), commit('bob', 44, 1), commit('alice', 48, 2)])
refused('deltaCommits is an empty list', 'the list of commits is not empty', 'form', [], None, 54, 52, commits=[])
accepted('several producers in one block', 'C2', [], None, 54, 52, commits=[commit('bob', 48, 1), commit('alice', 44, 1), commit('carol', 48, 2)])
refused('C2: the checkpoint is not irreversible', 'a refused commit refuses the block: the commits before it are not written', 'C2', [], None, 54, 52,
        commits=[commit('alice', 44, 1), commit('bob', 53, 1)])
# ---- C1 ----
refused('C1', 'C1: signed with another producer\'s key', 'C1', [], None, 50, 48, commits=[commit('alice', 44, 1, signed_by='bob')])
refused('C1', 'C1: a byte of the signature is changed', 'C1', [], None, 50, 48, commits=[commit('alice', 44, 1, spoil='byte')])
refused('C1', 'C1: the signature is of the commit for another checkpoint', 'C1', [], None, 50, 48, commits=[commit('alice', 44, 1, spoil='through')])
refused('C1', 'C1: signed with the key the producer had before', 'C1', [], None, 50, 48, commits=[commit('alice', 44, 1, signed_by='alice-old')])
accepted('C1: the key the producer has in the set the block is made under', 'C1', [], None, 50, 48,
         commits=[commit('alice', 44, 1, signed_by='alice-old', key='alice-old')])
# ---- C9, the commits ----
refused('C9', 'C9: the checkpoint is the first block of a range', 'C9', [], attest(changes=[(24, 27)]), 40, 38, commits=[commit('alice', 24, 1)])
refused('C9', 'C9: the checkpoint is the last block of a range', 'C9', [], attest(changes=[(24, 27)]), 40, 38, commits=[commit('alice', 27, 1)])
accepted('C9: the checkpoint is the block after a range', 'C9', [], attest(changes=[(24, 27)]), 40, 38, commits=[commit('alice', 28, 1)])
accepted('C9: the checkpoint is the block before a range', 'C9', [], attest(changes=[(24, 27)]), 40, 38, commits=[commit('alice', 23, 1)])
refused('C9', 'C9: this block adds the block before it to the ranges, and a commit names that block', 'C9', [], None, 29, 28,
        commits=[commit('alice', 28, 1)], producers=['alice'], nxt=['alice', 'bob'], within=True)
# ---- the bound of 16 ----
sixteen = [row('alice', 100 + 4 * i, i) for i in range(16)]
accepted('a producer has 15 rows: all are kept', 'bound', sixteen[1:] + [row('bob', 100, 0)], None, 180, 178, commits=[commit('alice', 164, 16)])
accepted('a producer has 16 rows: the one with the lowest checkpoint goes', 'bound', sixteen + [row('bob', 100, 0)], None, 180, 178,
         commits=[commit('alice', 164, 16)])
accepted('a producer has 16 rows: a commit below them all takes the place of the lowest', 'bound', sixteen, None, 180, 178, commits=[commit('alice', 96, 16)])
# ---- C5 ----
accepted('C5: five of seven', 'C5', five(44, 1), None, 50, 48, reveal=ref(44, 1))
refused('C5: fewer than two thirds', 'C5: four of seven', 'C5', five(44, 1)[:4], None, 50, 48, reveal=ref(44, 1))
refused('C5: fewer than two thirds', 'C5: five rows, one of them to another set', 'C5', five(44, 1)[:4] + [row('erin', 44, 2)], None, 50, 48, reveal=ref(44, 1))
refused('C5: fewer than two thirds', 'C5: five rows for another checkpoint', 'C5', five(40, 1), None, 50, 48, reveal=ref(44, 1))
accepted('C5: the fifth commit is in the block', 'C5', five(44, 1)[:4], None, 50, 48, commits=[commit('erin', 44, 1)], reveal=ref(44, 1))
accepted('C5: all seven', 'C5', five(44, 1, SEVEN), None, 50, 48, reveal=ref(44, 1))
accepted('C5: three of four', 'C5', five(44, 1, SEVEN[:3]), None, 50, 48, reveal=ref(44, 1), producers=SEVEN[:4])
refused('C5: fewer than two thirds', 'C5: two of four', 'C5', five(44, 1, SEVEN[:2]), None, 50, 48, reveal=ref(44, 1), producers=SEVEN[:4])
refused('C5: fewer than two thirds', 'C5: two of three', 'C5', five(44, 1, SEVEN[:2]), None, 50, 48, reveal=ref(44, 1), producers=SEVEN[:3])
accepted('C5: three of three', 'C5', five(44, 1, SEVEN[:3]), None, 50, 48, reveal=ref(44, 1), producers=SEVEN[:3])
refused('C5: fewer than two thirds', 'C5: one of two', 'C5', five(44, 1, SEVEN[:1]), None, 50, 48, reveal=ref(44, 1), producers=SEVEN[:2])
refused('C5: fewer than two thirds', 'C5: a producer listed twice counts once', 'C5', five(44, 1, ['alice', 'bob']), None, 50, 48, reveal=ref(44, 1),
        producers=['alice', 'alice', 'bob'])
refused('C5: fewer than two thirds', 'C5: the rows of producers that are not in the set do not count', 'C5', five(44, 1, ['heidi', 'ivan', 'alice', 'bob', 'carol']),
        None, 50, 48, reveal=ref(44, 1))
refused('C5: not after', 'C5: the checkpoint revealed last, again', 'C5', five(44, 1), attest(ref(44, 1), 46, ref(44, 1), 46), 50, 48, reveal=ref(44, 1))
refused('C5: not after', 'C5: a checkpoint below the one revealed last', 'C5', five(40, 2), attest(ref(44, 1), 46, ref(44, 1), 46), 50, 48, reveal=ref(40, 2))
accepted('C5: a reveal with no commit in the block', 'C5', five(48, 2), attest(ref(44, 1), 46, ref(44, 1), 46), 54, 52, reveal=ref(48, 2))
accepted('C5: revealed, and the one before it becomes the attested one in the same block', 'C5, C8', five(48, 2), attest(ref(44, 1), 50), 54, 52, reveal=ref(48, 2))
accepted('C5: revealed while the one before it is not attested: it is never the attested one', 'C5, C8', five(48, 2), attest(ref(44, 1), 53), 54, 52,
         reveal=ref(48, 2))
# during a change
NEXT = ['alice', 'bob', 'carol', 'heidi']
both = five(60, 3) + [row('heidi', 60, 3)]
accepted('C5, during a change: two thirds of each set', 'C5', both, attest(changes=[(62, 70)]), 72, 61, reveal=ref(60, 3), nxt=NEXT, within=True)
refused('C5: fewer than two thirds', 'C5, during a change: two thirds of the current set only', 'C5', five(60, 3, ['alice', 'bob', 'dave', 'erin', 'frank']),
        attest(changes=[(62, 70)]), 72, 61, reveal=ref(60, 3), nxt=NEXT, within=True)
refused('C5: fewer than two thirds', 'C5, during a change: two thirds of the next set only', 'C5', five(60, 3, ['alice', 'bob', 'carol', 'heidi']),
        attest(changes=[(62, 70)]), 72, 61, reveal=ref(60, 3), nxt=NEXT, within=True)
# ---- C3 and C6 ----
accepted('C6: the commits at or below the revealed checkpoint are removed, the later ones stay', 'C3, C6',
         five(40, 1, ['alice', 'bob']) + five(44, 2) + five(48, 3, ['alice', 'grace']) + [row('frank', 44, 9)], attest(ref(36, 0), 38, ref(36, 0), 38), 50, 48,
         reveal=ref(44, 2))
accepted('C6: the ranges that end at or below the revealed checkpoint are dropped', 'C6, C9', five(44, 2), attest(changes=[(20, 23), (30, 44), (46, 47)]), 50, 48,
         reveal=ref(44, 2))
accepted('C6: a range that ends after the revealed checkpoint stays', 'C6, C9', five(44, 2), attest(changes=[(20, 23), (30, 45)]), 50, 48, reveal=ref(44, 2))
# ---- C9: a boundary inside a change is skipped ----
skipped = attest(ref(20, 1), 22, ref(20, 1), 22, changes=[(22, 26)])
refused('C9', 'C9, the skipped boundary: no commit for a checkpoint inside the change', 'C9', [], skipped, 34, 32, commits=[commit('alice', 24, 2)])
accepted('C9, the skipped boundary: the next checkpoint is committed to', 'C9', [], skipped, 34, 32, commits=[commit(p, 28, 3) for p in SEVEN[:4]])
accepted('C9, the skipped boundary: the next checkpoint is revealed and the range is dropped', 'C9, C5, C6', five(28, 3)[:4], skipped, 35, 33,
         commits=[commit('erin', 28, 3)], reveal=ref(28, 3))
# ---- one producer ----
accepted('one producer: its commit and the reveal in one block', 'C2, C5', [], None, 50, 49, commits=[commit('alice', 47, 1)], reveal=ref(47, 1), producers=['alice'])
accepted('one producer: the block after, the set is the attested one', 'C8', [], attest(ref(47, 1), 50), 51, 50, producers=['alice'])
refused('C5: fewer than two thirds', 'one producer: a reveal without its commit', 'C5', [], None, 50, 49, reveal=ref(47, 1), producers=['alice'])
refused('C5: fewer than two thirds', 'one producer: a reveal of another set than it committed to', 'C5', [], None, 50, 49, commits=[commit('alice', 47, 1)],
        reveal=ref(47, 2), producers=['alice'])

# A service's writes to the two tables: written here, not by the node. The
# keys and rows are those of delta-attest.json (`native`).
COMMIT_KEY = '001900000000ff04dfae831b2ab800'
COMMIT_ROW = '00b82a1b83aedf04ff0000006a3888228ef70947ec1fd7bd21d7da6ebe54dcc512b0e99c52e6a76141d20c5f'
ATTEST_KEY = '001a00'
ATTEST_ROW = ('140000001400000008020000380000002c0100005c000000ff0100005d7e1e6ddf86331d7e7c09690c187868f16bea3f4fc9bb602d19c8817107cd9a'
              'ff000000989d1c901656fd3bda76ec5042acad7e38c10fe4baf74dca3d555ff3175a2f9e2c0100002e010000')
OTHER_COMMIT_ROW = COMMIT_ROW[:-2] + '5e'
REFUSAL = 'Unrecognized key in nativeConstrained'
def service_write(name, op, key, before, value=None, refused=True):
    return {'name': name, 'op': op, 'key': key, 'value': value, 'rowBefore': before,
            'outcome': 'refused' if refused else 'nothing', 'why': REFUSAL if refused else None, 'rowAfter': before}
SERVICE_WRITES = [
    service_write('a service removes a commit row', 'remove', COMMIT_KEY, COMMIT_ROW),
    service_write('a service removes the attest row', 'remove', ATTEST_KEY, ATTEST_ROW),
    service_write('a service puts another commit in a commit row', 'put', COMMIT_KEY, COMMIT_ROW, OTHER_COMMIT_ROW),
    service_write('a service puts the commit row again as it is', 'put', COMMIT_KEY, COMMIT_ROW, COMMIT_ROW),
    service_write('a service puts a commit row where there is none', 'put', COMMIT_KEY, None, COMMIT_ROW),
    service_write('a service puts another attest row', 'put', ATTEST_KEY, ATTEST_ROW, ATTEST_ROW[:-8] + '2f010000'),
    service_write('a service puts the attest row where there is none', 'put', ATTEST_KEY, None, ATTEST_ROW),
    service_write('a service removes a commit row that is not there', 'remove', COMMIT_KEY, None, refused=False),
    service_write('a service removes the attest row that is not there', 'remove', ATTEST_KEY, None, refused=False),
]

fresh = json.load(open(sys.argv[2])) if len(sys.argv) > 2 else old.get('freshChain')
out = {
    'definition': 'doc/consensus/delta-set-attestation.md, section 9, "The rules, as a block is applied". The packed forms of the rows, of their keys, '
                  'of a commit and of what its proof signs are in delta-attest.json.',
    'note': [
        'Each case: `state` is what the state before the block has of attesting delta sets (the rows of native tables 25 and 26), `block` is what '
        'the rules read of the block and of the state before it, and the block is `accepted`, with exactly the rows of `after`, or `refused` '
        '(the block is not applied: no row changes). The rows are given by their members; a `commits` list is in key order (by `through`, then '
        'by the producer\'s number). `attest` is the one row of table 26, or null where the state has none (a block that changes nothing '
        'writes none).',
        '`block.irreversible` is the block\'s commitNum as a node sets it when it starts the block. `block.previousWithinChange`: the state '
        'before the block has a change of the producers pending (consensus.next, before this block promotes it). `block.producers` and '
        '`block.nextProducers` (null: no change pending) are the names of the sets the block is made under.',
        'A commit of `block.deltaCommits`: `commit` is sha256(set ++ producer ++ through) for the set it is to (`set`, which is not in the '
        'block); `proof` is a 64-byte secp256k1 signature (r, s; low s) of sha256 of the 60 bytes that are signed; `key` names the key of '
        '`keys` the producer has where the block is held to it (C1: the producer\'s key in the set the block is made under, and in the next set '
        'if it is in that one only; the next set\'s when the block before ends a joint consensus), and `verifies` says whether the proof is a '
        'signature of that key. `signatures` lists each distinct (signed bytes, key, proof) once.',
        '`why` is not consensus and neither is the order of the checks: a block that breaks two rules is refused either way.',
        '`freshChain`: the first five blocks (2 to 6) of the test chain of rust/node/psinode-native/tests/state_deltas.rs '
        '(`the_rows_of_attesting_on_a_fresh_chain`): one producer, no commit and no reveal. For each block what its rules read '
        '(`deltaCommits`: how many, or null), whether the state after it has a change of the producers pending, and the rows after it. '
        'The first block of a chain leaves a change pending, so the THIRD block of every chain writes the row of table 26 with the range '
        '[2, 2] (C9), and the row stays as it is until a set is revealed at or after block 2. A node that does not write it has another '
        'state, makes another state delta for block 3, and refuses block 4 for its previousDelta.',
        '`serviceWrites`: the two tables are written by the node alone. A service that holds a write handle to `native` (a privileged '
        'service, in a transaction) and puts a row of table 25 or 26, whatever the value and whether or not the row is there, or removes '
        'a row of them that is there, is `refused`: the call fails, so its transaction fails, and the row after is the row before '
        '(`rowBefore`, `rowAfter`: the packed row, or null for none; `key` and `value` are the bytes given to kvPut and kvRemove under a '
        'handle with the empty prefix). The removal of a key that has no row is `nothing`, as in every table: the call returns and no row '
        'changes. `why` is the text of the refusal, the one a put to a table `native` does not have ends with; it is not consensus.',
    ],
    'sets': {str(n): set_id(n) for n in range(0, 17)},
    'producers': {name: str(account_to_number(name)) for name in NAMES},
    'keys': KEYS,
    'signatures': SIGNATURES,
    'cases': CASES,
    'freshChain': fresh,
    'serviceWrites': SERVICE_WRITES,
}
with open(PATH, 'w') as f:
    json.dump(out, f, indent=1)
    f.write('\n')
print('%d cases (%d accepted, %d refused), %d signatures' % (
    len(CASES), sum(c['outcome'] == 'accepted' for c in CASES), sum(c['outcome'] == 'refused' for c in CASES), len(SIGNATURES)))
