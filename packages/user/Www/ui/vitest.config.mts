import { defineConfig } from "vitest/config";

// The tests cover what the page says before its scripts run, where its
// links go, and the one part that depends on who is signed in: without a
// browser, a node or a chain.
export default defineConfig({
    test: {
        environment: "node",
        include: ["src/**/*.test.ts"],
    },
});
