// In the place of the network's shared library (`/common/common-lib.js`): only what the account page and the
// shared account's hooks module take from it.
import { world } from "./world";

// (A field that is nobody's sign-in, and a fingerprint in fours: the library's own source, as the network's library
// hands it on.)
export { leaveField, quietField } from "../../../../../user/CommonApi/common/packages/common-lib/src/quiet-field";
export { fingerprintWords } from "../../../../../user/CommonApi/common/packages/common-lib/src/fingerprint";

export const account = {
    ready: Promise.resolve(null as string | null),
    on: (_event: "change", fn: (who: string | null) => void) => void (world.change = fn),
    manage: () => {},
    signIn: () => {},
};
export const ownsTab = () => true;
// (Shown or not: the account page asks to hear of a change. A test tells one by `world.shown`.)
const hearShown = new Set<(shown: boolean) => void>();
world.shown = (shown) => {
    for (const handler of [...hearShown]) handler(shown);
};
export const dock = { onVisibility: (handler: (shown: boolean) => void) => (hearShown.add(handler), () => void hearShown.delete(handler)) };
export const getSupervisor = () => ({
    functionCall: (call: Parameters<typeof world.functionCall>[0]) => world.functionCall(call),
    preLoadPlugins: (plugins: Parameters<typeof world.preLoadPlugins>[0]) => world.preLoadPlugins(plugins),
});
export const clientPlugin = () => ({
    call: (method: string, args: Record<string, unknown> = {}) => world.read(method, args),
    on: () => () => {},
    live: (...args: Parameters<typeof world.plugin.live>) => world.plugin.live(...args),
    onState: (...args: Parameters<typeof world.plugin.onState>) => world.plugin.onState(...args),
    onSession: (...args: Parameters<typeof world.plugin.onSession>) => world.plugin.onSession(...args),
});
