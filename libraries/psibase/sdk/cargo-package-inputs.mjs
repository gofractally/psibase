// Lists what `cargo-psibase package` reads for one package, for
// cargo_psibase_package (pack_service.cmake) to declare as the inputs of
// the package's build step.
//
//   node cargo-package-inputs.mjs <package Cargo.toml> <metadata dir> [<metadata file>...]
//
// It follows, from the package's root crate, every dependency given by
// path that a build of the package compiles (dev-dependencies are of a
// crate's tests, which no package step builds) and every crate the
// psibase metadata names (services, their servers and plugins), across
// workspaces. What it prints, one per line,
// as `<kind>\t<value>`:
//
//   crate     directory of a crate the package is built from
//   name      that crate's name (cargo's dep-info file is named after it)
//   input     a single file: each crate's workspace manifest and lockfile
//   wit       a WIT file or directory a component crate names outside its own directory
//   data      a file or directory a service's metadata adds to the package
//   metadata  a file this run wrote into <metadata dir>: `cargo metadata` of
//             one workspace. Passing it to later runs (of the same
//             configure) saves them the same call.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const [manifest, metadataDir, ...metadataFiles] = process.argv.slice(2);
if (!manifest || !metadataDir) {
    console.error('usage: cargo-package-inputs.mjs <Cargo.toml> <metadata dir> [<metadata file>...]');
    process.exit(2);
}

const out = [];
const byManifest = new Map(); // manifest path -> { pkg, workspace }

function addWorkspace(metadata) {
    const workspace = { root: metadata.workspace_root, byName: new Map() };
    for (const pkg of metadata.packages) {
        workspace.byName.set(pkg.name, pkg);
        byManifest.set(pkg.manifest_path, { pkg, workspace });
    }
}

for (const file of metadataFiles) {
    addWorkspace(JSON.parse(fs.readFileSync(file, 'utf8')));
}

function lookup(manifestPath) {
    if (!byManifest.has(manifestPath)) {
        const text = execFileSync(
            'cargo',
            ['metadata', '--no-deps', '--format-version', '1', '--manifest-path', manifestPath],
            { encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'inherit'] },
        );
        const metadata = JSON.parse(text);
        fs.mkdirSync(metadataDir, { recursive: true });
        const file = path.join(metadataDir, metadata.workspace_root.replace(/[^A-Za-z0-9]+/g, '_') + '.json');
        fs.writeFileSync(file, text);
        out.push(['metadata', file]);
        addWorkspace(metadata);
    }
    const found = byManifest.get(manifestPath);
    if (!found) {
        console.error(`${manifestPath}: not a member of the workspace cargo reports for it`);
        process.exit(1);
    }
    return found;
}

const seen = new Set();
const workspaces = new Set();

function visit(manifestPath) {
    if (seen.has(manifestPath)) return;
    seen.add(manifestPath);
    const { pkg, workspace } = lookup(manifestPath);
    const dir = path.dirname(manifestPath);
    out.push(['crate', dir]);
    out.push(['name', pkg.name]);
    workspaces.add(workspace.root);

    for (const dep of pkg.dependencies) {
        if (dep.path && dep.kind !== 'dev') visit(path.join(dep.path, 'Cargo.toml'));
    }

    const psibase = pkg.metadata?.psibase ?? {};
    const named = [...(psibase.services ?? []), ...(psibase.plugins ?? [])];
    if (psibase.server) named.push(psibase.server);
    for (const name of named) {
        const member = workspace.byName.get(name);
        // A name that is no member is cargo-psibase's to report.
        if (member) visit(member.manifest_path);
    }
    for (const data of psibase.data ?? []) {
        out.push(['data', path.resolve(dir, data.src)]);
    }

    const target = pkg.metadata?.component?.target ?? {};
    const outside = (file) => {
        const resolved = path.resolve(dir, file);
        if (path.relative(dir, resolved).startsWith('..')) out.push(['wit', resolved]);
    };
    if (target.path) outside(target.path);
    for (const dep of Object.values(target.dependencies ?? {})) {
        if (dep && typeof dep === 'object' && dep.path) outside(dep.path);
    }
}

visit(path.resolve(manifest));

for (const root of workspaces) {
    for (const file of ['Cargo.toml', 'Cargo.lock']) {
        const full = path.join(root, file);
        if (fs.existsSync(full)) out.push(['input', full]);
    }
}

process.stdout.write(out.map(([kind, value]) => `${kind}\t${value}\n`).join(''));
