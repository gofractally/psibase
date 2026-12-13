import path from "path";
import { defineConfig } from "vite";

import { getSharedUIPlugins } from "../../../vite.shared";

// The layout harness (./harness): the page over a played plugin, as one static site. Not part of the package.
//   yarn vite build -c vite.harness.config.mts --outDir <a scratch directory>
export default defineConfig({
    root: path.resolve(__dirname, "harness"),
    base: "./",
    plugins: [...getSharedUIPlugins()],
    resolve: {
        alias: [
            { find: /^@\//, replacement: `${path.resolve(__dirname, "src")}/` },
            { find: /^@psibase\/common-lib$/, replacement: path.resolve(__dirname, "src/test/common-lib.ts") },
            { find: /^@shared\//, replacement: `${path.resolve(__dirname, "../../../shared-ui")}/` },
        ],
    },
    build: { emptyOutDir: false },
});
