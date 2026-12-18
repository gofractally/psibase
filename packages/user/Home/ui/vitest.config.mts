import path from "path";
import { defineConfig } from "vitest/config";

// The dock's pieces without a browser: addresses, what is kept per account,
// and what a frame may say.
//
// A piece that asks the dock's hooks (`#hooks`, src/hooks.ts) has the DUMMY ones here: sample data in memory, put in
// whatever state a test wants. (The live ones are tested by name, src/hooks-live.test.ts, with the supervisor's
// answers given by the test.)
export default defineConfig({
    resolve: {
        alias: [{ find: "#hooks", replacement: path.resolve(__dirname, "src/hooks-dummy.ts") }],
    },
    test: {
        environment: "node",
        include: ["src/**/*.test.ts"],
    },
});
