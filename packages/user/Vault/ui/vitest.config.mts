import path from "path";
import { defineConfig } from "vitest/config";

// The tests cover pure modules only (parsing, amounts, wording): no DOM,
// no plugin. ONE alias: the shared library's entry `./tapos` (a
// transaction's header and the reader of the chain's signing head), which
// the page's build resolves by that name (packages/vite.shared.ts): here
// it is the same source file.
export default defineConfig({
    resolve: {
        alias: {
            "@psibase/common-lib/tapos": path.resolve(import.meta.dirname, "../../CommonApi/common/packages/common-lib/src/tapos.ts"),
        },
    },
    test: {
        environment: "node",
        include: ["src/**/*.test.ts"],
    },
});
