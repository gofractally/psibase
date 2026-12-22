import path from "path";
import { defineConfig } from "vite";

const appDirectory = path.resolve(__dirname);

// ONE FILE OF ACTIVITY'S PAGE IS BUILT HERE: dist/arguments.js, which the package serves as /js/arguments.js
// (the root CMakeLists.txt, "Activity"). It is the reader of an action's arguments that Config's page uses
// (packages/shared-ui/lib/action-arguments.ts) with what it reads the bytes with (PSIO's TypeScript), as one
// module of the page's own. The page itself stays the plain files of ../site: nothing of it is built, and it
// asks for this file only when a transaction's own screen is opened (../site/js/data.js).
export default defineConfig({
    resolve: {
        alias: [{ find: /^@shared\//, replacement: `${path.resolve(appDirectory, "../../../shared-ui")}/` }],
    },
    build: {
        outDir: "dist",
        emptyOutDir: true,
        minify: true,
        sourcemap: false,
        modulePreload: false,
        // (One module under its own name, with what it exports kept: the page imports it by that name.)
        rollupOptions: {
            input: { arguments: path.resolve(appDirectory, "src/arguments.ts") },
            preserveEntrySignatures: "strict",
            output: { format: "es", entryFileNames: "[name].js" },
        },
    },
});
