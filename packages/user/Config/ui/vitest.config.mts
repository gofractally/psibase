import path from "path";
import { defineConfig } from "vitest/config";

// The tests cover what a page says and what it asks of its hooks (the
// hooks mocked at their API): without a browser, a node or a chain.
export default defineConfig({
    resolve: {
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            { find: /^@psibase\/common-lib$/, replacement: path.resolve(__dirname, "../../CommonApi/common/packages/common-lib/src/index.ts") },
            { find: /^@shared\//, replacement: `${path.resolve(__dirname, "../../../shared-ui")}/` },
        ],
    },
    test: {
        environment: "node",
        include: ["src/**/*.test.ts", "src/**/*.test.tsx"],
    },
});
