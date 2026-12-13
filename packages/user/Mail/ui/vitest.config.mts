import path from "path";
import { defineConfig } from "vitest/config";

// The tests read the page's sources and draw its parts over a plugin played at its API: no browser, no node.
export default defineConfig({
    resolve: {
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            // The supervisor's library loads only in a browser.
            { find: /^@psibase\/common-lib$/, replacement: path.resolve(__dirname, "src/test/common-lib.ts") },
            { find: /^@shared\//, replacement: `${path.resolve(__dirname, "../../../shared-ui")}/` },
        ],
    },
    test: { environment: "node", include: ["src/**/*.test.ts", "src/**/*.test.tsx"] },
});
