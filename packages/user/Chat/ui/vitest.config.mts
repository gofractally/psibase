import path from "node:path";
import { defineConfig } from "vitest/config";

// The same browser assertions run through PsiDE's frame or Vitest. Keep
// the workspace's module identity, including when app is a local link.
const ui = (name: string) => path.resolve(__dirname, name);
export default defineConfig({
    esbuild: { jsx: "automatic" },
    resolve: {
        preserveSymlinks: true,
        alias: [
            { find: /^\.\.?\/(spec|act)$/, replacement: ui("test-host.ts") },
            { find: /^(?:\.\.\/)+ui\//, replacement: ui(".") + "/" },
            { find: /^@psibase\/common-lib$/, replacement: ui("tests/test/common-lib.ts") },
            { find: /^\.\.\/lib\/group-picture$/, replacement: ui("tests/picture.ts") },
        ],
    },
    test: {
        environment: "happy-dom",
        include: ["tests/**/*.test.ts", "tests/**/*.test.tsx"],
        exclude: ["tests/core.test.ts"],
    },
});
