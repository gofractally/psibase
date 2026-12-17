import { defineConfig } from "vitest/config";

// The tests are of the page with the dummy hooks: what it shows and what it
// asks of its hooks, drawn in happy-dom. No browser, no plugin, no node.
export default defineConfig({
    test: {
        environment: "happy-dom",
        include: ["src/**/*.test.ts"],
    },
});
