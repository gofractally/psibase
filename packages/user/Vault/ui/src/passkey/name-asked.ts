// WHETHER A NAME IS ALREADY AN ACCOUNT'S, ASKED OF THE CHAIN BY THE VAULT'S OWN PAGE BEFORE A NEW ACCOUNT'S PASSKEY
// IS MADE (page.ts `create`). A passkey made for a name takes the place of the one a passkey manager keeps for that
// name, so none is made for a name that is an account's.
//
// THE ONE ROAD: `GET /common/account-exists?name=<name>` at this page's own host. The node answers it to anybody (a
// new person is nobody to it yet), with the bare word `true` or `false`, from the one row the name's number names,
// and never out of a cache.
//
// ONLY THE PLAIN `false` SAYS THE NAME IS FREE, and the plain `true` that it is an account's. Anything else (no
// answer, a refusal, other words) is "not read", and no passkey is made on it: a read that failed is never "no
// account".

/** What the chain said of a name: no account's, an account's, or nothing that can be read as either. */
export type NameAsked = "free" | "taken" | "not-read";

export const askName = async (name: string): Promise<NameAsked> => {
    try {
        const res = await fetch(`/common/account-exists?${new URLSearchParams({ name })}`, { cache: "no-store" });
        if (!res.ok) return "not-read";
        const said = (await res.text()).trim();
        return said === "false" ? "free" : said === "true" ? "taken" : "not-read";
    } catch {
        return "not-read";
    }
};
