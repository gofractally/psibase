// The test of the build step psibase_plain_page_queries (web-apps.cmake), on
// what it wrote for queries/row-names.graphql against the example's schema
// (tools/page-queries-example/schema.bin):
//
//   node selftest.mjs <the step's output directory>
//
// A page of plain files is served the three files side by side and has no
// bundler and no import map. So, in that directory:
//
// - queries.js, pql-runtime.js and pql-errors.js are there;
// - none of them names a module other than by a relative path;
// - queries.js, imported as the page imports it, exports the query by its
//   file's name (rowNames), and the run time beside it makes of that a query
//   that selects what the file selects, writes a request, and refuses an
//   answer that is not one with the error class of pql-errors.js.
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const FILES = ['queries.js', 'pql-runtime.js', 'pql-errors.js'];
const failures = [];
const check = (ok, message) => {
    if (!ok) failures.push(message);
    return ok;
};
const finish = () => {
    for (const message of failures) console.error(`FAIL: ${message}`);
    if (failures.length > 0) process.exit(1);
    console.log('plain-page-queries-selftest: ok');
    process.exit(0);
};

const dir = process.argv[2];
if (dir === undefined) {
    console.error('usage: selftest.mjs <the output directory of psibase_plain_page_queries>');
    process.exit(2);
}

for (const name of FILES) check(fs.existsSync(path.join(dir, name)), `${name} is missing from ${dir}`);
if (failures.length > 0) finish();

// (The text of a specifier, wherever it stands in a file, a comment included.)
const SPECIFIER = /(?:\bfrom\s*|\bimport\s*\(\s*|\bimport\s*)(["'])([^"'\n]*)\1/g;
for (const name of FILES) {
    const text = fs.readFileSync(path.join(dir, name), 'utf8');
    for (const [, , specifier] of text.matchAll(SPECIFIER))
        check(
            specifier.startsWith('./') || specifier.startsWith('../'),
            `${name} imports "${specifier}", which is not a relative path: a page has no import map`,
        );
}
if (failures.length > 0) finish();

const at = (name) => pathToFileURL(path.resolve(dir, name)).href;
const queries = await import(at('queries.js'));
const runtime = await import(at('pql-runtime.js'));

if (!check(typeof queries.rowNames === 'string', 'queries.js has no export rowNames (queries/row-names.graphql)')) finish();
check(
    Object.keys(queries).join(',') === 'rowNames',
    `queries.js exports ${Object.keys(queries).join(', ')}: one export per query file is expected`,
);

let query;
try {
    query = runtime.pqlQuery(queries.rowNames);
} catch (e) {
    check(false, `pqlQuery refuses the export rowNames: ${e}`);
    finish();
}
check(
    JSON.stringify(query.plan.k) === JSON.stringify(['rows', 'nodes', 'name']),
    `the prepared query selects ${JSON.stringify(query.plan.k)}, not rows, nodes, name`,
);
const request = query.request();
check(request instanceof Uint8Array && request.length > query.pql.length, 'request() does not hold the query');

let refused;
try {
    query.read(new Uint8Array([0xff, 0xff, 0xff]));
} catch (e) {
    refused = e;
}
check(
    refused instanceof runtime.PqlAnswerError && refused instanceof runtime.PqlError,
    `an answer that is not one is not refused with a PqlAnswerError (${refused})`,
);
finish();
