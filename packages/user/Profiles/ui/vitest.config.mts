import path from "path";
import { defineConfig } from "vitest/config";

import { pqlPrepared } from "./pql-prepared.vite";

// The tests are of the page with the dummy hooks: what it shows and what it asks of its hooks, drawn in happy-dom.
// No browser, no plugin, no node. (Some have the LIVE hooks, with the node's library answered by the test itself and
// answers the plugin's own tests wrote: the lines below say where that library is and prepare the queries as a
// build does.)
export default defineConfig({
    plugins: [pqlPrepared()],
    resolve: {
        alias: [{ find: "@psibase/common-lib", replacement: path.resolve(__dirname, "../../CommonApi/common/packages/common-lib/src") }],
    },
    test: {
        environment: "happy-dom",
        include: ["src/**/*.test.ts"],
    },
});
