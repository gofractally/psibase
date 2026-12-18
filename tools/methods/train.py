"""Build a compact method model offline. Protocol ports contain integers only."""
import argparse
from collections import Counter, defaultdict
import csv
import hashlib
import json
import math
import re
from corpus import DATA, DOC, HERE, ROOT

ALPHABET = 'abcdefghijklmnopqrstuvwxyz0123456789_'
CHARS = {ch: i+1 for i, ch in enumerate(ALPHABET)}
PSIO = ROOT / 'external/psio'
MODEL = PSIO / 'conformance/method-model.json'


def lines(name):
    return (DATA / name).read_text().splitlines()


def sample(name):
    return int(hashlib.sha256(name.lower().encode()).hexdigest(), 16) % 5


def datasets():
    pairs = list(csv.DictReader((DOC / 'suggestions.csv').read_text().splitlines()))
    sets = dict(core=lines('core.txt'), current=[p['current'] for p in pairs],
                proposed=[p['proposed'] for p in pairs], preferred=lines('preferred.txt'))
    sources = defaultdict(set)
    public = defaultdict(set)
    for row in csv.DictReader((HERE / 'public/names.csv').read_text().splitlines()):
        sources[(row['family'], row['provider'])].add(row['name'])
        public[row['family']].add(row['name'])
    sets.update({k: sorted(v) for k, v in public.items()})
    local = {n.lower() for k in ('core', 'current', 'proposed', 'preferred') for n in sets[k]}
    # Partition by folded spelling, *before* mixing any sources. A method
    # present at two providers must never leak from training into the test.
    blind = set()
    for k in ('api', 'rpc'):
        sets[k + '_test'] = [n for n in sets[k] if sample(n) == 0 and n.lower() not in local]
        blind.update(n.lower() for n in sets[k + '_test'])
    known = local | {n.lower() for k in ('api', 'rpc') for n in sets[k]}
    sets['external'] = [n for n in lines('external.txt') if n.lower() not in known]
    blind.update(n.lower() for n in sets['external'])
    weights = Counter()
    for s in lines('training.tsv'):
        n, w = s.split('\t')
        if n.lower() not in blind:
            weights[n] += 0.30 * float.fromhex(w)
    for (family, provider), names in sorted(sources.items()):
        group = sorted(n for n in names if n.lower() not in blind)
        mass = (0.17 if family == 'rpc' else 0.15) / sum(f == family for f, _ in sources)
        for name in group:
            weights[name] += mass / len(group)
    for key, mass in [('core', 0.17), ('proposed', 0.18), ('preferred', 0.03)]:
        for name in sets[key]:
            weights[name] += mass / len(sets[key])
    assert not blind.intersection(n.lower() for n in weights)
    assert all(re.fullmatch(r'[a-zA-Z_0-9]{1,256}', n) for n in weights)
    return sets, weights


def vocabulary(weights):
    scores = Counter()
    for name, weight in weights.items():
        # Reusable API components, including common prefixes and suffixes.
        components = re.findall(r'[A-Z]+(?=[A-Z][a-z]|[^a-zA-Z]|$)|[A-Z]?[a-z]+|[0-9]+', name)
        for word in components:
            if 3 <= len(word) <= 20:
                scores[word.lower()] += weight * (len(word) - 2.5) * (1 if len(name) >= 14 else .35)
    # Bounded development boost for reusable components in long names.
    for word in lines('boost.txt'):
        if word not in scores:
            raise ValueError(f"Unknown component {word}")
        scores[word] += 0.012
    return sorted(scores, key=lambda w: (-scores[w], w))


def tokenizer(words):
    by_prefix = defaultdict(list)
    for i, w in sorted(enumerate(words), key=lambda t: -len(t[1])):
        by_prefix[w[:3]].append((w, i))

    def tokens(name):
        pos = 0
        while pos < len(name):
            for w, idx in by_prefix.get(name[pos:pos+3], ()):
                if name.startswith(w, pos):
                    yield 38, idx
                    pos += len(w)
                    break
            else:
                yield CHARS[name[pos]], None
                pos += 1
        yield 0, None
    return tokens


def train(weights, words, contexts=0):
    tokenize = tokenizer(words)
    # The no-word and sparse second-order cases are experimental baselines.
    width = 39 if words else 38
    counts = [[0.0] * width for _ in range(width)]
    pairs = defaultdict(lambda: [0.0] * width)
    for name, weight in weights.items():
        prev, older = 0, 0
        for sym, _ in tokenize(name.lower()):
            counts[prev][sym] += weight
            if contexts and prev:
                pairs[(older, prev)][sym] += weight
            older, prev = prev, sym

    def quantize(row):
        total = sum(row)
        if not total:
            return [0] * len(row)
        scale = 24576
        while True:
            result = [round(math.log2(1 + x / total * scale)) for x in row]
            if sum(1 << x for x in result) <= 32768:
                return result
            scale //= 2
    result = dict(format="method-1", exponents=list(map(quantize, counts)), words=words)
    if contexts:
        def gain(pair):
            row = pairs[pair]
            backoff = counts[pair[1]]
            return sum(x * math.log2(x * sum(backoff) / (y * sum(row)))
                       for x, y in zip(row, backoff) if x)
        best = sorted(pairs, key=lambda k: (-gain(k), k))[:contexts]
        result['pairs'] = {k: quantize(pairs[k]) for k in best}
    return result


def size(model):
    if not model['words']:
        return 38 * 21 + 23 * len(model.get('pairs', {}))
    return 39 * 22 + 2 * (1 + len(model['words'])) + sum(map(len, model['words'])) + 1


def measure(model):
    words = model['words']
    tokenize = tokenizer(words)
    def row(exponents):
        cdf = [0]
        for x in exponents:
            cdf.append(cdf[-1] + (1 << x))
        return [(cdf[i], cdf[i+1], cdf[-1]) for i in range(len(exponents))]

    rows = [row(values) for values in model['exponents']]
    pairs = {key: row(values) for key, values in model.get('pairs', {}).items()}

    def intervals(name):
        prev, older = 0, 0
        for sym, idx in tokenize(name.lower()):
            yield pairs.get((older, prev), rows[prev])[sym]
            if idx is not None:
                yield idx, idx + 1, len(words)
            older, prev = prev, sym

    def bits(name):
        low, high = 0, (1 << 32) - 1
        q = 1 << 30
        length = 2
        for start, end, total in intervals(name):
            span = high - low + 1
            high = low + span * end // total - 1
            low += span * start // total
            while True:
                if high < 2*q:
                    offset = 0
                elif low >= 2*q:
                    offset = 2*q
                elif low >= q and high < 3*q:
                    offset = q
                else:
                    break
                high = 2*(high-offset) + 1
                low = 2*(low-offset)
                length += 1
        return length
    return bits


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--words', type=int, nargs='+', default=[340])
    p.add_argument('--write', action='store_true')
    p.add_argument('--check', action='store_true')
    args = p.parse_args()
    if args.write or args.check:
        if len(args.words) != 1 or not 1 <= args.words[0] <= 4096:
            p.error("select a single runtime vocabulary size from 1 to 4096")
    sets, weights = datasets()
    ranked = vocabulary(weights)
    print(len(weights), 'training names,',len(ranked), 'candidate words')
    print('words bytes', {k:len(v) for k,v in sets.items()})
    for n in args.words:
        model = train(weights, sorted(ranked[:n]))
        bits = measure(model)
        print(n, size(model), *[sum(bits(x) <= 63 for x in group) for group in sets.values()], flush=True)
        if len(args.words) == 1:
            for k in ('core', 'proposed', 'preferred'):
                print(k, [(s,bits(s)) for s in sets[k] if bits(s)>63])
        if args.write:
            if size(model) > 4096:
                p.error('candidate exceeds this release’s 4 KiB model target')
            lost = [name for key in ('core','current','proposed','preferred')
                    for name in sets[key] if bits(name) > 63]
            if lost:
                p.error(f'protected spellings no longer fit: {lost}')
            MODEL.write_text(json.dumps(model, indent=1) + '\n')
        if args.check:
            assert model == json.loads(MODEL.read_text())
