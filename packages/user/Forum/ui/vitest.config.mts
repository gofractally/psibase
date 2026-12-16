import path from "path";
import { defineConfig } from "vitest/config";

// The tests cover the pure parts of the view (the quote built from a
// selection, a page of posts with its texts drawn, and seeking a page of
// posts with the plugin's cursors): without a browser, a plugin or a chain.
// A post's text is drawn in the plugin (client-plugin/src/markdown.rs), and
// tested there.
export default defineConfig({
    resolve: {
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            // The supervisor's library loads only in a browser; no test calls the plugin.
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
