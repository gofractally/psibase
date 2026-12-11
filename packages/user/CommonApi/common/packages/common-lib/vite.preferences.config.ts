// vite.preferences.config.ts
//
// `/common/preferences.js`: the user's preferences by themselves (src/preferences.ts), as a script that is NOT a
// module, for a page's <head>: `<script src="/common/preferences.js"></script>`. A script there is read before the
// page is drawn, so the page's first picture is already in the person's scheme (a module is read after it). The
// library and the account module carry the same file and find what this one started (it is kept on the window).
import path from "path";
import { defineConfig } from "vite";

const serviceDir = path.resolve(__dirname);

export default defineConfig({
    build: {
        lib: {
            entry: path.resolve(serviceDir, "src/preferences.ts"),
            formats: ["iife"],
            name: "psibasePreferences",
            fileName: () => "preferences.js",
        },
        // Beside the library's own files, which the first build made.
        emptyOutDir: false,
        minify: true,
        sourcemap: false,
    },
});
