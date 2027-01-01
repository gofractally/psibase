// What src/lib/open-signup.ts names of outside the page, stood in for so that the module loads with no browser and
// no build: the shared library's built entries, the page's own requests (which need a window) and the page's wasm.
// The tests hand the opening its doors (test/open-signup.test.mjs), so of these only the wasm's builders are
// reached; any other that is reached fails the test that reached it.
const notStoodInFor = (name: string) => (): never => {
    throw new Error(`${name} was reached: this test hands the opening its doors, and this is none of them`);
};

export const fetchCheckers = notStoodInFor("fetchCheckers");
export const siblingUrl = notStoodInFor("siblingUrl");
export const readSigningHead = notStoodInFor("readSigningHead");
export const adminFetch = notStoodInFor("adminFetch");

/** The bytes a builder gives: here, the words of what it was asked to build. */
const built = (asked: Record<string, unknown>): Uint8Array =>
    new TextEncoder().encode(JSON.stringify(asked, (_name, value) => (typeof value === "bigint" ? String(value) : value)));

/** The page's wasm: each builder answers with what it was asked to build, so that a test reads what was sent. */
export const transactions = {
    makeSignupAccount: (
        producer: string,
        producerKey: string,
        _checker: Uint8Array,
        account: string,
        accountKey: string,
        fuel: { billing: string; token: number; amount: bigint } | undefined,
    ): Uint8Array => built({ builds: "makeSignupAccount", producer, producerKey, account, accountKey, fuel: fuel ?? null }),
    pay: (producer: string, producerKey: string, _checker: Uint8Array, to: string, token: number, amount: bigint, memo: string): Uint8Array =>
        built({ builds: "pay", producer, producerKey, to, token, amount, memo }),
};
