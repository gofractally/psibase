// THE LIVE DATA LAYER of the locations view: not wired yet. Each method of `Data` (api.ts) is to be answered here
// from the store library (src/stores: chain, device and host stores, transfer.ts) and the Hosts app's list; until
// one is, calling it says so. The view is reviewed with `dummy.ts`.
// `keeping` needs nothing but the browser and is answered (keeping.ts). `install` waits on a word the dock does
// not have yet: a framed page cannot ask it to show the browser’s install question or Home’s how-to.
import type { Data } from "./api";
import { keeping } from "./keeping";

export const data = new Proxy({ keeping } as Data, {
    get: (wired, method) => (wired as unknown as Record<string | symbol, unknown>)[method] ?? (() => Promise.reject(new Error(`Files cannot do this yet (${String(method)} is not wired to the network).`))),
});
