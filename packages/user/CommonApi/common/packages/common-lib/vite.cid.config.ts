// vite.cid.config.ts
//
// `@psibase/common-lib/cid`: the content-id module by itself (src/cid.ts),
// for code that computes an id and has no use for the rest of the library
// (the supervisor's log of the plugins it loaded; a store of files). It
// imports nothing.
import path from "path";
import { defineConfig } from "vite";

const serviceDir = path.resolve(__dirname);

export default defineConfig({
    build: {
        lib: {
            entry: path.resolve(serviceDir, "src/cid.ts"),
            formats: ["es"],
            fileName: "cid",
        },
        // Beside the library's own files, which the first build made.
        emptyOutDir: false,
        minify: true,
        sourcemap: false,
    },
});
