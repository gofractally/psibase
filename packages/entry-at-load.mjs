// A PAGE'S ENTRY FILE, RUN AS THE BROWSER RUNS IT AT LOAD, with a played window: for the test of each app's page
// that it is used in Home and never at its own address (common-lib `onlyInHome`, gofractally/psibase#2892).
//
// The entry (a page's `main.tsx`, `welcome.ts`, a plain site's script) is run once, top to bottom, where:
//   - the window is played: this address, and either the top of its tab or a frame of another page;
//   - `onlyInHome` is the library's OWN (common-lib src/dock.ts), asked of that played window: where the tab is
//     sent is what the library sends it to, and a page that does not ask it is sent nowhere; so are the library's
//     two answers on where Home is (`dockOrigin`, `appAddressInDock`: pure, of the address they are given), for an
//     entry that sends the tab to another place in Home than its own (an approval sheet: the app's front page);
//   - everything else the entry imports is played, and so are the document, `fetch` and the browser's stores:
//     every CALL into any of them, and everything set on them, is written down in `started`, in order.
// So `started` is what the entry itself did as it loaded: a plugin made, a root rendered, an element looked up, a
// listener added. What an imported module does when it is merely imported is not run here, and not covered.
//
// The entry is not matched as text: it is compiled (TypeScript's own `transpileModule`, from the page's own
// `typescript`) and run. A plain site's script has no compiler: its imports must be named ones, each on a line
// (and an `import("…")` in it is written down in `started` as `import <name>`, the module not loaded).
import { readFileSync } from "node:fs";
import vm from "node:vm";

import { appAddressInDock, dockOrigin, onlyInHome } from "./user/CommonApi/common/packages/common-lib/src/dock.ts";

/** Imports that are not the page starting: the picture's own building blocks, and styles. */
const QUIET = /^(react|react\/jsx-runtime)$|\.css$/;
// (The account module is the library too, for a page that carries it and not the whole: `/common/account.js`.)
const LIBRARY = /^(@psibase\/common-lib(\/account)?|\/common\/(common-lib|account)\.js)$/;

/**
 * @param {object} how
 * @param {string} how.file the entry file's path
 * @param {string} how.address the page's address, as the browser has it
 * @param {boolean} how.framed in a frame of another page (Home's); false: the top of its tab
 * @param {Record<string, unknown>} [how.real] imports that are NOT played, by the name the entry imports them under:
 *        the module itself, for an entry whose first question needs a real answer (a constant, a pure function)
 * @param {{ transpileModule: Function, ModuleKind: { CommonJS: number }, ScriptTarget: { ES2022: number }, JsxEmit: { ReactJSX: number } }} [how.ts]
 *        the page's own `typescript`; without it the entry is a plain script
 * @returns {{ went: string[], started: string[] }} where the tab was sent (`location.replace`, `assign`), and
 *          what the entry called or set as it loaded
 */
export const entryAtLoad = ({ file, address, framed, ts, real = {} }) => {
    /** @type {string[]} */
    const went = [];
    /** @type {string[]} */
    const started = [];
    const made = new Map();
    /** Something played: a call into it, or a value set on it, is written down under its name. */
    const played = (/** @type {string} */ name, quiet = false) => {
        if (made.has(name)) return made.get(name);
        const note = (/** @type {string} */ what) => void (quiet || started.push(what));
        const it = new Proxy(function () {}, {
            get: (_, key) => {
                if (key === Symbol.toPrimitive) return () => name;
                // (Not a promise, not a list, not a module with a default of its own kind.)
                if (typeof key === "symbol" || key === "then" || key === "__esModule") return undefined;
                return played(`${name}.${key}`, quiet);
            },
            set: (_, key) => (note(`${name}.${String(key)}=`), true),
            apply: () => (note(name), played(`${name}()`, quiet)),
            construct: () => (note(`new ${name}`), played(`${name}()`, quiet)),
        });
        made.set(name, it);
        return it;
    };

    const at = new URL(address);
    const location = {
        protocol: at.protocol,
        host: at.host,
        hostname: at.hostname,
        origin: at.origin,
        href: at.href,
        pathname: at.pathname,
        search: at.search,
        hash: at.hash,
        replace: (/** @type {string} */ to) => void went.push(to),
        assign: (/** @type {string} */ to) => void went.push(to),
    };
    /** @type {Record<string, unknown>} */
    const window = { location, document: played("document"), opener: null };
    window.self = window;
    window.window = window;
    window.parent = framed ? {} : window;
    window.top = framed ? window.parent : window;

    const library = new Proxy(
        {},
        {
            get: (_, key) =>
                key === "__esModule" ? true : key === "onlyInHome" ? () => onlyInHome(/** @type {any} */ (window)) : key === "dockOrigin" ? dockOrigin : key === "appAddressInDock" ? appAddressInDock : played(String(key)),
        },
    );
    const require = (/** @type {string} */ from) => (from in real ? real[from] : LIBRARY.test(from) ? library : played(from, QUIET.test(from)));
    /** A plain script's `import("…")`: written down as `import <name>`; the module it asks for is played. */
    const load = (/** @type {string} */ from) => (started.push(`import ${from}`), Promise.resolve(played(from)));

    const source = readFileSync(file, "utf8");
    let code;
    if (ts) {
        code = ts.transpileModule(source, {
            fileName: file,
            compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.ReactJSX, esModuleInterop: false },
        }).outputText;
    } else {
        code = source.replace(/^import (\{[^}]+\}) from "([^"]+)";$/gm, 'const $1 = require("$2");').replace(/\bimport\(/g, "__import(");
        if (/^import\b/m.test(code)) throw new Error(`${file}: an import that is not a line of named imports`);
    }
    const context = vm.createContext({
        ...window,
        require,
        __import: load,
        exports: {},
        fetch: played("fetch"),
        sessionStorage: played("sessionStorage"),
        localStorage: played("localStorage"),
        navigator: played("navigator"),
        history: played("history"),
        console,
        URL,
        URLSearchParams,
        RTCPeerConnection: undefined,
    });
    vm.runInContext(`(() => {${code}\n})()`, context, { filename: file });
    return { went, started };
};
