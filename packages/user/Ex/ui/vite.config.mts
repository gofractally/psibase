import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    getSharedUIPlugins,
    verifyViteCache,
} from "../../../vite.shared";
import { pqlPrepared } from "./pql-prepared.vite";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The exchange's page (the app on the account `ex`): a view of the app's
// client plugin through ONE contract, src/hooks.ts. This build has the live
// hooks (src/hooks-live.ts); the mock build (vite.mock.config.mts) the dummy.
export default defineConfig((config) => ({
    // THE QUERIES ARE PREPARED HERE (pql-prepared.vite.ts): a `*.graphql` file is imported as the prepared query.
    plugins: [
        pqlPrepared(),
        createSharedViteConfig({
            manualChunks: {
                vendor: ["react", "react-dom"],
            },
        }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
    ],
    resolve: {
        alias: [
            { find: "#hooks", replacement: path.resolve(appDirectory, "src/hooks-live.ts") },
            { find: "#parts", replacement: path.resolve(appDirectory, "src/parts.ts") },
            { find: "#sources", replacement: path.resolve(appDirectory, "src/sources-none.ts") },
        ],
    },
    build: {
        minify: true,
        sourcemap: false,
    },
}));
