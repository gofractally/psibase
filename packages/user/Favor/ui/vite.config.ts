import { defineConfig } from "vite";
import { fileURLToPath } from "node:url";

// Favor's page is built by itself (npm, this folder's own node_modules),
// not with the workspace's shared configuration: see README.md, "The page".
// The host's library is not bundled: the node serves it
// (/common/common-lib.js), as for every psibase page.
export default defineConfig({
    resolve: {
        preserveSymlinks: true,
        alias: { "@psibase/common-lib": "/common/common-lib.js" },
        dedupe: ["react", "react-dom"],
    },
    plugins: [
        {
            // `/_immutable.txt`: the files this build named by their content, one
            // path a line. The site's server keeps a file for good only if
            // it is on this list (packages/user/Ipfs/SITES.md). THE SAME
            // RULE as `immutableList` in packages/vite.shared.ts, which this
            // page's build does not load.
            name: "immutable-list",
            generateBundle: {
                order: "post" as const,
                handler(_: unknown, bundle: Record<string, unknown>) {
                    const hashed = (name: string) => {
                        const match = /(?:^|\/)assets\/(?:.*\/)?[^/]*[-.]([A-Za-z0-9_-]{8})\.[^./]+$/.exec(name);
                        return !!match && /[0-9A-Z]/.test(match[1]);
                    };
                    const names = Object.keys(bundle).filter(hashed).sort();
                    (this as unknown as { emitFile: (file: object) => void }).emitFile({
                        type: "asset",
                        fileName: "_immutable.txt",
                        source: names.map((name) => `${name}\n`).join(""),
                    });
                },
            },
        },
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
