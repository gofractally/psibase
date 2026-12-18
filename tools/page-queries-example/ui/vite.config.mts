import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    getSharedUIPlugins,
    verifyViteCache,
} from "../../../packages/vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The page-queries example: a page as every page under packages/ is built
// (the shared configuration, nothing of its own for its queries), which
// imports one prepared query. It is in no package: it is here so that the
// build step that prepares a page's queries is built and tested on head.
export default defineConfig((config) => ({
    plugins: [
        // (No framework: the page is one module and the run time.)
        createSharedViteConfig({ manualChunks: {} }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
    ],
    build: {
        minify: true,
        sourcemap: false,
    },
}));
