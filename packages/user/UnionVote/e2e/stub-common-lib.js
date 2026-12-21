// DUMMY HOOKS for the pages' walk (pages-walk.mjs): what `/common/common-lib.js` gives a page, answered by the walk
// instead of the network. Not shipped: the package's site has no such file; the network's own library is served there.
const said = async (path, body) => (await fetch(path, { method: "POST", body: JSON.stringify(body) })).json();
const who = new URLSearchParams(location.search).get("as") ?? (await said("/__walk/who", {})).user;
export const account = { ready: Promise.resolve(who), current: who };
export const ownsTab = () => window.parent === window;
// AN APP IS USED IN HOME, NEVER AT ITS OWN ADDRESS, as the network's library does it (`onlyInHome`,
// `appAddressInDock`: packages/user/CommonApi/common/packages/common-lib/src/dock.ts, whose own code the pages'
// unit test runs: ../test/only-in-home.test.mjs). Here so that the walk's pages hand their tab to the walk's Home.
export const appAddressInDock = (path, hash = "") => `${location.protocol}//home.${location.host.slice(location.host.indexOf(".") + 1)}/@${location.host.slice(0, location.host.indexOf("."))}${path}${hash ? `#${hash.replace(/^#/, "")}` : ""}`;
export const onlyInHome = () => {
    if (window.top !== window) return false;
    location.replace(appAddressInDock(`${location.pathname}${location.search}`, location.hash));
    return true;
};
export const dockOrigin = () => `${location.protocol}//home.${location.host.split(".").slice(1).join(".")}`;
// THE NAMES CODER is not played: it is the tree's own (packages/shared-ui/lib/account-codec.ts, the one the network's
// library exports), which the walk serves, with what it imports, with the types taken out.
export { accountName, accountNumber } from "/common/account-codec.ts";
export const getSupervisor = () => ({
    functionCall: async ({ service, plugin, intf, method, params }) => {
        const reply = await said("/__walk/plugin", { service, plugin, intf, method, params, user: who });
        if (reply.error) throw new Error(reply.error);
        return reply.value;
    },
});
// THE READ FLOOR, as the network's library keeps it (common-lib `read-floor.ts`): an event raises it to the
// event's block BEFORE the page's handlers run, and the library's `fetch` says it to the node on a POST of
// /graphql or /pql (`Psibase-At-Least-Block`). `window.__plain` is the browser's own fetch, which says nothing:
// what a page would be using had it taken `fetch` before the library loaded.
let floor = 0;
const plain = window.fetch.bind(window);
window.__plain = plain;
window.fetch = (input, init = {}) => {
    const url = new URL(typeof input === "string" ? input : input.url, location.href);
    if (floor && (init.method ?? "GET") === "POST" && /^\/(graphql|pql)$/.test(url.pathname)) init = { ...init, headers: { ...init.headers, "Psibase-At-Least-Block": String(floor) } };
    return plain(input, init);
};
// The app's client plugin, as a page hears it: the walk says an event by `window.__tell(name, args, block)`.
const heard = new Map();
window.__tell = (name, args, block) => {
    if (Number.isSafeInteger(block) && block > floor) floor = block;
    (heard.get(name) ?? []).forEach((fn) => fn(args, { block }));
};
// Its calls (`call(method, args)`, arguments by name) are answered by the walk as the plugin would answer the one
// who is signed in. The host holds the page's read floor for them too, so the floor goes with each.
export const clientPlugin = () => ({
    on: (name, fn) => void heard.set(name, [...(heard.get(name) ?? []), fn]),
    call: async (method, args = {}) => {
        const reply = await said("/__walk/client", { method, args, user: who, floor });
        if (reply.error) throw new Error(reply.error);
        return reply.value;
    },
});
// WHETHER A QUESTION'S BUTTONS HAVE STOOD STILL is not played: `standing` and `STANDING_MS` are the library's OWN, out
// of the file its build makes (common-lib's dist/common-lib.js), which the walk serves as it is. THAT FILE IS THE
// WHOLE LIBRARY, and reading it starts the library's own part with the dock: it tells Home the page's height and
// place, asks for its greeting, and hands the page's links to Home, all of which this file plays for the app's page.
// So it is read BY THE QUESTION'S PAGE ONLY (ask.html: the one page that asks for the two, and one with no link and
// no place of its own), and last, when everything above is in place. The walk's Home hears three words more there
// (`height`, `route`, `ask-word`), as Home does on a node, and answers none.
const built = location.pathname === "/ask.html" ? await import("/__walk/common-lib.js") : {};
export const { STANDING_MS, standing } = built;
