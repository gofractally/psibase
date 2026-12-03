// WHICH VERIFY SERVICES AN APP'S PLUGIN MAY NAME IN EVIDENCE: the host's
// list, read from the chain with NOTHING the plugin said. It is what the
// broker asks for with the host call `verifiers` (the transaction waits),
// and what the check before signing asks again (./consent.ts, EVIDENCE).
//
// The rule and the reads mirror rust/clpsi/src/driver.rs
// (`package_accounts`, `allowed_verifiers`, `verifiers_of`): one rule on
// every host. A change there is a change here, and the reverse. (OWNED NOW
// below is the terminal's `owners_in_control`, with the same query of
// `accounts`.)
//
// THE RULE. A plugin of app `a` may name
//   - `a`'s own account; and
//   - an account that ONE installed package lists together with `a`, where
//     that package's recorded owner is the account that owns `a` (the
//     `packages` service's installed packages), AND which is OWNED NOW by
//     the account that owns `a` now.
// OWNED NOW: an account is owned by `o` when its AUTH SERVICE, as
// `accounts` says now, IS `auth-delg`, and `auth-delg`'s row for it names
// `o`. The row alone proves nothing: `auth-delg.setOwner` writes a row for
// any sender, and an account that moved to another auth service (auth-sig,
// a key of its own) keeps its old row; only while the account's auth
// service is `auth-delg` does the row say who controls it. This holds for
// `a` itself (an app whose auth service is not `auth-delg` has no owner
// here: it may name itself and nothing else) and for every account of its
// package.
// Why both halves: `packages.postinstall` records what its sender says
// under the sender's own name, so only the owner of an app speaks for it;
// but a package's row is of the day it was installed, and an account can
// change owner later. An account with no owner is not allowed (except `a`
// itself). At most `MAX_PACKAGE_ACCOUNTS` accounts of a package are read
// (in the order of their names); the rest are not allowed. The chain's KEY
// VERIFIERS are never among them, whatever a package lists.
import { KEY_VERIFIERS } from "./consent";

/** The most accounts of an app's package(s) whose owners are read. */
export const MAX_PACKAGE_ACCOUNTS = 32;
/** The most pages (of a hundred) of installed packages that are read to find the app's. */
export const MAX_PACKAGE_PAGES = 20;

/** An installed package as `packages` records it: who installed it, and the accounts it lists. */
export type Installed = { owner: string; accounts: string[] };

const keyVerifier = (account: string) => (KEY_VERIFIERS as readonly string[]).includes(account);

/**
 * The accounts that could be `app`'s verify services before their own
 * owners are looked at: every account of an installed package that lists
 * `app` AND whose recorded owner is `app`'s owner. Without `app` itself and
 * the key verifiers; sorted; at most `MAX_PACKAGE_ACCOUNTS` (`more`: some
 * were left out).
 */
export const packageAccounts = (app: string, owner: string | undefined, packages: Installed[]): { accounts: string[]; more: boolean } => {
    const found = new Set<string>();
    if (owner !== undefined)
        for (const p of packages) if (p.owner === owner && p.accounts.includes(app)) for (const account of p.accounts) if (account !== app) found.add(account);
    // (Sorted by code unit, as Rust's `sort` of strings: both hosts cut the same 32.)
    const accounts = [...found].filter((account) => !keyVerifier(account)).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
    return { accounts: accounts.slice(0, MAX_PACKAGE_ACCOUNTS), more: accounts.length > MAX_PACKAGE_ACCOUNTS };
};

/**
 * The verify services `app`'s plugin may name in evidence: see THE RULE.
 * `owners` are the owners NOW of the package's accounts, for those that
 * have one: ONLY accounts whose auth service is `auth-delg` now (see OWNED
 * NOW; `readVerifiers` leaves every other account out of the map).
 */
export const allowedVerifiers = (app: string, owner: string | undefined, packages: Installed[], owners: Map<string, string>): string[] => {
    const allowed = new Set<string>([app]);
    if (owner !== undefined) for (const account of packageAccounts(app, owner, packages).accounts) if (owners.get(account) === owner) allowed.add(account);
    return [...allowed].filter((account) => !keyVerifier(account)).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
};

/** A name that is put into a query's text: only what an account's name can be (the chain wrote it; it is checked all the same). */
const plain = (name: unknown): name is string => typeof name === "string" && /^[a-z0-9+-]{1,20}$/.test(name);

/**
 * The list, read from the node now. `ask` posts one GraphQL query to a
 * service and answers the body's text (rejecting, or answering undefined,
 * when the node did not answer). Undefined: it could not be read, and then
 * NO evidence is allowed (never "the app alone": a list that could not be
 * read is not a list).
 *
 * The requests, in order: the app's auth service (`accounts`
 * `getAccount(accountName) { authService }`) and, when that is
 * `auth-delg`, its owner (`auth-delg` `owner(account) { owner }`); the
 * installed packages page by page until the app is found in a package of
 * its owner's (within `MAX_PACKAGE_PAGES`); then, in ONE request each, the
 * auth service now and the owner now of every account of that package. An
 * app with no owner asks nothing more: it may name itself. (At most 2 + 20
 * + 2 requests.)
 */
/** The one auth service under which `auth-delg`'s row says who controls an account. */
export const OWNER_AUTH = "auth-delg";
export const readVerifiers = async (app: string, ask: (service: string, query: string) => Promise<string | undefined>): Promise<string[] | undefined> => {
    try {
        if (!plain(app)) return undefined;
        const data = async (service: string, query: string): Promise<Record<string, any>> => {
            const text = await ask(service, query);
            const answer = text === undefined ? undefined : JSON.parse(text);
            if (!answer || typeof answer !== "object" || (answer.errors !== undefined && answer.errors !== null) || !answer.data || typeof answer.data !== "object")
                throw new Error(`${service} did not answer`);
            return answer.data;
        };
        // OWNED NOW: the account's auth service first; the row counts only under `auth-delg`.
        const delegated = (await data("accounts", `query { getAccount(accountName: "${app}") { authService } }`)).getAccount?.authService === OWNER_AUTH;
        const said = delegated ? (await data(OWNER_AUTH, `query { owner(account: "${app}") { owner } }`)).owner?.owner : undefined;
        const owner = typeof said === "string" && said !== "" ? said : undefined;
        if (owner === undefined) return allowedVerifiers(app, undefined, [], new Map());

        const packages: Installed[] = [];
        let after = "";
        for (let page = 0; page < MAX_PACKAGE_PAGES; ++page) {
            const installed = (
                await data("packages", `query { installed(first: 100${after ? `, after: ${JSON.stringify(after)}` : ""}) { edges { node { owner accounts } } pageInfo { hasNextPage endCursor } } }`)
            ).installed;
            if (!installed || !Array.isArray(installed.edges)) throw new Error("packages did not list what is installed");
            for (const edge of installed.edges) {
                const node = edge?.node;
                packages.push({
                    owner: typeof node?.owner === "string" ? node.owner : "",
                    accounts: Array.isArray(node?.accounts) ? node.accounts.filter((a: unknown) => typeof a === "string") : [],
                });
            }
            if (packages.some((p) => p.owner === owner && p.accounts.includes(app)) || installed.pageInfo?.hasNextPage !== true) break;
            after = typeof installed.pageInfo?.endCursor === "string" ? installed.pageInfo.endCursor : "";
            if (!after) break;
        }

        // Who owns each of those accounts NOW: its auth service, then the row; one request each, a field for each account.
        const asked = packageAccounts(app, owner, packages).accounts.filter(plain);
        const owners = new Map<string, string>();
        if (asked.length > 0) {
            const auth = await data("accounts", `query { ${asked.map((account, n) => `a${n}: getAccount(accountName: "${account}") { authService }`).join(" ")} }`);
            const answer = await data(OWNER_AUTH, `query { ${asked.map((account, n) => `a${n}: owner(account: "${account}") { owner }`).join(" ")} }`);
            asked.forEach((account, n) => {
                const now = answer[`a${n}`]?.owner;
                if (auth[`a${n}`]?.authService === OWNER_AUTH && typeof now === "string") owners.set(account, now);
            });
        }
        return allowedVerifiers(app, owner, packages, owners);
    } catch {
        return undefined;
    }
};
