/// <reference types="node" />
// THE UI LOOP (packages/user/UI-LOOP.md): one plugin an app's page adds to its own vite.config.
//
// 1. THE DATA LAYER. A page reaches everything outside itself through one module, `src/data` (its `api.ts` says
//    what there is, in types). Two files answer it: `src/data/live.ts` (the supervisor, the app's plugin, pql) and
//    `src/data/dummy.ts` (made-up answers kept in the app's own folder, with scenarios). Which one a build carries
//    is decided here and nowhere else: the mode `dummy` takes the dummy one, every other mode the live one. The
//    other file is not in the build at all.
//
//    A page whose own entry is not on the data layer yet (it was written before this) names a `review` module:
//    the screens under review, which the dummy server draws in place of the page's entry.
//
// 2. `vite --mode dummy` (an app's `yarn dev`): the page with dummy data and hot reload, no chain and no supervisor,
//    drawn inside a stand-in for the dock (frame.html: the bar, Dark/Auto/Light, a phone's width and a desk's),
//    with the screens and scenarios the app lists in `src/data/screens.json` switchable from a panel outside the
//    frame. On 127.0.0.1 only.
import fs from "fs";
import type { IncomingMessage, ServerResponse } from "http";
import path from "path";
import { type ConfigEnv, type Plugin, build } from "vite";

const here = path.resolve(__dirname);
const commonLib = path.resolve(here, "../user/CommonApi/common/packages/common-lib");

export interface UiLoopOptions {
    appDirectory: string;
    /**
     * False for a page that IS the dock (Home): the stand-in draws no bar over it.
     */
    dock?: boolean;
    /**
     * For a page whose own entry is not on the data layer yet: the module the dummy server draws in the entry's
     * place (`/src/review.tsx`), the screens under review. The page's own files are not touched, and a live build
     * has nothing of it. A page that is on the data layer names none: its own entry is what is drawn.
     */
    review?: string;
}

/** What an app says about itself in its own `package.json`, under "psibase". */
export interface AppFacts {
    /** The app's account: whose site the page is. */
    account: string;
    /** The app's name as the dock's bar says it. */
    title: string;
    /** The port of its dummy server. */
    devPort: number;
}

export const appFacts = (appDirectory: string): AppFacts => {
    const said = JSON.parse(fs.readFileSync(path.resolve(appDirectory, "package.json"), "utf8")).psibase ?? {};
    for (const key of ["account", "title", "devPort"])
        if (said[key] === undefined) throw new Error(`ui-loop: ${appDirectory}/package.json has no "psibase": { "${key}": … }`);
    return said as AppFacts;
};

/** The screens an app lists for the panel and the review index: `src/data/screens.json`. */
export interface Screen {
    id: string;
    title: string;
    /** Where the screen is in the page: what follows the page's address (`#/host/psiber`). */
    path: string;
    /** The scenarios worth looking at on this screen, by the names `src/data/dummy.ts` answers to. */
    scenarios: string[];
}

export const screensOf = (appDirectory: string): Screen[] =>
    JSON.parse(fs.readFileSync(path.resolve(appDirectory, "src/data/screens.json"), "utf8")).screens;

const send = (res: ServerResponse, type: string, body: string) => {
    res.statusCode = 200;
    res.setHeader("Content-Type", type);
    res.setHeader("Cache-Control", "no-store");
    res.end(body);
};

export function uiLoop(config: ConfigEnv, options: UiLoopOptions): Plugin {
    const { appDirectory, dock = true, review } = options;
    const dummy = config.mode === "dummy";
    const facts = appFacts(appDirectory);
    // The person's scheme before the first picture: the library's own script, built once from its source.
    let preferences: Promise<string> | undefined;
    const preferencesScript = () =>
        (preferences ??= build({
            configFile: false,
            logLevel: "silent",
            build: {
                write: false,
                minify: false,
                lib: { entry: path.resolve(commonLib, "src/preferences.ts"), formats: ["iife"], name: "psibasePreferences" },
            },
        }).then((out) => {
            const first = Array.isArray(out) ? out[0] : out;
            if (!("output" in first)) throw new Error("ui-loop: the preferences script was not built");
            return first.output[0].code;
        }));
    return {
        name: "psibase-ui-loop",
        config: () => ({
            resolve: {
                alias: [{ find: /^@data-impl$/, replacement: path.resolve(appDirectory, "src/data", dummy ? "dummy" : "live") }],
            },
            ...(dummy ? { server: { host: "127.0.0.1", port: facts.devPort, strictPort: true }, clearScreen: false } : {}),
        }),
        transformIndexHtml: {
            order: "pre",
            handler: (html, ctx) => {
                // (The page itself: a second document of the app, an approval page or a helper frame, is as it is.)
                if (!dummy || !review || ctx.path !== "/index.html") return html;
                const entry = /<script type="module" src="[^"]+"><\/script>/;
                if (!entry.test(html)) throw new Error("ui-loop: the page has no module entry to put the review in place of");
                return html.replace(entry, `<script type="module" src="${review}"></script>`);
            },
        },
        configureServer(server) {
            if (!dummy) return;
            const frame = () =>
                fs
                    .readFileSync(path.resolve(here, "frame.html"), "utf8")
                    .replace(
                        '"__LOOP__"',
                        JSON.stringify({ ...facts, dock, screens: screensOf(appDirectory) }).replace(/</g, "\\u003c"),
                    );
            server.middlewares.use((req: IncomingMessage, res: ServerResponse, next: () => void) => {
                const at = (req.url ?? "").split("?")[0];
                if (at === "/__loop" || at === "/__loop/") return send(res, "text/html; charset=utf-8", frame());
                if (at === "/common/preferences.js")
                    return void preferencesScript().then(
                        (code) => send(res, "text/javascript", code),
                        (error) => {
                            res.statusCode = 500;
                            res.end(String(error));
                        },
                    );
                // (A page preloads the library; with dummy data nothing imports it.)
                if (at === "/common/common-lib.js") return send(res, "text/javascript", "export {};");
                next();
            });
            const said = server.printUrls.bind(server);
            server.printUrls = () => {
                said();
                server.config.logger.info(`  ➜  In the dock's stand-in: http://127.0.0.1:${facts.devPort}/__loop`);
            };
        },
    };
}
