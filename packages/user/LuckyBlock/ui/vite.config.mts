import fs from "node:fs";
import path from "node:path";
import { defineConfig, type PreviewServer, type ViteDevServer } from "vite";

import { createPsibaseConfig, createSharedViteConfig, getSharedUIPlugins, verifyViteCache } from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// Installed by the plugin in production. Serve the same binary for local spins.
function serveGenerator(server: ViteDevServer | PreviewServer) {
    server.middlewares.use("/pow.wasm", (_req, res) => {
        fs.readFile(path.resolve(appDirectory, "../client-plugin/dist/pow.wasm"), (error, data) => {
            if (error) {
                res.statusCode = 404;
                res.end("Build the WasmPow client plugin first.");
                return;
            }
            res.setHeader("Content-Type", "application/wasm");
            res.end(data);
        });
    });
}

export default defineConfig((config) => ({
    plugins: [
        { name: "wasmpow-practice", configureServer: serveGenerator, configurePreviewServer: serveGenerator },
        createSharedViteConfig({ manualChunks: { vendor: ["react", "react-dom"] } }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
    ],
    build: { minify: true, sourcemap: false },
}));
