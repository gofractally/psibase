import path from "node:path";
import { defineConfig } from "vitest/config";

// Reuse the app's browser assertions and the PSSZ fixtures from the Rust plugin.
// The native entry test also loads the real CommonApi through the workspace.
export default defineConfig({
    resolve: {
        preserveSymlinks: true,
        alias: [
            { find: /^@\//, replacement: path.join(__dirname, "src/") },
            { find: /^(?:\.\.\/)+ui\//, replacement: path.join(__dirname, "./") },
            { find: /^(?:\.\.?\/)+(spec|fixtures|act|environment)$/, replacement: path.join(__dirname, "vitest-adapter.mts") },
            { find: /^.*\/bitcoindevkit_bg\.wasm\?bytes$/, replacement: path.join(__dirname, "vitest-adapter.mts") },
        ],
    },
    test: {
        environment: "node",
        include: ["src/main.test.ts", "tests/**/*.test.ts", "tests/**/*.test.tsx"],
        exclude: ["tests/main.test.ts"],
    },
});
