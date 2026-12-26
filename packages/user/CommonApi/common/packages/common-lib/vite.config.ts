// vite.config.ts
import path from "path";
import { defineConfig } from "vite";
import dts from "vite-plugin-dts";

const serviceDir = path.resolve(__dirname);

// THE ROBOTS' PARTS (src/robot-parts.ts) are the one file the library fetches when it is asked to (src/robots.ts):
// the ES build writes them beside the library as `robot-parts.js`. THE NAME IS STABLE, with no hash in it: the file
// is served by name, as the library is, so whatever serves `common-lib.js` lists `robot-parts.js` beside it. (The
// UMD build cannot fetch a part of itself and has the parts inside.) test/robot-parts-chunk.test.mjs holds this.
const PARTS = "robot-parts";

// https://vitejs.dev/guide/build.html#library-mode
export default defineConfig({
    build: {
        lib: {
            entry: path.resolve(serviceDir, "src/index.ts"),
            name: "@psibase/common-lib",
            fileName: "common-lib",
        },
        minify: true,
        sourcemap: false,
        rollupOptions: {
            output: {
                chunkFileNames: (chunk) => (chunk.name === PARTS ? `${PARTS}.js` : "[name]-[hash].js"),
            },
        },
    },
    plugins: [
        dts(),
    ],
});