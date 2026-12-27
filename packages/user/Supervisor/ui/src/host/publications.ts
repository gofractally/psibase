// PENDING PUBLICATIONS (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 6A): the user's keys, published by THE
// HOST at the end of a transaction the user is making anyway, and never by a transaction of its own.
//
// WHAT IS PENDING, in memory only (each entry is made again from the vault, so nothing is lost with it):
//   - THE ACCOUNT'S TWO OLDER KEY ROOTS (`key-roots::set`, created only), for as long as this device does not know
//     they are there: they ride the account's next transaction from any app's page, as the account's row does.
//     They are what signatures are still checked against (the hosts' `x-files`) UNTIL SIGNING MOVES TO THE STATEMENT
//     KEY (APP-KEYS-DESIGN.md, section 9A): `set` then goes away whole, here and in ./consent.ts. There is no press
//     and no transaction of its own for them: this is the one way they are published.
//   - THE ACCOUNT'S ROW (its first-contact key), for as long as this device does not know it is there: it rides
//     the account's next transaction from any app's page;
//   - AN APP'S ROW (the user's ONE key in that app, of the kind the app chose), from when the app's own plugin
//     asks (`app_publish`; the broker decided that the chain of calls is the app's own): it rides the next
//     transaction THAT APP'S page makes.
//
// WHAT THE HOST ADDS (`suffix`) is what ./consent.ts lets end a transaction, byte for byte: `set` (the two older
// roots), `publishAccount` and then `publishAppKey` for the page's app, packed by ./transaction.ts from the keys and
// roots the user's own vault says.
//
// `set` AS THE HOST PACKS IT ("from none") ONLY CREATES, like the two `publish` actions: where the account has a
// pair, the service does nothing and the action succeeds (KeyRoots/service `set`), so the person's transaction
// never fails for it. It is still added only after the row was READ and found absent; where another device's
// pair landed between that read and the block, the transaction applies, nothing is written, and the read before
// the next append finds the pair that is there (this vault's: `same`; another passkey's: `other`). That a
// transaction with `set` applied is therefore NOT taken to mean this vault's pair is there.
// Before adding, the rows are read and the vault is asked; a row that is there is never published over (the
// service would do nothing, and the user would pay for it), and a row with ANOTHER key than this vault makes is
// remembered and told, never retried.
//
// WHAT THIS DEVICE REMEMBERS (the host's tables for the user, under the directory's name), each for a day and then
// read again: `same` (the row holds this vault's key, of a kind), `other` (it holds a key this vault does not
// make), `failed` (TWO transactions running that carried the publication were refused by the chain: it is not
// added again for a day). A FIRST refusal is kept in memory only: the one transaction that follows goes without
// the publication (the person's retry), and the one after carries it again.
//
// NOTHING IS READ AFTER A TRANSACTION APPLIED. The read BEFORE each append compares the row with the vault's key
// and marks what it finds, so a publication is never made over a row that holds another key; where another
// device's key landed between that read and the block, the action did nothing and the next read finds it.
//
// THE PERSON'S REMOVE HOLDS (`removed`, written by the dock's door when their press removed an app's row:
// ./publish-roots.ts): the app's `app_publish` is answered `removed`, nothing is queued and nothing rides, FOR AS
// LONG AS THE MARK IS THERE. It does not lapse; only the person's own press in their account's panel ("Publish
// again") takes it away. It is THIS DEVICE'S: another device of the account that never saw the removal can
// publish the row again (a stated limit).
//
// AN OLDER DIRECTORY (one without the create-only actions) does not answer `keysOf` either: they are one package.
// The read fails, nothing is added, and it is not read again for a while. There is no other behaviour for it.
import { record, u8, u64, variant } from "../../../../../../external/psio/js/src/index";
import { BytesMap, type TableStore } from "./tables";
import type { AppKeyRequest, AppKeySaid, OwnKeys } from "./app-keys";
import { ownKeysOf } from "./app-keys";
import { KEY_EXTENDED, KEY_PLAIN, KEY_ROOTS_APP, PUBLISH_ACCOUNT, PUBLISH_APP_KEY, SET_ROOTS, accountNumber, packPublishAccount, packPublishAppKey, packSetRoots } from "./transaction";

/** What `app_publish` answers (rust/psibase_client_plugin/src/host.rs `published`). */
export const PUBLISHED = 0;
export const PENDING = 1;
export const OTHER_PASSKEY = 2;
export const OTHER_KIND = 3;
export const NO_VAULT = 4;
export const REMOVED = 5;
export type PublishAnswer = typeof PUBLISHED | typeof PENDING | typeof OTHER_PASSKEY | typeof OTHER_KIND | typeof NO_VAULT | typeof REMOVED;
export type PublishKind = typeof KEY_PLAIN | typeof KEY_EXTENDED;

/** The most actions a transaction has (rust/psibase_broker/src/broker.rs `MAX_ACTIONS`): nothing is added past it. */
export const MAX_ACTIONS = 64;
/** How long what this device learnt is believed before the chain is read again. */
export const MARK_FOR_MS = 24 * 60 * 60 * 1000;
/** How long the directory is left alone after it could not be read (an older service, a node that did not answer). */
export const UNREAD_FOR_MS = 60 * 1000;
/**
 * How the failure of a read begins where THE NODE HAS NO SUCH SERVICE (its host answered 404: ./refused-query.ts).
 * A network without the KeyRoots package: nothing is published there, and the directory is not read again while
 * this host lives (the dock is told the same by `no-directory`, ./publish-roots.ts).
 */
export const NO_DIRECTORY_SAID = "refused: the node refused the query (404)";
/** Fuel is short for a publication under one part in this many of a new account's fuel. */
export const FUEL_SHORT_UNDER = 5n;
/**
 * WHAT THE RESOURCE SERVICE SAYS OF FUEL, in two queries (one refusal makes a whole answer empty, so what anybody
 * may read and what only the account may read are asked apart):
 * - `billingQuery`: whether the network bills at all, and the fuel a new account starts with;
 * - `balanceQuery`: the user's balance.
 * `fuelOf` reads the two answers (the second is asked only where the first says the network bills):
 * - `{ billing: false }`: THE SERVICE SAID the network does not bill (its configuration is absent, or not enabled);
 * - `{ billing: true, balance, least }`: it bills, and both figures were read, in the same precision;
 * - undefined: ANYTHING ELSE (an answer of another shape, an error, a service that does not know the question, no
 *   balance, no figure for a new account). The publication WAITS on that: see `rides`.
 */
export const billingQuery = "query { getBillingConfig { enabled } newAccountFuel }";
export const balanceQuery = (user: string) => `query { userResources(account: ${JSON.stringify(user)}) { balance } }`;
export type Fuel = { billing: false } | { billing: true; balance: bigint; least: bigint };
const dataOf = (answer: string): Record<string, unknown> | undefined => {
    try {
        const said = JSON.parse(answer) as { data?: unknown; errors?: unknown };
        return said.errors === undefined && said.data !== null && typeof said.data === "object" ? (said.data as Record<string, unknown>) : undefined;
    } catch {
        return undefined;
    }
};
/** Whether the first answer says the network bills: true, false, or undefined (it does not say). */
export const billingOf = (answer: string): boolean | undefined => {
    const data = dataOf(answer);
    if (!data || !("getBillingConfig" in data)) return undefined;
    const config = data.getBillingConfig as { enabled?: unknown } | null;
    if (config === null) return false;
    return typeof config?.enabled === "boolean" ? config.enabled : undefined;
};
export const fuelOf = (billing: string, resources: string | undefined): Fuel | undefined => {
    const bills = billingOf(billing);
    if (bills === false) return { billing: false };
    if (bills !== true || resources === undefined) return undefined;
    const units = (value: unknown) => (typeof value === "string" || typeof value === "number" ? String(value) : "");
    const [balance, least] = [units((dataOf(resources)?.userResources as { balance?: unknown } | null | undefined)?.balance), units(dataOf(billing)?.newAccountFuel)];
    // (Both in the token's own precision, or neither is used: a point in one and not the other is not compared.)
    const shape = /^\d{1,30}(?:\.(\d{1,18}))?$/;
    const [b, l] = [shape.exec(balance), shape.exec(least)];
    if (!b || !l || (b[1]?.length ?? 0) !== (l[1]?.length ?? 0)) return undefined;
    const figures = { balance: BigInt(balance.replace(".", "")), least: BigInt(least.replace(".", "")) };
    // (A network that bills gives a new account some fuel: none is not a figure to compare with.)
    return figures.least > 0n ? { billing: true, ...figures } : undefined;
};
/** The host's table for the marks (under the app `key-roots`), and the key of the account's own row in it. */
export const MARKS_TABLE = "published";
export const ACCOUNT_MARK = "";

const keyText = new TextEncoder();
const bytes = (h: string) => Uint8Array.from(h.match(/../g) ?? [], (b) => parseInt(b, 16));
/** The key of the mark for THE ACCOUNT'S OLDER KEY ROOTS (no app's row and not the account's: `appOfMarkKey` reads neither from it). */
export const ROOTS_MARK_KEY = keyText.encode("older-roots");
/** As `accountFailedKey`, for the older roots: the carrying app whose transactions were refused with them. */
export const rootsFailedKey = (app: string) => keyText.encode(`roots-failed:${app}`);
/** What rides a transaction not yet settled, for the older roots (no app has this name: it is not an account's). */
const ROOTS_FLYING = "older roots";
/** The directory's query for an account's older roots, and its answer: the pair, null (it has none), or undefined (not an answer to it). */
export const rootsQuery = (user: string) => `query { roots(account: ${JSON.stringify(user)}) { account state roots { encRoot sigRoot } } }`;
export const rootsRowOf = (answer: string, user: string): { enc: string; sig: string } | null | undefined => {
    try {
        const entry = (JSON.parse(answer) as { data?: { roots?: { account?: unknown; state?: unknown; roots?: { encRoot?: unknown; sigRoot?: unknown } | null } } }).data?.roots;
        // (Only the two answers that decide something: anything else is "could not be read", and nothing is added.)
        if (entry?.account !== user) return undefined;
        if (entry.state === "no-roots" && !entry.roots) return null;
        if (entry.state === "roots" && typeof entry.roots?.encRoot === "string" && typeof entry.roots.sigRoot === "string") return { enc: entry.roots.encRoot.toLowerCase(), sig: entry.roots.sigRoot.toLowerCase() };
        return undefined;
    } catch {
        return undefined;
    }
};
/** The key of an app's mark in the table; `ACCOUNT_MARK`: the account's row. */
export const markKey = (app: string) => keyText.encode(`row:${app}`);
/**
 * The key of "a transaction of `app`'s page that carried THE ACCOUNT'S row was refused by the chain": kept an app,
 * so that one app's failing transactions keep the account's row off THAT app's transactions only, and every other
 * app's still carry it.
 */
export const accountFailedKey = (app: string) => keyText.encode(`account-failed:${app}`);
/**
 * Whether a failed submit's words say THE CHAIN refused a transaction that was pushed: the chain's own two kinds
 * (`chain`: it was applied and aborted; `out-of-fuel`). NOTHING ELSE marks anything: what is refused before
 * anything is pushed (the checks, the session, the vault, a question nobody could be asked) costs an app nothing
 * to cause; and A NODE THAT COULD NOT BE REACHED, did not answer in time, or whose answer was lost is not the
 * chain's word on the transaction, so it must not hold a publication back.
 */
const CHAIN_KINDS = /^(?:chain|out-of-fuel): /;
export const chainRefused = (why: string) => CHAIN_KINDS.test(why);

type Mark = { what: "same"; kind: number; at: number } | { what: "other"; at: number } | { what: "failed"; at: number } | { what: "removed"; at: number };
const PublicationMark = variant({
    same: record("PublishedKey", { kind: u8, at: u64 }),
    other: u64,
    failed: u64,
    removed: u64,
});
export const markBytes = (mark: Mark) => {
    const at = BigInt(mark.at);
    return PublicationMark.encodeChecked(mark.what === "same" ? { type: "same", value: { kind: mark.kind, at } } : { type: mark.what, value: at });
};
const readMark = (kept: Uint8Array | null): Mark | undefined => {
    if (!kept) return undefined;
    try {
        const mark = PublicationMark.view(kept);
        if (mark.type === "same") {
            const value = mark.value;
            if (value.hasUnknown) return undefined;
            const kind = value.get("kind"), at = Number(value.get("at"));
            return Number.isSafeInteger(at) && kind <= KEY_EXTENDED ? { what: "same", kind, at } : undefined;
        }
        const at = Number(mark.value);
        return Number.isSafeInteger(at) ? { what: mark.type, at } : undefined;
    } catch {
        return undefined;
    }
};
/** The mark the dock's door writes when the person's press removed an app's row. */
export const removedMark = (now: number) => markBytes({ what: "removed", at: now });
/** Whether a kept mark is that one. It does not lapse. */
export const isRemovedMark = (kept: Uint8Array | null) => readMark(kept)?.what === "removed";
/** Whether a kept mark says THE ROW HOLDS A KEY THIS DEVICE'S PASSKEY DOES NOT MAKE, whenever it was written: what the dock's panel lists (./publish-roots.ts). */
export const isOtherMark = (kept: Uint8Array | null) => readMark(kept)?.what === "other";
/** The app a mark's key is for; undefined: the account's own row, or no mark's key. */
export const appOfMarkKey = (key: Uint8Array) => /^row:(.+)$/.exec(new TextDecoder().decode(key))?.[1];
const markOf = (kept: Uint8Array | null, now: number): Mark | undefined => {
    const mark = readMark(kept);
    if (!mark || mark.what === "removed") return mark;
    // (A mark of the future is no mark: a clock that went back does not make one last.)
    return mark.at <= now && now - mark.at < MARK_FOR_MS ? mark : undefined;
};

/** The rows as the directory says them for the user and one app: "" where there is none. */
export type RowsRead = { firstContact: string; kind: number; key: string };
/** The directory's query for them (`keysOf`: one account, one app). */
export const rowsQuery = (user: string, app: string) => `query { keysOf(accounts: [${JSON.stringify(user)}], app: ${JSON.stringify(app)}) { account state kind key firstContact } }`;
const KEY_HEX = /^(?:[0-9a-f]{2})*$/;
/** The rows from the query's answer; undefined: not an answer to it. */
export const rowsOf = (answer: string, user: string): RowsRead | undefined => {
    try {
        const entries = (JSON.parse(answer) as { data?: { keysOf?: unknown } }).data?.keysOf;
        const entry = Array.isArray(entries) && entries.length === 1 ? (entries[0] as Record<string, unknown>) : undefined;
        if (!entry || entry.account !== user || typeof entry.key !== "string" || typeof entry.firstContact !== "string" || typeof entry.kind !== "number") return undefined;
        const [key, firstContact] = [entry.key.toLowerCase(), entry.firstContact.toLowerCase()];
        if (!KEY_HEX.test(key) || !KEY_HEX.test(firstContact)) return undefined;
        return { firstContact, kind: entry.kind, key };
    } catch {
        return undefined;
    }
};

export type PublicationDeps<Page> = {
    user: string;
    /** The vault's frame (./app-keys.ts): through the frame that has `page`, where one is named. None: this host has no vault. */
    appKeys?(request: AppKeyRequest, page?: Page): Promise<AppKeySaid>;
    /** One GraphQL query of a service as the user, at the host's floor or `atLeast`; rejects where it is not answered. */
    query(service: string, text: string, atLeast?: number): Promise<string>;
    /** The host's tables (./tables.ts): only `key-roots`' `MARKS_TABLE` is touched. */
    tables: Pick<TableStore, "get" | "apply">;
    now(): number;
    /**
     * WHAT THE RESOURCE SERVICE SAYS OF FUEL (`fuelOf`): the network does not bill; or it bills, with the user's
     * fuel now and the fuel a new account starts with; or undefined, where that could not be read. None: this host
     * does not look (a host with no resource service to ask).
     */
    fuel?(): Promise<Fuel | undefined>;
    /** The directory holds a key for the user (in `app`; "": the account's own) that this device's passkey does not make. */
    other?(app: string): void;
    /**
     * A PUBLICATION THAT WAS DUE DID NOT RIDE the transaction of `app`'s page `page`, and `why` (`WAITS`); or, with
     * `why` "": one rides now, after that was said. For whoever can tell the person. Answers false where nobody
     * could be told (then it is said again with the next transaction).
     */
    waits?(why: string, app: string, page?: Page): boolean | void;
    log?(line: string): void;
};

/**
 * WHY A PUBLICATION THAT WAS DUE DID NOT RIDE (`waits`). The vault's own word where it did not say the keys
 * (`locked`, `not-here`, `unavailable`, ...: ./app-keys.ts `unsaid`), under `vault-`; or one of these.
 */
export const WAITS = {
    /** The key directory could not be read. */
    directory: "directory-unread",
    /** The transaction has no room for another action. */
    room: "no-room",
    fuelShort: "fuel-short",
    fuelUnread: "fuel-unread",
    /** Something failed that none of the above names. */
    failed: "failed",
} as const;
export const vaultWaits = (unsaid: string) => `vault-${unsaid}`;

type Action = { service: string; method: string; data: Uint8Array };
/** What was added to one transaction: the actions, and which rows they are for. */
export type Suffix = { actions: Action[]; /** The account's older key roots ride (`set`). */ roots?: boolean; account: boolean; app?: string; /** The app whose page's transaction carries them. */ carrier: string };
const NOTHING: Suffix = { actions: [], account: false, carrier: "" };

export class Publications<Page = unknown> {
    /** An app's row that is to ride that app's next transaction, and of which kind. */
    private readonly pending = new Map<string, PublishKind>();
    /** The kind each app last asked to have published on this device, whatever became of it: the kind an ask is answered with (./key-ask.ts). */
    private readonly declared = new Map<string, PublishKind>();
    /**
     * THE ROWS THAT RIDE A TRANSACTION NOT YET SETTLED (`ACCOUNT_MARK`: the account's; an app's name: that app's).
     * A second transaction asked for meanwhile does not carry them too: it would pay for an action that does
     * nothing. In memory: this host is the one of the user and network, for every tab.
     */
    private readonly flying = new Set<string>();
    /** Until when the directory is not read again (it could not be). */
    private unreadUntil = 0;
    /** The node said it has no key directory (404): learnt from a read this host made anyway, and never asked again. */
    private noDirectory = false;
    private unread(why: unknown): void {
        if (String((why as Error)?.message ?? why).startsWith(NO_DIRECTORY_SAID)) this.noDirectory = true;
    }
    /**
     * THE VAULT SAID THE KEYS AND NO ROOTS (it makes none for this account, or `ks/roots` alone failed just now: the
     * two are not told apart). As for a refusal of the chain's: ONCE, the one transaction that follows goes without
     * asking for them and the one after asks again; TWICE RUNNING, the vault is not asked for them for a day. An
     * answer with roots ends the count. In memory.
     */
    private noRootsUntil = 0;
    private noRootsRunning = 0;
    private noRootsSkip = false;

    /**
     * THE ROWS WHOSE LAST CARRYING TRANSACTION THE CHAIN REFUSED (by the mark's key: an app's, or the account's row
     * for a carrying app). `skip`: the transaction that follows goes without the row. In memory only.
     */
    private readonly refused = new BytesMap<{ skip: boolean }>();

    /**
     * WHAT WAS LAST SAID OF A PUBLICATION THAT DID NOT RIDE (`waits`), so that it is said ONCE: again only where the
     * reason is another, and "" once where one rides after it. NOTHING ELSE IS KEPT FOR IT: no mark is written and
     * nothing is left alone for a while, so the next transaction asks the vault and the directory again.
     */
    private told: string | undefined;
    private say(why: string, app: string, page?: Page): void {
        if (this.told === why || (why === "" && this.told === undefined)) return;
        this.deps.log?.(why === "" ? "publication: rides now" : `publication: waits (${why})`);
        if (this.deps.waits?.(why, app, page) === false) return;
        this.told = why === "" ? undefined : why;
    }

    constructor(private readonly deps: PublicationDeps<Page>) {}

    private mark(app: string): Promise<Mark | undefined> {
        return this.markAt(markKey(app));
    }
    private setMark(app: string, mark: Mark | undefined): Promise<void> {
        return this.setMarkAt(markKey(app), mark);
    }
    private async markAt(key: Uint8Array): Promise<Mark | undefined> {
        try {
            return markOf(await this.deps.tables.get(KEY_ROOTS_APP, MARKS_TABLE, key), this.deps.now());
        } catch {
            return undefined;
        }
    }
    private async setMarkAt(key: Uint8Array, mark: Mark | undefined): Promise<void> {
        try {
            await this.deps.tables.apply(KEY_ROOTS_APP, [{ table: MARKS_TABLE, key, value: mark ? markBytes(mark) : null, check: false, expect: null }]);
        } catch {
            // (Not kept: the next transaction reads the row again.)
        }
    }

    /** The row holds this vault's key: marked, and said once (when this device learns it). */
    private async same(app: string, kind: number, at: number): Promise<void> {
        if ((await this.mark(app))?.what !== "same") this.deps.log?.(`publication: key-roots holds this device's key for ${app || "the account"}`);
        await this.setMark(app, { what: "same", kind, at });
    }

    private async rows(app: string, atLeast?: number): Promise<RowsRead | undefined> {
        if (this.deps.now() < this.unreadUntil) return undefined;
        try {
            const read = rowsOf(await this.deps.query(KEY_ROOTS_APP, rowsQuery(this.deps.user, app), atLeast), this.deps.user);
            if (read) return read;
        } catch (why) {
            this.unread(why);
        }
        this.unreadUntil = this.deps.now() + UNREAD_FOR_MS;
        return undefined;
    }

    /**
     * WHAT THE ACCOUNT'S OLDER ROOTS ARE TO THIS VAULT, read from the chain NOW and marked: true only where the
     * account HAS NO PAIR (the one case `set` is added: over one it would do nothing, and the person would pay for it). The same pair is remembered
     * (`same`); another pair (made with another passkey) is remembered for a day and nothing is ever added over it;
     * a directory that does not answer adds nothing and is left alone for a while.
     */
    private async rootsAbsent(mine: { enc: string; sig: string }): Promise<boolean> {
        if (this.deps.now() < this.unreadUntil) return false;
        let row: { enc: string; sig: string } | null | undefined;
        try {
            row = rootsRowOf(await this.deps.query(KEY_ROOTS_APP, rootsQuery(this.deps.user)), this.deps.user);
        } catch (why) {
            this.unread(why);
            row = undefined;
        }
        if (row === undefined) return (this.unreadUntil = this.deps.now() + UNREAD_FOR_MS), false;
        if (row === null) return true;
        const at = this.deps.now();
        if (row.enc === mine.enc && row.sig === mine.sig) {
            this.deps.log?.("publication: key-roots holds this device's older key roots for the account");
            await this.setMarkAt(ROOTS_MARK_KEY, { what: "same", kind: 0, at });
        } else {
            this.deps.log?.("publication: key-roots holds older key roots this device's passkey does not make: nothing is added over them");
            await this.setMarkAt(ROOTS_MARK_KEY, { what: "other", at });
        }
        return false;
    }

    /**
     * THE VAULT'S OWN ANSWER, IN THIS BROWSER, NOW, or nothing: whatever the reason it did not say (locked, kept
     * apart by the browser, not on this device, not reached), NOTHING IS ADDED and the user's transaction goes as
     * it was. A suffix is only ever added with keys this read gave, so the checks that follow can find them too.
     */
    private async own(app: string, page?: Page): Promise<OwnKeys | undefined> {
        return this.ownSaid(app, page).then((own) => (own?.unsaid === undefined ? own : undefined));
    }
    /** As `own`, with the vault's word for why it did not say (`unsaid`). */
    private async ownSaid(app: string, page?: Page): Promise<OwnKeys | undefined> {
        const door = this.deps.appKeys;
        if (!door) return undefined;
        return ownKeysOf((request) => door(request, page), app);
    }

    /**
     * What the rows are to this vault, written to the device's marks: the account's row, and (where `kind` says the
     * app asked for one) the app's. Answers what is still to be published. A row with another key is told once.
     */
    private async settle(app: string, kind: PublishKind | undefined, rows: RowsRead, own: OwnKeys): Promise<{ account: boolean; key: "absent" | "same" | "other-kind" | "other" | "unasked" }> {
        const at = this.deps.now();
        let account = false;
        if (rows.firstContact === "") account = own.firstContact !== undefined;
        else if (rows.firstContact === own.firstContact) await this.same(ACCOUNT_MARK, 0, at);
        else if ((await this.mark(ACCOUNT_MARK))?.what !== "other") {
            await this.setMark(ACCOUNT_MARK, { what: "other", at });
            this.deps.other?.("");
        }
        if (kind === undefined) return { account, key: "unasked" };
        if (rows.key === "") return { account, key: "absent" };
        const [mine, theOther] = kind === KEY_PLAIN ? [own.plain, own.extended] : [own.extended, own.plain];
        if (rows.kind === kind && rows.key === mine) {
            await this.same(app, kind, at);
            this.pending.delete(app);
            return { account, key: "same" };
        }
        if (rows.kind !== kind && (rows.kind === KEY_PLAIN || rows.kind === KEY_EXTENDED) && rows.key === theOther) {
            await this.same(app, rows.kind, at);
            this.pending.delete(app);
            return { account, key: "other-kind" };
        }
        if ((await this.mark(app))?.what !== "other") {
            await this.setMark(app, { what: "other", at });
            this.deps.other?.(app);
        }
        this.pending.delete(app);
        return { account, key: "other" };
    }

    /**
     * THE KIND OF KEY AN ASK ABOUT `app` IS ANSWERED WITH (./key-ask.ts): the one the app declared in this host's
     * life (`app_publish`); or, where it has not yet, the kind this device knows it published (the `same` mark).
     * `held`: THE PERSON REMOVED THE APP'S KEY AND HOLDS IT, and no answer is made: Remove would not hold if
     * anybody who asks were handed the key. `untold`: THE KIND IS NOT KNOWN (the app has declared none since this
     * host started and the device holds no mark of one), or the mark could not be read: NO ANSWER IS MADE. A kind
     * is never guessed: an answer of the other kind than the account's key in use reads, on the asker's device,
     * as a key that changed.
     */
    async answerKind(app: string): Promise<PublishKind | "held" | "untold"> {
        if (app === KEY_ROOTS_APP || accountNumber(app) === undefined) return "untold";
        let mark: Mark | undefined;
        try {
            mark = markOf(await this.deps.tables.get(KEY_ROOTS_APP, MARKS_TABLE, markKey(app)), this.deps.now());
        } catch {
            return "untold";
        }
        if (mark?.what === "removed") return "held";
        const declared = this.declared.get(app);
        if (declared !== undefined) return declared;
        return mark?.what === "same" && (mark.kind === KEY_PLAIN || mark.kind === KEY_EXTENDED) ? mark.kind : "untold";
    }

    /**
     * `app_publish(kind)` of `app`'s own plugin: queues the app's row and answers what is true NOW. Never sends.
     * (The broker decided who may ask and that `kind` is one of the two.)
     */
    async asked(app: string, kind: PublishKind): Promise<PublishAnswer> {
        if (accountNumber(app) !== undefined) this.declared.set(app, kind);
        if (!this.deps.user || !this.deps.appKeys || app === KEY_ROOTS_APP || accountNumber(app) === undefined) return NO_VAULT;
        const mark = await this.mark(app);
        if (mark?.what === "same") return mark.kind === kind ? PUBLISHED : OTHER_KIND;
        if (mark?.what === "other") return OTHER_PASSKEY;
        // THE PERSON REMOVED IT: nothing is queued, and what was queued before is dropped.
        if (mark?.what === "removed") return this.pending.delete(app), REMOVED;
        // (After two refused transactions running it stays queued; it is not added again while the mark lasts.)
        if (mark?.what === "failed") return this.pending.set(app, kind), PENDING;
        // ALREADY QUEUED, of this kind (or riding a transaction now): answered from the list. A plugin that asks in a
        // loop costs no vault message and no query; what the chain holds is read when the transaction comes.
        if (this.pending.get(app) === kind || this.flying.has(app)) return PENDING;
        const own = await this.own(app);
        if (!own) return NO_VAULT;
        const rows = await this.rows(app);
        // The directory could not be read: queued, and read again when the transaction comes.
        if (!rows) return this.pending.set(app, kind), PENDING;
        const { key } = await this.settle(app, kind, rows, own);
        if (key === "same") return PUBLISHED;
        if (key === "other-kind") return OTHER_KIND;
        if (key === "other") return OTHER_PASSKEY;
        return this.pending.set(app, kind), PENDING;
    }

    /**
     * What to add to a transaction of `app`'s page that has `count` actions: nothing, or `set` (the account's older
     * roots) and/or `publishAccount` and/or `publishAppKey`, in that order. NEVER REJECTS, and whatever cannot be learned adds nothing: the user's transaction goes as
     * it was. `allowed`: false where a publication is refused (the terminal page; a transaction to be confirmed).
     * `refilled`: the transaction carries a refill of the user's fuel (the broker's fuel prefix).
     *
     * AT THE EDGE OF FUEL NOTHING IS ADDED (`short`): a publication must not be what makes the person's transaction
     * run out. There is no estimate of a transaction's cost to ask for, so the rule is the network's own figures:
     * where no refill rides, the rows ride only if the resource service SAID the network does not bill, or the
     * user's fuel was READ and is at least a fifth of what a new account starts with. Otherwise they wait.
     *
     * A PUBLICATION THAT WAS DUE AND DOES NOT RIDE IS SAID (`waits`, once for a reason), never passed over in
     * silence; and it is due again with the next transaction.
     */
    async suffix(app: string, count: number, allowed: boolean, page?: Page, refilled = false): Promise<Suffix> {
        try {
            if (!allowed || !this.deps.user || !this.deps.appKeys || app === KEY_ROOTS_APP || accountNumber(app) === undefined) return NOTHING;
            // (A network with no key directory: nothing is read, no vault is asked, nothing is added.)
            if (this.noDirectory) return NOTHING;
            const kind = this.pending.get(app);
            const [accountKnown, accountFailed, appMark, rootsKnown, rootsFailed] = await Promise.all([
                this.mark(ACCOUNT_MARK),
                this.markAt(accountFailedKey(app)),
                kind === undefined ? undefined : this.mark(app),
                this.markAt(ROOTS_MARK_KEY),
                this.markAt(rootsFailedKey(app)),
            ]);
            // (Not for a row that rides another transaction of this moment; not on the one transaction after a
            // chain's refusal of one that carried it; not for the account's row where THIS app's transactions were
            // refused twice running with it, within the day.)
            // (Asked of both, so that one transaction is the one that follows for both.)
            const [accountSkipped, appSkipped, rootsSkipped] = [this.skipped(accountFailedKey(app)), this.skipped(markKey(app)), this.skipped(rootsFailedKey(app))];
            // THE OLDER ROOTS: wanted while this device does not know them published (`same`), or another passkey's
            // (`other`), or refused twice running with this app's transactions; and while the vault has not said
            // that it makes none.
            const rootsWanted = rootsKnown === undefined && rootsFailed === undefined && !rootsSkipped && !this.flying.has(ROOTS_FLYING) && !(this.deps.now() < this.noRootsUntil);
            // (The one transaction after a vault's answer without roots: they are not asked for, and that is used up.)
            const rootsWaited = rootsWanted && this.noRootsSkip;
            if (rootsWaited) this.noRootsSkip = false;
            const wantRoots = rootsWanted && !rootsWaited;
            const accountMark = accountKnown !== undefined || accountFailed !== undefined || accountSkipped || this.flying.has(ACCOUNT_MARK);
            const wantKey = kind !== undefined && !appMark && !appSkipped && !this.flying.has(app);
            const wantRows = !(accountMark && !wantKey);
            if (!wantRows && !wantRoots) return NOTHING;
            if (count + 1 > MAX_ACTIONS) return this.say(WAITS.room, app, page), NOTHING;
            const rows = wantRows ? await this.rows(app) : undefined;
            // (The directory did not answer, or is left alone for a while: nothing of it is added, and no vault is asked.)
            // (A network with no key directory has nothing to publish to: that is not a publication that waits.)
            if (wantRows ? !rows : this.deps.now() < this.unreadUntil) return this.noDirectory || this.say(WAITS.directory, app, page), NOTHING;
            const said = await this.ownSaid(app, page);
            if (said?.unsaid !== undefined) return this.say(vaultWaits(said.unsaid), app, page), NOTHING;
            const own = said;
            if (!own) return NOTHING;
            const found = rows ? await this.settle(app, wantKey ? kind : undefined, rows, own) : { account: false, key: "unasked" as const };
            const actions: Action[] = [];
            // (The vault said the keys and no roots: once, the next transaction goes without asking; twice running,
            // it is not asked for a day. The roots are of THIS user: the vault is asked as the frame's own account,
            // the row is read for it, and the transaction is its.)
            if (wantRoots && own.roots) this.noRootsRunning = 0;
            if (wantRoots && !own.roots) {
                this.noRootsRunning += 1;
                if (this.noRootsRunning < 2) this.noRootsSkip = true;
                else [this.noRootsUntil, this.noRootsRunning] = [this.deps.now() + MARK_FOR_MS, 0];
            }
            if (wantRoots && own.roots && (await this.rootsAbsent(own.roots))) actions.push({ service: KEY_ROOTS_APP, method: SET_ROOTS, data: packSetRoots(bytes(own.roots.enc), bytes(own.roots.sig)) });
            // (A row this device believes it knows is not written for: `same`, `other`, `failed`.)
            const account = found.account && !accountMark;
            if (account) actions.push({ service: KEY_ROOTS_APP, method: PUBLISH_ACCOUNT, data: packPublishAccount(bytes(own.firstContact!)) });
            const mine = kind === KEY_PLAIN ? own.plain : own.extended;
            const key = found.key === "absent" && mine !== undefined;
            if (key) actions.push({ service: KEY_ROOTS_APP, method: PUBLISH_APP_KEY, data: packPublishAppKey(accountNumber(app)!, kind!, bytes(mine!)) });
            // What does not fit is left for the next transaction: the app's row first (it is what the app asked for),
            // the older roots last.
            while (count + actions.length > MAX_ACTIONS) actions.shift();
            const kept = (method: string) => actions.some((a) => a.method === method);
            if (actions.length === 0) return NOTHING;
            if (!refilled) {
                const fuel = await this.fuelSays();
                if (fuel !== "enough") return this.say(fuel === "short" ? WAITS.fuelShort : WAITS.fuelUnread, app, page), NOTHING;
            }
            // (The reads above yield, and another transaction may have taken a row meanwhile: tested again, and
            // taken, with no await between.)
            const [roots2, account2, key2] = [kept(SET_ROOTS) && !this.flying.has(ROOTS_FLYING), kept(PUBLISH_ACCOUNT) && !this.flying.has(ACCOUNT_MARK), kept(PUBLISH_APP_KEY) && !this.flying.has(app)];
            const riding = actions.filter((a) => (a.method === SET_ROOTS ? roots2 : a.method === PUBLISH_ACCOUNT ? account2 : key2));
            if (riding.length === 0) return NOTHING;
            if (roots2) this.flying.add(ROOTS_FLYING);
            if (account2) this.flying.add(ACCOUNT_MARK);
            if (key2) this.flying.add(app);
            this.deps.log?.(`publication: ${riding.map((a) => a.method).join(" and ")} added to this transaction of ${app}`);
            this.say("", app, page);
            return { actions: riding, ...(roots2 ? { roots: true } : {}), account: account2, ...(key2 ? { app } : {}), carrier: app };
        } catch (e) {
            this.deps.log?.(`publication: nothing added (${String((e as Error)?.message ?? e)})`);
            this.say(WAITS.failed, app, page);
            return NOTHING;
        }
    }

    /**
     * The transaction that carried `added` APPLIED. NOTHING IS READ FOR IT: the action may have done nothing
     * (another device was first, perhaps with another key), and that is found by THE READ BEFORE THE NEXT APPEND,
     * which compares the row with the vault's key and marks it (`settle`): no mark is written here, so that read is
     * made. The app's row is no longer queued: its plugin's next `app_publish` reads what the chain holds.
     */
    applied(added: Suffix): void {
        if (added.actions.length === 0) return;
        this.landed(added);
        if (added.roots) this.refused.delete(rootsFailedKey(added.carrier));
        if (added.account) this.refused.delete(accountFailedKey(added.carrier));
        if (added.app !== undefined) {
            this.refused.delete(markKey(added.app));
            this.pending.delete(added.app);
        }
    }

    /**
     * THREE ANSWERS, AND ONLY ONE OF THEM IS "ENOUGH" BY DEFAULT OF NOTHING. `enough`: the service said the network
     * does not bill, or the figures were read and the balance is at least a fifth of a new account's fuel.
     * `short`: read, and under it. `unread`: ANYTHING ELSE (the query was refused, the answer was not understood,
     * an older service that does not know the question). THE PUBLICATION WAITS ON BOTH OF THE LAST TWO: it loses
     * nothing by waiting, and the person's transaction must never be the one that ran out because of it.
     * (A host that was given no way to look does not bill-check at all: that is a host with no resource service.)
     */
    private async fuelSays(): Promise<"enough" | "short" | "unread"> {
        if (!this.deps.fuel) return "enough";
        try {
            const fuel = await this.deps.fuel();
            if (fuel === undefined) return "unread";
            if (!fuel.billing) return "enough";
            return fuel.balance * FUEL_SHORT_UNDER < fuel.least ? "short" : "enough";
        } catch {
            return "unread";
        }
    }

    /** What `added` carried rides no transaction any more. */
    private landed(added: Suffix): void {
        if (added.roots) this.flying.delete(ROOTS_FLYING);
        if (added.account) this.flying.delete(ACCOUNT_MARK);
        if (added.app !== undefined) this.flying.delete(added.app);
    }

    /**
     * The transaction that carried `added` DID NOT APPLY; `why`: the failure's words. It stays pending.
     * ONLY WHEN THE CHAIN REFUSED IT (`chainRefused`): what it carried is left off THE ONE TRANSACTION THAT FOLLOWS
     * (the person's retry goes without it), and is carried again by the one after. IF THAT ONE IS REFUSED BY THE
     * CHAIN TOO, it is kept off for a day (the mark `failed`): two in a row means the suffix may be the cause, and
     * the person's transactions must not go on failing every other time. The app's row for that app, THE
     * ACCOUNT'S ROW FOR THE APP THAT CARRIED IT and no other. A refusal before anything was pushed counts for
     * nothing (it costs an app nothing to cause one). A row this device knows is there (`same`) is never marked.
     */
    async failed(added: Suffix, why: string): Promise<void> {
        if (added.actions.length === 0) return;
        this.landed(added);
        if (!chainRefused(why)) return;
        const at = this.deps.now();
        const again = async (key: Uint8Array, known: string, knownAt = markKey(known)) => {
            if ((await this.markAt(knownAt))?.what === "same") return;
            const before = this.refused.get(key);
            if (before === undefined) return void this.refused.set(key, { skip: true });
            this.refused.delete(key);
            await this.setMarkAt(key, { what: "failed", at });
        };
        if (added.roots) await again(rootsFailedKey(added.carrier), "", ROOTS_MARK_KEY);
        if (added.account) await again(accountFailedKey(added.carrier), ACCOUNT_MARK);
        if (added.app !== undefined) await again(markKey(added.app), added.app);
    }

    /** Whether the row of `key` is left off THIS transaction because the last one that carried it was refused by the chain: said once. */
    private skipped(key: Uint8Array): boolean {
        const state = this.refused.get(key);
        if (!state?.skip) return false;
        state.skip = false;
        return true;
    }
}
