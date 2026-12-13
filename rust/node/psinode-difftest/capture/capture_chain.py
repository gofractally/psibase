#!/usr/bin/env python3
"""Captures test material from the C++ psinode (plan section 6, task T00).

It boots local development chains with existing C++ binaries, runs
transactions against them, and records

  * the blocks and the state: snapshot files written by
    `psibase create-snapshot --blocks` (fixture F1);
  * the peer messages: recordings made by `p2p-tap` (a peer that only
    listens) and `ws-relay` (which sits between two C++ nodes) (fixture F2);
  * what the C++ node reported: its logs, and the block ids it logged.

Nothing is built and nothing is written beside the binaries: every node gets
a new database directory under the work directory, and listens only on a unix
socket inside it (no TCP port is opened).

  capture_chain.py --build <build tree> --out <directory>
                   [--scenario single,cluster] [--reduce <directory>]

Scenarios:

  single   One producer `a` with a signing key, a non-producing node that
           syncs from it through a relay, and a tap that receives the chain
           from genesis. Workload: accounts, a signed transaction, a package
           install, token actions, a producer key rotation (joint consensus).
  cluster  Four producers in a line, every link through a relay: CFT with
           three producers, a change to BFT with four, a leader stop and
           view change, a change back to CFT; then a node loaded from a
           snapshot file serves a new node over p2p (block headers, snapshot
           parts, snapshot verify).

Every child process is killed by PID when the script ends, however it ends.
Run it under a time limit as well:

  perl -e 'alarm 900; exec @ARGV' python3 capture_chain.py ...
"""
import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))
sys.path.insert(0, os.path.join(REPO, 'programs', 'psinode', 'tests'))
# The harness packs transactions with PSIO's Python package, from the checkout
# the build pins (external/psio).
sys.path.insert(0, os.path.join(REPO, 'external', 'psio', 'python', 'src'))

import psinode      # noqa: E402
import predicates   # noqa: E402
import psibase      # noqa: E402
import name as names  # noqa: E402
import psio         # noqa: E402
import struct       # noqa: E402
from services import transfer_args  # noqa: E402
sys.path.insert(0, os.path.join(REPO, 'rust', 'node', 'psinode', 'live'))
import socket_paths  # noqa: E402


def record_reply(entry, reply):
    '''Puts what a push was answered (a PushReply as parsed JSON:
    packages/system/Transact/PUSH-LEVELS.md) in the record of the push:
    `trace` is its trace, with the error of a transaction that did not reach
    its level (or only that error, for a reply that has no trace); `level`,
    `outcome` and `block` are the reply's.'''
    try:
        trace = psinode.reply_trace(reply)
    except psinode.TransactionError as e:
        trace = e.trace
    entry['outcome'] = reply['outcome']
    for name in ('level', 'block'):
        if reply.get(name) is not None:
            entry[name] = reply[name]
    if trace is not None:
        entry['trace'] = trace

# The token service. A boot with the TestUsers package gives alice and bob 1000000000
# each of token 1, and each takes what the other sends at once.
SERVICE = 'tokens'

LOG_FILTER = 'Severity >= debug'


CONF_MAGIC = b'PSICONF\x01'


class Script:
    """A script for the conformance service: see its source for the operations."""
    def __init__(self):
        self.b = bytearray()

    def op(self, number, *args):
        self.b += struct.pack('<I', number)
        for arg in args:
            if isinstance(arg, (bytes, bytearray)):
                self.b += struct.pack('<I', len(arg)) + bytes(arg)
            elif isinstance(arg, tuple):      # ('q', value): 64 bits
                self.b += struct.pack('<Q', arg[1] & 0xffffffffffffffff)
            else:
                self.b += struct.pack('<I', arg & 0xffffffff)
        return self

    def bytes(self):
        return bytes(self.b)


def conformance_cases(conf, privileged):
    """(name, script, whether the transaction is meant to fail). The same
    list is written in Rust (rust/node/psinode-native/tests/conformance.rs) for
    the offline test; this one is what the C++ node is asked."""
    me = names.account_to_number(conf)

    def action(script, sender=conf, service=conf, method='run'):
        return psio.to_pssz(psibase.Action(sender, service, method, rawData=CONF_MAGIC + script))

    def S():
        return Script()
    key = struct.pack('>Q', me)
    cases = []

    def case(name, script, fails=False):
        cases.append((name, script.bytes(), fails))

    if not privileged:
        case('getCurrentAction, getResult, getKey',
             S().op(8).op(1, 300, 0).op(1, 8, 4).op(1, 0, 0).op(1, 16, 100000).op(2, 8))
        case('writeConsole', S().op(3, b'hello').op(3, b'').op(3, b' world').op(8).op(3, b'again'))
        case('abortMessage', S().op(3, b'before').op(4, b'conformance abort'), True)
        case('abortMessage, empty', S().op(4, b''), True)
        case('clockTimeGet in a transaction', S().op(5, 0), True)
        case('getRandom in a transaction', S().op(6, 8), True)
        case('setMaxCpuTime without privilege', S().op(7, ('q', 1000000)), True)
        case('kvOpen without privilege', S().op(11, 0, b'', 1), True)
        case('kvOpen: invalid mode before privilege', S().op(11, 0, b'', 0), True)
        case('kvOpen: mode 4', S().op(11, 0, b'', 4), True)
        case('kvOpen: prefix too long before mode', S().op(11, 0, b'p' * 200, 9), True)
        case('kvClose: no such handle', S().op(13, 0), True)
        case('kvGet: no such handle', S().op(18, 5, b'k'), True)
        case('kvPut: no such handle', S().op(16, 0, b'k', b'v'), True)
        case('kvRemove: no such handle', S().op(17, 0, b'k'), True)
        case('kvMax: no such handle', S().op(21, 3, b''), True)
        case('kvGreaterEqual: match size before handle', S().op(19, 3, b'ab', 3), True)
        case('kvLessThan: no such handle', S().op(20, 3, b'ab', 2), True)
        case('kvOpenAt: no such handle', S().op(12, 0, b'', 1), True)
        case('exportHandles: empty list, importHandles', S().op(14, b'').op(15).op(1, 8, 0))
        case('exportHandles: not a list', S().op(14, b'\x01'), True)
        case('exportHandles: no such handle', S().op(14, struct.pack('<I', 0)), True)
        case('exportHandles: too many', S().op(14, struct.pack('<I', 0) * 65), True)
        case('setRetval', S().op(8).op(10, b'custom retval').op(1, 4, 0))
        case('call: invalid data', S().op(9, b'\x01\x02', ('q', 0)), True)
        case('call: invalid flags', S().op(9, action(b''), ('q', 7)), True)
        case('call: invalid flags, invalid data first', S().op(9, b'\x01', ('q', 7)), True)
        case('call: as another sender', S().op(9, action(b'', sender='alice'), ('q', 0)), True)
        case('call: missing service', S().op(9, action(b'', service='missingsvc'), ('q', 0)), True)
        case('call: itself', S().op(9, action(S().op(3, b'inner').op(8).bytes()), ('q', 0)).op(1, 16, 0).op(2, 4))
        case('call: itself, three deep',
             S().op(9, action(S().op(9, action(S().op(9, action(S().op(8).bytes()), ('q', 0)).bytes()),
                                     ('q', 0)).bytes()), ('q', 0)).op(1, 32, 0))
        case('call: itself, too deep',
             S().op(9, action(S().op(9, action(S().op(9, action(S().op(9, action(S().op(8).bytes()), ('q', 0)).bytes()),
                                                      ('q', 0)).bytes()), ('q', 0)).bytes()), ('q', 0)), True)
        case('call: the callee aborts',
             S().op(3, b'outer').op(9, action(S().op(3, b'inner').op(4, b'inner abort').bytes()), ('q', 0)).op(3, b'not reached'),
             True)
        case('call: the callee sets a return value',
             S().op(9, action(S().op(10, b'from the callee').bytes()), ('q', 0)).op(1, 32, 0).op(1, 4, 5))
        case('call: run mode rpc', S().op(9, action(S().op(5, 0).op(5, 9).bytes()), ('q', 1)).op(1, 16, 0))
        case('call: run mode callback', S().op(9, action(S().op(5, 1).op(6, 4).bytes()), ('q', 2)).op(1, 16, 0))
        case('call: run mode callback, the callee aborts',
             S().op(9, action(S().op(4, b'subjective abort').bytes()), ('q', 2)), True)
        # gofractally/psibase#2416: a service is called in a run mode only if
        # its code row allows that mode. transact's does not, and an account
        # without code has no row.
        case('call: run mode rpc, the callee does not allow it',
             S().op(9, action(b'', service='transact'), ('q', 1)), True)
        case('call: run mode callback, the callee does not allow it',
             S().op(9, action(b'', service='transact'), ('q', 2)), True)
        case('call: run mode rpc, missing service',
             S().op(9, action(b'', service='missingsvc'), ('q', 1)), True)
        case('subjective sections', S().op(22).op(23).op(22).op(22).op(24).op(23))
        case('commitSubjective without a section', S().op(23), True)
        case('abortSubjective without a section', S().op(24), True)
        case('checkoutSubjective: too deep', S().op(34, 9, 22), True)
        case('socketOpen in a transaction', S().op(25, b''), True)
        case('socketSend in a transaction', S().op(26, 3, b'x', 0), True)
        case('socketSetFlags in a transaction', S().op(27, 3, 1, 1), True)
        case('readFile in a transaction', S().op(28, b'/etc/hosts'), True)
        case('emitEvent', S().op(29, 0, b'x').op(29, 0, b'').op(29, 1, b'y' * 2591))
        case('emitEvent: unknown kind', S().op(29, 2, b''), True)
        case('emitEvent: too large', S().op(29, 0, b'z' * 2592), True)
        case('emitEvent: kind before size', S().op(29, 7, b'z' * 3000), True)
        case('span outside memory: writeConsole', S().op(30, 0, 0xfffffff0, 64), True)
        case('span outside memory: getKey', S().op(30, 1, 0xfffffff0, 64), True)
        case('span outside memory: setRetval', S().op(30, 2, 0x7fffffff, 0x7fffffff), True)
        case('span outside memory: getResult', S().op(30, 3, 0xffffffff, 1), True)
        case('pointer outside memory: clockTimeGet', S().op(30, 4, 0xfffffffc, 0), True)
        case('empty span anywhere', S().op(30, 0, 0xfffffff0, 0).op(30, 1, 0xffffffff, 0).op(30, 3, 0xffffffff, 0))
        case('memory size', S().op(35))
        case('recursion within the stack budget', S().op(32, 200))
        case('recursion past the stack budget', S().op(32, 1000000), True)
        case('recursion without linear memory, within the budget', S().op(36, 1000).op(36, 0).op(36, 20000))
        case('recursion without linear memory, past the budget', S().op(36, 10000000), True)
        case('trap: unreachable', S().op(33, 0), True)
        case('trap: a load outside memory', S().op(33, 1), True)
        case('unknown operation ends the script', S().op(8).op(99).op(8))
    else:
        prefix = key + b'\x00\x01'
        case('kvOpen, kvPut, kvGet, kvGreaterEqual, kvLessThan, kvMax, kvRemove',
             S().op(11, 0, prefix, 3)
             .op(16, 0, b'k1', b'value one').op(16, 0, b'k2', b'two').op(16, 0, b'k2x', b'').op(16, 0, b'', b'empty key')
             .op(18, 0, b'k1').op(1, 16, 0).op(1, 4, 6).op(2, 4)
             .op(18, 0, b'nope').op(1, 4, 0)
             .op(19, 0, b'', 0).op(2, 8).op(1, 12, 0)
             .op(19, 0, b'k1', 0).op(2, 8)
             .op(19, 0, b'k15', 1).op(2, 8)
             .op(19, 0, b'k3', 1).op(2, 8)
             .op(19, 0, b'k3', 0).op(2, 8)
             .op(20, 0, b'k2', 0).op(2, 8)
             .op(20, 0, b'k2', 2).op(2, 8)
             .op(20, 0, b'', 0).op(2, 8)
             .op(20, 0, b'\xff', 0).op(2, 8)
             .op(21, 0, b'').op(2, 8)
             .op(21, 0, b'k2').op(2, 8)
             .op(21, 0, b'z').op(2, 8)
             .op(16, 0, b'k1', b'replaced').op(18, 0, b'k1').op(1, 16, 0)
             .op(17, 0, b'k1').op(17, 0, b'never there').op(18, 0, b'k1'))
        case('rows of an earlier transaction', S().op(11, 0, prefix, 1).op(18, 0, b'k2').op(1, 8, 0).op(21, 0, b'').op(2, 8))
        case('kvPut on a read handle', S().op(11, 0, prefix, 1).op(16, 0, b'k', b'v'), True)
        case('kvRemove on a read handle', S().op(11, 0, prefix, 1).op(17, 0, b'k'), True)
        case('kvGet on a write handle', S().op(11, 0, prefix, 2).op(18, 0, b'k'), True)
        case('kvMax on a write handle', S().op(11, 0, prefix, 2).op(21, 0, b'k'), True)
        case('kvOpenAt', S().op(11, 0, prefix, 3).op(12, 0, b'sub', 1).op(12, 0, b'sub', 2).op(12, 1, b'x', 1)
             .op(16, 2, b'k', b'through sub').op(18, 1, b'k').op(1, 16, 0).op(18, 0, b'subk'))
        case('kvOpenAt: more permissions', S().op(11, 0, prefix, 1).op(12, 0, b'', 3), True)
        case('kvOpenAt: mode 0', S().op(11, 0, prefix, 1).op(12, 0, b'', 0), True)
        case('kvOpenAt: key too big', S().op(11, 0, prefix, 3).op(12, 0, b'p' * 120, 1), True)
        case('kvOpenAt: key too big before permissions', S().op(11, 0, prefix, 1).op(12, 0, b'p' * 120, 3), True)
        case('handles: close and reuse', S().op(11, 0, prefix, 1).op(11, 0, prefix, 2).op(11, 0, prefix, 3)
             .op(13, 1).op(13, 0).op(11, 0, prefix + b'a', 1).op(11, 0, prefix + b'b', 1).op(11, 0, prefix + b'c', 1)
             .op(13, 3))
        case('handles: closed twice', S().op(11, 0, prefix, 1).op(13, 0).op(13, 0), True)
        case('handles: 64', S().op(34, 64, 11, 0, prefix, 1).op(13, 63).op(11, 0, prefix, 1))
        case('handles: 65', S().op(34, 65, 11, 0, prefix, 1), True)
        case('kvPut: key too big', S().op(11, 0, prefix, 3).op(16, 0, b'k' * 119, b''), True)
        case('kvPut: key at the limit', S().op(11, 0, prefix, 3).op(16, 0, b'k' * 118, b'').op(17, 0, b'k' * 118))
        case('kvGet: key over the limit is not refused', S().op(11, 0, prefix, 3).op(18, 0, b'k' * 300).op(17, 0, b'k' * 300))
        case('kvPut: large value, replaced, removed',
             S().op(11, 0, prefix, 3).op(31, 0, b'big', 60000, 0x5a).op(18, 0, b'big').op(1, 8, 59996)
             .op(31, 0, b'big', 3, 0x41).op(18, 0, b'big').op(1, 8, 0).op(17, 0, b'big'))
        case('matchKeySize larger than key', S().op(11, 0, prefix, 1).op(19, 0, b'ab', 3), True)
        case('native: read', S().op(11, 2, b'', 1).op(18, 0, b'\x00\x01\x00').op(18, 0, b'\x00\x63\x00')
             .op(19, 0, b'\x00\x07', 2).op(2, 8))
        case('native: unknown table', S().op(11, 2, b'', 3).op(16, 0, b'\x00\x63\x00', b'x'), True)
        case('native: short key', S().op(11, 2, b'', 3).op(16, 0, b'\x00', b'x'), True)
        case('native: status row format', S().op(11, 2, b'', 3).op(16, 0, b'\x00\x01\x00', b'not a status row'), True)
        case('native: code row format', S().op(11, 2, b'', 3).op(16, 0, b'\x00\x02\x00' + key, b'\x01'), True)
        case('native: code by hash format', S().op(11, 2, b'', 3).op(16, 0, b'\x00\x03\x00', b'\x01'), True)
        case('native: config row format', S().op(11, 2, b'', 3).op(16, 0, b'\x00\x07\x00', b'\x01'), True)
        case('native: wasm config row format', S().op(11, 2, b'', 3).op(16, 0, b'\x00\x05\x00', b'\x01'), True)
        case('native: scheduled snapshot row format', S().op(11, 2, b'', 3).op(16, 0, b'\x00\x0c\x00', b'\x01'), True)
        case('native: removed table', S().op(11, 2, b'', 3).op(16, 0, b'\x00\x04\x00', b'x'), True)
        case('native: notify row is not checked, remove',
             S().op(11, 2, b'', 3).op(16, 0, b'\x00\x08\x00\x00\x00\x00\x63', b'anything')
             .op(18, 0, b'\x00\x08\x00\x00\x00\x00\x63').op(17, 0, b'\x00\x08\x00\x00\x00\x00\x63')
             .op(17, 0, b'\x00\x63\x00'))
        case('writeOnly: write', S().op(11, 1, key + b'\x00\x09', 2).op(16, 0, b'w', b'history').op(17, 0, b'w')
             .op(16, 0, b'kept', b'history'))
        case('writeOnly: read', S().op(11, 1, key, 1), True)
        case('writeOnly: read and write', S().op(11, 1, key, 3), True)
        case('blockLog: read', S().op(11, 3, b'', 1), True)
        case('blockLog: write', S().op(11, 3, b'', 2).op(16, 0, b'\x00\x00\x00\x02', b'x'), True)
        case('blockProof', S().op(11, 4, b'', 1), True)
        case('prevAuthServices', S().op(11, 5, b'', 1), True)
        case('subjective', S().op(11, 64, b'', 1), True)
        case('nativeSubjective', S().op(11, 65, b'', 1), True)
        case('session', S().op(11, 66, b'', 1), True)
        case('nativeSession', S().op(11, 67, b'', 1), True)
        case('temporary', S().op(11, 68, b'', 1), True)
        case('unknown database', S().op(11, 99, b'', 1), True)
        case('unknown database, invalid mode first', S().op(11, 99, b'', 0), True)
        case('setMaxCpuTime', S().op(7, ('q', 1000000000)).op(1, 4, 0))
        case('call: as another sender', S().op(9, action(S().op(8).op(1, 64, 0).bytes(), sender='alice'), ('q', 0)).op(1, 80, 0))
        handles = struct.pack('<I', 0)
        case('handles: export to the callee and back',
             S().op(11, 0, prefix + b'h', 3).op(14, handles)
             .op(9, action(S().op(15).op(1, 8, 0).op(16, 0, b'from callee', b'1').op(12, 0, b'/', 1).op(14, struct.pack('<I', 1)).bytes()),
                 ('q', 0))
             .op(1, 16, 0).op(15).op(1, 8, 0).op(18, 0, b'from callee').op(18, 1, b'x'))
        # The callee is the same instance: it has the caller's handles
        # whether or not they were exported.
        case('handles: not exported, nothing to import',
             S().op(11, 0, prefix, 3).op(9, action(S().op(15).op(18, 0, b'k2').op(1, 8, 0).bytes()), ('q', 0)).op(1, 16, 0))
        case('events: over the limit of a block', S().op(34, 9000, 29, 0, b'e'), True)
        case('clockTimeGet in a transaction', S().op(5, 0), True)
    return cases


# A node that listens on a TCP address does not start without an admin
# passkey or a one-time password to enrol one (x-admin,
# gofractally/psibase#2395; an x-admin older than the rule ignores the
# variable). The scripts give this password to every node they start with a
# TCP listener, C++ or Rust. On such a node only the UNIX socket is an
# administrator by itself: everything the scripts do as an administrator
# goes over the node's socket.
ADMIN_ENROLL_VARIABLE = 'PSIBASE_ADMIN_ENROLL_PASSWORD'
ADMIN_ENROLL_PASSWORD = 'rust-node-scripts-one-time-password'


def is_tcp_listener(spec):
    """A `listen` value that is not a UNIX socket's path."""
    spec = str(spec)
    return spec.startswith('http://') or spec.startswith('https://') or '/' not in spec


def admin_env(listen, env=None):
    """`env` (variables for a node) with the one-time password when one of
    the node's listeners is TCP and the caller set none."""
    env = dict(env or {})
    if any(is_tcp_listener(spec) for spec in listen or ()):
        env.setdefault(ADMIN_ENROLL_VARIABLE, ADMIN_ENROLL_PASSWORD)
    return env


class Capture:
    def __init__(self, args):
        self.args = args
        self.build = os.path.abspath(args.build)
        # The node the material is captured from: the Rust node when
        # --psinode-rs names it (the fixtures are then what that node
        # wrote: regression vectors, not a comparison with another node).
        self.rust = bool(getattr(args, 'psinode_rs', None))
        self.psinode = os.path.abspath(args.psinode_rs) if self.rust else os.path.join(self.build, 'psinode')
        if self.rust:
            # (where the Rust node finds the packages and services of the build)
            os.environ['PSINODE_RS_PREFIX'] = self.build
        self.psibase = os.path.join(self.build, 'rust', 'release', 'psibase')
        self.tools = os.path.abspath(args.tools)
        self.out = os.path.abspath(args.out)
        self.work = args.work
        self.children = []   # Popen of taps and relays
        self.clusters = []
        self.steps = []
        self.traces = []     # every transaction pushed through the harness, with the node's answer

    # ---- processes -------------------------------------------------------

    def tool(self, name):
        path = os.path.join(self.tools, name)
        if not os.path.exists(path):
            raise SystemExit('%s not found: run `cargo build -p psinode-difftest` in rust/node' % path)
        return path

    def spawn(self, argv, log):
        with open(log, 'a') as f:
            child = subprocess.Popen(argv, stdout=f, stderr=f)
        self.children.append(child)
        return child

    def stop(self, child, timeout=10):
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()

    def cleanup(self):
        for cluster in self.clusters:
            for node in cluster.nodes.values():
                child = getattr(node, 'child', None)
                if child is not None and child.poll() is None:
                    child.kill()
                    child.wait()
        for child in self.children:
            if child.poll() is None:
                child.kill()
                child.wait()

    def leftovers(self):
        '''Processes whose command line names the work directory.'''
        out = subprocess.run(['ps', '-axo', 'pid=,command='], capture_output=True, text=True).stdout
        mine = str(os.getpid())
        return [line.strip() for line in out.splitlines()
                if self.work in line and line.split(None, 1)[0] != mine]

    # ---- helpers ---------------------------------------------------------

    def cluster(self, name):
        cluster = psinode.Cluster(dir=os.path.join(self.work, name), executable=self.psinode,
                                  log_filter=LOG_FILTER)
        self.clusters.append(cluster)
        return cluster

    def node(self, cluster, name=None, **kw):
        kw['env'] = admin_env(kw.get('listen'), kw.get('env'))
        node = cluster.make_node(name, **kw)
        node.psibase = self.psibase
        self.record_pushes(node)
        return node

    def record_pushes(self, node):
        '''Every transaction pushed through the harness is recorded with what
        the node answered: the trace of a transaction that was applied, and
        of one that failed. `head` is the node's head block when it was
        pushed. (Transactions the psibase command line pushes are not seen
        here; they are in the blocks.)'''
        def push(trx, keys=[], wait_for='block'):
            head = self.head(node)
            packed = node.pack_signed_transaction(trx, keys)
            with node.post('/push_transaction?wait_for=%s' % wait_for, service='transact',
                           headers={'Content-Type': 'application/octet-stream'}, data=packed) as result:
                entry = {'node': node.hostname, 'head': head['blockNum'] if head else None,
                         'packed': packed.hex(), 'status': result.status_code}
                reply = None
                try:
                    reply = result.json()
                    record_reply(entry, reply)
                except Exception:
                    reply = None
                    entry['text'] = result.text[:4000]
                after = self.head(node)
                entry['headAfter'] = after['blockNum'] if after else None
                self.traces.append(entry)
                if reply is None:
                    # Refused before it was accepted: the node answers with a text.
                    raise Exception('HTTP %d: %s' % (result.status_code, result.text[:400]))
                return psinode.reply_trace(reply)
        node.push_transaction = push

    def step(self, name, fn, required=False, fails=False):
        '''Runs one workload step. A step that fails is recorded; the capture goes on unless it is required.
        fails: the step is a transaction that is meant to fail; it is recorded as ok when it does.'''
        t = time.time()
        if fails:
            try:
                fn()
            except (psinode.TransactionError, Exception) as e:
                text = str(e.args[0])[:300] if e.args else str(e)
                self.steps.append({'step': name, 'ok': True, 'failed_as_meant': text,
                                   'seconds': round(time.time() - t, 3)})
                print('  ok    %s (failed as meant: %s)' % (name, text[:120]), flush=True)
                return None
            self.steps.append({'step': name, 'ok': False, 'error': 'was meant to fail and did not'})
            print('  FAIL  %s: was meant to fail and did not' % name, flush=True)
            return None
        try:
            result = fn()
            self.steps.append({'step': name, 'ok': True, 'seconds': round(time.time() - t, 3)})
            print('  ok    %s' % name, flush=True)
            return result
        except Exception as e:
            text = str(e)
            if isinstance(e, psinode.TransactionError):
                text = str(e.args[0])[:400] if e.args else text
            self.steps.append({'step': name, 'ok': False, 'error': text[:600]})
            print('  FAIL  %s: %s' % (name, text[:300]), flush=True)
            if required:
                raise
            return None

    def new_key(self, node):
        with node.post('/native/admin/keys', service='x-admin',
                       json={'service': psinode.verifier_for_key_type('secp256k1')}) as reply:
            reply.raise_for_status()
            return reply.json()[0]

    def relay(self, scenario, listener, target, name):
        '''Starts a relay in front of `target`; returns the socket path to connect to.'''
        path = os.path.join(self.work, scenario, name + '.sock')
        out = os.path.join(self.out, scenario, name + '.p2pcap')
        self.spawn([self.tool('ws-relay'), '--listen', path, '--target', target.socketpath,
                    '--out', out, '--seconds', str(self.args.time_limit)],
                   os.path.join(self.out, scenario, 'logs', name + '.log'))
        for _ in range(100):
            if os.path.exists(path):
                break
            time.sleep(0.05)
        return path

    def connect_via(self, node, path):
        with node.post('/connect', service='x-peers', json={'url': path}) as result:
            result.raise_for_status()

    def head(self, node):
        try:
            return node.get_block_header()
        except Exception:
            return None

    def wait_head(self, node, num, timeout=120):
        deadline = time.time() + timeout
        while time.time() < deadline:
            h = self.head(node)
            if h is not None and h['blockNum'] >= num:
                return h
            time.sleep(0.5)
        raise TimeoutError('%s did not reach block %d' % (node.hostname, num))

    def wait_blocks(self, node, n, timeout=60):
        return self.wait_head(node, self.head(node)['blockNum'] + n, timeout)

    def snapshot(self, node, path, blocks=True):
        args = (['--blocks'] if blocks else []) + [node.dir, path]
        if self.rust:
            # (beside the node: psinode-rs-create-snapshot)
            r = subprocess.run([self.psinode + '-create-snapshot'] + args, timeout=300)
        else:
            r = node.run_psibase(['create-snapshot'] + args, check=False)
        if r.returncode != 0 or not os.path.exists(path):
            # A failed run leaves a partial file behind.
            if os.path.exists(path):
                os.remove(path)
            raise Exception('create-snapshot failed for %s' % node.dir)
        return True

    def statedump(self, node, path):
        """The native databases of a stopped node, read by a wasm tool under the C++ psitest."""
        if self.rust:
            # The Rust node writes the same file itself.
            subprocess.run([self.psinode, node.dir, '--dump-state', path], check=True, timeout=120,
                           stdout=subprocess.DEVNULL)
            return
        tool = self.args.state_dump
        if not os.path.exists(tool):
            raise Exception('%s not built (see state-dump/Cargo.toml)' % tool)
        subprocess.run([os.path.join(self.build, 'psitest'), tool, node.dir, path],
                       check=True, timeout=120)

    def save_logs(self, scenario, cluster):
        logs = os.path.join(self.out, scenario, 'logs')
        os.makedirs(logs, exist_ok=True)
        reported = {}
        messages = set()
        for name, node in cluster.nodes.items():
            if not os.path.exists(node.logpath):
                continue
            shutil.copyfile(node.logpath, os.path.join(logs, 'node-%s.log' % name))
            # The ids the C++ node reports: "Produced block <id>", "Accepted block <id>" ...
            with open(node.logpath, errors='replace') as f:
                for line in f:
                    m = re.search(r'\]: (Produced block|New head block|Validated block|Accepted block)[^0-9A-F]*([0-9A-F]{64})\s*$', line)
                    if m:
                        ident = m.group(2)
                        reported.setdefault(ident, set()).add(name + ':' + m.group(1))
                    # The p2p channel's transcript: every message in the
                    # form the C++ node prints it.
                    m = re.search(r'\]: (?:Sending|Received) message: (.*\S)\s*$', line)
                    if m and not re.fullmatch(r'\d+ bytes', m.group(1)):
                        messages.add(m.group(1))
        with open(os.path.join(self.out, scenario, 'messages-logged.txt'), 'w') as f:
            f.write('# peer messages as the nodes logged them (Sending message: / Received message:), each once\n')
            for text in sorted(messages):
                f.write(text + '\n')
        with open(os.path.join(self.out, scenario, 'block-ids.txt'), 'w') as f:
            f.write('# block ids as the nodes logged them: number, id, where\n')
            for ident in sorted(reported):
                f.write('%d %s %s\n' % (int(ident[:8], 16), ident, ','.join(sorted(reported[ident]))))

    def version(self):
        r = subprocess.run([self.psinode, '--version'], capture_output=True, text=True, timeout=30)
        return (r.stdout + r.stderr).strip()

    def write_meta(self, scenario, extra):
        meta = {
            'scenario': scenario,
            'build': self.build,
            'psinode_version': self.version(),
            'captured_at': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
            'steps': self.steps,
        }
        meta.update(extra)
        with open(os.path.join(self.out, scenario, 'meta.json'), 'w') as f:
            json.dump(meta, f, indent=1, sort_keys=True)
        self.steps = []
        with open(os.path.join(self.out, scenario, 'traces.jsonl'), 'w') as f:
            for entry in self.traces:
                f.write(json.dumps(entry, sort_keys=True) + '\n')
        self.traces = []

    # ---- scenario: single --------------------------------------------------

    def single(self):
        scenario = 'single'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        cluster = self.cluster(scenario)
        a = self.node(cluster, 'a')
        print('single: booting', flush=True)
        self.step('boot %s' % self.args.packages, lambda: a.boot(packages=self.args.packages), required=True)

        # The tap receives the whole chain from genesis and then every block
        # and state checksum the producer sends while the workload runs.
        tap = self.spawn([self.tool('p2p-tap'), '--socket', a.socketpath,
                          '--out', os.path.join(out, 'tap-a.p2pcap'),
                          '--seconds', str(self.args.time_limit)],
                         os.path.join(out, 'logs', 'tap-a.log'))

        # Unsigned transactions for the workload; a signing key for the
        # producer; a signed state checkpoint about every second.
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        key1 = self.new_key(a)
        self.step('producer a gets a key (cft)',
                  lambda: a.set_producers([{'name': 'a', 'auth': key1}], algorithm='cft'), required=True)
        self.step('setSnapTime 1',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1}), required=True)

        # A second C++ node syncs through the relay and follows.
        b = self.node(cluster)
        path = self.relay(scenario, b, a, 'relay-b-a')
        self.step('b connects to a through the relay', lambda: self.connect_via(b, path), required=True)
        self.step('b syncs', lambda: self.wait_head(b, self.head(a)['blockNum']), required=True)

        self.workload(a)

        # Producer key rotation: a new consensus in a header, joint consensus
        # until it is irreversible.
        key2 = self.new_key(a)

        def rotate():
            # The first consensus change has to be irreversible before the
            # producers service takes another.
            last = None
            for _ in range(10):
                try:
                    return a.set_producers([{'name': 'a', 'auth': key2}], algorithm='cft')
                except psinode.TransactionError as e:
                    last = e
                    time.sleep(2)
            raise last
        if not self.args.no_conformance:
            self.failures(a, key1)
            self.conformance(a)
        if self.args.loop_service:
            self.loop_service(a)

        self.step('producer a changes its key', rotate)
        self.step('blocks after the key change', lambda: self.wait_blocks(a, 4))
        self.workload(a, suffix='b')
        self.follow(a, self.args.follow_seconds)

        self.finish_two_nodes(scenario, cluster, a, b, [tap])

    def workload(self, a, suffix='a'):
        """System activity (plan W1, in small): accounts, a signed transaction, a package, tokens."""
        work = os.path.dirname(a.dir)
        # Account names are at least 8 characters on this chain.
        for name in ('alicecap', 'bobbycap', 'carolcap'):
            self.step('new account %s%s' % (name, suffix),
                      lambda name=name: a.push_action('root', 'accounts', 'newAccount',
                                                      {'name': name + suffix, 'authService': 'auth-any', 'mode': 2}))
        # An account with a key, and a transaction it signs (plan W3, in small).
        dave = 'davidcap' + suffix
        keyfile = os.path.join(work, dave + '.key')

        def keyed():
            r = subprocess.run([self.psibase, 'key', 'generate'], capture_output=True, text=True, timeout=30, check=True)
            with open(keyfile, 'w') as f:
                f.write(r.stdout.strip().split()[-1] + '\n')
            a.run_psibase(['create'] + a.node_args() + ['-k', keyfile, dave])
        self.step('account %s with a key' % dave, keyed)
        self.step('%s signs a transaction' % dave,
                  lambda: a.run_psibase(['create'] + a.node_args() + ['-S', dave, '-s', keyfile, '-i', 'erinncap' + suffix]))
        if suffix == 'a':
            # A package install on the running chain: setCode (admission on
            # chain), sites data. The first of the candidates that the chain
            # does not have yet.
            def install():
                source = os.path.join(self.build, 'share', 'psibase', 'packages')
                for package in self.args.install:
                    r = a.run_psibase(['install', '-y'] + a.node_args() + ['--package-source=' + source, package],
                                      capture_output=True, text=True)
                    if 'Nothing to install' not in r.stdout + r.stderr:
                        return package
                raise Exception('every candidate is installed already: %s' % self.args.install)
            installed = self.step('install a package', install)
            if installed:
                self.steps[-1]['package'] = installed
            # TestUsers gave alice and bob token 1. A second token of alice's.
            self.step('alice creates a token',
                      lambda: a.push_action('alice', SERVICE, 'create',
                                            {'precision': 4, 'max_issued': {'value': 1000000000000}}))

            # (A push is answered when its block is the head, on both
            # nodes: the next step sees what the one before it did.)
            self.step('first transfer', lambda: a.push_action(
                'alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 10000, 'first')))
            self.step('bob can send', lambda: a.push_action(
                'bob', SERVICE, 'transfer', transfer_args('bob', 'alice', 1, 10000, 'first back')))
        self.transfers(a, self.args.transfers, suffix)

    def raw_action(self, a, sender, service, method, data=b'', claims=[], proofs=None, name=None, fails=False):
        '''Pushes one action whose data is given packed. With proofs, the
        transaction is pushed as signed with exactly those.'''
        def push():
            trx = psibase.Transaction(a.get_tapos(), [psibase.Action(sender, service, method, rawData=data)], claims)
            if proofs is not None:
                trx = psibase.SignedTransaction(a.pack_transaction(trx), list(proofs))
            return a.push_transaction(trx)
        return self.step(name or '%s::%s by %s' % (service, method, sender), push, fails=fails)

    def failures(self, a, producer_key):
        """Transactions that fail, each for a different reason. None is in a
        block; the node's answer to each is in traces.jsonl."""
        # An action on a service that does not exist.
        self.raw_action(a, 'alice', 'missingsvc', 'frob', name='fails: missing service', fails=True)
        # The sender's auth service refuses: davidcapa has a key (auth-sig)
        # and the transaction carries no claim.
        self.step('fails: auth', lambda: a.push_action(
            'davidcapa', SERVICE, 'transfer', transfer_args('davidcapa', 'bob', 1, 1, 'unsigned')), fails=True)
        # A service called by transact aborts: carol has no tokens.
        self.step('fails: abort in a called service', lambda: a.push_action(
            'carolcapa', SERVICE, 'transfer', transfer_args('carolcapa', 'bob', 1, 1000000000000, 'too much')), fails=True)
        # An account that exists already: accounts aborts, called by transact.
        self.step('fails: account exists', lambda: a.push_action(
            'root', 'accounts', 'newAccount',
            {'name': 'alicecapa', 'authService': 'auth-any', 'mode': 2}), fails=True)
        # A proof that is not a signature of the transaction, for a claim
        # that names a real key.
        self.raw_action(a, 'alice', SERVICE, 'nosuchmethod', claims=[producer_key], proofs=[bytes([0x11]) * 64],
                        name='fails: bad signature', fails=True)
        # The same for an action that would succeed: only the proof is wrong.
        def badly_signed():
            trx = psibase.Transaction(a.get_tapos(), [psibase.Action(
                'alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 7, 'badly signed'))], [producer_key])
            return a.push_transaction(psibase.SignedTransaction(a.pack_transaction(trx), [bytes([0x22]) * 64]))
        self.step('fails: bad signature on a good action', badly_signed, fails=True)
        # A claim without a proof.
        self.raw_action(a, 'alice', SERVICE, 'nosuchmethod', claims=[producer_key], proofs=[],
                        name='fails: claim without proof', fails=True)
        # Code over a limit of the chain's wasm configuration (max_pages is
        # 512): refused when the row is written.
        # (module (memory (export "memory") 640)
        #  (func (export "psibase_alloc") (param i32) (result i32) i32.const 1024)
        #  (func (export "start") (param i64))
        #  (func (export "called") (param i64 i64 i64 i32 i32)))
        big = bytes.fromhex('0061736d0100000001120360017f017f60017e0060057e7e7e7f7f0003040300010205040100800507'
                            '2b04066d656d6f727902000d707369626173655f616c6c6f63000005737461727400010663616c6c'
                            '656400020a0d0305004180080b02000b02000b')
        self.step('fails: code over max_pages', lambda: a.push_action(
            'bobbycapa', 'setcode', 'setCode',
            {'service': 'bobbycapa', 'vmType': 0, 'vmVersion': 0, 'code': big}), fails=True)

    def conformance(self, a):
        """The native-function conformance service (rust/node/conformance):
        each case is one transaction with one action whose data is a script
        of native calls; the action's return value is what the calls
        returned. Run again by the Rust node, the trace must be the same."""
        wasm = os.path.join(REPO, 'rust', 'node', 'conformance', 'native-conformance.wasm')
        with open(wasm, 'rb') as f:
            code = f.read()
        conf = 'conformcap'
        self.step('new account %s' % conf,
                  lambda: a.push_action('root', 'accounts', 'newAccount',
                                        {'name': conf, 'authService': 'auth-any', 'mode': 2}), required=True)
        # A push runs on the node's head state, which can be a block
        # behind the transaction before it.
        self.wait_blocks(a, 2)
        self.step('conformance service code',
                  lambda: a.push_action(conf, 'setcode', 'setCode',
                                        {'service': conf, 'vmType': 0, 'vmVersion': 0, 'code': code}), required=True)
        self.wait_blocks(a, 2)
        # The service calls itself in both run modes, which its code row must
        # allow (gofractally/psibase#2416): allowSubjectiveMode (4) and
        # allowCallbackMode (8), with and without isPrivileged (1).
        self.step('conformance service may be called in a run mode',
                  lambda: a.push_action('setcode', 'setcode', 'setFlags', {'service': conf, 'flags': 12}),
                  required=True)
        self.wait_blocks(a, 2)
        for privileged, cases in ((False, conformance_cases(conf, False)), (True, conformance_cases(conf, True))):
            if privileged:
                self.step('conformance service is privileged',
                          lambda: a.push_action('setcode', 'setcode', 'setFlags', {'service': conf, 'flags': 13}),
                          required=True)
                self.wait_blocks(a, 2)
            for index, (case_name, script, fails) in enumerate(cases):
                self.raw_action(a, conf, conf, 'run', data=CONF_MAGIC + script,
                                name='conformance%s: %s' % (' (privileged)' if privileged else '', case_name),
                                fails=fails)
                if privileged and index == 0:
                    # The next case reads what this one wrote.
                    self.wait_blocks(a, 2)

    def loop_service(self, a):
        """A service whose every action is an endless loop (plan T18: the
        watchdog). Nothing calls it here; a follower hook pushes
        transactions to it, which no producer includes."""
        # (module (memory (export "memory") 1)
        #  (func (export "psibase_alloc") (param i32) (result i32) i32.const 1024)
        #  (func (export "start") (param i64))
        #  (func (export "called") (param i64 i64 i64 i32 i32) (loop br 0)))
        code = bytes.fromhex('0061736d0100000001120360017f017f60017e0060057e7e7e7f7f00030403000102050301000107'
                             '2b04066d656d6f727902000d707369626173655f616c6c6f63000005737461727400010663616c6c'
                             '656400020a120305004180080b02000b070003400c000b0b')
        name = 'loopercap'
        self.step('new account %s' % name,
                  lambda: a.push_action('root', 'accounts', 'newAccount',
                                        {'name': name, 'authService': 'auth-any', 'mode': 2}), required=True)
        self.wait_blocks(a, 2)
        self.step('endless-loop service code',
                  lambda: a.push_action(name, 'setcode', 'setCode',
                                        {'service': name, 'vmType': 0, 'vmVersion': 0, 'code': code}), required=True)
        self.wait_blocks(a, 2)

    def transfers(self, a, count, tag):
        for i in range(count):
            sender, receiver = ('alice', 'bob') if i % 2 == 0 else ('bob', 'alice')
            self.step('transfer %s %d' % (tag, i),
                      lambda: a.push_action(sender, SERVICE, 'transfer',
                                            transfer_args(sender, receiver, 1, 10000 + i, 'transfer %s %d' % (tag, i))))

    def follow(self, a, seconds):
        """Keeps the chain busy for a while: a transfer about every second, so most blocks hold one."""
        deadline = time.time() + seconds
        i = 0
        while time.time() < deadline:
            self.transfers(a, 1, 'follow %d' % i)
            i += 1
            time.sleep(0.7)

    def finish_two_nodes(self, scenario, cluster, a, b, taps):
        out = os.path.join(self.out, scenario)
        # A snapshot file is of the newest *signed* checkpoint. Stop making
        # checkpoints and let a few blocks pass, so that the newest one is
        # the same on both nodes; then stop the producer first.
        self.step('setSnapTime off',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}), required=True)
        settle = self.head(a)['blockNum'] + 5
        self.step('b follows', lambda: self.wait_head(b, settle), required=True)
        heads = {'a': self.head(a)}
        a.shutdown()
        final = None
        for _ in range(30):
            h = self.head(b)
            if h is not None:
                if final is not None and h['blockNum'] == final:
                    break
                final = h['blockNum']
            time.sleep(1)
        heads['b'] = self.head(b)
        if self.args.follower_hook:
            # The producer is down: its snapshot and the recordings are
            # complete, and the follower stays at its head for as long as
            # the hook wants it (plan T19: the same requests to a C++ node
            # and to a Rust node at the same block).
            for child in taps + self.children:
                self.stop(child)
            self.step('create-snapshot --blocks a', lambda: self.snapshot(a, os.path.join(out, 'a.snapshot')), required=True)
            import importlib.util
            spec = importlib.util.spec_from_file_location('follower_hook', self.args.follower_hook)
            hook = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(hook)
            self.step('follower hook', lambda: hook.run(self, scenario, a, b, out, heads))
        b.shutdown()
        time.sleep(1)
        for child in taps + self.children:
            self.stop(child)
        if not self.args.follower_hook:
            self.step('create-snapshot --blocks a', lambda: self.snapshot(a, os.path.join(out, 'a.snapshot')), required=True)
        self.step('create-snapshot --blocks b', lambda: self.snapshot(b, os.path.join(out, 'b.snapshot')))
        self.step('create-snapshot a (no block log)',
                  lambda: self.snapshot(a, os.path.join(out, 'a.light.snapshot'), blocks=False))
        self.step('state-dump a', lambda: self.statedump(a, os.path.join(out, 'a.statedump')))
        self.step('state-dump b', lambda: self.statedump(b, os.path.join(out, 'b.statedump')))
        self.save_logs(scenario, cluster)
        self.write_meta(scenario, {'heads': heads, 'packages': self.args.packages})

    # ---- scenario: cluster -------------------------------------------------

    def cluster_scenario(self):
        scenario = 'cluster'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        cluster = self.cluster(scenario)
        names = ['a', 'b', 'c', 'd']
        nodes = [self.node(cluster, n) for n in names]
        a, b, c, d = nodes
        print('cluster: booting', flush=True)
        self.step('boot', lambda: a.boot(packages=['Minimal', 'Explorer', 'AuthSig']), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        # A line a - b - c - d, every link through a relay: messages between
        # producers that are not neighbours travel in routing envelopes.
        for lower, upper in ((a, b), (b, c), (c, d)):
            name = 'relay-%s-%s' % (upper.hostname, lower.hostname)
            path = self.relay(scenario, upper, lower, name)
            self.step('%s connects to %s' % (upper.hostname, lower.hostname),
                      lambda upper=upper, path=path: self.connect_via(upper, path), required=True)
        for n in (b, c, d):
            self.step('%s syncs' % n.hostname, lambda n=n: self.wait_head(n, self.head(a)['blockNum']), required=True)
        auth = [{'name': n.producer, 'auth': self.new_key(n)} for n in nodes]

        def producers(which, algorithm, on=a, timeout=60):
            on.set_producers(which, algorithm=algorithm)
            on.wait(predicates.producers_are([p['name'] for p in which]), timeout=timeout)
        self.step('cft with a, b, c', lambda: producers(auth[0:3], 'cft'), required=True)
        self.step('blocks', lambda: self.wait_blocks(a, 3))
        self.step('bft with a, b, c, d', lambda: producers(auth, 'bft'), required=True)
        self.step('setSnapTime 2',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 2}))
        self.step('blocks', lambda: self.wait_blocks(a, 4))
        for name in ('alicecap', 'bobbycap'):
            self.step('new account %s' % name,
                      lambda name=name: a.push_action('root', 'accounts', 'newAccount',
                                                      {'name': name, 'authService': 'auth-any', 'mode': 2}))
        # Stop one producer: the others time out and change view. Then bring
        # it back: it reconnects (through the same relay) and catches up.
        self.step('stop d', lambda: d.shutdown())
        self.step('blocks without d', lambda: self.wait_blocks(a, 4, timeout=120))
        head_before = self.head(a)

        def restart():
            d.start()
            self.connect_via(d, os.path.join(self.work, scenario, 'relay-d-c.sock'))
            self.wait_head(d, head_before['blockNum'], timeout=120)
        self.step('restart d', restart)
        self.step('new account carolcap',
                  lambda: a.push_action('root', 'accounts', 'newAccount',
                                        {'name': 'carolcap', 'authService': 'auth-any', 'mode': 2}))
        self.step('cft with a, b, c again', lambda: producers(auth[0:3], 'cft', timeout=120))
        self.step('blocks', lambda: self.wait_blocks(a, 4, timeout=120))
        # A CFT election: stop whoever leads, the other two elect a leader.
        # In a line, stopping the middle node would separate the other two:
        # close the triangle first.
        path = self.relay(scenario, c, a, 'relay-c-a')
        self.step('c connects to a', lambda: self.connect_via(c, path))
        self.step('blocks', lambda: self.wait_blocks(a, 3, timeout=60))
        leader_name = (self.head(b) or {}).get('producer')
        leader = cluster.nodes.get(leader_name)
        survivors = [n for n in (a, b, c) if n is not leader]
        if leader is not None:
            self.step('stop the cft leader %s' % leader_name, lambda: leader.shutdown())
            self.step('blocks after the election', lambda: self.wait_blocks(survivors[0], 4, timeout=120))
        front = survivors[0]
        self.step('setSnapTime off',
                  lambda: front.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}))
        self.step('blocks', lambda: self.wait_blocks(front, 6, timeout=120))
        heads = {n.hostname: self.head(n) for n in nodes if getattr(n, 'child', None) is not None and n.child.poll() is None}

        # Snapshot transfer over p2p: a node loaded from a snapshot file has
        # no block log before the snapshot, so a new node that connects to it
        # is sent block headers, the state in parts, and the signatures.
        # The node whose state is dumped stops first. Stopped second, it can
        # be a leader with no follower left: it goes on producing until its
        # timeout, and is dumped at a head that no relay carried, which the
        # replay cannot reach.
        source = survivors[1]
        front.shutdown()
        source.shutdown()
        snap = os.path.join(out, source.hostname + '.light.snapshot')
        self.step('create-snapshot %s (no block log)' % source.hostname,
                  lambda: self.snapshot(source, snap, blocks=False), required=True)
        self.step('create-snapshot --blocks %s' % source.hostname,
                  lambda: self.snapshot(source, os.path.join(out, source.hostname + '.snapshot')))
        e = self.node(cluster, 'e', start=False)
        def load():
            if self.rust:
                # (beside the node: psinode-rs-load-snapshot)
                subprocess.run([self.psinode + '-load-snapshot', e.dir, snap], check=True, timeout=300)
            else:
                e.run_psibase(['load-snapshot', e.dir, snap])
        self.step('load-snapshot into e', load, required=True)
        # (e is a name of this capture, on a database that was loaded a
        # moment ago: nothing was ever signed as e. The harness does not say
        # so by itself for a directory that is not empty, psinode.py
        # new_producer.)
        self.step('start e', lambda: e.start(skip_record_wait=True), required=True)
        g = self.node(cluster)
        path = self.relay(scenario, g, e, 'relay-g-e')
        self.step('g connects to e through a relay', lambda: self.connect_via(g, path), required=True)

        def g_has_state():
            for _ in range(120):
                h = self.head(g)
                if h is not None:
                    return h
                time.sleep(0.5)
            raise TimeoutError('g did not load the snapshot')
        heads['g'] = self.step('g receives the snapshot', g_has_state)
        heads['e'] = self.head(e)
        time.sleep(2)
        for n in cluster.nodes.values():
            if getattr(n, 'child', None) is not None and n.child.poll() is None:
                try:
                    n.shutdown()
                except Exception:
                    pass
        time.sleep(1)
        for child in self.children:
            self.stop(child)
        self.step('create-snapshot --blocks %s' % front.hostname,
                  lambda: self.snapshot(front, os.path.join(out, front.hostname + '.snapshot')))
        self.step('create-snapshot g', lambda: self.snapshot(g, os.path.join(out, 'g.light.snapshot'), blocks=False))
        for n in (front, e, g):
            self.step('state-dump %s' % n.hostname,
                      lambda n=n: self.statedump(n, os.path.join(out, 'node-%s.statedump' % n.hostname)))
        self.save_logs(scenario, cluster)
        self.write_meta(scenario, {'heads': heads})

    # ---- reduce ------------------------------------------------------------

    def reduce(self, dest):
        '''Writes the small fixtures that are stored in the repository.'''
        dest = os.path.abspath(dest)
        for root, _, files in os.walk(self.out):
            rel = os.path.relpath(root, self.out)
            if rel.split(os.sep)[-1] == 'logs':
                continue
            for name in sorted(files):
                src = os.path.join(root, name)
                os.makedirs(os.path.join(dest, rel), exist_ok=True)
                if name.endswith('.snapshot'):
                    target = os.path.join(dest, rel, name[:-len('.snapshot')] + '.reduced.snapshot.gz')
                    subprocess.run([self.tool('snapshot-file'), 'reduce', src, target,
                                    '--max-row', str(self.args.reduce_max)], check=True)
                elif name.endswith('.statedump'):
                    target = os.path.join(dest, rel, name[:-len('.statedump')] + '.reduced.statedump.gz')
                    subprocess.run([self.tool('snapshot-file'), 'reduce', src, target,
                                    '--max-row', str(self.args.reduce_max)], check=True)
                elif name.endswith('.p2pcap'):
                    target = os.path.join(dest, rel, name + '.gz')
                    subprocess.run([self.tool('p2p-dump'), 'reduce', src, target,
                                    '--max', str(self.args.reduce_max)], check=True)
                elif name in ('meta.json', 'block-ids.txt', 'messages-logged.txt'):
                    shutil.copyfile(src, os.path.join(dest, rel, name))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True, help='the C++ build tree (psinode, rust/release/psibase, share/)')
    parser.add_argument('--out', required=True, help='directory for the capture')
    parser.add_argument('--psinode-rs', help='capture from this Rust node instead of the C++ psinode of --build')
    parser.add_argument('--scenario', default='single,cluster')
    parser.add_argument('--work', help='directory for node databases (default: a new /tmp/psinode-rs-fixtures-*)')
    parser.add_argument('--keep', action='store_true', help='keep the work directory')
    parser.add_argument('--tools', default=os.path.join(REPO, 'rust', 'node', 'target', 'debug'),
                        help='where p2p-tap, ws-relay, snapshot-file and p2p-dump are')
    parser.add_argument('--packages', nargs='*', default=['Minimal', 'Explorer', 'AuthSig', 'TestUsers'],
                        help='what the single scenario boots (DevDefault for the full system)')
    parser.add_argument('--transfers', type=int, default=10)
    parser.add_argument('--follow-seconds', type=int, default=30,
                        help='how long the single scenario keeps running at the end (about a block a second)')
    parser.add_argument('--install', nargs='*', default=['Nop', 'Kvtests', 'Docs'],
                        help='packages the single scenario tries to install on the running chain, in order, until one is new')
    parser.add_argument('--time-limit', type=int, default=840, help='seconds before everything is stopped')
    parser.add_argument('--aot-cache', default='/tmp/psinode-rs-fixtures-cache/native-aot',
                        help='compiled-service cache shared by the nodes of every run')
    parser.add_argument('--state-dump',
                        default=os.path.join(HERE, '..', 'state-dump', 'target', 'wasm32-wasip1', 'release', 'state-dump.wasm'),
                        help='the state-dump wasm tool, run under <build>/psitest')
    parser.add_argument('--no-conformance', action='store_true',
                        help='leave out the failing transactions and the native-function conformance service')
    parser.add_argument('--loop-service', action='store_true',
                        help='the single scenario also deploys a service whose actions never return')
    parser.add_argument('--follower-hook',
                        help='a Python file whose run(capture, scenario, a, b, out, heads) is called in the two-node '
                             'scenarios when the producer has stopped and the follower is still running at its head')
    parser.add_argument('--reduce', help='also write reduced fixtures to this directory')
    parser.add_argument('--reduce-max', type=int, default=65536)
    parser.add_argument('--reduce-only', action='store_true', help='only reduce an existing capture in --out')
    args = parser.parse_args()

    if args.work is None:
        args.work = tempfile.mkdtemp(prefix='psinode-rs-fixtures-', dir='/tmp')
    # (the real path, unless a unix socket's path would not fit under it
    # and the path as given is a shorter link: psinode/live/socket_paths.py)
    args.work = socket_paths.work_path(args.work)
    os.makedirs(args.aot_cache, exist_ok=True)
    os.environ['PSIBASE_NATIVE_AOT_CACHE'] = args.aot_cache
    capture = Capture(args)

    def bail(signum, frame):
        raise SystemExit('stopped by signal %d' % signum)
    for s in (signal.SIGALRM, signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(s, bail)
    signal.alarm(args.time_limit)

    status = 0
    try:
        if not args.reduce_only:
            os.makedirs(capture.out, exist_ok=True)
            for scenario in args.scenario.split(','):
                if scenario == 'single':
                    capture.single()
                elif scenario == 'cluster':
                    capture.cluster_scenario()
                else:
                    raise SystemExit('unknown scenario %s' % scenario)
                # One scenario's children are done before the next starts.
                capture.cleanup()
        if args.reduce:
            capture.reduce(args.reduce)
    except BaseException as e:
        status = 1
        print('capture failed: %r' % (e,), flush=True)
        import traceback
        traceback.print_exc()
        for cluster in capture.clusters:
            try:
                capture.save_logs(os.path.basename(cluster.dir), cluster)
                capture.write_meta(os.path.basename(cluster.dir), {'failed': repr(e)})
            except Exception:
                pass
    finally:
        signal.alarm(0)
        capture.cleanup()
        left = capture.leftovers()
        if left:
            print('processes still running:\n  ' + '\n  '.join(left), flush=True)
            status = 1
        else:
            print('no process of this capture is running', flush=True)
        if not args.keep and status == 0:
            shutil.rmtree(args.work, ignore_errors=True)
        else:
            print('work directory kept: %s' % args.work, flush=True)
    sys.exit(status)


if __name__ == '__main__':
    main()
