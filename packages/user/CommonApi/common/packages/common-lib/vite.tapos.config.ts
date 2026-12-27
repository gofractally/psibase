// vite.tapos.config.ts
//
// `@psibase/common-lib/tapos`: a transaction's header for a signer in a
// page, and the reader of the chain's signing head (src/tapos.ts, with
// src/signing-head.ts), by themselves. The one part of the library that
// takes the format library with it: built apart, so that the library's
// main bundle does not carry it. Besides that it holds the two modules
// tapos.ts builds on (transaction-bytes.ts, refusal.ts), which import
// nothing.
import path from "path";
import { defineConfig } from "vite";

const serviceDir = path.resolve(__dirname);

export default defineConfig({
    build: {
        lib: {
            entry: path.resolve(serviceDir, "src/tapos.ts"),
            formats: ["es"],
            fileName: "tapos",
        },
        // Beside the library's own files, which the first build made.
        emptyOutDir: false,
        minify: true,
        sourcemap: false,
    },
});
