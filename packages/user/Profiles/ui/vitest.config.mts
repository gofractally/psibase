import { psiDeTests } from "../../../pside-vitest.mjs";
import { defineConfig } from "vitest/config";

import { pqlPrepared } from "./pql-prepared.vite";

// The tests are of the page with the dummy hooks: what it shows and what it asks of its hooks, drawn in happy-dom.
// No browser, no plugin, no node. (Some have the LIVE hooks, with the node's library answered by the test itself and
// answers the plugin's own tests wrote: the lines below say where that library is and prepare the queries as a
// build does.)
export default defineConfig({
    plugins: [psiDeTests(__dirname), pqlPrepared()],
    resolve: {
        preserveSymlinks: true,
    },
    test: {
        environment: "happy-dom",
        include: ["src/**/*.test.ts"],
    },
});
