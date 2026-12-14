// DUMMY HOOKS for the pages' walk (pages-walk.mjs): what `/common/common-lib.js` gives a page, answered by the walk
// instead of the network. Not shipped: the package's site has no such file; the network's own library is served there.
const said = async (path, body) => (await fetch(path, { method: "POST", body: JSON.stringify(body) })).json();
const who = new URLSearchParams(location.search).get("as") ?? (await said("/__walk/who", {})).user;
export const account = { ready: Promise.resolve(who), current: who };
export const ownsTab = () => window.parent === window;
export const dockOrigin = () => `${location.protocol}//home.${location.host.split(".").slice(1).join(".")}`;
export const getSupervisor = () => ({
    functionCall: async ({ service, plugin, intf, method, params }) => {
        const reply = await said("/__walk/plugin", { service, plugin, intf, method, params, user: who });
        if (reply.error) throw new Error(reply.error);
        return reply.value;
    },
});
// The app's client plugin, as a page hears it: the walk says an event by `window.__tell(name, args, block)`.
const heard = new Map();
window.__tell = (name, args, block) => (heard.get(name) ?? []).forEach((fn) => fn(args, { block }));
export const clientPlugin = () => ({ on: (name, fn) => void heard.set(name, [...(heard.get(name) ?? []), fn]) });
