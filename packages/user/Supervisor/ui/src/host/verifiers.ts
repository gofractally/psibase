// WHICH VERIFY SERVICES AN APP'S PLUGIN MAY NAME IN EVIDENCE: the host's
// list, read from the chain with NOTHING the plugin said. It is what the
// broker asks for with the host call `verifiers` (the transaction waits),
// and what the check before signing asks again (./consent.ts, EVIDENCE).
//
// The rule and the reads mirror rust/clpsi/src/driver.rs
// (`package_services`, `allowed_verifiers`, `verifiers_asked`): one rule on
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
//     now; and
//   - `a`'s OWN VALIDATOR, `a+255` (gofractally/psibase#2954), where the
//     chain says NOW that it is an account, that it has code, and that its
//     code row is flagged as a verify service.
// THE VALIDATOR. An app folder's `server/validate.wasm` is the code of the
// app's sub-account 255 (rust/psibase/src/app_folder.rs, `VALIDATOR_SUB`).
// It needs no owner at `auth-delg` and no package (an app folder's deploy
// records neither), because the chain itself ties that account to the app:
// only the primary account makes its sub-account (`accounts.preapproveAcc`,
// `newAccount`); a sub-account's code is authorised only by itself or its
// primary (`setcode.authCode`); and the verify flag is set by `setcode`
// alone (`setFlags`: the network's own authority, not a deploy's). An app
// that is itself a sub-account has none. NO OTHER SUB-ACCOUNT IS EVER ON A
// LIST: not another number of the app's, and NOT WHAT A PACKAGE LISTS (the
// package rule looks at no flag, and another app's validator is no app's to
// name, though one package installed both).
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
import { accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { KEY_VERIFIERS, VALIDATOR_SUFFIX } from "./consent";

/** The most services of an app's package(s) whose owners are read: more is a refusal with words, never a cut. */
export const MAX_PACKAGE_SERVICES = 64;
/** The most pages (of a hundred) of installed packages that are read to find the app's. */
export const MAX_PACKAGE_PAGES = 20;

/** An installed package as `packages` records it: who installed it, the accounts it NAMES, and those it installs AS SERVICES. */
export type Installed = { owner: string; accounts: string[]; services: string[] };

const COMPUTATION_VERIFIER = "verify-wsm";
const keyVerifier = (account: string) => (KEY_VERIFIERS as readonly string[]).includes(account);

/**
 * A name that is put into a query's text: only what an account's name can be (the chain wrote it; it is checked all
 * the same). BY THE TREE'S ONE RULE, as its codec reads a name (packages/shared-ui/lib/account-codec.ts): 1 to 24
 * characters, or that with a sub-account's number after a `+` (1 to 255). The text of a number (`#...`) is no name.
 */
const plain = (name: unknown): name is string => typeof name === "string" && !name.startsWith("#") && accountNumberFromString(name) !== 0n;

/** Whether `p` installs `account` as a service (and lists it among its accounts, which is what `postinstall` checks the ownership of). */
const installs = (p: Installed, account: string) => p.services.includes(account) && p.accounts.includes(account);

/** Whether `account` (a name, or the chain's text of a number) is a SUB-ACCOUNT, `name+N`: by its number, as every account is told apart. */
const subAccount = (account: string) => (accountNumberFromString(account) & 0xffn) !== 0n;

/**
 * The accounts that could be `app`'s verify services before their own
 * owners are looked at: the SERVICES of an installed package that installs
 * `app`'s own service and whose recorded owner is `app`'s owner. Without
 * `app` itself and the key verifiers; sorted; ALL of them. NEVER A
 * SUB-ACCOUNT, whatever a package lists (see THE VALIDATOR): none is asked
 * about, none counts among the services a client reads, none is allowed.
 */
export const packageServices = (app: string, owner: string | undefined, packages: Installed[]): string[] => {
    const found = new Set<string>();
    if (owner !== undefined)
        for (const p of packages)
            if (p.owner === owner && installs(p, app)) for (const service of p.services) if (service !== app && installs(p, service) && !subAccount(service)) found.add(service);
    // (Sorted by code unit. The terminal holds the same accounts by NUMBER, in the order of their numbers: a list's order is nobody's.)
    return [...found].filter((account) => !keyVerifier(account)).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
};

/** Why no list is made for `app`, if its package(s) install more services than a host reads the owners of (clpsi: `too_many_services`, the same words). */
export const tooManyServices = (app: string, services: string[]): string | undefined =>
    services.length > MAX_PACKAGE_SERVICES
        ? `the package of ${app} installs ${services.length} services beside it, more than the ${MAX_PACKAGE_SERVICES} a client reads: no verify service is taken to be ${app}'s`
        : undefined;

/**
 * What the chain says NOW of an app's own validator (clpsi: `ValidatorNow`): read from the chain (`readVerifiers`),
 * nothing of it is a plugin's. `exists`: there is such an account. `hasCode`: its code row's hash is one, and not
 * that of a row without code. `verifies`: its code row is flagged as a verify service.
 */
export type ValidatorNow = { exists: boolean; hasCode: boolean; verifies: boolean };
/** What is known of a validator before the chain said anything: nothing, and so it is on no list. */
const NO_VALIDATOR: ValidatorNow = { exists: false, hasCode: false, verifies: false };

/** The name `setcode`'s query gives the verify flag of a code row (the chain's `CodeRow::isVerify`; packages/system/SetCode/src/RSetCode.cpp). */
export const VERIFY_FLAG = "isVerify";

/**
 * `app`'s own VALIDATOR, as it is asked about, listed and named by a plugin: the app's name and `+255`. Undefined for
 * an account that is itself a sub-account: that is no app, and "its" 255 is its primary's.
 */
const ownValidator = (app: string): string | undefined => (plain(app) && !subAccount(app) ? `${app}${VALIDATOR_SUFFIX}` : undefined);

/** Whether `hash` (a code row's `codeHash` as `setcode` says it) is the hash of code: 64 hex digits that are not the zeros of a row without code (`setcode.setFlags` writes such a row). */
const isCode = (hash: unknown) => typeof hash === "string" && /^[0-9a-fA-F]{64}$/.test(hash) && /[^0]/.test(hash);

/**
 * The verify services `app`'s plugin may name in evidence: see THE RULE.
 * `owners` are the owners NOW of the package's accounts, for those that
 * have one: ONLY accounts whose auth service is `auth-delg` now (see OWNED
 * NOW; `readVerifiers` leaves every other account out of the map).
 * `validator`: what the chain says now of `app`'s own validator (not said:
 * nothing, and it is not listed).
 */
export const allowedVerifiers = (app: string, owner: string | undefined, packages: Installed[], owners: Map<string, string>, validator: ValidatorNow = NO_VALIDATOR): string[] => {
    const allowed = new Set<string>([app]);
    if (owner !== undefined) for (const account of packageServices(app, owner, packages)) if (owners.get(account) === owner) allowed.add(account);
<<<<<<< ours
    const own = validator.exists && validator.hasCode && validator.verifies ? ownValidator(app) : undefined;
    if (own !== undefined) allowed.add(own);
=======
    // Even a package listing cannot substitute a privately owned verifier here.
    if (owners.get(COMPUTATION_VERIFIER) === "root") allowed.add(COMPUTATION_VERIFIER);
    else allowed.delete(COMPUTATION_VERIFIER);
>>>>>>> theirs
    return [...allowed].filter((account) => !keyVerifier(account)).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
};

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
<<<<<<< ours
 * auth service now and the owner now of every account of that package; and
 * LAST the app's own validator: its account's row (`accounts`
 * `getAccount(accountName) { authService }`: there is such an account
 * where the answer is an object) and, ONLY where there is one, its code row
 * (`setcode` `code(account) { codeHash flags }`). Each of the two is a row
 * by its key; nothing is listed. An app with no owner asks nothing of the
 * packages: it may name itself, and its validator. A request that fails,
 * the validator's too: no list. (At most 2 + 20 + 2 + 2 requests.)
=======
 * auth service now and the owner now of every account of that package. The first two reads also check the network's verifier, independently
 * of any package. An app with no owner skips the package reads.
>>>>>>> theirs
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
<<<<<<< ours
        // THE APP'S OWN VALIDATOR, as the chain says NOW (asked last, below). Its code row is asked for only where
        // there is such an account: `setcode` keeps a row for any number its `setFlags` was given, so a flagged row
        // alone is no account; and a flagged row can be without code, so the hash is read beside the flag.
        const validatorNow = async (): Promise<ValidatorNow> => {
            const account = ownValidator(app);
            if (account === undefined) return NO_VALIDATOR;
            const row: unknown = (await data("accounts", `query { getAccount(accountName: "${account}") { authService } }`)).getAccount;
            if (row === null || typeof row !== "object" || Array.isArray(row)) return NO_VALIDATOR;
            const code = (await data("setcode", `query { code(account: "${account}") { codeHash flags } }`)).code;
            return { exists: true, hasCode: isCode(code?.codeHash), verifies: Array.isArray(code?.flags) && code.flags.includes(VERIFY_FLAG) };
        };
        if (owner === undefined) return allowedVerifiers(app, undefined, [], new Map(), await validatorNow());
=======
        const owners = new Map<string, string>();
        if (sharedDelegated && rows?.computation?.owner === "root") owners.set(COMPUTATION_VERIFIER, "root");
        if (owner === undefined) return allowedVerifiers(app, undefined, [], owners);
>>>>>>> theirs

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
        return allowedVerifiers(app, owner, packages, owners, await validatorNow());
    } catch {
        return undefined;
    }
};
