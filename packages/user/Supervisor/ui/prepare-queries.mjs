// THE QUERY STEP OF THIS PACKAGE: the list of its sets of prepared queries (`SETS` below). The maker is the Vault
// page's (../../Vault/ui/prepare-queries.mjs, `prepareSets`), which says how a set is prepared, with which programs,
// and when nothing is done; the generated modules are build outputs, in no checkout.
//
// THE FIRST SET IS THE VAULT PAGE'S OWN: the record of an account as the auth service holds it, whose text and
// reader live there (../../Vault/ui/src/queries/record.graphql, ../../Vault/ui/src/auth-record.ts) and which this
// package's sources import. Its module is made into the Vault page's src/generated, by whichever of the two pages
// is built or tested first.
//
// THIS PACKAGE'S OWN TEXTS of the auth service are directly in src/queries (src/queries/<name>.graphql, prepared
// against packages/system/AuthSig/schema.bin to src/generated/<name>.pql.ts, which src/auth-requests.ts imports).
// A QUERY OF ANOTHER SERVICE IS IN A SET OF ITS OWN: src/queries/<service>/<name>.graphql, prepared against the
// schema THAT service publishes, to src/generated/<service>/<name>.pql.ts. A set is a folder because a text is
// compiled against one schema, and the step that prepares a folder reads and clears that folder alone, never a
// folder inside it: so the auth service's set, directly in src/queries, and the others do not meet.
//
// IT RUNS FIRST, BY ITSELF: `yarn queries` is this file, and `yarn test`, `yarn typecheck` and `yarn build` run it
// before anything else (package.json); vitest runs it too, however it is started (vitest.config.mts, `globalSetup`).
// A full build makes the auth service's set of src/queries by its own step as well (web-apps.cmake,
// psibase_page_queries), with the same two programs. THE OTHER SETS ARE MADE HERE ALONE, which `yarn build` runs
// first; what they are made from and no step of the build names (the other services' schema files, the Vault page's
// sources) is named in the build line of package.json, so that a build starts the page's step when it changes.
import path from "node:path";
import { fileURLToPath } from "node:url";

import { VAULT_SETS, prepareSets } from "../../Vault/ui/prepare-queries.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "../../../..");

/**
 * THE SETS: the Vault page's, then this package's own: the schema a service publishes, the folder under src/queries
 * that holds the texts asked of it (that folder alone; "": src/queries itself) and so the folder under
 * src/generated their modules are made to, and the name of the step's own mark for the set.
 */
const SETS = [
    ...VAULT_SETS,
    ...[
        { schema: "packages/system/AuthSig/schema.bin", folder: "", stamp: "queries.stamp" },
        { schema: "packages/system/Accounts/schema.bin", folder: "accounts", stamp: "queries-accounts.stamp" },
        { schema: "packages/user/Branding/schema.bin", folder: "branding", stamp: "queries-branding.stamp" },
    ].map(({ schema, folder, stamp }) => ({
        schema: path.join(root, schema),
        queries: path.join(here, "src/queries", folder),
        generated: path.join(here, "src/generated", folder),
        stamp,
    })),
];

/** Prepares this package's queries, and the Vault page's it imports, where a generated module is missing or older than what it is made from. Throws, in one sentence, where it cannot. */
export const prepareQueries = () => prepareSets(here, SETS, [fileURLToPath(import.meta.url)]);

/** vitest's own start (vitest.config.mts): the same step, before any test file is loaded. */
export const setup = prepareQueries;

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url))
    await prepareQueries().catch((e) => {
        console.error(`prepare-queries: ${e?.message ?? e}`);
        process.exit(1);
    });
