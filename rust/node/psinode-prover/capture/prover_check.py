#!/usr/bin/env python3
"""Differential checks of rust/node/psinode-prover against the C++ binaries.

Boots chains with the C++ `psinode` of a build tree (read only), and for
every step asks the Rust code (the `prover-tool` binary of this crate) and
the C++ side the same question:

  keys      Key files: the `psibase` command line and the `openssl` command
            line write keys that Rust reads, and read keys that Rust writes;
            the public key (the claim) is the same bytes.
            The node: `POST /native/admin/keys` loads private keys that Rust
            wrote (PKCS #8 and SEC1, both point forms, both curves) and
            returns the claim Rust computes; keys the node generates and
            writes to its config file are read by Rust, give the same claim,
            and Rust writes the same bytes back. `--key <WIF>` likewise.
            A set of malformed and unusual key encodings: which the node
            takes and which Rust takes.
  cpp-signs The node produces blocks with a K1 key, an R1 key under
            verify-r1, an R1 key under verify-br1 and keys that Rust made.
            `p2p-tap` records the signed blocks; `cargo test -p
            psinode-prover` verifies every signature in the recording.
  rust-signs
            Accounts with auth-sig keys (K1 compressed and uncompressed, R1
            under verify-r1 and under verify-br1). Transactions signed by
            the Rust prover are pushed to the C++ node and must be applied;
            the same transactions with a corrupted proof (a flipped bit, the
            high-S twin, a signature over other data, the other encoding of
            the public key in the claim) must be refused.
  softhsm   (when SoftHSM is installed) A C++ node with a PKCS #11 token:
            the secrets file it writes is read by Rust and one Rust writes
            is read by it; keys the node makes on the token are found by
            Rust with the same claims and the reverse; a transaction signed
            on the token through Rust's PKCS11Prover is applied by a C++
            node.

Every node has a new database directory under a new /tmp/psinode-rs-prover-*
work directory and listens only on a unix socket inside it. Every child is
killed by PID at the end, whatever happens; the script fails if a process
naming the work directory is left.

  cargo build -p psinode-prover --features pkcs11 -p psinode-difftest
  perl -e 'alarm 880; exec @ARGV' python3 psinode-prover/capture/prover_check.py \\
      --build "$PSINODE_CPP_BUILD" --out /tmp/psinode-rs-prover-out
"""
import argparse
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
import psio         # noqa: E402
from psibase import Action, Transaction, SignedTransaction  # noqa: E402

ORDERS = {
    'verify-k1': 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141,
    'verify-r1': 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551,
    'verify-br1': 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551,
}
SOFTHSM_MODULES = ['/opt/homebrew/lib/softhsm/libsofthsm2.so', '/usr/lib/softhsm/libsofthsm2.so',
                   '/usr/lib/x86_64-linux-gnu/softhsm/libsofthsm2.so', '/usr/local/lib/softhsm/libsofthsm2.so']


def pem_body(text):
    import base64
    lines = [l for l in text.strip().splitlines() if not l.startswith('-----')]
    return base64.b64decode(''.join(lines))


class Check:
    def __init__(self, args):
        self.args = args
        self.build = os.path.abspath(args.build)
        # The node that signs: the Rust node when --psinode-rs names it
        # (the fixtures are then what that node signed: regression
        # vectors, not a comparison with another node).
        self.psinode = os.path.abspath(args.psinode_rs) if args.psinode_rs else os.path.join(self.build, 'psinode')
        if args.psinode_rs:
            # (where the Rust node finds the packages and services of the build)
            os.environ['PSINODE_RS_PREFIX'] = self.build
        self.psibase = os.path.join(self.build, 'rust', 'release', 'psibase')
        self.tools = os.path.abspath(args.tools)
        self.out = os.path.abspath(args.out)
        self.work = args.work
        self.children = []
        self.clusters = []
        self.results = []      # every comparison: {'check', 'ok', ...}
        self.keys = []         # every key a C++ node holds: {'service', 'rawData', 'origin'}
        self.vectors = []      # {'line': the ClaimKey JSON the node wrote to its config, 'claim': what it answered}

    # ---- processes -------------------------------------------------------

    def tool(self, name):
        path = os.path.join(self.tools, name)
        if not os.path.exists(path):
            raise SystemExit('%s not found: build it first (see the top of this file)' % path)
        return path

    def rust(self, *argv, check=True, env=None):
        '''Runs prover-tool; returns its output, or (False, message) when check is False and it fails.'''
        full_env = dict(os.environ)
        if env:
            full_env.update(env)
        r = subprocess.run([self.tool('prover-tool')] + list(argv), capture_output=True, text=True,
                           timeout=60, env=full_env)
        if r.returncode != 0:
            if check:
                raise Exception('prover-tool %s: %s' % (' '.join(argv[:2]), r.stderr.strip()))
            return (False, r.stderr.strip())
        return r.stdout.strip() if check else (True, r.stdout.strip())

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
        out = subprocess.run(['ps', '-axo', 'pid=,command='], capture_output=True, text=True).stdout
        mine = str(os.getpid())
        return [line.strip() for line in out.splitlines()
                if self.work in line and line.split(None, 1)[0] != mine]

    # ---- recording -------------------------------------------------------

    def record(self, check, ok, **detail):
        entry = {'check': check, 'ok': bool(ok)}
        entry.update(detail)
        self.results.append(entry)
        print('  %s  %s%s' % ('ok  ' if ok else 'FAIL', check,
                              '' if ok else ': ' + json.dumps(detail, default=str)[:400]), flush=True)
        return ok

    def same(self, check, cpp, rust, **detail):
        if isinstance(cpp, (bytes, bytearray)):
            cpp = cpp.hex()
        if isinstance(rust, (bytes, bytearray)):
            rust = rust.hex()
        if cpp == rust:
            return self.record(check, True, **detail)
        return self.record(check, False, cpp=cpp, rust=rust, **detail)

    def info(self, check, **detail):
        '''Something observed, not a pass or fail.'''
        entry = {'check': check, 'ok': None}
        entry.update(detail)
        self.results.append(entry)
        print('  note  %s: %s' % (check, json.dumps(detail, default=str)[:300]), flush=True)

    # ---- nodes -----------------------------------------------------------

    def cluster(self, name):
        cluster = psinode.Cluster(dir=os.path.join(self.work, name), executable=self.psinode,
                                  log_filter='Severity >= info')
        self.clusters.append(cluster)
        return cluster

    def node(self, cluster, name=None, **kw):
        start = kw.pop('start', True)
        node = cluster.make_node(name, start=False, **kw)
        node.psibase = self.psibase
        # The harness gives its nodes `http-timeout = 4`. On a busy machine
        # `psibase boot` does not get its next transaction out in 4 s, the
        # node closes the idle connection and the boot fails.
        config = os.path.join(node.dir, 'config')
        with open(config) as f:
            text = f.read()
        with open(config, 'w') as f:
            f.write(text.replace('http-timeout = 4\n', 'http-timeout = 120\n'))
        if start:
            node.start()
        return node

    def head(self, node):
        try:
            return node.get_block_header()
        except Exception:
            return None

    def wait_blocks(self, node, n, timeout=60):
        start = self.head(node)['blockNum']
        deadline = time.time() + timeout
        while time.time() < deadline:
            h = self.head(node)
            if h is not None and h['blockNum'] >= start + n:
                return h
            time.sleep(0.3)
        raise TimeoutError('no %d new blocks' % n)

    def admin_keys(self, node):
        with node.get('/native/admin/keys', service='x-admin') as reply:
            reply.raise_for_status()
            return reply.json()

    def new_key(self, node, body):
        '''POST /native/admin/keys. Returns (True, [claims]) or (False, error text).'''
        with node.post('/native/admin/keys', service='x-admin', json=body) as reply:
            if reply.status_code == 200:
                return (True, reply.json())
            return (False, reply.text.strip())

    def config_keys(self, node):
        '''The ClaimKey JSON of every `key = ...` line of the node's config file.'''
        keys = []
        with open(os.path.join(node.dir, 'config')) as f:
            for line in f:
                line = line.strip()
                if line.startswith('key') and '=' in line:
                    keys.append(self.unescape(line.split('=', 1)[1].strip()))
        return keys

    @staticmethod
    def unescape(value):
        '''A config file value as the node reads it (ConfigFile.cpp, expand): quotes go, backslash escapes are taken.'''
        out = []
        i = 0
        while i < len(value):
            ch = value[i]
            if ch == '"':
                pass
            elif ch == '\\' and i + 1 < len(value):
                i += 1
                out.append('\n' if value[i] == 'n' else value[i])
            else:
                out.append(ch)
            i += 1
        return ''.join(out)

    # ---- key files -------------------------------------------------------

    def key_files(self):
        print('key files', flush=True)
        d = os.path.join(self.work, 'keyfiles')
        os.makedirs(d, exist_ok=True)
        cli = lambda *a: subprocess.run([self.psibase] + list(a), capture_output=True, text=True, timeout=30)

        # The psibase command line writes; Rust reads.
        for n in range(self.args.key_rounds):
            wif_file = os.path.join(d, 'cli-%d.wif' % n)
            r = cli('key', 'generate', '-o', wif_file)
            if r.returncode != 0:
                self.record('psibase key generate', False, error=r.stderr)
                continue
            shown = cli('key', 'show', wif_file)
            self.same('CLI WIF key: public key', pem_body(shown.stdout), self.rust('public', wif_file))
            self.same('CLI WIF key: WIF text', open(wif_file).read().strip(), self.rust('wif', wif_file))
            pem_file = os.path.join(d, 'cli-%d.pem' % n)
            r = cli('key', 'generate', '--pem', '-o', pem_file)
            shown = cli('key', 'show', pem_file)
            self.same('CLI PEM key: public key', pem_body(shown.stdout), self.rust('public', pem_file))
            # The same PKCS #8 bytes written back
            self.same('CLI PEM key: PKCS #8 bytes', pem_body(open(pem_file).read()), self.rust('pkcs8', pem_file))
            private = cli('key', 'show', '--private', pem_file)
            self.same('CLI PEM key: WIF', private.stdout.strip(), self.rust('wif', pem_file))

        # Rust writes; the psibase command line reads.
        for n in range(self.args.key_rounds):
            for kind, flags in (('k1', []), ('k1', ['--uncompressed']), ('r1', []), ('r1', ['--uncompressed'])):
                name = 'rust-%s-%s-%d' % (kind, 'u' if flags else 'c', n)
                priv = os.path.join(d, name + '.pem')
                pub = os.path.join(d, name + '.pub.pem')
                spki = self.rust('generate', kind, priv, pub, *flags)
                shown = cli('key', 'show', priv)
                if shown.returncode != 0:
                    # The command line reads P-256 keys with `ring`, which
                    # refuses a file whose public point is compressed. It is
                    # a limit of the tool and not of the file if it refuses
                    # the file openssl writes for the same key too.
                    twin = priv + '.openssl'
                    made = shutil.which('openssl') and subprocess.run(
                        ['openssl', 'pkey', '-in', priv, '-ec_conv_form', 'compressed' if not flags else 'uncompressed',
                         '-out', twin], capture_output=True, timeout=30).returncode == 0
                    if made and open(twin).read() == open(priv).read() and cli('key', 'show', twin).returncode != 0:
                        self.info('the psibase command line does not read a %s private key file with a compressed '
                                  'public point, whether Rust or openssl wrote it (the two files are identical)' % kind,
                                  error=shown.stderr.strip())
                    else:
                        self.record('Rust %s key read by the CLI' % name, False, error=shown.stderr.strip())
                    continue
                self.same('Rust key read by the CLI: public key (%s%s)' % (kind, ' uncompressed' if flags else ''),
                          pem_body(shown.stdout), spki)
                self.same('Rust key: the CLI prints the PEM Rust wrote', shown.stdout, open(pub).read())
                if kind == 'k1':
                    private = cli('key', 'show', '--private', priv)
                    self.same('Rust key read by the CLI: WIF', private.stdout.strip(), self.rust('wif', priv))
                    wif = self.rust('wif', priv)
                    back = cli('key', 'show', wif)
                    self.same('Rust WIF read by the CLI: public key', pem_body(back.stdout), spki)

        # openssl, if there is one
        openssl = shutil.which('openssl')
        if not openssl:
            self.info('openssl command line not installed: skipped')
            return
        version = subprocess.run([openssl, 'version'], capture_output=True, text=True).stdout.strip()
        self.info('openssl command line', version=version)
        ossl = lambda *a, **kw: subprocess.run([openssl] + list(a), capture_output=True, timeout=30, **kw)
        deterministic = None
        for n in range(self.args.key_rounds):
            for kind, curve in (('k1', 'secp256k1'), ('r1', 'prime256v1')):
                pem = os.path.join(d, 'ossl-%s-%d.pem' % (kind, n))
                ossl('genpkey', '-algorithm', 'EC', '-pkeyopt', 'ec_paramgen_curve:' + curve, '-out', pem)
                der = ossl('pkey', '-in', pem, '-outform', 'DER').stdout
                pub = ossl('pkey', '-in', pem, '-pubout', '-outform', 'DER').stdout
                sec1 = ossl('ec', '-in', pem, '-outform', 'DER').stdout
                self.same('openssl %s key: public key' % kind, pub, self.rust('public', pem))
                self.same('openssl %s key: PKCS #8 bytes' % kind, der, self.rust('pkcs8', pem))
                self.same('openssl %s key: SEC1 bytes' % kind, sec1, self.rust('sec1', pem))
                # the SEC1 PEM ("EC PRIVATE KEY") and the DER files too
                sec1_pem = pem + '.sec1'
                ossl('ec', '-in', pem, '-out', sec1_pem)
                self.same('openssl %s key: EC PRIVATE KEY PEM' % kind, pub, self.rust('public', sec1_pem))
                with open(pem + '.der', 'wb') as f:
                    f.write(der)
                self.same('openssl %s key: DER file' % kind, pub, self.rust('public', pem + '.der'))
                # compressed point
                cpem = pem + '.c'
                ossl('ec', '-in', pem, '-conv_form', 'compressed', '-out', cpem)
                cpub = ossl('pkey', '-in', cpem, '-pubout', '-outform', 'DER').stdout
                self.same('openssl %s key, compressed: public key' % kind, cpub, self.rust('public', cpem))

                # openssl signs, Rust verifies
                msg = os.urandom(40 + n)
                msg_file = os.path.join(d, 'msg')
                with open(msg_file, 'wb') as f:
                    f.write(msg)
                sig1 = ossl('dgst', '-sha256', '-sign', pem, msg_file).stdout
                sig2 = ossl('dgst', '-sha256', '-sign', pem, msg_file).stdout
                if deterministic is None:
                    deterministic = sig1 == sig2
                raw = self.der_to_compact(sig1, kind)
                self.same('openssl %s signature verifies in Rust' % kind, 'valid',
                          self.rust('verify', pub.hex(), msg.hex(), raw.hex()))
                # Rust signs, openssl verifies
                rsig = bytes.fromhex(self.rust('sign', 'verify-' + kind, pem, msg.hex()))
                sig_file = os.path.join(d, 'sig')
                with open(sig_file, 'wb') as f:
                    f.write(self.compact_to_der(rsig))
                pub_pem = pem + '.pub'
                ossl('pkey', '-in', pem, '-pubout', '-out', pub_pem)
                v = ossl('dgst', '-sha256', '-verify', pub_pem, '-signature', sig_file, msg_file)
                self.record('Rust %s signature verifies in openssl' % kind, b'Verified OK' in v.stdout,
                            output=(v.stdout + v.stderr).decode(errors='replace').strip())
                again = bytes.fromhex(self.rust('sign', 'verify-' + kind, pem, msg.hex()))
                self.record('Rust %s signature is deterministic' % kind, again == rsig)
                # a Rust key read by openssl
                rpem = os.path.join(d, 'rust-%s-c-%d.pem' % (kind, n))
                if os.path.exists(rpem):
                    opub = ossl('pkey', '-in', rpem, '-pubout', '-outform', 'DER')
                    self.same('Rust %s key read by openssl: public key' % kind, opub.stdout, self.rust('public', rpem))
                    back = ossl('pkey', '-in', rpem, '-outform', 'DER')
                    self.same('Rust %s key read by openssl: PKCS #8 bytes' % kind, back.stdout, self.rust('pkcs8', rpem))
        self.info('openssl signatures are deterministic', deterministic=deterministic)

    def der_to_compact(self, der, kind):
        # SEQUENCE { INTEGER r, INTEGER s }
        assert der[0] == 0x30
        pos = 2 if der[1] < 0x80 else 2 + (der[1] & 0x7f)
        out = []
        for _ in range(2):
            assert der[pos] == 0x02
            n = der[pos + 1]
            out.append(int.from_bytes(der[pos + 2:pos + 2 + n], 'big'))
            pos += 2 + n
        r, s = out
        order = ORDERS['verify-' + kind]
        if s > order // 2:
            s = order - s
        return r.to_bytes(32, 'big') + s.to_bytes(32, 'big')

    def compact_to_der(self, sig):
        def integer(b):
            b = b.lstrip(b'\x00') or b'\x00'
            if b[0] & 0x80:
                b = b'\x00' + b
            return bytes([0x02, len(b)]) + b
        body = integer(sig[:32]) + integer(sig[32:])
        return bytes([0x30, len(body)]) + body

    # ---- transactions ----------------------------------------------------

    def signed(self, node, sender, signer, mutate=None, claim=None):
        '''A transaction of `sender` (setAuthServ to what it already uses) signed by the Rust prover.

        signer: (service, keyfile): the account of the key's checker, and the key.
        mutate(signature, packed) changes the proof. claim overrides the claim.
        The claim names the code that account holds on the node's chain now, by
        the hash of that code (psinode.key_claim).'''
        service, keyfile = signer
        rawData = bytes.fromhex(self.rust('public', keyfile))
        the_claim = claim or psinode.key_claim(node.checkers(), rawData, service)
        trx = Transaction(self.tapos(node), actions=[Action(sender, 'accounts', 'setAuthServ', {'authService': 'auth-sig'})],
                          claims=[the_claim])
        packed = node.pack_transaction(trx)
        signature = bytes.fromhex(self.rust('sign', service, keyfile, packed.hex()))
        valid = self.rust('verify', rawData.hex(), packed.hex(), signature.hex())
        if mutate:
            signature = mutate(signature, packed, service, keyfile)
        return psio.to_pssz(SignedTransaction(packed, [signature])), packed, signature, valid

    def tapos(self, node):
        '''TaPoS that makes every transaction of this run a different transaction.

        Two pushes of the same action in the same second would otherwise be the
        same transaction (the proofs are not part of its id), and the node
        answers the second with the outcome of the first. (4 to 8 seconds after
        the head block's time: 8 is the most a transaction may be signed ahead,
        gofractally/psibase#2512. Five in a row under one head differ; under
        another head the reference block differs.)'''
        self.serial = getattr(self, 'serial', 0) + 1
        return node.get_tapos(timeout=4 + self.serial % 5)

    def push(self, node, packed):
        '''(applied, error text)'''
        with node.post('/push_transaction?wait_for=block', service='transact',
                       headers={'Content-Type': 'application/octet-stream'}, data=packed) as result:
            if result.status_code != 200:
                return (False, 'HTTP %d: %s' % (result.status_code, result.text.strip()[:300]))
            try:
                psinode.push_reply_trace(result)
            except psinode.TransactionError as e:
                return (False, e.trace['error'])
            return (True, None)

    def make_account(self, node, name, spki, verifier=None):
        node.push_action('root', 'accounts', 'newAccount', {'name': name, 'authService': 'auth-any', 'mode': 2})
        spec = {'key': spki, 'seq': 0, 'verifier': verifier}
        actions = [Action(name, 'auth-sig', 'setKeys', {'owner': spec, 'active': spec}),
                   Action(name, 'accounts', 'setAuthServ', {'authService': 'auth-sig'})]
        # The reply of the level block comes when its block is the head, on
        # both nodes, so the next push sees the new account and the key.
        packed = node.pack_signed_transaction(Transaction(self.tapos(node), actions=actions, claims=[]))
        applied, error = self.push(node, packed)
        if not applied:
            raise Exception(error)
        # (Kept from before: two blocks before the next push uses the key.)
        self.wait_blocks(node, 2)

    # ---- scenario: main --------------------------------------------------

    def main(self):
        out = self.out
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        d = os.path.join(self.work, 'nodekeys')
        os.makedirs(d, exist_ok=True)
        cluster = self.cluster('main')
        a = self.node(cluster, 'a')
        print('boot', flush=True)
        a.boot(packages=self.args.packages)
        tap_file = os.path.join(out, 'tap-a.p2pcap')
        tap = self.spawn([self.tool('p2p-tap'), '--socket', a.socketpath, '--out', tap_file,
                          '--seconds', str(self.args.time_limit)], os.path.join(out, 'logs', 'tap-a.log'))
        a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'})

        # ---- the node's keys --------------------------------------------
        print('keys through the node', flush=True)
        producer_keys = []   # (label, key: as the node answers it, named by its type)

        # Keys the node generates; it writes them to its config file.
        #
        # Except, on the Rust node, the key of the kind its vault makes
        # (P-256, claimed under verify-r1, the first verifier allowed for
        # it): since 2026-12-13 that key is the vault's block-signing key
        # (psinode/src/producer.rs, install_native_endpoints, `new_key`;
        # psinode-prover/src/vault.rs: "Never in the config file"). The
        # node answers its claim, lists it and signs with it; there is no
        # config line to read, and its public key is as the vault gives it
        # (not compressed). A key of any other kind still gets its line.
        vault_kinds = ('verify-r1',) if self.args.psinode_rs else ()
        for service in ('verify-k1', 'verify-r1', 'verify-br1'):
            lines_before = self.config_keys(a)
            ok, claims = self.new_key(a, {'service': service})
            if not self.record('node generates a key for %s' % service, ok, error=None if ok else claims):
                continue
            key = claims[0]
            self.keys.append({'service': key['service'], 'rawData': key['rawData'].lower(), 'origin': 'node generated'})
            producer_keys.append(('node-generated ' + service, key))
            lines_after = self.config_keys(a)
            if service in vault_kinds and lines_after == lines_before:
                self.info('node-generated %s key is the key of the node\'s vault: it has no config line, so the two '
                          'config line checks and the compressed-point check are not made for it' % service,
                          claim=key, public_key_bytes=len(bytes.fromhex(key['rawData'])))
                self.same('node-generated %s key (the vault\'s): the claim names the service asked for' % service,
                          key['service'], service)
                self.record('node-generated %s key (the vault\'s) is listed by GET /native/admin/keys' % service,
                            key in self.admin_keys(a))
                ok2, again = self.new_key(a, {'service': service})
                self.record('node-generated %s key (the vault\'s): asked again, the same key and still no config line'
                            % service, ok2 and again == claims and self.config_keys(a) == lines_before,
                            again=again)
                continue
            if not self.record('node-generated %s key: the node wrote one more config line' % service,
                               len(lines_after) == len(lines_before) + 1 and lines_after[:-1] == lines_before,
                               before=len(lines_before), after=len(lines_after)):
                continue
            line = lines_after[-1]
            self.vectors.append({'line': line, 'claim': key, 'origin': 'node generated'})
            self.same('node-generated %s key: Rust reads the config line, same claim' % service,
                      json.dumps(key, separators=(',', ':')), self.rust('key-option', line))
            # Rust writes the same private key bytes back
            keyfile = os.path.join(d, 'node-%s.der' % service)
            with open(keyfile, 'wb') as f:
                f.write(bytes.fromhex(json.loads(line)['rawData']))
            self.same('node-generated %s key: Rust writes the same config line' % service,
                      line, self.rust('claim-key', service, keyfile))
            self.record('node-generated %s key is compressed' % service, len(bytes.fromhex(key['rawData'])) in (56, 59))

        # Keys Rust wrote; the node loads them.
        n = 0
        for kind, service in (('k1', 'verify-k1'), ('r1', 'verify-r1'), ('r1', 'verify-br1')):
            for flags in ([], ['--uncompressed']):
                for form in ('pkcs8', 'sec1'):
                    n += 1
                    name = 'rust-%d' % n
                    priv = os.path.join(d, name + '.pem')
                    spki = self.rust('generate', kind, priv, priv + '.pub', *flags)
                    raw = self.rust(form, priv)
                    ok, claims = self.new_key(a, {'service': service, 'rawData': raw})
                    label = '%s %s %s%s' % (service, form, 'uncompressed' if flags else 'compressed', '')
                    if not self.record('node loads a Rust key (%s)' % label, ok, error=None if ok else claims):
                        continue
                    self.same('Rust key in the node: claim (%s)' % label,
                              json.dumps(claims[0], separators=(',', ':')),
                              json.dumps({'service': service, 'rawData': spki.upper()}, separators=(',', ':')))
                    line = self.config_keys(a)[-1]
                    self.vectors.append({'line': line, 'claim': claims[0], 'origin': 'rust key given as ' + form})
                    self.same('Rust key in the node: config line (%s)' % label, line,
                              self.rust('claim-key', service, priv))
                    self.keys.append({'service': service, 'rawData': spki, 'origin': 'rust generated, ' + label})
                    if form == 'pkcs8':
                        producer_keys.append(('rust-made ' + label, claims[0]))
        listed = self.admin_keys(a)
        self.same('GET /native/admin/keys lists every key',
                  sorted(k['rawData'].lower() for k in listed), sorted(k['rawData'] for k in self.keys))

        # A key that is given twice is not added twice; the wrong service is refused.
        priv = os.path.join(d, 'wrong.pem')
        self.rust('generate', 'k1', priv, priv + '.pub')
        ok, text = self.new_key(a, {'service': 'verify-r1', 'rawData': self.rust('pkcs8', priv)})
        rok, rtext = self.rust('der', self.rust('pkcs8', priv), 'verify-r1', check=False)
        self.record('a K1 key for verify-r1 is refused by both', (not ok) and (not rok), cpp=text, rust=rtext)
        self.same('...with the same text', text, rtext)
        ok, text = self.new_key(a, {'service': 'auth-sig'})
        self.record('a service that is not a verifier is refused by the node', not ok, cpp=text)

        self.key_encodings(a, d)

        # ---- the node signs ---------------------------------------------
        print('the node signs blocks', flush=True)
        a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1})
        used = []
        for label, key in producer_keys:
            last = None
            for _ in range(15):
                try:
                    a.set_producers([{'name': 'a', 'auth': key}], algorithm='cft')
                    last = None
                    break
                except psinode.TransactionError as e:
                    # The previous change has to be irreversible first.
                    last = e
                    time.sleep(1.5)
            if not self.record('producer key: ' + label, last is None, error=str(last)[:300] if last else None):
                continue
            self.wait_blocks(a, self.args.blocks_per_key)
            # What is recorded is the producer's CLAIM: it names the code that
            # checks the key by the hash the chain's node gives for it now
            used.append({'label': label, 'claim': psinode.producer_claim(a.checkers(), key),
                         'head': self.head(a)['blockNum']})

        # ---- Rust signs -------------------------------------------------
        print('Rust signs transactions', flush=True)
        order = lambda service: ORDERS[service]

        def flip(sig, packed, service, keyfile):
            return bytes([sig[0] ^ 1]) + sig[1:]

        def flip_s(sig, packed, service, keyfile):
            return sig[:63] + bytes([sig[63] ^ 1])

        def high_s(sig, packed, service, keyfile):
            s = order(service) - int.from_bytes(sig[32:], 'big')
            return sig[:32] + s.to_bytes(32, 'big')

        def other_data(sig, packed, service, keyfile):
            return bytes.fromhex(self.rust('sign', service, keyfile, (packed + b'x').hex()))

        def truncated(sig, packed, service, keyfile):
            return sig[:63]

        def zero(sig, packed, service, keyfile):
            return bytes(64)

        accounts = []
        cases = [('k1', [], 'verify-k1', None), ('k1', ['--uncompressed'], 'verify-k1', None),
                 ('r1', [], 'verify-r1', None), ('r1', ['--uncompressed'], 'verify-r1', None),
                 ('r1', [], 'verify-br1', 'verify-br1'), ('r1', ['--uncompressed'], 'verify-br1', 'verify-br1')]
        for i, (kind, flags, service, verifier) in enumerate(cases):
            name = 'signer%s%d' % (kind, i)
            priv = os.path.join(d, name + '.pem')
            pub = priv + '.pub'
            spki = bytes.fromhex(self.rust('generate', kind, priv, pub, *flags))
            label = '%s %s%s' % (service, kind, ' uncompressed' if flags else '')
            try:
                if i % 2 == 0 and verifier is None:
                    # through the command line, from the PEM public key Rust wrote
                    a.run_psibase(['create'] + a.node_args() + ['-k', pub, name], capture_output=True)
                    how = 'psibase create -k <PEM written by Rust>'
                else:
                    self.make_account(a, name, spki, verifier)
                    how = 'auth-sig::setKeys'
                self.record('account with a Rust key (%s) via %s' % (label, how), True)
            except Exception as e:
                self.record('account with a Rust key (%s)' % label, False, error=str(e)[:400])
                continue
            accounts.append((name, service, priv, spki, label))

            for round_ in range(self.args.sign_rounds):
                packed, body, sig, valid = self.signed(a, name, (service, priv))
                applied, error = self.push(a, packed)
                self.record('Rust-signed transaction applied (%s)' % label, applied and valid == 'valid',
                            error=error, rust_verify=valid)
            for what, mutate in (('a flipped bit in r', flip), ('a flipped bit in s', flip_s),
                                 ('the high-S twin', high_s), ('a signature over other data', other_data),
                                 ('63 bytes', truncated), ('64 zero bytes', zero)):
                packed, body, sig, valid = self.signed(a, name, (service, priv), mutate)
                applied, error = self.push(a, packed)
                rust = self.rust('verify', spki.hex(), body.hex(), sig.hex())
                self.record('%s is refused by the node and by Rust (%s)' % (what, label),
                            (not applied) and rust != 'valid', cpp=error, rust=rust)
            # The right key in its other encoding: a valid signature, but not the stored claim.
            other = os.path.join(d, name + '.other.pem')
            other_spki = bytes.fromhex(self.rust('convert', priv, other, '--compressed' if flags else '--uncompressed'))
            packed, body, sig, valid = self.signed(a, name, (service, other))
            applied, error = self.push(a, packed)
            self.record('the other encoding of the public key is not the account\'s key (%s)' % label,
                        (not applied) and valid == 'valid', cpp=error)
            # The other verifier of the same curve, when the account did not choose it
            if kind == 'r1':
                wrong = 'verify-r1' if service == 'verify-br1' else 'verify-br1'
                packed, body, sig, valid = self.signed(a, name, (wrong, priv))
                applied, error = self.push(a, packed)
                self.record('a claim naming %s for an account that stored %s is refused' % (wrong, service),
                            not applied, cpp=error)

        self.wait_blocks(a, 3)
        heads = self.head(a)
        self.stop(tap)
        a.shutdown()
        shutil.copyfile(a.logpath, os.path.join(out, 'logs', 'node-a.log'))
        with open(os.path.join(out, 'keys.json'), 'w') as f:
            json.dump({'keys': self.keys, 'producer_keys': used, 'head': heads['blockNum'],
                       'config_vectors': self.vectors}, f, indent=1)
        return a

    def key_encodings(self, a, d):
        '''Unusual and malformed private key encodings: what the node does, what Rust does.'''
        print('key encodings', flush=True)
        base = os.path.join(d, 'enc.pem')
        self.rust('generate', 'k1', base, base + '.pub')
        pkcs8 = bytes.fromhex(self.rust('pkcs8', base))
        sec1 = bytes.fromhex(self.rust('sec1', base))
        other = os.path.join(d, 'enc2.pem')
        self.rust('generate', 'k1', other, other + '.pub')
        other_sec1 = bytes.fromhex(self.rust('sec1', other))

        def tlv(tag, body):
            assert len(body) < 128
            return bytes([tag, len(body)]) + body
        secret = sec1[7:39]
        assert sec1[5:7] == b'\x04\x20'
        k1 = bytes.fromhex('06052b8104000a')
        ecpub = bytes.fromhex('06072a8648ce3d0201')
        point = sec1[-33:]
        other_point = other_sec1[-33:]
        version1 = b'\x02\x01\x01'
        params = tlv(0xa0, k1)
        pub = lambda p: tlv(0xa1, tlv(0x03, b'\x00' + p))
        p8 = lambda inner, alg=None: tlv(0x30, b'\x02\x01\x00' + (alg or tlv(0x30, ecpub + k1)) + tlv(0x04, inner))
        hybrid = None
        unc = bytes.fromhex(self.rust('convert', base, os.path.join(d, 'enc.u.pem'), '--uncompressed'))[-65:]
        hybrid = bytes([6 | (unc[64] & 1)]) + unc[1:]
        cases = [
            ('PKCS #8 without the public key', p8(tlv(0x30, version1 + tlv(0x04, secret)))),
            ('PKCS #8 with the curve repeated inside', p8(tlv(0x30, version1 + tlv(0x04, secret) + params + pub(point)))),
            ('SEC1 without the public key', tlv(0x30, version1 + tlv(0x04, secret) + params)),
            ('SEC1 without the curve', tlv(0x30, version1 + tlv(0x04, secret) + pub(point))),
            ('SEC1 with neither', tlv(0x30, version1 + tlv(0x04, secret))),
            ('SEC1 with the public key of another key', tlv(0x30, version1 + tlv(0x04, secret) + params + pub(other_point))),
            ('PKCS #8 with the public key of another key', p8(tlv(0x30, version1 + tlv(0x04, secret) + pub(other_point)))),
            ('SEC1 with a hybrid point', tlv(0x30, version1 + tlv(0x04, secret) + params + pub(hybrid))),
            ('SEC1 with a 31-byte secret', tlv(0x30, version1 + tlv(0x04, b'\x00' * 0 + secret[1:]) + params)),
            ('SEC1 with a zero secret', tlv(0x30, version1 + tlv(0x04, bytes(32)) + params)),
            ('SEC1 with the group order as secret', tlv(0x30, version1 + tlv(0x04, ORDERS['verify-k1'].to_bytes(32, 'big')) + params)),
            ('PKCS #8 with trailing bytes', pkcs8 + b'\x00'),
            ('truncated PKCS #8', pkcs8[:-1]),
            ('PKCS #8 for another algorithm (RSA oid)', p8(tlv(0x30, version1 + tlv(0x04, secret)), tlv(0x30, bytes.fromhex('06092a864886f70d0101010500')))),
            ('PKCS #8 for another curve (secp384r1)', p8(tlv(0x30, version1 + tlv(0x04, secret)), tlv(0x30, ecpub + bytes.fromhex('06052b81040022')))),
            ('empty', b''),
            ('not DER', b'hello'),
        ]
        for name, der in cases:
            ok, cpp = self.new_key(a, {'service': 'verify-k1', 'rawData': der.hex()})
            rok, rust = self.rust('der', der.hex(), 'verify-k1', check=False)
            cpp_claim = json.dumps(cpp[0], separators=(',', ':')) if ok else None
            agree = (ok == rok) and (not ok or cpp_claim == rust)
            if ok:
                self.keys.append({'service': cpp[0]['service'], 'rawData': cpp[0]['rawData'].lower(), 'origin': 'encoding case: ' + name})
            entry = {'check': 'key encoding: ' + name, 'ok': None, 'agree': agree, 'node_accepts': ok, 'rust_accepts': rok,
                     'node': cpp_claim if ok else cpp, 'rust': rust, 'der': der.hex()}
            self.results.append(entry)
            print('  %s  key encoding: %s: node %s, Rust %s' % ('same' if agree else 'DIFF', name,
                                                                'accepts' if ok else 'refuses (%s)' % cpp[:80],
                                                                'accepts' if rok else 'refuses (%s)' % rust[:80]), flush=True)

    # ---- scenario: WIF on the command line ---------------------------------

    def wif(self):
        print('--key <WIF>', flush=True)
        d = os.path.join(self.work, 'wifkeys')
        os.makedirs(d, exist_ok=True)
        cluster = self.cluster('wif')
        for flags in ([], ['--uncompressed']):
            priv = os.path.join(d, 'w%d.pem' % len(flags))
            spki = self.rust('generate', 'k1', priv, priv + '.pub', *flags)
            wif = self.rust('wif', priv)
            node = self.node(cluster, extra_args=['-k', wif])
            keys = self.admin_keys(node)
            self.same('psinode -k <WIF from Rust>: the claim (%s)' % ('5...' if flags else 'K/L...'),
                      json.dumps(keys, separators=(',', ':')),
                      json.dumps([{'service': 'verify-k1', 'rawData': spki.upper()}], separators=(',', ':')))
            self.same('...and Rust reads the same --key value', json.dumps(keys[0], separators=(',', ':')),
                      self.rust('key-option', wif))
            self.record('...and the node does not write it to its config file', self.config_keys(node) == [])
            node.shutdown()
            shutil.copyfile(node.logpath, os.path.join(self.out, 'logs', 'node-wif%d.log' % len(flags)))

    # ---- scenario: softhsm -------------------------------------------------

    def softhsm(self, chain):
        module = next((m for m in SOFTHSM_MODULES if os.path.exists(m)), None)
        if module is None or shutil.which('softhsm2-util') is None:
            self.info('SoftHSM not installed: the PKCS #11 checks were skipped')
            return
        print('softhsm', flush=True)
        passphrase = 'correct horse'
        cluster = self.cluster('hsm')
        h = self.node(cluster, 'h', softhsm=module, env={'PSIBASE_PASSPHRASE': passphrase}, start=False)
        hsm_env = {'SOFTHSM2_CONF': h.env['SOFTHSM2_CONF']}
        h.start()
        with h.get('/native/admin/keys/devices', service='x-admin') as reply:
            reply.raise_for_status()
            devices = reply.json()
        device = next(dev for dev in devices if dev['name'] == 'psibase')
        uri = device['id']
        self.record('the node lists the token, locked', device['unlocked'] is False, device=device)
        self.same('token URI: node and Rust', uri, self.rust('pkcs11', module, 'tokens', env=hsm_env))

        # Unlock: the node files the PIN in its secrets file. Rust reads it.
        h.unlock_softhsm()
        secrets = os.path.join(h.dir, 'secrets')
        self.record('the node wrote a secrets file', os.path.exists(secrets))
        token_key = self.rust('token-key', uri)
        self.same('secrets file written by the node, read by Rust: the unlock row',
                  self.rust('secrets-get', secrets, passphrase, token_key),
                  self.rust('unlock-row', uri, h.softhsm_pin))
        rok, rtext = self.rust('secrets-get', secrets, 'wrong', token_key, check=False)
        self.record('Rust refuses the secrets file with a wrong passphrase', not rok, rust=rtext)

        # Keys on the token: made by the node (generated, and imported from a key Rust wrote)
        claims = []
        for service in ('verify-k1', 'verify-r1', 'verify-br1'):
            ok, reply = self.new_key(h, {'service': service, 'device': uri})
            if self.record('node generates a %s key on the token' % service, ok, error=None if ok else reply):
                claims.append(reply[0])
        d = os.path.join(self.work, 'hsmkeys')
        os.makedirs(d, exist_ok=True)
        imported = os.path.join(d, 'import.pem')
        ispki = self.rust('generate', 'k1', imported, imported + '.pub', '--uncompressed')
        ok, reply = self.new_key(h, {'service': 'verify-k1', 'device': uri, 'rawData': self.rust('pkcs8', imported)})
        if self.record('node imports a Rust key into the token', ok, error=None if ok else reply):
            self.same('...its claim', reply[0]['rawData'].lower(), ispki)
            claims.append(reply[0])
        self.record('token keys are not written to the config file', self.config_keys(h) == [])
        node_listed = self.admin_keys(h)
        h.shutdown()

        # Rust opens the token: the same keys, the same claims (the default verifier of each)
        listing = self.rust('pkcs11', module, 'keys', uri, h.softhsm_pin, env=hsm_env).splitlines()
        rust_keys = sorted(json.loads(l)['rawData'] for l in listing if l.startswith('{'))
        self.same('keys on the token: node and Rust', sorted(c['rawData'] for c in claims), rust_keys)
        self.info('token keys', node=node_listed, rust=listing)

        # Rust signs with each token key; a signature must verify (Rust's own check here;
        # the C++ check is the transaction below).
        for c in claims:
            data = os.urandom(50)
            sig = self.rust('pkcs11', module, 'sign', uri, h.softhsm_pin, c['rawData'], data.hex(), env=hsm_env)
            self.same('token signature (key made by the node) verifies', 'valid',
                      self.rust('verify', c['rawData'], data.hex(), sig))

        # Rust makes keys on the token; the node finds them after a restart, having
        # unlocked the token from its secrets file.
        rust_made = []
        for service in ('verify-k1', 'verify-r1'):
            claim = json.loads(self.rust('pkcs11', module, 'generate', uri, h.softhsm_pin, service, env=hsm_env))
            rust_made.append(claim)
        extra = os.path.join(d, 'import2.pem')
        espki = self.rust('generate', 'r1', extra, extra + '.pub')
        claim = json.loads(self.rust('pkcs11', module, 'import', uri, h.softhsm_pin, 'verify-r1', extra, env=hsm_env))
        self.same('Rust imports a key into the token: claim', claim['rawData'].lower(), espki)
        rust_made.append(claim)
        h.start()
        with h.get('/native/admin/keys/devices', service='x-admin') as reply:
            device = next(dev for dev in reply.json() if dev['name'] == 'psibase')
        self.record('the node unlocks the token from its secrets file on restart', device['unlocked'] is True)
        after = self.admin_keys(h)
        self.same('keys on the token after Rust added three: node and Rust',
                  sorted(k['rawData'] for k in after),
                  sorted([c['rawData'] for c in claims] + [c['rawData'] for c in rust_made]))
        h.shutdown()

        # A secrets file written by Rust: the node reads it and unlocks the token.
        os.remove(secrets)
        self.rust('secrets-put', secrets, passphrase, token_key, self.rust('unlock-row', uri, h.softhsm_pin))
        h.start()
        with h.get('/native/admin/keys/devices', service='x-admin') as reply:
            device = next(dev for dev in reply.json() if dev['name'] == 'psibase')
        self.record('secrets file written by Rust: the node unlocks the token with it', device['unlocked'] is True)
        self.same('...and lists the same keys', sorted(k['rawData'] for k in self.admin_keys(h)),
                  sorted(k['rawData'] for k in after))
        # Lock: the node removes the row. Rust reads the file the node rewrote.
        with h.post('/native/admin/keys/lock', service='x-admin', json={'device': uri}) as reply:
            self.record('lock', reply.status_code == 200, text=reply.text)
        self.same('after lock, the row is gone from the file the node rewrote', 'absent',
                  self.rust('secrets-get', secrets, passphrase, token_key))
        h.shutdown()
        shutil.copyfile(h.logpath, os.path.join(self.out, 'logs', 'node-h.log'))

        # A transaction signed on the token through Rust, applied by a C++ node.
        if chain is not None:
            chain.start()
            for i, c in enumerate(claims[:3] + rust_made[:2]):
                name = 'hsmtoken%d' % i
                spki = bytes.fromhex(c['rawData'])
                service = c['service']
                try:
                    self.make_account(chain, name, spki, service if service == 'verify-br1' else None)
                except Exception as e:
                    self.record('account with a token key', False, error=str(e)[:300])
                    continue
                for bad in (False, True):
                    trx = Transaction(self.tapos(chain), actions=[Action(name, 'accounts', 'setAuthServ', {'authService': 'auth-sig'})],
                                      claims=[psinode.key_claim(chain.checkers(), spki, service)])
                    packed = chain.pack_transaction(trx)
                    sig = bytes.fromhex(self.rust('pkcs11', module, 'sign', uri, h.softhsm_pin, c['rawData'], packed.hex(), env=hsm_env))
                    if bad:
                        sig = bytes([sig[0] ^ 1]) + sig[1:]
                    applied, error = self.push(chain, psio.to_pssz(SignedTransaction(packed, [sig])))
                    if bad:
                        self.record('token-signed transaction with a flipped bit is refused (%s)' % service, not applied, cpp=error)
                    else:
                        self.record('transaction signed on the token through Rust is applied (%s)' % service, applied, error=error)
            chain.shutdown()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True, help='the C++ build tree (psinode, rust/release/psibase, share/)')
    parser.add_argument('--out', required=True, help='directory for the results')
    parser.add_argument('--psinode-rs', help='run the check with this Rust node instead of the C++ psinode of --build')
    parser.add_argument('--work', help='directory for node databases (default: a new /tmp/psinode-rs-prover-*)')
    parser.add_argument('--keep', action='store_true', help='keep the work directory')
    parser.add_argument('--tools', default=os.path.join(REPO, 'rust', 'node', 'target', 'debug'),
                        help='where prover-tool and p2p-tap are')
    parser.add_argument('--packages', nargs='*', default=['Minimal', 'Explorer', 'AuthSig'])
    parser.add_argument('--scenario', default='keys,main,wif,softhsm')
    parser.add_argument('--key-rounds', type=int, default=4)
    parser.add_argument('--sign-rounds', type=int, default=5)
    parser.add_argument('--blocks-per-key', type=int, default=6)
    parser.add_argument('--time-limit', type=int, default=840, help='seconds before everything is stopped')
    parser.add_argument('--aot-cache', default='/tmp/psinode-rs-prover-cache/native-aot',
                        help='compiled-service cache shared by the nodes of every run')
    args = parser.parse_args()

    if args.work is None:
        args.work = tempfile.mkdtemp(prefix='psinode-rs-prover-', dir='/tmp')
    args.work = os.path.realpath(args.work)
    os.makedirs(args.aot_cache, exist_ok=True)
    os.environ['PSIBASE_NATIVE_AOT_CACHE'] = args.aot_cache
    check = Check(args)

    def bail(signum, frame):
        raise SystemExit('stopped by signal %d' % signum)
    for s in (signal.SIGALRM, signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(s, bail)
    signal.alarm(args.time_limit)

    status = 0
    scenarios = args.scenario.split(',')
    try:
        os.makedirs(os.path.join(check.out, 'logs'), exist_ok=True)
        chain = None
        if 'keys' in scenarios:
            check.key_files()
        if 'main' in scenarios:
            chain = check.main()
        if 'wif' in scenarios:
            check.wif()
        if 'softhsm' in scenarios:
            check.softhsm(chain)
    except BaseException as e:
        status = 1
        print('check failed: %r' % (e,), flush=True)
        import traceback
        traceback.print_exc()
        for cluster in check.clusters:
            for name, node in cluster.nodes.items():
                if os.path.exists(node.logpath):
                    shutil.copyfile(node.logpath, os.path.join(check.out, 'logs', 'failed-%s.log' % name))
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
        passed = [r for r in check.results if r['ok'] is True]
        notes = [r for r in check.results if r['ok'] is None]
        version = subprocess.run([check.psinode, '--version'], capture_output=True, text=True, timeout=30)
        with open(os.path.join(check.out, 'prover-check.json'), 'w') as f:
            json.dump({'build': check.build, 'psinode_version': (version.stdout + version.stderr).strip(),
                       'ran_at': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
                       'scenarios': scenarios, 'passed': len(passed), 'failed': len(failed),
                       'results': check.results}, f, indent=1, default=str)
        print('%d checks passed, %d failed, %d notes' % (len(passed), len(failed), len(notes)), flush=True)
        if failed:
            status = 1
        if not args.keep and status == 0:
            shutil.rmtree(args.work, ignore_errors=True)
        else:
            print('work directory kept: %s' % args.work, flush=True)
    sys.exit(status)


if __name__ == '__main__':
    main()
