// What if-build-needed.mjs counts among a page's sources, on a made-up tree:
//
//   node --test packages/if-build-needed.test.mjs
//
// The script and build.shared.mjs are copied into a tree of their own (the
// script finds the tree from its own place), with three pages: one that
// takes PSIO's TypeScript by its path in the tree, as a page's
// pql-prepared.vite.ts does; one that depends on the workspace `psio` (the
// run time the build writes); and one with neither. A page's "build" writes
// its dist and adds a line to a record outside the page, so a test reads
// how often the page was built. No build of the repository is needed.
//
// The cases at the end are of a page whose build compiles Rust: its crate
// links libraries of the tree by path, and the page is built from their
// files too; and of what a build writes where sources are (a folder named
// as an output, a *.tsbuildinfo file), which is read as no source
// (gofractally/psibase#3404).
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));

let tree;
before(() => {
    // (By its real path: the script names its inputs from the directory it runs in, which the system gives resolved.)
    tree = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'if-build-needed-')));
});
after(() => {
    fs.rmSync(tree, { recursive: true, force: true });
});

const write = (root, file, text) => {
    const to = path.join(root, file);
    fs.mkdirSync(path.dirname(to), { recursive: true });
    fs.writeFileSync(to, text);
};

// A tree of its own for one test: the two scripts, what every yarn page
// shares, PSIO's TypeScript (unless `psio` is false), the run time the
// build writes from it (unless `runtime` is false) and the three pages.
function made({ psio = true, runtime = true } = {}) {
    const root = fs.mkdtempSync(path.join(tree, 't-'));
    fs.mkdirSync(path.join(root, 'packages'));
    for (const script of ['if-build-needed.mjs', 'build.shared.mjs']) {
        fs.copyFileSync(path.join(here, script), path.join(root, 'packages', script));
    }
    write(root, 'packages/user/CommonApi/common/packages/common-lib/src/index.ts', 'export {};\n');
    write(root, 'packages/user/CommonApi/common/packages/common-lib/dist/common-lib.js', 'export {};\n');
    write(root, 'packages/shared-ui/index.ts', 'export {};\n');
    for (const shared of ['vite.shared.ts', 'tsconfig.json', 'tsconfig.app.json', 'tsconfig.base.json', 'tsconfig.node.json', 'eslint.config.mjs']) {
        write(root, `packages/${shared}`, '\n');
    }
    for (const project of ['package.json', 'yarn.lock', '.yarnrc.yml']) write(root, project, '{}\n');
    if (psio) {
        write(root, 'external/psio/js/src/index.ts', 'export const pin = 1;\n');
        write(root, 'external/psio/js/src/pql/prepared.ts', 'export const prepared = 1;\n');
    }
    // The page that takes PSIO's TypeScript by path, in its build configuration only.
    write(root, 'packages/user/Taker/ui/package.json', '{}\n');
    write(root, 'packages/user/Taker/ui/src/main.ts', 'export const page = "taker";\n');
    write(
        root,
        'packages/user/Taker/ui/pql-prepared.vite.ts',
        'import { loadSchema, prepareArtifact } from "../../../../external/psio/js/src/index";\nexport { loadSchema, prepareArtifact };\n',
    );
    if (runtime) {
        write(root, 'packages/psio-pql-runtime/dist/pql-runtime.js', 'export const runtime = 1;\n');
        write(root, 'packages/psio-pql-runtime/dist/pql-errors.js', 'export const errors = 1;\n');
    }
    // The page that takes PSIO as the workspace dependency `psio` (the run time alone), and names no path of it.
    write(root, 'packages/user/Runtime/ui/package.json', '{ "dependencies": { "psio": "workspace:*" } }\n');
    write(root, 'packages/user/Runtime/ui/src/main.ts', 'import { runtime } from "psio/pql-runtime";\nexport const page = runtime;\n');
    // The page that has nothing of PSIO's.
    write(root, 'packages/user/Plain/ui/package.json', '{}\n');
    write(root, 'packages/user/Plain/ui/src/main.ts', 'export const page = "plain";\n');
    return root;
}

// Runs the script for `page` as its package.json does; answers how often the page has been built so far
// (with `refused`, what the script said when it ended in an error). With `stopped` the build is one that
// was stopped midway: it empties dist, writes a part of it and ends in an error, and so must the script.
// What the script printed the last time run() started it: a case that fails says with it why the page was built.
let said = '';

// `at` is where the page is in the tree, `args` what the page's build line names before the command, and
// `build` a command to run in place of the one here (it adds its line to the same record).
function run(root, page, { ownSources = false, depfile, refused = false, stopped = false, at = `packages/user/${page}/ui`, args = [], build } = {}) {
    const dir = path.join(root, at);
    const record = path.join(root, `built-${page}`);
    build ??= stopped
        ? `node -e "const fs=require('fs');fs.rmSync('dist',{recursive:true,force:true});fs.mkdirSync('dist');fs.writeFileSync('dist/part.js','x');process.exit(1)"`
        : `node -e "const fs=require('fs');fs.mkdirSync('dist',{recursive:true});fs.writeFileSync('dist/index.html','x');fs.appendFileSync(process.argv[1],'built\\n')" "${record}"`;
    const env = { ...process.env };
    delete env.PSIREBUILD;
    delete env.PSIBASE_BUILD_DEPFILE;
    delete env.PSIBASE_BUILD_DEPFILE_TARGET;
    if (depfile) {
        env.PSIBASE_BUILD_DEPFILE = depfile;
        env.PSIBASE_BUILD_DEPFILE_TARGET = 'page.stamp';
    }
    const done = spawnSync(
        process.execPath,
        [path.join(root, 'packages/if-build-needed.mjs'), ...(ownSources ? ['--own-sources'] : []), ...args, build],
        { cwd: dir, env, encoding: 'utf-8' },
    );
    said = done.stdout + done.stderr;
    if (refused) {
        assert.notEqual(done.status, 0, `the script built ${page}:\n${done.stdout}`);
        return done.stdout + done.stderr;
    }
    assert.equal(done.status, stopped ? 1 : 0, `the script ${stopped ? 'did not end in the error of the build of' : 'failed for'} ${page}:\n${done.stdout}\n${done.stderr}`);
    return fs.existsSync(record) ? fs.readFileSync(record, 'utf-8').split('\n').filter(Boolean).length : 0;
}

test('the pin of external/psio moves: a page that takes its TypeScript by path is built again, once', () => {
    const root = made();
    assert.equal(run(root, 'Taker'), 1);
    assert.equal(run(root, 'Taker'), 1, 'nothing changed, and the page was built again');
    // The pin moves: a file of PSIO's TypeScript has other content; no file of the page has.
    write(root, 'external/psio/js/src/pql/prepared.ts', 'export const prepared = 2;\n');
    assert.equal(run(root, 'Taker'), 2, 'the page kept the bundle it built from the pin before');
    assert.equal(run(root, 'Taker'), 2, 'the page was built a second time for one move of the pin');
});

test('a file that comes to PSIO\'s TypeScript, or leaves it, builds that page again', () => {
    const root = made();
    assert.equal(run(root, 'Taker'), 1);
    write(root, 'external/psio/js/src/added.ts', 'export const added = 1;\n');
    assert.equal(run(root, 'Taker'), 2, 'a file added to external/psio/js/src went unseen');
    fs.rmSync(path.join(root, 'external/psio/js/src/added.ts'));
    assert.equal(run(root, 'Taker'), 3, 'a file removed from external/psio/js/src went unseen');
});

test('a page with nothing of PSIO\'s is not built again when the pin moves', () => {
    const root = made();
    assert.equal(run(root, 'Plain'), 1);
    write(root, 'external/psio/js/src/index.ts', 'export const pin = 2;\n');
    assert.equal(run(root, 'Plain'), 1, 'a page that takes nothing of PSIO was built again for its pin');
});

test('a page that depends on the workspace `psio` is built again when the pin moves, before and after the run time is written again', () => {
    const root = made();
    assert.equal(run(root, 'Runtime'), 1);
    assert.equal(run(root, 'Runtime'), 1, 'nothing changed, and the page was built again');
    // The pin moves; the build has not written the run time again yet.
    write(root, 'external/psio/js/src/pql/prepared.ts', 'export const prepared = 2;\n');
    assert.equal(run(root, 'Runtime'), 2, 'the pin moved and the page was not built again');
    assert.equal(run(root, 'Runtime'), 2);
    // The build writes the run time from the new pin: each of its two files is a source of the page.
    write(root, 'packages/psio-pql-runtime/dist/pql-errors.js', 'export const errors = 2;\n');
    assert.equal(run(root, 'Runtime'), 3, 'pql-errors.js was written again and the page kept its bundle');
    write(root, 'packages/psio-pql-runtime/dist/pql-runtime.js', 'export const runtime = 2;\n');
    assert.equal(run(root, 'Runtime'), 4, 'pql-runtime.js was written again and the page kept its bundle');
    assert.equal(run(root, 'Runtime'), 4);
});

test('a page that does not depend on `psio` is not built again when the run time is written again', () => {
    const root = made();
    assert.equal(run(root, 'Plain'), 1);
    assert.equal(run(root, 'Taker'), 1);
    write(root, 'packages/psio-pql-runtime/dist/pql-runtime.js', 'export const runtime = 2;\n');
    assert.equal(run(root, 'Plain'), 1);
    assert.equal(run(root, 'Taker'), 1, 'a page that takes PSIO by path, and not the run time, was built again for the run time');
});

test('a page that depends on `psio` is refused while the run time has not been built, and built where only external/psio is not there', () => {
    const noRuntime = made({ runtime: false });
    assert.match(run(noRuntime, 'Runtime', { refused: true }), /Source directory does not exist: .*psio-pql-runtime\/dist\/pql-runtime\.js/);
    assert.equal(fs.existsSync(path.join(noRuntime, 'built-Runtime')), false, 'the page was built with no run time to bundle');
    const noPsio = made({ psio: false });
    assert.equal(run(noPsio, 'Runtime'), 1);
    assert.equal(run(noPsio, 'Runtime'), 1);
});

test('a page built from its own directory alone (--own-sources) follows the same rule', () => {
    const root = made();
    assert.equal(run(root, 'Taker', { ownSources: true }), 1);
    assert.equal(run(root, 'Plain', { ownSources: true }), 1);
    write(root, 'external/psio/js/src/index.ts', 'export const pin = 2;\n');
    assert.equal(run(root, 'Taker', { ownSources: true }), 2);
    assert.equal(run(root, 'Plain', { ownSources: true }), 1);
});

test('the list written for the build system has PSIO\'s files for the page that takes them, and for no other', () => {
    const root = made();
    const listed = (page) => {
        const depfile = path.join(root, `${page}.d`);
        run(root, page, { depfile });
        return fs.readFileSync(depfile, 'utf-8');
    };
    const psio = path.join(root, 'external/psio/js/src');
    const taker = listed('Taker');
    assert.match(taker, /^page\.stamp: /);
    for (const input of [psio, path.join(psio, 'index.ts'), path.join(psio, 'pql'), path.join(psio, 'pql/prepared.ts')]) {
        assert.ok(taker.includes(` ${input} `) || taker.includes(` ${input}\n`), `${input} is not on the page's list:\n${taker}`);
    }
    const plain = listed('Plain');
    assert.ok(!plain.includes('external/psio'), 'PSIO\'s files are on the list of a page that takes none of them');
    assert.ok(!plain.includes('psio-pql-runtime'), 'the run time is on the list of a page that does not depend on it');
    const dependent = listed('Runtime');
    const dist = path.join(root, 'packages/psio-pql-runtime/dist');
    for (const input of [psio, path.join(psio, 'pql/prepared.ts'), path.join(dist, 'pql-runtime.js'), path.join(dist, 'pql-errors.js')]) {
        assert.ok(dependent.includes(` ${input} `) || dependent.includes(` ${input}\n`), `${input} is not on the dependent page's list:\n${dependent}`);
    }
});

test('a page that names the path where external/psio is not there is built, and then left alone', () => {
    const root = made({ psio: false });
    assert.equal(run(root, 'Taker'), 1);
    assert.equal(run(root, 'Taker'), 1);
});

test('a page whose build was stopped midway is built again, also when its sources are again those of the last whole build', () => {
    const root = made();
    const source = 'packages/user/Plain/ui/src/main.ts';
    const first = fs.readFileSync(path.join(root, source), 'utf-8');
    assert.equal(run(root, 'Plain'), 1);
    // The sources become others (another branch in the same source folder); the build of those starts and is stopped.
    write(root, source, 'export const page = "another";\n');
    assert.equal(run(root, 'Plain', { stopped: true }), 1);
    assert.deepEqual(fs.readdirSync(path.join(root, 'packages/user/Plain/ui/dist')), ['part.js']);
    // The sources are again, to the byte, what the page was last built whole from.
    write(root, source, first);
    assert.equal(run(root, 'Plain'), 2, 'the dist that a stopped build left was taken as whole');
    assert.equal(run(root, 'Plain'), 2, 'nothing changed, and the page was built again');
});

// A page whose build compiles Rust (gofractally/psibase#3404).
//
// Its crate (wasm/, in the page) links libraries of the tree by path. cargo
// writes, beside the module it builds, a dep-info file: one rule, the
// module, then every file the module was compiled from, by full path. The
// page's build line names that file to the script (--rust-dep-info).

// Where cargo builds the module of the made-up page's crate, and where it then writes the dep-info file.
const MODULE = 'wasm/target/wasm32-wasip1/release/page.wasm';
const depInfoOf = (module) => module.replace(/\.wasm$/, '.d');

// Stands for such a page's build. Run in the page's directory:
//
//   node build.cjs <module> <list> <record> [<folder>] [<generated>]
//
// For cargo, it writes <module> and, beside it and named as cargo names it, the dep-info file: the files named
// in <list>, one a line, and before them a file that a build script writes, anew and with other content at
// every build (cargo lists those too, from the crate's target folder). With no <list> it writes no dep-info
// file. For the tool that transpiles the module, it writes a file into <folder>, where one is given, anew
// and with other content at every build. For the tool that generates a crate's bindings before cargo compiles
// (src/bindings.rs, a file git ignores, among the crate's own sources), it writes <generated>, where one is
// given, from the wit file of that crate (wit/world.wit, beside src): other bytes when that file is other, the
// same when it is the same. Cargo compiles the bindings with the crate, so the dep-info file lists them too.
// For the bundler, it writes dist. Then it adds a line to <record>.
const STAND_IN = String.raw`
const fs = require('fs');
const path = require('path');
const [built, list, record, folder, generated] = process.argv.slice(2);
if (generated) {
    const world = fs.readFileSync(path.join(path.dirname(generated), '../wit/world.wit'), 'utf-8');
    fs.writeFileSync(generated, '// Generated. DO NOT EDIT!\n/* from:\n' + world + '*/\n');
}
const made = path.resolve(path.dirname(built), 'build/out/made.rs');
fs.mkdirSync(path.dirname(made), { recursive: true });
fs.writeFileSync(built, 'module');
fs.writeFileSync(made, '// written by the build of ' + process.hrtime.bigint() + '\n');
if (fs.existsSync(list)) {
    const files = [made, ...(generated ? [path.resolve(generated)] : []), ...fs.readFileSync(list, 'utf-8').split('\n').filter(Boolean)];
    const written = (file) => file.replace(/ /g, '\\ ');
    fs.writeFileSync(built.replace(/\.wasm$/, '.d'), written(path.resolve(built)) + ': ' + files.map(written).join(' ') + '\n');
}
if (folder) {
    fs.mkdirSync(folder, { recursive: true });
    fs.writeFileSync(path.join(folder, 'page.js'), '// transpiled by the build of ' + process.hrtime.bigint() + '\n');
}
fs.mkdirSync('dist', { recursive: true });
fs.writeFileSync('dist/index.html', 'x');
fs.appendFileSync(record, 'built\n');
`;

// Adds such a page to a made tree, its crate with the wit file a tool generates the crate's bindings from, and
// what the crate is compiled from beside its own file: a library of the tree's (rust/lib, of the workspace
// rust/), one of whose files has a space in its name; a file the library's build script asks to be told of,
// which is not there; and a crate of a registry, outside the tree. rust/other is a crate the page does not
// link. Answers those files' full paths, `list` (the file the stand-in takes what it lists from), `depInfo`
// and `made` (the two files the stand-in writes beside the module).
function rustPage(root, { page = 'Rust', at = `packages/user/${page}/ui`, module = MODULE } = {}) {
    write(root, `${at}/package.json`, '{}\n');
    write(root, `${at}/src/main.ts`, 'export const page = "rust";\n');
    write(root, `${at}/wasm/Cargo.toml`, '[package]\nname = "page"\n\n[dependencies]\nlib = { path = "../../../../../rust/lib" }\ndep = "1.0.0"\n');
    write(root, `${at}/wasm/Cargo.lock`, '# dep 1.0.0, by its checksum\n');
    write(root, `${at}/wasm/src/lib.rs`, 'pub fn page() { lib::library() }\n');
    write(root, `${at}/wasm/wit/world.wit`, 'package made:page;\n\nworld page {\n    export run: func();\n}\n');
    write(root, 'rust/Cargo.toml', '[workspace]\nmembers = ["lib", "other"]\n\n[workspace.dependencies]\nserde = "1"\n');
    write(root, 'rust/lib/Cargo.toml', '[package]\nname = "lib"\n\n[dependencies]\nserde.workspace = true\n');
    write(root, 'rust/lib/src/lib.rs', '#[path = "deep/two words.rs"]\nmod deep;\npub fn library() {}\n');
    write(root, 'rust/lib/src/deep/two words.rs', 'pub fn deep() {}\n');
    write(root, 'rust/other/Cargo.toml', '[package]\nname = "other"\n');
    write(root, 'rust/other/src/lib.rs', 'pub fn other() {}\n');
    const registry = `registry-of-${path.basename(root)}/dep-1.0.0/src/lib.rs`;
    write(tree, registry, 'pub fn dep() {}\n');
    write(root, 'stand-in/build.cjs', STAND_IN);
    const files = {
        own: path.join(root, at, 'wasm/src/lib.rs'),
        lib: path.join(root, 'rust/lib/src/lib.rs'),
        spaced: path.join(root, 'rust/lib/src/deep/two words.rs'),
        absent: path.join(root, 'rust/lib/settings.toml'),
        registry: path.join(tree, registry),
    };
    const list = path.join(root, `stand-in/listed-${page}`);
    fs.writeFileSync(list, Object.values(files).join('\n') + '\n');
    return {
        ...files,
        other: path.join(root, 'rust/other/src/lib.rs'),
        list,
        depInfo: path.join(root, at, depInfoOf(module)),
        made: path.join(root, at, path.dirname(module), 'build/out/made.rs'),
    };
}

// The stand-in as the build command of `page` (with `folder`, one that transpiles the module into that folder;
// with `generated`, one that writes that file among the crate's sources), and the script run for the made-up
// page 'Rust' as its build line would.
const rustBuild = (root, page, module = MODULE, folder = '', generated = '') =>
    `"${process.execPath}" "${path.join(root, 'stand-in/build.cjs')}" "${module}" "${path.join(root, `stand-in/listed-${page}`)}" "${path.join(root, `built-${page}`)}" "${folder}" "${generated}"`;
const runRust = (root, options = {}) =>
    run(root, 'Rust', { args: ['--rust-dep-info', depInfoOf(MODULE)], build: rustBuild(root, 'Rust'), ...options });

test('a page whose build compiles Rust is built again when a file of a library its crate links by path changes, once', () => {
    const root = made();
    const { lib, spaced } = rustPage(root);
    assert.equal(runRust(root), 1);
    assert.equal(runRust(root), 1, 'nothing changed, and the page was built again');
    // A file of the library has other content; no file of the page has.
    fs.writeFileSync(lib, '#[path = "deep/two words.rs"]\nmod deep;\npub fn library() { deep::deep() }\n');
    assert.equal(runRust(root), 2, 'the page kept the module it built from the library before');
    assert.equal(runRust(root), 2, 'the page was built a second time for one change of the library');
    fs.writeFileSync(spaced, 'pub fn deep() -> u8 { 1 }\n');
    assert.equal(runRust(root), 3, 'a file whose name has a space, written `\\ ` in the dep-info file, went unread');
    assert.equal(runRust(root), 3);
});

test('such a page is left alone when nothing changed, when only the time of a file changed, and when a file its crate is not compiled from changed', () => {
    const root = made();
    const { lib, registry, other } = rustPage(root);
    assert.equal(runRust(root), 1);
    assert.equal(runRust(root), 1, 'nothing changed, and the page was built again');
    const later = new Date(Date.now() + 60_000);
    fs.utimesSync(lib, later, later);
    assert.equal(runRust(root), 1, 'only the time of a library file changed, and the page was built again');
    // Which version of a registry's crate is built is in the crate's Cargo.lock, in the page: its files are no source.
    fs.writeFileSync(registry, 'pub fn dep() -> u8 { 2 }\n');
    assert.equal(runRust(root), 1, 'a file outside the tree was read as a source');
    fs.writeFileSync(other, 'pub fn other() -> u8 { 2 }\n');
    assert.equal(runRust(root), 1, 'a crate the page does not link was read as its source');
});

test('the list written for the build system names what the crate was compiled from outside the page, from the first build on', () => {
    const root = made();
    const { lib, spaced, absent, registry, other, depInfo, made: madeByBuild } = rustPage(root);
    const depfile = path.join(root, 'Rust.d');
    const listed = () => {
        runRust(root, { depfile });
        return fs.readFileSync(depfile, 'utf-8');
    };
    // (A space in a name is written `\ ` in this list too.)
    const names = (list, file) => [' ', '\n'].some((end) => list.includes(` ${file.replace(/ /g, '\\ ')}${end}`));
    for (const [when, list] of [['the run that built the page', listed()], ['a run that built nothing', listed()]]) {
        for (const file of [lib, spaced, path.join(root, 'rust/lib/Cargo.toml'), path.join(root, 'rust/Cargo.toml')]) {
            assert.ok(names(list, file), `${file} is not on the list after ${when}:\n${list}`);
        }
        // The dep-info file is read to decide, and so is on the list; no step makes it before this one.
        assert.ok(names(list, depInfo), `the dep-info file is not on the list after ${when}:\n${list}`);
        // A file that is not there is not named (the step would start at every build): the folder it would come to is.
        assert.ok(!names(list, absent) && names(list, path.dirname(absent)), `${absent}: not as it should be on the list after ${when}:\n${list}`);
        for (const file of [registry, other, path.join(root, 'rust/other/Cargo.toml'), madeByBuild]) {
            assert.ok(!names(list, file), `${file} is on the list after ${when}:\n${list}`);
        }
    }
    assert.equal(fs.readFileSync(path.join(root, 'built-Rust'), 'utf-8'), 'built\n');
});

test('a Cargo.toml above a file the crate is compiled from is a source: the library\'s own and its workspace\'s', () => {
    const root = made();
    rustPage(root);
    assert.equal(runRust(root), 1);
    // A feature of a dependency is in no .rs file.
    write(root, 'rust/lib/Cargo.toml', '[package]\nname = "lib"\n\n[dependencies]\nserde = { workspace = true, features = ["rc"] }\n');
    assert.equal(runRust(root), 2, 'the library\'s Cargo.toml changed and the page kept its module');
    // The version the library asks for is in its workspace's Cargo.toml (`workspace = true`).
    write(root, 'rust/Cargo.toml', '[workspace]\nmembers = ["lib", "other"]\n\n[workspace.dependencies]\nserde = "2"\n');
    assert.equal(runRust(root), 3, 'the Cargo.toml of the library\'s workspace changed and the page kept its module');
    write(root, 'rust/other/Cargo.toml', '[package]\nname = "other"\nversion = "2.0.0"\n');
    assert.equal(runRust(root), 3, 'the Cargo.toml of a crate the page does not link was read as its source');
});

test('a build that ran and left no dep-info file ends in an error that says so, and is not taken for done', () => {
    const root = made();
    const { list } = rustPage(root);
    const files = fs.readFileSync(list);
    // (With no list the stand-in writes no dep-info file: the build line names a file cargo does not write.)
    fs.rmSync(list);
    assert.match(
        runRust(root, { refused: true }),
        /Error: the build ended and there is no dep-info file at wasm\/target\/wasm32-wasip1\/release\/page\.d \(--rust-dep-info\)/,
    );
    assert.equal(fs.readFileSync(path.join(root, 'built-Rust'), 'utf-8'), 'built\n', 'the build did not run');
    fs.writeFileSync(list, files);
    assert.equal(runRust(root), 2, 'a build that left no dep-info file was taken for done');
    assert.equal(runRust(root), 2);
});

test('what the crate is compiled from changes with a build: a file that comes to it is a source from that build on, a file that leaves it is none', () => {
    const root = made();
    const { own, lib, spaced, absent, list } = rustPage(root);
    assert.equal(runRust(root), 1);
    // The library gets a module: a file of it changes, and cargo lists one more.
    const added = path.join(root, 'rust/lib/src/added.rs');
    fs.writeFileSync(added, 'pub fn added() {}\n');
    fs.writeFileSync(lib, '#[path = "deep/two words.rs"]\nmod deep;\nmod added;\npub fn library() {}\n');
    fs.appendFileSync(list, `${added}\n`);
    assert.equal(runRust(root), 2);
    assert.equal(runRust(root), 2, 'the file that build was the first to list was not recorded with it');
    fs.writeFileSync(added, 'pub fn added() -> u8 { 1 }\n');
    assert.equal(runRust(root), 3, 'a file the crate came to be compiled from is no source');
    // The library loses a module: cargo lists one less.
    fs.writeFileSync(lib, 'mod added;\npub fn library() {}\n');
    fs.writeFileSync(list, [own, lib, added, absent].join('\n') + '\n');
    assert.equal(runRust(root), 4);
    assert.equal(runRust(root), 4, 'the file that build listed no more was missed and the page built again');
    fs.writeFileSync(spaced, 'pub fn deep() -> u8 { 2 }\n');
    assert.equal(runRust(root), 4, 'a file the crate is no more compiled from is still a source');
    // The file the library's build script asked to be told of comes to be there.
    fs.writeFileSync(absent, 'setting = 1\n');
    assert.equal(runRust(root), 5, 'a listed file that was not there came, and the page kept its module');
    assert.equal(runRust(root), 5);
});

test('a build that leaves a dep-info file of another place ends in an error: no list of another tree\'s files is taken for this page\'s', () => {
    const root = made();
    rustPage(root);
    // What a tree that was copied with its target folder holds, where cargo did not write the file anew: every
    // path in it is of the tree it came from, and none is under this one.
    const rewrite = `"${process.execPath}" -e "const fs=require('fs');const [file,here,there]=process.argv.slice(1);fs.writeFileSync(file,fs.readFileSync(file,'utf-8').split(here).join(there))"`;
    const build = `${rustBuild(root, 'Rust')} && ${rewrite} "${depInfoOf(MODULE)}" "${root}" "${path.join(tree, 'the-tree-it-came-from')}"`;
    assert.match(runRust(root, { refused: true, build }), /Error: the build ended and wasm\/target\/wasm32-wasip1\/release\/page\.d was written in another place/);
    assert.equal(runRust(root), 2, 'a build that left the list of another tree was taken for done');
    assert.equal(runRust(root), 2);
});

test('a folder the build line names as an output is no source of the page, whatever its name: what a build writes there starts no other build', () => {
    const root = made();
    const { lib } = rustPage(root);
    // As the admin page's line does (wasm:wasm-transpiled): the crate's folder is named as a source, and the
    // folder the module is transpiled into as an output. The stand-in writes that folder at every build.
    const folder = 'made-from-the-module';
    const depfile = path.join(root, 'Rust.d');
    const runPaired = () =>
        runRust(root, { args: ['--rust-dep-info', depInfoOf(MODULE), `wasm:${folder}`], build: rustBuild(root, 'Rust', MODULE, folder), depfile });
    assert.equal(runPaired(), 1);
    assert.equal(runPaired(), 1, 'what the first build wrote into its output folder was read as a source of the page');
    fs.writeFileSync(lib, '#[path = "deep/two words.rs"]\nmod deep;\npub fn library() { deep::deep() }\n');
    assert.equal(runPaired(), 2, 'the page kept the module it built from the library before');
    assert.equal(runPaired(), 2, 'the page was built a second time for one change of the library: the first of the two wrote its output folder anew');
    const page = path.join(root, 'packages/user/Rust/ui');
    const list = fs.readFileSync(depfile, 'utf-8');
    for (const output of [folder, 'dist']) {
        assert.ok(!list.includes(path.join(page, output)), `${output}, a folder the build writes, is on the list written for the build system:\n${list}`);
    }
    assert.ok(list.includes(` ${path.join(page, 'wasm/src/lib.rs')} `), `the crate's own file is not on the list:\n${list}`);
});

test('the admin page, by its own build line: it is built again when a library its crate links by path changes', () => {
    // The line as it is in the tree: what it names to the script, and the module its command has transpiled.
    const line = JSON.parse(fs.readFileSync(path.join(here, 'local/XAdmin/ui/package.json'), 'utf-8')).scripts.build;
    const [, named, command] = /^node \S*\/if-build-needed\.mjs (.*?) '(.*)'$/.exec(line) ?? [];
    const module = /jco transpile (\S+\.wasm) /.exec(command ?? '')?.[1];
    const transpiled = / -o (\S+) /.exec(command ?? '')?.[1];
    assert.ok(module && transpiled, `the admin page's build line is not as this test reads it:\n${line}`);
    const root = made();
    const at = 'packages/local/XAdmin/ui';
    const { lib } = rustPage(root, { page: 'XAdmin', at, module });
    // The stand-in writes the folder the line's command transpiles into, as the command does: it is not there
    // before the first build, and it is other after every build. And it writes the crate's bindings, as the
    // line's cargo-component does: wasm/src/bindings.rs is in no checkout (git ignores it), so the first build
    // of a tree is the one that brings it (gofractally/psibase#3542).
    const runAdmin = () =>
        run(root, 'XAdmin', {
            at,
            args: named.split(' ').filter(Boolean),
            build: rustBuild(root, 'XAdmin', module, transpiled, 'wasm/src/bindings.rs'),
        });
    assert.equal(runAdmin(), 1);
    assert.equal(runAdmin(), 1, `nothing changed, and the admin page was built again: what its build wrote was read as its source. The script said:\n${said}`);
    fs.writeFileSync(lib, '#[path = "deep/two words.rs"]\nmod deep;\npub fn library() { deep::deep() }\n');
    assert.equal(runAdmin(), 2, 'the admin page kept the module it built from the library before');
    assert.equal(runAdmin(), 2, 'the admin page was built a second time for one change of the library');
});

test('the cargo settings above a page that names a dep-info file are its sources; a page that names none is not built for them', () => {
    const root = made();
    rustPage(root);
    // What rustup and cargo take for a build that is started in the page: the files of these names in the
    // folders above it, up to the tree's root.
    const above = ['packages/rust-toolchain.toml', 'packages/.cargo/config.toml', 'rust-toolchain'];
    // In no folder above the page: cargo, started in the page, reads neither.
    const elsewhere = ['packages/system/rust-toolchain.toml', 'rust/.cargo/config.toml'];
    for (const file of [...above, ...elsewhere]) write(root, file, '# as it was\n');
    const depfile = path.join(root, 'Rust.d');
    assert.equal(runRust(root), 1);
    assert.equal(run(root, 'Plain'), 1);
    above.forEach((file, changed) => {
        write(root, file, '# another compiler, or another setting\n');
        assert.equal(runRust(root, { depfile }), 2 + changed, `${file} changed and the page kept its module`);
        assert.equal(runRust(root, { depfile }), 2 + changed, `the page was built a second time for one change of ${file}`);
    });
    const list = fs.readFileSync(depfile, 'utf-8');
    for (const file of above) {
        assert.ok(list.includes(` ${path.join(root, file)} `), `${file} is not on the list written for the build system:\n${list}`);
    }
    for (const file of elsewhere) {
        write(root, file, '# another compiler, or another setting\n');
        assert.equal(runRust(root, { depfile }), 4, `${file}, in no folder above the page, was read as its source`);
        assert.ok(!fs.readFileSync(depfile, 'utf-8').includes(path.join(root, file)), `${file} is on the list written for the build system`);
    }
    assert.equal(run(root, 'Plain'), 1, 'a page that names no dep-info file was built for the settings of cargo');
});

test('a *.tsbuildinfo file is what a build writes and no source: one that comes, or changes, in a folder a page is built from builds nothing', () => {
    const root = made();
    const depfile = path.join(root, 'Plain.d');
    const runPlain = () => run(root, 'Plain', { depfile });
    assert.equal(runPlain(), 1);
    // `tsc -b` writes one beside a tsconfig.json that names no other place for it: the shared library's build
    // does, into the library's folder, which every page is built from; a page's own build can, into the page.
    const written = ['packages/user/CommonApi/common/packages/common-lib/tsconfig.tsbuildinfo', 'packages/user/Plain/ui/tsconfig.tsbuildinfo'];
    for (const file of written) {
        write(root, file, '{"version":"5.9.3"}\n');
        assert.equal(runPlain(), 1, `${file} came, and the page was built again`);
        write(root, file, '{"version":"5.9.3","errors":true}\n');
        assert.equal(runPlain(), 1, `${file} changed, and the page was built again`);
    }
    const list = fs.readFileSync(depfile, 'utf-8');
    assert.ok(!list.includes('.tsbuildinfo'), `a *.tsbuildinfo file is on the list written for the build system:\n${list}`);
    // A source beside it is read as before.
    write(root, 'packages/user/CommonApi/common/packages/common-lib/src/index.ts', 'export const changed = 1;\n');
    assert.equal(runPlain(), 2, 'a source of the shared library changed and the page kept its bundle');
});

// What a build writes among its own sources (gofractally/psibase#3542). The build of this made-up page writes
// src/made-by-the-build.ts, the same bytes every time, as a tool that generates code before a compiler runs does.
const writesASource = (root) =>
    `node -e "const fs=require('fs');fs.writeFileSync('src/made-by-the-build.ts','export const made = 1;\\n');fs.mkdirSync('dist',{recursive:true});fs.writeFileSync('dist/index.html','x');fs.appendFileSync(process.argv[1],'built\\n')" "${path.join(root, 'built-Plain')}"`;

test('a file the build writes into a folder of its own sources is recorded with that build: the step started again builds nothing', () => {
    const root = made();
    const depfile = path.join(root, 'Plain.d');
    const runPlain = () => run(root, 'Plain', { build: writesASource(root), depfile });
    const written = path.join(root, 'packages/user/Plain/ui/src/made-by-the-build.ts');
    assert.equal(fs.existsSync(written), false);
    assert.equal(runPlain(), 1);
    assert.equal(fs.existsSync(written), true, 'the build did not write its file');
    assert.equal(runPlain(), 1, `nothing changed, and the page was built again at the step's second start. The script said:\n${said}`);
    assert.match(said, /Not building; No source changes\./);
    // It is read to decide from then on, so the build system is told of it.
    assert.ok(fs.readFileSync(depfile, 'utf-8').includes(` ${written} `), 'the file the build wrote is not on the list written for the build system');
    assert.equal(runPlain(), 1);
});

test('a real change where a build writes still builds the page: a file added to the folder after the build, a source changed, a source removed', () => {
    const root = made();
    const runPlain = () => run(root, 'Plain', { build: writesASource(root) });
    assert.equal(runPlain(), 1);
    // By a person, after the build ended: in the same folder the build writes into.
    write(root, 'packages/user/Plain/ui/src/added-by-hand.ts', 'export const added = 1;\n');
    assert.equal(runPlain(), 2, `a file that came to a source folder after the build was taken for one the build wrote. The script said:\n${said}`);
    assert.equal(runPlain(), 2);
    write(root, 'packages/user/Plain/ui/src/added-by-hand.ts', 'export const added = 2;\n');
    assert.equal(runPlain(), 3, 'a source changed and the page kept its bundle');
    fs.rmSync(path.join(root, 'packages/user/Plain/ui/src/added-by-hand.ts'));
    assert.equal(runPlain(), 4, 'a source was removed and the page kept its bundle');
    assert.equal(runPlain(), 4);
});

test('an output folder that is removed, or emptied, after a build: the page is built, and the folder that held it is on the list for the build system', () => {
    const root = made();
    rustPage(root);
    // Two output folders, as the admin page's line has: dist, and the one the line's pair names.
    const folder = 'made-from-the-module';
    const page = path.join(root, 'packages/user/Rust/ui');
    const depfile = path.join(root, 'Rust.d');
    const runPaired = () =>
        runRust(root, { args: ['--rust-dep-info', depInfoOf(MODULE), `wasm:${folder}`], build: rustBuild(root, 'Rust', MODULE, folder), depfile });
    assert.equal(runPaired(), 1);
    assert.equal(runPaired(), 1);
    // An output folder is not on the list (it is no source). The folder that holds it is: its time changes
    // when a folder is removed from it, and the build system starts the step.
    const list = fs.readFileSync(depfile, 'utf-8');
    assert.ok(list.includes(` ${page} `), `the page's folder, which holds both output folders, is not on the list:\n${list}`);
    fs.rmSync(path.join(page, folder), { recursive: true });
    assert.equal(runPaired(), 2, `the folder the pair names as an output was removed and the page was not built. The script said:\n${said}`);
    assert.match(said, /Building \(made-from-the-module folder missing or empty\)/);
    assert.equal(runPaired(), 2);
    fs.rmSync(path.join(page, 'dist'), { recursive: true });
    assert.equal(runPaired(), 3, `dist was removed and the page was not built. The script said:\n${said}`);
    fs.rmSync(path.join(page, 'dist/index.html'));
    assert.equal(runPaired(), 4, `dist was emptied and the page was not built. The script said:\n${said}`);
    assert.equal(runPaired(), 4);
});

test('a file that comes to a folder of shared sources while a page is built is not taken for the page\'s own: the page is built for it', () => {
    const root = made();
    // Another step, or a person, writes into packages/shared-ui while this page's build runs (here the page's
    // command does it, which the script cannot tell from that). The build may have read the file or not.
    const build = `node -e "const fs=require('fs');fs.writeFileSync('../../../shared-ui/came-meanwhile.ts','export {};\\n');fs.mkdirSync('dist',{recursive:true});fs.writeFileSync('dist/index.html','x');fs.appendFileSync(process.argv[1],'built\\n')" "${path.join(root, 'built-Plain')}"`;
    const runPlain = () => run(root, 'Plain', { build });
    assert.equal(runPlain(), 1);
    assert.equal(runPlain(), 2, `a file that came to a shared folder during the build was recorded as if the page's build had written it. The script said:\n${said}`);
    assert.match(said, /Rebuilding \(source files changed\):\n +\.\.\/\.\.\/\.\.\/shared-ui\/came-meanwhile\.ts/);
    assert.equal(runPlain(), 2, 'the page was built a second time for one file');
});

test('the admin page\'s build line builds its crate from the lock file in the tree, and does not write it (--locked)', () => {
    const page = path.join(here, 'local/XAdmin/ui');
    const line = JSON.parse(fs.readFileSync(path.join(page, 'package.json'), 'utf-8')).scripts.build;
    const [, , command] = /^node \S*\/if-build-needed\.mjs (.*?) '(.*)'$/.exec(line) ?? [];
    // Each step of the line that starts cargo, with the folder it is started in (the line moves by `cd`).
    let folder = page;
    const cargo = [];
    const throughTheWrapper = /^\S*\/tools\/without-machine-paths\.sh \S+ /;
    for (const part of (command ?? '').split('&&').map((part) => part.trim())) {
        const step = part.replace(throughTheWrapper, '');
        if (step.startsWith('cd ')) folder = path.resolve(folder, step.slice(3).trim());
        else if (/^cargo\b/.test(step)) cargo.push({ step, folder });
    }
    assert.ok(cargo.length, `the admin page's build line is not as this test reads it:\n${line}`);
    for (const { step, folder: startedIn } of cargo) {
        // The crate's Cargo.lock is a tracked file and a source of the page: a build that may write it changes
        // the tree it is built from, and builds other versions than the tree names.
        assert.ok(fs.existsSync(path.join(startedIn, 'Cargo.lock')), `\`${step}\` is started where no Cargo.lock is`);
        assert.ok(step.split(' ').includes('--locked'), `\`${step}\` may write the crate's Cargo.lock: it does not name --locked`);
    }
});

// What a tool of the build generates (gofractally/psibase#3542): a crate's bindings, src/bindings.rs, which
// cargo-component writes from the crate's wit files before cargo compiles the crate. No checkout has the file,
// and every build writes it again. The stand-in writes it from wit/world.wit, so the build that follows a
// change of that file writes other bindings than the build before it.
const BINDINGS = 'wasm/src/bindings.rs';
const WIT = 'wasm/wit/world.wit';
const OTHER_WORLD = (name) => `package made:${name};\n\nworld ${name} {\n    export run: func();\n    export stop: func();\n}\n`;

test('a crate\'s bindings, which a tool of the build generates, are no source: a build that followed a change of their wit file wrote other ones, and the step started again builds nothing', () => {
    const root = made();
    rustPage(root);
    const page = path.join(root, 'packages/user/Rust/ui');
    const depfile = path.join(root, 'Rust.d');
    const runGenerating = () => runRust(root, { build: rustBuild(root, 'Rust', MODULE, '', BINDINGS), depfile });
    assert.equal(runGenerating(), 1);
    assert.equal(runGenerating(), 1, `nothing changed, and the page was built again. The script said:\n${said}`);
    const before = fs.readFileSync(path.join(page, BINDINGS), 'utf-8');
    // The wit file is a source: the page is built, and that build writes the bindings anew, with other bytes.
    fs.writeFileSync(path.join(page, WIT), OTHER_WORLD('page'));
    assert.equal(runGenerating(), 2, 'the wit file the bindings are generated from changed and the page kept its module');
    assert.notEqual(fs.readFileSync(path.join(page, BINDINGS), 'utf-8'), before, 'the build did not write other bindings');
    assert.equal(
        runGenerating(),
        2,
        `nothing changed since the build, and the page was built again: the bindings that build generated were read as a source. The script said:\n${said}`,
    );
    assert.match(said, /Not building; No source changes\./);
    // Not read to decide, so not on the list written for the build system; what they are generated from is.
    const list = fs.readFileSync(depfile, 'utf-8');
    assert.ok(!list.includes(path.join(page, BINDINGS)), `the generated bindings are on the list written for the build system:\n${list}`);
    assert.ok(list.includes(` ${path.join(page, WIT)} `), `the wit file is not on the list written for the build system:\n${list}`);
});

test('what a crate\'s bindings are generated from still builds the page: a wit file changed or added, the crate\'s Cargo.toml, its own source; and so does a bindings.rs that is not directly in a src folder', () => {
    const root = made();
    rustPage(root);
    const at = 'packages/user/Rust/ui';
    const runGenerating = () => runRust(root, { build: rustBuild(root, 'Rust', MODULE, '', BINDINGS) });
    assert.equal(runGenerating(), 1);
    write(root, `${at}/${WIT}`, OTHER_WORLD('page'));
    assert.equal(runGenerating(), 2, 'a wit file of the crate changed and the page kept its module');
    write(root, `${at}/wasm/wit/deps/host.wit`, 'package made:host;\n');
    assert.equal(runGenerating(), 3, 'a wit file came to the crate and the page kept its module');
    fs.appendFileSync(path.join(root, at, 'wasm/Cargo.toml'), '\n[package.metadata.component]\npackage = "made:page"\n');
    assert.equal(runGenerating(), 4, 'the crate\'s Cargo.toml changed and the page kept its module');
    write(root, `${at}/wasm/src/lib.rs`, 'mod bindings;\npub fn page() { lib::library() }\n');
    assert.equal(runGenerating(), 5, 'a source of the crate changed and the page kept its module');
    // A file of that name in another place is no tool's: a person keeps it, and it is read as every source is.
    write(root, `${at}/wasm/src/by-hand/bindings.rs`, 'pub fn by_hand() {}\n');
    assert.equal(runGenerating(), 6, 'a bindings.rs deeper than a src folder came and the page kept its module');
    write(root, `${at}/wasm/src/by-hand/bindings.rs`, 'pub fn by_hand() -> u8 { 1 }\n');
    assert.equal(runGenerating(), 7, 'a bindings.rs deeper than a src folder changed and the page kept its module');
    write(root, `${at}/wasm/bindings.rs`, 'pub fn beside_the_manifest() {}\n');
    assert.equal(runGenerating(), 8, 'a bindings.rs in no src folder came and the page kept its module');
});

test('the bindings a build generates for a crate outside the page come by the dep-info file alone, and are no source either; that crate\'s wit folder, which the build line names, is', () => {
    const root = made();
    rustPage(root);
    // The page's build compiles the library with the page's crate, and its tool generates the library's bindings
    // too. The library is not in the page's folder: the dep-info file lists its files, the bindings among them,
    // and no wit file. The build line names the folder of those.
    write(root, 'rust/lib/wit/world.wit', 'package made:lib;\n\nworld lib {\n    export run: func();\n}\n');
    const bindings = path.join(root, 'rust/lib/src/bindings.rs');
    const runGenerating = () =>
        runRust(root, { args: ['--rust-dep-info', depInfoOf(MODULE), '../../../../rust/lib/wit'], build: rustBuild(root, 'Rust', MODULE, '', bindings) });
    assert.equal(runGenerating(), 1);
    assert.equal(runGenerating(), 1, `nothing changed, and the page was built again. The script said:\n${said}`);
    const before = fs.readFileSync(bindings, 'utf-8');
    write(root, 'rust/lib/wit/world.wit', OTHER_WORLD('lib'));
    assert.equal(runGenerating(), 2, 'a wit file of the library changed and the page kept its module');
    assert.notEqual(fs.readFileSync(bindings, 'utf-8'), before, 'the build did not write other bindings');
    assert.equal(
        runGenerating(),
        2,
        `nothing changed since the build, and the page was built again: the library's bindings, which that build generated, were read as a source. The script said:\n${said}`,
    );
});
