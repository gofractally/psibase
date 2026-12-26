"""Reads tools/basesdk/removed-paths.txt, for the three tools beside it.

The file's format is stated at its own top. This module is the one reader of it:
apply-removals.py, check-tree.py and merge-from.py all take the list from here, so the
three cannot come to read it differently.
"""
import os
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_LIST = os.path.join(HERE, 'removed-paths.txt')
DESTINATIONS = ('retired', 'own repository', 'psinet')


class ListError(Exception):
    """The list is not in its format. The text names the line."""


class Entry:
    """One removed path. `path` has no trailing slash; `folder` says whether the line had one."""

    def __init__(self, path, folder, line, destination, title):
        self.path = path
        self.folder = folder
        self.line = line
        self.destination = destination
        self.title = title

    @property
    def text(self):
        return self.path + ('/' if self.folder else '')

    def covers(self, path):
        """Whether `path` (from the top, no trailing slash) is this entry or under it."""
        if path == self.path:
            return True
        return self.folder and path.startswith(self.path + '/')


NAME_KINDS = ('package', 'crate', 'workspace')


def parse_mentions(text, name='removed-paths.txt'):
    """The mentions the list says break nothing: a set of (kept file, removed path).

    A line "#~ <kept file> <removed path>" says that the file names the path (or something
    under it) and that nothing breaks by it: a check that lists the folders it does not
    enter, say. check-tree.py passes over exactly those, and counts them.
    """
    mentions = set()
    for number, raw in enumerate(text.split('\n'), 1):
        line = raw.strip()
        if not line.startswith('#~'):
            continue
        words = line[2:].split()
        if len(words) != 2 or '*' in line or '?' in line:
            raise ListError('%s:%d: a mention line is "#~ <kept file> <removed path>", '
                            'both written out' % (name, number))
        mentions.add((words[0], words[1].rstrip('/')))
    return mentions


def parse_names(text, name='removed-paths.txt'):
    """The names the list states itself: {'package': set, 'crate': set, 'workspace': set}.

    A line "#= <kind> <name>" names something that left with the paths and that their
    files do not state (a package the top cmake file declares from built files only).
    """
    names = {kind: set() for kind in NAME_KINDS}
    for number, raw in enumerate(text.split('\n'), 1):
        line = raw.strip()
        if not line.startswith('#='):
            continue
        words = line[2:].split()
        if len(words) != 2 or words[0] not in NAME_KINDS:
            raise ListError('%s:%d: a name line is "#= <%s> <name>"'
                            % (name, number, '|'.join(NAME_KINDS)))
        names[words[0]].add(words[1])
    return names


def parse(text, name='removed-paths.txt'):
    """The entries of a list given as text, in the file's order."""
    entries = []
    destination = title = None
    seen = {}
    parse_names(text, name)
    for number, raw in enumerate(text.split('\n'), 1):
        line = raw.strip()
        where = '%s:%d' % (name, number)
        if not line:
            continue
        if line.startswith('## '):
            head = line[3:]
            if ':' not in head:
                raise ListError('%s: a group line is "## <where it goes>: <what it is>"' % where)
            destination, title = (part.strip() for part in head.split(':', 1))
            if destination not in DESTINATIONS:
                raise ListError('%s: "%s" is not one of: %s'
                                % (where, destination, ', '.join(DESTINATIONS)))
            continue
        if line.startswith('#'):
            continue
        if destination is None:
            raise ListError('%s: a path before the first group line ("## ...")' % where)
        if any(c in line for c in '*?[]{}\\') or ' ' in line or '\t' in line:
            raise ListError('%s: explicit paths only (no wildcards, no spaces): %s' % (where, line))
        folder = line.endswith('/')
        path = line.rstrip('/')
        parts = path.split('/')
        if not path or line.startswith('/') or line.endswith('//') or '' in parts \
                or '.' in parts or '..' in parts:
            raise ListError('%s: a path from the repository\'s top, without "." or "..": %s'
                            % (where, line))
        if path in seen:
            raise ListError('%s: %s is listed already, at line %d' % (where, line, seen[path]))
        seen[path] = number
        entries.append(Entry(path, folder, number, destination, title))
    for entry in entries:
        for other in entries:
            if other is not entry and other.folder and other.covers(entry.path):
                raise ListError('%s:%d: %s is under %s (line %d), which is listed whole'
                                % (name, entry.line, entry.text, other.text, other.line))
    return entries


def load(path=None):
    """The entries of the list file (the one beside this module unless `path` is given)."""
    path = path or DEFAULT_LIST
    with open(path, encoding='utf-8') as handle:
        return parse(handle.read(), os.path.basename(path))


def load_names(path=None):
    """The names the list file states itself (see parse_names)."""
    path = path or DEFAULT_LIST
    with open(path, encoding='utf-8') as handle:
        return parse_names(handle.read(), os.path.basename(path))


def load_mentions(path=None):
    """The mentions the list file says break nothing (see parse_mentions)."""
    path = path or DEFAULT_LIST
    with open(path, encoding='utf-8') as handle:
        return parse_mentions(handle.read(), os.path.basename(path))


def covering(entries, path):
    """The entry that `path` is, or is under; None when it is kept."""
    path = path.rstrip('/')
    for entry in entries:
        if entry.covers(path):
            return entry
    return None


def git(top, *arguments, check=True):
    """One git command in the checkout `top`; its output as text."""
    done = subprocess.run(['git', '-C', top] + list(arguments),
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if check and done.returncode != 0:
        raise RuntimeError('git %s: %s' % (' '.join(arguments),
                                           done.stderr.decode('utf-8', 'replace').strip()))
    return done.stdout.decode('utf-8', 'replace')


def toplevel(start=None):
    """The top of the checkout `start` (the current directory) is in."""
    done = subprocess.run(['git', '-C', start or os.getcwd(), 'rev-parse', '--show-toplevel'],
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if done.returncode != 0:
        raise RuntimeError('not a git checkout: %s' % (start or os.getcwd()))
    return done.stdout.decode('utf-8', 'replace').strip()


def tracked_under(top, entry):
    """The tracked files that an entry covers (unmerged ones too), each once."""
    out = git(top, 'ls-files', '-z', '--', ':(literal,top)' + entry.path)
    return sorted(set(name for name in out.split('\0') if name and entry.covers(name)))
