# Front-end development guides

## Outline

A more in depth guide will be added later, but this is a rough outline of the steps required to host your app front-end:

1. Create a psibase account
2. Create a psibase package including a service, [query](../../specifications/app-architecture/http-requests.md#query-service), [plugin](../../specifications/app-architecture/plugins.md), and UI
3. Install the package to your subdomain

## Virtual hosting

Psibase infrastructure nodes provide virtual hosting. Every account has a subdomain matching the account name.

For example, for a local node being hosted at the default domain (`psibase.localhost`), `my-service.psibase.localhost` hosts user interfaces and RPC endpoints for `my-service`.

Some javascript libraries are available at the [common files endpoints](../../default-apps/common-api.md#common-files) that can make it easier for your external scripts to interface with psibase networks.

## Prepared queries

A page that shows live data ships its queries prepared: the query's bytes and the TypeScript types of its variables and of its answer are made when the page is built, from the schema the app's client plugin publishes. Nothing is parsed or compiled in the page, and no answer type is written by hand. The format and the run time are PSIO's ([`external/psio/docs/pql.md`](https://github.com/gofractally/psio/blob/main/docs/pql.md), section 12); the build step is `psibase_page_queries` in `web-apps.cmake`, and `tools/page-queries-example` is a page that uses it, with its tests.

1. Put each query in a file of its own, `<page>/src/queries/<name>.graphql`.
2. After the page's `add_page_build` in `web-apps.cmake`, name the schema and the folders:
   `psibase_page_queries(<Page>_js SCHEMA <app>/client-plugin/api/schema.bin SDL <app>/client-plugin/api/schema.graphql QUERIES <page>/src/queries OUT <page>/src/generated)`.
   `SDL` is optional: with it, the service's descriptions are the comments of the generated types.
3. Add `"psio": "workspace:*"` to the page's `dependencies`. It exports one thing, `psio/pql-runtime`, which the generated modules import.
4. In the page: `import { type RowsData, rowsQuery } from "./generated/rows.pql";` (for `rows.graphql`), then `rowsQuery.request(variables)` is the request's bytes and `rowsQuery.read(answer)` the answer, typed: a 64-bit integer is a `bigint`, bytes are a `Uint8Array`.

`src/generated/<name>.pql.ts` is a build output: it is ignored by git and is never edited or committed. It is written again when the schema, the SDL, a query file or the pinned PSIO changes, and the page is built again when a generated file then differs; a build with no change runs neither step. Outside the build, `ninja <Page>_js` in the build directory makes it (a page's `yarn build` or `yarn dev` alone does not).

A page does not import from `external/psio/js`, adds no bundler plugin for `.graphql` files, and does not declare a `paths` entry or an alias for `psio`: the workspace package is the only way in, and it holds the run time alone (about 11 kB minified, 5 kB compressed), not the compiler.
