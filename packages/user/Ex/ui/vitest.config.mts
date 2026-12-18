import path from "path";
import { defineConfig } from "vitest/config";

// The tests are of the pure parts (src/lib) and of the page drawn over the
// dummy hooks in happy-dom: no browser, no plugin, no node.
export default defineConfig({
    resolve: {
        alias: [{ find: "#hooks", replacement: path.resolve(__dirname, "src/hooks-mock.ts") }],
    },
    esbuild: { jsx: "automatic" },
    test: {
        environment: "node",
        include: ["src/**/*.test.ts", "src/**/*.test.tsx"],
    },
});
