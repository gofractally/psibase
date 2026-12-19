from psinode import Cluster
import predicates
import argparse
import unittest
import sys
import time
import math
import os
import shutil
import subprocess
import requests
import inspect

MIN_ACCOUNT_LENGTH = 10

def psinode_test(f):
    def result(self):
        with Cluster(executable=args.psinode, log_filter=args.log_filter, log_format=args.log_format, database_cache_policy='disabled') as cluster:
            try:
                try:
                    result = f(self, cluster)
                    if inspect.isawaitable(result):
                        import asyncio
                        asyncio.run(asyncio.wait_for(result, 300))
                except requests.exceptions.HTTPError as e:
                    print(e.response.text)
                    raise
            except:
                for node in cluster.nodes.values():
                    node.print_log()
                raise
            else:
                if args.print_logs is not None:
                    for (hostname, node) in cluster.nodes.items():
                        if hostname in args.print_logs or 'all' in args.print_logs:
                            node.print_log()
    return result

def build_package_dir(node):
    '''The directory of packages (with index.json) that the command line
    boots and installs from when no source is named.'''
    beside = os.path.dirname(node.executable)
    for d in [os.path.join(os.environ.get('PSIBASE_DATADIR', ''), 'packages'),
              os.path.join(os.environ.get('PSINODE_RS_PREFIX', ''), 'share', 'psibase', 'packages'),
              os.path.join(beside, 'share', 'psibase', 'packages'),
              os.path.join(beside, '..', 'share', 'psibase', 'packages')]:
        if os.path.exists(os.path.join(d, 'index.json')):
            return d
    raise RuntimeError('the package directory of this build was not found')

def generate_names(n):
    letters = 'abcdefghijklmnopqrstuvwxyz'
    num_letters = MIN_ACCOUNT_LENGTH - 3
    num_numbers = MIN_ACCOUNT_LENGTH - num_letters
    numbers = ''.join(str(i) for i in range(1, num_numbers + 1))
    return [letter * num_letters + numbers for letter in letters[0:n]]

def boot_with_producers(nodes, algorithm=None, timeout=10, packages=[]):
    p = nodes[0]
    print("booting chain")
    p.boot(packages=packages)
    print("setting producers")
    p.set_producers(nodes, algorithm)
    p.wait(predicates.producers_are(nodes), timeout=timeout)
    return p

def sleep(secs, end_at):
    '''Like time.sleep, but waits additional time until the fractional seconds are equal to end_at'''
    ticks_per_sec = 1000000000
    current = (time.time_ns() % ticks_per_sec) / ticks_per_sec
    extra = end_at - (current + math.modf(secs)[0])
    if extra < 0:
        extra += 1

    time.sleep(secs + extra)

class SuppressErrors:
    '''A Context Manager used to handle repeated checks that we expect to pass most of the time'''
    def __init__(self, n):
        self.n = n
    def __enter__(self):
        return self
    def __exit__(self, exc_type, exc_value, traceback):
        if exc_type is not None:
            self.n -= 1
            if self.n >= 0:
                return True

def psibase_cli():
    '''The command line of the build under test: beside the node, or in
    rust/release beside it, else the one on PATH (as a node's run_psibase
    finds it).'''
    psinode = shutil.which(args.psinode)
    dirname = os.path.dirname(psinode) if psinode else ''
    for candidate in (os.path.join(dirname, 'psibase'), os.path.join(dirname, 'rust', 'release', 'psibase')):
        if dirname and os.path.exists(candidate):
            return candidate
    return 'psibase'

def package_handle(path):
    '''The IPFS handle of a package file as text: what a package index
    states as "ipfs", and what names the file in the record of an install.
    Computed by the command line under test (`psibase files id`); this
    file states no rule of its own.'''
    out = subprocess.run([psibase_cli(), 'files', 'id', path], check=True, stdout=subprocess.PIPE, encoding='utf-8', timeout=100).stdout
    handle = out.split()[0]
    assert len(handle) == 59 and handle[0] == 'b', out
    return handle

def handle_bytes(text):
    '''The 36 bytes of a handle written as text (multibase "b": base32,
    lower case, no padding).'''
    import base64
    assert len(text) == 59 and text[0] == 'b', text
    raw = base64.b32decode(text[1:].upper() + '======')
    assert len(raw) == 36, text
    return raw

def index_entry(meta, path, filename):
    '''An entry of a package index (index.json) for the package file at
    `path`: its meta.json, the file's name, the file's IPFS handle
    ("ipfs", what names the file) and its SHA-256 ("sha256", a check of a
    download).'''
    import hashlib
    entry = dict(meta)
    entry['file'] = filename
    with open(path, 'rb') as file:
        entry['sha256'] = hashlib.sha256(file.read()).hexdigest()
    entry['ipfs'] = package_handle(path)
    return entry

def test_packages():
    result = args.test_packages
    if result is None:
        psinode = shutil.which(args.psinode)
        result = os.path.join(os.path.dirname(psinode), 'test-packages')
    return result

def libsofthsm2():
    result = args.libsofthsm2
    if result is None:
        result = 'libsofthsm2.so'
    return result

def run_test_wasm(command):
    dirname = os.path.dirname(args.psinode)
    if dirname == '':
        psitest = 'psitest'
    elif os.path.exists(os.path.join(dirname, 'psitest')):
        psitest = os.path.join(dirname, 'psitest')
    else:
        psitest = 'psitest'

    test_wasms = args.test_wasms
    if test_wasms is None:
        test_wasms = dirname
    # Test WASMs load their companion modules using paths relative to this directory.
    test_wasms = os.path.abspath(test_wasms)
    psitest = os.path.abspath(psitest) if os.path.dirname(psitest) else psitest
    return subprocess.run([psitest, os.path.join(test_wasms, command[0])] + command[1:],
                          cwd=test_wasms, check=True)

def main(argv=sys.argv):
    parser = argparse.ArgumentParser()
    parser.add_argument('--psinode', default='psinode', help="The path to the psinode executable")
    parser.add_argument('--log-filter', metavar='FILTER', help="Filter for log messages")
    parser.add_argument('--log-format', metavar='FORMAT', help="Format for log messages")
    parser.add_argument('--print-logs', metavar='NODE', action='append', help="Nodes whose logs should be printed")
    parser.add_argument('--test-packages', metavar='DIRECTORY', help="Directory containing test packages")
    parser.add_argument('--libsofthsm2', metavar='PATH', help="Path to libsofthsm.so")
    parser.add_argument('--test-wasms', metavar='PATH', help="Directory containing wasm programs used by the test suite")
    global args
    (args, remaining) = parser.parse_known_args(argv)
    unittest.main(argv=remaining)
