import path from "path";
import { defineConfig } from "vitest/config";

// The tests draw the page over the plugin mocked at its API
// (src/test/fake-plugin.ts) and over a vault and a file kept in memory:
// without a browser, a node or a chain.
export default defineConfig({
    resolve: {
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            // The supervisor's library loads only in a browser: the tests have the parts of it that are plain code.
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
