// THE LIVE DATA LAYER of the billing screen: not wired yet. Each method of `Data` (api.ts) is to be answered here
// from the client plugin (fuel, on-chain storage: lib/plugin.ts has most of it) and from each host's node (usage,
// balance, statements); until one is, calling it says so. The screen is reviewed with `dummy.ts`.
import type { Data } from "./api";

export const data = new Proxy({} as Data, {
    get: (_, method) => () => Promise.reject(new Error(`Resources cannot do this yet (${String(method)} is not wired to the network).`)),
});
