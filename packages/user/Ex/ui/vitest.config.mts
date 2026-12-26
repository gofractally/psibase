import path from "path";
import { defineConfig } from "vitest/config";

import { pqlPrepared } from "./pql-prepared.vite";

// The tests are of the pure parts (src/lib), of the page drawn over the
// dummy hooks in happy-dom, and of what the node walk decides with no
// browser (e2e/walk-rules.mjs): no browser, no plugin, no node.
export default defineConfig({
    // (The live hooks' test reads the page's own prepared queries.)
    plugins: [pqlPrepared()],
    resolve: {
        preserveSymlinks: true,
        alias: [{ find: /^(#hooks|\.\/live)$/, replacement: path.resolve(__dirname, "src/hooks-mock.ts") }],
    },
    esbuild: { jsx: "automatic" },
    test: {
        environment: "node",
        include: ["src/**/*.test.ts", "src/**/*.test.tsx", "e2e/**/*.test.mjs"],
    },
});
