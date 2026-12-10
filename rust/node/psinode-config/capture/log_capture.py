#!/usr/bin/env python3
"""Captures log records of a C++ `psinode` in every log format, with what the
record was, for the tests of rust/node/psinode-config.

A node is given one file logger for each format under test. The format of
each is

    {FrameDec:<PROBE>}{FrameDec:<the format under test>}

where PROBE writes every attribute of the record, each as a presence mark
and a length-prefixed value, and the record as JSON. So every line of every
file says what the record was and what the C++ made of it; a test rebuilds
the record from the probe, formats it, and compares.

Filters are captured the same way: one logger per filter, writing only the
probe. The records a filter passed are compared with the records of the
unfiltered logger that the Rust filter passes.

The node boots a chain and is given a second node as a peer, requests that
succeed and fail, and transactions that succeed and fail, so that the
records have the attributes of every channel.

Everything is in a new /tmp/psinode-rs-prover-* directory; nodes listen on
unix sockets in it; every child is killed by PID at the end.

  perl -e 'alarm 590; exec @ARGV' python3 psinode-config/capture/log_capture.py \\
      --build "$PSINODE_CPP_BUILD" --out /tmp/psinode-rs-prover-logs \\
      --reduce psinode-config/fixtures/log
"""
import argparse
import gzip
import hashlib
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))
sys.path.insert(0, os.path.join(REPO, 'programs', 'psinode', 'tests'))
sys.path.insert(0, os.path.join(REPO, 'external', 'psio', 'python', 'src'))

import psinode      # noqa: E402
from psibase import Action, Transaction  # noqa: E402

# The attributes the format language knows (log.cpp, do_init), in the order
# the probe writes them.
ATTRIBUTES = ['Message', 'Severity', 'TimeStamp', 'RemoteEndpoint', 'BlockId', 'TransactionId', 'Process', 'Channel',
              'Service', 'Host', 'PeerId', 'ProcessId', 'BlockHeader', 'Trace', 'RequestMethod', 'RequestTarget',
              'RequestHost', 'ResponseStatus', 'ResponseBytes', 'PackTime', 'ServiceLoadTime', 'DatabaseTime',
              'WasmExecTime', 'ResponseTime']
PROBE = ''.join('{?%s:1}{?not %s:0}{FrameDec:{%s}}' % (a, a, a) for a in ATTRIBUTES) + '{FrameDec:{TraceConsole}}{FrameDec:{Json}}'

DEFAULT_FORMAT = ('[{TimeStamp}] [{Severity}]{?: [{Service}]}{?: [{RemoteEndpoint}]}: {Message}{?: {TransactionId}}'
                  '{?: {BlockId}}{?RequestMethod:: {RequestMethod} {RequestHost}{RequestTarget}{?: {ResponseStatus}'
                  '{?: {ResponseBytes}}}}{?: {ResponseTime} µs}{Indent:4:{TraceConsole}}')

FORMATS = {
    'default': DEFAULT_FORMAT,
    'documented': '[{TimeStamp}] [{Severity}]: {Message}',
    'documented2': '[{TimeStamp}] [{Severity}]{?: [{RemoteEndpoint}]}: {Message}{?: {BlockId}}',
    'json': '{Json}',
    'rfc5424': '{Syslog:rfc5424}{Message}',
    'rfc5424local1': '{Syslog:local1;rfc5424}{Message}',
    'bsd': '{Syslog}{Message}',
    'glibc': '{Syslog:glibc;user}{Severity:d} {Severity:s} {Message}',
    'alert': "notify-send -a {Process} -i /usr/share/psibase/icons/psibase.svg '{Process} {Channel}' \"{Escape:$`\\\":{Message}}\"\n",
    'conditions': '{?:{Channel}{?: peer {PeerId}}{?Severity >= warning: !}} {?Channel=p2p or Channel=consensus:[net]}'
                  '{?not Channel: [none]} {BlockId}{?: tx {TransactionId}}{Indent:2:{TraceConsole}}|{Escape:.:x:{RemoteEndpoint}}|{{}}',
    'structures': '{?:header {BlockHeader}}{?:trace {Trace}}',
    'http': '{RequestMethod} {RequestHost}{RequestTarget} {ResponseStatus} {ResponseBytes} {ResponseTime} '
            '{PackTime},{ServiceLoadTime},{DatabaseTime},{WasmExecTime} {Host} {Process}[{ProcessId}] {Service}',
    'indent': 'a{Indent:3:{Message}}b{Indent:0:{Channel}}{Indent:1:}',
    # The message is an attribute like any other when a record is formatted
    # (it is not yet when a logger's filter runs).
    'message': '{?Message > "P":late}{?Message <= "P":early}{?not Message:none}{?:[{Message}]}',
}
FILTERS = {
    'all': None,
    'warning': 'Severity >= warning',
    'notinfo': 'Severity != info',
    'net': 'Channel = p2p or Channel = consensus',
    'nochannel': 'not Channel',
    'httperr': 'RequestMethod = GET and ResponseStatus >= 400',
    'post': 'RequestMethod = POST & ResponseBytes > 0 | Channel = block',
    'console': 'TraceConsole',
    'service': 'Service',
    'xadmin': 'Service = x-admin',
    'peer': 'PeerId >= 0',
    'peer1': 'PeerId < 1 and RemoteEndpoint',
    # A logger's filter runs before the record has its message.
    'message': 'Message > "P"',
    'nomessage': 'not Message',
    'block': 'BlockId and not Channel = consensus',
    'compound': 'not (Severity < info or RequestMethod = POST) and (Channel = http or Channel = chain)',
    'slow': 'ResponseTime > 500',
    'endpoint': 'RemoteEndpoint != ""',
    'time': 'TimeStamp > "2020-01-01T00:00:00Z" and ProcessId > 1',
}
TZ = 'America/Denver'


def cfg_escape(value):
    """A value as ConfigFile.cpp writes it, so that it reads back as itself."""
    out = []
    for ch in value:
        if ch == '\n':
            out.append('\\n')
        else:
            if ch in '\\"$#':
                out.append('\\')
            out.append(ch)
    return ''.join(out)


def node_config():
    lines = ['# psinode config', 'mount  = $PSIBASE_DATADIR/packages', '', 'http-timeout = 120', '']
    for name, fmt in FORMATS.items():
        lines += ['[logger.fmt-%s]' % name, 'type = file', 'filename = logs/fmt-%s.log' % name,
                  'filter = Severity >= debug', 'format = ' + cfg_escape('{FrameDec:%s}{FrameDec:%s}' % (PROBE, fmt)), '']
    for name, flt in FILTERS.items():
        lines += ['[logger.flt-%s]' % name, 'type = file', 'filename = logs/flt-%s.log' % name]
        if flt is not None:
            lines.append('filter = ' + cfg_escape(flt))
        lines += ['format = ' + cfg_escape('{FrameDec:%s}' % PROBE), '']
    lines += ['[logger.stderr]', 'type = console', 'filter = Severity >= info', 'format = ' + cfg_escape(DEFAULT_FORMAT), '']
    return '\n'.join(lines)


def read_frame(data, pos):
    """One FrameDec frame at pos: (payload, position after it)."""
    space = data.index(b' ', pos)
    length = int(data[pos:space])
    return data[space + 1:space + 1 + length], space + 1 + length


def frames(data):
    """The records of a log file: (the record's bytes in the file, the probe, the format's output or None).

    A record is `<len> <probe>` and, in the file of a format, `<len> <output>`;
    the sink writes a line break after it unless it ends with one."""
    pos = 0
    while pos < len(data):
        start = pos
        probe, pos = read_frame(data, pos)
        output = None
        if data[pos:pos + 1] != b'\n':
            output, pos = read_frame(data, pos)
            last = output[-1:]
        else:
            last = probe[-1:]
        if last != b'\n':
            assert data[pos:pos + 1] == b'\n', (pos, data[pos:pos + 20])
            pos += 1
        yield data[start:pos], probe, output


def parse_probe(probe):
    """{attribute: value or None}, and the console output and the JSON."""
    pos = 0
    values = {}
    for name in ATTRIBUTES:
        present = probe[pos:pos + 1] == b'1'
        value, pos = read_frame(probe, pos + 1)
        values[name] = value if present else None
    console, pos = read_frame(probe, pos)
    js, pos = read_frame(probe, pos)
    assert pos == len(probe)
    return values, console, js


class Capture:
    def __init__(self, args):
        self.args = args
        self.build = os.path.abspath(args.build)
        # The node whose log is captured: the Rust node when --psinode-rs
        # names it (the fixtures are then what that node wrote: regression
        # vectors, not a comparison with another node).
        self.psinode = os.path.abspath(args.psinode_rs) if args.psinode_rs else os.path.join(self.build, 'psinode')
        if args.psinode_rs:
            # (where the Rust node finds the packages and services of the build)
            os.environ['PSINODE_RS_PREFIX'] = self.build
        self.psibase = os.path.join(self.build, 'rust', 'release', 'psibase')
        self.out = os.path.abspath(args.out)
        self.work = args.work
        self.clusters = []

    def cleanup(self):
        for cluster in self.clusters:
            for node in cluster.nodes.values():
                child = getattr(node, 'child', None)
                if child is not None and child.poll() is None:
                    child.kill()
                    child.wait()

    def leftovers(self):
        out = subprocess.run(['ps', '-axo', 'pid=,command='], capture_output=True, text=True).stdout
        mine = str(os.getpid())
        return [line.strip() for line in out.splitlines()
                if self.work in line and line.split(None, 1)[0] != mine]

    def run(self):
        cluster = psinode.Cluster(dir=os.path.join(self.work, 'c'), executable=self.psinode, log_filter='Severity >= info')
        self.clusters.append(cluster)
        adir = os.path.join(cluster.dir, 'a')
        a = cluster.make_node('a', env={'TZ': TZ}, start=False)
        a.psibase = self.psibase
        acfg = os.path.join(adir, 'config')
        with open(acfg) as f:
            text = f.read()
        with open(acfg, 'w') as f:
            f.write(text.replace('http-timeout = 4\n', 'http-timeout = 120\n'))
        a.start()
        print('boot', flush=True)
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'})
        # The boot transactions have traces of megabytes (they carry the
        # services' code), and the probe writes the trace of every record
        # into every file. The loggers under test are configured after the
        # boot: the node is stopped, given the config, and started again.
        a.shutdown()
        os.makedirs(os.path.join(adir, 'logs'))
        with open(acfg, 'w') as f:
            f.write(node_config())
        a.start()
        print('capture', flush=True)

        # a producer key: signed blocks, state checkpoints (consensus channel)
        with a.post('/native/admin/keys', service='x-admin', json={'service': 'verify-k1'}) as reply:
            key = reply.json()[0]
        a.set_producers([{'name': 'a', 'auth': key}], algorithm='cft')
        a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1})

        # a peer (p2p channel, PeerId, RemoteEndpoint). It has the loggers
        # under test too: a node with no chain is told so by x-admin, which
        # is a record of a service (Service, severity notice).
        b = cluster.make_node(env={'TZ': TZ}, start=False)
        b.psibase = self.psibase
        bcfg = os.path.join(b.dir, 'config')
        with open(bcfg) as f:
            plain = f.read().replace('http-timeout = 4\n', 'http-timeout = 120\n')
        os.makedirs(os.path.join(b.dir, 'logs'))
        with open(bcfg, 'w') as f:
            f.write(node_config())
        b.start()
        with b.get('/config', service='x-admin') as r:
            r.content
        # Before it syncs the chain (and logs the boot transactions' traces)
        # it goes back to an ordinary config.
        b.shutdown()
        with open(bcfg, 'w') as f:
            f.write(plain)
        b.start()
        with a.post('/connect', service='x-peers', json={'url': b.socketpath}) as r:
            r.raise_for_status()

        # requests that succeed and that fail
        for path, service in (('/native/admin/status', 'x-admin'), ('/config', 'x-admin'), ('/nothing/here', 'x-admin'),
                              ('/common/tapos/head', 'transact'), ('/', 'nosuchservice'), ('/graphql', 'explorer'),
                              ('/native/admin/keys', 'x-admin'), ('/peers', 'x-peers')):
            for _ in range(2):
                try:
                    with a.get(path, service=service) as r:
                        r.content
                except Exception:
                    pass
        with a.post('/graphql', service='explorer', json={'query': '{ blocks(last:2) { edges { node { header { blockNum } } } } }'}) as r:
            r.content
        with a.post('/native/admin/keys', service='x-admin', json={'service': 'auth-sig'}) as r:
            r.content
        with a.post('/push_transaction', service='transact', data=b'garbage',
                    headers={'Content-Type': 'application/octet-stream'}) as r:
            r.content

        # transactions that succeed and that fail
        for i in range(6):
            name = 'logacct%d' % i
            try:
                a.push_action('root', 'accounts', 'newAccount', {'name': name, 'authService': 'auth-any', 'mode': 2})
            except Exception as e:
                print('  newAccount: %s' % str(e)[:100])
        for bad in ({'name': 'x', 'authService': 'auth-any', 'mode': 2},          # name too short
                    {'name': 'logacct0', 'authService': 'auth-any', 'mode': 2},   # exists
                    {'name': 'logacct9', 'authService': 'nosuchauth', 'mode': 2}):
            try:
                a.push_action('root', 'accounts', 'newAccount', bad)
            except Exception:
                pass
        try:
            a.push_transaction(Transaction(a.get_tapos(), actions=[Action('logacct1', 'nosuchsvc', 'nothing', rawData=b'')], claims=[]))
        except Exception:
            pass
        deadline = time.time() + self.args.seconds
        n = 0
        while time.time() < deadline:
            n += 1
            try:
                a.push_action('logacct%d' % (n % 6), 'accounts', 'setAuthServ', {'authService': 'auth-any'})
            except Exception:
                pass
            with a.get('/common/tapos/head', service='transact') as r:
                r.content
            time.sleep(0.4)

        b.shutdown()
        time.sleep(1.5)
        a.shutdown()
        logs = os.path.join(adir, 'logs')
        os.makedirs(self.out, exist_ok=True)
        # Every record says what it was, so the two nodes' files of a logger
        # are one file. A file is in logs/, where the config puts it, or in
        # the database directory: when a file logger with no `target` closes
        # its file, the C++ moves it there (log.cpp:1075, the directory of
        # `target` is taken where that of `filename` is meant).
        places = [logs, adir, os.path.join(b.dir, 'logs'), b.dir]
        names = sorted({n for d in places for n in os.listdir(d) if n.endswith('.log') and n[:4] in ('fmt-', 'flt-')})
        for name in names:
            with open(os.path.join(self.out, name), 'wb') as out:
                for d in places:
                    if os.path.exists(os.path.join(d, name)):
                        with open(os.path.join(d, name), 'rb') as f:
                            shutil.copyfileobj(f, out)
        shutil.copyfile(a.logpath, os.path.join(self.out, 'node-a.stderr'))
        with open(os.path.join(self.out, 'meta.json'), 'w') as f:
            json.dump(self.meta(), f, indent=1)

    def meta(self):
        version = subprocess.run([self.psinode, '--version'], capture_output=True, text=True, timeout=30)
        return {'psinode_version': (version.stdout + version.stderr).strip(), 'build': self.build,
                'captured_at': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()), 'tz': TZ,
                'attributes': ATTRIBUTES, 'probe': PROBE, 'formats': FORMATS, 'filters': FILTERS}


def shape(probe):
    values, console, _ = parse_probe(probe)
    marks = ''.join('1' if values[a] is not None else '0' for a in ATTRIBUTES)
    return (marks, values['Channel'], values['Severity'], bool(console))


def reduce(src, dest, keep_one_in, max_probe):
    """A sample of the capture that is the same sample in every file: a record
    is kept by what its probe says, so the files stay comparable."""
    os.makedirs(dest, exist_ok=True)
    with open(os.path.join(src, 'flt-all.log'), 'rb') as f:
        every = list(frames(f.read()))
    counts = {}
    for _, probe, _ in every:
        counts[shape(probe)] = counts.get(shape(probe), 0) + 1
    rare = {s for s, c in counts.items() if c <= 6}

    def keep(probe):
        if len(probe) > max_probe:
            return False
        if shape(probe) in rare:
            return True
        # A block that starts a consensus: its header is the only place the
        # members of a Consensus and of a Producer are written out, and the
        # capture has one or two such blocks (set_producers, above). Kept
        # whatever the hash says, so that a member added to those types is
        # in a line the tests format.
        if b'"newConsensus":{' in probe:
            return True
        return hashlib.sha256(probe).digest()[0] % keep_one_in == 0
    total = 0
    summary = {}
    for name in sorted(os.listdir(src)):
        if not name.endswith('.log'):
            continue
        with open(os.path.join(src, name), 'rb') as f:
            records = list(frames(f.read()))
        kept = [raw for raw, probe, _ in records if keep(probe)]
        with gzip.GzipFile(os.path.join(dest, name + '.gz'), 'wb', mtime=0) as f:
            f.write(b''.join(kept))
        size = os.path.getsize(os.path.join(dest, name + '.gz'))
        total += size
        summary[name] = {'records': len(records), 'kept': len(kept), 'bytes': size}
    with open(os.path.join(src, 'meta.json')) as f:
        meta = json.load(f)
    meta['reduction'] = {'keep_one_in': keep_one_in, 'max_probe': max_probe, 'shapes': len(counts),
                         'rare_shapes': len(rare), 'files': summary}
    with open(os.path.join(dest, 'meta.json'), 'w') as f:
        json.dump(meta, f, indent=1)
    print('reduced to %d bytes in %d files; %d record shapes' % (total, len(summary), len(counts)))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True)
    parser.add_argument('--out', required=True, help='directory for the full capture')
    parser.add_argument('--psinode-rs', help='capture from this Rust node instead of the C++ psinode of --build')
    parser.add_argument('--work')
    parser.add_argument('--keep', action='store_true')
    parser.add_argument('--seconds', type=int, default=12, help='how long the workload goes on after it is set up')
    parser.add_argument('--reduce', help='also write a sample to this directory')
    parser.add_argument('--reduce-only', action='store_true')
    parser.add_argument('--keep-one-in', type=int, default=4)
    parser.add_argument('--max-probe', type=int, default=12000)
    parser.add_argument('--time-limit', type=int, default=560)
    parser.add_argument('--aot-cache', default='/tmp/psinode-rs-prover-cache/native-aot')
    args = parser.parse_args()
    if args.reduce_only:
        reduce(os.path.abspath(args.out), os.path.abspath(args.reduce), args.keep_one_in, args.max_probe)
        return
    if args.work is None:
        args.work = tempfile.mkdtemp(prefix='psinode-rs-prover-', dir='/tmp')
    args.work = os.path.realpath(args.work)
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
        capture.run()
        if args.reduce:
            reduce(capture.out, os.path.abspath(args.reduce), args.keep_one_in, args.max_probe)
    except BaseException as e:
        status = 1
        print('capture failed: %r' % (e,), flush=True)
        import traceback
        traceback.print_exc()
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
