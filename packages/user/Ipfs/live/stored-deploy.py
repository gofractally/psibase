"""Exercise both CLI deploy paths on a disposable Rust node with a Unix socket.

python3 stored-deploy.py /path/to/psinode-rs /path/to/psibase /path/to/share/psibase/packages
"""
from pathlib import Path
from tempfile import TemporaryDirectory
import argparse
import hashlib
import json
import os
import subprocess
import time
import zipfile


def test(node, cli, packages, root):
    # No persistent node, developer session, credentials or public listener.
    socket = root / 'socket'
    host = 'stored.localhost'
    env = {key: os.environ[key] for key in ('PATH', 'LANG') if key in os.environ}
    env.update(HOME=str(root), PSINODE_RS_PREFIX=str(packages.parents[2]),
               PSIBASE_DATADIR=str(packages.parent), PSIBASE_PACKAGE_DIR=str(packages))
    log = root / 'node.log'

    def run(*args):
        result = subprocess.run([cli, *args, '--api', 'http://' + host + '/',
                                 '--proxy', 'unix:' + str(socket)],
                                cwd=root, env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True, timeout=360)
        if result.returncode:
            raise RuntimeError(f'{args!r}\n{result.stdout[-1600:]}')
        return result.stdout

    with log.open('wb') as output:
        proc = subprocess.Popen([node, root / 'chain', '--producer', 'prod', '--host', host,
                                 '--listen', socket, '--insecure-test-mode'],
                                cwd=root, env=env, stdout=output, stderr=subprocess.STDOUT)
    try:
        for _ in range(240):
            if proc.poll() is not None:
                raise RuntimeError('Rust node exited before boot')
            if socket.is_socket():
                break
            time.sleep(.25)
        else:
            raise RuntimeError('Rust node socket did not open')
        print('Booting an empty Rust node', flush=True)
        run('boot', '--producer', 'prod', '--package-source', packages, 'TestDefault', 'Ipfs')
        run('create', '--insecure', 'deploytest')
        target = root / 'release'
        (target / 'server').mkdir(parents=True)
        (target / 'site').mkdir()
        (target / 'site/index.html').write_text('<title>Stored code test</title>')
        (target / 'psibase.json').write_text(json.dumps({
            'account': 'deploytest', 'code': {'server/service.wasm': ''},
        }))
        with zipfile.ZipFile(packages / 'Nop.psi') as z:
            module = z.read('service/nop.wasm')
            (target / 'server/service.wasm').write_bytes(module)
            (target / 'server/service.schema.json').write_bytes(z.read('service/nop.json'))
        args = ('--sender', 'deploytest')
        print(run('files', 'upload', *args, target)[-200:], flush=True)
        # The first call must authorize the actual stream that ipfs.deploy
        # hands to setCode. Both callers must then see the same installed code.
        stored = run('files', 'deploy', *args, '--stored', '/release')
        print(stored, flush=True)
        assert 'set from server/service.wasm' in stored
        assert hashlib.sha256(module).hexdigest() not in stored
        for source in [(target,), ('--stored', '/release')]:
            again = run('files', 'deploy', *args, *source)
            print(again, flush=True)
            assert 'deploytest: unchanged, skipped (server/service.wasm)' in again
    except BaseException:
        for line in log.read_text(errors='replace').splitlines()[-30:]:
            if 'error' in line.lower():
                print(line[:240])
        raise
    finally:
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(15)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ('node', 'cli', 'packages'):
        parser.add_argument(arg, type=Path)
    a = parser.parse_args()
    with TemporaryDirectory(prefix='stored-deploy-', dir='/tmp') as tmp:
        test(a.node.resolve(), a.cli.resolve(), a.packages.resolve(), Path(tmp))
