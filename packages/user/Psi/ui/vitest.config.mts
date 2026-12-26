import path from "path";
import { defineConfig } from "vitest/config";

// The tests are of the page as it is drawn (happy-dom) from the bytes the
// plugin's own tests wrote (src/fixtures, kept by
// ../client-plugin/tests/live.rs), read with the queries the build prepared
// (src/generated). No browser, no plugin, no node.
export default defineConfig({
    resolve: {
        preserveSymlinks: true,
        alias: [{ find: "@psibase/common-lib", replacement: path.resolve(__dirname, "../../CommonApi/common/packages/common-lib/src") }],
    },
    test: {
        environment: "happy-dom",
        include: ["src/**/*.test.ts"],
    },
});
