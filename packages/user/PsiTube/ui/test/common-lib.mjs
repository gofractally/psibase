// THE TEST'S END OF `/common/common-lib.js` (test/real.mjs puts the
// library's own settings.ts and cid.ts before these lines): the page's
// plugin, account and dock, answered by the test's program. On a node the
// whole library is served at that address and none of this exists.
const hexOf = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const bytesOf = (hex) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
export const account = { current: window.__who || null, ready: Promise.resolve(window.__who || null), signIn: async () => {} };
export const dock = { framed: false };
export const clientPlugin = () => ({
    call: (method, args = {}) => window.__plugin(method, args),
    seal: async (_name, bytes) => bytesOf(await window.__seal(hexOf(bytes))),
    unseal: async (_name, sealed) => bytesOf(await window.__seal(hexOf(sealed))),
});
