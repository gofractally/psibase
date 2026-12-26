import { psiDeTests } from "../../../pside-vitest.mjs";
import path from "path";
import { defineConfig } from "vitest/config";

// The tests cover the page's words and the links it reads, what each
// section draws from what the client plugin answers (the plugin mocked at
// its API: src/test/fake-plugin.ts), and the plugin call each button
// makes: without a browser, a node or a chain.
export default defineConfig({
    plugins: [psiDeTests(__dirname)],
    resolve: {
        preserveSymlinks: true,
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            // (The page takes `needsUser` and `dock` from the library, which the node serves at run time: here, its source.)
            { find: /^@psibase\/common-lib$/, replacement: path.resolve(__dirname, "../../CommonApi/common/packages/common-lib/src/index.ts") },
            {
                find: /^@shared\//,
                replacement: `${path.resolve(__dirname, "../../../shared-ui")}/`,
            },
        ],
    },
    test: {
        environment: "happy-dom",
        include: ["src/**/*.test.ts", "src/**/*.test.tsx"],
    },
});
