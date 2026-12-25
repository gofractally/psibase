import path from "path";
import { defineConfig } from "vitest/config";

// The tests cover the page's words and paths, the steps it takes with the
// client plugin (the plugin mocked at its API: src/test/fake-plugin.ts),
// what the list and the dialogs draw, and what a drop becomes: without a
// browser, a node or a chain.
export default defineConfig({
    resolve: {
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            // (The approval page takes `standing` from the library, which the node serves at run time: here, its source.)
            { find: /^@psibase\/common-lib$/, replacement: path.resolve(__dirname, "../../CommonApi/common/packages/common-lib/src/index.ts") },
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
