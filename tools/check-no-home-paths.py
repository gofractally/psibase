#!/usr/bin/env python3
"""No tracked file holds a path under a person's home folder.

A path such as /Users/<name>/... or /home/<name>/... names a person's account
on the machine where the file was written, and a script or a test that holds
one runs on that machine only. Write instead what the path means: a path from
the repository's top, an argument or an environment variable the code reads
(and refuses without), or a placeholder such as <home>/..., <build>/... or
<checkout>/... in notes and evidence. (gofractally/psibase#3122)

The check is by pattern, never by a name: "/Users/" or "/home/", one path
part of letters, digits, '.', '_' and '-', and a '/'. A placeholder in angle
brackets or a variable ($HOME, ${HOME}, ~) does not match the pattern.

Looked at: every file git tracks under SOURCE_DIR, as it is in the working
tree. Not looked at: binary files (as git judges them), and EXCLUDED below.

usage: check-no-home-paths.py SOURCE_DIR   every hit as file:line: text; exit 1 if any
       check-no-home-paths.py --self-test  the pattern and the allow-list, on lines made here

Exit 3: SOURCE_DIR is not a git checkout, or git is not installed (nothing
was checked: ctest shows the entry as skipped, never as passed).
"""
import re
import subprocess
import sys

# The second form is a /Users/<name>/ path with its slashes turned into dashes,
# as some tools name a folder after the directory they were started in. (Only
# "-Users-": "-home-" is an ordinary part of many names.)
PATTERN = r'/(Users|home)/[A-Za-z0-9._-]+/|-Users-[A-Za-z0-9._]+-'

# Path parts after /Users/ or /home/ that are not a person's account. Each
# is allowed only in the exact form given (the part and both slashes).
ALLOWED = {
    '/Users/Shared/':    'the folder macOS shares between accounts',
    '/home/user/':       'the usual stand-in in an example',
    '/home/alice/':      "a made-up person in unit tests (cargo-psibase's path remapping)",
    '/home/u/':          "a made-up account in unit tests (cargo-psibase's path remapping)",
    '/home/networks/':   "a folder named home inside clpsi's own directory (<clpsi home>/home/networks/)",
    '/home/wit/':        "a folder named home inside the tree (packages/user/Host/plugin/home/wit/)",
}

# Folders not looked at, from the repository's top.
EXCLUDED = [
    # Other projects' trees, kept as they are upstream.
    'external',
    # gofractally/psibase#3122: these two are cleaned by the session that
    # owns them, in a pull request of its own. Remove both lines when that
    # cleanup has landed; the check then covers them like everything else.
    'packages/user/Chat',
    'packages/user/Cli',
]

FIND = re.compile(PATTERN)


def hits(text):
    """The home-folder paths of one line that are not allowed."""
    return [m.group(0) for m in FIND.finditer(text) if m.group(0) not in ALLOWED]


def self_test():
    part = 'some' + 'body'  # put together here so that this file holds no such path
    bad = [
        '/Users/%s/work/build' % part,
        'cd /home/%s/src && make' % part,
        '"build": "/Users/%s.x-1/b",' % part,
        'CMakeFiles/a.dir/home/%s/src/a.cpp.o' % part,
        'file:///home/%s/mirror' % part,
        '/home/user/x and then /home/%s/x' % part,
    ]
    good = [
        '<home>/work/build', '$HOME/work', '${HOME}/work', '~/work',
        '/Users/<name>/work', '/home/<word>/', '/Users/Shared/Library',
        '/home/user/project', 'registry+file:///home/alice/mirror',
        "home.dir + '/home/networks/%s.json'", '../../Host/plugin/home/wit/world.wit',
        '/home/', '/Users/%s' % part, '@/components/home/app-cards',
    ]
    failed = [line for line in bad if len(hits(line)) != 1]
    failed += [line for line in good if hits(line)]
    for line in failed:
        print('self-test: wrong answer for: %s' % line)
    if failed:
        return 1
    print('check-no-home-paths: self-test passed (%d lines refused, %d accepted)' % (len(bad), len(good)))
    return 0


def main(argv):
    if len(argv) == 2 and argv[1] == '--self-test':
        return self_test()
    if len(argv) != 2 or argv[1].startswith('-'):
        sys.stderr.write(__doc__)
        return 2
    source = argv[1]
    # -I: a file git judges binary is not searched. -z: file, line and text
    # are divided by NUL, so a file name may hold any other character.
    command = ['git', '-C', source, 'grep', '-n', '-I', '-z', '-E', PATTERN, '--', '.']
    command += [':(exclude,top)' + folder for folder in EXCLUDED]
    try:
        inside = subprocess.run(['git', '-C', source, 'rev-parse', '--is-inside-work-tree'],
                                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    except OSError:
        print('check-no-home-paths: git is not installed; nothing was checked')
        return 3
    if inside.returncode != 0:
        print('check-no-home-paths: %s is not a git checkout; nothing was checked' % source)
        return 3
    found = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if found.returncode not in (0, 1):  # 1: no line matched
        sys.stderr.write(found.stderr.decode('utf-8', 'replace'))
        print('check-no-home-paths: git grep failed (%d); nothing was checked' % found.returncode)
        return 2
    count = 0
    files = set()
    for record in found.stdout.decode('utf-8', 'replace').splitlines():
        parts = record.split('\0', 2)
        if len(parts) != 3:
            continue
        name, line, text = parts
        if not hits(text):
            continue
        count += 1
        files.add(name)
        shown = text.strip()
        print('%s:%s: %s' % (name, line, shown if len(shown) <= 200 else shown[:200] + ' ...'))
    if count:
        print()
        print('check-no-home-paths: %d line(s) in %d file(s) hold a path under a home folder.' % (count, len(files)))
        print('Write what the path means instead: a path from the repository\'s top, an argument or')
        print('environment variable the code reads, or <home>/... in notes and evidence.')
        return 1
    print('check-no-home-paths: no tracked file holds a path under a home folder')
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))
