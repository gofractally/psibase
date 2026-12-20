import path from "path";
import { defineConfig } from "vitest/config";

import { pqlPrepared } from "./pql-prepared.vite";

// The tests draw the page over the plugin mocked at its API
// (src/test/fake-plugin.ts): without a browser, a node or a chain.
// (src/live.test.ts has the page's own module of the plugin, with the
// node's library answered by the test itself and answers the plugin's own
// tests wrote: the queries are prepared here as a build prepares them.)
export default defineConfig({
    plugins: [pqlPrepared()],
    resolve: {
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            // The supervisor's library loads only in a browser: main.tsx alone reaches it, and no test loads that.
            {
                find: /^@psibase\/common-lib$/,
                replacement: path.resolve(__dirname, "src/test/common-lib.ts"),
            },
            {
                find: /^@shared\//,
                replacement: `${path.resolve(__dirname, "../../../shared-ui")}/`,
            },
        ],
    },
    test: {
        environment: "node",
        include: ["src/**/*.test.ts", "src/**/*.test.tsx"],
    },
});
