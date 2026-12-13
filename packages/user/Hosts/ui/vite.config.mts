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

// The Hosts page, drawn with the shared UI. Its data layer (src/data) is the live one, or with `--mode dummy`
// the made-up one (packages/user/UI-LOOP.md).
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig({ manualChunks: { vendor: ["react", "react-dom"] } }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
        uiLoop(config, { appDirectory }),
    ],
    build: { minify: true, sourcemap: false },
}));
