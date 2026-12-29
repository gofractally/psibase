// filed.mjs: THE NAME AN ITEM THE DOCK KEEPS IS UNDER ON THIS NETWORK, for a walk that looks into the browser's storage.
//
// What the dock keeps of an account, or of what a person arranged, is filed by network (src/by-network.ts): the
// item's own name, `@`, then the chain's whole id as 64 small hex letters (`filedName`). A walk that reads, writes or
// removes such an item names it through `filed`; an item under its own name alone is one the dock never reads.
//
// The id is asked of the node from the page, as the dock asks it (`/common/chainid`, past the browser's cache). The
// page must be at a host of the network.

/** The chain's id as the dock holds it: small. */
export const chainIdIn = async (page) => (await page.evaluate(async () => (await fetch("/common/chainid", { cache: "no-store" })).json())).toLowerCase();

/** `name` as it is kept on the network `page` is at. */
export const filed = async (page, name) => `${name}@${await chainIdIn(page)}`;
