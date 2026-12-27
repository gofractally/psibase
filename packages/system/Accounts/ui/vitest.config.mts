import path from "path";
import { defineConfig } from "vitest/config";

import { pqlPrepared } from "./pql-prepared.vite";

// The tests are of the page with the dummy hooks: what it shows and what it
// asks of its hooks, drawn in happy-dom. No browser, no plugin, no node.
// (One test has the LIVE hooks, with the node's library answered by the test
// itself: the line below only says where that library is, so it can be.)
export default defineConfig({
    // (The live hooks' queries are prepared as a build prepares them.)
    plugins: [pqlPrepared()],
    // (`#hooks` is the live hooks, as in the build: one test loads the
    // approval page's entry itself, and that entry names its hooks so.)
    resolve: {
        alias: [
            { find: "@psibase/common-lib", replacement: path.resolve(__dirname, "../../../user/CommonApi/common/packages/common-lib/src") },
            { find: "#hooks", replacement: path.resolve(__dirname, "src/hooks-live.ts") },
        ],
    },
    test: {
        environment: "happy-dom",
        include: ["src/**/*.test.ts"],
    },
});
