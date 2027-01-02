#!/usr/bin/env python3
"""Whether the modules cargo-psibase builds carry their interface.

usage: psif-section.py SOURCE_DIR CARGO_PSIBASE PSITEST PSIF WORK_DIR [--only NAME]...

Builds each service of the table below into WORK_DIR/target with CARGO_PSIBASE
(and PSITEST as its tester), and holds each module to this. A module an
earlier run left there is removed first: CARGO_PSIBASE keeps a module whose
library has not changed, and this run is to read what this CARGO_PSIBASE makes.

  - its custom sections are service.psif, then table.psif and query.pqls
    where it has them, and no other; they are its last sections;
  - the contents of each are one frame (the magic of
    external/psio/conformance/wasm-section-frame.bin, the size, the bytes);
  - neither the magic of a frame nor the first 64 bytes a frame holds are
    anywhere before the sections, nor in the memory the module's data segments
    make (each segment at its place, zeros between: the packer leaves a
    segment's zeros out, so a copy in memory is not one run of bytes in the
    file);
  - `PSIF extract` gives each section's contents (-o x.psif, --table -o
    x.psif, --query -o x.pqls, and all of them with -o directory/, which it
    leaves with no file of a part the module does not have), and says of a
    part the module does not have that it carries none;
  - `PSIF extract -o x.json` of a part and `PSIF show` of the part's file
    give the same text, and `PSIF show` of the module is the one object of
    those texts;
  - the query schema as GraphQL text is the same from the module (--query -o
    x.graphql) and from the file (`PSIF x.pqls -o x.graphql`), and GraphQL text
    is not made into a schema;
  - the files written beside the module follow from the sections:
    <name>.schema.json is the schema of service.psif with the types and the
    tables of table.psif joined to it, <name>.ui-events.json is the UI events
    of service.psif, and <name>.query.graphql defines every type the text of
    query.pqls defines.

The first module built is then written back without its sections, as a
CARGO_PSIBASE that placed none left it, beside everything else its build left:
the next build must make it again, the same bytes as before. And once more,
for a build whose tester is not there: it must fail and leave neither the
module nor any of the files a build writes beside it.

Where the rows accounts and cpu-limit are both built, the first, which has
tables, and then the second, which has none, are taken into one directory
with `PSIF extract -o directory/`: it must hold the second's parts alone.

Then one line for each module (its size, each section's size) and the count
of modules that carry their interface.

--only NAME: one row of the table; may be given again.
Exit 0: every module built holds. Exit 1: one does not, or was not built.
Exit 2: wrong use.
"""
import json
import os
import subprocess
import sys

TABLE = [
    ('cpu-limit', 'a small service',
     'packages/system/CpuLimit/service-rs/Cargo.toml', None, 'cpu-limit-service.wasm'),
    ('test-contract', 'UI events',
     'rust/Cargo.toml', 'test-contract', 'test-contract.wasm'),
    ('r-producers', 'packed queries',
     'packages/system/Producers/query-service/Cargo.toml', None, 'r-producers.wasm'),
    ('r-tpack', 'queries as text only',
     'rust/Cargo.toml', 'r-tpack', 'r-tpack.wasm'),
    ('accounts', 'a workspace of its own',
     'packages/system/Accounts/service-rs/Cargo.toml', None, 'accounts-service.wasm'),
    ('setcode', 'a workspace of its own',
     'packages/system/SetCode/service-rs/Cargo.toml', None, 'setcode-service.wasm'),
    ('auth-sig', 'a workspace of its own',
     'packages/system/AuthSig/service-rs/Cargo.toml', None, 'auth-sig-service.wasm'),
]

SERVICE, TABLES, QUERY = 'service.psif', 'table.psif', 'query.pqls'
SECTIONS = [SERVICE, TABLES, QUERY]
NONE_OF = {TABLES: 'carries no tables', QUERY: 'carries no query schema'}
FLAG = {SERVICE: [], TABLES: ['--table'], QUERY: ['--query']}
FRAME = 'external/psio/conformance/wasm-section-frame.bin'
MADE = 'wasm32-wasip1/release'


class Wrong(Exception):
    pass


def say(text=''):
    print(text)
    sys.stdout.flush()


def leb(data, at):
    number = 0
    shift = 0
    while True:
        byte = data[at]
        at += 1
        number |= (byte & 0x7f) << shift
        shift += 7
        if byte < 0x80:
            return number, at


def sections(module):
    if module[:8] != b'\0asm\x01\0\0\0':
        raise Wrong('not a wasm module of version 1')
    out = []
    at = 8
    while at < len(module):
        begin = at
        kind = module[at]
        size, at = leb(module, at + 1)
        body = module[at:at + size]
        if len(body) != size:
            raise Wrong('a section is cut short')
        name = None
        if kind == 0:
            length, start = leb(body, 0)
            name = body[start:start + length].decode('utf-8', 'replace')
            body = body[start + length:]
        out.append((kind, name, begin, body))
        at += size
    return out


def memory(found):
    image = bytearray()
    unplaced = []
    for kind, _, _, body in found:
        if kind != 11:
            continue
        count, at = leb(body, 0)
        for _ in range(count):
            flag, at = leb(body, at)
            place = None
            if flag == 2:
                _, at = leb(body, at)
            if flag in (0, 2):
                if body[at] != 0x41:
                    raise Wrong('a data segment is not placed by a constant')
                place, at = leb(body, at + 1)
                if body[at] != 0x0b:
                    raise Wrong('a data segment is not placed by a constant')
                at += 1
            size, at = leb(body, at)
            if place is None:
                unplaced.append(body[at:at + size])
            else:
                image.extend(bytes(max(0, place + size - len(image))))
                image[place:place + size] = body[at:at + size]
            at += size
    return [bytes(image)] + unplaced


def carried(module, magic):
    found = sections(module)
    customs = [name for kind, name, _, _ in found if kind == 0]
    if SERVICE not in customs or customs != [name for name in SECTIONS if name in customs]:
        raise Wrong('its custom sections are %s: not %s, then the others of %s it has'
                    % (customs, SERVICE, SECTIONS))
    last = found[-len(customs):]
    if [name for _, name, _, _ in last] != customs:
        raise Wrong('its custom sections %s are not its last sections' % customs)
    rest = [module[:last[0][2]]] + memory(found)
    if any(magic in part for part in rest):
        raise Wrong('the magic of a frame is in the module before its custom sections, or in '
                    'the memory its data segments make')
    parts = {}
    for _, name, _, contents in last:
        said = int.from_bytes(contents[16:20], 'little')
        if contents[:16] != magic:
            raise Wrong('%s does not begin with the magic of %s' % (name, FRAME))
        if said != len(contents) - 20:
            raise Wrong('the frame of %s says %d bytes follow and the section has %d'
                        % (name, said, len(contents) - 20))
        if any(contents[20:84] in part for part in rest):
            raise Wrong('the bytes framed in %s are also before the custom sections, or in '
                        'the memory the data segments make' % name)
        parts[name] = contents
    return parts


def tool(psif, arguments, cwd, fails=False):
    done = subprocess.run([psif] + arguments, cwd=cwd, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE)
    said = done.stderr.decode('utf-8', 'replace').strip()
    if fails:
        if done.returncode == 0:
            raise Wrong('`psif %s` did not fail' % ' '.join(arguments))
        return said
    if done.returncode != 0:
        raise Wrong('`psif %s` ended with %d: %s' % (' '.join(arguments), done.returncode, said))
    return done.stdout


def read(path):
    with open(path, 'rb') as file:
        return file.read()


def through_the_tool(psif, module, parts, out, cwd):
    texts = {}
    os.makedirs(out, exist_ok=True)
    every = os.path.join(out, 'every') + os.sep
    tool(psif, ['extract', module, '-o', every], cwd)
    if sorted(os.listdir(every)) != sorted(parts):
        raise Wrong('`psif extract -o directory/` left %s for the parts %s'
                    % (sorted(os.listdir(every)), sorted(parts)))
    for name in SECTIONS:
        ending = name[name.index('.'):]
        file = os.path.join(out, 'one' + ending if name != TABLES else 'table' + ending)
        as_json = file + '.json'
        if name not in parts:
            said = tool(psif, ['extract', module] + FLAG[name] + ['-o', file], cwd, fails=True)
            if NONE_OF[name] not in said or name not in said:
                raise Wrong('of the part %s, which the module does not have, `psif` says: %s'
                            % (name, said))
            continue
        tool(psif, ['extract', module] + FLAG[name] + ['-o', file], cwd)
        tool(psif, ['extract', module] + FLAG[name] + ['-o', as_json], cwd)
        if read(file) != parts[name] or read(every + name) != parts[name]:
            raise Wrong('`psif extract` of %s is not the section\'s contents' % name)
        texts[name] = read(as_json)
        if tool(psif, ['show', file], cwd) != texts[name]:
            raise Wrong('`psif show` of the file of %s is not `psif extract -o x.json`' % name)
    whole = b'{"service":' + texts[SERVICE].rstrip(b'\n')
    if TABLES in texts:
        whole += b',"table":' + texts[TABLES].rstrip(b'\n')
    if QUERY in texts:
        whole += b',"query":' + texts[QUERY].rstrip(b'\n')
    if tool(psif, ['show', module], cwd) != whole + b'}\n':
        raise Wrong('`psif show` of the module is not the one object of its parts')
    graphql = None
    if QUERY in parts:
        file = os.path.join(out, 'one.pqls')
        from_module, from_file = os.path.join(out, 'm.graphql'), os.path.join(out, 'f.graphql')
        tool(psif, ['extract', module, '--query', '-o', from_module], cwd)
        tool(psif, [file, '-o', from_file], cwd)
        graphql = read(from_module)
        if not graphql or graphql != read(from_file):
            raise Wrong('the GraphQL text from the module is not the text from the file')
        if json.loads(texts[QUERY]) != graphql.decode('utf-8'):
            raise Wrong('the JSON form of the query schema is not its GraphQL text')
        said = tool(psif, [from_file, '-o', os.path.join(out, 'back.pqls')], cwd, fails=True)
        if 'cannot be made from GraphQL text' not in said:
            raise Wrong('asked to make a schema from GraphQL text, `psif` says: %s' % said)
    return texts, graphql


def beside(texts, graphql, stem):
    schema, ui_events, query = (read(stem + ending) for ending in
                                ('.schema.json', '.ui-events.json', '.query.graphql'))
    service = json.loads(texts[SERVICE])
    whole = service['schema']
    if whole['database']:
        raise Wrong('the schema of %s names tables' % SERVICE)
    if TABLES in texts:
        tables = json.loads(texts[TABLES])
        own = set(entry['name'] for entry in whole['types']['types'])
        if not tables['database']:
            raise Wrong('%s names no table' % TABLES)
        whole['types']['types'] += [entry for entry in tables['types']['types']
                                    if entry['name'] not in own]
        whole['database'] = tables['database']
    written = json.loads(schema)
    if written != whole:
        raise Wrong('the schema file is not the schema of %s with %s joined to it'
                    % (SERVICE, TABLES))
    if bool(written['database']) != (TABLES in texts):
        raise Wrong('the schema file has tables and the module has no %s, or the reverse'
                    % TABLES)
    if ('uiEvents' in service) != bool(ui_events):
        raise Wrong('the UI-events file is %s and %s has %s'
                    % ('not empty' if ui_events else 'empty', SERVICE,
                       'UI events' if 'uiEvents' in service else 'none'))
    if ui_events and not texts[SERVICE].endswith(b',"uiEvents":' + ui_events + b'}\n'):
        raise Wrong('the UI-events file is not the UI events of %s' % SERVICE)
    lines = [line.strip() for line in query.decode('utf-8').split('\n')]
    if graphql is not None:
        defined, written = ([tuple(line.split(' ')[:2]) for line in text
                             if line.split(' ')[0] in ('type', 'scalar', 'union')]
                            for text in (graphql.decode('utf-8').split('\n'), lines))
        if not defined or defined != written:
            raise Wrong('the query file does not define the types %s defines, in its order'
                        % QUERY)
    blocks = sum(1 for line in lines if line.startswith('"""'))
    words = blocks // 2 + sum(1 for line in lines if line.startswith('"')) - blocks
    return ('schema%s%s%s' % (', UI events' if ui_events else '',
                              ', tables' if TABLES in texts else '',
                              ', queries' if query else ''),
            len(query), words)


def main(arguments):
    only = []
    plain = []
    at = 0
    while at < len(arguments):
        if arguments[at] == '--only' and at + 1 < len(arguments):
            only.append(arguments[at + 1])
            at += 2
        else:
            plain.append(arguments[at])
            at += 1
    names = [row[0] for row in TABLE]
    if len(plain) != 5 or any(name not in names for name in only):
        say(__doc__.strip())
        return 2
    top, builder, tester, psif, work = (os.path.abspath(path) for path in plain)
    magic = read(os.path.join(top, FRAME))[:16]
    target = os.path.join(work, 'target')
    started = os.path.join(work, 'started-here')
    os.makedirs(started, exist_ok=True)
    env = dict(os.environ, CARGO_NET_OFFLINE='true')

    def built(name, manifest, package, path, again=False, tester=tester):
        command = [builder, 'build', '--manifest-path', os.path.join(top, manifest),
                   '--target-dir', target, '--psitest', tester]
        if package:
            command += ['-p', package]
        with open(os.path.join(work, name + '.log'), 'ab' if again else 'wb') as out:
            ended = subprocess.run(command, cwd=started, env=env, stdout=out,
                                   stderr=subprocess.STDOUT).returncode
        return ended == 0 and os.path.isfile(path)

    failed = 0
    lines = []
    carry = {}
    rows = [row for row in TABLE if not only or row[0] in only]
    for name, what, manifest, package, made in rows:
        path = os.path.join(target, MADE, made)
        if os.path.isfile(path):
            os.remove(path)
        if not built(name, manifest, package, path):
            say('%s: NOT BUILT (%s)' % (name, os.path.join(work, name + '.log')))
            failed += 1
            continue
        module = read(path)
        try:
            parts = carried(module, magic)
            texts, graphql = through_the_tool(psif, path, parts, os.path.join(work, name),
                                              started)
            has, query_text, words = beside(texts, graphql, path[:-len('.wasm')])
            if name == rows[0][0]:
                first = min(begin for kind, _, begin, _ in sections(module) if kind == 0)
                with open(path, 'wb') as file:
                    file.write(module[:first])
                if not built(name, manifest, package, path, again=True) or read(path) != module:
                    raise Wrong('left without its sections where its build leaves it, the '
                                'module was not made again as it was')
                with open(path, 'wb') as file:
                    file.write(module[:first])
                stem = path[:-len('.wasm')]
                written = [path, path + '.partial', path + '.from'] + [
                    stem + ending for ending in ('.schema.json', '.ui-events.json',
                                                 '.query.graphql')]
                if built(name, manifest, package, path, again=True,
                         tester=os.path.join(work, 'no-tester-here')):
                    raise Wrong('built with a tester that is not there')
                left = [file for file in written if os.path.lexists(file)]
                if left:
                    raise Wrong('a build that could not run its schema generator left %s'
                                % ', '.join(left))
                if not built(name, manifest, package, path, again=True) or read(path) != module:
                    raise Wrong('after a build that failed, the module was not made again as '
                                'it was')
        except (Wrong, IndexError, KeyError, ValueError) as error:
            failed += 1
            say('%s: FAILED\n    %s' % (name, error))
            continue
        carry[name] = (path, parts)
        sizes = ', '.join('%s %d' % (section, len(parts[section])) for section in SECTIONS
                          if section in parts)
        lines.append('%-13s %-22s module %7d bytes; %s; beside it: %s%s'
                     % (name, what, len(module), sizes, has,
                        ' (GraphQL text %d bytes, %d descriptions)' % (query_text, words)
                        if query_text else ''))
    say()
    two = ('accounts', 'cpu-limit')
    if all(name in carry for name in two):
        one = os.path.join(work, 'one-directory') + os.sep
        try:
            for name in two:
                path, parts = carry[name]
                tool(psif, ['extract', path, '-o', one], started)
                if sorted(os.listdir(one)) != sorted(parts):
                    raise Wrong('after %s, `psif extract -o directory/` left %s for the parts %s'
                                % (name, sorted(os.listdir(one)), sorted(parts)))
                if any(read(one + part) != parts[part] for part in parts):
                    raise Wrong('the parts of %s are not its sections\' contents' % name)
            say('one directory for %s, then %s: it holds the parts of %s alone'
                % (two[0], two[1], two[1]))
        except Wrong as error:
            failed += 1
            say('one directory for two modules: FAILED\n    %s' % error)
    else:
        say('one directory for two modules: NOT LOOKED AT (it takes the rows %s and %s)' % two)
    for line in lines:
        say(line)
    say('%d of %d modules carry their interface' % (len(lines), len(rows)))
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
