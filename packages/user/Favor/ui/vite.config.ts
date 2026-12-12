import { defineConfig } from "vite";
import { fileURLToPath } from "node:url";

// Favor's page is built by itself (npm, this folder's own node_modules),
// not with the workspace's shared configuration: see README.md, "The page".
// The host's library is not bundled: the node serves it
// (/common/common-lib.js), as for every psibase page.
export default defineConfig({
    resolve: {
        alias: { "@psibase/common-lib": "/common/common-lib.js" },
        dedupe: ["react", "react-dom"],
    },
    plugins: [
        {
            // The welcome page carries its own small sheet in itself: the app's one stylesheet is not asked for there.
            name: "welcome-has-its-own-sheet",
            transformIndexHtml: {
                order: "post" as const,
                handler: (html: string, ctx: { path: string }) => (ctx.path.endsWith("/welcome.html") ? html.replace(/\s*<link rel="stylesheet"[^>]*>/g, "") : html),
            },
        },
    ],
    build: {
        // Nothing is written into the style sheet as `data:` (the page's policy has no such source for fonts or styles).
        assetsInlineLimit: 0,
        target: "es2022",
        outDir: "dist",
        rollupOptions: {
            external: ["/common/common-lib.js"],
            input: {
                main: fileURLToPath(new URL("index.html", import.meta.url)),
                // The welcome page: one step of a new account's welcome,
                // shown by the dock (packages/user/Home/README.md, decision 21).
                welcome: fileURLToPath(new URL("welcome.html", import.meta.url)),
            },
        },
    },
});
