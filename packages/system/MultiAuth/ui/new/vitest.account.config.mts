import path from "path";
import { defineConfig } from "vitest/config";

// THE ACCOUNT PAGE'S DRAWING, tested offline: the page of a shared account (../site/index.html) is drawn by the
// account page's own module (packages/system/AuthSig/ui/site/main.js, plain modules that nothing builds), which
// has no package of its own to hold a test. The tests are here, in the one package of this service's pages that
// has the test tools, and take that module as it is served: its three absolute imports (`/common/common-lib.js`,
// `/hooks.js`, `/page-config.js`) are answered by the stand-ins in ./account-page.
//
//     yarn vitest run --config vitest.account.config.mts
const stand = (name: string) => path.resolve(__dirname, "account-page", name);
export default defineConfig({
    resolve: {
        alias: [
            { find: /^\/common\/common-lib\.js$/, replacement: stand("common-lib.stand-in.ts") },
            { find: /^\/hooks\.js$/, replacement: stand("hooks.stand-in.ts") },
            { find: /^\/page-config\.js$/, replacement: stand("page-config.stand-in.ts") },
            { find: /^\/security-data\.js$/, replacement: stand("security-data.stand-in.ts") },
        ],
    },
    test: {
        environment: "happy-dom",
        include: ["account-page/**/*.test.ts"],
    },
});
