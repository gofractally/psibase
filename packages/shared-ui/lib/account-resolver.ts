import { accountName, accountNumber, accountNumberFromString } from "./account-codec.ts";

/**
 * WHAT A RESOLVER ASKS of whoever reads the stored spellings for it: the accounts of `ids`, by their numbers. The
 * answer is one entry for each number, in order: the spelling stored for it, or null where no row is stored. How
 * that is read is the lookup's own (a host that sends the Accounts service text writes it with `namesQuery`).
 */
export type AccountLookup = (ids: bigint[], block?: number) => Promise<unknown>;
type NameOf = (number: bigint) => string;

/** The most numbers one `names` call names: also the most Accounts answers in one request. */
export const MAX_ACCOUNT_NAMES = 64;
/** The most spellings one resolver keeps. The oldest goes first. */
export const NAMES_KEPT = 2048;

const hashedBit = 1n << 63n;
/** The Accounts query that reads stored spellings: one entry for each number in order, null where no row is stored. */
export const namesQuery = (ids: bigint[]) => "{ accountNames(accountNames:" + JSON.stringify(ids.map(accountName)) + ") }";

/**
 * One per chain connection AND PER ASKER (an app's plugin and pages; the
 * host itself): what one asker's lookups brought is never used to answer
 * another. An answer that needs no request is faster than one that does,
 * and whoever is answered has a clock: with one store for all, an app could
 * tell which accounts another app had named.
 *
 * Only typed AccountNumbers are resolved. Never rewrite JSON strings that
 * look like IDs (a memo might contain the same bytes), or round-trip a JSON
 * answer's u64s through JavaScript numbers.
 */
export function accountResolver(lookup: AccountLookup) {
    const known = new Map<bigint, string>();
    const keep = (id: bigint, name: string) => {
        if (known.size >= NAMES_KEPT) known.delete(known.keys().next().value!);
        known.set(id, name);
    };

    async function fill(ids: bigint[], names: Map<bigint, string>, block?: number) {
        for (let i = 0; i < ids.length; i += 64) {
            const batch = ids.slice(i, i + 64);
            const resolved = await lookup(batch, block);
            if (!Array.isArray(resolved) || resolved.length !== batch.length) throw new Error("Incomplete account name lookup");
            for (const [j, id] of batch.entries()) {
                const name = resolved[j];
                // A missing row or a mismatched spelling cannot identify a user.
                if (typeof name !== "string" || accountNumber(name) !== id) throw new Error("Could not verify an account name");
                names.set(id, name);
                keep(id, name);
            }
        }
    }

    // Render once on a cache hit. A cold render discovers the unique missing
    // bases, then renders again after resolving those in bounded batches.
    function resolve<T>(render: (nameOf: NameOf) => T, block?: number): T | Promise<T> {
        const names = new Map<bigint, string>();
        const missing = new Set<bigint>();
        const nameOf = (number: bigint) => {
            if (number < hashedBit) return accountName(number);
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
    }

    /**
     * WHAT EACH ACCOUNT IS CALLED, in the order asked: the host call `account_names`
     * (rust/psibase_client_plugin/src/host.rs; the rule in Rust is `names::Directory` there, and one file of
     * vectors holds both to it). At most `MAX_ACCOUNT_NAMES` numbers: more is REFUSED and nothing is asked.
     * A readable number is its name, with no request. The unknown hashed ones of a call are ONE request;
     * what it brings is kept, so the same asker asking again makes none. A numbered account is its primary's
     * spelling and `+N`.
     *
     * Unlike `resolve`, AN ACCOUNT WITH NO STORED SPELLING IS AN ANSWER: the text of its number (`#...`), with
     * the rest of the batch answered all the same. It is not kept: asked again, it is read again (the account
     * may have been registered since). A spelling the node answers that is not a name whose number is the one
     * asked is treated the same way, neither shown nor kept: a node cannot make this client word another
     * account's name. Rejects only where the node could not be read (or did not answer for each number asked).
     */
    async function names(numbers: bigint[], block?: number): Promise<string[]> {
        if (numbers.length > MAX_ACCOUNT_NAMES) throw new Error(`host: at most ${MAX_ACCOUNT_NAMES} accounts are named at once: ${numbers.length} were asked`);
        const found = new Map<bigint, string>();
        const unknown: bigint[] = [];
        for (const number of numbers) {
            if (number < hashedBit) continue;
            const id = number & ~255n;
            if (found.has(id) || unknown.includes(id)) continue;
            const name = known.get(id);
            if (name) found.set(id, name);
            else unknown.push(id);
        }
        if (unknown.length) {
            const said = await lookup(unknown, block);
            if (!Array.isArray(said) || said.length !== unknown.length) throw new Error("host: the names could not be read: the node did not answer for each account asked");
            for (const [j, id] of unknown.entries()) {
                const name = said[j];
                if (typeof name !== "string" || accountNumber(name) !== id) continue;
                found.set(id, name);
                keep(id, name);
            }
        }
        return numbers.map((number) => {
            const name = number < hashedBit ? undefined : found.get(number & ~255n);
            if (!name) return accountName(number);
            const sub = number & 255n;
            return sub ? name + "+" + sub : name;
        });
    }

    /**
     * THE ACCOUNT A PERSON MEANS BY A NAME THEY TYPED: the host call `account_of`. Its number, only where a row
     * is stored under EXACTLY this spelling (a name, or a name with `+N`); undefined where there is no row, or
     * the row of that number has another spelling (two spellings can have one hashed number). Text that is no
     * name (and the `#` text of a number, which is no spelling) is undefined with nothing asked. Otherwise ONE
     * request each time: nothing of it is kept. Rejects only where the node could not be read.
     */
    async function numberOf(spelling: string, block?: number): Promise<bigint | undefined> {
        const number = spelling.startsWith("#") ? 0n : accountNumberFromString(spelling);
        if (number === 0n) return undefined;
        const said = await lookup([number], block);
        if (!Array.isArray(said) || said.length !== 1) throw new Error("host: the account could not be read: the node did not answer for the one account asked");
        return said[0] === spelling ? number : undefined;
    }

    return Object.assign(resolve, { names, numberOf });
}
