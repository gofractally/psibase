import path from "path";
import { defineConfig } from "vitest/config";

export default defineConfig({
    resolve: {
        preserveSymlinks: true,
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            { find: /^@shared\//, replacement: `${path.resolve(__dirname, "../../../shared-ui")}/` },
        ],
    },
    test: { environment: "node", include: ["src/**/*.test.ts", "src/**/*.test.tsx"] },
});
