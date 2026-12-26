import fs from "node:fs";
import path from "node:path";
import { defineConfig, type PreviewServer, type ViteDevServer } from "vite";

import { createPsibaseConfig, createSharedViteConfig, getSharedUIPlugins, verifyViteCache } from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The package installs the miner beside the page (/miner.wasm). A local run of the page serves the same
// file from where the miner's build puts it.
function serveMiner(server: ViteDevServer | PreviewServer) {
    server.middlewares.use("/miner.wasm", (_req, res) => {
        fs.readFile(path.resolve(appDirectory, "../client-plugin/dist/miner.wasm"), (error, data) => {
            if (error) {
                res.statusCode = 404;
                res.end("Build PowerPlay's miner first.");
                return;
            }
            res.setHeader("Content-Type", "application/wasm");
            res.end(data);
        });
    });
}

export default defineConfig((config) => ({
    resolve: { preserveSymlinks: true },
    plugins: [
        { name: "powerplay-miner", configureServer: serveMiner, configurePreviewServer: serveMiner },
        createSharedViteConfig({ manualChunks: { vendor: ["react", "react-dom"] } }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
    ],
    build: { minify: true, sourcemap: false },
}));
