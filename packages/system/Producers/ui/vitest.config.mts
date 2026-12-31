import path from "path";
import { defineConfig } from "vitest/config";

export default defineConfig({
    resolve: {
        alias: [
            { find: /^@\/generated\/.*\.pql$/, replacement: path.resolve(__dirname, "src/test/fake-queries.ts") },
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            { find: /^@psibase\/common-lib$/, replacement: path.resolve(__dirname, "../../../user/CommonApi/common/packages/common-lib/src/index.ts") },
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
