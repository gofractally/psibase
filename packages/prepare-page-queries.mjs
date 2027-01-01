// Prepares a page's queries (web-apps.cmake, psibase_page_queries): every
// *.graphql file of a directory, against the schema the app's client plugin
// publishes, to <name>.pql.ts (the query's bytes and its types) in the
// page's generated directory.
//
//   node prepare-page-queries.mjs --tool <pql-prepare.mjs> --schema <schema.bin> [--sdl <schema.graphql>]
//        --queries <dir> --out <dir> --stamp <file> [--depfile <file> --depfile-target <name>]
//        [--scalar <Id>=<type> ...]
//
// The compiler is PSIO's own command (external/psio/js/tools/pql-prepare.mjs,
// as the build compiled it); a text that does not fit the schema ends the
// build with the compiler's words. What this adds is what a build step needs:
//
// - a file is written only when its content differs, so a schema change that
//   changes no query of the page leaves the page as it is;
// - a generated file whose query file is gone is removed;
// - the query as a binary file (<name>.pql, which the command also writes)
//   is not kept: beside <name>.pql.ts it is what a bundler finds first for
//   `import "./generated/<name>.pql"`, and the pages have no loader for it;
// - the depfile names the directory and every query file, so ninja starts
//   the step again when a query is added, changed or removed, and at no
//   other time (the schema and the tool are the CMake rule's own inputs).
import { execFileSync } from 'child_process';
import fs from 'fs';
import path from 'path';

const fail = (message) => {
    console.error(`prepare-page-queries: ${message}`);
    process.exit(1);
};

const options = { scalars: [] };
const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i += 2) {
    const name = argv[i];
    const value = argv[i + 1];
    if (!name.startsWith('--') || value === undefined) fail(`${name} needs a value`);
    if (name === '--scalar') options.scalars.push(value);
    else options[name.slice(2)] = value;
}
for (const needed of ['tool', 'schema', 'queries', 'out', 'stamp'])
    if (options[needed] === undefined) fail(`--${needed} is not given`);

const queriesDir = path.resolve(options.queries);
const outDir = path.resolve(options.out);
if (!fs.existsSync(queriesDir) || !fs.statSync(queriesDir).isDirectory()) fail(`${queriesDir} is not a directory`);
const queries = fs
    .readdirSync(queriesDir)
    .filter((name) => name.endsWith('.graphql'))
    .sort()
    .map((name) => path.join(queriesDir, name));
if (queries.length === 0) fail(`${queriesDir} has no *.graphql file`);

// Prepared into a directory of the build, then compared with what is there.
const scratch = `${path.resolve(options.stamp)}.tmp`;
fs.rmSync(scratch, { recursive: true, force: true });
fs.mkdirSync(scratch, { recursive: true });
const args = [path.resolve(options.tool), path.resolve(options.schema), ...queries, '--out-dir', scratch];
if (options.sdl !== undefined) args.push('--sdl', path.resolve(options.sdl));
for (const scalar of options.scalars) args.push('--scalar', scalar);
try {
    execFileSync(process.execPath, args, { stdio: 'inherit' });
} catch (e) {
    process.exit(e.status || 1);
}

const GENERATED = /\.pql(\.ts)?$/;
const made = fs
    .readdirSync(scratch)
    .filter((name) => name.endsWith('.pql.ts'))
    .sort();
fs.mkdirSync(outDir, { recursive: true });
for (const name of made) {
    const content = fs.readFileSync(path.join(scratch, name));
    const file = path.join(outDir, name);
    if (fs.existsSync(file) && fs.readFileSync(file).equals(content)) continue;
    // Two pages make this folder's modules, each in a process of its own: a
    // reader meets the old module or the new one, whole. So it is written
    // beside (under a name of this process alone, which is no generated
    // file's name: the loop below leaves it) and renamed over.
    const beside = `${file}.${process.pid}.new`;
    fs.writeFileSync(beside, content);
    fs.renameSync(beside, file);
    console.log(`prepared ${path.relative(process.cwd(), file)}`);
}
for (const name of fs.readdirSync(outDir)) {
    if (!GENERATED.test(name) || made.includes(name)) continue;
    fs.rmSync(path.join(outDir, name), { force: true });
    console.log(`removed ${path.relative(process.cwd(), path.join(outDir, name))}: its query file is gone`);
}
fs.rmSync(scratch, { recursive: true, force: true });

if (options.depfile !== undefined) {
    if (options['depfile-target'] === undefined) fail('--depfile is given and --depfile-target is not');
    const escape = (file) => file.replace(/([ #\\])/g, '\\$1').replace(/\$/g, '$$$$');
    const inputs = [queriesDir, ...queries];
    fs.writeFileSync(
        options.depfile,
        `${escape(options['depfile-target'])}: \\\n${inputs.map((file) => ` ${escape(file)}`).join(' \\\n')}\n`,
    );
}
fs.writeFileSync(options.stamp, '');
