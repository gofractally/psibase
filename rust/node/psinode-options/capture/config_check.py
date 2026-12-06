#!/usr/bin/env python3
"""Differential check of `psinode-rs` (rust/node/psinode, with rust/node/psinode-options) against the C++ `psinode`.

For every entry of a corpus of command lines and config files, both programs
are run in the same new directory with the same arguments:

  PSINODE_RS_PRINT_CONFIG=1 psinode-rs db ARGS...
                          parses, prints the effective configuration, exits
                          (without the variable it would start a node)
  psinode    db ARGS...   the reference build, read only

and what they did is compared:

  * whether the options were accepted. The C++ refuses by printing a message
    and exiting with status 1 before it opens a database; otherwise it starts
    a node, which is asked for its configuration (`GET /config` of x-admin
    over a unix socket inside the directory), told to shut down, and killed
    by PID if it has not exited.
  * the message, when both refuse.
  * the host configuration, when both accept: the JSON the C++ node
    publishes to its services against the one psinode-rs prints; and what
    the node's log shows of the options that are not in that document
    (mounts, database-sync, database-max-size).
  * what x-admin makes of the service options (p2p, hosts, peers).

Then the config file editor: for a set of files and changes, the C++ node is
given the change through x-admin (`PUT /config`) or a new key (`POST
/native/admin/keys`) and rewrites its config file; `psinode-config-tool`
applies the same change to a copy of the same file; the two files are
compared byte for byte.

`--help` and `--version` are compared first.

Everything is in a new /tmp/psinode-rs-integ-* directory; nodes listen on
unix sockets in it and, for the entries about `--listen`, on free high
loopback ports. Every child is stopped by PID; the script fails if a process
naming the directory is left.

  (from rust/node)
  cargo build -p psinode-options -p psinode-prover       # psinode-config-tool, prover-tool
  cargo build -p psinode                             # psinode-rs
  perl -e 'alarm 1700; exec @ARGV' python3 psinode-options/capture/config_check.py \\
      --build "$PSINODE_CPP_BUILD" --out /tmp/psinode-rs-integ-cfgout
"""
import argparse
import http.client
import json
import os
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))

DEFAULT_FORMAT = ('[{TimeStamp}] [{Severity}]{?: [{Service}]}{?: [{RemoteEndpoint}]}: {Message}{?: {TransactionId}}'
                  '{?: {BlockId}}{?RequestMethod:: {RequestMethod} {RequestHost}{RequestTarget}{?: {ResponseStatus}'
                  '{?: {ResponseBytes}}}}{?: {ResponseTime} µs}{Indent:4:{TraceConsole}}')
ADMIN_ENROLL_VARIABLE = 'PSIBASE_ADMIN_ENROLL_PASSWORD'
ADMIN_ENROLL_PASSWORD = 'rust-node-scripts-one-time-password'

LOGGER = '[logger.stderr]\ntype   = console\nfilter = Severity >= info\nformat = ' + DEFAULT_FORMAT + '\n'
# What the Python test harness gives its nodes (programs/psinode/tests/psinode.py, _default_config)
HARNESS = ('# psinode config\nmount  = $PSIBASE_DATADIR/packages\n\nhttp-timeout = 4\nusage-flush-interval = 1\n%s\n'
           '[logger.stderr]\ntype   = console\nfilter = %s\nformat = %s\n')


class UnixHTTPConnection(http.client.HTTPConnection):
    def __init__(self, path, timeout=10):
        super().__init__('localhost', timeout=timeout)
        self.path = path

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(self.timeout)
        self.sock.connect(self.path)


def request(sock, method, target, body=None, host='x-admin.psibase.localhost', timeout=10):
    conn = UnixHTTPConnection(sock, timeout)
    try:
        # A host name may be any bytes; http.client would insist on Latin-1.
        headers = {'Host': host.encode('utf-8')}
        if body is not None:
            headers['Content-Type'] = 'application/json'
        conn.request(method, target, body=body, headers=headers)
        reply = conn.getresponse()
        return reply.status, reply.read()
    finally:
        conn.close()


def free_port():
    while True:
        s = socket.socket()
        s.bind(('127.0.0.1', 0))
        port = s.getsockname()[1]
        s.close()
        if port >= 20000:
            return port


def xadmin_view(service):
    """What x-admin's startSession makes of the service options (packages/local/XAdmin/src/XAdmin.cpp:636-700).

    Returns {'p2p', 'hosts', 'peers'} or {'error': text}."""
    def value(v, default):
        if v in ('yes', 'true', 'on', '1'):
            return True
        if v in ('no', 'false', 'off', '0'):
            return False
        return default
    p2p, hosts, peers = False, [], []
    for key, val in (service.get('config') or {}).items():
        items = val if isinstance(val, list) else None
        if key == 'p2p':
            if items:
                p2p = value(items[-1], False) if isinstance(items[-1], str) else False
            elif items is None:
                p2p = False
        elif key == 'host':
            hosts = list(items) if items is not None else []
        elif key == 'peer':
            peers = list(items) if items is not None else []
        # (a key of the config file that nobody knows is a warning in the
        # log, not a stop: gofractally/psibase#2389)
    cli_hosts, cli_peers = [], []
    argv = service.get('argv') or []
    i = 0

    def take_list(names, out):
        nonlocal i
        arg = argv[i]
        for name in names:
            if not arg.startswith(name):
                continue
            rest = arg[len(name):]
            if rest == '':
                if i + 1 >= len(argv):
                    continue
                out.append(argv[i + 1])
                i += 2
                return True
            if len(name) == 2:
                out.append(rest)
                i += 1
                return True
            if rest.startswith('='):
                out.append(rest[1:])
                i += 1
                return True
        return False
    while i < len(argv):
        if take_list(['-o', '--host'], cli_hosts) or take_list(['--peer'], cli_peers):
            continue
        arg = argv[i]
        if arg == '--p2p':
            p2p = True
            i += 1
        elif arg.startswith('--p2p='):
            p2p = value(arg[6:], False)
            i += 1
        else:
            return {'error': 'Unknown option: %s' % arg}
    return {'p2p': p2p, 'hosts': cli_hosts or hosts, 'peers': cli_peers or peers}


def xadmin_document(body):
    """The HostConfigRow document x-admin writes for a PUT /config body (XAdmin.cpp, writeConfig).

    None if x-admin itself refuses the body (hosts and peers must be lists of strings)."""
    host, service = {}, {}
    strings = lambda v: isinstance(v, list) and all(isinstance(i, str) for i in v)
    for key, value in body.items():
        if key == 'p2p':
            if isinstance(value, bool):
                service[key] = 'on' if value else 'off'
        elif key == 'hosts':
            if not strings(value):
                return None
            service['host'] = value
        elif key == 'peers':
            if not strings(value):
                return None
            service['peer'] = value
        else:
            if key.startswith('host.'):
                key = key[5:]
            host[key] = value
    return {'host': host, 'service': {'config': service}}


class Check:
    def __init__(self, args):
        self.args = args
        self.build = os.path.abspath(args.build)
        self.psinode = os.path.join(self.build, 'psinode')
        self.tools = os.path.abspath(args.tools)
        self.work = args.work
        self.results = []
        # What the tests replay without a node: every entry with what the
        # C++ did, and every rewrite with the file the C++ wrote.
        self.corpus = []
        self.rewritten = []
        self.children = []
        self.serial = 0
        # psinode-rs finds share/psibase beside itself, like psinode: give it
        # an installation of its own that shares the build's share/psibase.
        self.prefix = os.path.join(self.work, 'prefix')
        os.makedirs(os.path.join(self.prefix, 'bin'))
        os.makedirs(os.path.join(self.prefix, 'share'))
        os.symlink(os.path.join(self.build, 'share', 'psibase'), os.path.join(self.prefix, 'share', 'psibase'))
        self.psinode_rs = os.path.join(self.prefix, 'bin', 'psinode-rs')
        shutil.copy2(args.psinode_rs, self.psinode_rs)
        self.config_tool = os.path.join(self.prefix, 'bin', 'psinode-config-tool')
        shutil.copy2(os.path.join(self.tools, 'psinode-config-tool'), self.config_tool)
        self.prover_tool = os.path.join(self.tools, 'prover-tool')
        self.cpp_datadir = os.path.join(self.build, 'share', 'psibase')
        self.rs_datadir = os.path.join(self.prefix, 'share', 'psibase')

    # ---- bookkeeping -----------------------------------------------------

    def record(self, kind, name, ok, **detail):
        entry = {'kind': kind, 'name': name, 'ok': ok}
        entry.update(detail)
        self.results.append(entry)
        mark = {True: 'ok  ', False: 'FAIL', None: 'note'}[ok]
        if ok is not True or self.args.verbose:
            print('  %s  %s: %s%s' % (mark, kind, name, '' if ok else '  ' + json.dumps(detail, default=str)[:700]),
                  flush=True)
        return ok

    def leftovers(self):
        out = subprocess.run(['ps', '-axo', 'pid=,command='], capture_output=True, text=True).stdout
        mine = str(os.getpid())
        return [line.strip() for line in out.splitlines()
                if self.work in line and line.split(None, 1)[0] != mine]

    def cleanup(self):
        for child in self.children:
            if child.poll() is None:
                child.kill()
                child.wait()

    def normalize(self, text):
        '''The two programs have their installations in different places.'''
        return text.replace(self.rs_datadir, '<DATADIR>').replace(self.cpp_datadir, '<DATADIR>') \
                   .replace(self.prefix, '<PREFIX>').replace(self.build, '<PREFIX>')

    # ---- running ---------------------------------------------------------

    def new_dir(self):
        self.serial += 1
        d = os.path.join(self.work, 'e%d' % self.serial)
        os.makedirs(os.path.join(d, 'db'))
        return d

    def env(self, extra):
        env = dict(os.environ)
        env['PSIBASE_NATIVE_AOT_CACHE'] = self.args.aot_cache
        # Entries of the corpus listen on TCP (on the command line or in a
        # config file): a C++ node whose x-admin has the admin passkey rule
        # starts those only with a one-time password to enrol a passkey
        # (gofractally/psibase#2395). Every node of the capture gets it; the
        # capture asks its nodes over their UNIX sockets only.
        env[ADMIN_ENROLL_VARIABLE] = ADMIN_ENROLL_PASSWORD
        for name in ('PSIBASE_VM_ENGINE', 'PSIBASE_DEBUG_SERVICES', 'PSIBASE_PASSPHRASE'):
            env.pop(name, None)
        env.update(extra or {})
        return env

    def run_rs(self, cwd, argv, env):
        # The node binary: with this variable it prints what it read and
        # exits instead of starting a node.
        rs_env = self.env(env)
        rs_env['PSINODE_RS_PRINT_CONFIG'] = '1'
        r = subprocess.run([self.psinode_rs] + argv, cwd=cwd, capture_output=True, text=True, timeout=30,
                           env=rs_env)
        out = {'exit': r.returncode, 'stderr': r.stderr, 'stdout': r.stdout}
        if r.returncode == 0:
            out['config'] = json.loads(r.stdout)
        return out

    def start_cpp(self, cwd, argv, env, host='x-admin.psibase.localhost'):
        '''Starts the C++ node. Returns (child, state): state is "ready", "exited" or "stuck".

        A node answers only for the host names it was given (the service
        options host / --host): `host` is x-admin under one of them.'''
        log = open(os.path.join(cwd, 'cpp.stderr'), 'w')
        out = open(os.path.join(cwd, 'cpp.stdout'), 'w')
        child = subprocess.Popen([self.psinode] + argv, cwd=cwd, stderr=log, stdout=out, env=self.env(env))
        self.children.append(child)
        sock = os.path.join(cwd, 'db', 'sock')
        deadline = time.time() + self.args.start_timeout
        while time.time() < deadline:
            if child.poll() is not None:
                return child, 'exited'
            try:
                status, body = request(sock, 'GET', '/native/admin/status', host=host, timeout=2)
                if status == 200 and b'startup' not in body:
                    return child, 'ready'
            except (OSError, http.client.HTTPException):
                pass
            time.sleep(0.05)
        return child, 'stuck'

    def discard_database(self, cwd):
        '''A node's database is tens of megabytes; hundreds of entries are gigabytes.'''
        shutil.rmtree(os.path.join(cwd, 'db', 'state'), ignore_errors=True)

    def stop_cpp(self, cwd, child, host='x-admin.psibase.localhost'):
        if child.poll() is None:
            try:
                request(os.path.join(cwd, 'db', 'sock'), 'POST', '/shutdown', body='{"force":false}', host=host,
                        timeout=3)
            except (OSError, http.client.HTTPException):
                pass
            try:
                child.wait(timeout=10)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
        self.discard_database(cwd)

    def read(self, path):
        try:
            with open(path, errors='replace') as f:
                return f.read()
        except FileNotFoundError:
            return ''

    def cpp_message(self, cwd):
        '''What the C++ said when it refused: its stderr, or the line Boost.Log's default sink wrote to stdout.'''
        err = self.read(os.path.join(cwd, 'cpp.stderr')).strip()
        out = self.read(os.path.join(cwd, 'cpp.stdout')).strip()
        if out and not err:
            # [2026-12-02 03:44:35.960440] [0x0000000200af3100] [info]    Invalid filter
            line = out.splitlines()[-1]
            if ']' in line:
                return line.rsplit(']', 1)[1].strip()
        if err:
            last = err.splitlines()[-1]
            # a log line of a configured logger: "[time] [error]: message"
            if last.startswith('[') and ']: ' in last:
                return last.split(']: ', 1)[1].strip()
            return last.strip()
        return out

    # ---- one corpus entry ------------------------------------------------

    def entry(self, e):
        name = e['name']
        cwd = self.new_dir()
        files = dict(e.get('files', {}))
        if e.get('config') is not None:
            files['db/config'] = e['config']
        for path, content in files.items():
            full = os.path.join(cwd, path)
            os.makedirs(os.path.dirname(full), exist_ok=True)
            if isinstance(content, str):
                content = content.replace('@CWD@', cwd).encode()
            with open(full, 'wb') as f:
                f.write(content)
        argv = [a.replace('@CWD@', cwd) for a in e.get('args', [])]
        database = e.get('database', ['db'])
        if e.get('sock', 'arg') == 'arg':
            argv = argv + ['-l', 'db/sock']
        full_argv = database + argv

        rs = self.run_rs(cwd, full_argv, e.get('env'))
        # The C++ node is asked for its configuration by the name of one of
        # its hosts. An entry that gives it none gets `--host
        # psibase.localhost` (both programs do).
        host = 'x-admin.psibase.localhost'
        if rs['exit'] == 0:
            view = xadmin_view(rs['config']['config']['service'])
            if view.get('hosts'):
                host = 'x-admin.' + view['hosts'][0]
            elif 'error' not in view and e.get('sock', 'arg') != 'none':
                full_argv = full_argv + ['--host', 'psibase.localhost']
                rs = self.run_rs(cwd, full_argv, e.get('env'))
        child, state = self.start_cpp(cwd, full_argv, e.get('env'), host)
        cpp = {'state': state}
        try:
            if state == 'ready':
                status, body = request(os.path.join(cwd, 'db', 'sock'), 'GET', '/config', host=host)
                cpp['config_status'] = status
                if status == 200:
                    cpp['config'] = json.loads(body)
            elif state == 'stuck':
                child.kill()
        finally:
            self.stop_cpp(cwd, child, host)
        cpp['exit'] = child.returncode
        cpp['log'] = self.read(os.path.join(cwd, 'cpp.stderr'))
        cpp_accepts = state == 'ready'
        rs_accepts = rs['exit'] == 0
        replay = self.replay_entry(e, cwd, full_argv, cpp)
        self.corpus.append(replay)
        detail = {'args': full_argv, 'config': e.get('config') if not isinstance(e.get('config'), bytes) else repr(e['config'])}

        # x-admin (a service, wasm) refuses service options it does not know,
        # after the node took its own. The node then does not come up.
        if rs_accepts and not cpp_accepts:
            view = xadmin_view(rs['config']['config']['service'])
            if 'error' in view and view['error'] in cpp['log']:
                replay['cpp'] = {'outcome': 'accept', 'then': 'x-admin refuses: ' + view['error']}
                self.record('accept', name, True, both='accept; x-admin then refuses: ' + view['error'], **detail)
                return
            # Options that are read and then fail when the node uses them
            late = e.get('late')
            if late and late in (cpp['log'] + self.read(os.path.join(cwd, 'cpp.stdout'))):
                replay['cpp'] = {'outcome': 'accept', 'then': 'the node fails: ' + late}
                self.record('accept', name, True, both='accept; the C++ node then fails: ' + late, **detail)
                return

        if cpp_accepts != rs_accepts:
            self.record('accept', name, False, cpp=state, cpp_message=self.cpp_message(cwd)[:300], rs_exit=rs['exit'],
                        rs_message=rs['stderr'].strip()[:300], **detail)
            return
        if e.get('expect') is not None and (e['expect'] == 'accept') != cpp_accepts:
            self.record('expectation', name, False, expected=e['expect'], cpp=state,
                        cpp_message=self.cpp_message(cwd)[:300], **detail)
        if not cpp_accepts:
            cpp_message = self.normalize(self.cpp_message(cwd))
            rs_message = self.normalize(rs['stderr'].strip())
            replay['cpp'] = {'outcome': 'reject', 'message': self.portable(cpp_message, cwd),
                             'message_differs': e.get('why') if e.get('message') == 'differs' else None}
            self.record('accept', name, True, both='reject', **detail)
            if cpp_message == rs_message:
                self.record('message', name, True, message=cpp_message)
            elif e.get('message') == 'differs':
                self.record('message', name, None, cpp=cpp_message, rs=rs_message,
                            why=e.get('why', 'the text comes from a library the port does not use'))
            else:
                self.record('message', name, False, cpp=cpp_message, rs=rs_message)
            return

        self.record('accept', name, True, both='accept', **detail)
        # The host configuration
        cpp_config = dict(cpp.get('config') or {})
        cpp_service = {k: cpp_config.pop(k, None) for k in ('p2p', 'hosts', 'peers')}
        rs_host = rs['config']['config']['host']
        cpp_text = self.normalize(json.dumps(cpp_config, sort_keys=True))
        rs_text = self.normalize(json.dumps(rs_host, sort_keys=True))
        replay['cpp'] = {'outcome': 'accept', 'host': json.loads(self.portable(cpp_text, cwd)), 'service': cpp_service}
        if cpp_text == rs_text:
            self.record('host config', name, True, host=json.loads(cpp_text))
        else:
            self.record('host config', name, False, cpp=json.loads(cpp_text), rs=json.loads(rs_text))
        view = xadmin_view(rs['config']['config']['service'])
        self.record('service options', name, view == cpp_service, cpp=cpp_service, rs=view,
                    service=rs['config']['config']['service'])
        # What the log shows of the other options
        log = cpp['log']
        opts = rs['config']['options']
        mounts = [(l.split('Mounting ', 1)[1].split(' at ')) for l in log.splitlines() if ']: Mounting ' in l]
        cpp_mounts = [[self.normalize(a.strip()), self.normalize(b.strip())] for a, b in mounts]
        rs_mounts = [[self.normalize(m['hostPath']), self.normalize(m['mountPath'])] for m in opts['mount']]
        if e.get('check_mounts', True):
            self.record('mounts', name, cpp_mounts == rs_mounts, cpp=cpp_mounts, rs=rs_mounts)
        sync = [l.split('sync=', 1)[1].split()[0] for l in log.splitlines() if 'Storage engine=' in l and 'sync=' in l]
        if sync:
            self.record('database-sync', name, sync[0] == opts['database-sync'], cpp=sync[0], rs=opts['database-sync'])
        grow = [l for l in log.splitlines() if 'may grow to' in l]
        if grow:
            limited = '(database-max-size)' in grow[0]
            mib = int(grow[0].split('may grow to ', 1)[1].split()[0])
            rs_max = int(opts['database-max-size'])
            if limited or rs_max != 0:
                self.record('database-max-size', name, limited and mib == rs_max >> 20, cpp=grow[0].split(']: ', 1)[-1],
                            rs=rs_max)
        for key, text in e.get('log_has', {}).items():
            self.record('log: ' + key, name, text in log, expected=text)

    def portable(self, text, cwd):
        '''Without the directory the entry ran in.'''
        return text.replace(os.path.realpath(cwd), '<CWD>').replace(cwd, '<CWD>')

    def replay_entry(self, e, cwd, full_argv, cpp):
        files = {}
        for path, content in dict(e.get('files', {}), **({'db/config': e['config']} if e.get('config') is not None else {})).items():
            files[path] = {'hex': content.hex()} if isinstance(content, bytes) else {'text': content}
        return {'name': e['name'], 'argv': [self.portable(a, cwd) for a in full_argv], 'files': files,
                'env': e.get('env') or {}, 'cpp': {'outcome': 'accept' if cpp['state'] == 'ready' else 'reject'}}

    # ---- the config file editor --------------------------------------------

    def rewrite(self, e):
        '''PUT /config on the C++ node; the same document applied by psinode-config-tool.

        The tool runs in the node's directory after the node has stopped, on
        the file the node started with, so that relative file names resolve
        to the same paths.'''
        name = e['name']
        cwd = self.new_dir()
        config_path = os.path.join(cwd, 'db', 'config')
        if e.get('config') is not None:
            with open(config_path, 'wb') as f:
                f.write(e['config'].encode() if isinstance(e['config'], str) else e['config'])
        for path, content in e.get('files', {}).items():
            with open(os.path.join(cwd, path), 'w') as f:
                f.write(content)
        argv = ['db'] + e.get('args', [])
        if e.get('sock', 'arg') == 'arg':
            argv += ['-l', 'db/sock']
        if '--host' not in argv:
            argv += ['--host', 'psibase.localhost']
        child, state = self.start_cpp(cwd, argv, e.get('env'))
        tool_args = None
        cpp_refused = None
        try:
            if state != 'ready':
                self.record('rewrite', name, False, error='the C++ node did not start', log=self.cpp_message(cwd))
                return
            sock = os.path.join(cwd, 'db', 'sock')
            with open(config_path, 'rb') as f:
                original = f.read()
            status, body = request(sock, 'GET', '/config')
            current = json.loads(body)
            document = None
            rs_keys = []
            if 'keys' in e:
                # POST /native/admin/keys: the node adds the key and rewrites the file, keeping everything else
                for key in e['keys']:
                    priv = os.path.join(cwd, 'key.pem')
                    subprocess.run([self.prover_tool, 'generate', key['kind'], priv, priv + '.pub'] + key.get('flags', []),
                                   check=True, capture_output=True)
                    line = subprocess.run([self.prover_tool, 'claim-key', key['service'], priv], check=True,
                                          capture_output=True, text=True).stdout.strip()
                    parsed = json.loads(line)
                    status, body = request(sock, 'POST', '/native/admin/keys',
                                           body=json.dumps({'service': parsed['service'], 'rawData': parsed['rawData']}))
                    if status != 200:
                        self.record('rewrite', name, False, error='POST keys: %d %s' % (status, body[:200]))
                        return
                    rs_keys.append(line)
                tool_args = ['add-key', 'db'] + rs_keys
            else:
                new = e['change'](json.loads(json.dumps(current)), cwd)
                status, body = request(sock, 'PUT', '/config', body=json.dumps(new))
                if status != 200:
                    cpp_refused = body.decode(errors='replace')[:300]
                document = xadmin_document(new)
                if document is None:
                    self.record('rewrite', name, None, note='x-admin refuses the body itself',
                                cpp=body.decode(errors='replace')[:200])
                    return
                doc_path = os.path.join(cwd, 'document.json')
                with open(doc_path, 'w') as f:
                    json.dump(document, f)
                tool_args = ['apply', 'db', doc_path]
            if cpp_refused is None:
                # The node rewrites the file a moment after it answers.
                deadline = time.time() + 10
                while time.time() < deadline:
                    with open(config_path, 'rb') as f:
                        if f.read() != original:
                            break
                    time.sleep(0.1)
                time.sleep(0.3)
        finally:
            self.stop_cpp(cwd, child)
        with open(config_path, 'rb') as f:
            rewritten = f.read()
        with open(config_path, 'wb') as f:
            f.write(original)
        rs = subprocess.run([self.config_tool] + tool_args, cwd=cwd, capture_output=True, text=True, timeout=30,
                            env=self.env(e.get('env')))
        with open(config_path, 'rb') as f:
            ours = f.read()
        if cpp_refused is not None or rs.returncode != 0:
            self.rewritten.append({'name': name, 'original': self.portable(original.decode(), cwd),
                                   'document': json.loads(self.portable(json.dumps(document), cwd)) if document else None,
                                   'cpp': {'refused': cpp_refused}})
            both = cpp_refused is not None and rs.returncode != 0
            self.record('rewrite refused', name, both, cpp=cpp_refused, rs_exit=rs.returncode,
                        rs=rs.stderr.strip()[:300], document=document)
            if both:
                # The words are PSIO's where PSIO refuses the document; its
                # C++ and Rust implementations word a few things differently.
                same = cpp_refused.strip() == rs.stderr.strip()
                self.record('refusal text', name, True if same else None, cpp=cpp_refused.strip(), rs=rs.stderr.strip()[:300])
            return
        detail = {'original': original.decode(errors='replace'), 'cpp': rewritten.decode(errors='replace')}
        replay = {'name': name, 'original': self.portable(original.decode(), cwd),
                  'cpp': {'rewritten': self.portable(rewritten.decode(), cwd)}}
        if 'keys' in e:
            replay['keys'] = rs_keys
        else:
            replay['document'] = json.loads(self.portable(json.dumps(document), cwd))
        self.rewritten.append(replay)
        if e.get('not_applied') and rewritten == original:
            # The node took the document and then failed to apply it: the
            # file was not rewritten.
            self.rewritten.pop()
            self.record('rewrite', name, None, note='the C++ node accepted the document and did not rewrite its file: '
                        + e['not_applied'], log=self.read(os.path.join(cwd, 'cpp.stderr'))[-400:])
        elif ours == rewritten:
            self.record('rewrite', name, True, unchanged=(rewritten == original), **detail)
        else:
            self.record('rewrite', name, False, rs=ours.decode(errors='replace'), **detail)

    def help_and_version(self):
        for flag in ('--help', '-h', '--version', '-V'):
            cpp = subprocess.run([self.psinode, flag], capture_output=True, text=True, timeout=30)
            rs = subprocess.run([self.psinode_rs, flag], capture_output=True, text=True, timeout=30)
            self.record('help', flag, (cpp.returncode, cpp.stdout, cpp.stderr) == (rs.returncode, rs.stdout, rs.stderr),
                        exit=cpp.returncode, bytes=len(cpp.stderr))
        cpp = subprocess.run([self.psinode, '--help'], capture_output=True, text=True, timeout=30).stderr
        options = [l.split()[0] if l.split()[0].startswith('--') else l.split('--', 1)[1].split()[0].join(['--', ''])
                   for l in cpp.splitlines() if l.startswith('  -')]
        self.record('help', 'options listed', None, count=len(options), options=options)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True, help='the C++ build tree (psinode, share/)')
    parser.add_argument('--out', required=True, help='directory for config-check.json')
    parser.add_argument('--work', help='scratch directory (default: a new /tmp/psinode-rs-integ-*)')
    parser.add_argument('--keep', action='store_true')
    parser.add_argument('--tools', default=os.path.join(REPO, 'rust', 'node', 'target', 'debug'),
                        help='where psinode-config-tool and prover-tool are')
    parser.add_argument('--psinode-rs', default=os.path.join(REPO, 'rust', 'node', 'target', 'debug', 'psinode-rs'),
                        help='the node binary (the node workspace builds it)')
    parser.add_argument('--only', help='run only the entries whose name contains this')
    parser.add_argument('--verbose', action='store_true')
    parser.add_argument('--start-timeout', type=float, default=40)
    parser.add_argument('--time-limit', type=int, default=840)
    parser.add_argument('--aot-cache', default='/tmp/psinode-rs-prover-cache/native-aot')
    args = parser.parse_args()
    if args.work is None:
        # Short: the path of a unix socket has at most 103 characters.
        args.work = tempfile.mkdtemp(prefix='psinode-rs-integ-', dir='/tmp')
    args.work = os.path.realpath(args.work)
    os.makedirs(args.aot_cache, exist_ok=True)
    check = Check(args)

    def bail(signum, frame):
        raise SystemExit('stopped by signal %d' % signum)
    for s in (signal.SIGALRM, signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(s, bail)
    signal.alarm(args.time_limit)

    sys.path.insert(0, HERE)
    import config_corpus
    status = 0
    try:
        if not args.only:
            check.help_and_version()
        for e in config_corpus.entries(check):
            if args.only and args.only not in e['name']:
                continue
            check.entry(e)
        for e in config_corpus.rewrites(check):
            if args.only and args.only not in e['name']:
                continue
            check.rewrite(e)
    except BaseException as e:
        status = 1
        print('check failed: %r' % (e,), flush=True)
        import traceback
        traceback.print_exc()
    finally:
        signal.alarm(0)
        check.cleanup()
        left = check.leftovers()
        if left:
            print('processes still running:\n  ' + '\n  '.join(left), flush=True)
            status = 1
        else:
            print('no process of this run is left', flush=True)
        failed = [r for r in check.results if r['ok'] is False]
        counts = {}
        for r in check.results:
            key = (r['kind'], {True: 'ok', False: 'failed', None: 'note'}[r['ok']])
            counts[key] = counts.get(key, 0) + 1
        for (kind, outcome), n in sorted(counts.items()):
            print('%-20s %-6s %d' % (kind, outcome, n), flush=True)
        if not args.only:
            os.makedirs(args.out, exist_ok=True)
            version = subprocess.run([check.psinode, '--version'], capture_output=True, text=True, timeout=30)
            with open(os.path.join(args.out, 'config-check.json'), 'w') as f:
                json.dump({'build': check.build, 'psinode_version': version.stderr.strip(),
                           'ran_at': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
                           'counts': {'%s: %s' % k: v for k, v in sorted(counts.items())},
                           'failed': len(failed), 'results': check.results}, f, indent=1, default=str)
            with open(os.path.join(check.build, 'share', 'psibase', 'config.in')) as f:
                template = f.read()
            with open(os.path.join(args.out, 'config-corpus.json'), 'w') as f:
                json.dump({'psinode_version': version.stderr.strip(), 'template': template,
                           'entries': check.corpus, 'rewrites': check.rewritten}, f, indent=1)
            cpp_help = subprocess.run([check.psinode, '--help'], capture_output=True, text=True, timeout=30).stderr
            with open(os.path.join(args.out, 'psinode-help.txt'), 'w') as f:
                f.write(cpp_help)
        if failed:
            status = 1
        if not args.keep and status == 0:
            shutil.rmtree(args.work, ignore_errors=True)
        else:
            print('work directory kept: %s' % args.work, flush=True)
    sys.exit(status)


if __name__ == '__main__':
    main()
