import { readFileSync } from "node:fs";
import path from "node:path";
import { defineConfig } from "vite";

import {
    contentName,
    createPsibaseConfig,
    createSharedViteConfig,
    getSharedUIPlugins,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// Chat's PsiDE entry references a local preferences script. Keep that same
// script in the workspace build under the shared immutable asset convention.
const preferences = readFileSync(path.join(appDirectory, "preferences.js"));
const preferenceAsset = contentName("preferences", ".js", preferences);

// The Chat page: a view of the chat app's client plugin
// (/client/client-plugin.wasm).
export default defineConfig((config) => ({
    resolve: { preserveSymlinks: true },
    plugins: [
        {
            name: "chat-workspace-entry",
            generateBundle() {
                this.emitFile({ type: "asset", fileName: preferenceAsset, source: preferences });
            },
            transformIndexHtml: {
                order: "pre" as const,
                handler(html: string) {
                    return html
                        .replace('src="/ui/src/main.tsx"', 'src="/src/main.tsx"')
                        .replace('src="/preferences.js"', config.command === "serve" ? 'src="/preferences.js"' : `src="/${preferenceAsset}"`);
                },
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
