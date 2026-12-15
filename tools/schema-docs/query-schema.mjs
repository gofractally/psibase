// A query service's published schema (the bytes it answers `GET /pql-schema` with), as GraphQL SDL text.
//
//   node query-schema.mjs <psio-js/index.js> <schema.bytes>      (Node 22)
//
// Prints the SDL on standard output. Exit 1, with the reason on standard error, for bytes that are no schema.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
const [, , lib, file] = process.argv;
if (!lib || !file) {
    console.error('usage: node query-schema.mjs <psio-js/index.js> <schema.bytes>');
    process.exit(2);
}
const { loadSchema, toSdl } = await import(pathToFileURL(lib).href);
try {
    process.stdout.write(toSdl(loadSchema(new Uint8Array(readFileSync(file)))));
} catch (e) {
    console.error(String(e?.message ?? e));
    process.exit(1);
}
