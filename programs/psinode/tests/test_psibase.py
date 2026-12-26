#!/usr/bin/python

from psinode import Cluster, PrivateKey, verifier_for_key_type
from predicates import *
from services import *
import testutil
import time
import base64
import shutil
import json
import zipfile
import tempfile
import requests
import hashlib
import unittest
import os
from io import TextIOWrapper
import subprocess

class TestPackage:
    def __init__(self, name, version, scope=None, accounts=None, depends=None, description=None):
        if scope is None:
            scope = "network"
        if accounts is None:
            accounts = []
        if depends is None:
            depends = []
        if description is None:
            description = "Test package"
        self.name = name
        self.version = version
        self.scope = scope
        self.description = description
        self.accounts = accounts
        self._depends = depends
        self.files = dict()
    def depends(self, name, version='*'):
        self._depends.append({'name': name, 'version': version})
        return self
    def service(self, name, wasm=None, flags=[], server=None, data=[]):
        if wasm is not None:
            self.add_file('service/' + name + '.wasm', wasm)
            if len(flags) != 0 or server is not None:
                self.add_file('service/' + name + '.json', json.dumps({'flags': flags, 'server': server}))
        def make_data(filename):
            if not filename.startswith('/'):
                filename = '/' + filename
            return 'data/' + name + filename
        if isinstance(data, dict):
            for (filename, contents) in data.items():
                self.add_file(make_data(filename), contents)
        else:
            for d in data:
                if isinstance(d, str):
                    self.add_file(make_data(d))
                else:
                    self.add_file(make_data(d[0]), d[1])
        if name not in self.accounts:
            self.accounts.append(name)
        return self
    def add_file(self, name, contents=None):
        if contents is None:
            contents = "contents for " + name
        self.files[name] = contents
    def filename(self):
        return self.name + '-' + self.version + '.psi'
    def write(self, directory):
        filename = self.filename()
        package_filename = os.path.join(directory, filename)
        meta = {'name': self.name, 'version': self.version, 'scope': self.scope, 'description': self.description, 'depends': self._depends, 'accounts': self.accounts, 'services': [], 'exports': [{'name': a, 'service': a} for a in self.accounts]}
        with zipfile.ZipFile(package_filename, 'w', zipfile.ZIP_DEFLATED) as archive:
            with archive.open('meta.json', 'w') as file:
                json.dump(meta, TextIOWrapper(file, encoding='utf-8'))
            for (name, contents) in self.files.items():
                with archive.open(name, 'w') as file:
                    if isinstance(contents, str):
                        with TextIOWrapper(file, encoding='utf-8') as wrapper:
                            wrapper.write(contents)
                    else:
                        file.write(contents)

        return testutil.index_entry(meta, package_filename, filename)

def make_package_repository(directory, packages):
    index = []
    for package in packages:
        index.append(package.write(directory))
    with open(os.path.join(directory, 'index.json'), 'w') as file:
        file.write(json.dumps(index))

def built_package(filename):
    '''A package file of the build the command line under test belongs to'''
    for tool in ('psibase', testutil.args.psinode):
        path = shutil.which(tool)
        directory = os.path.dirname(os.path.realpath(path)) if path else None
        while directory and directory != os.path.dirname(directory):
            candidate = os.path.join(directory, 'share', 'psibase', 'packages', filename)
            if os.path.exists(candidate):
                return candidate
            directory = os.path.dirname(directory)
    raise FileNotFoundError(filename)

def make_wasm(name=''):
    '''Returns a wasm module with a function called name. This is used to produce
    distinct valid wasm modules. It is a service in the forms of
    doc/consensus/host-api.json: start: (i64) -> (), and
    called: (i64, i64, i64, i32, i32) -> (), which sets a return value.'''
    encoded = name.encode()
    return (bytes.fromhex('0061736d0100000001120360027f7f0060017e0060057e7e7e7f7f0002110103656e760973657452657476616c00000303020102050301000107') +
            bytes([21 + len(encoded)]) +
            bytes.fromhex('0305737461727400010663616c6c65640002') +
            bytes([len(encoded)]) + encoded +
            bytes.fromhex('00010a0d0202000b08004100410410000b0b07010041000b0101'))

class Foo:
    def __init__(self):
        self.foo10 = TestPackage('foo', '1.0.0', description='The original foo').depends('Sites').service('foo', data={'file1.txt': 'original', 'file2.txt': 'deleted'})
        self.foo11 = TestPackage('foo', '1.1.0', description='Minor version update').depends('Sites').service('foo', data={'file1.txt': 'updated', 'file3.txt': 'added'})
        self.foo20 = TestPackage('foo', '2.0.0', description='Major version update').depends('Sites').service('foo', data={'file1.txt': 'version 2'})

        self.original_wasm = make_wasm('original')
        self.updated_wasm = make_wasm('updated')
        self.deleted_wasm = make_wasm('deleted')
        self.added_wasm = make_wasm('added')

        self.foo10.service('bar1', wasm=self.original_wasm, flags=['isPrivileged'])
        self.foo10.service('bar2', wasm=self.deleted_wasm, flags=['isPrivileged'], server='bar1')
        self.foo11.service('bar1', wasm=self.updated_wasm)
        self.foo11.service('bar2', data={'file4.txt': 'cancel server'})
        self.foo11.service('bar3', wasm=self.added_wasm)

class XFoo:
    def __init__(self):
        self.wasm = make_wasm("x-foo")
        self.foo10 = TestPackage('XFoo', '1.0.0', scope='local', description='The original foo').depends('XSites').service('x-foo', wasm=self.wasm, data={'file1.txt': 'original', 'file2.txt': 'deleted'})
        self.foo11 = TestPackage('XFoo', '1.1.0', scope='local', description='Minor version update').depends('XSites').service('x-foo', wasm=self.wasm, data={'file1.txt': 'updated', 'file3.txt': 'added'})
        self.foo20 = TestPackage('XFoo', '2.0.0', scope='local', description='Major version update').depends('XSites').service('x-foo', wasm=self.wasm, data={'file1.txt': 'version 2'})

        self.original_wasm = make_wasm('original')
        self.updated_wasm = make_wasm('updated')
        self.added_wasm = make_wasm('added')

        self.foo10.service('x-bar1', wasm=self.original_wasm)
        self.foo11.service('x-bar1', wasm=self.updated_wasm)
        self.foo11.service('x-bar2', wasm=self.added_wasm)

def brotli_stored(data):
    '''A Brotli stream of `data` (1 to 65536 bytes) as one uncompressed
    meta-block: a site's files are kept compressed, and python has no
    Brotli module of its own.'''
    assert 0 < len(data) <= 65536
    return (((len(data) - 1) << 4) | (1 << 20)).to_bytes(3, 'little') + data + b'\x03'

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

def copy_with_one_changed(source, directory, name, member, contents):
    '''Copies the package directory `source` to `directory` with one
    package's file made again: `member` of its archive holds `contents`,
    every other entry is as it was, and the index states the new file's
    handle (and SHA-256) at the version it had. Returns (version, old
    handle, new handle, the new file's path), the handles as the index
    writes them.'''
    with open(os.path.join(source, 'index.json')) as file:
        index = json.load(file)
    result = None
    for entry in index:
        src = os.path.join(source, entry['file'])
        dst = os.path.join(directory, entry['file'])
        if entry['name'] != name:
            with open(src, 'rb') as i, open(dst, 'wb') as o:
                o.write(i.read())
            continue
        replaced = False
        with zipfile.ZipFile(src) as old, zipfile.ZipFile(dst, 'w') as new:
            for info in old.infolist():
                data = old.read(info)
                if info.filename == member:
                    data = contents
                    replaced = True
                new.writestr(info, data, compress_type=info.compress_type)
        if not replaced:
            raise RuntimeError('%s has no %s' % (entry['file'], member))
        was = entry['ipfs']
        entry.update(testutil.index_entry({}, dst, entry['file']))
        result = (entry['version'], was, entry['ipfs'], dst)
    if result is None:
        raise RuntimeError('the index has no %s' % name)
    with open(os.path.join(directory, 'index.json'), 'w') as file:
        json.dump(index, file)
    return result

# test_staged_install: a package in the dependencies of none of the packages
# the test boots (Minimal, Explorer, AuthSig), and its service's account.
STAGED_PACKAGE = 'Base64'
STAGED_ACCOUNT = 'base64'

class TestPsibase(unittest.TestCase):
    @testutil.psinode_test
    def test_push(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        def make_input(account):
            return json.dumps(
                [{"sender":"root",
                  "service":"accounts",
                  "method":"newAccount",
                  "data":{"name":account,"authService":"auth-any","mode":2}}])
        a.run_psibase(['push'] + a.node_args(), input=make_input('bbbbb12345'), text=True)
        a.run_psibase(['push', '-'] + a.node_args(), input=make_input('ccccc12345'), text=True)
        with tempfile.NamedTemporaryFile(mode='w+', encoding='utf-8') as f:
            f.write(make_input('ddddd12345'))
            f.flush()
            a.run_psibase(['push', f.name] + a.node_args())

        a.wait(new_block())
        for account in ['bbbbb12345', 'ccccc12345', 'ddddd12345']:
            res = a.graphql('accounts', 'query { getAccount(accountName: "%s") { authService } }' % account)
            self.assertEqual(res['getAccount']['authService'], 'auth-any')

    @testutil.psinode_test
    def test_install(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.run_psibase(['install', '-y'] + a.node_args() + ['Tokens', 'TestUsers'])
        a.wait(new_block())
        # The ledger answers (no token has been created), and TestUsers made its accounts
        self.assertEqual(a.graphql('tokens', '''query { token(tokenId: 1) { id precision } }'''), {'token': None})
        for account in ['alice', 'bob']:
            res = a.graphql('accounts', 'query { getAccount(accountName: "%s") { authService } }' % account)
            self.assertEqual(res['getAccount']['authService'], 'auth-any')
        # Installing packages that are already installed should do nothing
        a.run_psibase(['install', '-y'] + a.node_args() + ['Tokens', 'TestUsers'])

    @testutil.psinode_test
    def test_install_upgrade(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        foo = Foo()

        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [foo.foo10])
            a.run_psibase(['install', '-y'] + a.node_args() + ['foo', '--package-source', dir])
            a.wait(new_block())
            self.assertResponse(a.get('/file1.txt', 'foo'), 'original')
            self.assertResponse(a.get('/file2.txt', 'foo'), 'deleted')
            make_package_repository(dir, [foo.foo10, foo.foo11])
            a.run_psibase(['install', '-y'] + a.node_args() + ['foo', '--package-source', dir])
            a.wait(new_block())
            self.assertResponse(a.get('/file1.txt', 'foo'), 'updated')
            self.assertEqual(a.get('/file2.txt', 'foo').status_code, 404)
            self.assertResponse(a.get('/file3.txt', 'foo'), 'added')
            self.assertResponse(a.get('/file4.txt', 'bar2'), 'cancel server')

    def do_test_upgrade(self, cluster, command, v2=False):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        foo = Foo()

        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [foo.foo10])
            a.run_psibase(['install', '-y'] + a.node_args() + ['foo', '--package-source', dir])
            a.wait(new_block())
            self.assertResponse(a.get('/file1.txt', 'foo'), 'original')
            self.assertResponse(a.get('/file2.txt', 'foo'), 'deleted')
            make_package_repository(dir, [foo.foo10, foo.foo11, foo.foo20])
            a.run_psibase(command + ['-y'] + a.node_args() + ['foo', '--package-source', dir])
            a.wait(new_block())
            if v2:
                self.assertResponse(a.get('/file1.txt', 'foo'), 'version 2')
            else:
                self.assertResponse(a.get('/file1.txt', 'foo'), 'updated')
                self.assertEqual(a.get('/file2.txt', 'foo').status_code, 404)
                self.assertResponse(a.get('/file3.txt', 'foo'), 'added')
                self.assertResponse(a.get('/file4.txt', 'bar2'), 'cancel server')

    @testutil.psinode_test
    def test_upgrade_changed_file(self, cluster):
        '''THE FAULT THIS HOLDS OFF: every build makes its packages at one
        version, and a command line that compares versions only says
        "nothing to do" for a package whose file changed
        (gofractally/psibase#2556); or it takes more than the one that
        changed; or it takes it again on every run, because what it
        records is not the handle of the file it installed; or what it
        records is not the file's IPFS handle (a plain SHA-256, say), so
        that the record names nothing the Files app or an index names.'''
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])
        a.wait(new_block())

        def recorded():
            # (A query writes the handle's 36 bytes in hex.)
            edges = a.graphql('packages', 'query { installed(first: 500) { edges { node { name version handle } } } }')['installed']['edges']
            return {e['node']['name']: bytes.fromhex(e['node']['handle']) for e in edges}
        def psibase(command, source, *options):
            return a.run_psibase(command + list(options) + a.node_args() + ['--package-source', source], stdout=subprocess.PIPE, encoding='utf-8').stdout
        def upgrade(source):
            # (What the command will do and what it did are said on stderr.)
            said = a.run_psibase(['upgrade', '-y'] + a.node_args() + ['--package-source', source], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding='utf-8').stdout
            return said, [line.strip() for line in said.splitlines() if line.startswith('  ')]
        def site_page():
            return a.get('/', 'explorer', headers={'Accept': 'text/html', 'Accept-Encoding': 'br'}, stream=True)

        built = build_package_dir(a)
        with open(os.path.join(built, 'index.json')) as file:
            stated = {e['name']: testutil.handle_bytes(e['ipfs']) for e in json.load(file)}

        # The chain as it was booted records, for each package, the handle
        # the directory it was booted from states: nothing has changed.
        before = recorded()
        self.assertIn('Explorer', before)
        self.assertGreater(len(before), 3)
        self.assertEqual(before, {name: stated[name] for name in before})
        self.assertEqual(psibase(['list'], built, '--updates'), '')

        page = b'<!doctype html><title>changed at the same version</title>'
        with tempfile.TemporaryDirectory() as dir:
            # One package's file differs at the version installed (one
            # file of its site), beside the others as they were.
            (version, old, new, new_file) = copy_with_one_changed(built, dir, 'Explorer', 'site/explorer/index.html.br', brotli_stored(page))
            (old, new) = (testutil.handle_bytes(old), testutil.handle_bytes(new))
            self.assertEqual(old, before['Explorer'])
            self.assertNotEqual(new, before['Explorer'])
            # The new file is one chunk (at most 1 MiB), and the handle of
            # such a file is the content id of a raw leaf: 01 55 12 20 and
            # the SHA-256 of its bytes. Checked here without the command
            # line, which is what records it below.
            with open(new_file, 'rb') as file:
                new_bytes = file.read()
            self.assertLessEqual(len(new_bytes), 1048576)
            self.assertEqual(new, bytes([1, 0x55, 0x12, 0x20]) + hashlib.sha256(new_bytes).digest())
            served = site_page()
            self.assertEqual(served.status_code, 200)
            self.assertNotEqual(served.raw.read(decode_content=False), brotli_stored(page))

            # Exactly that package is listed, as changed
            self.assertEqual(psibase(['list'], dir, '--updates'), 'Explorer %s (changed)\n' % version)

            # Exactly that package is replaced: its record is the handle
            # of the new file, every other record is as it was, and its
            # site serves the file that changed.
            (first, changes) = upgrade(dir)
            self.assertEqual(changes, ['Reinstall Explorer %s' % version], first)
            a.wait(new_block())
            after = recorded()
            self.assertEqual(after, dict(before, Explorer=new), first)
            served = site_page()
            self.assertEqual(served.status_code, 200)
            self.assertEqual(served.raw.read(decode_content=False), brotli_stored(page))
            self.assertEqual(psibase(['list'], dir, '--updates'), '')

            # A second upgrade has nothing to do, and says so: the records stay
            (second, changes) = upgrade(dir)
            self.assertEqual(changes, [], second)
            self.assertIn('Nothing to install.', second)
            a.wait(new_block())
            self.assertEqual(recorded(), after, second)
            self.assertEqual(psibase(['list'], dir, '--updates'), '')

    @testutil.psinode_test
    def test_upgrade(self, cluster):
        self.do_test_upgrade(cluster, ["upgrade", "foo"])

    @testutil.psinode_test
    def test_upgrade_all(self, cluster):
        self.do_test_upgrade(cluster, ["upgrade"])

    @testutil.psinode_test
    def test_upgrade_latest(self, cluster):
        self.do_test_upgrade(cluster, ["upgrade", "--latest"], True)

    @testutil.psinode_test
    def test_info(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        info = a.run_psibase(['info', 'Explorer'] + a.node_args(), stdout=subprocess.PIPE, encoding='utf-8').stdout
        self.assertIn('status: not installed', info)
        self.assertIn('Explorer', info)

        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        foo = Foo()

        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [foo.foo10, foo.foo11, foo.foo20])
            def get_info(package):
                return a.run_psibase(['info'] + a.node_args() + [package, '--package-source', dir], stdout=subprocess.PIPE, encoding='utf-8').stdout
            info = get_info('foo')
            self.assertIn('status: not installed', info)
            self.assertIn('description: Major version update', info)
            self.assertIn('name: foo-2.0.0', info)

            a.run_psibase(['install', '-y'] + a.node_args() + ['foo-1.0', '--package-source', dir])
            a.wait(new_block())

            for name in ['foo', 'foo-1', 'foo-1.0', 'foo-1.0.0']:
                info = get_info('foo')
                self.assertIn('status: upgrade to 2.0.0 available', info)
                self.assertIn('description: The original foo', info)
                self.assertIn('name: foo-1.0.0', info)
            for name in ["foo-2", "foo-2.0", "foo-2.0.0"]:
                info = get_info(name)
                self.assertIn('status: version 1.0.0 installed', info)
                self.assertIn('description: Major version update', info)
                self.assertIn('name: foo-2.0.0', info)

            a.run_psibase(['install', '-y'] + a.node_args() + ['foo-2.0', '--package-source', dir])
            a.wait(new_block())

            info = get_info('foo')
            self.assertIn('status: installed', info)
            self.assertIn('description: Major version update', info)
            self.assertIn('name: foo-2.0.0', info)
            info = get_info('foo-1.0')
            self.assertIn('status: version 2.0.0 installed', info)
            self.assertIn('description: The original foo', info)
            self.assertIn('name: foo-1.0.0', info)

    @testutil.psinode_test
    def test_list(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        # A non-existent account should be an error
        for source in ['neminis', 'http://neminis.aaaaaaa123/']:
            status = a.run_psibase(['list', '--package-source', source] + a.node_args(), encoding='utf-8', stderr=subprocess.PIPE, stdout=subprocess.DEVNULL, check=False)
            self.assertNotEqual(status.returncode, 0)
            self.assertIn("account 'neminis' does not exist", status.stderr)

        # An existing account is okay even if it wasn't intended as a package repo
        for source in ['transact', 'http://transact.aaaaaaa123']:
            l = a.run_psibase(['list', '--available', '--package-source', 'transact'] + a.node_args(), stdout=subprocess.PIPE, encoding='utf-8').stdout
            self.assertEqual(l, "")

        foo = Foo()

        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [foo.foo10, foo.foo11, foo.foo20])
            def get_list(*options):
                return a.run_psibase(['list', '--package-source', dir] + list(options) + a.node_args(), stdout=subprocess.PIPE, encoding='utf-8').stdout
            for args in [(), ('--all',), ('--all', '--installed'), ('--installed', '--available', '--updates')]:
                l = get_list(*args)
                self.assertIn('Minimal', l)
                self.assertIn('Explorer', l)
                self.assertIn('Sites', l)
                self.assertIn('foo 2.0.0', l)

            l = get_list('--installed')
            self.assertIn('Explorer', l)
            self.assertNotIn('foo', l)

            l = get_list('--available')
            self.assertNotIn('Explorer', l)
            self.assertIn('foo 2.0.0', l)

            l = get_list('--updates')
            self.assertEqual(l, "")

            a.run_psibase(['install', '-y'] + a.node_args() + ['foo-1.0', '--package-source', dir])
            a.wait(new_block())

            l = get_list('--installed')
            self.assertIn('Explorer', l)
            self.assertIn('foo 1.0.0', l)

            l = get_list('--available')
            self.assertEqual(l, "")

            l = get_list('--updates')
            self.assertIn('foo 1.0.0->2.0.0', l)

            a.run_psibase(['install', '-y'] + a.node_args() + ['foo-2.0', '--package-source', dir])
            a.wait(new_block())

            l = get_list('--updates')
            self.assertEqual(l, "")

    @testutil.psinode_test
    def test_search(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]

        foo = Foo()

        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [foo.foo10, foo.foo11, foo.foo20])
            def search(*options):
                return a.run_psibase(['search', '--package-source', dir] + list(options) + a.node_args(), stdout=subprocess.PIPE, text=True).stdout

            def check_repo():
                self.assertEqual(search('foo'), 'foo 2.0.0\n')
                self.assertEqual(search('The original'), 'foo 1.0.0\n')
                self.assertEqual(search('Min.*up'), 'foo 1.1.0\n')
                self.assertEqual(search('bar'), '')
                self.assertEqual(search('foo', 'original'), 'foo 1.0.0\n')
            check_repo()
            a.boot(packages=['Minimal', 'Explorer', 'Sites'])
            check_repo()
            self.assertIn('Transact ', search('^transact$'))

    @testutil.psinode_test
    def test_local_install(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]

        foo = XFoo()

        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [foo.foo10])
            a.run_psibase(['install', '--local', '-y'] + a.node_args() + ['XFoo', '--package-source', dir])
            self.assertResponse(a.get('/file1.txt', 'x-foo'), 'original')
            self.assertResponse(a.get('/file2.txt', 'x-foo'), 'deleted')
            make_package_repository(dir, [foo.foo10, foo.foo11])
            a.run_psibase(['install', '--local', '-y'] + a.node_args() + ['XFoo', '--package-source', dir])
            self.assertResponse(a.get('/file1.txt', 'x-foo'), 'updated')
            self.assertEqual(a.get('/file2.txt', 'x-foo').status_code, 404)
            self.assertResponse(a.get('/file3.txt', 'x-foo'), 'added')

    @testutil.psinode_test
    def test_local_install_with_server(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.run_psibase(['install', '--local', '-y'] + a.node_args() + ['XWithServer', '--package-source', testutil.test_packages()])
        # Should use the registered server, not the service
        with a.get('/id', service='x-server') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), "x-r-server")
        # If no server is registered, requests should return 404
        with a.get('/id', service='x-r-server') as reply:
            self.assertEqual(reply.status_code, 404)

    @testutil.psinode_test
    def test_configure_sources(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        foo10 = TestPackage('foo', '1.0.0').depends('Sites').service('foo', data={'file1.txt': 'data'})
        xfoo10 = TestPackage('xfoo', '1.0.0', scope='local').service('x-foo', data={'file2.txt', 'data2'})
        with tempfile.TemporaryDirectory() as dir:
            path1 = os.path.join(dir, foo10.write(dir)["file"])
            path2 = os.path.join(dir, xfoo10.write(dir)["file"])
            a.run_psibase(["publish", "-S", "root"] + a.node_args() + [path1, path2])
            a.push_action("root", "packages", "setSources", {"sources": [{"account":"root"}]})
            a.wait(new_block())
            available = a.run_psibase(['list', '--available'] + a.node_args(), stdout=subprocess.PIPE, encoding='utf-8').stdout
            print("list --available")
            print(available)
            # Local packages should not be included
            self.assertNotIn('xfoo', available)
            local = a.run_psibase(['list', '--local', '--available'] + a.node_args(), stdout=subprocess.PIPE, encoding='utf-8').stdout
            print("list --local --available")
            print(local)
            self.assertIn('xfoo', local)
            a.run_psibase(['install', '-y'] + a.node_args() + ['foo'])
            a.wait(new_block())
            self.assertResponse(a.get('/file1.txt', 'foo'), 'data')

    @testutil.psinode_test
    def test_sign(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])

        key = PrivateKey()
        print(key.pkcs8())
        key_file = os.path.join(a.dir, 'key')
        pubkey_file = os.path.join(a.dir, 'key.pub')
        with open(key_file, 'w') as f:
            f.write(key.pkcs8())
        with open(pubkey_file, 'w') as f:
            f.write(key.spki())
        res = a.run_psibase(['create', 'alice', '-k', pubkey_file] + a.node_args())
        print(res)
        a.wait(new_block())
        a.run_psibase(['modify', 'alice', '-i', '--sign', key_file] + a.node_args())

    @testutil.psinode_test
    def test_sign_wif(self, cluster):
        '''Private keys in WIF on the command line, in both forms of the public key'''
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        def psibase_output(args):
            return a.run_psibase(args, stdout=subprocess.PIPE, encoding='utf-8').stdout

        # A key as the command line makes it: a file holding K... or L...
        # -k takes the file for its public key; -s signs with the file or the string.
        alice_file = os.path.join(a.dir, 'alice.key')
        a.run_psibase(['key', 'generate', '-o', alice_file])
        self.assertEqual(os.stat(alice_file).st_mode & 0o777, 0o600)
        with open(alice_file) as f:
            alice_wif = f.read().strip()
        self.assertRegex(alice_wif, '^[KL][1-9A-HJ-NP-Za-km-z]{51}$')
        alice = PrivateKey(alice_wif)
        self.assertEqual(psibase_output(['key', 'show', alice_file]), alice.spki())
        self.assertEqual(psibase_output(['key', 'show', '--private', alice_file]).strip(), alice_wif)
        a.run_psibase(['create', 'alice', '-k', alice_file] + a.node_args())
        a.run_psibase(['create', 'alice2', '-k', alice_file] + a.node_args())
        a.wait(new_block())
        a.run_psibase(['modify', 'alice', '-i', '--sign', alice_wif] + a.node_args())
        # The PEM form of the same key signs for the same public key
        alice_pem = os.path.join(a.dir, 'alice.pem')
        with open(alice_pem, 'w') as f:
            f.write(psibase_output(['key', 'show', '--private', '--pem', alice_file]))
        a.run_psibase(['modify', 'alice2', '-i', '--sign', alice_pem] + a.node_args())

        # An account whose stored key is the uncompressed point, as a public
        # key file written by OpenSSL has it. The chain compares the claim
        # with the stored key byte for byte, so the K.../L... string of the
        # same key does not sign for it and the 5... string does.
        bob = PrivateKey()
        bob_pub = os.path.join(a.dir, 'bob.pub')
        with open(bob_pub, 'w') as f:
            f.write(bob.spki())
        a.run_psibase(['create', 'bob', '-k', bob_pub] + a.node_args())
        a.wait(new_block())
        refused = a.run_psibase(['modify', 'bob', '-i', '--sign', bob.wif(compressed=True)] + a.node_args(), check=False)
        self.assertNotEqual(refused.returncode, 0)
        self.assertTrue(bob.wif().startswith('5'))
        a.run_psibase(['modify', 'bob', '-i', '--sign', bob.wif()] + a.node_args())

        # The other way around: created from the 5... string, signed with
        # the PEM file that holds the uncompressed point
        carol = PrivateKey()
        carol_wif = os.path.join(a.dir, 'carol.key')
        carol_pem = os.path.join(a.dir, 'carol.pem')
        with open(carol_wif, 'w') as f:
            f.write(carol.wif() + '\n')
        with open(carol_pem, 'w') as f:
            f.write(carol.pkcs8())
        self.assertEqual(psibase_output(['key', 'show', '--private', carol_pem]).strip(), carol.wif())
        a.run_psibase(['create', 'carol', '-k', carol_wif] + a.node_args())
        a.wait(new_block())
        a.run_psibase(['modify', 'carol', '-i', '--sign', carol_pem] + a.node_args())

        # A mistyped key is refused as a key
        mistyped = alice_wif[:-1] + ('2' if alice_wif[-1] != '2' else '3')
        refused = a.run_psibase(['modify', 'alice', '-i', '--sign', mistyped] + a.node_args(), check=False, stderr=subprocess.PIPE, encoding='utf-8')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('check digits do not match', refused.stderr)

    @testutil.psinode_test
    def test_sign_p384(self, cluster):
        '''A P-384 key made by the command line signs a transaction that the
        verify-384 service accepts (gofractally/psibase#2554). The first
        transaction on a chain to carry such a claim: the sender is an
        auth-any account, so the claim is checked by Transact and its
        verify service and by nothing else. Then an account whose auth-sig
        key is the P-384 key. The chain has the key type because it names
        VerifyP384: no package depends on that one (the DevDefault and
        ProdDefault sets name it too).'''
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig', 'VerifyP384'])
        def psibase_output(args):
            return a.run_psibase(args, stdout=subprocess.PIPE, encoding='utf-8').stdout
        def new_account(name):
            return json.dumps(
                [{"sender":"root",
                  "service":"accounts",
                  "method":"newAccount",
                  "data":{"name":name,"authService":"auth-any","mode":2}}])

        key_file = os.path.join(a.dir, 'p384.pem')
        a.run_psibase(['key', 'generate', '--type', 'p384', '-o', key_file])
        self.assertEqual(os.stat(key_file).st_mode & 0o777, 0o600)
        with open(key_file) as f:
            self.assertTrue(f.read().startswith('-----BEGIN PRIVATE KEY-----\n'))
        # Its public key: a DER SubjectPublicKeyInfo of 72 bytes (the
        # compressed point), which is what the claim carries.
        public = psibase_output(['key', 'show', key_file])
        self.assertTrue(public.startswith('-----BEGIN PUBLIC KEY-----\n'))
        der = base64.b64decode(''.join(public.strip().split('\n')[1:-1]))
        self.assertEqual(len(der), 72)
        self.assertEqual(der[:20].hex(), '3046301006072a8648ce3d020106052b81040022')
        # a P-384 key has no WIF form
        refused = a.run_psibase(['key', 'show', '--private', key_file], check=False, stderr=subprocess.PIPE, encoding='utf-8')
        self.assertNotEqual(refused.returncode, 0)

        # verify-384 is in the chain's first block, with its other verifiers
        self.assertIn('VerifyP384', psibase_output(['list', '--installed'] + a.node_args()))
        a.wait(new_block())
        a.run_psibase(['push', '--sign', key_file] + a.node_args(), input=new_account('fffff12345'), text=True)
        a.wait(new_block())
        res = a.graphql('accounts', 'query { getAccount(accountName: "fffff12345") { authService } }')
        self.assertEqual(res['getAccount']['authService'], 'auth-any')

        # An account whose key is the P-384 key: its transactions go
        # through Transact, auth-sig and verify-384 from end to end.
        public_file = os.path.join(a.dir, 'p384.pub')
        with open(public_file, 'w') as f:
            f.write(public)
        # The key's verifier is its curve's and no other's
        refused = a.run_psibase(['create', 'alice', '-k', 'verify-r1=' + public_file] + a.node_args(), check=False, stderr=subprocess.PIPE, encoding='utf-8')
        self.assertNotEqual(refused.returncode, 0)
        a.run_psibase(['create', 'alice', '-k', public_file] + a.node_args())
        a.run_psibase(['create', 'bob', '-k', 'verify-384=' + public_file] + a.node_args())
        a.wait(new_block())
        # Another key does not sign for it, P-384 or not
        other_file = os.path.join(a.dir, 'other.pem')
        a.run_psibase(['key', 'generate', '--type', 'p384', '-o', other_file])
        k1_file = os.path.join(a.dir, 'k1.key')
        a.run_psibase(['key', 'generate', '-o', k1_file])
        for wrong in (other_file, k1_file):
            refused = a.run_psibase(['modify', 'alice', '-i', '--sign', wrong] + a.node_args(), check=False, stderr=subprocess.PIPE, encoding='utf-8')
            self.assertNotEqual(refused.returncode, 0)
        res = a.graphql('accounts', 'query { getAccount(accountName: "alice") { authService } }')
        self.assertEqual(res['getAccount']['authService'], 'auth-sig')
        # Its own key does
        a.run_psibase(['modify', 'alice', '-i', '--sign', key_file] + a.node_args())
        a.run_psibase(['modify', 'bob', '-i', '--sign', key_file] + a.node_args())
        a.wait(new_block())
        res = a.graphql('accounts', 'query { getAccount(accountName: "alice") { authService } }')
        self.assertEqual(res['getAccount']['authService'], 'auth-any')

    @testutil.psinode_test
    def test_p384_needs_its_verifier(self, cluster):
        '''A chain of the Minimal set has no verify-384, and there a P-384
        key cannot become an account's key (gofractally/psibase#2554): the
        account could never sign. A key of a type the chain verifies still
        can.

        FAULT: a package of the Minimal set that depends on VerifyP384;
        auth-sig storing a key whose verify service the chain does not
        have; the refusal reaching the key types the chain does have.'''
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        def psibase_output(args):
            return a.run_psibase(args, stdout=subprocess.PIPE, encoding='utf-8').stdout
        def new_account(name):
            return json.dumps(
                [{"sender":"root",
                  "service":"accounts",
                  "method":"newAccount",
                  "data":{"name":name,"authService":"auth-any","mode":2}}])
        def auth_service(name):
            res = a.graphql('accounts', 'query { getAccount(accountName: "%s") { authService } }' % name)
            return res['getAccount'] and res['getAccount']['authService']

        # No package of the set is VerifyP384, and no account is verify-384;
        # the verifiers of the 256-bit curves are there (auth-sig's own).
        installed = psibase_output(['list', '--installed'] + a.node_args())
        self.assertIn('AuthSig', installed)
        self.assertIn('VerifyK1', installed)
        self.assertNotIn('VerifyP384', installed)
        self.assertIsNone(auth_service('verify-384'))
        self.assertIsNotNone(auth_service('verify-k1'))

        key_file = os.path.join(a.dir, 'p384.pem')
        a.run_psibase(['key', 'generate', '--type', 'p384', '-o', key_file])
        public_file = os.path.join(a.dir, 'p384.pub')
        with open(public_file, 'w') as f:
            f.write(psibase_output(['key', 'show', key_file]))

        # No claim can be formed for the key: a claim names the code that
        # checks it, and the node lists no code for the checker of this
        # type of key. The tool says so and signs and sends nothing. (Had
        # it signed anyway, with whatever claim, the node's refusal would
        # be other words than the tool's, or the account would be there.)
        a.wait(new_block())
        refused = a.run_psibase(['push', '--sign', key_file] + a.node_args(), input=new_account('eeeee12345'), text=True, check=False, stderr=subprocess.PIPE)
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('this chain has no checker for that type of key (its node lists no code for `verify-384`): no transaction can be signed with such a key here', refused.stderr)
        self.assertIsNone(auth_service('eeeee12345'))

        # The key is refused as an account's key, with or without its
        # verifier named, for a new account and for one that exists
        words = 'this chain has no verify-384 service: P-384 keys cannot be used here'
        for key in (public_file, 'verify-384=' + public_file):
            refused = a.run_psibase(['create', 'alice', '-k', key] + a.node_args(), check=False, stderr=subprocess.PIPE, encoding='utf-8')
            self.assertNotEqual(refused.returncode, 0)
            self.assertIn(words, refused.stderr)
        self.assertIsNone(auth_service('alice'))
        a.run_psibase(['create', 'carol', '-i'] + a.node_args())
        a.wait(new_block())
        refused = a.run_psibase(['modify', 'carol', '-k', public_file] + a.node_args(), check=False, stderr=subprocess.PIPE, encoding='utf-8')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn(words, refused.stderr)
        self.assertEqual(auth_service('carol'), 'auth-any')

        # A secp256k1 key is an account's key as before, and signs
        k1_file = os.path.join(a.dir, 'k1.key')
        a.run_psibase(['key', 'generate', '-o', k1_file])
        a.run_psibase(['create', 'alice', '-k', k1_file] + a.node_args())
        a.wait(new_block())
        self.assertEqual(auth_service('alice'), 'auth-sig')
        other_file = os.path.join(a.dir, 'other.key')
        a.run_psibase(['key', 'generate', '-o', other_file])
        refused = a.run_psibase(['modify', 'alice', '-i', '--sign', other_file] + a.node_args(), check=False, stderr=subprocess.PIPE, encoding='utf-8')
        self.assertNotEqual(refused.returncode, 0)
        a.run_psibase(['modify', 'alice', '-i', '--sign', k1_file] + a.node_args())
        a.wait(new_block())
        self.assertEqual(auth_service('alice'), 'auth-any')

    @testutil.psinode_test
    def test_staged_install(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])

        accounts = Accounts(a)
        auth_sig = AuthSig(a)
        staged_tx = StagedTx(a)

        key = PrivateKey()
        key_file = os.path.join(a.dir, 'key')

        accounts.new_account('bbbbbbb123')
        auth_sig.set_key('aaaaaaa123', key)
        a.wait(new_block())

        # A package that the boot did not install, with a service account of
        # its own. (It was Tokens, which Minimal brings with VirtualServer:
        # nothing was proposed and the account was the boot's.)
        self.staged_install(a, staged_tx, key, STAGED_PACKAGE, STAGED_ACCOUNT)

    def staged_install(self, a, staged_tx, key, package, account):
        exists = 'query { getAccount(accountName: "%s") { accountNum authService } }' % account
        self.assertEqual(a.graphql('accounts', exists), {'getAccount': None})

        a.run_psibase(['install', '-y'] + a.node_args() + [package, '--proposer', 'bbbbbbb123'])
        a.wait(new_block())

        # The install was proposed: there is something to accept
        staged = staged_tx.get_staged(proposer='bbbbbbb123')
        self.assertTrue(staged, 'the install proposed nothing')

        # Only proposed: the account is not there yet
        self.assertEqual(a.graphql('accounts', exists), {'getAccount': None})

        for tx in staged:
            staged_tx.accept('aaaaaaa123', tx, keys=[key])

        a.wait(new_block())
        self.assertEqual(a.graphql('accounts', exists),
                         {'getAccount': {'accountNum': account, 'authService': 'auth-delg'}})
        # Its owner is the install's sender (root), not the one who proposed
        owner = a.graphql('auth-delg', 'query { owner(account: "%s") { owner } }' % account)
        self.assertEqual(owner, {'owner': {'owner': 'root'}})

    @testutil.psinode_test
    def test_boot_with_key(self, cluster):
        a = cluster.complete(*testutil.generate_names(1), softhsm=testutil.libsofthsm2())[0]

        device = a.unlock_softhsm()
        with a.post('/native/admin/keys', service='x-admin', json={'service': verifier_for_key_type('secp256r1'), 'device': device}) as reply:
            reply.raise_for_status()
            key = bytes.fromhex(reply.json()[0]['rawData'])

        keyfile = os.path.join(a.dir, 'key.pub')
        with open(keyfile, 'wb') as f:
            f.write(key)
        txkey = PrivateKey()
        txkeyfile = os.path.join(a.dir, 'txkey.pub')
        with open(txkeyfile, 'w') as f:
            f.write(txkey.spki())
        packages = ['Minimal', 'Explorer']
        a.run_psibase(['boot'] + a.node_args() + ['-p', a.producer, '--block-key', keyfile, '--account-key', txkeyfile] + packages)

    @testutil.psinode_test
    def test_guest_account(self, cluster):
        '''A chain booted with `psibase boot` has the account `guest`, which uses auth-none: nothing authorizes it (gofractally/psibase #2307)'''
        source = os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../../packages/system/Accounts')

        a = cluster.complete(*testutil.generate_names(1))[0]
        # The smallest chain there is has it
        a.boot(packages=['Minimal', 'Explorer'])

        def check():
            res = a.graphql('accounts', 'query { getAccount(accountName: "guest") { authService } }')
            self.assertEqual(res['getAccount']['authService'], 'auth-none')
        check()

        # What the package sends when it is installed, sent again as an
        # upgrade sends it: the account exists and nothing changes.
        a.run_psibase(['push', os.path.join(source, 'postinstall.json')] + a.node_args())
        a.wait(new_block())
        check()

        # Nothing authorizes the account, on a chain where root needs no signature either.
        for action in ({"sender": "guest", "service": "accounts", "method": "setAuthServ", "data": {"authService": "auth-any"}},
                       {"sender": "guest", "service": "nop", "method": "nop", "data": {}}):
            res = a.run_psibase(['push'] + a.node_args(), input=json.dumps([action]), text=True, check=False, stderr=subprocess.PIPE)
            self.assertNotEqual(res.returncode, 0)
            self.assertIn('Authorization for', res.stderr)
        # and it cannot be created again
        for sender, auth in (('accounts', 'auth-any'), ('root', 'auth-any')):
            action = [{"sender": sender, "service": "accounts", "method": "newAccount",
                       "data": {"name": "guest", "authService": auth, "mode": 2}}]
            res = a.run_psibase(['push'] + a.node_args(), input=json.dumps(action), text=True, check=False, stderr=subprocess.PIPE)
            self.assertNotEqual(res.returncode, 0)
        check()

    @testutil.psinode_test
    def test_json_trace(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1));
        a.boot(packages=['Minimal', 'Explorer'])
        p = a.run_psibase(['install', '-y']  + a.node_args() + ['TestUsers', '--trace=json'], stdout=subprocess.PIPE, encoding="utf-8")
        text = p.stdout.strip(' \t\r\n')
        decoder = json.JSONDecoder()
        while text != "":
            print("'%s'" % text[:20])
            (_, pos) = decoder.raw_decode(text)
            print('pos = %d' % pos);
            text = text[pos:].strip(' \t\r\n')

    def assertResponse(self, response, expected):
        response.raise_for_status()
        self.assertEqual(response.text, expected)

if __name__ == '__main__':
    testutil.main()
