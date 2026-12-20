"""Measure the current runtime against exact-name baselines and the published APIs."""
import csv
from functools import lru_cache
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from corpus import DATA, DOC, HERE, old
from train import PSIO, MODEL, datasets, measure, size, train, vocabulary

sys.path.insert(0, str(PSIO / 'python/src'))
import psio

PIN = 'fe1b43a67f98ee958fff1d03c440a5a3a264c570'


def references(tmp):
    """Load the two pinned Python reference implementations for this comparison only."""
    tmp = Path(tmp)
    for f in ('benchmark.py', 'action_name_model.py'):
        (tmp / f).write_bytes(old(f))
    path = tmp / 'original.py'
    path.write_bytes(subprocess.check_output(['git', 'show', PIN + ':python/src/psio/_names.py'], cwd=PSIO))
    sys.path.insert(0, str(tmp))
    import original
    import action_name_model as draft
    rev = json.loads(old('action-name-training/current.json'))['revision']
    model = draft.load_model(json.loads(old(f'action-name-training/revisions/{rev}/model.json')))
    return (lambda n: original.number_to_method(original.method_to_number(n)),
            lambda n: draft.decode_name(model, draft.encode_name(model, n)))


def compare(tmp):
    sets, weights = datasets()
    before, november = references(tmp)
    model = json.loads(MODEL.read_text())
    bits = measure(model)
    ids = {}

    @lru_cache(None)
    def evaluate(name):
        number = psio.method_to_number(name)
        decoded = psio.number_to_method(number)
        canonical = name.lower()
        if not number or psio.method_to_number(decoded) != number:
            raise ValueError(f'Invalid round trip: {name}')
        if ids.setdefault(number, canonical) != canonical:
            raise ValueError(f'Duplicate ID for {name} and {ids[number]}')
        if decoded != canonical and not psio.is_hash_name(number):
            raise ValueError(f'Partial decoding of {name}')
        length = bits(name)
        if (length <= 63) != (decoded == canonical):
            raise ValueError(f'Training and runtime disagree for {name}')
        return before(name), november(name), decoded, length, f'0x{number:016x}'

    groups = dict(sets)
    public = list(csv.DictReader((HERE / 'public/names.csv').read_text().splitlines()))
    for provider in sorted({r['provider'] for r in public}):
        groups[provider] = [r['name'] for r in public if r['provider'] == provider]
    groups['all_public'] = sorted(set(sets['api'] + sets['rpc']))
    with (DOC / 'coverage.csv').open('w') as f:
        out = csv.writer(f, lineterminator='\n')
        out.writerow(['group', 'spellings', 'psio', 'november', 'compact', 'compact_hashes'])
        for k, names in groups.items():
            row = [k, len(names)]
            for i in range(3):
                row.append(sum(evaluate(n)[i] == n.lower() for n in names))
            row.append(len(names) - row[-1])
            print(*row, flush=True)
            out.writerow(row)
    with (DOC / 'names.csv').open('w') as f:
        out = csv.writer(f, lineterminator='\n')
        out.writerow(['group', 'name', 'psio_text', 'november_text', 'compact_text', 'bits', 'id'])
        for key in ('core', 'proposed', 'preferred', 'all_public'):
            for name in groups[key]:
                out.writerow([key, name, *evaluate(name)])
    # Identical weights and guard rails for every dictionary size.
    ranked = vocabulary(weights)
    keys = ['core', 'current', 'proposed', 'preferred', 'rpc_test', 'api_test', 'external']
    with (DOC / 'sizes.csv').open('w') as f:
        out = csv.writer(f, lineterminator='\n')
        out.writerow(['words','two_letter_contexts','bytes',*keys])
        for count in (0, 64, 128, 192, 256, 320, 340, 384, 512, 768, 1024):
            m = train(weights, sorted(ranked[:count]))
            cost = measure(m)
            out.writerow([count, 0, size(m),
                          *(sum(cost(n) <= 63 for n in groups[k]) for k in keys)])

        for rows in (32, 142, 1406):
            m = train(weights, [], rows)
            cost = measure(m)
            out.writerow([0, len(m['pairs']), size(m),
                          *(sum(cost(n) <= 63 for n in groups[k]) for k in keys)])


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as path:
        compare(path)
