// DUMMY HOOKS for the pages' walk (pages-walk.mjs): what `/common/common-lib.js` gives a page, answered by the walk
// instead of the network. Not shipped: the package's site has no such file; the network's own library is served there.
//
// What a page READS is not here: the pages read only `/live.js`, which the walk plays with stub-live.js. Here is who
// is signed in, the names coder, and the supervisor's `functionCall` (a send, `describe`, `seats`, `ask-said`).
// (A 64-bit number, which a page hands the supervisor as a BigInt, is said to the walk as its digits and `n`: JSON has no such number.)
const said = async (path, body) => (await fetch(path, { method: "POST", body: JSON.stringify(body, (_, v) => (typeof v === "bigint" ? `${v}n` : v)) })).json();
/** For the walk's waiting: `busy` counts what was asked of the walk and is not yet handed to the page (here and in stub-live.js). */
const walk = (window.__walk ??= { busy: 0, checks: 0 });
const who = new URLSearchParams(location.search).get("as") ?? (await said("/__walk/who", {})).user;
export const account = { ready: Promise.resolve(who), current: who };
export const ownsTab = () => window.parent === window;
export const dockOrigin = () => `${location.protocol}//home.${location.host.split(".").slice(1).join(".")}`;
// THE NAMES CODER is not played: it is the tree's own (packages/shared-ui/lib/account-codec.ts, the one the network's
// library exports), which the walk serves, with what it imports, with the types taken out.
export { accountName, accountNumber } from "/common/account-codec.ts";
export const getSupervisor = () => ({
    functionCall: async ({ service, plugin, intf, method, params }) => {
        walk.busy++;
        try {
            const reply = await said("/__walk/plugin", { service, plugin, intf, method, params, user: who });
            if (reply.error) throw new Error(reply.error);
            return reply.value;
        } finally {
            walk.busy--;
        }
    },
});
