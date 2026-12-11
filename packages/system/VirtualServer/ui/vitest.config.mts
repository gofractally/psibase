import path from "path";
import { defineConfig } from "vitest/config";

// The tests cover the page's words and what a press becomes as a call of
// the client plugin (the plugin mocked at its API: src/test/fake-plugin.ts):
// without a browser, a node or a chain.
export default defineConfig({
    resolve: {
        alias: [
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
