import { defineConfig } from "vitest/config";

// The dock's pieces without a browser: addresses, what is kept per account,
// and what a frame may say.
export default defineConfig({
    test: {
        environment: "node",
        include: ["src/**/*.test.ts"],
    },
});
