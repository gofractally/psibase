// pql-cli.mjs: ONE query of a service that takes compiled queries (pql) only, asked from Node as the Supervisor's
// host asks it (packages/user/Supervisor/ui/src/host/pql.ts): the service's `/pql-schema` is loaded, the GraphQL
// text compiled with psio's own compiler (external/psio/js), posted to `/pql`, and the pssz answer written as the
// JSON of a GraphQL answer on stdout.
//
//   node --experimental-transform-types --no-warnings pql-cli.mjs <origin of the service> '<query text>' [bearer token]
//
// (psio/js is TypeScript sources with `.js` import names: the hook below reads them where they are; nothing is built
// or copied. `stage-b.mjs` runs this file as a child process, because the flag is the process's.)
import { registerHooks } from "node:module";
import { realpathSync } from "node:fs";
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

const [origin, query, token] = process.argv.slice(2);
const auth = token ? { Authorization: token.startsWith("Bearer ") ? token : `Bearer ${token}` } : {};
const schemaAnswer = await fetch(`${origin}/pql-schema`, { headers: auth });
if (!schemaAnswer.ok) throw new Error(`${origin}/pql-schema: ${schemaAnswer.status}`);
const schema = psio.loadSchema(new Uint8Array(await schemaAnswer.arrayBuffer()));
const made = psio.compileQuery(schema, query, { handlers });
const answer = await fetch(`${origin}/pql`, { method: "POST", headers: { "Content-Type": "application/octet-stream", ...auth }, body: made.request });
if (!answer.ok) throw new Error(`${origin}/pql: ${answer.status} ${(await answer.text()).slice(0, 300)}`);
process.stdout.write(psio.readAnswer(schema, made, new Uint8Array(await answer.arrayBuffer()), { handlers, plain: true }));
