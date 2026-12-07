import { defineConfig } from "vitest/config";

// The tests cover what the apps section draws from what the landing
// page's client plugin answers (the plugin faked at its API): without a
// browser, a node or a chain.
export default defineConfig({
    test: {
        environment: "node",
        include: ["src/**/*.test.ts"],
    },
});
