// THE LIVE DATA LAYER: not wired yet. Each method of `Data` (api.ts) is to be answered here from the app's client
// plugin and the queries of `hosts+1`; until one is, calling it says so. The page is reviewed with `dummy.ts`.
import type { Data } from "./api";

export const data = new Proxy({} as Data, {
    get: (_, method) => () => Promise.reject(new Error(`Hosts cannot do this yet (${String(method)} is not wired to the network).`)),
});
