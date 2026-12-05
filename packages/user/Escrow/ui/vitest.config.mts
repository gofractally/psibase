import { defineConfig } from "vitest/config";

// The tests cover pure modules only (parsing, amounts, wording): no DOM,
// no plugin, no aliases.
export default defineConfig({
    test: {
        environment: "node",
        include: ["src/**/*.test.ts"],
    },
});
