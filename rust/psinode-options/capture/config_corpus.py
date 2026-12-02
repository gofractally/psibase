"""The corpus of config_check.py: command lines and config files for `psinode`.

An entry:
  name      what it is
  args      command line arguments after the database
  config    the text (or bytes) of db/config; absent: there is none, and the
            program reads the template of its installation
  files     other files to create, by path relative to the directory the
            programs run in
  env       environment variables
  database  the arguments in place of ['db']
  sock      'arg' (default): `-l db/sock` is added to the command line so that
            the C++ node can be asked for its configuration; 'config': the
            entry's config file lists db/sock itself; 'none': nothing is added
            (for entries that are refused before they listen)
  expect    'accept' or 'reject': what the entry is meant to show (checked
            against the C++; the comparison with psinode-rs does not need it)
  message   'differs': the two refuse with different words, and that is a
            known difference with the reason in `why`
  late      text of the C++ log when the node takes the options and then
            fails while starting
"""
import json
import os
import shutil
import subprocess

from config_check import DEFAULT_FORMAT, HARNESS, LOGGER, free_port

# Sockets the corpus opens for nodes to talk to; they live as long as the run.
open_sockets = []


def entries(check):
    work = check.work
    keydir = os.path.join(work, 'keys')
    os.makedirs(keydir, exist_ok=True)
    tool = check.prover_tool

    def rust(*argv):
        return subprocess.run([tool] + list(argv), check=True, capture_output=True, text=True).stdout.strip()

    k1 = os.path.join(keydir, 'k1.pem')
    r1 = os.path.join(keydir, 'r1.pem')
    rust('generate', 'k1', k1, k1 + '.pub')
    rust('generate', 'r1', r1, r1 + '.pub', '--uncompressed')
    wif = rust('wif', k1)
    k1_json = rust('claim-key', 'verify-k1', k1)
    r1_json = rust('claim-key', 'verify-r1', r1)
    br1_json = rust('claim-key', 'verify-br1', r1)
    # the escaped form of a ClaimKey in a config file
    esc = lambda s: s.replace('"', '\\"')

    softhsm = next((m for m in ['/opt/homebrew/lib/softhsm/libsofthsm2.so', '/usr/lib/softhsm/libsofthsm2.so',
                                '/usr/lib/x86_64-linux-gnu/softhsm/libsofthsm2.so'] if os.path.exists(m)), None)
    out = []

    def add(name, args=None, config=None, **kw):
        e = {'name': name, 'args': args or []}
        if config is not None:
            e['config'] = config
        e.update(kw)
        out.append(e)

    base = LOGGER  # a console logger, so that the C++ node's log can be read
    port = free_port

    # ---- no config file: the template of the installation -----------------
    add('no config file (the template is read)', [], expect='accept')
    add('template, with the harness arguments', ['--host', 'psibase.localhost', '--p2p'], expect='accept')

    # ---- every option on the command line, with a value that is not its default
    cl = [
        ('proof-timeout-ms', ['--proof-timeout-ms', '500']),
        ('proof-timeout-ms =', ['--proof-timeout-ms=60000']),
        ('producer', ['--producer', 'prod']),
        ('producer -p', ['-p', 'prod']),
        ('producer -pprod', ['-pprod']),
        ('producer, not an account name', ['-p', 'NotAName!']),
        ('key WIF', ['--key', wif]),
        ('key -k ClaimKey K1', ['-k', k1_json]),
        ('key ClaimKey R1', ['-k', r1_json]),
        ('key ClaimKey R1 for verify-br1', ['-k', br1_json]),
        ('key twice', ['-k', wif, '-k', r1_json]),
        ('passphrase-file', ['--passphrase-file', 'pass.txt']),
        ('listen port', ['-l', str(port())]),
        ('listen host:port', ['--listen', '127.0.0.1:%d' % port()]),
        ('listen [v6]:port', ['--listen=[::1]:%d' % port()]),
        ('listen http://', ['-l', 'http://127.0.0.1:%d/' % port()]),
        ('listen two', ['-l', '127.0.0.1:%d' % port(), '-l', '127.0.0.1:%d' % port()]),
        ('listen a second unix socket', ['-l', './db/other']),
        ('mount', ['--mount', 'files:/mnt']),
        ('mount, no mount path', ['--mount', 'files']),
        ('mount twice', ['--mount', 'files:/a', '--mount=files:/b']),
        ('database-template', ['--database-template', 'XDefault']),
        ('database-cache-policy', ['--database-cache-policy', 'disabled']),
        ('database-sync flush', ['--database-sync', 'flush']),
        ('database-sync full', ['--database-sync=full']),
        ('database-max-size', ['--database-max-size', '8 GiB']),
        ('database-max-size G', ['--database-max-size', '8G']),
        ('database-max-size bytes', ['--database-max-size', '8589934592']),
        ('database-max-size MB', ['--database-max-size=9000MB']),
        ('database-min-free-space', ['--database-min-free-space', '64MiB']),
        ('database-min-free-space 0', ['--database-min-free-space', '0']),
        ('tls-trustfile', ['--tls-trustfile', 'ca.pem']),
        ('tls-cert and tls-key', ['--tls-cert', 'cert.pem', '--tls-key', 'key.pem']),
        ('http-timeout', ['--http-timeout', '2.5']),
        ('http-timeout ms', ['--http-timeout', '1500ms']),
        ('http-timeout with a space', ['--http-timeout', '3 s']),
        ('http-timeout inf', ['--http-timeout', 'inf']),
        ('http-timeout us', ['--http-timeout=2500000us']),
        ('service-threads', ['--service-threads', '3']),
        ('service-threads 0', ['--service-threads', '0']),
        ('max-websockets', ['--max-websockets', '17']),
        ('socket-lag-budget', ['--socket-lag-budget', '20']),
        ('ui-events off', ['--ui-events', 'off']),
        ('ui-events NO', ['--ui-events=NO']),
        ('transaction-traces 0', ['--transaction-traces', '0']),
        ('usage-metering false', ['--usage-metering', 'false']),
        ('usage-trusted-proxy', ['--usage-trusted-proxy', '10.0.0.0/8']),
        ('usage-trusted-proxy twice', ['--usage-trusted-proxy', '10.0.0.0/8', '--usage-trusted-proxy', 'fd00::/8']),
        ('usage-max-records', ['--usage-max-records', '10']),
        ('usage-retention-base', ['--usage-retention-base', '60']),
        ('usage-retention-per-unit', ['--usage-retention-per-unit', '1']),
        ('usage-retention-max', ['--usage-retention-max', '600']),
        ('usage-window', ['--usage-window', '120']),
        ('usage-flush-interval', ['--usage-flush-interval', '2']),
        ('vm-engine', ['--vm-engine', 'wasmtime']),
        ('debug-services', ['--debug-services']),
        ('everything at once', ['-p', 'prod', '-k', wif, '--mount', 'files:/mnt', '--database-sync', 'flush',
                                '--http-timeout', '9', '--service-threads', '2', '--max-websockets', '5',
                                '--usage-metering', 'off', '--ui-events', 'off', '--proof-timeout-ms', '100',
                                '--host', 'h.localhost', '--p2p']),
    ]
    files = {'pass.txt': 'secret passphrase\n', 'files/readme': 'x'}
    # A certificate authority and a server certificate, if openssl is there to
    # make them: the node loads the TLS files when it starts.
    tls = {}
    if shutil.which('openssl'):
        subprocess.run(['openssl', 'req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes',
                        '-keyout', os.path.join(keydir, 'key.pem'), '-out', os.path.join(keydir, 'cert.pem'),
                        '-days', '2', '-subj', '/CN=localhost'], check=True, capture_output=True)
        for name in ('key.pem', 'cert.pem'):
            with open(os.path.join(keydir, name)) as f:
                tls[name] = f.read()
        tls['ca.pem'] = tls['cert.pem']
        tls['ca2.pem'] = tls['cert.pem']
    files.update(tls)
    # What the node does with an option after it has read it is not this
    # check's business; the entry says what the C++ node logs when it fails.
    late = {
        'mount, no mount path': 'Mounted paths must be rooted',
        # This build's node does not come up with service debugging on a new
        # database ("Invalid zip" while it installs the local packages).
        'debug-services': 'Invalid zip',
    }
    if not tls:
        late.update({'tls-trustfile': 'load_verify_file', 'tls-cert and tls-key': 'use_certificate_chain_file'})
    for name, args in cl:
        kw = {'late': late[name]} if name in late else {'expect': 'accept'}
        add('command line: ' + name, args, config=base, files=files, **kw)
    add('command line: tls files that are not there', ['--tls-trustfile', 'nosuch.pem'], config=base, late='load_verify_file')
    if softhsm:
        add('command line: pkcs11-module', ['--pkcs11-module', softhsm], config=base, expect='accept',
            env={'SOFTHSM2_CONF': os.path.join(work, 'nosuch.conf')})

    # ---- how a command line is read ----------------------------------------
    styles = [
        ('an unambiguous prefix', ['--prod', 'prod', '--serv', '3'], 'accept'),
        ('a prefix with =', ['--http=7'], 'accept'),
        ('an ambiguous prefix', ['--pro', 'x'], 'reject'),
        ('an ambiguous prefix that is a service option', ['--p', 'x'], 'reject'),
        ('--h is ambiguous', ['--h'], 'reject'),
        ('--data is ambiguous', ['--data', 'x'], 'reject'),
        ('grouped short options need values', ['-pk'], 'accept'),
        ('a value that looks like an option', ['-p', '--listen'], 'accept'),
        ('a value that is a short option', ['-p', '-l'], 'reject'),
        ('missing value at the end', ['--producer'], 'reject'),
        ('missing value, short', ['-p'], 'reject'),
        ('empty value after =', ['--service-threads='], 'reject'),
        ('empty value after = for a string', ['--producer='], 'reject'),
        ('a switch with a value', ['--debug-services=1'], 'reject'),
        ('the same option twice', ['-p', 'a', '--producer', 'b'], 'reject'),
        ('a switch twice', ['--debug-services', '--debug-services'], 'reject'),
        ('service option --host', ['--host', 'a.localhost', '--host=b.localhost'], 'accept'),
        ('service option -o', ['-o', 'a.localhost'], 'accept'),
        ('service option --peer', ['--peer', 'http://127.0.0.1:1/'], 'accept'),
        ('service option --p2p=off', ['--p2p=off'], 'accept'),
        ('an option nobody knows', ['--frobnicate'], None),
        ('an option nobody knows, with a value', ['--frobnicate=3'], None),
        ('a positional argument', ['extra'], None),
        ('everything after -- is positional', ['-l', 'db/sock', '--', '--producer', 'x'], None),
        ('a short option nobody knows', ['-x'], None),
        ('a dash alone', ['-'], None),
        ('an empty argument', [''], None),
        ('--=x', ['--=x'], None),
    ]
    for name, args, expect in styles:
        add('style: ' + name, args, config=base, expect=expect, sock='none' if '--' in args else 'arg')

    # ---- refused on the command line ---------------------------------------
    bad = [
        ('proof-timeout-ms 0', ['--proof-timeout-ms', '0']),
        ('proof-timeout-ms 60001', ['--proof-timeout-ms', '60001']),
        ('proof-timeout-ms -1', ['--proof-timeout-ms', '-1']),
        ('proof-timeout-ms text', ['--proof-timeout-ms', 'fast']),
        ('proof-timeout-ms with a unit', ['--proof-timeout-ms', '200ms']),
        ('proof-timeout-ms with a space', ['--proof-timeout-ms', ' 200']),
        ('proof-timeout-ms +5 (taken)', ['--proof-timeout-ms', '+5']),
        ('service-threads text', ['--service-threads', 'many']),
        ('service-threads -1 (taken: wraps)', ['--service-threads', '-1']),
        ('service-threads too large', ['--service-threads', '18446744073709551616']),
        ('max-websockets too large', ['--max-websockets', '4294967296']),
        ('max-websockets -1 (taken: wraps)', ['--max-websockets', '-1']),
        ('socket-lag-budget text', ['--socket-lag-budget', '1.5']),
        ('ui-events maybe', ['--ui-events', 'maybe']),
        ('ui-events without a value', ['--ui-events']),
        ('usage-metering 2', ['--usage-metering', '2']),
        ('database-sync bogus', ['--database-sync', 'sometimes']),
        ('database-cache-policy bogus', ['--database-cache-policy', 'lru']),
        ('database-cache-size is removed', ['--database-cache-size', '256MiB']),
        ('database-max-size text', ['--database-max-size', 'big']),
        ('database-max-size bad unit', ['--database-max-size', '8 gigs']),
        ('database-max-size trailing space', ['--database-max-size', '8 ']),
        ('database-max-size negative', ['--database-max-size', '-8']),
        ('database-max-size lower case unit', ['--database-max-size', '8gib']),
        ('database-min-free-space fraction', ['--database-min-free-space', '1.5GiB']),
        ('http-timeout bad unit', ['--http-timeout', '4 minutes']),
        ('http-timeout text', ['--http-timeout', 'soon']),
        ('http-timeout two points', ['--http-timeout', '1.2.3']),
        ('http-timeout negative', ['--http-timeout', '-4']),
        ('listen a host name', ['-l', 'localhost:8080']),
        ('listen port too large', ['-l', '65536']),
        ('listen port text', ['-l', '127.0.0.1:http']),
        ('listen bad v6', ['-l', '[::1']),
        ('listen https host name', ['-l', 'https://example.com/']),
        ('listen a path that is too long', ['-l', '/' + 'x' * 200]),
        ('key that is not a key', ['-k', 'hunter2']),
        ('key a file name', ['-k', k1]),
        ('key WIF with a bad checksum', ['-k', wif[:-1] + ('1' if wif[-1] != '1' else '2')]),
        ('key for a service that is not a verifier', ['-k', '{"service":"auth-sig","rawData":"00"}']),
        ('key K1 for verify-r1', ['-k', k1_json.replace('verify-k1', 'verify-r1')]),
        ('key ClaimKey with garbage', ['-k', '{"service":"verify-k1","rawData":"0011"}']),
        ('key bad JSON', ['-k', '{"service":"verify-k1"']),
        ('key JSON without rawData', ['-k', '{"service":"verify-k1"}']),
        ('passphrase-file that is not there', ['--passphrase-file', 'nosuch.txt']),
        ('usage-trusted-proxy a name', ['--usage-trusted-proxy', 'localhost']),
        ('usage-trusted-proxy prefix too long', ['--usage-trusted-proxy', '10.0.0.0/33']),
        ('usage-max-records text', ['--usage-max-records', 'lots']),
        ('usage-window fraction', ['--usage-window', '1.5']),
        ('vm-engine that is not built', ['--vm-engine', 'llvm']),
        ('two errors: the first in order of name is reported', ['--proof-timeout-ms', '0', '--database-sync', 'x']),
        ('two errors: a value before a check', ['--database-sync', 'x', '--service-threads', 'y']),
    ]
    for name, args in bad:
        differs = {}
        if name.startswith('key ClaimKey with garbage'):
            differs = {'message': 'differs', 'why': 'the C++ text is OpenSSL\'s'}
        if name.startswith('service-threads -1'):
            # 2^64 - 1 threads: the node dies making them (std::length_error)
            differs = {'late': 'vector'}
        add('refused: ' + name, args, config=base, sock='none' if 'taken' not in name else 'arg', **differs)
    add('refused: no database', [], database=[], sock='none', expect='reject')
    add('refused: no database, an option first', ['--producer', 'x'], database=[], sock='none', expect='reject')
    add('help wins over an error', ['--help', '--proof-timeout-ms', '0'], sock='none', expect='reject',
        message='differs', why='both print the help text, which names the program\'s own installation nowhere; '
                               'compared exactly by the help check')
    add('environment: PSIBASE_VM_ENGINE that is not built', [], config=base, env={'PSIBASE_VM_ENGINE': 'llvm'},
        expect='reject')
    add('environment: PSIBASE_VM_ENGINE', [], config=base, env={'PSIBASE_VM_ENGINE': 'wasmtime'}, expect='accept')
    add('environment: PSIBASE_DEBUG_SERVICES', [], config=base, env={'PSIBASE_DEBUG_SERVICES': '1'}, expect='accept')
    add('environment: PSIBASE_PASSPHRASE', [], config=base, env={'PSIBASE_PASSPHRASE': 'open sesame'}, expect='accept')

    # ---- every option in the config file ------------------------------------
    cf = [
        ('proof-timeout-ms', 'proof-timeout-ms = 500\n'),
        ('producer', 'producer = prod\n'),
        ('producer quoted', 'producer = "prod"\n'),
        ('key WIF', 'key = %s\n' % wif),
        ('key ClaimKey, as the node writes it', 'key = %s\n' % esc(k1_json)),
        ('key twice', 'key = %s\nkey = %s\n' % (esc(k1_json), esc(r1_json))),
        ('passphrase-file', 'passphrase-file = pass.txt\n'),
        ('listen', 'listen = db/sock\nlisten = 127.0.0.1:%d\n' % port()),
        ('listen v6 and https text', 'listen = db/sock\nlisten = [::1]:%d\n' % port()),
        ('mount', 'mount = files:/mnt\nmount = files\n'),
        ('mount with a variable', 'mount = $PSIBASE_DATADIR/packages\n'),
        ('mount with PREFIX', 'mount = $PREFIX/share/psibase/packages:/pkg\n'),
        ('database-template', 'database-template = XDefault\n'),
        ('database-cache-policy', 'database-cache-policy = disabled\n'),
        ('database-sync', 'database-sync = flush\n'),
        ('database-max-size', 'database-max-size = 8 GiB\n'),
        ('database-min-free-space', 'database-min-free-space = 32 MiB\n'),
        ('tls', 'tls-trustfile = ca.pem\ntls-trustfile = ca2.pem\ntls-cert = cert.pem\ntls-key = key.pem\n'),
        ('http-timeout', 'http-timeout = 4\n'),
        ('http-timeout unit', 'http-timeout = 4s\n'),
        ('http-timeout micro sign', 'http-timeout = 2500 \u00b5s\n'),
        ('http-timeout empty', 'http-timeout =\n'),
        ('service-threads', 'service-threads = 7\n'),
        ('max-websockets', 'max-websockets = 9\n'),
        ('socket-lag-budget', 'socket-lag-budget = 5\n'),
        ('ui-events', 'ui-events = off\n'),
        ('ui-events empty is on', 'ui-events =\n'),
        ('transaction-traces', 'transaction-traces = no\n'),
        ('usage', 'usage-metering = off\nusage-trusted-proxy = 10.0.0.0/8\nusage-trusted-proxy = ::1\n'
                  'usage-max-records = 5\nusage-retention-base = 1\nusage-retention-per-unit = 2\n'
                  'usage-retention-max = 3\nusage-window = 4\nusage-flush-interval = 5\n'),
        ('service options', 'p2p = on\nhost = a.localhost\nhost = b.localhost\npeer = http://127.0.0.1:1/\n'),
        ('service options in [service]', '[service]\nhost = a.localhost\np2p = yes\n'),
        ('an option nobody knows', 'frobnicate = 3\n'),
        ('vm-engine is not a config file option', 'vm-engine = wasmtime\n'),
        ('help is not a config file option', 'help = 1\n'),
    ]
    for name, text in cf:
        sock = 'config' if 'listen = db/sock' in text else 'arg'
        kw = {'late': 'Mounted paths must be rooted'} if name == 'mount' else {}
        if name == 'tls' and not tls:
            kw = {'late': 'load_verify_file'}
        add('config file: ' + name, [], config=text + base, files=files, sock=sock, **kw)
    add('config file: mount with a mount path', [], config='mount = files:/mnt\nmount = files:/other/place\n' + base, files=files)

    # ---- the syntax of the config file --------------------------------------
    syntax = [
        ('comments and blank lines', '# a comment\n\n   # another\nproducer = prod # trailing\n\n'),
        ('a disabled key', '# producer = other\nproducer = prod\n'),
        ('quotes keep a #', 'producer = "prod" # comment\nhost = "a#b.localhost"\n'),
        ('escapes', 'host = a\\ b\nhost = c\\"d\nhost = e\\\\f\nhost = g\\nh\nhost = i\\#j\n'),
        ('a dollar sign', 'host = $NOSUCH_VARIABLE_/x\nhost = a$\nhost = $ b\nhost = \\$HOME\n'),
        ('an environment variable', 'host = $PSINODE_TEST_HOST.localhost\n'),
        ('no spaces around =', 'producer=prod\nservice-threads=3\n'),
        ('a value with = in it', 'host = a=b\n'),
        ('white space around', '   producer   =   prod   \n\tservice-threads\t=\t3\t\n'),
        ('CRLF line ends', 'producer = prod\r\nservice-threads = 3\r\n'),
        ('no newline at the end', 'producer = prod\nservice-threads = 3'),
        ('a line with no =', 'producer = prod\nthis line means nothing\n'),
        ('a key with nothing before =', '= value\nproducer = prod\n'),
        ('a section that is not a logger', '[other]\nkey = 1\n'),
        ('a section ending in a dot', '[service.]\nhost = a.localhost\n'),
        ('an empty section name', '[]\nproducer = prod\n'),
        ('keys after a logger section belong to it', ''),
        ('the same single option twice', 'producer = a\nproducer = b\n'),
        ('the same logger option twice', '[logger.x]\ntype = console\ntype = console\n'),
        ('upper case key', 'Producer = prod\n'),
        ('a quoted key', '"producer" = prod\n'),
        ('unicode', 'host = h\u00e9.localhost\n'),
    ]
    for name, text in syntax:
        cfg = text + base
        if name == 'keys after a logger section belong to it':
            cfg = base + 'producer = prod\n'
        add('syntax: ' + name, [], config=cfg, env={'PSINODE_TEST_HOST': 'fromenv'})
    add('syntax: an empty file', [], config='')
    add('syntax: only comments', [], config='# nothing here\n')
    add('syntax: not UTF-8 in a service option', [], config=b'host = \xff\xfe.localhost\n' + base.encode(), sock='none')
    add('syntax: not UTF-8 in a comment', [], config=b'# \xff\xfe\nhost = a.localhost\n' + base.encode())
    add('syntax: not UTF-8 in an option the services do not see', [], config=b'mount = files:/\xff\xfe\n' + base.encode(),
        files=files)
    add('syntax: the config path is a directory', [], files={'db/config/x': ''}, expect='accept')

    # ---- command line and config file together -------------------------------
    add('both: the command line wins', ['-p', 'cli', '--service-threads', '2', '--http-timeout', '9'],
        config='producer = file\nservice-threads = 8\nhttp-timeout = 1\n' + base)
    add('both: listen is not added up', ['-l', '127.0.0.1:%d' % port()],
        config='listen = 127.0.0.1:%d\n' % port() + base)
    add('both: mount is added up, command line first', ['--mount', 'files:/cli'],
        config='mount = files:/file\n' + base, files=files)
    add('both: usage-trusted-proxy is added up', ['--usage-trusted-proxy', '10.0.0.0/8'],
        config='usage-trusted-proxy = 192.168.0.0/16\n' + base)
    add('both: keys of the command line replace those of the file', ['-k', wif],
        config='key = %s\n' % esc(r1_json) + base)
    add('both: tls-trustfile is not added up', ['--tls-trustfile', 'ca.pem'], config='tls-trustfile = ca2.pem\n' + base,
        files=tls, **({} if tls else {'late': 'load_verify_file'}))
    add('both: a bad value in the file behind a good one on the command line', ['--service-threads', '2'],
        config='service-threads = many\n' + base, expect='accept')
    add('both: a bad value in the file', [], config='service-threads = many\n' + base, expect='reject', sock='none')
    add('both: a bad check in the file behind the command line', ['--database-sync', 'flush'],
        config='database-sync = sometimes\n' + base, expect='accept')
    add('both: service options from both', ['--host', 'cli.localhost'], config='host = file.localhost\np2p = on\n' + base)

    # ---- refused in the config file -----------------------------------------
    cfbad = [
        ('proof-timeout-ms 0', 'proof-timeout-ms = 0\n'),
        ('service-threads text', 'service-threads = x\n'),
        ('ui-events', 'ui-events = perhaps\n'),
        ('database-sync', 'database-sync = sometimes\n'),
        ('database-cache-policy', 'database-cache-policy = lru\n'),
        ('database-cache-size is removed', 'database-cache-size = 256MiB\n'),
        ('database-max-size', 'database-max-size = 1 furlong\n'),
        ('http-timeout', 'http-timeout = 4 minutes\n'),
        ('listen', 'listen = localhost:8080\n'),
        ('key', 'key = hunter2\n'),
        ('key unescaped JSON', 'key = %s\n' % k1_json),
        ('usage-trusted-proxy', 'usage-trusted-proxy = example.com\n'),
        ('passphrase-file', 'passphrase-file = nosuch.txt\n'),
        ('max-websockets', 'max-websockets = 4294967296\n'),
    ]
    for name, text in cfbad:
        differs = {}

        add('config file refused: ' + name, [], config=text + base, sock='none', expect='reject', **differs)

    # ---- loggers -------------------------------------------------------------
    def lg(body):
        return 'listen = db/sock\n' + body
    loggers = [
        ('the stock logger', LOGGER, 'accept'),
        ('no logger at all', '', 'accept'),
        ('the documented console logger', '[logger.stderr]\ntype   = console\nfilter = Severity >= info\n'
                                          'format = [{TimeStamp}] [{Severity}]: {Message}\n', 'accept'),
        ('the documented file logger', '[logger.file]\ntype         = file\nfilter       = Severity >= info\n'
                                       'format       = [{TimeStamp}]: {Message}\nfilename     = psibase.log\n'
                                       'target       = psibase-%Y%m%d-%N.log\nrotationTime = 00:00:00Z\n'
                                       'rotationSize = 16 MiB\nmaxFiles     = 128\nmaxSize      = 1 GiB\n', 'accept'),
        ('a file logger with flush off', '[logger.f]\ntype = file\nfilename = a.log\nflush = off\nformat = {Message}\n', 'accept'),
        ('a file logger with every rotation time form',
         ''.join('[logger.f%d]\ntype = file\nfilename = f%d.log\nrotationTime = %s\nformat = {Message}\n' % (i, i, t)
                 for i, t in enumerate(['12:00:00Z', 'T12:00:00Z', '15T12:00:00Z', '06-15T12:00:00Z', 'P1D', 'PT8H',
                                        'P1W', 'P1Y2M3DT4H5M6S', 'R/2020-01-01T00:00:00Z/P1W'])), 'accept'),
        ('a file logger in a subdirectory', '[logger.f]\ntype = file\nfilename = logs/a.log\ntarget = logs/old/a-%N.log\nformat = {Message}\n', 'accept'),
        ('a file logger with an absolute path', '[logger.f]\ntype = file\nfilename = @CWD@/abs.log\nformat = {Message}\n', 'accept'),
        ('the documented pipe logger for alerts', '[logger.alert]\ntype    = pipe\nfilter  = Severity >= error\n'
         'format  = notify-send -a {Process} -i /usr/share/psibase/icons/psibase.svg \'{Process} {Channel}\' \\"{Escape:$`\\\\\\":{Message}}\\"\\n\n'
         'command = /bin/sh\n', 'accept'),
        ('a pipe logger', '[logger.p]\ntype = pipe\nformat = {FrameDec:{Syslog:rfc5424}{Message}}\ncommand = cat > /dev/null # "$x"\n', 'accept'),
        ('a json logger', '[logger.j]\ntype = console\nformat = {Json}\n', 'accept'),
        ('every attribute in a format', '[logger.a]\ntype = console\nformat = ' + ''.join('{%s}' % a for a in [
            'Message', 'Severity', 'TimeStamp', 'RemoteEndpoint', 'BlockId', 'TransactionId', 'Process', 'Channel',
            'Service', 'Host', 'PeerId', 'ProcessId', 'BlockHeader', 'Trace', 'RequestMethod', 'RequestTarget',
            'RequestHost', 'ResponseStatus', 'ResponseBytes', 'PackTime', 'ServiceLoadTime', 'DatabaseTime',
            'WasmExecTime', 'ResponseTime', 'TraceConsole', 'Severity:d', 'Severity:s']) + '\n', 'accept'),
        ('syslog formats', ''.join('[logger.s%d]\ntype = console\nfilter = Severity > critical\nformat = {Syslog%s}{Message}\n' % (i, s)
                                   for i, s in enumerate(['', ':bsd', ':rfc3164', ':rfc5424', ':glibc', ':local1;rfc5424',
                                                          ':user', ':23', ':0;glibc', ':mail;daemon'])), 'accept'),
        ('filters', ''.join('[logger.f%d]\ntype = console\nformat = {Message}\nfilter = %s\n' % (i, f) for i, f in enumerate([
            'Severity >= info', 'Severity >= warning or Channel = block', 'PeerId = 42', 'not Channel = p2p',
            '(Severity > info and Channel = http) or Severity >= error', 'Channel', '!Channel', 'TraceConsole',
            # In the config file the quotes of a filter have to be escaped: the file's own quotes are read away.
            'Severity>=info&Channel=p2p|Channel=chain', 'Message = \\"two words\\"', 'TimeStamp > \\"2020-01-01T00:00:00Z\\"',
            'Service = transact', 'ResponseStatus >= 400 and ResponseBytes < 100 and ResponseTime > 5',
            'BlockId = ' + 'AB' * 32, 'ProcessId != 1', 'Host != x', 'not (Severity < info or RequestMethod = GET)'])),
         'accept'),
        ('a logger whose type is not one', '[logger.x]\ntype = carrier-pigeon\nformat = {Message}\n', 'accept'),
        ('a logger with no type', '[logger.x]\nfilter = Severity >= info\nformat = {Message}\n', 'accept'),
        ('a console logger with options of a file logger', '[logger.x]\ntype = console\nformat = {Message}\nmaxFiles = x\nwhatever = 1\n', 'accept'),
        ('a logger name with a dot', '[logger.a.b]\ntype = console\nformat = {Message}\n', 'accept'),
        ('logger names that interleave', '[logger.a]\ntype = file\nfilename = a.log\nfilter = Severity >= info\n[logger.a.g]\ntype = console\nformat = {Message}\n', 'accept'),
        ('braces in a format', '[logger.x]\ntype = console\nformat = {{{Message}}} }} {{\n', 'accept'),
        ('nested conditions', '[logger.x]\ntype = console\nformat = {?:{Channel}{?: {PeerId}}{?Severity >= error: !}}{Message}\n', 'accept'),
        ('escape and indent', '[logger.x]\ntype = console\nformat = {Escape:"\\\\:{Message}}{Indent:8:{TraceConsole}}\n', 'accept'),
        # refused
        ('bad filter: no value', '[logger.x]\ntype = console\nfilter = Severity >=\n', 'reject'),
        ('bad filter: unknown attribute', '[logger.x]\ntype = console\nfilter = Loudness > 3\n', 'reject'),
        ('bad filter: unknown level', '[logger.x]\ntype = console\nfilter = Severity >= loud\n', 'reject'),
        ('bad filter: &&', '[logger.x]\ntype = console\nfilter = Severity >= info && Channel = p2p\n', 'reject'),
        ('bad filter: unbalanced', '[logger.x]\ntype = console\nfilter = (Severity >= info\n', 'reject'),
        ('bad filter: a time without quotes', '[logger.x]\ntype = console\nfilter = TimeStamp > 2020-01-01T00:00:00Z\n', 'reject'),
        ('bad filter: quotes that the config file reads away', '[logger.x]\ntype = console\nfilter = TimeStamp > "2020-01-01T00:00:00Z"\n', 'reject'),
        ('bad filter: two words whose quotes the config file reads away', '[logger.x]\ntype = console\nfilter = Message = "two words"\n', 'reject'),
        ('bad filter: account comparison', '[logger.x]\ntype = console\nfilter = Service > transact\n', 'reject'),
        ('bad filter: block id', '[logger.x]\ntype = console\nfilter = BlockId = 1234\n', 'reject'),
        ('bad filter: a number', '[logger.x]\ntype = console\nfilter = PeerId = one\n', 'reject'),
        ('bad filter: BlockHeader', '[logger.x]\ntype = console\nfilter = BlockHeader = 1\n', 'reject'),
        ('bad filter: a format name', '[logger.x]\ntype = console\nfilter = Json\n', 'reject'),
        ('bad filter: empty', '[logger.x]\ntype = console\nfilter =\n', 'reject'),
        ('bad format: unknown attribute', '[logger.x]\ntype = console\nformat = {Loudness}\n', 'reject'),
        ('bad format: unclosed', '[logger.x]\ntype = console\nformat = {Message\n', 'reject'),
        ('bad format: spec', '[logger.x]\ntype = console\nformat = {Message:>10}\n', 'reject'),
        ('bad format: severity spec', '[logger.x]\ntype = console\nformat = {Severity:x}\n', 'reject'),
        ('bad format: block id spec', '[logger.x]\ntype = console\nformat = {BlockId:x}\n', 'reject'),
        ('bad format: json spec', '[logger.x]\ntype = console\nformat = {Json:pretty}\n', 'reject'),
        ('bad format: syslog facility', '[logger.x]\ntype = console\nformat = {Syslog:nope}\n', 'reject'),
        ('bad format: syslog two formats', '[logger.x]\ntype = console\nformat = {Syslog:bsd;glibc}\n', 'reject'),
        ('bad format: indent width', '[logger.x]\ntype = console\nformat = {Indent:x:{Message}}\n', 'reject'),
        ('bad format: indent without a format', '[logger.x]\ntype = console\nformat = {Indent:4}\n', 'reject'),
        ('bad format: escape without a format', '[logger.x]\ntype = console\nformat = {Escape:abc}\n', 'reject'),
        ('bad format: condition filter', '[logger.x]\ntype = console\nformat = {?Loudness > 1:x}\n', 'reject'),
        ('bad format: condition unclosed', '[logger.x]\ntype = console\nformat = {?:{Message}\n', 'reject'),
        ('bad format: trace console spec', '[logger.x]\ntype = console\nformat = {TraceConsole:raw}\n', 'reject'),
        ('a file logger: maxFiles', '[logger.x]\ntype = file\nfilename = a.log\nmaxFiles = many\n', 'reject'),
        ('a file logger: maxSize unit', '[logger.x]\ntype = file\nfilename = a.log\nmaxSize = 1 furlong\n', 'reject'),
        ('a file logger: rotationSize', '[logger.x]\ntype = file\nfilename = a.log\nrotationSize = big\n', 'reject'),
        ('a file logger: rotationTime', '[logger.x]\ntype = file\nfilename = a.log\nrotationTime = noon\n', 'reject'),
        ('a file logger: rotationTime duration', '[logger.x]\ntype = file\nfilename = a.log\nrotationTime = P1H\n', 'reject'),
        ('a file logger: rotationTime interval', '[logger.x]\ntype = file\nfilename = a.log\nrotationTime = R/2020-01-01/P1D\n', 'reject'),
        ('a file logger: flush', '[logger.x]\ntype = file\nfilename = a.log\nflush = maybe\n', 'reject'),
        ('a local logger without a path', '[logger.x]\ntype = local\n', 'reject'),
        ('a pipe logger without a command', '[logger.x]\ntype = pipe\n', 'reject'),
        ('an option directly under logger', '[logger]\ntype = console\n', 'reject'),
        ('a logger section ending in a dot', '[logger.]\ntype = console\n', 'reject'),
    ]
    for name, text, expect in loggers:
        add('logger: ' + name, [], config=lg(text), sock='config', expect=expect)

    # ---- the files the repository uses ----------------------------------------
    with open(os.path.join(check.build, 'share', 'psibase', 'config.in')) as f:
        template = f.read()
    add('repository: share/psibase/config.in as the config file', ['--host', 'psibase.localhost'], config=template)
    add('repository: the Python harness config', ['--host', 'psibase.localhost', '--p2p'],
        config=HARNESS % ('', 'Severity >= info', DEFAULT_FORMAT))
    add('repository: the Python harness config, debug filter, with a producer', ['-p', 'a', '--host', 'a', '--p2p'],
        config=HARNESS % ('', 'Severity >= debug', DEFAULT_FORMAT))
    add('repository: the Python harness config with a trust file', ['--host', 'psibase.localhost'],
        config=HARNESS % ('tls-trustfile = ca.pem\n', 'Severity >= info', DEFAULT_FORMAT), files=tls,
        **({} if tls else {'late': 'load_verify_file'}))
    if softhsm:
        add('repository: the Python harness config with SoftHSM', ['--host', 'psibase.localhost'],
            config=HARNESS % ('pkcs11-module = %s\n' % softhsm, 'Severity >= info', DEFAULT_FORMAT),
            env={'SOFTHSM2_CONF': os.path.join(work, 'nosuch.conf')})
    add('repository: the capture script\'s arguments', ['-p', 'a', '--host', 'a', '--host', 'psibase.localhost', '--p2p'],
        config=HARNESS % ('', 'Severity >= debug', DEFAULT_FORMAT))
    return out


def rewrites(check):
    """Changes of the host configuration through x-admin, and keys added through the admin API."""
    with open(os.path.join(check.build, 'share', 'psibase', 'config.in')) as f:
        template = f.read()
    harness = HARNESS % ('', 'Severity >= info', DEFAULT_FORMAT)
    commented = ('# My node\n\n# The producer\nproducer = prod   # me\n# key = <private key>\nlisten = db/sock\n'
                 'listen = 127.0.0.1:%d   # local\n# listen = 9999\nservice-threads=2\nhost = a.localhost\n'
                 'host = b.localhost\np2p = on\nmount = $PSIBASE_DATADIR/packages\n'
                 'database-sync = none\n\nhttp-timeout = 4s\n\n# The console\n[logger.stderr]\n# what kind\n'
                 'type   = console\nfilter = Severity >= info\nformat = [{TimeStamp}] {Message}\n\n'
                 '[logger.file]\ntype = file\nfilename = node.log\nmaxSize = 1 GiB\nformat = {Message}\n' % free_port())
    out = []

    def add(name, config, change, **kw):
        e = {'name': name, 'config': config, 'change': change}
        e.update(kw)
        out.append(e)

    def same(c, cwd):
        return c

    def set_(key, value):
        def change(c, cwd):
            c[key] = value
            return c
        return change

    def chain(*changes):
        def change(c, cwd):
            for ch in changes:
                c = ch(c, cwd)
            return c
        return change

    def logger(name, value):
        def change(c, cwd):
            if value is None:
                c['loggers'].pop(name, None)
            else:
                c['loggers'][name] = value
            return c
        return change

    def add_listen(c, cwd):
        c['listen'].append({'protocol': 'http', 'address': '127.0.0.1', 'port': free_port()})
        return c

    def drop_tcp_listen(c, cwd):
        c['listen'] = [l for l in c['listen'] if l['protocol'] == 'local']
        return c

    for label, config, sock in (('template', template, 'arg'), ('harness', harness, 'arg'), ('commented', commented, 'config')):
        argv = ['--host', 'psibase.localhost'] if label == 'harness' else []
        if label == 'commented':
            argv = []
        kw = {'sock': sock, 'args': argv}
        add('%s: written back unchanged' % label, config, same, **kw)
        add('%s: producer' % label, config, set_('producer', 'newprod'), **kw)
        add('%s: producer removed' % label, config, set_('producer', ''), **kw)
        add('%s: service-threads' % label, config, set_('service_threads', 6), **kw)
        add('%s: http-timeout' % label, config, set_('http_timeout', 2500000), **kw)
        add('%s: http-timeout in milliseconds' % label, config, set_('http_timeout', 1500), **kw)
        add('%s: no http-timeout' % label, config, set_('http_timeout', None), **kw)
        add('%s: one more place to listen' % label, config, add_listen, **kw)
        add('%s: hosts and peers and p2p' % label, config,
            chain(set_('hosts', ['x.localhost', 'y.localhost']), set_('peers', ['http://127.0.0.1:1/']), set_('p2p', True)), **kw)
        add('%s: no hosts' % label, config, chain(set_('hosts', []), set_('p2p', False)), **kw)
        add('%s: a filter changed' % label, config,
            logger('stderr', {'type': 'console', 'filter': 'Severity >= debug', 'format': '[{TimeStamp}] [{Severity}]: {Message} # x'}), **kw)
        add('%s: a file logger added' % label, config,
            logger('audit', {'type': 'file', 'filter': 'Severity >= warning', 'format': '{Json}', 'filename': 'audit.log',
                             'target': 'audit-%N.log', 'rotationSize': 1048576, 'rotationTime': 'P1D', 'maxFiles': 4,
                             'maxSize': 16777216, 'flush': False}), **kw)
        add('%s: the console logger removed, another added' % label, config,
            chain(logger('stderr', None), logger('other', {'type': 'console', 'filter': 'Severity >= error', 'format': '{Message}'})), **kw)
        add('%s: tls' % label, config, set_('tls', {'certificate': 'cert.pem', 'key': 'key.pem', 'trustfiles': ['ca.pem', 'ca2.pem']}), **kw)
        add('%s: several things at once' % label, config,
            chain(set_('producer', 'p2'), set_('service_threads', 1), set_('http_timeout', 30000000), set_('hosts', ['z.localhost']),
                  logger('stderr', {'type': 'console', 'filter': 'Severity >= notice', 'format': '{Severity}: {Message}'})), **kw)
    add('commented: the TCP listener removed', commented, drop_tcp_listen, sock='config', args=[])
    add('commented: the file logger changed', commented,
        logger('file', {'type': 'file', 'filename': 'other.log', 'format': '{Message}', 'flush': True, 'maxSize': 2147483648}),
        sock='config', args=[])
    add('commented: the file logger removed', commented, logger('file', None), sock='config', args=[])
    # refused documents
    add('refused: a bad filter', harness, logger('stderr', {'type': 'console', 'filter': 'Severity >=', 'format': '{Message}'}),
        args=['--host', 'psibase.localhost'])
    add('refused: a bad format', harness, logger('stderr', {'type': 'console', 'filter': '', 'format': '{Nope}'}),
        args=['--host', 'psibase.localhost'])
    add('refused: a logger name with #', harness, logger('a#b', {'type': 'console', 'format': '{Message}'}),
        args=['--host', 'psibase.localhost'])
    add('refused: listen without a port', harness, set_('listen', [{'protocol': 'http', 'address': '127.0.0.1'}]),
        args=['--host', 'psibase.localhost'])
    add('refused: listen with an unknown protocol', harness, set_('listen', [{'protocol': 'gopher', 'address': '127.0.0.1', 'port': 70}]),
        args=['--host', 'psibase.localhost'])
    add('refused: a pipe logger has no command in JSON', harness, logger('p', {'type': 'pipe', 'format': '{Message}'}),
        args=['--host', 'psibase.localhost'])
    # what a document must have, and what its members may be
    def drop(key):
        def change(c, cwd):
            c.pop(key, None)
            return c
        return change

    def listen_with(patch):
        def change(c, cwd):
            entry = {'protocol': 'http', 'address': '127.0.0.1', 'port': free_port()}
            entry.update(patch)
            for k in [k for k, v in entry.items() if v == '<absent>']:
                del entry[k]
            c['listen'].append(entry)
            return c
        return change
    def local_logger(c, cwd):
        # A datagram socket for the logger to send to
        import socket
        receiver = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
        receiver.bind(os.path.join(cwd, 'db', 'dgram'))
        open_sockets.append(receiver)
        c['loggers']['x'] = {'type': 'local', 'format': '{Syslog:glibc}{Message}', 'path': 'dgram'}
        return c
    h = {'args': ['--host', 'psibase.localhost']}
    for key in ('producer', 'pkcs11_modules', 'listen', 'tls', 'http_timeout', 'service_threads', 'loggers'):
        add('document: without %s' % key, harness, drop(key), **h)
    documents = [
        ('a member nobody knows', set_('frobnicate', 3)),
        ('service_threads as a string', set_('service_threads', '5')),
        ('service_threads negative', set_('service_threads', -1)),
        ('service_threads a fraction', set_('service_threads', 1.5)),
        ('service_threads too large for a number', set_('service_threads', 2 ** 60)),
        ('service_threads too large, as a string', set_('service_threads', str(2 ** 60))),
        ('service_threads null', set_('service_threads', None)),
        ('http_timeout as a string', set_('http_timeout', '2500000')),
        ('http_timeout a fraction', set_('http_timeout', 2.5)),
        ('http_timeout negative', set_('http_timeout', -1)),
        ('http_timeout zero', set_('http_timeout', 0)),
        ('producer that is not a name', set_('producer', 'NotAName!')),
        ('producer a number', set_('producer', 7)),
        ('producer null', set_('producer', None)),
        ('pkcs11_modules a string', set_('pkcs11_modules', 'x.so')),
        ('pkcs11_modules with a number', set_('pkcs11_modules', [1])),
        ('listen not a list', set_('listen', 'db/sock')),
        ('listen entry without protocol', listen_with({'protocol': '<absent>'})),
        ('listen port as a string', listen_with({'port': '8099'})),
        ('listen port too large', listen_with({'port': 70000})),
        ('listen port negative', listen_with({'port': -1})),
        ('listen address that is a name', listen_with({'address': 'localhost'})),
        ('listen address v6', listen_with({'address': '::1'})),
        ('listen https', listen_with({'protocol': 'https'})),
        ('listen with a member nobody knows', listen_with({'weight': 1})),
        ('listen local with a relative path', set_('listen', [{'protocol': 'local', 'path': 'db/sock'}, {'protocol': 'local', 'path': 'db/second'}])),
        ('listen local with address and port too', set_('listen', [{'protocol': 'local', 'path': 'db/sock', 'address': '1.2.3.4', 'port': 1}])),
        ('tls without key', set_('tls', {'certificate': '', 'trustfiles': []})),
        ('tls with a member nobody knows', set_('tls', {'certificate': '', 'key': '', 'trustfiles': [], 'extra': 1})),
        ('tls not an object', set_('tls', 'cert.pem')),
        ('loggers not an object', set_('loggers', [])),
        ('loggers null', set_('loggers', None)),
        ('loggers empty', set_('loggers', {})),
        ('a logger that is not an object', logger('x', 'console')),
        ('a logger with no members', logger('x', {})),
        ('a logger with a type that is not one', logger('x', {'type': 'carrier-pigeon', 'format': '{Message}'})),
        ('a logger with a number for its filter', logger('x', {'type': 'console', 'filter': 1, 'format': '{Message}'})),
        ('a console logger with file options', logger('x', {'type': 'console', 'format': '{Message}', 'maxFiles': 'x', 'filename': 3})),
        ('a file logger with a relative name', logger('x', {'type': 'file', 'format': '{Message}', 'filename': 'logs/x-%N.log'})),
        ('a file logger with numbers as strings', logger('x', {'type': 'file', 'format': '{Message}', 'filename': 'x.log', 'maxFiles': '7', 'maxSize': '1000', 'rotationSize': '99'})),
        ('a file logger with a size too large for a number', logger('x', {'type': 'file', 'format': '{Message}', 'filename': 'x.log', 'maxSize': 2 ** 60})),
        ('a file logger with a size with a unit', logger('x', {'type': 'file', 'format': '{Message}', 'filename': 'x.log', 'maxSize': '1 GiB'})),
        ('a file logger with a fraction', logger('x', {'type': 'file', 'format': '{Message}', 'filename': 'x.log', 'maxFiles': 1.5})),
        ('a file logger with flush as a string', logger('x', {'type': 'file', 'format': '{Message}', 'filename': 'x.log', 'flush': 'off'})),
        ('a file logger with a bad rotation time', logger('x', {'type': 'file', 'format': '{Message}', 'filename': 'x.log', 'rotationTime': 'noon'})),
        ('a file logger with no file name', logger('x', {'type': 'file', 'format': '{Message}'})),
        ('a local logger', local_logger),
        ('a local logger without a path', logger('x', {'type': 'local', 'format': '{Message}'})),
        ('a logger with no format', logger('x', {'type': 'console'})),
        ('a logger name with a dot', logger('a.b', {'type': 'console', 'format': '{Message}'})),
        ('a logger name ending in a dot', logger('a.', {'type': 'console', 'format': '{Message}'})),
        ('a logger name with a space and brackets', logger('a ]b[', {'type': 'console', 'format': '{Message}'})),
        ('an empty logger name', logger('', {'type': 'console', 'format': '{Message}'})),
        ('a format with a line break and quotes', logger('x', {'type': 'console', 'format': 'a "b" $c #d \\e\n{Message}'})),
        ('a filter with quotes', logger('x', {'type': 'console', 'filter': 'Message = "two words" or TimeStamp > "2020-01-01T00:00:00Z"', 'format': '{Message}'})),
        ('hosts that are not strings', set_('hosts', [1])),
        ('hosts with odd characters', set_('hosts', ['a b', 'c#d', '"e"', '$HOME'])),
        ('p2p as a string', set_('p2p', 'on')),
    ]
    for name, change in documents:
        kw = dict(h)
        if name == 'service_threads too large, as a string':
            kw['not_applied'] = 'it cannot make 2^60 threads'
        add('document: ' + name, harness, change, **kw)
    # keys
    for label, config in (('template', template), ('harness', harness), ('commented', commented)):
        sock = 'config' if label == 'commented' else 'arg'
        argv = ['--host', 'psibase.localhost'] if label == 'harness' else []
        out.append({'name': '%s: a key added' % label, 'config': config, 'sock': sock, 'args': argv,
                    'keys': [{'kind': 'k1', 'service': 'verify-k1'}]})
        out.append({'name': '%s: three keys added' % label, 'config': config, 'sock': sock, 'args': argv,
                    'keys': [{'kind': 'k1', 'service': 'verify-k1'}, {'kind': 'r1', 'service': 'verify-r1', 'flags': ['--uncompressed']},
                             {'kind': 'r1', 'service': 'verify-br1'}]})
    return out
