import path from "path";
import { defineConfig } from "vitest/config";

// The tests cover pure modules (parsing, amounts, wording) and what the
// page DRAWS of the client plugin's display-ready records (the cases
// every view is held to, ../client-plugin/tests/view-cases.json): drawn
// to markup without a browser, a plugin or a chain. One page test draws
// in a DOM (it names happy-dom itself): what a page shows after its own
// command (src/pages/issuer-sweep.test.tsx).
export default defineConfig({
    resolve: {
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            // (For a page drawn in a test: the library as its source, which the test replaces at its door.)
            {
                find: /^@psibase\/common-lib$/,
                replacement: path.resolve(
                    __dirname,
                    "../../CommonApi/common/packages/common-lib/src/index.ts",
                ),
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
