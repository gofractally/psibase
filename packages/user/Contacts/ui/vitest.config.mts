import path from "path";
import { defineConfig } from "vitest/config";

import { pqlPrepared } from "./pql-prepared.vite";

// The tests cover the page's words, what it draws from what its watches are
// answered, and what a press becomes as a call of the client plugin (the
// plugin mocked at its API: src/test/fake-plugin.ts): without a browser, a
// node or a chain. (src/lib/live.test.ts has the page's own module of the
// plugin, with the node's library answered by the test itself and answers
// the plugin's own tests wrote: the lines below say where that library is
// and prepare the queries as a build does.)
export default defineConfig({
    plugins: [pqlPrepared()],
    resolve: {
        alias: [
            { find: "@psibase/common-lib", replacement: path.resolve(__dirname, "../../CommonApi/common/packages/common-lib/src") },
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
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
