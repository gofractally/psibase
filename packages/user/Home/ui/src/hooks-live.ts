// THE LIVE HOOKS (hooks.ts): each value answered by the client plugin of the app that owns it, through the dock's one
// supervisor (carry.ts), as that app's own view.
//
// AS IT IS ANSWERED TODAY, behind a watch. The values a plugin answers live (the account's fuel, its balance, its
// apps, the store's lists and cards, where an account is reached: `lively`, below) are live queries of that app's
// own view. Each other value (whether an account is a contact among them) is a question put when the watch is opened
// and put again when the plugin's event says so (or, where it has none, when whoever watches opens it again), for who
// is signed in then: such an answer does not say whose it is, and the session does (`read`). The line marked LIVE
// over each of those says which live query of the app's own view takes its place; a value then goes over to it here
// and nowhere else. A value answered by a question hands `followed: false`.
//
// WHEN THE ACCOUNT CHANGES (`began`) the dock has closed its channels: every watch that is open is told that what it
// was handed holds no longer and asks again for the account now signed in; an answer on its way for the one before
// is dropped.
//
// BACKGROUND TRANSACTIONS (hooks.ts `BackgroundHooks`) are no plugin's: which apps may is the supervisor's own record,
// and its frame is asked and heard through the same door (carry.ts `backgroundHeard`, `backgroundAnswer`,
// `backgroundList`, `backgroundSet`; Supervisor BACKGROUND-SEND.md, "For Home"). The list is the frame's live one:
// it is opened when the first watch of it is, and let go of when the last one stops. Nothing here asks for it twice.
//
// THE RECORD OF WHAT THIS BROWSER SENT (hooks.ts `SignedHooks`) is the supervisor's own as well: which apps may read it
// is asked and heard through the same door (carry.ts `signedHeard`, `signedAnswer`, `signedList`, `signedSet`,
// `signedMissed`, `signedTold`;
// Supervisor SIGNED-LOG.md, "For Home"), and its list of the apps that have a line is kept as the other list is: one
// live list however many watch it.
import type { PqlPrepared, PqlResponse } from "../../../../../external/psio/js/src/pql-prepared";
import { accountNamePattern, appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { CONTACTS_APP, FUEL_APP, HOSTS_APP, INVITE_APP, KEY_ROOTS_APP, PROFILE_APP, REGISTRY_APP, WALLET_APP } from "./asks";
import { DOCK } from "./carry";
import type { BackgroundActed, BackgroundAsked, BackgroundOver, BackgroundRow, ChangedKey, ChangedKeys, Door, Fuel, HomeHooks, Live, Money, Receipt, SettingsFile, SettingsWritten, SignedAsked, SignedElsewhere, SignedLine, SignedMissed, SignedOver, Watch } from "./hooks";
import { claimantsOf } from "./hosts-core";
import { MEMBERS_CHANGED, SESSION_ENDED } from "./roles-core";
import { rolesAnswered } from "./roles-hooks";
import { STORE_APP, type StoreCard, cardOf, cardsOf, categoriesOf } from "./store";

/** How many cards of the store's list are asked for. */
export const STORE_PAGE = 24;
/** What Contacts' plugin tells of when a contact was added, changed or removed (its `contacts.events`). */
const CONTACTS_CHANGED = "contacts_changed";

/** A live query as the build prepared it: the bytes of a request with its values, and the reader of its answers' bytes (psio's `loadPrepared`). */
export type Prepared<Values extends object, Data> = Pick<PqlPrepared<Values, Data>, "request" | "read">;
/**
 * THE DOCK'S LIVE QUERIES, each prepared when the page is built against the schema the client plugin of the app it
 * is asked of publishes (queries/<app>/*.graphql, pql-prepared.vite.ts). Nothing is compiled here.
 */
export type Queries = {
    /** vserver's own view (queries/vserver/fuel.graphql): whose answer it is, and the account's fuel. `fuel` null: on its way, or it failed (the reason is among the answer's errors). */
    fuel: Prepared<object, FuelAnswer>;
    /** tokens' own view (queries/tokens/money.graphql): whose answer it is, the account's balance of each token asked for, and each token's name and decimals; a list is null as `fuel` is. */
    money: Prepared<{ tokens: number[] }, MoneyAnswer>;
    provider: Prepared<{ account: string }, { provider: string | null }>;
    /** appstore's own view (queries/appstore/*.graphql). A card: its account, name, one line and picture. A member that is null failed (the reason is among the answer's errors); `app` null with no reason: the store does not list it. */
    myApps: Prepared<object, { user: string; myApps: unknown[] | null }>;
    featured: Prepared<object, { featured: unknown[] | null }>;
    categories: Prepared<object, { categories: unknown[] | null }>;
    apps: Prepared<{ first: number; category: string; search: string }, { apps: { edges: ({ node?: unknown } | null)[]; hasNextPage: boolean } | null }>;
    app: Prepared<{ account: string }, { app: { card?: unknown } | null }>;
};
export type FuelAnswer = { user: string; fuel: { enabled: boolean; token: number; balance: string; capacity: string } | null };
export type MoneyAnswer = { user: string | null; balancesOf: ({ text: string } | null)[] | null; tokens: ({ id: number; label: string; precision: number } | null)[] | null };
/**
 * THEY ARE FETCHED WHEN THE FIRST OF THEM IS OPENED (prepared.ts, a part of the page by itself): psio's reader of
 * their answers comes with them, and the page a person waits for does not carry it.
 */
const PREPARED = (): Promise<Queries> => import("./prepared").then((part) => part.PREPARED);

/** Why something could not be asked or was refused, in the words it came with. */
const wordsOf = (why: unknown): string => String((why as Error | null)?.message ?? why);

const FINGERPRINT = /^[0-9a-f]{4}(?: [0-9a-f]{4}){3}$/;
/**
 * The directory's answer, held to its shape: at most 128 keys, each an account, an app ("": the account's own key)
 * and two fingerprints. An account's name and an app's are held to the tree's shared rules for each
 * (packages/shared-ui/lib/account-form.ts), whatever their length there.
 */
const changedOf = (said: unknown): ChangedKeys => {
    const answer = said as { keys?: unknown; more?: unknown; full?: unknown } | undefined;
    const keys = Array.isArray(answer?.keys)
        ? (answer.keys as ChangedKey[])
              .filter((k) => typeof k?.account === "string" && accountNamePattern.test(k.account) && typeof k.app === "string" && (k.app === "" || appNamePattern.test(k.app)) && FINGERPRINT.test(String(k.was)) && FINGERPRINT.test(String(k.now)))
              .slice(0, 128)
              .map((k) => ({ account: k.account, app: k.app, was: k.was, now: k.now, answer: k.answer === true && k.app !== "" }))
        : [];
    const full = Array.isArray(answer?.full) ? answer.full.filter((app): app is string => typeof app === "string" && appNamePattern.test(app)).slice(0, 16) : [];
    return { keys, more: answer?.more === true, full };
};

/**
 * WHAT ONE ANSWER OF A LIVE QUERY SAYS OF THE VALUE WATCHED: the value; why it could not be read (a failure, in the
 * words it came with); or `ON_ITS_WAY`: this answer says nothing of it yet (the plugin's read is on its way), and
 * nothing of it is shown.
 */
type Said<T> = { data: T } | { reason: string };
const ON_ITS_WAY = "on its way";
const UNREAD = "it could not be read";
/** Why an answer that names another account than the one signed in here is not read. */
export const OF_ANOTHER = "the answer is of another account";
/** Why the field `key` of an answer failed, in the plugin's words; undefined: it did not fail. */
const failedAt = (answer: PqlResponse<unknown>, key: string): string | undefined => answer.errors?.find((error) => error.path?.[0] === key)?.message;

/** The resource plugin's `fuel`, held to the four things the dock reads of it. */
const fuelOf = (said: NonNullable<FuelAnswer["fuel"]>): Fuel => ({
    enabled: said.enabled === true,
    token: typeof said.token === "number" && Number.isInteger(said.token) && said.token > 0 ? said.token : 0,
    balance: typeof said.balance === "string" ? said.balance : "",
    capacity: typeof said.capacity === "string" ? said.capacity : "",
});

/**
 * THE AMOUNT AS THE WALLET WRITES IT, with the token's own decimals, and the token's name. An account with no record
 * of the token is answered "0": written as zero with the token's decimals, as the wallet writes an amount. Null: not
 * known (the wallet has no such token, or the token has no name, or no decimals to write a zero with).
 */
const moneyOf = (token: number, held: { text?: unknown } | null | undefined, of: { id?: unknown; label?: unknown; precision?: unknown } | null | undefined): Money | null => {
    const label = of?.id === token && typeof of.label === "string" ? of.label : "";
    const text = typeof held?.text === "string" ? held.text : "";
    const decimals = typeof of?.precision === "number" && Number.isInteger(of.precision) && of.precision >= 0 && of.precision <= 18 ? of.precision : undefined;
    const amount = text !== "0" ? text : decimals === undefined ? "" : decimals ? `0.${"0".repeat(decimals)}` : "0";
    return !amount || !label ? null : { amount, label };
};

/** Bytes, as an answer's byte values come where the call said they go beside its JSON (carry.ts `ask`, `intent`). */
const isBytes = (value: unknown): value is Uint8Array => Object.prototype.toString.call(value) === "[object Uint8Array]";
/** The id of a file as the Files app says it: 36 bytes, handed back as they came. */
const isFileId = (value: unknown): value is Uint8Array => isBytes(value) && value.byteLength === 36;
/** What the dock's plugin answers that is not what its call answers: said in words, and nothing is made of it. */
const NOT_A_FILE = "the answer is not the settings file with its id";
const NOT_A_WRITE = "the answer is not that of a write of the settings file";
/**
 * The answer of the dock's plugin's `settings_file`: none (there is no file), or the file's id and its bytes, EACH
 * AS BYTES. Anything else (a byte value as text, an id of another length) is not read as a file: it throws.
 */
export const settingsFileOf = (said: unknown): SettingsFile | null => {
    if (said === null) return null;
    const file = said as { id?: unknown; bytes?: unknown } | undefined;
    if (!file || !isFileId(file.id) || !isBytes(file.bytes)) throw new Error(NOT_A_FILE);
    return { id: file.id, bytes: file.bytes };
};
/**
 * The answer of the dock's plugin's `settings_write_if`: `Written` with the file's id now, or `Changed` with the id
 * the file has (none: there is no file), EACH ID AS BYTES. Anything else is refused in words: nothing says a write
 * was done that did not say so itself.
 */
export const settingsWrittenOf = (said: unknown): SettingsWritten => {
    const answer = said as { Written?: unknown; Changed?: unknown } | null | undefined;
    const keys = answer && typeof answer === "object" ? Object.keys(answer) : [];
    if (keys.length === 1 && keys[0] === "Written" && isFileId(answer!.Written)) return { state: "written", id: answer!.Written };
    if (keys.length === 1 && keys[0] === "Changed" && (answer!.Changed === null || isFileId(answer!.Changed))) return { state: "changed", id: answer!.Changed };
    return { state: "refused", refused: NOT_A_WRITE };
};

export const hooksLive = (prepared: () => Promise<Queries> = PREPARED): HomeHooks => {
    let door: Door | undefined;
    let account: string | null = null;
    /** Every open watch's way to ask again for the account now signed in. */
    const opened = new Set<() => void>();

    const ask = (app: string, method: string, args?: object, inKind?: true): Promise<unknown> => (door ? door.ask(app, method, args, inKind) : Promise.reject(new Error("no supervisor yet")));

    // A PLUGIN'S EVENT, heard for as long as some watch wants it. The carrier keeps a listener for good (it has no way
    // to take one back), so one is given it per app and event, and it tells whoever listens now.
    const hearing = new Map<string, { app: string; event: string; told: Set<(block: number | undefined) => void> }>();
    /** The listeners the door in use has been given. */
    let given = new Set<string>();
    const give = (key: string) => {
        const heard = hearing.get(key);
        if (!door || !heard || given.has(key)) return;
        given.add(key);
        door.on(heard.app, heard.event, (block) => {
            for (const tell of [...heard.told]) tell(block);
        });
    };
    const hear = (app: string, event: string, tell: (block: number | undefined) => void): (() => void) => {
        const key = `${app} ${event}`;
        let heard = hearing.get(key);
        if (!heard) hearing.set(key, (heard = { app, event, told: new Set() }));
        heard.told.add(tell);
        give(key);
        return () => void heard.told.delete(tell);
    };

    /**
     * A VALUE THAT IS ASKED FOR: asked when the watch is opened, and again when the account changes, when its failure's
     * `retry` is pressed, and when `hears` says so (`again`; `say` hands an item first, for a value whose old answer
     * must not stand meanwhile). Only the newest asking's answer is handed on.
     * WHOSE THE ANSWER IS, IS THE SESSION'S TO SAY: a plugin answers for who is signed in where it runs, and names
     * nobody. The dock's page says who that is (`began`): an answer on its way when that changes is nobody's, and
     * nothing is asked while nobody is signed in.
     */
    const read =
        <T>(what: () => Promise<T>, hears?: (again: () => void, say: (now: Live<T>) => void) => () => void): Watch<T> =>
        (onItem) => {
            let stopped = false;
            let asking = 0;
            const go = () => {
                if (stopped) return;
                const mine = ++asking;
                const mineStill = () => !stopped && mine === asking;
                what().then(
                    (data) => void (mineStill() && onItem({ pending: false, followed: false, data })),
                    (why: unknown) => void (mineStill() && onItem({ pending: false, followed: false, error: { reason: wordsOf(why), retry: go } })),
                );
            };
            /**
             * The account changed: what is on its way was for the one before, and what was handed holds no longer
             * (said first: whoever wanted the one answer of that moment is done with it); asked anew where somebody is
             * signed in.
             */
            const anew = () => {
                asking++;
                onItem({ pending: false, followed: false });
                if (account !== null) go();
            };
            opened.add(anew);
            // (What the plugin tells of is asked for whoever is signed in: for nobody, nothing.)
            const unheard = hears?.(() => void (account !== null && go()), (now) => void (stopped || account === null || onItem(now)));
            go();
            return () => {
                stopped = true;
                opened.delete(anew);
                unheard?.();
            };
        };

    /**
     * A WATCH OF A LIVE QUERY IS OPENED ONCE THE DOCK'S QUERIES HAVE BEEN FETCHED (`prepared`): nothing is handed
     * before. They could not be fetched: a failure in the words it came with, whose `retry` fetches them again.
     */
    const fetched =
        <T>(watch: (queries: Queries) => Watch<T>): Watch<T> =>
        (onItem) => {
            let stopped = false;
            let stop: (() => void) | undefined;
            const fetchThem = (): void =>
                void prepared().then(
                    // (Stopped meanwhile, or open already, where `retry` was pressed twice: not opened.)
                    (queries) => void (stopped || stop || (stop = watch(queries)(onItem))),
                    (why: unknown) => void (stopped || onItem({ pending: false, followed: false, error: { reason: wordsOf(why), retry: fetchThem } })),
                );
            fetchThem();
            return () => {
                stopped = true;
                stop?.();
            };
        };

    /**
     * A VALUE ITS APP'S PLUGIN ANSWERS LIVE (carry.ts `live`, as that app's own view): the prepared query, with its
     * values, is opened when the watch is, and the plugin answers it now and again whenever what it selects changes.
     * Each answer's bytes go to the query's own reader as they came, and what `says` makes of what it reads is handed
     * on with the plugin's two marks. WHAT CANNOT BE READ (a field that failed, bytes that are no answer of this
     * query) is a failure in the words it came with, and the query stays open. AN ANSWER THAT SAYS NOTHING OF THE
     * VALUE YET (`ON_ITS_WAY`) hands nothing, unless something handed before stands: that holds no longer, and is
     * said so. NOTHING HERE RUNS ON A CLOCK, and nothing is asked a second time: the plugin answers again by itself.
     *   OVER (the plugin or the supervisor ended it, or it could not be opened): a failure in their words. Nothing
     *   opens it again by itself; its `retry` does.
     *   THE HOST BECAME ANOTHER SESSION'S (a role was entered or left): what was handed holds no longer, and the
     *   query is opened again at once, on the host there is now. One that ends so before it ever answered is a
     *   failure like any other: a host that ends whatever it is asked is not asked in a circle.
     *   ANOTHER ACCOUNT (`began`): what was handed holds no longer; opened again where somebody is signed in.
     */
    const lively =
        <Values extends object, Data, T>(app: string, query: Prepared<Values, Data>, values: Values, says: (answer: PqlResponse<Data>) => Said<T> | typeof ON_ITS_WAY): Watch<T> =>
        (onItem) => {
            let stopped = false;
            /** The way to let go of the query that is open, while one is. */
            let close: (() => void) | undefined;
            /** Whether the last thing handed stands: a value or a failure, and not "it holds no longer". */
            let stands = false;
            const hand = (now: Live<T>) => {
                stands = now.data !== undefined || !!now.error;
                onItem(now);
            };
            const failed = (reason: string, marks = { pending: false, followed: false }) => hand({ ...marks, error: { reason, retry: open } });
            const open = (): void => {
                if (stopped) return;
                close?.();
                close = undefined;
                if (!door) return failed("no supervisor yet");
                let answered = false;
                close = door.live(
                    app,
                    query.request(values),
                    (item) => {
                        const marks = { pending: item.pending, followed: item.followed };
                        let said;
                        try {
                            said = says(query.read(item.answer));
                        } catch (why) {
                            return failed(wordsOf(why), marks);
                        }
                        if (said === ON_ITS_WAY) return void (stands && hand(marks));
                        if ("reason" in said) return failed(said.reason, marks);
                        answered = true;
                        hand({ ...marks, data: said.data });
                    },
                    (why) => {
                        close = undefined;
                        if (why !== SESSION_ENDED || !answered) return failed(why ?? "it ended");
                        hand({ pending: false, followed: false });
                        open();
                    },
                );
            };
            const anew = () => {
                close?.();
                close = undefined;
                hand({ pending: false, followed: false });
                if (account !== null) open();
            };
            opened.add(anew);
            open();
            return () => {
                stopped = true;
                opened.delete(anew);
                close?.();
                close = undefined;
            };
        };

    /**
     * AN ANSWER OF AN APP'S OWN VIEW THAT SAYS WHOSE IT IS (`user`: who is signed in where the plugin runs), read for
     * the members `keys` of it. A MEMBER THAT IS NULL IS NEVER A VALUE: it FAILED (a failure in the plugin's words,
     * whoever the answer is of; nobody signed in there: `not-signed-in`), or the plugin's read of it is on its way.
     * A figure that could not be read is not shown as none or as zero. And NOTHING OF AN ANSWER THAT NAMES ANOTHER
     * ACCOUNT than the one signed in here is read: a failure, never that account's figure under this one's name.
     */
    const ofMine =
        <Data extends { user: string | null }, Key extends keyof Data & string, T>(keys: Key[], reads: (data: Data & { [K in Key]: NonNullable<Data[K]> }) => T) =>
        (answer: PqlResponse<Data>): Said<T> | typeof ON_ITS_WAY => {
            const said = ofAll<Data, Key, T>(keys, reads)(answer);
            // (Whose it is, is asked only of an answer that has the members: one that failed says why whoever it is of.)
            if (said === ON_ITS_WAY || "reason" in said) return said;
            return !account || answer.data?.user !== account ? { reason: OF_ANOTHER } : said;
        };
    /**
     * AN ANSWER THAT IS THE SAME WHOEVER ASKS (the store's lists and cards), read for the members `keys` of it. As
     * for the account's own (`ofMine`): a member that is null failed, in the plugin's words, or is on its way.
     */
    const ofAll =
        <Data extends object, Key extends keyof Data & string, T>(keys: Key[], reads: (data: Data & { [K in Key]: NonNullable<Data[K]> }) => T) =>
        (answer: PqlResponse<Data>): Said<T> | typeof ON_ITS_WAY => {
            const data = answer.data;
            if (!data) return { reason: answer.errors?.[0]?.message ?? UNREAD };
            const none = keys.filter((key) => data[key] === null || data[key] === undefined);
            const why = none.map((key) => failedAt(answer, key)).find((words) => words !== undefined);
            if (why !== undefined) return { reason: why };
            if (none.length) return ON_ITS_WAY;
            return { data: reads(data as Data & { [K in Key]: NonNullable<Data[K]> }) };
        };

    /**
     * What the person does: applied, or refused in the plugin's words. Never rejects. SAID TO THE SUPERVISOR AS A
     * PRESS (`Door.intent`), which a question (`ask`) never is: on the dock's channel to an app's plugin a question
     * only reads, and only this has a transaction signed (Supervisor DOCK-APPS.md, section 14).
     */
    const intent = (app: string, method: string, args: object, applied: (said: unknown) => boolean = () => true): Promise<Receipt> =>
        (door ? door.intent(app, method, args) : Promise.reject(new Error("no supervisor yet"))).then(
            (said): Receipt => ({ state: applied(said) ? "applied" : "refused" }),
            (why: unknown): Receipt => ({ state: "refused", refused: wordsOf(why) }),
        );

    // ---- BACKGROUND TRANSACTIONS: the supervisor's own record, through the dock's one frame of it ----
    /** Whoever hears the questions, and whoever hears what apps submitted: each told what the door in use says. */
    const askHearers = new Set<(event: BackgroundAsked | BackgroundOver) => void>();
    const actHearers = new Set<(event: BackgroundActed) => void>();
    /** The way to stop hearing the door in use. */
    let unheard: (() => void) | undefined;
    /**
     * A LIVE LIST OF THE SUPERVISOR'S OWN, ONE HOWEVER MANY WATCH IT (the frame keeps one of a kind at a time): whoever
     * watches it, what it last said, and the way to let go of it. `ask` opens the frame's list through the door in
     * use and returns its stop. Refused, or no supervisor: a failure whose reason is the supervisor's word (or
     * `no-answer`), and whose `retry` opens it again.
     */
    const oneList = <Row>(ask: (way: Door, onSaid: (said: { ok: true; apps: Row[] } | { ok: false; why: string }) => void) => () => void) => {
        const watchers = new Set<(now: Live<Row[]>) => void>();
        let last: Live<Row[]> | undefined;
        let stop: (() => void) | undefined;
        const hand = (now: Live<Row[]>) => {
            last = now;
            for (const one of [...watchers]) one(now);
        };
        /** The list is let go of, and what it said is forgotten: whoever watches next is handed only what the next one says. */
        const close = () => {
            stop?.();
            stop = undefined;
            last = undefined;
        };
        const open = (): void => {
            close();
            if (!watchers.size) return;
            if (!door) return hand({ pending: false, followed: false, error: { reason: "no-answer", retry: open } });
            stop = ask(door, (said) => hand(said.ok ? { pending: false, followed: true, data: said.apps } : { pending: false, followed: false, error: { reason: said.why, retry: open } }));
        };
        // (Another account: the list handed was the one before's, and holds no longer; opened again where somebody is signed in.)
        opened.add(() => {
            close();
            hand({ pending: false, followed: false });
            if (account !== null) open();
        });
        const watch: Watch<Row[]> = (onItem) => {
            watchers.add(onItem);
            // (The first watch opens the frame's list; a later one is handed what it last said.)
            if (watchers.size === 1) open();
            else if (last) onItem(last);
            return () => {
                watchers.delete(onItem);
                if (!watchers.size) close();
            };
        };
        return { watch, open };
    };
    /** The apps that asked to submit transactions in the background, each with its switch (`background-list`). */
    const backgroundRows = oneList<BackgroundRow>((way, onSaid) => way.backgroundList(onSaid));

    // ---- THE RECORD OF WHAT THIS BROWSER SENT: who may read it, the supervisor's own record too ----
    /** Whoever hears the questions, and whoever hears of a transaction this browser did not send: each told what the door in use says. */
    const signedAskHearers = new Set<(event: SignedAsked | SignedOver) => void>();
    const elsewhereHearers = new Set<(event: SignedElsewhere) => void>();
    let signedUnheard: (() => void) | undefined;
    /** The apps that have a line, each with whether it may read the record (`signed-list`). */
    const signedLines = oneList<SignedLine>((way, onSaid) => way.signedList(onSaid));
    /** What was asked of what the person was not told of before the dock had its supervisor: asked of it when it is there. */
    const missedAsks: ((way: Door) => void)[] = [];

    return {
        connect(now) {
            if (door === now) return;
            door = now;
            given = new Set();
            for (const key of hearing.keys()) give(key);
            unheard?.();
            unheard = now.backgroundHeard((event) => {
                if (event.kind === "dock-background-acted") for (const hear of [...actHearers]) hear(event);
                else for (const hear of [...askHearers]) hear(event);
            });
            signedUnheard?.();
            signedUnheard = now.signedHeard((event) => {
                if (event.kind === "dock-signed-elsewhere") for (const hear of [...elsewhereHearers]) hear(event);
                else for (const hear of [...signedAskHearers]) hear(event);
            });
            // (A list that is watched is this door's from here on.)
            backgroundRows.open();
            signedLines.open();
            for (const ask of missedAsks.splice(0)) ask(now);
        },
        began(now) {
            account = now;
            for (const anew of [...opened]) anew();
        },

        backgroundAsks: (onEvent) => {
            askHearers.add(onEvent);
            return () => void askHearers.delete(onEvent);
        },
        backgroundActs: (onEvent) => {
            actHearers.add(onEvent);
            return () => void actHearers.delete(onEvent);
        },
        backgroundAnswer: (of, answer, shown_ms) => (door ? door.backgroundAnswer(of, answer, shown_ms) : Promise.resolve({ ok: false, why: "no-answer" })),
        backgroundSet: (app, on) => (door ? door.backgroundSet(app, on) : Promise.resolve({ ok: false, why: "no-answer" })),
        backgroundList: backgroundRows.watch,

        signedAsks: (onEvent) => {
            signedAskHearers.add(onEvent);
            return () => void signedAskHearers.delete(onEvent);
        },
        signedElsewhere: (onEvent) => {
            elsewhereHearers.add(onEvent);
            return () => void elsewhereHearers.delete(onEvent);
        },
        signedAnswer: (of, answer, shown_ms) => (door ? door.signedAnswer(of, answer, shown_ms) : Promise.resolve({ ok: false, why: "no-answer" })),
        signedSet: (app, allowed, shown_ms) => (door ? door.signedSet(app, allowed, shown_ms) : Promise.resolve({ ok: false, why: "no-answer" })),
        signedList: signedLines.watch,
        // WHAT THE PERSON WAS NOT TOLD OF IS ASKED ONCE FOR EACH ASKING, of the dock's one supervisor: asked before the
        // dock has it, it is asked when it is there. FOR WHO IS SIGNED IN WHEN IT IS ASKED: where that is another account
        // by the time the supervisor is there, nothing is asked; and an answer that comes for the account before is
        // answered to nobody.
        signedMissed: () =>
            new Promise<SignedMissed>((said) => {
                const mine = account;
                const ask = (way: Door) => {
                    if (account !== mine) return;
                    void way.signedMissed().then((word) => void (account === mine && said(word)));
                };
                if (door) ask(door);
                else missedAsks.push(ask);
            }),
        signedTold: (ids) => (door ? door.signedTold(ids) : Promise.resolve({ ok: false, why: "no-answer" })),

        // LIVE, AND IT IS: vserver's own view, `fuel` (queries/vserver/fuel.graphql). The plugin answers again when
        // the account pays for a transaction, is refilled, or its top-up level is set on this device.
        fuel: fetched((queries) => lively(FUEL_APP, queries.fuel, {}, ofMine(["fuel"], (data) => fuelOf(data.fuel)))),
        // LIVE, AND IT IS: tokens' own view, `balancesOf` and `tokens` of the one token (queries/tokens/money.graphql).
        // The wallet answers again when the balance changes.
        money: (token) => fetched((queries) => lively(WALLET_APP, queries.money, { tokens: [token] }, ofMine(["balancesOf", "tokens"], (data) => moneyOf(token, data.balancesOf[0], data.tokens[0])))),
        // LIVE: key-roots' own view, `changedKeys { keys { account app was now answer } more full }` (the plugin has no live query and tells of no change yet).
        changedKeys: read(() => ask(KEY_ROOTS_APP, "changed_keys").then(changedOf)),
        // LIVE: roles' own view, `rolesOf(who) { account authService level public owned via deeper waiting ready more }` (the registry has no event yet).
        rolesOf: (who) => read(() => ask(REGISTRY_APP, "roles_of", { who }).then((said) => rolesAnswered(said, who))),
        // LIVE: the rows of `rolesOf` say it (an account the person lost is gone from them); until then the auth service's plugin tells `roles_members_changed`.
        members: (service) => (onItem) => {
            // (The dock's channel to the service's plugin is opened, and opened again for the next account: an event is heard only on an open one.)
            const listen = () => door?.listen(service);
            opened.add(listen);
            listen();
            const unheard = hear(service, MEMBERS_CHANGED, (block) => onItem({ pending: false, followed: true, data: block === undefined ? {} : { block } }));
            return () => {
                opened.delete(listen);
                unheard();
            };
        },

        // LIVE, AND IT IS: appstore's own view, `myApps` (queries/appstore/myApps.graphql). The store answers again
        // when the account adds or removes an app, here or on another device, and when a listing changes.
        myApps: fetched((queries) => lively(STORE_APP, queries.myApps, {}, ofMine(["myApps"], (data) => cardsOf(data.myApps)))),
        // LIVE, AND IT IS: appstore's own view, `apps` (queries/appstore/apps.graphql), its first page. Answered again when a listing changes.
        apps: (category, search) =>
            fetched((queries) =>
                lively(
                    STORE_APP,
                    queries.apps,
                    { first: STORE_PAGE, category, search },
                    ofAll(["apps"], (data) => ({ cards: cardsOf(Array.isArray(data.apps.edges) ? data.apps.edges.map((edge) => edge?.node) : []), more: data.apps.hasNextPage === true })),
                ),
            ),
        // LIVE, AND IT IS: appstore's own view, `featured` (queries/appstore/featured.graphql).
        featured: fetched((queries) => lively(STORE_APP, queries.featured, {}, ofAll(["featured"], (data) => cardsOf(data.featured)))),
        // LIVE, AND IT IS: appstore's own view, `app` (queries/appstore/app.graphql). Null with no reason among the
        // answer's errors: the store does not list the account. Null with one: it failed, and nothing is concluded.
        app: (of) =>
            fetched((queries) =>
                lively(STORE_APP, queries.app, { account: of }, (answer): Said<StoreCard | null> => {
                    const data = answer.data;
                    if (!data) return { reason: answer.errors?.[0]?.message ?? UNREAD };
                    const why = data.app === null || data.app === undefined ? failedAt(answer, "app") : undefined;
                    return why !== undefined ? { reason: why } : { data: cardOf(data.app?.card) ?? null };
                }),
            ),
        // A CONSTANT OF THE STORE'S, READ ONCE: the same live query of its own view as the others
        // (queries/appstore/categories.graphql), let go of at its first answer or failure.
        categories: () =>
            new Promise<string[]>((said, failed) => {
                /** Over at the first answer or failure; `opened`: the call that opened the watch has returned, and there is a stop to call. */
                let over = false;
                let opened = false;
                const stop = fetched((queries) => lively(STORE_APP, queries.categories, {}, ofAll(["categories"], (data) => categoriesOf(data.categories))))((now) => {
                    if (over || (!now.error && !now.data)) return;
                    over = true;
                    if (opened) stop();
                    if (now.error) failed(new Error(now.error.reason));
                    else said(now.data ?? []);
                });
                opened = true;
                // (Answered inside the call that opened it: stopped now that there is a stop.)
                if (over) stop();
            }),

        // LIVE: home's own view, `settings { id bytes }`, once its plugin follows the Files event (which must name the path).
        // ASKED, with its byte values wanted AS BYTES (the call gives none itself): the file's id and its sealed bytes.
        settingsFile: read(() => ask(DOCK, "settings_file", undefined, true).then(settingsFileOf)),

        // LIVE: contacts' own view, `contact(account) { account }` (its schema keeps that field for the Contacts app's
        // own pages today, and has no word for whose list it is).
        // ASKED, AND ASKED AGAIN WHEN THE PLUGIN SAYS ITS LIST CHANGED: contacts' call `contact(account)` and its event
        // `contacts_changed`, the dock's own way to the list (Contacts' client-plugin/api/src/lib.rs: "dock only").
        // Yes only where the plugin answers that very account. The list is on this device and the answer names
        // nobody: whose list it is, is who is signed in (`read`).
        // (`contacts_changed`: the answer handed before holds no longer, said at once; and it is asked again.)
        isContact: (other) =>
            read(
                () => ask(CONTACTS_APP, "contact", { account: other }).then((found) => !!found && (found as { account?: unknown }).account === other),
                (again, say) =>
                    hear(CONTACTS_APP, CONTACTS_CHANGED, () => {
                        say({ pending: false, followed: false });
                        again();
                    }),
            ),
        // LIVE, AND IT IS: profiles' own view, `provider(account)` (queries/profiles/provider.graphql). The plugin
        // follows the service's event of a profile's change and answers again when the account names another node.
        provider: (other) =>
            fetched((queries) =>
                lively(PROFILE_APP, queries.provider, { account: other }, (answer): Said<string> => {
                    // (A field that failed is null in the data, and its reason is the answer's first error.)
                    const named = answer.data?.provider;
                    return typeof named === "string" ? { data: named } : { reason: answer.errors?.[0]?.message ?? UNREAD };
                }),
            ),

        // (Read at the moment the app asks about a host: no live query is needed.)
        claimants: (domain) => ask(HOSTS_APP, "claimants", { domain }).then(claimantsOf),
        myHosts: () => ask(HOSTS_APP, "hosts_of", { account: "" }).then(claimantsOf),
        // (Nothing changes it once the account exists: no live query is needed.)
        madeMe: (invite) => ask(INVITE_APP, "made_me", { id: invite }).then((said) => said === true),

        addApp: (of) => intent(STORE_APP, "add", { account: of }),
        removeApp: (of) => intent(STORE_APP, "remove", { account: of }),
        // (`false`: it is no longer the key that was shown, or nothing was held: refused, with no words of the plugin's.)
        adoptKey: (key) => intent(KEY_ROOTS_APP, "adopt_key", { account: key.account, app: key.app, now: key.now }, (said) => said === true),
        dismissKey: (key) => intent(KEY_ROOTS_APP, "dismiss_key", { account: key.account, app: key.app, now: key.now }, (said) => said === true),
        // (The bytes to write and the id they are written over go AS BYTES, beside the call's JSON; the answer's id comes so.)
        settingsWriteIf: (bytes, was) =>
            (door ? door.intent(DOCK, "settings_write_if", { bytes, was }) : Promise.reject(new Error("no supervisor yet"))).then(settingsWrittenOf, (why: unknown): SettingsWritten => ({ state: "refused", refused: wordsOf(why) })),
    };
};

/** The dock's own: the one set of hooks its page is built with (`#hooks`). */
export const hooks: HomeHooks = hooksLive();
