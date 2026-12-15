import { accountName, accountNumber } from "./account-codec.ts";

export type AccountLookup = (query: string, block?: number) => Promise<unknown>;
type NameOf = (number: bigint) => string;

/**
 * One per chain connection. Only typed AccountNumbers are resolved. Never
 * rewrite JSON strings that look like IDs (a memo might contain the same
 * bytes), or round-trip a JSON answer's u64s through JavaScript numbers.
 */
export function accountResolver(lookup: AccountLookup) {
    const known = new Map<bigint, string>();

    async function fill(ids: bigint[], names: Map<bigint, string>, block?: number) {
        for (let i = 0; i < ids.length; i += 64) {
            const batch = ids.slice(i, i + 64);
            const query = "{ accountNames(accountNames:" + JSON.stringify(batch.map(accountName)) + ") }";
            const resolved = await lookup(query, block);
            if (!Array.isArray(resolved) || resolved.length !== batch.length) throw new Error("Incomplete account name lookup");
            for (const [j, id] of batch.entries()) {
                const name = resolved[j];
                // A missing row or a mismatched spelling cannot identify a user.
                if (typeof name !== "string" || accountNumber(name) !== id) throw new Error("Could not verify an account name");
                names.set(id, name);
                if (known.size >= 2048) known.delete(known.keys().next().value!);
                known.set(id, name);
            }
        }
    }

    // Render once on a cache hit. A cold render discovers the unique missing
    // bases, then renders again after resolving those in bounded batches.
    return function resolve<T>(render: (nameOf: NameOf) => T, block?: number): T | Promise<T> {
        const names = new Map<bigint, string>();
        const missing = new Set<bigint>();
        const nameOf = (number: bigint) => {
            if (number < 1n << 63n) return accountName(number);
            const id = number & ~255n;
            const name = names.get(id) ?? known.get(id);
            if (!name) {
                missing.add(id);
                return "";
            }
            names.set(id, name);
            const sub = number & 255n;
            return sub ? name + "+" + sub : name;
        };
        const first = render(nameOf);
        if (!missing.size) return first;
        return fill([...missing], names, block).then(() => render(nameOf));
    };
}
