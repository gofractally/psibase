// vite.account.config.ts
//
// `/common/account.js`: the account module by itself (src/account.ts), for
// a page that has no use for the rest of the library when it loads (the
// home page's landing view). The one thing it shares with the library, the
// call to the app's client plugin, it asks the library for at that call:
// `/common/common-lib.js`, on the page's own host, as every app has it.
import path from "path";
import { defineConfig } from "vite";

const serviceDir = path.resolve(__dirname);
const LIBRARY = "/common/common-lib.js";

export default defineConfig({
    build: {
        lib: {
            entry: path.resolve(serviceDir, "src/account.ts"),
            formats: ["es"],
            fileName: "account",
        },
        // Beside the library's own files, which the first build made.
        emptyOutDir: false,
        minify: true,
        sourcemap: false,
    },
    plugins: [
        {
            name: "the-library-is-the-served-one",
            enforce: "pre",
            resolveId: (source, importer) =>
                source === "./client-plugin" && importer?.endsWith("/src/account.ts")
                    ? { id: LIBRARY, external: true }
                    : null,
        },
    ],
});
