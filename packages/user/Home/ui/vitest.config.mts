import path from "path";
import { defineConfig } from "vitest/config";

import { pqlPrepared } from "./pql-prepared.vite";

// The dock's pieces without a browser: addresses, what is kept per account,
// and what a frame may say.
//
// A piece that asks the dock's hooks (`#hooks`, src/hooks.ts) has the DUMMY ones here: sample data in memory, put in
// whatever state a test wants. (The live ones are tested by name, src/hooks-live.test.ts, with the supervisor's
// answers given by the test. They import the dock's live queries, which are prepared here as a build prepares them.)
export default defineConfig({
    plugins: [pqlPrepared()],
    resolve: {
        alias: [{ find: "#hooks", replacement: path.resolve(__dirname, "src/hooks-dummy.ts") }],
    },
    test: {
        environment: "node",
        include: ["src/**/*.test.ts"],
    },
});
