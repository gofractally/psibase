// THE LIVE DATA LAYER of the screens under review: not wired yet. Each method of `Data` (api.ts) is to be answered
// here (the session and the store: what src/main.ts and src/store.ts already do; connections: the host's /v1/ice
// and the account's settings file); until one is, calling it says so. The screens are reviewed with `dummy.ts`.
import type { Data } from "./api";

export const data = new Proxy({} as Data, {
    get: (_, method) => () => Promise.reject(new Error(`Home cannot do this yet (${String(method)} is not wired to the network).`)),
});
