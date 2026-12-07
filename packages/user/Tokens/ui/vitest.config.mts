import path from "path";
import { defineConfig } from "vitest/config";

// The tests cover pure modules (parsing, amounts, wording) and what the
// page DRAWS of the client plugin's display-ready records (the cases
// every view is held to, ../client-plugin/tests/view-cases.json): drawn
// to markup without a browser, a plugin or a chain.
export default defineConfig({
    resolve: {
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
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
