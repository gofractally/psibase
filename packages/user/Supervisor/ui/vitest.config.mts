import path from "path";
import { defineConfig } from "vitest/config";
import tsconfigPaths from "vite-tsconfig-paths";

// THE LOGIN PROMPT'S "CREATE AN ACCOUNT" IS DRAWN HERE TOO (login-prompt/): the prompt's page
// (packages/user/Host/LoginPrompt/ui) has no test tools of its own, and this package, whose frame shows that
// prompt, has React, happy-dom and vitest. `@shared` is the shared UI the prompt's page is made of.
export default defineConfig({
    plugins: [tsconfigPaths()],
    resolve: {
        alias: {
            "@": path.resolve(import.meta.dirname, "src"),
            "@shared": path.resolve(import.meta.dirname, "../../../shared-ui"),
            "@psibase/common-lib": path.resolve(
                import.meta.dirname,
                "../../CommonApi/common/packages/common-lib/src",
            ),
        },
    },
    test: {
        environment: "happy-dom",
        include: ["src/**/*.test.ts", "login-prompt/**/*.test.ts"],
        setupFiles: ["src/test/setup.ts"],
    },
});
