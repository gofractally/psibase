import path from "path";
import { defineConfig } from "vitest/config";

// The tests cover the page's words, what it shows of the client plugin's
// live answers, and what a press becomes as a call of the plugin (the
// plugin played at its API: src/test/fake-plugin.ts): without a browser, a
// node or a chain.
export default defineConfig({
    resolve: {
        alias: [
            // The page's prepared queries (`src/generated`, made when the page is built) are PLAYED in these tests:
            // the plugin is played at the level of what a query answers (src/test/fake-plugin.ts), so each
            // generated module is src/test/fake-queries.ts here. (Before the "@" alias, which would take it.) The
            // real readers are held to the plugin's own bytes by a fixtures test, which names its modules by path.
            { find: /^@\/generated\/.*\.pql$/, replacement: path.resolve(__dirname, "src/test/fake-queries.ts") },
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            // (The page takes the library from the node, `/common/common-lib.js`; the tests take its source.)
            { find: /^@psibase\/common-lib$/, replacement: path.resolve(__dirname, "../../../user/CommonApi/common/packages/common-lib/src/index.ts") },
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
