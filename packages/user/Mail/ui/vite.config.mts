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

// The Mail page: a view of the mail app's client plugin
// (/client/client-plugin.wasm).
export default defineConfig((config) => ({
    resolve: { preserveSymlinks: true },
    plugins: [
        {
            name: "mail-pside-entry",
            transformIndexHtml: {
                order: "pre",
                handler: (html) => html.replace('src="/ui/src/main.tsx"', 'src="/src/main.tsx"'),
            },
        },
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
