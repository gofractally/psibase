"""The paths of the unix sockets the live scripts give their nodes.

A unix socket's path is limited to 104 bytes on macOS (103 and the
terminating zero) and 108 on Linux. The ctest harness
(../ci/rust_node_ci.py) therefore names a scratch directory whose path is
long by a short symbolic link in /tmp. A script that resolves its --work
to the real path undoes that, and a node is then refused its --listen
("the argument ... for option '--listen' is invalid") for the scenarios
with the longest names only. So:

  work_path(given)   what a script uses for --work: the real path, as
                     before, unless that leaves no room for a socket's
                     path and the path as given is shorter (the link)
  aliased(given, real, path)
                     for a script that must keep the real path for its
                     files (mounts: links are resolved against it): `path`
                     under `real` as the same file under `given` when that
                     is shorter
  socket_path(path)  `path`, or the end of the run with the reason when
                     no node could listen there
"""
import os

# (macOS: sizeof(sun_path) is 104, with the terminating zero)
SOCKET_PATH_LIMIT = 103
# A node's socket is at most this far below --work
# (<scenario>/<node>/socket, with room to spare).
SOCKET_PATH_BELOW = 45


def finish(work, passed, keep=False, spare=()):
    """What every live script does with its --work as it ends. After a
    run that passed, everything under it is removed (the nodes'
    databases are most of it), unless --keep was given; the directory
    itself stays, empty. After a run that failed, nothing is removed and
    the path is printed. `spare` are paths that are never removed (a
    script's --out, when it is under --work)."""
    if not os.path.isdir(work):
        return
    if not passed or keep:
        print('the node directories are kept: %s' % work, flush=True)
        return
    import shutil
    kept = [os.path.realpath(path) for path in spare if path]
    for name in os.listdir(work):
        path = os.path.join(work, name)
        real = os.path.realpath(path)
        if any(k == real or k.startswith(real + os.sep) for k in kept):
            continue
        if os.path.isdir(path) and not os.path.islink(path):
            shutil.rmtree(path, ignore_errors=True)
        else:
            try:
                os.remove(path)
            except OSError:
                pass
    print('the node directories under %s are removed (--keep keeps them)' % work, flush=True)


def work_path(given):
    real = os.path.realpath(given)
    short = os.path.abspath(given)
    if len(os.fsencode(real)) + 1 + SOCKET_PATH_BELOW > SOCKET_PATH_LIMIT and len(os.fsencode(short)) < len(os.fsencode(real)):
        return short
    return real


def aliased(given, real, path):
    short = os.path.abspath(given)
    if len(os.fsencode(short)) < len(os.fsencode(real)) and (path + os.sep).startswith(real + os.sep):
        return short + path[len(real):]
    return path


def socket_path(path):
    size = len(os.fsencode(path))
    if size > SOCKET_PATH_LIMIT:
        raise SystemExit('the path of a node\'s unix socket is %d bytes, and %d is the most a unix socket\'s path can be: %s\n'
                         'Give --work a shorter path (the ctest harness makes a short link in /tmp by itself: '
                         'rust/node/psinode/ci/rust_node_ci.py, scratch).' % (size, SOCKET_PATH_LIMIT, path))
    return path
