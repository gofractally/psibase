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
//   - the shared computation verifier while auth-delg delegates it to root,
//     even when the app was deployed from Files without a package,
//   - `a`'s own account, and
//   - an account that ONE installed package INSTALLS AS A SERVICE together
//     with `a`'s own service (the `packages` service's installed packages:
//     the account is among that package's `services` and its `accounts`,
//     and so is `a`), where that package's recorded owner is the account
//     that owns `a`, AND which is OWNED NOW by the account that owns `a`
//     now.
// A PACKAGE THAT ONLY NAMES ACCOUNTS NEVER COUNTS (gofractally/psibase#2461).
// `ReservedNames` lists a thousand accounts, every app and every app's
// verifier among them, and installs none of them as a service. Read as
// "the package that installed the app" it made every account in it one
// package with every other: the rule meant nothing (and only a cut at 32
// names, in the order of their names, hid it, while dropping the app's
// real verifier where its name sorted late).
// OWNED NOW: an account is owned by `o` when its AUTH SERVICE, as
// `accounts` says now, IS `auth-delg`, and `auth-delg`'s row for it names
// `o`. The row alone proves nothing: `auth-delg.setOwner` writes a row for
// any sender, and an account that moved to another auth service (auth-sig,
// a key of its own) keeps its old row; only while the account's auth
// service is `auth-delg` does the row say who controls it. This holds for
// `a` itself (an app whose auth service is not `auth-delg` has no owner
// here and gets no package services) and for every service of its
// package.
// Why both halves: `packages.postinstall` records what its sender says
// under the sender's own name, so only the owner of an app speaks for it;
// but a package's row is of the day it was installed, and an account can
// change owner later. An account with no owner is not allowed (except `a`
// itself). NOTHING IS CUT: a package that installs more than
// `MAX_PACKAGE_SERVICES` services beside the app gets NO list (every
// evidence of that app is refused, and the reason is said), never a
// shortened one. The chain's KEY VERIFIERS are never among them, whatever a
// package lists.
import { KEY_VERIFIERS } from "./consent";

/** The most services of an app's package(s) whose owners are read: more is a refusal with words, never a cut. */
export const MAX_PACKAGE_SERVICES = 64;
/** The most pages (of a hundred) of installed packages that are read to find the app's. */
export const MAX_PACKAGE_PAGES = 20;

/** An installed package as `packages` records it: who installed it, the accounts it NAMES, and those it installs AS SERVICES. */
export type Installed = { owner: string; accounts: string[]; services: string[] };

const COMPUTATION_VERIFIER = "verify-wsm";
const keyVerifier = (account: string) => (KEY_VERIFIERS as readonly string[]).includes(account);

/** Whether `p` installs `account` as a service (and lists it among its accounts, which is what `postinstall` checks the ownership of). */
const installs = (p: Installed, account: string) => p.services.includes(account) && p.accounts.includes(account);

/**
 * The accounts that could be `app`'s verify services before their own
 * owners are looked at: the SERVICES of an installed package that installs
 * `app`'s own service and whose recorded owner is `app`'s owner. Without
 * `app` itself and the key verifiers; sorted; ALL of them.
 */
export const packageServices = (app: string, owner: string | undefined, packages: Installed[]): string[] => {
    const found = new Set<string>();
    if (owner !== undefined)
        for (const p of packages) if (p.owner === owner && installs(p, app)) for (const service of p.services) if (service !== app && installs(p, service)) found.add(service);
    // (Sorted by code unit, as Rust's `sort` of strings: both hosts read the same list.)
    return [...found].filter((account) => !keyVerifier(account)).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
};

/** Why no list is made for `app`, if its package(s) install more services than a host reads the owners of (clpsi: `too_many_services`, the same words). */
export const tooManyServices = (app: string, services: string[]): string | undefined =>
    services.length > MAX_PACKAGE_SERVICES
        ? `the package of ${app} installs ${services.length} services beside it, more than the ${MAX_PACKAGE_SERVICES} a client reads: no verify service is taken to be ${app}'s`
        : undefined;

/**
 * The verify services `app`'s plugin may name in evidence: see THE RULE.
 * `owners` are the owners NOW of the package's accounts, for those that
 * have one: ONLY accounts whose auth service is `auth-delg` now (see OWNED
 * NOW; `readVerifiers` leaves every other account out of the map).
 */
export const allowedVerifiers = (app: string, owner: string | undefined, packages: Installed[], owners: Map<string, string>): string[] => {
    const allowed = new Set<string>([app]);
    if (owner !== undefined) for (const account of packageServices(app, owner, packages)) if (owners.get(account) === owner) allowed.add(account);
    // Even a package listing cannot substitute a privately owned verifier here.
    if (owners.get(COMPUTATION_VERIFIER) === "root") allowed.add(COMPUTATION_VERIFIER);
    else allowed.delete(COMPUTATION_VERIFIER);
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
 * installed packages page by page until a package of its owner's is found
 * that installs the app's own service (within `MAX_PACKAGE_PAGES`); then, in ONE request each, the
 * auth service now and the owner now of every account of that package. The first two reads also check the network's verifier, independently
 * of any package. An app with no owner skips the package reads.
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
        const accounts = await data("accounts", `query { getAccount(accountName: "${app}") { authService } computation: getAccount(accountName: "${COMPUTATION_VERIFIER}") { authService } }`);
        const appDelegated = accounts.getAccount?.authService === OWNER_AUTH;
        const sharedDelegated = accounts.computation?.authService === OWNER_AUTH;
        const fields = [];
        if (appDelegated) fields.push(`owner(account: "${app}") { owner }`);
        if (sharedDelegated) fields.push(`computation: owner(account: "${COMPUTATION_VERIFIER}") { owner }`);
        const rows = fields.length ? await data(OWNER_AUTH, `query { ${fields.join(" ")} }`) : undefined;
        const said = appDelegated ? rows?.owner?.owner : undefined;
        const owner = typeof said === "string" && said !== "" ? said : undefined;
        const owners = new Map<string, string>();
        if (sharedDelegated && rows?.computation?.owner === "root") owners.set(COMPUTATION_VERIFIER, "root");
        if (owner === undefined) return allowedVerifiers(app, undefined, [], owners);

        const packages: Installed[] = [];
        let after = "";
        for (let page = 0; page < MAX_PACKAGE_PAGES; ++page) {
            const installed = (
                await data("packages", `query { installed(first: 100${after ? `, after: ${JSON.stringify(after)}` : ""}) { edges { node { owner accounts services } } pageInfo { hasNextPage endCursor } } }`)
            ).installed;
            if (!installed || !Array.isArray(installed.edges)) throw new Error("packages did not list what is installed");
            for (const edge of installed.edges) {
                const node = edge?.node;
                const names = (list: unknown): string[] => (Array.isArray(list) ? list.filter((a: unknown) => typeof a === "string") : []);
                packages.push({ owner: typeof node?.owner === "string" ? node.owner : "", accounts: names(node?.accounts), services: names(node?.services) });
            }
            // (Found: a package of its owner's that INSTALLS the app's service. One that only names the app is read past.)
            if (packages.some((p) => p.owner === owner && installs(p, app)) || installed.pageInfo?.hasNextPage !== true) break;
            after = typeof installed.pageInfo?.endCursor === "string" ? installed.pageInfo.endCursor : "";
            if (!after) break;
        }

        // Who owns each of those accounts NOW: its auth service, then the row; one request each, a field for each account.
        const services = packageServices(app, owner, packages);
        // More than a client reads: NO list (every evidence of this app is refused), and the words say why. Nothing is cut.
        const tooMany = tooManyServices(app, services);
        if (tooMany) {
            console.warn(`client host: ${tooMany}`);
            return undefined;
        }
        const asked = services.filter(account => plain(account) && account !== COMPUTATION_VERIFIER);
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
