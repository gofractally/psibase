// In the place of the network's shared library (`/common/common-lib.js`): only what the account page, the
// shared account's hooks module and the ask page take from it.
import { world } from "./world";

// (The watch of where a question's buttons stand is the library's own code here: the ask page's rule is tested with it.)
export { STANDING_MS, standing } from "../../../../../user/CommonApi/common/packages/common-lib/src/standing";

export const account = {
    ready: Promise.resolve(null as string | null),
    on: (_event: "change", fn: (who: string | null) => void) => void (world.change = fn),
    manage: () => {},
    signIn: () => {},
};
export const ownsTab = () => true;
export const getSupervisor = () => ({
    functionCall: (call: Parameters<typeof world.functionCall>[0]) => world.functionCall(call),
    preLoadPlugins: (plugins: Parameters<typeof world.preLoadPlugins>[0]) => world.preLoadPlugins(plugins),
});
export const clientPlugin = () => ({ call: (method: string, args: Record<string, unknown> = {}) => world.read(method, args), on: () => () => {} });
