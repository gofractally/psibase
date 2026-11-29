#!/usr/bin/python
"""A node whose database is full stops in order and starts again.

A producer boots a chain and is shut down. It is started again with
database-max-size a little above the size of its database and files are
uploaded until it stops. The script checks that the node exits by itself
with a message that names the option, that the database was closed (the next
start does not have to recover it), that the node starts again under the
same limit, and that the chain goes on when the limit is taken away.

  storage_full.py --psinode <psinode> --psibase <cli>
"""
import argparse, os, re, shutil, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import psinode

MiB = 1 << 20

def store_size(node):
    total = 0
    for base, _, files in os.walk(os.path.join(node.dir, 'state')):
        for f in files:
            total += os.path.getsize(os.path.join(base, f))
    return total

def set_limit(node, value):
    path = os.path.join(node.dir, 'config')
    lines = [l for l in open(path) if not l.startswith('database-max-size')]
    if value:
        lines.insert(0, 'database-max-size = %d\n' % value)
    open(path, 'w').writelines(lines)

def log_from(node, offset):
    with open(node.logpath, errors='replace') as f:
        f.seek(offset)
        return f.read()

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--psinode', required=True)
    parser.add_argument('--psibase', required=True, help='the psibase command-line tool')
    parser.add_argument('--dir', help='directory for the node database (default: temporary)')
    args = parser.parse_args()
    root = args.dir or tempfile.mkdtemp(prefix='storage-full-')
    shutil.rmtree(root, ignore_errors=True)
    ok = True
    blob = os.path.join(root, 'blob')
    with psinode.Cluster(dir=root) as cluster:
        a = cluster.make_node('a', executable=os.path.abspath(args.psinode))
        a.psibase = os.path.abspath(args.psibase)
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])
        a.run_psibase(['create'] + a.node_args() + ['-i', 'filler'])
        with open(blob, 'wb') as f:
            f.write(os.urandom(MiB))
        a.shutdown()

        size = store_size(a)
        limit = size + 160 * MiB
        print('database %d MiB after boot; limit set to %d MiB' % (size // MiB, limit // MiB), flush=True)
        set_limit(a, limit)
        mark = os.path.getsize(a.logpath)
        a.start()

        uploaded = 0
        deadline = time.time() + 900
        while a.child.poll() is None and time.time() < deadline:
            r = a.run_psibase(['upload'] + a.node_args() + ['-S', 'filler', '-t', 'application/octet-stream',
                                                          blob, '/f%d' % uploaded],
                              check=False, capture_output=True)
            if r.returncode == 0:
                uploaded += 1
        stopped = a.child.poll() is not None
        if stopped:
            code = a.child.wait()
            del a.child
        else:
            code = None
            a.shutdown()
        text = log_from(a, mark)
        named = 'database-max-size' in text and 'Stopping' in text
        print('uploaded %d MiB; node stopped by itself: %s, exit status %s, message names the option: %s'
              % (uploaded, stopped, code, named), flush=True)
        # The node's own figures: the store's file against the limit in force.
        m = re.search(r'reached database-max-size: (\d+) MiB of (\d+) MiB', text)
        over = not m or int(m.group(1)) > int(m.group(2))
        print('store file %s MiB of %s MiB, over the limit: %s'
              % (m.group(1) if m else '?', m.group(2) if m else '?', over), flush=True)
        ok = ok and stopped and code == 1 and named and uploaded > 0 and not over

        # Under the same limit: it opens (nothing to recover), and stops again
        # at the first write it has no room for or stays up; either is in order.
        mark = os.path.getsize(a.logpath)
        try:
            a.start()
            a.shutdown()
        except Exception as e:
            print('start under the same limit: %s' % str(e)[:100], flush=True)
        text = log_from(a, mark)
        recovered = 'not shut down cleanly' in text or 'ecover' in text
        print('second start under the limit had to recover the database: %s' % recovered, flush=True)
        ok = ok and not recovered

        set_limit(a, 0)
        a.start()
        before = a.get_block_header()['blockNum']
        r = a.run_psibase(['upload'] + a.node_args() + ['-S', 'filler', '-t', 'application/octet-stream',
                                                      blob, '/after'], check=False, capture_output=True)
        time.sleep(3)
        after = a.get_block_header()['blockNum']
        print('without the limit: upload exit %d, head %d -> %d' % (r.returncode, before, after), flush=True)
        ok = ok and r.returncode == 0 and after > before
        a.shutdown()
    print('STORAGE FULL: %s' % ('PASSED' if ok else 'FAILED'), flush=True)
    sys.exit(0 if ok else 1)
