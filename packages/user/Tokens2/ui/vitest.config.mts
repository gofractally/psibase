import path from "path";
import { defineConfig } from "vitest/config";

// The tests need no browser: pure modules (parsing, amounts, links, the
// store against a stand-in plugin), and the page's row components drawn
// to markup (react-dom/server) from the cases the client plugin's own
// tests make (src/view-cases.test.tsx).
const packages = path.resolve(__dirname, "../../..");

export default defineConfig({
    esbuild: { jsx: "automatic" },
    resolve: {
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            {
                find: /^@shared\//,
                replacement: `${path.resolve(packages, "shared-ui")}/`,
            },
            {
                find: /^@psibase\/common-lib$/,
                replacement: path.resolve(
                    packages,
                    "user/CommonApi/common/packages/common-lib/src",
                ),
            },
        ],
    },
    test: {
        environment: "node",
        include: ["src/**/*.test.{ts,tsx}"],
    },
});
