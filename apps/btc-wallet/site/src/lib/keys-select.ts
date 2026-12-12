// Which keys the wallet talks to. `?mock=1` selects the in-memory demo keys
// and is remembered for the tab's session, so navigating inside the app
// keeps it; `?mock=0` goes back to the vault. Either implementation is
// loaded only when it is the one in use.
import type { WalletKeys } from "./keys";

const MOCK_KEY = "btcwallet.mock";

const session = (): Storage | undefined => {
    try {
        return globalThis.sessionStorage;
    } catch {
        return undefined;
    }
};

let mock: boolean | undefined;

/** Whether the demo keys are in use. Decided once per page load. */
export const isMock = (): boolean => {
    if (mock !== undefined) return mock;
    const store = session();
    let param: string | null = null;
    try {
        param = new URLSearchParams(globalThis.location?.search ?? "").get("mock");
    } catch {
        param = null;
    }
    if (param === "1") store?.setItem(MOCK_KEY, "1");
    else if (param !== null) store?.removeItem(MOCK_KEY);
    mock = store ? store.getItem(MOCK_KEY) === "1" : param === "1";
    return mock;
};

let keys: WalletKeys | undefined;

export const getKeys = (): WalletKeys => {
    if (keys) return keys;
    const load: Promise<WalletKeys> = isMock()
        ? import("./keys-mock").then((m) => m.mockKeys)
        : import("./keys-vault").then((m) => m.vaultKeys);
    keys = {
        status: async () => (await load).status(),
        xpub: async (path) => (await load).xpub(path),
        sign: async (requests) => (await load).sign(requests),
    };
    return keys;
};
