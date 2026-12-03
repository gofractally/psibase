#!/usr/bin/env python3
"""Extracts the native-function conformance cases a C++ node answered from a
capture (capture_chain.py, scenario single) into the fixture the offline test
of psinode-native reads:

  extract_cases.py <capture>/out/single > ../../psinode-native/tests/data/conformance-cases.json

For each case: its name, whether the service was privileged, the action's
data (the script), the error the C++ node's transaction ended with (or null)
and the return value of the conformance action in the C++ node's trace."""
import json
import os
import sys

MAGIC = b'PSICONF\x01'.hex().upper()


def conformance_action(trace):
    """The outermost action trace of the conformance service, depth first."""
    def walk(atrace):
        action = atrace['action']
        if action['method'] == 'run' and MAGIC in action['rawData'].upper():
            return atrace
        for inner in atrace['innerTraces']:
            found = inner['inner'].get('ActionTrace')
            if found is not None:
                found = walk(found)
                if found is not None:
                    return found
        return None
    for atrace in trace['actionTraces']:
        found = walk(atrace)
        if found is not None:
            return found
    return None


def main():
    out = sys.argv[1]
    with open(os.path.join(out, 'meta.json')) as f:
        names = [s['step'] for s in json.load(f)['steps'] if s['step'].startswith('conformance')
                 and ': ' in s['step']]
    entries = []
    with open(os.path.join(out, 'traces.jsonl')) as f:
        for line in f:
            entry = json.loads(line)
            # (The service's code holds the magic too: the transaction that
            # stores it has no action of the service.)
            if (MAGIC.lower() in entry['packed'].lower() and entry.get('trace') is not None
                    and conformance_action(entry['trace']) is not None):
                entries.append(entry)
    if len(names) != len(entries):
        raise SystemExit('%d conformance steps, %d recorded answers' % (len(names), len(entries)))
    cases = []
    for name, entry in zip(names, entries):
        trace = entry['trace']
        atrace = conformance_action(trace)
        if atrace is None:
            raise SystemExit('%s: no conformance action in the trace' % name)
        cases.append({
            'name': name.split(': ', 1)[1],
            'privileged': name.startswith('conformance (privileged)'),
            'data': atrace['action']['rawData'],
            'error': trace['error'],
            'retval': atrace['rawRetval'],
            'console': ''.join(inner['inner']['ConsoleTrace']['console'] for inner in atrace['innerTraces']
                               if 'ConsoleTrace' in inner['inner']),
        })
    json.dump(cases, sys.stdout, indent=1)
    sys.stdout.write('\n')


if __name__ == '__main__':
    main()
