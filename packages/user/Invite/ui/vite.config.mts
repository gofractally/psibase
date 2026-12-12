import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// Two pages. The app's own (index.html): a view of the invite service's
// client plugin, in the dock or on its own host. And the script of the
// ACCEPT page, whose document the invite service's query service writes
// for each invite (`/i/<id>`, packages/user/Invite/query-service/src/page.rs):
// that document names `/accept.js` and `/accept.css` (the style is
// public/accept.css, copied as it is; the script: `accept-entry` below).
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig({ manualChunks: {} }),
        createPsibaseConfig(config, { appDirectory }),
        {
            // The accept page's document names `/accept.js`, whatever this build calls the script's file
            // (the shared configuration names every file by its contents): one line that imports it.
            name: "accept-entry",
            generateBundle(_options, bundle) {
                const entry = Object.values(bundle).find((file) => file.type === "chunk" && file.isEntry && file.name === "accept");
                if (!entry) throw new Error("the accept page's script was not built");
                this.emitFile({ type: "asset", fileName: "accept.js", source: `import "./${entry.fileName}";\n` });
            },
        },
    ],
    build: {
        minify: true,
        sourcemap: false,
        modulePreload: false,
        rollupOptions: {
            input: {
                main: path.resolve(appDirectory, "index.html"),
                accept: path.resolve(appDirectory, "src/accept.ts"),
            },
        },
    },
}));
