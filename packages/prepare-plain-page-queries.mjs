// Prepares the queries of a page made of plain JavaScript files
// (web-apps.cmake, psibase_plain_page_queries): every *.graphql file of a
// directory, against the schema the app's client plugin publishes, to ONE
// module, queries.js, with PSIO's run time copied beside it:
//
//   <out>/queries.js       export const <name> = "<the prepared query, base64>";
//   <out>/pql-runtime.js   PSIO's run time, as PSIO's build wrote it
//   <out>/pql-errors.js    the error classes the run time imports
//
//   node prepare-plain-page-queries.mjs --tool <pql-prepare.mjs> --schema <schema.bin>
//        --queries <dir> --runtime <dir of pql-runtime.js> --out <dir> --stamp <file>
//        [--depfile <file> --depfile-target <name>]
//
// A page has no bundler and no import map, so nothing here may import a bare
// module name: queries.js imports nothing, and the run time is refused when
// it imports anything but by a relative path.
//
// The compiler is PSIO's own command (external/psio/js/tools/pql-prepare.mjs,
// as the build compiled it); a text that does not fit the schema ends the
// build with the compiler's words. What this adds is what a build step needs:
//
// - a file is written only when its content differs;
// - a query's name is its file's (`my-rows.graphql`: myRows), and a file
//   whose name gives no JavaScript name, or the name of another, is refused;
// - the depfile names the directory and every query file, so ninja starts
//   the step again when a query is added, changed or removed, and at no
//   other time (the schema, the tool and the run time are the CMake rule's
//   own inputs).
import { execFileSync } from 'child_process';
import fs from 'fs';
import path from 'path';

const fail = (message) => {
    console.error(`prepare-plain-page-queries: ${message}`);
    process.exit(1);
};

const RUNTIME_FILES = ['pql-runtime.js', 'pql-errors.js'];
const RESERVED = new Set(
    (
        'await break case catch class const continue debugger default delete do else enum export extends false ' +
        'finally for function if implements import in instanceof interface let new null package private protected ' +
        'public return static super switch this throw true try typeof var void while with yield'
    ).split(' '),
);

const options = {};
const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i += 2) {
    const name = argv[i];
    const value = argv[i + 1];
    if (!name.startsWith('--') || value === undefined) fail(`${name} needs a value`);
    options[name.slice(2)] = value;
}
for (const needed of ['tool', 'schema', 'queries', 'runtime', 'out', 'stamp'])
    if (options[needed] === undefined) fail(`--${needed} is not given`);

const queriesDir = path.resolve(options.queries);
const runtimeDir = path.resolve(options.runtime);
const outDir = path.resolve(options.out);
if (!fs.existsSync(queriesDir) || !fs.statSync(queriesDir).isDirectory()) fail(`${queriesDir} is not a directory`);
const queries = fs
    .readdirSync(queriesDir)
    .filter((name) => name.endsWith('.graphql'))
    .sort()
    .map((name) => path.join(queriesDir, name));
if (queries.length === 0) fail(`${queriesDir} has no *.graphql file`);

/** `my-rows.graphql`: myRows. */
const exportName = (file) => {
    const words = path
        .basename(file, '.graphql')
        .split(/[^A-Za-z0-9_$]+/)
        .filter((word) => word !== '');
    const name = words.map((word, i) => (i === 0 ? word : word[0].toUpperCase() + word.slice(1))).join('');
    if (!/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(name) || RESERVED.has(name))
        fail(`${file}: its name gives no name for an export ("${name}")`);
    return name;
};
const names = new Map();
for (const file of queries) {
    const name = exportName(file);
    if (names.has(name)) fail(`${file} and ${names.get(name)} would both be the export ${name}`);
    names.set(name, file);
}

// The run time, as a page will be served it: every module it names must be
// named by a relative path. (The text of a specifier, wherever it stands: a
// comment that shows a bare import is refused too, which errs on the right
// side.)
const SPECIFIER = /(?:\bfrom\s*|\bimport\s*\(\s*|\bimport\s*)(["'])([^"'\n]*)\1/g;
const runtime = new Map();
for (const name of RUNTIME_FILES) {
    const file = path.join(runtimeDir, name);
    if (!fs.existsSync(file)) fail(`${file} is missing (PSIO's JavaScript is not built)`);
    const content = fs.readFileSync(file);
    for (const [, , specifier] of content.toString('utf8').matchAll(SPECIFIER)) {
        if (!specifier.startsWith('./') && !specifier.startsWith('../'))
            fail(`${file} imports "${specifier}": a plain page can only be given a module by a relative path`);
    }
    runtime.set(name, content);
}

// Prepared into a directory of the build, then compared with what is there.
const scratch = `${path.resolve(options.stamp)}.tmp`;
fs.rmSync(scratch, { recursive: true, force: true });
fs.mkdirSync(scratch, { recursive: true });
try {
    execFileSync(
        process.execPath,
        [path.resolve(options.tool), path.resolve(options.schema), ...queries, '--out-dir', scratch],
        { stdio: 'inherit' },
    );
} catch (e) {
    process.exit(e.status || 1);
}

const lines = [
    '// Written by the build (web-apps.cmake, psibase_plain_page_queries): the prepared queries of',
    `// ${path.basename(queriesDir)}/*.graphql, each the artifact \`pqlQuery\` of ./pql-runtime.js takes (base64).`,
    '// It is answered "other definitions" when the schema it was prepared against has changed.',
];
for (const [name, file] of names) {
    const artifact = fs.readFileSync(path.join(scratch, `${path.basename(file, '.graphql')}.pql`));
    lines.push(`export const ${name} = ${JSON.stringify(artifact.toString('base64'))};`);
}
fs.rmSync(scratch, { recursive: true, force: true });

fs.mkdirSync(outDir, { recursive: true });
const outputs = new Map([['queries.js', Buffer.from(`${lines.join('\n')}\n`)], ...runtime]);
for (const [name, content] of outputs) {
    const file = path.join(outDir, name);
    if (fs.existsSync(file) && fs.readFileSync(file).equals(content)) continue;
    fs.writeFileSync(file, content);
    console.log(`wrote ${path.relative(process.cwd(), file)}`);
}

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
