import { psiDeTests } from "../../../pside-vitest.mjs";
import path from "path";
import { defineConfig } from "vitest/config";

// The tests cover the page's words and paths, the steps it takes with the
// client plugin (the plugin mocked at its API: src/test/fake-plugin.ts),
// what the list and the dialogs draw, and what a drop becomes: without a
// browser, a node or a chain.
export default defineConfig({
    plugins: [psiDeTests(__dirname)],
    resolve: {
        preserveSymlinks: true,
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            {
                find: /^@shared\//,
                replacement: `${path.resolve(__dirname, "../../../shared-ui")}/`,
            },
        ],
    },
    test: {
        environment: "happy-dom",
        include: ["src/**/*.test.ts", "src/**/*.test.tsx"],
    },
});
