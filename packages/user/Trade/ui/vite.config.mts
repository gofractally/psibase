import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    getSharedUIPlugins,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The Trade page: a view of the trade app's client plugin
// (/client/client-plugin.wasm). `--mode mock` builds the same page over the
// test double of the service (src/mock; `yarn build:mock` moves it to
// dist-mock: the shared configuration fixes the output to dist), for development
// and the measurements; the ordinary build has none of the mock.
export default defineConfig((config) => ({
    // (The mock is served from any directory.)
    base: config.mode === "mock" ? "./" : undefined,
    plugins: [
        createSharedViteConfig({
            manualChunks: {
                vendor: ["react", "react-dom"],
            },
        }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
    ],
    build: {
        minify: true,
        sourcemap: false,
    },
}));
