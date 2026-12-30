#!/usr/bin/env python3
"""A second build with nothing changed starts no step for a reason of its own.

A step that ninja starts at every build is work for nothing, and what is
made from its outputs may be made again after it (gofractally/psibase#3239:
the step of the shared page library ran at every build, because its build
statement named a file that its command never wrote).

That fault showed in two ways. While a file that a statement names is
never written, ninja keeps for the step the time it started, not the time
it ended. After a build in which the step's command changed a folder the
step is made from (a page's build does: vite writes its settings beside
the settings file and removes them), ninja said "recorded mtime of <the
step's stamp> older than most recent input <the folder>"; after a build in
which the command found nothing to do, "output <the file> doesn't exist".

This asks a build that has just been made what it would do now, with
`ninja -n -d explain`: a dry run, nothing is built. It fails, naming each
step with ninja's own line, when

 1. a step would run for a reason of its own: ninja's line names a file the
    step makes ("output X doesn't exist", "... X older than most recent
    input ...", "command line changed for X" and the like). One kind of
    step is excused: a build of its own, which only its own tool can judge
    (cargo, or the build tool of a CMake project). CMake gives the build
    step of such a project (ExternalProject, BUILD_ALWAYS), and the install
    step after it, no file, so that ninja asks them at every build; where
    nothing changed they do nothing. They are named here, each with its
    reason (ASKED_EACH_TIME, TARGETS_ASKED_EACH_TIME). A step is excused by
    its name, and for a file of its own that is never there: "names a file
    it never writes" excuses no other step;
 2. a step would run because a file it was made from at the last build is
    gone and nothing makes it (ninja: "X is dirty" of such a file; ninja
    1.11 also "X has no in-edge and is missing");
 3. a step takes in a name that nothing is behind: a statement with no
    command and no input, for a file that is not there. (CMake writes such
    a name for a folder that has no target; those reach no step.);
 4. ninja would run CMake again: a file CMake read when it configured is
    newer than a file it wrote then, or is gone.

Two things a dry run does not say as it is asked, and what is done:

 - On a tree whose CMakeLists.txt keep lists of files checked
   (CONFIGURE_DEPENDS: the top one does) ninja's first step at every build
   is CMake's check of those lists. A dry run cannot know that the check
   will find them as they were: it lists "Re-running CMake..." after it and
   ends there, and of the build itself it says nothing. So the dry run is
   asked with build.ninja named by its full path, which ninja does not
   take for the file its own statement makes, and it goes on to the build.
   Rule 4 is then told from the times of the files, as ninja tells it.
 - A dry run cannot know either that a sub-build will leave its files as
   they were: it lists every step made from them ("X is dirty", X made by
   a step that would run). A real build drops those steps (`restat`). They
   are counted and are no finding.

Some ninja print a step's reasons right before the step (1.13.2 does),
others every reason first, before any step (1.11 does, by its source).
Both are read. The step of a finding is the line its reason stands before,
or, where every reason comes first, the last step of `ninja -n <the file>`.

What it cannot see: a sub-build that writes its files again although
nothing changed (what is made from them is then made at every build, and a
dry run lists it either way; `ninja -d explain` of a real second build
shows it), and what a sub-build does inside (the wasm project is a build
of its own).

usage: check-second-build.py BUILD_DIR [--ninja NINJA]
       check-second-build.py --self-test    the rules, on output made up here

Exit 1: a finding, or ninja could not be asked: nothing was checked then,
and that is no pass. In a tree that was never built nothing is checked.

Python's standard library only.
"""
import os
import re
import subprocess
import sys

CARGO = 'only cargo knows which sources its crates are made from'
OWN_TOOL = "only the project's own build tool knows what is out of date in it"
# The sub-builds ninja asks at every build: the name of the ExternalProject, what it is and
# where it is added, and why it has to be asked. Each is added with BUILD_ALWAYS, and its
# command decides for itself what to do: nothing, where nothing changed.
ASKED_EACH_TIME = (
    ('cargo-psibase', 'the packager, a cargo build of rust/ (CMakeLists.txt)', CARGO),
    ('wasm-catch2', 'Catch2 for wasm, a CMake project (CMakeLists.txt)',
     'its source is a submodule: built once, it would stay at the commit it was first built at'),
    ('wasm', 'the wasm project, every service and library (CMakeLists.txt)', OWN_TOOL),
    ('md2man', 'the writer of the manual pages, a cargo build of rust/ (CMakeLists.txt)', CARGO),
    ('SupervisorWasm', "the supervisor's module, a cargo build of rust/ (CMakeLists.txt)", CARGO),
    ('VerifyP384Signer', 'the signer module of verify-384, built by cargo-psibase '
     '(CMakeLists.txt)', CARGO),
    ('ClientPlugins', "the apps' client plugins and terminal views, cargo builds of "
     'packages/user (CMakeLists.txt)', CARGO),
    ('VServerClientPlugin', "vserver's client plugin and terminal view, cargo builds "
     '(CMakeLists.txt)', CARGO),
    ('ComponentParser', 'the component parser, a cargo component build (CMakeLists.txt, '
     'add_rs_component)', CARGO),
    ('Plugins', "the plugins of packages/'s workspace, a cargo component build "
     '(CMakeLists.txt, add_rs_component_workspace)', CARGO),
    ('RolesUiClientPlugins', 'the plugins and terminal sides of the roles pages, cargo builds '
     '(packages/system/MultiAuth/ui/roles-ui.cmake)', CARGO),
    ('AuthDelegateClientPlugin', "auth-delg's client plugin, a cargo build of packages/user "
     '(CMakeLists.txt)', CARGO),
    ('TransactionMakerWasm', "the transaction maker the browser's host loads, a cargo build of "
     'packages/user (CMakeLists.txt)', CARGO),
    ('reserved-names', 'the tool reserved-names, a cargo build of rust/ (CMakeLists.txt)', CARGO),
    ('rust', 'psibase, psicl and the vault module, cargo builds of rust/ (CMakeLists.txt)',
     CARGO),
    ('basic', "an example service of the documentation, a CMake project "
     '(doc/src/development/services/cpp-service/CMakeLists.txt)', OWN_TOOL),
    ('calling', 'the same, the example that calls another service', OWN_TOOL),
    ('minimal-ui', 'the same, the example with a page', OWN_TOOL),
)
# The same for a target with a command of its own: CMake names its step CMakeFiles/<target>,
# a file that no command writes.
TARGETS_ASKED_EACH_TIME = (
    ('psibase-tester', "psitest-rs, a cargo build of the Rust node's workspace (CMakeLists.txt)",
     CARGO),
)
# The rule CMake gives the statement that runs it again (build.ninja and what it writes with it).
CONFIGURES = 'RERUN_CMAKE'
EXPLAIN = 'ninja explain: '
STEP = re.compile(r'^\[\d+/\d+\] (.*)$')
TIMES = r' \(-?\d+ vs -?\d+\)$'
# What ninja says of a file. `name` before `missing`: it says both in nearly the same words.
FORMS = (
    ('dirty', re.compile(r'^(.+) is dirty$')),
    ('name', re.compile(r"^output (.+) of phony edge with no inputs doesn't exist$")),
    ('missing', re.compile(r"^output (.+) doesn't exist$")),
    ('gone', re.compile(r'^(.+) has no in-edge and is missing$')),
    ('older', re.compile(r'^(?:restat of )?output (.+) older than most recent input .+' + TIMES)),
    ('older', re.compile(r'^recorded mtime of (.+) older than most recent input .+' + TIMES)),
    ('command', re.compile(r'^command line changed for (.+)$')),
    ('command', re.compile(r'^command line not found in log for (.+)$')),
    ('deps', re.compile(r"^deps for '(.+)' are missing$")),
    ('deps', re.compile(r"^stored deps info out of date for '(.+)'" + TIMES)),
)
# How many names one `ninja -t query` is asked about, and how many findings are printed.
AT_ONCE = 300
SHOWN = 40
NOTHING = (None, (), ())


def count(number, one, many):
    return f'{number} {one if number == 1 else many}'


def form(text):
    """What a reason says, and of which file: ('missing', 'a/b'); ('other', None) for a
    reason in words that are not known here (it is then a reason of the step's own)."""
    for kind, words in FORMS:
        told = words.match(text)
        if told:
            return kind, told.group(1)
    return 'other', None


def read(lines):
    """A dry run as ninja printed it: the steps, and each reason with the step it is for.

    A step is a line `[3/7] Building the page X`, a reason a line `ninja explain: ...`.
    Where a step's reasons stand right before it, each has its step. Where every reason
    comes before the first step, ninja does not say whose each is: the step is then None.
    """
    steps, reasons, waiting, beside = [], [], [], False
    for line in lines:
        if line.startswith(EXPLAIN):
            beside = beside or bool(steps)
            waiting.append(len(reasons))
            reasons.append([line[len(EXPLAIN):].rstrip(), None])
            continue
        step = STEP.match(line)
        if step:
            steps.append(step.group(1).rstrip())
            for place in waiting:
                reasons[place][1] = steps[-1]
            waiting = []
    if not beside and len(steps) > 1:
        reasons = [[text, None] for text, _ in reasons]
    return steps, [tuple(reason) for reason in reasons]


def inside(path, build):
    """A path ninja printed, as it is from the build directory; None when it is outside it."""
    full = os.path.normpath(os.path.join(build, path))
    for top in {build, os.path.realpath(build)}:
        if full.startswith(top + os.sep):
            return os.path.relpath(full, top).replace(os.sep, '/')
    return None


def asked_each_time(path, build):
    """The sub-build whose build step or install step a file stands for, or None."""
    place = inside(path, build)
    if place is None:
        return None
    parts = place.split('/')
    for name, _, _ in ASKED_EACH_TIME:
        if parts[-2:] in ([name + '-stamp', name + '-build'], [name + '-stamp', name + '-install']):
            return name
    for name, _, _ in TARGETS_ASKED_EACH_TIME:
        if place == 'CMakeFiles/' + name:
            return name
    return None


def hollow(name, ask, there):
    """The names with nothing behind them (no command, no input, no file) among a name and
    what it stands for."""
    found, seen, level = [], {name}, [name]
    while level:
        told = ask(level)
        following = []
        for one in level:
            rule, taken, _ = told.get(one, NOTHING)
            if rule != 'phony':
                continue
            if not taken and not there(one):
                found.append(one)
            following += [path for path in taken if path not in seen]
            seen.update(taken)
        level = following
    return found


def taker(name, ask):
    """A file of the nearest step that takes a name in, itself or through other names; None
    when only names take it in."""
    seen, level = {name}, [name]
    while level:
        following = []
        for one in level:
            outputs = ask([one]).get(one, NOTHING)[2]
            told = ask(outputs)
            for output in outputs:
                rule, taken, _ = told.get(output, NOTHING)
                if one not in taken or output in seen:
                    continue
                seen.add(output)
                if rule != 'phony':
                    return output
                following.append(output)
        level = following
    return None


def findings(build, lines, ask, there, step_of):
    """Every finding of rules 1 to 3, as text, a line of what was seen, and the sub-builds
    that would be asked.

    build: the build directory, absolute. lines: what `ninja -n -d explain` printed.
    ask(names): what `ninja -t query` says of each, as {name: (the rule that makes it or
    None, what that takes in and is not only to be there first, the outputs of the
    statements that take the name in)}. there(path): whether the file is there.
    step_of(path): the step that makes a file, asked of ninja; None when it does not say.
    """
    steps, reasons = read(lines)
    found, excused, dirty, names, told_gone = [], {}, {}, {}, set()
    looked = [0]

    def named(step, path):
        """The step of a finding, as ninja names it."""
        if step is None and path is not None and looked[0] < SHOWN:
            looked[0] += 1
            step = step_of(path)
        return step or 'a step that ninja does not name'

    for text, step in reasons:
        kind, path = form(text)
        if kind == 'dirty':
            dirty.setdefault(path, step)
        elif kind == 'name':
            names.setdefault(path, (step, text))
        elif kind == 'missing' and asked_each_time(path, build):
            excused[asked_each_time(path, build)] = True
        elif kind == 'gone':
            told_gone.add(path)
            found.append(f'{named(step, None)}: {EXPLAIN}{text}')
        else:
            found.append(f'{named(step, path)}: {EXPLAIN}{text}')

    told = ask(list(dirty))
    for path, step in dirty.items():
        rule = told.get(path, NOTHING)[0]
        if rule is None and path not in told_gone:
            found.append(f'{named(step, None)}: {EXPLAIN}{path} is dirty (nothing makes {path}: '
                         'the step was made from it at the last build, and it is not there)')
        elif rule == 'phony':
            for name in hollow(path, ask, there):
                names.setdefault(name, (step, f'{path} is dirty'))
    for name, (step, text) in names.items():
        output = taker(name, ask)
        if output:
            found.append(f'{named(step, output)}: takes in {name}, a name with nothing behind '
                         f'it (no command, no input, no such file): {EXPLAIN}{text}')

    if not steps:
        summary = 'ninja would start no step'
    else:
        each = count(len(excused), 'sub-build that is asked each time',
                     'sub-builds that are asked each time')
        summary = (f"ninja lists {count(len(steps), 'step', 'steps')}, none for a reason of its "
                   f"own but {each} ({' '.join(sorted(excused)) or 'none'}); the other steps "
                   'follow from them in a dry run')
    return found, summary, sorted(excused)


def configure_findings(written, taken, time_of):
    """The findings of rule 4, and a line of what was seen.

    written: the files of the statement that runs CMake again (build.ninja and what CMake
    writes with it). taken: what that statement takes in, the files CMake read.
    time_of(path): the time a file was last written, None when it is not there.
    """
    if not written:
        return [], 'no statement runs CMake again here'
    found = []
    oldest = None
    for path in written:
        time = time_of(path)
        if time is None:
            found.append(f'Re-running CMake...: {path}, which CMake writes when it configures, '
                         'is not there')
        elif oldest is None or time < oldest[0]:
            oldest = (time, path)
    newer = []
    for path in taken:
        time = time_of(path)
        if time is None:
            found.append(f'Re-running CMake...: {path}, which CMake read when it configured, '
                         'is not there')
        elif oldest and time > oldest[0]:
            newer.append((time, path))
    if newer:
        found.append(f'Re-running CMake...: {max(newer)[1]} is newer than {oldest[1]}, which '
                     'CMake wrote when it configured'
                     + (f' ({len(newer)} of the files it read are)' if len(newer) > 1 else '')
                     + ". (Told from the files' times: ninja's dry run ends before it says so.)")
    return found, f'CMake would not be run again ({len(taken)} files it read)'


def asked(command, directory):
    """The lines a command printed, or None when it failed."""
    done = subprocess.run(command, cwd=directory, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, text=True, errors='replace',
                          env=dict(os.environ, NINJA_STATUS='[%f/%t] '))
    return done.stdout.splitlines() if done.returncode == 0 else None


def queried(lines):
    """What `ninja -t query` printed of some names: for each, in the order asked, (the rule
    that makes it or None, what that takes in and is not only to be there first, the
    outputs of the statements that take the name in)."""
    told, part = [], None
    for line in lines:
        if not line.startswith(' '):
            told.append([None, [], []])
            part = None
        elif not told:
            continue
        elif line.startswith('  input: '):
            told[-1][0] = line[len('  input: '):]
            part = 1
        elif line == '  outputs:':
            part = 2
        elif not line.startswith('    '):
            part = None
        elif part == 1 and not line.startswith('    || '):
            told[-1][1].append(line[6:] if line.startswith('    | ') else line[4:])
        elif part == 2:
            told[-1][2].append(line[4:])
    return [(rule, tuple(taken), tuple(outputs)) for rule, taken, outputs in told]


def asker(ninja, build):
    """ask() of findings(): ninja is asked once about each name."""
    known = {}

    def ask(names):
        new = [name for name in dict.fromkeys(names) if name not in known]
        for first in range(0, len(new), AT_ONCE):
            some = new[first:first + AT_ONCE]
            told = queried(asked([ninja, '-t', 'query'] + some, build) or [])
            if len(told) == len(some):
                known.update(zip(some, told))
                continue
            # (ninja answers for none when it does not know one of them)
            for one in some:
                told = queried(asked([ninja, '-t', 'query', one], build) or [])
                known[one] = told[0] if len(told) == 1 else NOTHING
        return known
    return ask


def check(build, ninja):
    build = os.path.abspath(build)
    manifest = os.path.join(build, 'build.ninja')
    if not os.path.isfile(manifest) or not os.path.isfile(os.path.join(build, '.ninja_log')):
        print(f'check-second-build: {build} holds no build.ninja or no .ninja_log (no build '
              'was made there): nothing was checked')
        return 1
    ask = asker(ninja, build)
    if ask([manifest])[manifest][0] is not None:
        print(f'check-second-build: ninja takes {manifest} for a file a step makes, so its dry '
              "run would end at CMake's own steps: nothing was checked")
        return 1
    lines = asked([ninja, '-f', manifest, '-n', '-d', 'explain'], build)
    listed = asked([ninja, '-t', 'targets', 'all'], build)
    if lines is None or listed is None:
        print(f'check-second-build: `{ninja} -n -d explain` or `{ninja} -t targets all` failed '
              f'in {build}: nothing was checked')
        return 1

    def step_of(path):
        said = [STEP.match(line) for line in asked([ninja, '-f', manifest, '-n', path], build)
                or []]
        return ([step.group(1).rstrip() for step in said if step] or [None])[-1]

    def time_of(path):
        try:
            return os.stat(os.path.join(build, path)).st_mtime_ns
        except OSError:
            return None

    found, summary, each = findings(build, lines, ask, lambda path: os.path.lexists(
        os.path.join(build, path)), step_of)
    written = [line[:-len(': ' + CONFIGURES)] for line in listed
               if line.endswith(': ' + CONFIGURES)]
    more, configured = configure_findings(written, ask(['build.ninja'])['build.ninja'][1],
                                          time_of)
    found += more
    for line in found[:SHOWN]:
        print(line)
    if len(found) > SHOWN:
        print(f'... and {len(found) - SHOWN} more')
    if found:
        print(f"check-second-build: {count(len(found), 'finding', 'findings')}. After a build "
              'with nothing changed only a sub-build that has to be asked may run '
              '(ASKED_EACH_TIME in tools/build-time/check-second-build.py, with the reason of '
              'each).')
        return 1
    print(f'check-second-build: {summary}. {configured}.')
    for name, what, why in ASKED_EACH_TIME + TARGETS_ASKED_EACH_TIME:
        if name in each:
            print(f'  asked each time: {name}, {what}: {why}')
    return 0


def stand_in(statements, files=()):
    """ask, there and step_of over a few build statements, each (outputs, rule, inputs,
    step): an input marked `|| ` only has to be there first. files: what is on the disk."""
    made = {out: (rule, taken, step) for outs, rule, taken, step in statements for out in outs}

    def ask(names):
        told = {}
        for name in names:
            rule, taken, _ = made.get(name, (None, (), None))
            told[name] = (rule, tuple(path for path in taken if not path.startswith('|| ')),
                          tuple(out for outs, _, takes, _ in statements for out in outs
                                if name in takes or '|| ' + name in takes))
        return told
    return (ask, (lambda path: path in files),
            (lambda path: made.get(path, (None, (), None))[2]))


def self_test():
    build = '/b'
    lib = '/s/packages/user/CommonApi/common/packages/common-lib'
    stamp = 'ComponentParser-prefix/src/ComponentParser-stamp/ComponentParser-'
    parser = '/b/components/component_parser.wasm'
    page = 'web-apps/CommonApiCommonLib_js.stamp'
    statements = [
        ([stamp + 'build', parser], 'CUSTOM_COMMAND', [stamp + 'configure'],
         "Performing build step for 'ComponentParser'"),
        ([stamp + 'install'], 'CUSTOM_COMMAND', [stamp + 'build'],
         "No install step for 'ComponentParser'"),
        (['CMakeFiles/ComponentParser-complete'], 'CUSTOM_COMMAND', [stamp + 'install'],
         "Completed 'ComponentParser'"),
        (['ComponentParser'], 'phony', ['CMakeFiles/ComponentParser-complete'], None),
        ([page, lib + '/dist', lib + '/dist/common-lib.js', lib + '/dist/index.d.ts'],
         'CUSTOM_COMMAND', ['web-apps/yarn-install.stamp', '|| ComponentParser'],
         'Building the page CommonApiCommonLib_js'),
        (['CommonApiCommonLib_js'], 'phony', [page, lib + '/dist/index.d.ts'], None),
        (['web-apps/Home_js.stamp'], 'CUSTOM_COMMAND',
         ['web-apps/yarn-install.stamp', '|| CommonApiCommonLib_js'], 'Building the page Home_js'),
        (['share/psibase/packages/CommonApi.psi'], 'CUSTOM_COMMAND',
         [parser, lib + '/dist/common-lib.js'], 'Packaging CommonApi'),
        (['CMakeFiles/psibase-tester'], 'CUSTOM_COMMAND', [],
         'Building psitest-rs (the Rust node workspace)'),
        (['Other-prefix/src/Other-stamp/Other-build'], 'CUSTOM_COMMAND', [],
         "Performing build step for 'Other'"),
        (['rust/all'], 'phony', [], None),
        (['native/all'], 'phony', ['rust/all'], None),
        (['/s/unknown.txt'], 'phony', [], None),
        (['group'], 'phony', ['/s/unknown.txt'], None),
        (['made-from-a-name.txt'], 'CUSTOM_COMMAND', ['/s/unknown.txt'], 'Generating a file'),
        (['made-from-a-group.txt'], 'CUSTOM_COMMAND', ['group'], 'Generating from a group'),
        (['all'], 'phony', ['ComponentParser', 'CommonApiCommonLib_js', 'web-apps/Home_js.stamp',
                            'share/psibase/packages/CommonApi.psi', 'native/all',
                            'CMakeFiles/psibase-tester', 'made-from-a-name.txt'], None),
    ]
    ask, there, step_of = stand_in(statements)

    def run(lines, files=()):
        return findings(build, lines, ask, (lambda path: path in files), step_of)[0]

    def ex(text):
        return EXPLAIN + text

    def ran(count, *names):
        return [f'[{place + 1}/{count}] {name}' for place, name in enumerate(names)]

    # A build with nothing changed, as ninja 1.13.2 printed it of a small build of the same
    # shapes: a sub-build that is asked each time, a target with a command of its own, and
    # what a dry run lists after them. Each reason stands before its step.
    quiet = [
        "ninja: Entering directory `/b'",
        ex(f"output {stamp}build doesn't exist"),
        "[1/5] Performing build step for 'ComponentParser'",
        ex("output CMakeFiles/psibase-tester doesn't exist"),
        '[2/5] Building psitest-rs (the Rust node workspace)',
        ex(f'{stamp}build is dirty'), "[3/5] No install step for 'ComponentParser'",
        ex(f'{parser} is dirty'), '[4/5] Packaging CommonApi',
        ex(f'{stamp}install is dirty'), ex(f'{stamp}build is dirty'),
        "[5/5] Completed 'ComponentParser'",
    ]
    # The same as ninja 1.11 prints it: every reason first, those of the names too. (Read
    # in ninja's source. One line of such a run was seen: the issue's, below.)
    quiet_old = [
        ex(f"output {stamp}build doesn't exist"), ex(f'{stamp}build is dirty'),
        ex(f'{stamp}install is dirty'), ex('CMakeFiles/ComponentParser-complete is dirty'),
        ex('ComponentParser is dirty'), ex(f'{parser} is dirty'),
        ex('share/psibase/packages/CommonApi.psi is dirty'),
        ex("output rust/all of phony edge with no inputs doesn't exist"), ex('rust/all is dirty'),
        ex('native/all is dirty'), ex("output CMakeFiles/psibase-tester doesn't exist"),
        ex('CMakeFiles/psibase-tester is dirty'),
    ] + ran(5, "Performing build step for 'ComponentParser'",
            'Building psitest-rs (the Rust node workspace)',
            "No install step for 'ComponentParser'", 'Packaging CommonApi',
            "Completed 'ComponentParser'")
    # The issue's line, of a build on Linux: the library's statement names a file that its
    # command never writes.
    unwritten = ex(f"output {lib}/dist/index.d.ts doesn't exist")
    library = 'Building the page CommonApiCommonLib_js'
    # The other line of the same fault, of a second build on Linux (ninja 1.13.2): the
    # folder the library is made from is newer than the time ninja kept for the step.
    folder = ex(f'recorded mtime of {page} older than most recent input {lib} '
                '(1798453178747959552 vs 1798453187959952707)')
    newer = ex('recorded mtime of web-apps/Home_js.stamp older than most recent input '
               '/s/packages/user/Home/ui/src/App.tsx (1798453699733027424 vs 1798453773863050000)')
    gone = '/s/packages/user/Home/ui/src/removed.ts'
    cases = [
        ('a build with nothing changed', run(quiet), 0, ''),
        ('a build with nothing changed, as ninja 1.11 prints it', run(quiet_old), 0, ''),
        ('no step at all', run(["ninja: Entering directory `/b'", 'ninja: no work to do.']), 0, ''),
        ('the library names a file its command never writes',
         run(quiet + [unwritten, '[6/6] ' + library]), 1, f'{library}: {unwritten}'),
        ('the same fault after a build that built the library: its folder is newer',
         run(quiet + [folder, '[6/6] ' + library]), 1, f'{library}: {folder}'),
        ('the same as ninja 1.11 prints it: the step is asked',
         run([unwritten, ex(page + ' is dirty')] + quiet_old + ['[6/6] ' + library]), 1,
         f'{library}: {unwritten}'),
        ('a sub-build whose install step has no file either (a real build says so)',
         run(quiet[:6] + [ex(f"output {stamp}install doesn't exist")] + quiet[6:]), 0, ''),
        ('a sub-build that is not on the list',
         run(quiet + [ex("output Other-prefix/src/Other-stamp/Other-build doesn't exist"),
                      "[6/6] Performing build step for 'Other'"]), 1,
         "Performing build step for 'Other': " + EXPLAIN),
        ('a file named like a step of a sub-build, in another place',
         run(quiet + [ex("output ComponentParser-build doesn't exist"), '[6/6] Generating x']),
         1, 'Generating x'),
        ('a file of that name outside the build directory',
         run(quiet + [ex(f"output /s/x/ComponentParser-stamp/ComponentParser-build doesn't exist"),
                      '[6/6] Generating x']), 1, 'Generating x'),
        ('a step of a sub-build by its full path in the build directory',
         run([ex(f"output /b/{stamp}build doesn't exist")] + quiet[2:]), 0, ''),
        ('a sub-build is excused for its missing file and for nothing else',
         run([ex(f'command line changed for {stamp}build')] + quiet[2:]), 1,
         'command line changed for'),
        ('a page whose source is newer than its last build',
         run(quiet + [newer, '[6/6] Building the page Home_js']), 1,
         'Building the page Home_js: ' + newer),
        ('the same as ninja 1.11 prints it',
         run([newer] + quiet_old + ['[6/6] Building the page Home_js']), 1,
         'Building the page Home_js: ' + newer),
        ('a page whose command changed',
         run(quiet + [ex('command line changed for web-apps/Home_js.stamp'),
                      '[6/6] Building the page Home_js']), 1, 'command line changed'),
        ('a page that the log does not know',
         run(quiet + [ex('command line not found in log for web-apps/Home_js.stamp'),
                      '[6/6] Building the page Home_js']), 1, 'not found in log'),
        ("a page whose list of sources is not kept",
         run(quiet + [ex("deps for 'web-apps/Home_js.stamp' are missing"),
                      '[6/6] Building the page Home_js']), 1, 'Building the page Home_js: '),
        ('a source of the last build is gone (ninja 1.13.2 says only that it is dirty)',
         run(quiet + [ex(gone + ' is dirty'), '[6/6] Building the page Home_js']), 1,
         f'Building the page Home_js: {EXPLAIN}{gone} is dirty (nothing makes'),
        ('the same as ninja 1.11 prints it, once',
         run([ex(gone + ' has no in-edge and is missing'), ex(gone + ' is dirty')] + quiet_old
             + ['[6/6] Building the page Home_js']), 1, 'has no in-edge and is missing'),
        ('a step made from a name with nothing behind it',
         run(quiet + [ex('/s/unknown.txt is dirty'), '[6/6] Generating a file']), 1,
         'Generating a file: takes in /s/unknown.txt, a name with nothing behind it'),
        ('the same as ninja 1.11 prints it: the step is found from the name',
         run([ex("output /s/unknown.txt of phony edge with no inputs doesn't exist"),
              ex('/s/unknown.txt is dirty')] + quiet_old + ['[6/6] Generating a file']), 1,
         'Generating a file: takes in /s/unknown.txt'),
        ('a step made from a name that stands for a name with nothing behind it',
         run(quiet + [ex('group is dirty'), '[6/6] Generating from a group']), 1,
         'takes in /s/unknown.txt, a name with nothing behind it'),
        ('a name with no command and no input whose file is there',
         run(quiet + [ex('group is dirty'), '[6/6] Generating from a group'],
             files=('/s/unknown.txt',)), 0, ''),
        ('a reason in words that are not known here',
         run(quiet + [ex('web-apps/Home_js.stamp is of another kind now'),
                      '[6/6] Building the page Home_js']), 1,
         'Building the page Home_js: ' + ex('web-apps/Home_js.stamp is of another kind now')),
        ('a tree that is not built: every step is a finding', run(
            [line for n in range(SHOWN + 5) for line in
             (ex(f"output web-apps/P{n}.stamp doesn't exist"), f'[{n + 1}/45] Building P{n}')]),
         SHOWN + 5, 'Building P44: '),
    ]
    said = findings(build, quiet, ask, there, step_of)[1]
    cases.append(('what was seen names the sub-builds that were asked',
                  [] if 'but 2 sub-builds that are asked each time (ComponentParser '
                  'psibase-tester);' in said else [said], 0, ''))
    each = findings(build, quiet + [unwritten, '[6/6] ' + library], ask, there, step_of)[2]
    cases.append(('the sub-builds that were asked are told apart from a step with a finding',
                  [] if each == ['ComponentParser', 'psibase-tester'] else [str(each)], 0, ''))
    # (where every reason comes first, ninja is asked for the step of the first SHOWN only)
    calls = []
    findings(build, [ex(f"output web-apps/P{n}.stamp doesn't exist") for n in range(SHOWN + 5)]
             + ran(SHOWN + 5, *[f'Building P{n}' for n in range(SHOWN + 5)]), ask, there,
             calls.append)
    cases.append(('ninja is asked for the step of the findings that are printed, no more',
                  [] if len(calls) == SHOWN else [f'{len(calls)} asked'], 0, ''))
    # What ninja prints when it is asked the plain way on a tree with checked lists (seen
    # with ninja 1.13.2): it ends at CMake's own steps. With build.ninja named by its full
    # path those steps are not in the run, and check() refuses a ninja that takes the path
    # for the file of a step.
    plain = [ex('/b/CMakeFiles/VerifyGlobs.cmake_force is dirty'),
             '[0/2] Re-checking globbed directories...',
             ex('/b/CMakeFiles/cmake.verify_globs is dirty'), '[1/2] Re-running CMake...']
    globs = stand_in([(['/b/CMakeFiles/VerifyGlobs.cmake_force'], 'phony', [], None),
                      (['/b/CMakeFiles/cmake.verify_globs'], 'VERIFY_GLOBS',
                       ['/b/CMakeFiles/VerifyGlobs.cmake_force'],
                       'Re-checking globbed directories...'),
                      (['build.ninja'], CONFIGURES, ['/b/CMakeFiles/cmake.verify_globs'],
                       'Re-running CMake...')])
    cases.append(("a dry run that ends at CMake's own steps is no pass",
                  findings(build, plain, *globs)[0], 1,
                  'takes in /b/CMakeFiles/VerifyGlobs.cmake_force'))

    times = {'build.ninja': 50, '/b/cmake_install.cmake': 49, '/s/CMakeLists.txt': 40,
             '/b/CMakeFiles/cmake.verify_globs': 48, '/s/web-apps.cmake': 49}
    written = ['build.ninja', '/b/cmake_install.cmake']
    taken = ['/b/CMakeFiles/cmake.verify_globs', '/s/CMakeLists.txt', '/s/web-apps.cmake']

    def configured(**changed):
        now = dict(times, **changed)
        return configure_findings(written, taken, lambda path: now.get(path))[0]

    cases += [
        ('CMake would not be run again', configured(), 0, ''),
        ('a CMakeLists.txt newer than build.ninja', configured(**{'/s/CMakeLists.txt': 60}), 1,
         '/s/CMakeLists.txt is newer than /b/cmake_install.cmake'),
        ('a file CMake read is newer than one of the files it wrote',
         configured(**{'/s/web-apps.cmake': 50}), 1,
         '/s/web-apps.cmake is newer than /b/cmake_install.cmake'),
        ('two files CMake read are newer: the newest is named',
         configured(**{'/s/web-apps.cmake': 70, '/s/CMakeLists.txt': 60}), 1,
         '/s/web-apps.cmake is newer than /b/cmake_install.cmake, which CMake wrote when it '
         'configured (2 of the files it read are)'),
        ('a list of files CMake keeps checked has changed',
         configured(**{'/b/CMakeFiles/cmake.verify_globs': 51}), 1, 'cmake.verify_globs is newer'),
        ('a file CMake read is gone', configured(**{'/s/web-apps.cmake': None}), 1,
         '/s/web-apps.cmake, which CMake read when it configured, is not there'),
        ('a file CMake writes is gone', configured(**{'/b/cmake_install.cmake': None}), 1,
         '/b/cmake_install.cmake, which CMake writes when it configures, is not there'),
        ('no statement runs CMake again', configure_findings([], taken, times.get)[0], 0, ''),
    ]
    # (`-t query` as ninja 1.13.2 printed it of a page's step, and of a file nothing makes)
    query = ['web-apps/CommonApiCommonLib_js.stamp:', '  input: CUSTOM_COMMAND',
             '    web-apps/yarn-install.stamp', '    | /s/package.json', '    || ComponentParser',
             '  outputs:', '    CommonApiCommonLib_js', '    CMakeFiles/CommonApiCommonLib_js',
             '/s/packages/a b.ts:', '  outputs:']
    wanted = [('CUSTOM_COMMAND', ('web-apps/yarn-install.stamp', '/s/package.json'),
               ('CommonApiCommonLib_js', 'CMakeFiles/CommonApiCommonLib_js')), NOTHING]
    cases.append(('what a query printed is read, without what only has to be there first',
                  [] if queried(query) == wanted else queried(query), 0, ''))
    listed = sorted({name for name, _, _ in ASKED_EACH_TIME + TARGETS_ASKED_EACH_TIME
                     if not asked_each_time(f'{name}-prefix/src/{name}-stamp/{name}-build', build)
                     and not asked_each_time('CMakeFiles/' + name, build)})
    cases.append(('every sub-build on the list is known by its step', listed, 0, ''))
    cases.append(('a sub-build kept in another folder is known by its step', [] if (
        asked_each_time('wasm/catch2/src/wasm-catch2-stamp/wasm-catch2-install', build)
        and asked_each_time('doc-examples/basic-prefix/src/basic-stamp/basic-build', build))
        else ['not known'], 0, ''))
    failed = 0
    for title, found, count, words in cases:
        ok = len(found) == count and (not words or any(words in line for line in found))
        failed += not ok
        print(f"{'ok  ' if ok else 'FAIL'} {title}" + ('' if ok else f': {found}'))
    print(f'{len(cases) - failed} of {len(cases)} cases passed')
    return 1 if failed else 0


def main(arguments):
    if arguments == ['--self-test']:
        return self_test()
    ninja = 'ninja'
    rest = []
    while arguments:
        word = arguments.pop(0)
        if word == '--ninja' and arguments:
            ninja = arguments.pop(0)
        else:
            rest.append(word)
    if len(rest) != 1 or rest[0].startswith('-'):
        sys.stderr.write(__doc__)
        return 2
    return check(rest[0], ninja)


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
