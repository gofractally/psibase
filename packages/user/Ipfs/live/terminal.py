#!/usr/bin/env python3
"""Files from the terminal, on a live node (boot.sh): a real `psicl` signs in as an account,
adds files and a folder of this computer to its files, lists them, keeps one on the computer
again and compares it, publishes a small site, unpins; then the same through the full-screen
view, with keys (the headless terminal), psicl's own chooser of files included.
(gofractally/psibase#2430)

    terminal.py <build-dir> <chain-dir> <port> <psicl> <modules-dir>    (PSIBASE_HOST, PSIBASE_CA as for boot.sh)

<modules-dir> holds `client/client-plugin.wasm` and `cli/cli.wasm` of ipfs (`psicl --dev ipfs=<dir>`),
so that the modules of THIS tree are the ones run, whatever the chain's package has.
Everything it writes is beside the chain: <chain-dir>-home (psicl's home), <chain-dir>-files.
Prints one line for each check and ends with the count; exit status 1 if any failed.
"""
import os, subprocess, sys

BUILD, DIR, PORT, PSICL, MODULES = sys.argv[1:6]
HOST, CA = os.environ['PSIBASE_HOST'], os.environ['PSIBASE_CA']
HOME, FILES = DIR + '-home', DIR + '-files'
failed = []
count = 0


def check(what, ok, detail=''):
    global count
    count += 1
    print(('ok    ' if ok else 'FAIL  ') + what + (f'   [{detail}]' if detail and not ok else ''), flush=True)
    if not ok:
        failed.append(what)


def pattern(size, seed=0):
    return bytes((((i + seed) * 0x9e3779b1) & 0xffffffff) >> 24 for i in range(size))


def psibase(*args):
    return subprocess.run([f'{BUILD}/rust/release/psibase', *args, '-a', f'http://{HOST}/', '--proxy', f'unix:{DIR}/socket'], capture_output=True, text=True)


ENV = dict(os.environ, PSICL_HOME=HOME, PSICL_PASSPHRASE='a passphrase of the test', PSICL_PASSPHRASE_STORE='file', PSICL_LOG=HOME + '/dev.log',
           # (The set this chain boots has no billing: nobody is asked to keep fuel up.)
           PSICL_FUEL_APP='', PSICL_NO_BROWSER='1')
NODE = ['-a', f'https://{HOST}:{PORT}', '--cacert', f'{CA}/ca.pem', '--dev', f'ipfs={MODULES}']


def psicl(*args, cwd=FILES, timeout=600):
    """(status, what it printed, what it said on the error stream)"""
    run = subprocess.run([PSICL, *NODE, *args], env=ENV, cwd=cwd, capture_output=True, text=True, timeout=timeout)
    return run.returncode, run.stdout, run.stderr


def screen(keys, size='110x30'):
    """The full-screen view, driven by keys; every screen it wrote."""
    status, out, err = psicl('open', 'ipfs', '--headless', '--private', '--size', size, '--keys', keys)
    return out if status == 0 else f'{out}\nFAILED: {err}'


def write(path, data):
    path = os.path.join(FILES, path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, 'wb').write(data)


def main():
    os.makedirs(HOME, exist_ok=True)
    big = pattern(5 * 1048576 + 1)
    site = {'index.html': b'<!doctype html><title>alice</title><link rel=stylesheet href=css/main.css><p>hello from the terminal</p>\n', 'css/main.css': b'p { color: teal }\n'}
    write('notes.txt', b'notes kept from a terminal\n')
    write('big.bin', big)
    write('shots/one.png', pattern(70_000, 1))
    write('shots/2026/two.png', pattern(1_200_000, 2))
    write('shots/.hidden', b'not to be uploaded')
    for name, data in site.items():
        write('dist/' + name, data)
    write('second.txt', b'chosen in the chooser\n')
    os.makedirs(FILES + '/kept', exist_ok=True)

    # ---- an account, signed in at the terminal with a key of its vault ----
    status, public, err = psicl('key', 'generate', 'alice')
    check('a key is made in the terminal\'s vault', status == 0 and 'BEGIN PUBLIC KEY' in public, err)
    open(HOME + '/alice.pub', 'w').write(public.strip() + '\n')
    made = psibase('create', '-k', HOME + '/alice.pub', 'alice')
    check('the account alice is made with it', made.returncode == 0, (made.stdout + made.stderr)[-300:])
    status, out, err = psicl('login', 'alice')
    check('alice signs in: the node gives a token', status == 0 and 'signed in as alice' in out, err)

    # ---- the commands, in one line each ----
    status, out, err = psicl('ipfs', 'help')
    check('`psicl ipfs help` says the commands and how files are named', status == 0 and 'psicl ipfs upload <file or folder>' in out and 'your shell completes them' in out, err)
    status, out, err = psicl('ipfs', 'ls', '@me')
    check('`ls @me` before anything: alice has no files, said in words', status != 0 and 'alice has no files' in err, out + err)

    status, out, err = psicl('ipfs', 'upload', 'notes.txt', 'big.bin', 'shots', '--to', '@me')
    lines = out.splitlines()
    check('`upload notes.txt big.bin shots --to @me`: 4 files (the hidden one is left out), read, priced, stored',
          status == 0 and lines[:1] == ['4 files, 6.2 MB, to @alice: reading'] and any('new storage' in line for line in lines) and 'stored big.bin  5.0 MB' in lines and lines[-1:] == ['done: 4 files, 6.2 MB'], out + err)
    check('  the folder went in whole, in one switch', '@alice/shots is in place: 2 files' in lines, out)
    print('      ' + '\n      '.join(lines))

    status, out, err = psicl('ipfs', 'ls', '@alice')
    lines = out.splitlines()
    check('`ls @alice`: the folder first, then the files, with sizes', status == 0 and lines[0] == '@alice   3 entries' and lines[1].startswith('shots/') and lines[2].startswith('big.bin') and '5.0 MB' in lines[2] and lines[3].startswith('notes.txt'), out + err)
    status, out, err = psicl('ipfs', 'ls', '@alice/shots/2026')
    check('`ls @alice/shots/2026`: the file of the folder inside the folder', status == 0 and 'two.png' in out and '1.1 MB' in out and '.hidden' not in out, out + err)

    status, out, err = psicl('ipfs', 'download', '@alice/big.bin', '-o', 'kept/big-again.bin')
    again = open(FILES + '/kept/big-again.bin', 'rb').read() if os.path.exists(FILES + '/kept/big-again.bin') else b''
    check('`download @alice/big.bin -o kept/big-again.bin`: 5 MiB and a byte, the same bytes', status == 0 and again == big and 'kept big-again.bin  5.0 MB' in out, out + err)
    check('  nothing is left of the part it was written to', os.listdir(FILES + '/kept') == ['big-again.bin'], str(os.listdir(FILES + '/kept')))
    status, out, err = psicl('ipfs', 'download', '@alice/shots/2026/two.png', '-o', 'kept')
    check('`download … -o <folder>`: kept in it under its own name, the same bytes', status == 0 and open(FILES + '/kept/two.png', 'rb').read() == pattern(1_200_000, 2), out + err)

    status, out, err = psicl('ipfs', 'publish', 'dist', '--to', '@me/site')
    check('`publish dist --to @me/site`: the folder becomes the folder alice\'s website is kept in', status == 0 and '@alice/site is in place: 2 files' in out, out + err)
    status, out, err = psicl('ipfs', 'ls', '@me')
    check('  `ls @me` marks it as the files of the website', status == 0 and any(line.startswith('site/') and "the files of alice's website" in line for line in out.splitlines()), out + err)
    served = subprocess.run(['curl', '-sS', '--cacert', f'{CA}/ca.pem', '--resolve', f'ipfs.{HOST}:{PORT}:127.0.0.1', f'https://ipfs.{HOST}:{PORT}/@alice/site/css/main.css'], capture_output=True)
    check('  the node serves the published file, as it was on disk', served.stdout == site['css/main.css'], served.stdout[:120].decode(errors='replace') + served.stderr.decode()[:200])

    # ---- what a plugin cannot do ----
    status, out, err = psicl('call', 'ipfs', 'choose', '{"to":"/","as_folder":false,"tier":1}')
    check('with no file named and nobody at a screen, the plugin is given nothing: the host says so', status != 0 and 'nobody is here to choose a file' in err, out + err)
    status, out, err = psicl('ipfs', 'upload', '/etc/does-not-exist')
    check('a file that is not there is refused by psicl before anything is started', status != 0 and 'there is no /etc/does-not-exist here' in err, out + err)
    status, out, err = psicl('ipfs', 'upload', 'notes.txt', '--to', '@bob/x')
    check('somebody else\'s files are not the user\'s to change', status != 0 and 'only your own files' in err, out + err)

    status, out, err = psicl('call', 'ipfs', 'unpin', '{"path":"/notes.txt"}', '--yes')
    status2, out2, err2 = psicl('ipfs', 'ls', '@me')
    check('unpin (`psicl call ipfs unpin`): the file left alice\'s files', status == 0 and status2 == 0 and 'notes.txt' not in out2 and 'big.bin' in out2, out + err + out2 + err2)

    # ---- the full-screen view, with keys ----
    out = screen('until:big.bin dump')
    check('the view lists alice\'s files, folders first, the site folder marked with its address',
          'Your files' in out and '▸ shots' in out and f'● files of alice.{HOST}' in out and 'big.bin' in out and '5.0 MB' in out, out[-1500:])
    # `u`: psicl's own chooser, in the directory the terminal is in; what is typed filters; Enter takes the file.
    out = screen('until:big.bin u until:Choose_files_of_this_computer dump text:second until:second.txt dump Enter until:Add_1_file until:New_storage dump Enter until:second.txt wait:300 gone:Uploading dump')
    check('`u` brings up psicl\'s chooser (in psicl\'s colours, naming the app), not a screen of the app\'s',
          'Choose files of this computer   ·   add to @alice' in out and 'psicl, for the app ipfs' in out and '[ ] big.bin' in out and 'shots/' in out, out[:3000])
    check('  typing filters the list', 'Filter  second' in out, out[:6000])
    check('  the dialog before the upload: what the network has, new storage, the cost', 'Add 1 file to your files' in out and 'Already stored on the network:' in out and 'New storage:' in out and 'Estimated cost:' in out, out[-6000:])
    status, listed, err = psicl('ipfs', 'ls', '@me')
    check('  the file chosen there is in alice\'s files', 'second.txt' in listed, listed + err + out[-2500:])
    # A whole folder, marked with Space; and a typed path completed with Tab.
    out = screen('until:big.bin u until:Choose_files text:di Tab until:Path__dist/ dump Esc text:dist until:dist/ Space until:1_marked dump Esc Esc until:Nothing_was_chosen dump')
    check('  Tab completes a typed path; Space marks a folder whole; Esc leaves with nothing chosen', 'Path  dist/' in out and '[x] dist/' in out and '1 marked' in out and 'Nothing was chosen.' in out, out[-5000:])
    # `d`: where to keep it is psicl's chooser too.
    out = screen('until:big.bin End until:▸___second.txt d until:Keep_a_file_on_this_computer dump Down Right until:Name__second.txt Enter until:kept_on_this_computer dump')
    kept = FILES + '/kept/second.txt'
    check('`d` asks where to keep the file in psicl\'s chooser, and the plugin writes it there', os.path.exists(kept) and open(kept, 'rb').read() == b'chosen in the chooser\n', out[-4000:])
    # `x`: the refund is shown before anything is unpinned.
    out = screen('until:big.bin End until:▸___second.txt x until:Storage_released dump u until:left_your_files dump')
    status, listed, err = psicl('ipfs', 'ls', '@me')
    check('`x` shows what comes back, and `u` unpins', 'Unpin "second.txt"?' in out and 'Estimated refund:' in out and '"second.txt" left your files.' in out and 'second.txt' not in listed, out[-3000:] + listed)
    # Another account's files, read-only.
    out = screen('until:big.bin g until:Account text:alice Enter until:big.bin dump')
    check('`g alice`: the same files by name', 'big.bin' in out, out[-1500:])

    print(f'{count - len(failed)} of {count} checks passed' + (f'; FAILED: {failed}' if failed else ''))
    sys.exit(1 if failed else 0)


main()
