// THE LIVE DATA LAYER of the locations view: not wired yet. Each method of `Data` (api.ts) is to be answered here
// from the store library (src/stores: chain, device and host stores, transfer.ts) and the Hosts app's list; until
// one is, calling it says so. The view is reviewed with `dummy.ts`.
import type { Data } from "./api";

export const data = new Proxy({} as Data, {
    get: (_, method) => () => Promise.reject(new Error(`Files cannot do this yet (${String(method)} is not wired to the network).`)),
});
