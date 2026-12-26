import path from "path";
import { defineConfig } from "vitest/config";

export default defineConfig({
    esbuild: { jsx: "automatic" },
    resolve: {
        preserveSymlinks: true,
        alias: [
            { find: /^\.\.\/spec$/, replacement: path.resolve(__dirname, "vitest-adapter.ts") },
            { find: /^\.\.\/\.\.\/ui\//, replacement: __dirname + "/" },
            { find: /^@psibase\/common-lib$/, replacement: path.resolve(__dirname, "tests/host.ts") },
        ],
    },
    test: {
        environment: "node",
        css: true,
        include: ["tests/**/*.test.ts", "tests/**/*.test.tsx"],
    },
});
