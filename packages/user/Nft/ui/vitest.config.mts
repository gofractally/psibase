import path from "path";
import { defineConfig } from "vitest/config";

// The tests are of the page as it is drawn (happy-dom): with the dummy hooks
// (src/hooks-dummy.ts), pressed as a person presses it, and with the live
// hooks on the bytes the plugin's own test wrote (src/fixtures, kept by
// ../client-plugin/tests/page.rs), read with the query the build prepared
// (src/generated). No browser, no plugin, no node.
export default defineConfig({
    resolve: {
        alias: [{ find: "@psibase/common-lib", replacement: path.resolve(__dirname, "../../CommonApi/common/packages/common-lib/src") }],
    },
    test: {
        environment: "happy-dom",
        include: ["src/**/*.test.ts"],
    },
});
