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
function run(root, page, { ownSources = false, depfile, refused = false, stopped = false } = {}) {
    const dir = path.join(root, 'packages/user', page, 'ui');
    const record = path.join(root, `built-${page}`);
    const build = stopped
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
        [path.join(root, 'packages/if-build-needed.mjs'), ...(ownSources ? ['--own-sources'] : []), build],
        { cwd: dir, env, encoding: 'utf-8' },
    );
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
