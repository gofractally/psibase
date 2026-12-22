import path from "path";
import { defineConfig } from "vitest/config";

import { pqlPrepared } from "./pql-prepared.vite";

// The tests are of the pure parts (src/lib) and of the page drawn over the
// dummy hooks in happy-dom: no browser, no plugin, no node.
export default defineConfig({
    // (The live hooks' test reads the page's own prepared queries.)
    plugins: [pqlPrepared()],
    resolve: {
        alias: [
            { find: "#hooks", replacement: path.resolve(__dirname, "src/hooks-mock.ts") },
            { find: "#parts", replacement: path.resolve(__dirname, "src/parts-mock.ts") },
            { find: "#sources", replacement: path.resolve(__dirname, "src/docs/sources.ts") },
        ],
    },
    esbuild: { jsx: "automatic" },
    test: {
        environment: "node",
        include: ["src/**/*.test.ts", "src/**/*.test.tsx"],
    },
});
