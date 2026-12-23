import path from "path";
import { defineConfig } from "vitest/config";

// The tests are of the page as it is drawn (happy-dom, asked for by each
// file that draws) from the bytes the plugin's own tests wrote
// (src/fixtures, kept by ../client-plugin/tests/page_queries.rs), read with
// the queries the build prepared (src/generated). No browser, no plugin, no
// node. main.test.ts plays its own window and names the page library by
// where it is.
export default defineConfig({
    resolve: {
        alias: [{ find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` }],
    },
    test: {
        environment: "node",
        include: ["src/**/*.test.ts", "src/**/*.test.tsx"],
    },
});
