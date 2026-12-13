import path from "path";
import { defineConfig } from "vite";

import { uiLoop } from "../../../ui-loop/vite";
import {
    createPsibaseConfig,
    createSharedViteConfig,
    getSharedUIPlugins,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The Resources page: a view of the resource service's client plugin
// (/client/client-plugin.wasm), drawn with the shared UI; its charts are SVG drawn here.
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig({
            manualChunks: {
                vendor: ["react", "react-dom"],
            },
        }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
        // The data layer of the screens under review (src/data), and the dummy server, which draws src/review.tsx in
        // place of the page (packages/user/UI-LOOP.md).
        uiLoop(config, { appDirectory, review: "/src/review.tsx" }),
    ],
    build: {
        minify: true,
        sourcemap: false,
    },
}));
