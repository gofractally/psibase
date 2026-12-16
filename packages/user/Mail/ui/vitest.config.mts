import path from "path";
import { defineConfig } from "vitest/config";

// The tests draw the page over the plugin mocked at its API
// (src/test/fake-plugin.ts): without a browser, a node or a chain.
export default defineConfig({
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
