// For a test in Node: the page's `/common/common-lib.js` is the tree's own content id code (no stand-in).
export const resolve = (specifier, context, next) =>
    specifier === "/common/common-lib.js" ? { url: new URL("../../../CommonApi/common/packages/common-lib/src/cid.ts", import.meta.url).href, shortCircuit: true } : next(specifier, context);
