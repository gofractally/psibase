import path from "path";
import { defineConfig } from "vitest/config";

// The tests cover pure modules only (parsing, amounts, wording): no DOM,
// no plugin. TWO aliases. The shared library's entry `./tapos` (a
// transaction's header and the reader of the chain's signing head), which
// the page's build resolves by that name (packages/vite.shared.ts): here
// it is the same source file. And the run time of a prepared query, which
// a generated module (src/generated/*.pql.ts) imports by this name: PSIO's
// source, where this package takes all of PSIO's JavaScript from.
export default defineConfig({
    resolve: {
        alias: {
            "@psibase/common-lib/tapos": path.resolve(import.meta.dirname, "../../CommonApi/common/packages/common-lib/src/tapos.ts"),
            "psio/pql-runtime": path.resolve(import.meta.dirname, "../../../../external/psio/js/src/pql-runtime.ts"),
        },
    },
    test: {
        // The package's query step (prepare-queries.mjs), before any test file is loaded: a run started as
        // `vitest run <file>` has the generated modules too. It does nothing where they are there and not stale.
        globalSetup: ["./prepare-queries.mjs"],
        environment: "node",
        include: ["src/**/*.test.ts"],
    },
});
