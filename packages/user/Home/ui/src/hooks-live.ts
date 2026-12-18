// THE LIVE HOOKS (hooks.ts): each value answered by the client plugin of the app that owns it, through the dock's one
// supervisor (carry.ts), as that app's own view.
//
// AS IT IS ANSWERED TODAY, behind a watch. But for the one value a plugin answers live already (where an account is
// reached: `lively`, below), each value here is a question put when the watch is opened and put again when the
// plugin's event says so (or, where it has none, when whoever watches opens it again): the same questions, events
// and waits the dock's page had, moved here unchanged. The line marked LIVE over each says which live query of the
// app's own view takes its place; a value then goes over to it here and nowhere else. A value answered by a question
// hands `followed: false`.
//
// WHEN THE ACCOUNT CHANGES (`began`) the dock has closed its channels: every watch that is open is told that what it
// was handed holds no longer and asks again for the account now signed in; an answer on its way for the one before
// is dropped.
import type { PqlPrepared } from "../../../../../external/psio/js/src/pql-prepared";
import { CONTACTS_APP, FUEL_APP, HOSTS_APP, INVITE_APP, KEY_ROOTS_APP, PROFILE_APP, REGISTRY_APP, WALLET_APP } from "./asks";
import { DOCK } from "./carry";
import type { ChangedKey, ChangedKeys, Door, Fuel, HomeHooks, Live, Money, Receipt, Watch } from "./hooks";
import { claimantsOf } from "./hosts-core";
import { MEMBERS_CHANGED, SESSION_ENDED } from "./roles-core";
import { rolesAnswered } from "./roles-hooks";
import { STORE_APP, cardOf, cardsOf, categoriesOf, pageOf } from "./store";

/** How long after the plugin said the account paid, or its balance moved, the fuel is asked for again (one asking for several said together). */
export const FIGURES_AFTER_MS = 600;
/** How many cards of the store's list are asked for. */
export const STORE_PAGE = 24;
/** How many of the account's balances are read to find the one of the billing token. */
export const BALANCES_READ = 50;

/** A live query as the build prepared it: the bytes of a request with its values, and the reader of its answers' bytes (psio's `loadPrepared`). */
export type Prepared<Values extends object, Data> = Pick<PqlPrepared<Values, Data>, "request" | "read">;
/**
 * THE DOCK'S LIVE QUERIES, each prepared when the page is built against the schema the client plugin of the app it
 * is asked of publishes (queries/<app>/*.graphql, pql-prepared.vite.ts). Nothing is compiled here.
 */
export type Queries = { provider: Prepared<{ account: string }, { provider: string | null }> };
/**
 * THEY ARE FETCHED WHEN THE FIRST OF THEM IS OPENED (prepared.ts, a part of the page by itself): psio's reader of
 * their answers comes with them, and the page a person waits for does not carry it.
 */
const PREPARED = (): Promise<Queries> => import("./prepared").then((part) => part.PREPARED);

/** Why something could not be asked or was refused, in the words it came with. */
const wordsOf = (why: unknown): string => String((why as Error | null)?.message ?? why);

const FINGERPRINT = /^[0-9a-f]{4}(?: [0-9a-f]{4}){3}$/;
const NAME = /^[a-z][a-z0-9-]{0,17}$/;
/** The directory's answer, held to its shape: at most 128 keys, each an account, an app ("": the account's own key) and two fingerprints. */
const changedOf = (said: unknown): ChangedKeys => {
    const answer = said as { keys?: unknown; more?: unknown; full?: unknown } | undefined;
    const keys = Array.isArray(answer?.keys)
        ? (answer.keys as ChangedKey[])
              .filter((k) => typeof k?.account === "string" && NAME.test(k.account) && typeof k.app === "string" && (k.app === "" || NAME.test(k.app)) && FINGERPRINT.test(String(k.was)) && FINGERPRINT.test(String(k.now)))
              .slice(0, 128)
              .map((k) => ({ account: k.account, app: k.app, was: k.was, now: k.now, answer: k.answer === true && k.app !== "" }))
        : [];
    const full = Array.isArray(answer?.full) ? answer.full.filter((app): app is string => typeof app === "string" && NAME.test(app)).slice(0, 16) : [];
    return { keys, more: answer?.more === true, full };
};

/** The resource plugin's `fuel()`, held to the four things the dock reads of it. An answer that is none: a network that does not bill. */
const fuelOf = (said: unknown): Fuel => {
    const answer = said as { enabled?: unknown; token?: unknown; balance?: unknown; capacity?: unknown } | null;
    return {
        enabled: !!answer && answer.enabled === true,
        token: typeof answer?.token === "number" && Number.isInteger(answer.token) && answer.token > 0 ? answer.token : 0,
        balance: typeof answer?.balance === "string" ? answer.balance : "",
        capacity: typeof answer?.capacity === "string" ? answer.capacity : "",
    };
};

type TokenSaid = { id?: unknown; precision?: unknown; label?: unknown };
/**
 * THE AMOUNT AS THE WALLET WRITES IT, with the token's own decimals, from its two answers (the token, and the
 * account's balances). No line among the balances: the account holds none, written as zero with those decimals;
 * unless the list goes on, when it is not known and not said. Null: not known, or the token has no name.
 */
const moneyOf = (token: number, said: TokenSaid | null, held: { edges?: { node?: { token?: TokenSaid; amount?: unknown } }[]; page_info?: { has_next_page?: unknown } } | null): Money | null => {
    const line = held?.edges?.find((edge) => edge.node?.token?.id === token)?.node;
    const of = line?.token ?? said;
    const label = typeof of?.label === "string" ? of.label : "";
    const zero = typeof of?.precision === "number" && of.precision >= 0 && of.precision <= 18 && held?.page_info?.has_next_page !== true ? (of.precision ? `0.${"0".repeat(of.precision)}` : "0") : undefined;
    const amount = typeof line?.amount === "string" ? line.amount : zero;
    return amount === undefined || !label ? null : { amount, label };
};

const toHex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
/** (A plugin's answer writes a file's bytes as hex in capitals: read either way.) */
const fromHex = (text: string) => {
    const hex = text.toLowerCase();
    if (hex.length % 2 || /[^0-9a-f]/.test(hex)) throw new Error("not bytes");
    const out = new Uint8Array(hex.length / 2);
    for (let i = 0; i < out.length; ++i) out[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
    return out;
};

export const hooksLive = (prepared: () => Promise<Queries> = PREPARED): HomeHooks => {
    let door: Door | undefined;
    let account: string | null = null;
    /** Every open watch's way to ask again for the account now signed in. */
    const opened = new Set<() => void>();

    const ask = (app: string, method: string, args?: object): Promise<unknown> => (door ? door.ask(app, method, args) : Promise.reject(new Error("no supervisor yet")));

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
            const unheard = hears?.(go, (now) => void (stopped || onItem(now)));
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
     * Each answer's bytes go to the query's own reader as they came, and what it reads is handed on with the plugin's
     * two marks. WHAT CANNOT BE READ (a field that failed, bytes that are no answer of this query) is a failure in
     * the words it came with, and the query stays open. NOTHING HERE RUNS ON A CLOCK.
     *   OVER (the plugin or the supervisor ended it, or it could not be opened): a failure in their words. Nothing
     *   opens it again by itself; its `retry` does.
     *   THE HOST BECAME ANOTHER SESSION'S (a role was entered or left): what was handed holds no longer, and the
     *   query is opened again at once, on the host there is now. One that ends so before it ever answered is a
     *   failure like any other: a host that ends whatever it is asked is not asked in a circle.
     *   ANOTHER ACCOUNT (`began`): what was handed holds no longer; opened again where somebody is signed in.
     */
    const lively =
        <Values extends object, Data, T>(app: string, query: Prepared<Values, Data>, values: Values, pick: (data: Data) => T | undefined): Watch<T> =>
        (onItem) => {
            let stopped = false;
            /** The way to let go of the query that is open, while one is. */
            let close: (() => void) | undefined;
            const failed = (reason: string, marks = { pending: false, followed: false }) => onItem({ ...marks, error: { reason, retry: open } });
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
                        let answer;
                        try {
                            answer = query.read(item.answer);
                        } catch (why) {
                            return failed(wordsOf(why), marks);
                        }
                        // (A field that failed is null in the data, and its reason is the answer's first error.)
                        const data = answer.data ? pick(answer.data) : undefined;
                        if (data === undefined) return failed(answer.errors?.[0]?.message ?? "it could not be read", marks);
                        answered = true;
                        onItem({ ...marks, data });
                    },
                    (why) => {
                        close = undefined;
                        if (why !== SESSION_ENDED || !answered) return failed(why ?? "it ended");
                        onItem({ pending: false, followed: false });
                        open();
                    },
                );
            };
            const anew = () => {
                close?.();
                close = undefined;
                onItem({ pending: false, followed: false });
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

    // THE FUEL IS ASKED FOR AGAIN A MOMENT AFTER the resource plugin says the account paid for a transaction (`billed`)
    // or the wallet's says its balance moved (`balance_changed`): once for several said together.
    const fuelAgain = new Set<() => void>();
    let soon: ReturnType<typeof setTimeout> | undefined;
    const figuresMoved = () => {
        clearTimeout(soon);
        soon = setTimeout(() => {
            for (const again of [...fuelAgain]) again();
        }, FIGURES_AFTER_MS);
    };

    /** What the person does: applied, or refused in the plugin's words. Never rejects. */
    const intent = (app: string, method: string, args: object, applied: (said: unknown) => boolean = () => true): Promise<Receipt> =>
        ask(app, method, args).then(
            (said): Receipt => ({ state: applied(said) ? "applied" : "refused" }),
            (why: unknown): Receipt => ({ state: "refused", refused: wordsOf(why) }),
        );

    return {
        connect(now) {
            if (door === now) return;
            door = now;
            given = new Set();
            for (const key of hearing.keys()) give(key);
        },
        began(now) {
            account = now;
            // (What was said of the account before moved its figures, not this one's.)
            clearTimeout(soon);
            for (const anew of [...opened]) anew();
        },

        // LIVE: vserver's own view, `{ fuel { enabled token balance capacity } }` (answered again when the account pays, is refilled, or its top-up level is set).
        fuel: read(
            () => ask(FUEL_APP, "fuel").then(fuelOf),
            (again) => {
                fuelAgain.add(again);
                const unheard = [hear(FUEL_APP, "billed", figuresMoved), hear(WALLET_APP, "balance_changed", figuresMoved)];
                return () => {
                    fuelAgain.delete(again);
                    for (const end of unheard) end();
                };
            },
        ),
        // LIVE: tokens' own view, `query($tokens: [Int!]!) { balancesOf(tokens: $tokens) { text } tokens(ids: $tokens) { id label precision } }`.
        // (Today it has no event of its own here: the dock reads it after the fuel, which hears the wallet's.)
        money: (token) => read(() => Promise.all([ask(WALLET_APP, "token", { id: token }), ask(WALLET_APP, "balances", { page: { first: BALANCES_READ } })]).then(([said, held]) => moneyOf(token, said as TokenSaid | null, held as Parameters<typeof moneyOf>[2]))),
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

        // LIVE: appstore's own view, `myApps { account name line icon }` (the plugin tells `changed` only after its own writes today).
        myApps: read(
            () => ask(STORE_APP, "my_apps").then(cardsOf),
            (again) => hear(STORE_APP, "changed", again),
        ),
        // LIVE: appstore's own view, `apps(category, search, first: 24) { edges { node { account name line icon } } pageInfo { hasNextPage } }`.
        apps: (category, search) =>
            read(() =>
                ask(STORE_APP, "apps", { category, search, page: { first: STORE_PAGE, after: null, last: null, before: null } }).then((said) => {
                    const page = pageOf(said);
                    return { cards: page.cards, more: page.next !== undefined };
                }),
            ),
        // LIVE: appstore's own view, `featured { account name line icon }`.
        featured: read(() => ask(STORE_APP, "featured").then(cardsOf)),
        // LIVE: appstore's own view, `app(account) { card { account name line icon } }`.
        app: (of) => read(() => ask(STORE_APP, "app", { account: of }).then((said) => cardOf((said as { card?: unknown } | null)?.card) ?? null)),
        // (A constant of the store's: no live query is needed.)
        categories: () => ask(STORE_APP, "categories").then(categoriesOf),

        // LIVE: home's own view, `settings { bytes }`, once its plugin follows the Files event (which must name the path).
        settingsFile: read(() => ask(DOCK, "settings_read").then((said) => (typeof said === "string" ? fromHex(said) : null))),

        // LIVE: contacts' own view, one list `contacts { account }`; the check is then made here.
        // (`contacts_changed`: the answer handed before holds no longer, said at once; and it is asked again.)
        isContact: (other) =>
            read(
                () => ask(CONTACTS_APP, "contact", { account: other }).then((found) => !!found && (found as { account?: unknown }).account === other),
                (again, say) =>
                    hear(CONTACTS_APP, "contacts_changed", () => {
                        say({ pending: false, followed: false });
                        again();
                    }),
            ),
        // LIVE, AND IT IS: profiles' own view, `provider(account)` (queries/profiles/provider.graphql). The plugin
        // follows the service's event of a profile's change and answers again when the account names another node.
        provider: (other) => fetched((queries) => lively(PROFILE_APP, queries.provider, { account: other }, (data) => (typeof data.provider === "string" ? data.provider : undefined))),

        // (Read at the moment the app asks about a host: no live query is needed.)
        claimants: (domain) => ask(HOSTS_APP, "claimants", { domain }).then(claimantsOf),
        myHosts: () => ask(HOSTS_APP, "hosts_of", { account: "" }).then(claimantsOf),
        // (Nothing changes it once the account exists: no live query is needed.)
        madeMe: (invite) => ask(INVITE_APP, "made_me", { id: invite }).then((said) => said === true),

        addApp: (of) => intent(STORE_APP, "add", { account: of }),
        // (`false`: it is no longer the key that was shown, or nothing was held: refused, with no words of the plugin's.)
        adoptKey: (key) => intent(KEY_ROOTS_APP, "adopt_key", { account: key.account, app: key.app, now: key.now }, (said) => said === true),
        dismissKey: (key) => intent(KEY_ROOTS_APP, "dismiss_key", { account: key.account, app: key.app, now: key.now }, (said) => said === true),
        writeSettings: (bytes) => intent(DOCK, "settings_write", { bytes: toHex(bytes) }),
    };
};

/** The dock's own: the one set of hooks its page is built with (`#hooks`). */
export const hooks: HomeHooks = hooksLive();
