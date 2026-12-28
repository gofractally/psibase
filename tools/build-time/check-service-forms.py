#!/usr/bin/env python3
"""A build packs one form of each service that has two, and compiles no other.

Thirteen system services are written in C++ and in Rust. cmake/ServiceForms.cmake
lists them, with the form a build packs when nothing else is said, and a build
folder holds one option for each (PSIBASE_FORM_<Name>, rust or cpp;
gofractally/psibase#3523). The form that is not packed is not part of the default
build: no object, no module and no schema of it. The C++ form that is not packed
is built with the tests, by the wasm project's target wasm-tests, unless the list
says that it is NOT BUILT (CPP_NOT_BUILT): its source is then kept in the tree and
no target compiles it.

This reads the list of the tree a build folder was configured from and the
options that folder holds, and asks the configured build what it would build. It
builds nothing. ninja is asked as tools/build-time/check-default-build.py asks
it, by that file's own functions (the lists are the same from ninja 1.11 as from
a later one). It fails, naming each one, when

 1. the list cannot be read as a list: no entry, an entry without its default,
    its crate or its package, REFUSED or CPP_NOT_BUILT without words, a `;` in
    such words (CMake reads one as the end of a word, and would say other words
    than are written), a service or a crate named twice, or two forms that
    would write a module of one name; or an entry says CPP_NOT_BUILT and also
    DEFAULT cpp (the form that is packed is built), REFUSED (one reason is
    said once) or CPP_NODE_TESTS (tests would read a module nothing makes);
 2. the folder's option for a service is missing, is neither rust nor cpp, or is
    a form the list refuses or says is not built; the wasm project was
    configured with another value than the main project; or the folder holds an
    option for a service the list does not have;
 3. the form the folder names is not built by the default build: for the C++
    form, <Name>.wasm and its schema in the wasm project's `all`; for the Rust
    form, <crate>.wasm in the main project's `all`;
 4. anything of the other form is an input of a default build. Of a C++ form: its
    module, an object or the schema generator of its target, its schema, or its
    source (packages/system/<Name>/src/<Name>.cpp, whatever target compiles it)
    in the wasm project's `all`; its module or its schema in the main project's.
    Of a Rust form: what its crate leaves (<crate>.wasm, .schema.json,
    .ui-events.json, .query.graphql in a folder wasm32-wasip1/release) in the
    main project's `all`.
    One thing is let through: with PSIBASE_BUILD_CPP_NODE, the C++ module of a
    service the list marks CPP_NODE_TESTS, with its objects and its source (the
    tests of the node program written in C++ read that module by name). Its
    schema is not let through;
 5. the package of a service (share/psibase/packages/<Package>.psi) is missing;
    no input of it is the module, or the schema, of the form the folder names;
    or an input of it is anything of the other form. (What a package's
    statement waits for is an input of it as well: for a package that names
    `wasm`, every file the main project lists as left by the wasm project's
    build. A C++ module on that list is an input of every such package.)
 6. what the list says of a C++ form that is not packed is not so. Where the
    list does not say CPP_NOT_BUILT: neither the module nor an object of its
    target is an input of the wasm project's `wasm-tests` or `all` (a form
    that no target builds is said in the list, not left to be found). Where
    the list says CPP_NOT_BUILT: anything of that form is an input of the wasm
    project's `wasm-tests` or `wasm-node-tests` (rule 4 holds `all`), or the
    wasm project has a target of its name (<Name>, <Name>-debug) in none of
    them. Nothing is asked for of a form that is not built.

What it cannot see: a module that a test opens from inside, and whether the form
a folder names works on a chain. A form that is not the default is another
program, and the figures kept in the tree are those of the defaults.

usage: check-service-forms.py BUILD_DIR [--ninja NINJA]
       check-service-forms.py --self-test    the rules, on a build made up here

Exit 1: a finding, or BUILD_DIR/wasm holds no build.ninja (the wasm project is
configured by the first build, and only ninja can be asked): nothing was checked
then, and that is no pass.

Python's standard library only.
"""
import importlib.util
import os
import re
import sys

LIST = os.path.join('cmake', 'ServiceForms.cmake')
ENTRY = 'psibase_service_form'
OPTION = 'PSIBASE_FORM_'
FORMS = ('rust', 'cpp')
SAID = {'rust': 'Rust', 'cpp': 'C++'}
# What a crate leaves beside its module (root CMakeLists.txt, cargo_psibase_service).
LEFT = {'.wasm': 'module', '.schema.json': 'schema', '.ui-events.json': 'document',
        '.query.graphql': 'document'}
MADE = ('wasm32-wasip1', 'release')
# An entry of a CMakeCache.txt that is a property of another entry.
PROPERTY = re.compile(r'-(ADVANCED|MODIFIED|STRINGS)$')
PACKAGES = ('share', 'psibase', 'packages')


def asking():
    """The functions of check-default-build.py that ask ninja and read its answers: the one
    copy of them. (Its name is no module's name: it is loaded by its path.)"""
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'check-default-build.py')
    spec = importlib.util.spec_from_file_location('check_default_build', path)
    module = importlib.util.module_from_spec(spec)
    # (nothing is written beside it: a check leaves the tree as it was)
    kept, sys.dont_write_bytecode = sys.dont_write_bytecode, True
    try:
        spec.loader.exec_module(module)
    finally:
        sys.dont_write_bytecode = kept
    return module


ASK = asking()


def arguments(text, at):
    """The arguments of a CMake call from just after its `(`: (the argument, whether it was in
    quotes) for each, to the `)` that ends the call. None when the call does not end."""
    found = []
    while at < len(text):
        char = text[at]
        if char == ')':
            return found
        if char.isspace():
            at += 1
        elif char == '#':
            while at < len(text) and text[at] != '\n':
                at += 1
        elif char == '"':
            word, at = '', at + 1
            while at < len(text) and text[at] != '"':
                if text[at] == '\\' and at + 1 < len(text):
                    at += 1
                word += text[at]
                at += 1
            if at == len(text):
                return None
            found.append((word, True))
            at += 1
        else:
            word = ''
            while at < len(text) and not text[at].isspace() and text[at] not in '()"#':
                word += text[at]
                at += 1
            if at < len(text) and text[at] == '(':
                return None
            found.append((word, False))
    return None


def read_list(text):
    """The entries of the list, each {'name', 'default', 'crate', 'package', 'refused' (the
    words, or '' where the other form can be chosen), 'not_built' (the words, or '' where
    the C++ form is built), 'cpp_node_tests'}, and what is wrong with the list (rule 1), as
    text."""
    services, wrong = [], []
    for call in re.finditer(r'^' + ENTRY + r'\(', text, re.MULTILINE):
        line = text.count('\n', 0, call.start()) + 1
        words = arguments(text, call.end())
        if not words or words[0][1]:
            wrong.append(f'the list, line {line}: an entry that does not end, or has no name')
            continue
        entry = {'name': words[0][0], 'default': '', 'crate': '', 'package': '', 'refused': '',
                 'not_built': '', 'cpp_node_tests': False}
        key, said, given = None, {'REFUSED': [], 'CPP_NOT_BUILT': []}, set()
        for word, quoted in words[1:]:
            if not quoted and word in ('DEFAULT', 'CRATE', 'PACKAGE', 'REFUSED', 'CPP_NOT_BUILT'):
                key = word
                given.add(word)
            elif not quoted and word == 'CPP_NODE_TESTS':
                entry['cpp_node_tests'], key = True, None
            elif key in said:
                said[key].append(word)
            elif key and not entry[key.lower()]:
                entry[key.lower()] = word
            else:
                wrong.append(f"the list, line {line}: {entry['name']} has a word that belongs "
                             f'to nothing: {word}')
        entry['refused'] = ' '.join(said['REFUSED'])
        entry['not_built'] = ' '.join(said['CPP_NOT_BUILT'])
        for keyword, words_of, what in (
                ('REFUSED', entry['refused'], 'refuse a form of'),
                ('CPP_NOT_BUILT', entry['not_built'], 'say why no target builds the C++ form of')):
            if keyword in given and not words_of.strip():
                wrong.append(f"the list, line {line}: {entry['name']} says {keyword} and no "
                             'words why')
            if ';' in words_of:
                wrong.append(f"the list, line {line}: the words that {what} "
                             f"{entry['name']} hold a `;`, which ends a word for CMake")
        if 'CPP_NOT_BUILT' in given:
            for held, why in (
                    (entry['default'] == 'cpp', 'DEFAULT cpp: the form that is packed is built'),
                    ('REFUSED' in given, 'REFUSED: one reason is said once'),
                    (entry['cpp_node_tests'],
                     'CPP_NODE_TESTS: tests would read a module that nothing makes')):
                if held:
                    wrong.append(f"the list, line {line}: {entry['name']} says CPP_NOT_BUILT "
                                 f'and {why}')
        for key in ('default', 'crate', 'package'):
            if not entry[key]:
                wrong.append(f"the list, line {line}: {entry['name']} has no {key.upper()}")
        if entry['default'] and entry['default'] not in FORMS:
            wrong.append(f"the list, line {line}: the default of {entry['name']} is "
                         f"'{entry['default']}', which is neither rust nor cpp")
        services.append(entry)
    if not services:
        wrong.append(f'the list has no entry ({ENTRY}(...) at the start of a line)')
    for key in ('name', 'crate'):
        seen = [entry[key] for entry in services if entry[key]]
        for value in sorted({value for value in seen if seen.count(value) > 1}):
            wrong.append(f'the list names the {key} {value} more than once')
    # (one name is one file where a file system does not tell A from a; what is named twice
    # is said above, once)
    modules = [value.lower() + '.wasm' for key in ('name', 'crate')
               for value in sorted({entry[key] for entry in services if entry[key]})]
    for module in sorted({module for module in modules if modules.count(module) > 1}):
        wrong.append(f'two forms of the list would write a module named {module}')
    return services, wrong


def entries(lines):
    """The entries among the lines of a CMakeCache.txt, {name: value}."""
    values = {}
    for line in lines:
        entry = re.match(r'([A-Za-z_][^:=\s]*)(:[^=]*)?=(.*)$', line.rstrip('\r\n'))
        if entry:
            values[entry.group(1)] = entry.group(3)
    return values


def cached(path):
    """The entries of a CMakeCache.txt, {name: value}."""
    with open(path, encoding='utf-8', errors='replace') as cache:
        return entries(cache)


def options(values):
    """The options of the service forms among the entries of a cache, {service: value}.
    (CMake keeps what an option may be as an entry too, <option>-STRINGS: no option.)"""
    return {name[len(OPTION):]: value for name, value in values.items()
            if name.startswith(OPTION) and not PROPERTY.search(name)}


def of_cpp(lines, base, build, source, name):
    """What some inputs hold of the C++ form of a service: {kind: the lines}. The kinds are
    'module', 'object' (anything of its target's folder of objects), 'schema' (the schema,
    its stamp, its generator and the generator's objects) and 'source'."""
    found = {}
    for line in lines:
        where, parts = ASK.placed(line, base, build, source)
        kind = None
        if where == 'source' and parts == ('packages', 'system', name, 'src', name + '.cpp'):
            kind = 'source'
        elif where == 'build':
            for target in (name, name + '-debug'):
                if parts[-1] == target + '.wasm':
                    kind = 'module'
                elif target + '.dir' in parts[:-1]:
                    kind = 'object'
                elif (parts[-1] in (target + '-schema.json', target + '-schema.json.stamp',
                                    target + '-schema-gen.wasm')
                      or target + '-schema-gen.dir' in parts[:-1]):
                    kind = 'schema'
        if kind:
            found.setdefault(kind, []).append(line)
    return found


def of_rust(lines, base, build, source, crate):
    """What some inputs hold of the Rust form of a service, by what its crate leaves:
    {kind: the lines}, the kinds 'module', 'schema' and 'document'."""
    found = {}
    for line in lines:
        where, parts = ASK.placed(line, base, build, source)
        if where != 'build' or parts[-3:-1] != MADE:
            continue
        for ending, kind in LEFT.items():
            if parts[-1] == crate + ending:
                found.setdefault(kind, []).append(line)
    return found


def findings(services, wrong, outer, inner, cpp_node, build, source, inner_all, outer_all,
             packed, inner_tests, inner_small, targets):
    """Every finding, as text, and a line that sums up a build with none.

    services, wrong: what read_list gave. outer, inner: the options the main project's cache
    and the wasm project's hold, {service: value}. cpp_node: whether the build builds the
    node program written in C++. build, source: absolute paths. inner_all, outer_all: the
    inputs of the wasm project's `all` and of the main project's. packed: for each package
    of the list, the inputs of its file, or None where the build has no such file.
    inner_tests, inner_small: the inputs of the wasm project's `wasm-tests` and
    `wasm-node-tests`, or None where it has no such target. targets: names that are
    targets of the wasm project; of every service whose C++ form the list says is not
    built, <Name> and <Name>-debug were asked.
    """
    wasm = os.path.join(build, 'wasm')
    found = list(wrong)
    with_tests = {ASK.FIXTURE: inner_tests, ASK.SMALL: inner_small}
    for target in sorted(with_tests):
        if with_tests[target] is None:
            found.append(f'the wasm project has no target {target}: what the tests build of a '
                         'C++ form cannot be told')
    in_all = set(inner_all)
    listed = {entry['name'] for entry in services}
    for name in sorted(set(outer) - listed):
        found.append(f"the build folder holds {OPTION}{name}='{outer[name]}', and the list has "
                     f'no service {name}')
    chosen = {}
    for entry in services:
        name, crate, package = entry['name'], entry['crate'], entry['package']
        if entry['default'] not in FORMS or not crate or not package:
            continue
        form = outer.get(name)
        if form is None:
            found.append(f'{name}: the build folder holds no {OPTION}{name}: it was configured '
                         'before the list named the service (configure again)')
            continue
        if form not in FORMS:
            found.append(f"{name}: {OPTION}{name} is '{form}', which is neither rust nor cpp")
            continue
        if form != entry['default'] and entry['refused']:
            found.append(f"{name}: {OPTION}{name} is '{form}', a form the list refuses: "
                         + entry['refused'])
        if form != entry['default'] and entry['not_built']:
            found.append(f"{name}: {OPTION}{name} is '{form}', and the list says that form is "
                         'not built: ' + entry['not_built'])
        if inner.get(name) != form:
            found.append(f"{name}: the main project is configured with '{form}' and the wasm "
                         f"project with '{inner.get(name, 'no value')}' (a build configures "
                         'the wasm project again)')
        chosen[name] = form
        other = FORMS[1 - FORMS.index(form)]
        packs = f'{name}: the build packs the {SAID[form]} form'

        cpp_inner = of_cpp(inner_all, wasm, build, source, name)
        cpp_outer = of_cpp(outer_all, build, build, source, name)
        rust_outer = of_rust(outer_all, build, build, source, crate)
        if form == 'cpp':
            if 'module' not in cpp_inner:
                found.append(f"{packs}, and {name}.wasm is not an input of the wasm project's "
                             '`all`')
            if 'schema' not in cpp_inner:
                found.append(f"{packs}, and the wasm project's `all` generates no schema of "
                             'it')
            for kind in sorted(rust_outer):
                for line in rust_outer[kind]:
                    found.append(f"{packs}, and an input of the main project's `all` is the "
                                 f'{kind} of its Rust form: {line}')
        else:
            if 'module' not in rust_outer:
                found.append(f"{packs}, and {crate}.wasm is not an input of the main project's "
                             '`all`')
            stays = ({'module', 'object', 'source'}
                     if cpp_node and entry['cpp_node_tests'] else set())
            for kind in sorted(set(cpp_inner) - stays):
                for line in cpp_inner[kind]:
                    found.append(f"{packs}, and an input of the wasm project's `all` is of its "
                                 f'C++ form (the {kind}): {line}')
            for kind in sorted(set(cpp_outer) & {'module', 'schema'}):
                for line in cpp_outer[kind]:
                    found.append(f"{packs}, and an input of the main project's `all` is the "
                                 f'{kind} of its C++ form: {line}')
            # What the list says of the C++ form that is not packed (rule 6).
            if entry['not_built']:
                seen = bool(cpp_inner)
                for target in sorted(with_tests):
                    more = of_cpp([line for line in with_tests[target] or [] if line not in in_all],
                                  wasm, build, source, name)
                    for kind in sorted(more):
                        for line in more[kind]:
                            seen = True
                            found.append(f'{name}: the list says its C++ form is not built, and '
                                         f"an input of the wasm project's `{target}` is of it "
                                         f'(the {kind}): {line}')
                if not seen:
                    for target in sorted(set(targets) & {name, name + '-debug'}):
                        found.append(f'{name}: the list says its C++ form is not built, and the '
                                     f'wasm project has a target {target}')
            elif inner_tests is not None:
                built = of_cpp(list(inner_tests) + list(inner_all), wasm, build, source, name)
                if not set(built) & {'module', 'object'}:
                    found.append(f'{name}: the list says the tests build its C++ form, and '
                                 "neither its module nor an object of it is an input of the wasm "
                                 f"project's `{ASK.FIXTURE}` or `all` (a form that no target "
                                 'builds is said in the list: CPP_NOT_BUILT)')

        file = '/'.join(PACKAGES + (package + '.psi',))
        lines = packed.get(package)
        if lines is None:
            found.append(f'{name}: the main project builds no {file}')
            continue
        made = {'cpp': of_cpp(lines, build, build, source, name),
                'rust': of_rust(lines, build, build, source, crate)}
        for kind in ('module', 'schema'):
            if kind not in made[form]:
                found.append(f'{packs}, and no input of {file} is the {kind} of that form')
        for kind in sorted(set(made[other]) & {'module', 'schema', 'document'}):
            for line in made[other][kind]:
                found.append(f'{packs}, and an input of {file} is the {kind} of its '
                             f'{SAID[other]} form: {line}')
    by_form = {form: ' '.join(sorted(name for name, value in chosen.items() if value == form))
               for form in FORMS}
    moved = ' '.join(f"{entry['name']}={chosen[entry['name']]}" for entry in services
                     if chosen.get(entry['name'], entry['default']) != entry['default'])
    unbuilt = ' '.join(sorted(entry['name'] for entry in services if entry['not_built']))
    summary = (f'{len(chosen)} services, each packed in one form, and nothing of its other '
               f"form in the default build; Rust form: {by_form['rust'] or 'none'}; C++ form: "
               f"{by_form['cpp'] or 'none'}; not the default: {moved or 'none'}; C++ form not "
               f"built by any target: {unbuilt or 'none'}")
    return found, summary


def check(build, ninja):
    build = os.path.realpath(build)
    inner = os.path.join(build, 'wasm')
    if not os.path.isfile(os.path.join(inner, 'build.ninja')):
        print(f'check-service-forms: {inner} holds no build.ninja (build first): '
              'nothing was checked')
        return 1
    main = cached(os.path.join(build, 'CMakeCache.txt'))
    if 'CMAKE_HOME_DIRECTORY' not in main:
        print(f'check-service-forms: {build}/CMakeCache.txt names no source directory')
        return 1
    source = os.path.realpath(main['CMAKE_HOME_DIRECTORY'])
    try:
        with open(os.path.join(source, LIST), encoding='utf-8') as file:
            services, wrong = read_list(file.read())
    except OSError as error:
        print(f'check-service-forms: the list could not be read ({error}): nothing was checked')
        return 1
    try:
        inner_all = ASK.inputs(ninja, 'all', inner)
        outer_all = ASK.inputs(ninja, 'all', build)
        packed = {entry['package']: ASK.inputs(
            ninja, '/'.join(PACKAGES + (entry['package'] + '.psi',)), build)
            for entry in services if entry['package']}
        inner_tests = ASK.inputs(ninja, ASK.FIXTURE, inner)
        inner_small = ASK.inputs(ninja, ASK.SMALL, inner)
        # (a name that is no target of the wasm project has no inputs to give)
        targets = {target for entry in services if entry['not_built']
                   for target in (entry['name'], entry['name'] + '-debug')
                   if ASK.inputs(ninja, target, inner) is not None}
    except SystemExit as stop:
        print(f'check-service-forms: {stop}')
        return 1
    if inner_all is None or outer_all is None:
        print('check-service-forms: `ninja -t inputs all` (ninja 1.11 or later) gave no answer: '
              'nothing was checked')
        return 1
    found, summary = findings(
        services, wrong, options(main), options(cached(os.path.join(inner, 'CMakeCache.txt'))),
        main.get('PSIBASE_BUILD_CPP_NODE', '').upper() in ('ON', 'TRUE', 'YES', 'Y', '1'),
        build, source, inner_all, outer_all, packed, inner_tests, inner_small, targets)
    for line in found:
        print(line)
    if found:
        print(f'check-service-forms: {len(found)} findings. A build packs one form of a '
              f'service and compiles no other ({LIST}).')
        return 1
    print(f'check-service-forms: {summary}')
    return 0


def self_test():
    build, source = '/b', '/s'
    # A list of four, as text: K, R and N packed in their Rust form by default, A in its C++
    # form. The C++ form of R is refused, and the tests of the node program written in C++
    # read the C++ modules of K and R. The C++ form of N is not built.
    text = (
        '# psibase_service_form(Ghost DEFAULT cpp CRATE ghost PACKAGE Ghost) in a comment\n'
        'function(psibase_service_form name)\n'
        'endfunction()\n'
        'psibase_service_form(K DEFAULT rust CRATE k-svc PACKAGE K CPP_NODE_TESTS)\n'
        'psibase_service_form(A DEFAULT cpp CRATE a-svc  # its crate\n'
        '    PACKAGE ASvc)\n'
        'psibase_service_form(R DEFAULT rust CRATE r-svc PACKAGE R\n'
        '    CPP_NODE_TESTS\n'
        '    REFUSED "its C++ form lacks (two) things,"\n'
        '            "and \\"more\\"")\n'
        'psibase_service_form(N DEFAULT rust CRATE n-svc PACKAGE N\n'
        '    CPP_NOT_BUILT "its source reads a member"\n'
        '                  "as what it is not")\n')
    listed, wrong = read_list(text)
    crates = {'K': 'k-svc', 'A': 'a-svc', 'R': 'r-svc', 'N': 'n-svc'}
    packages = {'K': 'K', 'A': 'ASvc', 'R': 'R', 'N': 'N'}
    defaults = {'K': 'rust', 'A': 'cpp', 'R': 'rust', 'N': 'rust'}
    target = 'packages/system/rust-services-target/wasm32-wasip1/release'

    def cpp_form(name, schema=True, target_name=None):
        """The wasm project's statements for the C++ form of a service, and what `all` takes
        in of them. target_name: another target that compiles the same source."""
        folder = f'packages/system/{name}'
        made_by = target_name or name
        obj = f'{folder}/CMakeFiles/{made_by}.dir/src/{name}.cpp.obj'
        code = f'/s/{folder}/src/{name}.cpp'
        made = [([f'/b/{made_by}.wasm'], 'CXX_EXECUTABLE_LINKER', [obj]),
                ([obj], 'CXX_COMPILER', [code])]
        default = [f'/b/{made_by}.wasm']
        if schema:
            generator = f'{folder}/{name}-schema-gen.wasm'
            its = f'{folder}/CMakeFiles/{name}-schema-gen.dir/src/{name}.cpp.obj'
            stamp = f'{folder}/{name}-schema.json.stamp'
            made += [([generator], 'CXX_EXECUTABLE_LINKER', [its]), ([its], 'CXX_COMPILER', [code]),
                     ([stamp, f'/b/{name}-schema.json'], 'CUSTOM_COMMAND',
                      [generator, f'/b/{name}.wasm'])]
            default.append(stamp)
        return made, default

    def package(name, form, waits=()):
        """The main project's statements for a service's package, made from one form; or
        from 'both': the module of the C++ form and the schemas of the two. waits: what
        the statement of the package waits for (CMake writes every file the wasm
        project's build is said to leave as an input of a package that names `wasm`)."""
        return [(outs, rule, taken + (list(waits) if outs[0].endswith('.psi') else []))
                for outs, rule, taken in package_of(name, form)]

    def package_of(name, form):
        file = f'share/psibase/packages/{packages[name]}.psi'
        about = f'{packages[name]}/service/{name}.json'
        module, schema = (f'{target}/{crates[name]}{ending}' for ending in ('.wasm',
                                                                             '.schema.json'))
        crate = [([module, schema], 'CUSTOM_COMMAND',
                  [f'/s/packages/system/{name}/service-rs/src/lib.rs'])]
        if form == 'cpp':
            return [([file], 'CUSTOM_COMMAND', [f'{name}.wasm', about]),
                    ([about], 'CUSTOM_COMMAND', [f'{name}-schema.json'])]
        if form == 'both':
            return [([file], 'CUSTOM_COMMAND', [f'{name}.wasm', about]),
                    ([about], 'CUSTOM_COMMAND', [f'{name}-schema.json', schema])] + crate
        return [([file], 'CUSTOM_COMMAND', [module, about]),
                ([about], 'CUSTOM_COMMAND', [schema])] + crate

    def a_build(old=False, values=None, builds=None, packs=None, inner_values=None,
                cpp_node=False, more_inner=(), more_default=(), more_outer=(), more_all=(),
                without=(), no_option=(), lists=(), services=listed, problems=wrong,
                no_tests=(), more_tests=(), more_small=(), tests_target=True):
        """The findings of a made-up build. values: the options its folder holds (the
        defaults where nothing is said). builds, packs: the form of each service that the
        build compiles and that its package is made from (what the options say, where
        nothing is said): a build that does not follow its options is made by these.
        without: packages the build does not have. no_option: services the folder holds no
        option for. lists: files the main project lists as left by the wasm project's build,
        besides those of the C++ forms the build compiles. old: asked as ninja 1.11
        answers. The target wasm-tests builds the C++ module of every service the build
        packs in its Rust form, but of those the list says are not built and those of
        no_tests. more_tests, more_small: what wasm-tests and wasm-node-tests take in
        besides. tests_target: whether the wasm project has a target wasm-tests."""
        values = dict(defaults, **(values or {}))
        builds = dict(values, **(builds or {}))
        packs = dict(values, **(packs or {}))
        values = {name: value for name, value in values.items() if name not in no_option}
        inner, inner_default = list(more_inner), list(more_default)
        outer, outer_default = list(more_outer), list(more_all)
        by_products = ['wasm-prefix/src/wasm-stamp/wasm-build'] + list(lists)
        unbuilt = {entry['name'] for entry in services if entry['not_built']}
        with_tests = list(more_tests)
        for name in sorted(defaults):
            if builds[name] == 'cpp':
                made, default = cpp_form(name)
                inner += made
                inner_default += default
                by_products += [f'{name}.wasm', f'{name}-schema.json']
            elif name not in unbuilt and name not in no_tests:
                made, default = cpp_form(name, schema=False)
                inner += made
                with_tests += default
        inner.append((['wasm-node-tests'], 'phony', list(more_small)))
        if tests_target:
            inner.append((['wasm-tests'], 'phony', with_tests))
        for name in sorted(defaults):
            if name not in without:
                outer += package(name, packs[name], by_products)
                outer_default.append(f'share/psibase/packages/{packages[name]}.psi')
        outer.append((by_products, 'CUSTOM_COMMAND', ['/s/wasm/CMakeLists.txt']))
        ask_inner = ASK.stand_in(inner + [(['all'], 'phony', inner_default)], old)
        ask_outer = ASK.stand_in(outer + [(['all'], 'phony', outer_default)], old)
        packed = {packages[name]: ASK.inputs(
            'ninja', f'share/psibase/packages/{packages[name]}.psi', '/b', ask_outer)
            for name in defaults}
        # (asked of every service here, so that a target of another service's name is seen
        # to be no finding of this one)
        targets = {target for name in defaults for target in (name, name + '-debug')
                   if ASK.inputs('ninja', target, '/b/wasm', ask_inner) is not None}
        return findings(services, problems, values,
                        values if inner_values is None else inner_values, cpp_node, build,
                        source, ASK.inputs('ninja', 'all', '/b/wasm', ask_inner),
                        ASK.inputs('ninja', 'all', '/b', ask_outer), packed,
                        ASK.inputs('ninja', 'wasm-tests', '/b/wasm', ask_inner),
                        ASK.inputs('ninja', 'wasm-node-tests', '/b/wasm', ask_inner),
                        targets)[0]

    def a_list(more):
        return read_list(text + more)[1]

    k_cpp, k_default = cpp_form('K')
    k_bare, k_bare_default = cpp_form('K', schema=False)
    r_bare, r_bare_default = cpp_form('R', schema=False)
    k_again, k_again_default = cpp_form('K', schema=False, target_name='KNotPreinitialized')
    n_bare, n_bare_default = cpp_form('N', schema=False)
    n_other, n_other_default = cpp_form('N', schema=False, target_name='NOther')
    a_rust = package('A', 'rust')[2:]
    cases = [
        ('the list is read: four entries, a comment and the definition left out',
         wrong + [name for name in ('K', 'A', 'R', 'N')
                  if name not in [entry['name'] for entry in listed]]
         + ([] if len(listed) == 4 else ['not four']), 0, ''),
        ('the words that say a C++ form is not built are read as one sentence, and only '
         'where they stand',
         [] if [entry['not_built'] for entry in listed]
         == ['', '', '', 'its source reads a member as what it is not']
         and not listed[3]['refused'] else [str(listed)], 0, ''),
        ('the words of a refusal are read as one sentence, quotes and brackets in them',
         [] if listed[2]['refused'] == 'its C++ form lacks (two) things, and "more"'
         else [listed[2]['refused']], 0, ''),
        ('a word after `#` is no argument, and CPP_NODE_TESTS is read where it stands',
         [] if (listed[1]['crate'], listed[1]['package'], listed[1]['cpp_node_tests'],
                listed[0]['cpp_node_tests'], listed[2]['cpp_node_tests'])
         == ('a-svc', 'ASvc', False, True, True) else [str(listed)], 0, ''),
        ('a list with no entry', read_list('# nothing\n')[1], 1, 'the list has no entry'),
        ('an entry without its default', a_list('psibase_service_form(X CRATE x-svc PACKAGE X)\n'),
         1, 'X has no DEFAULT'),
        ('an entry without its crate',
         a_list('psibase_service_form(X DEFAULT cpp PACKAGE X)\n'), 1, 'X has no CRATE'),
        ('an entry without its package',
         a_list('psibase_service_form(X DEFAULT cpp CRATE x-svc)\n'), 1, 'X has no PACKAGE'),
        ('a default that is neither form',
         a_list('psibase_service_form(X DEFAULT both CRATE x-svc PACKAGE X)\n'), 1,
         "the default of X is 'both'"),
        ('an entry with a word that belongs to nothing',
         a_list('psibase_service_form(X DEFAULT cpp rust CRATE x-svc PACKAGE X)\n'), 1,
         'belongs to nothing: rust'),
        ('an entry that does not end', a_list('psibase_service_form(X DEFAULT cpp\n'), 1,
         'does not end'),
        ('a refusal with a `;` in its words', a_list(
            'psibase_service_form(X DEFAULT cpp CRATE x-svc PACKAGE X REFUSED "one; two")\n'),
         1, 'the words that refuse a form of X hold a `;`'),
        ('a refusal without words', a_list(
            'psibase_service_form(X DEFAULT cpp CRATE x-svc PACKAGE X REFUSED)\n'),
         1, 'X says REFUSED and no words why'),
        ('a C++ form said to be not built, without words', a_list(
            'psibase_service_form(X DEFAULT rust CRATE x-svc PACKAGE X CPP_NOT_BUILT "")\n'),
         1, 'X says CPP_NOT_BUILT and no words why'),
        ('a C++ form said to be not built, with a `;` in the words', a_list(
            'psibase_service_form(X DEFAULT rust CRATE x-svc PACKAGE X CPP_NOT_BUILT "a; b")\n'),
         1, 'the words that say why no target builds the C++ form of X hold a `;`'),
        ('a C++ form that is the default, said to be not built', a_list(
            'psibase_service_form(X DEFAULT cpp CRATE x-svc PACKAGE X CPP_NOT_BUILT "why")\n'),
         1, 'X says CPP_NOT_BUILT and DEFAULT cpp'),
        ('a C++ form refused and said to be not built', a_list(
            'psibase_service_form(X DEFAULT rust CRATE x-svc PACKAGE X REFUSED "one"\n'
            '    CPP_NOT_BUILT "two")\n'), 1, 'X says CPP_NOT_BUILT and REFUSED'),
        ('a C++ form that tests of the C++ node read, said to be not built', a_list(
            'psibase_service_form(X DEFAULT rust CRATE x-svc PACKAGE X CPP_NODE_TESTS\n'
            '    CPP_NOT_BUILT "why")\n'), 1, 'X says CPP_NOT_BUILT and CPP_NODE_TESTS'),
        ('a service named twice',
         a_list('psibase_service_form(K DEFAULT cpp CRATE k2 PACKAGE K2)\n'), 1,
         'the name K more than once'),
        ('a crate named twice',
         a_list('psibase_service_form(X DEFAULT cpp CRATE k-svc PACKAGE X)\n'), 1,
         'the crate k-svc more than once'),
        ("a crate with the name of a service's folder: two forms, one module name",
         a_list('psibase_service_form(X DEFAULT cpp CRATE a PACKAGE X)\n'), 1,
         'a module named a.wasm'),
        ('what is wrong with the list is a finding of a build',
         a_build(problems=['the list names the crate k-svc more than once']), 1,
         'more than once'),
    ]
    for old, ninja in ((False, 'ninja 1.12 or later'), (True, 'ninja 1.11')):
        cases += [
            (f'a build at the defaults, asked of {ninja}', a_build(old), 0, ''),
            (f'a build that packs the C++ form of K, asked of {ninja}',
             a_build(old, values={'K': 'cpp'}), 0, ''),
            (f'a build that packs the Rust form of A, asked of {ninja}',
             a_build(old, values={'A': 'rust'}), 0, ''),
            # (the module, its object, its source, and three of its schema)
            (f'both forms of K are compiled: the build before the list, asked of {ninja}',
             a_build(old, more_inner=k_cpp, more_default=k_default), 6,
             'is of its C++ form (the object): packages/system/K/CMakeFiles/K.dir/src/K.cpp.obj'),
            (f'the C++ module of K alone in the default build, asked of {ninja}',
             a_build(old, more_inner=k_bare, more_default=k_bare_default), 3,
             'is of its C++ form (the module): /b/K.wasm'),
            (f'the options name the C++ form of K and the build goes on packing the Rust '
             f'form, asked of {ninja}', a_build(old, values={'K': 'cpp'}, builds={'K': 'rust'},
                                              packs={'K': 'rust'}), 8,
             'K: the build packs the C++ form, and K.wasm is not an input'),
        ]
    k_moved = a_build(values={'K': 'cpp'}, builds={'K': 'rust'}, packs={'K': 'rust'})
    cases += [
        ('and each part of that is said: no schema of the C++ form', k_moved, 8,
         "the wasm project's `all` generates no schema of it"),
        ('the Rust module still built', k_moved, 8,
         f"an input of the main project's `all` is the module of its Rust form: {target}/k-svc"),
        ('the package not made from the form the options name', k_moved, 8,
         'no input of share/psibase/packages/K.psi is the module of that form'),
        ('the package made from the other form', k_moved, 8,
         'an input of share/psibase/packages/K.psi is the schema of its Rust form'),
        ('the source of the C++ form compiled by another target of the default build',
         a_build(more_inner=k_again, more_default=k_again_default), 1,
         'is of its C++ form (the source): /s/packages/system/K/src/K.cpp'),
        ('the schema of a C++ form that is not packed, generated all the same',
         a_build(more_inner=k_cpp, more_default=k_default[1:]), 6, '(the schema)'),
        ('the C++ form that is packed has no schema in the default build',
         a_build(builds={'A': 'rust'}, more_inner=cpp_form('A', schema=False)[0],
                 more_default=['/b/A.wasm'],
                 more_outer=[(['A.wasm', 'A-schema.json'], 'CUSTOM_COMMAND', [])],
                 packs={'A': 'cpp'}), 1, "A: the build packs the C++ form, and the wasm "
         "project's `all` generates no schema"),
        ('the C++ form that is packed is not built by the wasm project',
         a_build(builds={'A': 'rust'},
                 more_outer=[(['A.wasm', 'A-schema.json'], 'CUSTOM_COMMAND', [])],
                 packs={'A': 'cpp'}), 2, "A.wasm is not an input of the wasm project's `all`"),
        ('the Rust module of a service packed in its C++ form, built by the default build',
         a_build(more_outer=a_rust, more_all=[f'{target}/a-svc.wasm']), 1,
         "A: the build packs the C++ form, and an input of the main project's `all` is the "
         'module of its Rust form'),
        # (and the schema of the Rust form is then an input of the main `all` too)
        ('a package made from both forms', a_build(packs={'A': 'both'}), 2,
         'an input of share/psibase/packages/ASvc.psi is the schema of its Rust form'),
        ('a package made from the C++ module where the Rust form is packed',
         a_build(packs={'K': 'cpp'},
                 more_outer=package('K', 'rust')[2:] + [
                     (['K.wasm', 'K-schema.json'], 'CUSTOM_COMMAND', [])],
                 more_all=[f'{target}/k-svc.wasm']), 6,
         'an input of share/psibase/packages/K.psi is the module of its C++ form: K.wasm'),
        ('a file named as a crate names its module, in a folder that is no crate\'s',
         a_build(more_outer=[(['kept/a-svc.wasm'], 'CUSTOM_COMMAND', ['/s/x.txt'])],
                 more_all=['kept/a-svc.wasm']), 0, ''),
        # (an input of the main `all`, and of the package of K, which waits for that build)
        ('the main project lists a C++ module as left by the wasm build, and its service is '
         'packed in the Rust form', a_build(lists=['K.wasm', 'K-schema.json']), 4,
         'K: the build packs the Rust form, and an input of share/psibase/packages/K.psi is '
         'the module of its C++ form: K.wasm'),
        ('a build without the package of a service', a_build(without=['R']), 2,
         'R: the main project builds no share/psibase/packages/R.psi'),
        ('an option that is neither form', a_build(values={'A': 'c++'}), 1,
         "A: PSIBASE_FORM_A is 'c++', which is neither rust nor cpp"),
        ('a folder with no option for a service of the list', a_build(no_option=['R']), 1,
         'R: the build folder holds no PSIBASE_FORM_R'),
        ('a form the list refuses, held by the folder all the same',
         a_build(values={'R': 'cpp'}), 1,
         "R: PSIBASE_FORM_R is 'cpp', a form the list refuses: its C++ form lacks (two)"),
        ('the wasm project configured with another value than the main project',
         a_build(values={'K': 'cpp'}, inner_values=defaults), 1,
         "K: the main project is configured with 'cpp' and the wasm project with 'rust'"),
        ('the wasm project configured with no value',
         a_build(inner_values={'K': 'rust', 'A': 'cpp', 'N': 'rust'}), 1,
         "R: the main project is configured with 'rust' and the wasm project with 'no value'"),
        ('an option for a service the list does not have', a_build(values={'Z': 'rust'},
                                                                    inner_values=defaults),
         1, "the build folder holds PSIBASE_FORM_Z='rust', and the list has no service Z"),
        # The node program written in C++: the modules its tests read stay.
        ('with the C++ node, the C++ modules its tests read are in the default build',
         a_build(cpp_node=True, more_inner=k_bare + r_bare,
                 more_default=k_bare_default + r_bare_default), 0, ''),
        ('without it they are not', a_build(more_inner=k_bare + r_bare,
                                            more_default=k_bare_default + r_bare_default),
         6, 'R: the build packs the Rust form'),
        ('with the C++ node, the schema of such a module is still not generated',
         a_build(cpp_node=True, more_inner=k_cpp, more_default=k_default), 3,
         'is of its C++ form (the schema)'),
        ('with the C++ node, a service its tests do not read is held as before', a_build(
            cpp_node=True, services=[dict(entry, cpp_node_tests=False) for entry in listed],
            more_inner=k_bare, more_default=k_bare_default), 3, '(the module): /b/K.wasm'),
        # What the list says of a C++ form that is not packed (rule 6).
        ('the list says the tests build the C++ form of K, and no target builds it',
         a_build(no_tests=['K']), 1,
         "K: the list says the tests build its C++ form, and neither its module nor an object "
         "of it is an input of the wasm project's `wasm-tests` or `all`"),
        ('the same of two services, each said', a_build(no_tests=['K', 'R']), 2,
         'R: the list says the tests build its C++ form'),
        ('with the C++ node, a module that is in the default build is built',
         a_build(cpp_node=True, no_tests=['K', 'R'], more_inner=k_bare + r_bare,
                 more_default=k_bare_default + r_bare_default), 0, ''),
        ('a module the tests build under the name of its link step: an object of the target '
         'is enough', a_build(no_tests=['R'], more_inner=[
             (['packages/system/R/R-prestart.wasm'], 'CXX_EXECUTABLE_LINKER', [r_bare[0][2][0]]),
             r_bare[1]], more_tests=['packages/system/R/R-prestart.wasm']), 0, ''),
        ('a C++ form the build packs is not asked for in the tests',
         a_build(values={'K': 'cpp'}, no_tests=['K']), 0, ''),
        ('the wasm project has no target wasm-tests', a_build(tests_target=False), 1,
         'the wasm project has no target wasm-tests'),
        ('nothing is asked for of a C++ form that is not built', a_build(no_tests=['N']), 0, ''),
        ('the C++ form that is not built, built with the tests all the same',
         a_build(more_inner=n_bare, more_tests=n_bare_default), 3,
         "N: the list says its C++ form is not built, and an input of the wasm project's "
         '`wasm-tests` is of it (the module): /b/N.wasm'),
        ('and its object and its source are said too',
         a_build(more_inner=n_bare, more_tests=n_bare_default), 3,
         '`wasm-tests` is of it (the source): /s/packages/system/N/src/N.cpp'),
        ('its source compiled by a target of another name, for the tests',
         a_build(more_inner=n_other, more_tests=n_other_default), 1,
         '`wasm-tests` is of it (the source): /s/packages/system/N/src/N.cpp'),
        ('built by the small target of the node tests',
         a_build(more_inner=n_bare, more_small=n_bare_default), 3,
         "an input of the wasm project's `wasm-node-tests` is of it (the object)"),
        # (rule 4 says it of `all`, once: the module, its object and its source)
        ('built by the default build', a_build(more_inner=n_bare, more_default=n_bare_default),
         3, "N: the build packs the Rust form, and an input of the wasm project's `all` is of "
         'its C++ form (the module): /b/N.wasm'),
        ('built by the default build and by the tests: said once, of the default build',
         a_build(more_inner=n_bare, more_default=n_bare_default, more_tests=n_bare_default),
         3, "N: the build packs the Rust form, and an input of the wasm project's `all`"),
        ('a target of its name that the tests build: what it makes is said, not its name',
         a_build(more_inner=n_bare + [(['N'], 'phony', n_bare_default)],
                 more_tests=n_bare_default), 3, '`wasm-tests` is of it (the object)'),
        ('a target of its name that the default build builds: the same',
         a_build(more_inner=n_bare + [(['N'], 'phony', n_bare_default)],
                 more_default=n_bare_default), 3, 'is of its C++ form (the source)'),
        ('a target of its name that neither the default build nor the tests build',
         a_build(more_inner=n_bare + [(['N'], 'phony', n_bare_default)]), 1,
         'N: the list says its C++ form is not built, and the wasm project has a target N'),
        ('the same of its debug target', a_build(more_inner=[
            (['N-debug'], 'phony', ['/b/N-debug.wasm']),
            (['/b/N-debug.wasm'], 'CXX_EXECUTABLE_LINKER', [])]), 1,
         'the wasm project has a target N-debug'),
        ('a target of another service has that name in no way', a_build(more_inner=[
            (['K'], 'phony', ['/b/K.wasm'])]), 0, ''),
        ('the folder holds the form that the list says is not built',
         a_build(values={'N': 'cpp'}), 1,
         "N: PSIBASE_FORM_N is 'cpp', and the list says that form is not built: its source "
         'reads a member as what it is not'),
    ]
    values = entries(['PSIBASE_FORM_K:STRING=cpp\n', '// a comment\n', '# another\n', '\n',
                      'PSIBASE_FORM_K-STRINGS:INTERNAL=rust;cpp\n',
                      'PSIBASE_FORM_A:UNINITIALIZED=rust\n', 'PSIBASE_BUILD_CPP_NODE:BOOL=OFF\n',
                      'CMAKE_HOME_DIRECTORY:INTERNAL=/s\n', 'PSIBASE_FORM_R=x=y\n'])
    cases.append(('the options are read from the text of a cache',
                  [] if options(values) == {'K': 'cpp', 'A': 'rust', 'R': 'x=y'}
                  and values['CMAKE_HOME_DIRECTORY'] == '/s' else [str(values)], 0, ''))
    failed = 0
    for title, found, count, words in cases:
        ok = len(found) == count and (not words or any(words in line for line in found))
        failed += not ok
        print(f"{'ok  ' if ok else 'FAIL'} {title}" + ('' if ok else f': {found}'))
    print(f'{len(cases) - failed} of {len(cases)} cases passed')
    return 1 if failed else 0


def main(words):
    if words == ['--self-test']:
        return self_test()
    ninja, rest = 'ninja', []
    while words:
        word = words.pop(0)
        if word == '--ninja' and words:
            ninja = words.pop(0)
        else:
            rest.append(word)
    if len(rest) != 1 or rest[0].startswith('-'):
        sys.stderr.write(__doc__)
        return 2
    return check(rest[0], ninja)


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
