// Runs a page's build command unless nothing it is built from has changed.
//
//   node if-build-needed.mjs [--own-sources] [--rust-dep-info <file>] [<source>:<output> ...] '<build command>'
//
// Run in the page's directory. The page's directory is always a source and
// its `dist` an output; so are, unless --own-sources is given (a page that
// uses none of them), the libraries and settings every yarn page shares.
// A folder named as an output (`dist`, and the <output> of a pair) is what
// the build writes: it is not read as a source, though the page's
// directory holds it. Nor is a file that a tool of the build generates
// at every build, in a folder of sources: a crate's src/bindings.rs
// (build.shared.mjs, GENERATED_FILE). What it is generated from is read.
// PSIO's TypeScript (external/psio/js/src) is a source of every page that
// names that path in one of its sources, and of every yarn page that
// depends on the workspace `psio`.
//
// A page whose build compiles a Rust crate names, with --rust-dep-info, the
// dep-info file cargo writes beside the crate's output (<name>.d, in the
// crate's target folder where <name>.wasm is): the list of every file the
// crate was compiled from, those of the crates it links by path included.
// Those files are sources of the page too, wherever in the tree they are,
// and so is each Cargo.toml above one of them (build.shared.mjs says which
// exactly, and why none is listed here by name). So is what rustup and
// cargo read, in the folders above the page, for a build started in it:
// rust-toolchain.toml, rust-toolchain and .cargo/config.toml. Without the
// option the page would keep the module it built from a library as it was
// before the library changed (gofractally/psibase#3404). The dep-info file
// is written by the build: while it is not there the page is built, and a
// build that ends without it is an error, which names it.
//
// The decision is by content (build.shared.mjs), so it holds for every
// build directory of one source tree and across a checkout that only
// changes file times. CMake (web-apps.cmake) does not list a page's
// sources a second time: it sets PSIBASE_BUILD_DEPFILE and
// PSIBASE_BUILD_DEPFILE_TARGET, and this script writes there, in the form
// ninja reads, every file and directory the decision was made from. Ninja
// then starts the step again only when one of them changes.
import { checkBuild } from './build.shared.mjs';
import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(scriptDir, '..');
const projectDir = process.cwd();

const args = process.argv.slice(2);
let ownSourcesOnly = false;
let rustDepInfo;
while (args[0]?.startsWith('--')) {
    const option = args.shift();
    if (option === '--own-sources') {
        ownSourcesOnly = true;
    } else if (option === '--rust-dep-info' && args.length > 1) {
        rustDepInfo = path.resolve(projectDir, args.shift());
    } else {
        // (--rust-dep-info with no file after it, or no build command after that, is here too.)
        console.error(`if-build-needed.mjs: ${option} is not an option, or what it needs is not given. The form is:`);
        console.error("  node if-build-needed.mjs [--own-sources] [--rust-dep-info <file>] [<source>:<output> ...] '<build command>'");
        process.exit(1);
    }
}

const buildCmd = args[args.length - 1];

// Assume ui code is in `src` and is output to `dist`; can be overridden if needed
const sourceOutpuDirPairs = args.slice(0, -1);

let needSrcDistPair = true;
// Parse source:output directory pairs
const buildDirs = sourceOutpuDirPairs.map(dir => {
  const [source, output] = dir.split(':');
  if (source === "." || output === "dist") {
    needSrcDistPair = false;
  }
  return {
    source: path.resolve(projectDir, source),
    output: output ? path.resolve(projectDir, output) : path.resolve(projectDir, 'dist')
  };
});

// Add src:dist if not present
if (needSrcDistPair) {
    buildDirs.push({
        source: path.resolve(projectDir, "."),
        output: path.resolve(projectDir, "dist"),
    });
}

// PSIO's TypeScript, in the pinned checkout of external/psio.
const psioSources = path.resolve(rootDir, 'external/psio/js/src');
let psioListed = false;

if (!ownSourcesOnly) {
    // Add common-lib source directory if this isn't the common-lib project itself
    if (!projectDir.includes('common-lib')) {
        buildDirs.push({
            source: path.resolve(scriptDir, 'user/CommonApi/common/packages/common-lib'),
            output: path.resolve(scriptDir, 'user/CommonApi/common/packages/common-lib/dist'),
        });
    }

    // shared-ui is consumed by packages as source via the @shared/* path alias,
    // so there is no build output to validate.
    buildDirs.push({
        source: path.resolve(scriptDir, 'shared-ui'),
    });

    // What every yarn page shares decides what a build emits, so a change
    // to any of it is a change to every page: the build configuration, the
    // compiler and lint settings the pages extend, and the yarn project
    // (which versions of which dependencies are installed).
    for (const shared of [
        'vite.shared.ts',
        'tsconfig.json',
        'tsconfig.app.json',
        'tsconfig.base.json',
        'tsconfig.node.json',
        'eslint.config.mjs',
    ]) {
        buildDirs.push({ source: path.resolve(scriptDir, shared) });
    }
    for (const project of ['package.json', 'yarn.lock', '.yarnrc.yml']) {
        buildDirs.push({ source: path.resolve(rootDir, project) });
    }

    // A page with prepared queries (web-apps.cmake, psibase_page_queries)
    // depends on the workspace `psio`, the run time its generated modules
    // import: the page is built from those two files too. They are written
    // by the build (the target psio_js), from the pinned external/psio.
    // PSIO's TypeScript, which they are made from, is a source of such a
    // page as well: a move of the pin starts the page's step by itself,
    // and not only once the run time has been written again.
    const dependencies = JSON.parse(fs.readFileSync(path.resolve(projectDir, 'package.json'), 'utf-8')).dependencies ?? {};
    if (dependencies.psio) {
        for (const file of ['pql-runtime.js', 'pql-errors.js']) {
            buildDirs.push({ source: path.resolve(scriptDir, 'psio-pql-runtime/dist', file) });
        }
        if (fs.existsSync(psioSources)) {
            buildDirs.push({ source: psioSources });
            psioListed = true;
        }
    }
}

// A page that takes PSIO's TypeScript by its path in the tree (an import of
// `.../external/psio/js/src/...` in a source file, or in a build
// configuration such as a page's pql-prepared.vite.ts) is built from those
// files too. They change when the pin of external/psio moves, and then no
// file of the page does: without them here the page keeps the bundle it
// built from the pin before. Which pages: the ones that have that path in a
// source, so no list of them is kept. (A page that only mentions the path
// is built once more than it needed when the pin moves.)
const implied = psioListed ? [] : [{ mark: 'external/psio/js', source: psioSources }];

const { skip, inputs, record, forget } = checkBuild(
    projectDir,
    buildDirs,
    implied,
    rustDepInfo && { depInfo: rustDepInfo, rootDir },
);

if (!skip) {
    // The record of the last build goes before this one starts: if this one
    // is stopped midway, what it left in the output is not taken as whole
    // by a later run whose sources are again those of that record.
    forget();
    // Execute the build command
    const { execSync } = await import('child_process');
    try {
        execSync(buildCmd, { stdio: 'inherit' });
    } catch (e) {
        process.exit(e.status || 1);
    }
    record();
}

const depfile = process.env.PSIBASE_BUILD_DEPFILE;
if (depfile) {
    const target = process.env.PSIBASE_BUILD_DEPFILE_TARGET;
    if (!target) {
        console.error('PSIBASE_BUILD_DEPFILE is set and PSIBASE_BUILD_DEPFILE_TARGET is not');
        process.exit(1);
    }
    const escape = (file) => file.replace(/([ #\\])/g, '\\$1').replace(/\$/g, '$$$$');
    // (Asked for now, after the build: a build that compiles Rust writes the list of what it compiled from.)
    fs.writeFileSync(depfile, `${escape(target)}: \\\n${inputs().map((file) => ` ${escape(file)}`).join(' \\\n')}\n`);
}
