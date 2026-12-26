import path from "path";
import { type Plugin, defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
} from "../../../../vite.shared";
import { pqlPrepared } from "./pql-prepared.vite";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// THE SHARED ACCOUNT'S HOOKS ARE A SECOND ENTRY OF THIS BUILD (src/account-hooks.js), SERVED AS `/hooks.js`: the
// one module that reads and sends for the page of a shared account (../site/index.html), which the account page's
// module (packages/system/AuthSig/ui/site/main.js, plain and unbuilt) imports by that name. It is built here
// because its watched query is prepared when a page is built. Three things are its own:
//   - ITS NAME IS FIXED, `hooks.js` at the site's root, since a plain module names it; the shared rule would name
//     it by its content under assets/. (So it is not on `/_immutable.txt`, and is asked about at every load, as
//     the plain file it replaces was. What it shares with the page below is under assets/ as ever.)
//   - ITS EXPORTS ARE KEPT (`SAMPLE`, `hooks`): a page's build drops an entry's exports unless told.
//   - THE LIBRARY IS NOT BUILT INTO IT: it imports the node's own `/common/common-lib.js`, as the account page's
//     module does, so that page holds ONE library and one connection to its host (`external`, below).
const accountHooks = (): Plugin => ({
    name: "auth-multi-account-hooks",
    apply: "build",
    buildStart() {
        this.emitFile({ type: "chunk", id: path.resolve(appDirectory, "src/account-hooks.js"), fileName: "hooks.js", preserveSignature: "strict" });
    },
});

// The "New shared account" page of auth-multi: a static page on its CLIENT PLUGIN, with
// no framework and no shared UI (as packages/user/Profiles/ui). The
// supervisor's library is part of the page's own files (vite.shared.ts,
// gofractally/psibase#2315).
//
// THE HOOKS ARE THE BUILD'S CHOICE: `#hooks` is src/hooks-live.ts here (the
// client plugin) and src/hooks-dummy.ts in vite.mock.config.mts. Nothing in
// the page asks which. THE QUERIES ARE PREPARED HERE (pql-prepared.vite.ts):
// a `*.graphql` file is imported as the prepared query.
export default defineConfig((config) => ({
    plugins: [
        pqlPrepared(),
        createSharedViteConfig({ manualChunks: {} }),
        createPsibaseConfig(config, { appDirectory }),
        accountHooks(),
    ],
    resolve: {
        alias: [{ find: "#hooks", replacement: path.resolve(appDirectory, "src/hooks-live.ts") }],
    },
    build: {
        minify: true,
        sourcemap: false,
        modulePreload: false,
        rollupOptions: {
            input: { main: path.resolve(appDirectory, "new.html") },
            // (The account page's library: see `accountHooks`.)
            external: ["/common/common-lib.js"],
        },
    },
}));
