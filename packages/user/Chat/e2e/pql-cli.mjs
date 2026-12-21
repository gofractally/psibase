// pql-cli.mjs: THE TWO ENDS OF ONE QUERY of a service that takes compiled queries (pql) only, made in Node as the
// Supervisor's host makes them (packages/user/Supervisor/ui/src/host/pql.ts): the GraphQL text compiled with psio's
// own compiler (external/psio/js) against the service's schema, and the pssz answer written as the JSON of a GraphQL
// answer. IT ASKS NOTHING ITSELF: a node answers only somebody who is signed in, so the walk fetches the schema and
// posts the request from the signed-in account's own page (chat-lib.mjs `chainSays`), and this file only makes the
// bytes and reads them.
//
//   node --experimental-transform-types --no-warnings pql-cli.mjs      (one JSON object on stdin, one on stdout)
//     { "schema": <base64 of the service's /pql-schema>, "query": "<GraphQL text>" }
//         -> { "request": <base64 of the body to post to /pql> }
//     { "schema": ..., "query": ..., "answer": <base64 of what /pql answered> }
//         -> the GraphQL answer ({ "data": ... } or { "errors": [...] })
//
// (psio/js is TypeScript sources with `.js` import names: the hook below reads them where they are; nothing is built
// or copied. A walk runs this file as a child process, because the flag is the process's.)
import { registerHooks } from "node:module";
import { readFileSync, realpathSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const TREE = path.resolve(path.dirname(new URL(import.meta.url).pathname), "../../../..");
const PSIO = realpathSync(path.join(TREE, "external/psio/js/src/"));
const psioRoot = pathToFileURL(PSIO + path.sep).href;
registerHooks({
    resolve(spec, context, next) {
        if (context.parentURL?.startsWith(psioRoot) && spec.startsWith("./") && spec.endsWith(".js")) spec = `${spec.slice(0, -3)}.ts`;
        return next(spec, context);
    },
});
const psio = await import(path.join(PSIO, "index.ts"));
const { accountName, accountNumber } = await import(path.join(TREE, "packages/user/CommonApi/common/packages/common-lib/src/account-number.ts"));
const { methodName, methodNumber } = await import(path.join(TREE, "packages/user/Supervisor/ui/src/method-number.ts"));

const numberOf = (value) => (typeof value === "bigint" ? value : BigInt(value.value));
const handlers = {
    AccountNumber: { toText: (value) => accountName(numberOf(value)), fromText: (text) => ({ value: accountNumber(text) }) },
    MethodNumber: { toText: (value) => methodName(numberOf(value)), fromText: (text) => ({ value: methodNumber(text) }) },
};

const asked = JSON.parse(readFileSync(0, "utf8"));
const schema = psio.loadSchema(new Uint8Array(Buffer.from(asked.schema, "base64")));
const made = psio.compileQuery(schema, asked.query, { handlers });
if (asked.answer === undefined) process.stdout.write(JSON.stringify({ request: Buffer.from(made.request).toString("base64") }));
else process.stdout.write(psio.readAnswer(schema, made, new Uint8Array(Buffer.from(asked.answer, "base64")), { handlers, plain: true }));
