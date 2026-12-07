import { defineConfig } from "vitest/config";

// The page's pieces without a browser: keys and the pointer, the loader of
// modules, the user's files, and the shell (cli-host.wasm) run with real
// terminal views where the build has made them.
export default defineConfig({
    test: {
        environment: "node",
        include: ["src/**/*.test.ts"],
    },
});
