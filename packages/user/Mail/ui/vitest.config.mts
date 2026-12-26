import path from "path";
import { defineConfig } from "vitest/config";

// The standalone tests import their PsiDE runner and ../ui from tests/.
// The workspace exposes the same sources under this Vite project.
export default defineConfig({
    esbuild: { jsx: "automatic" },
    resolve: {
        preserveSymlinks: true,
        alias: [
            { find: /^\.\/spec$/, replacement: path.resolve(__dirname, "vitest-adapter.mts") },
            { find: /^\.\.\/ui\//, replacement: __dirname + "/" },
        ],
    },
    test: {
        css: true,
        environment: "happy-dom",
        include: ["tests/*.test.ts", "tests/*.test.tsx"],
    },
});
