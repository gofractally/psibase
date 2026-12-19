// What if-build-needed.mjs counts among a page's sources, on a made-up tree:
//
//   node --test packages/if-build-needed.test.mjs
//
// The script and build.shared.mjs are copied into a tree of their own (the
// script finds the tree from its own place), with two pages: one that takes
// PSIO's TypeScript by its path in the tree, as a page's
// pql-prepared.vite.ts does, and one that does not. A page's "build" writes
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
// shares, PSIO's TypeScript (unless `psio` is false) and the two pages.
function made({ psio = true } = {}) {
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
    // The page that has nothing of PSIO's.
    write(root, 'packages/user/Plain/ui/package.json', '{}\n');
    write(root, 'packages/user/Plain/ui/src/main.ts', 'export const page = "plain";\n');
    return root;
}

// Runs the script for `page` as its package.json does; answers how often the page has been built so far.
function run(root, page, { ownSources = false, depfile } = {}) {
    const dir = path.join(root, 'packages/user', page, 'ui');
    const record = path.join(root, `built-${page}`);
    const build = `node -e "const fs=require('fs');fs.mkdirSync('dist',{recursive:true});fs.writeFileSync('dist/index.html','x');fs.appendFileSync(process.argv[1],'built\\n')" "${record}"`;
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
    assert.equal(done.status, 0, `the script failed for ${page}:\n${done.stdout}\n${done.stderr}`);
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
    assert.ok(!listed('Plain').includes('external/psio'), 'PSIO\'s files are on the list of a page that takes none of them');
});

test('a page that names the path where external/psio is not there is built, and then left alone', () => {
    const root = made({ psio: false });
    assert.equal(run(root, 'Taker'), 1);
    assert.equal(run(root, 'Taker'), 1);
});
