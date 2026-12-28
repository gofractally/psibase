// THE LIVE HOOKS (hooks.ts): each value answered by the client plugin of the app that owns it, through the dock's one
// supervisor (carry.ts), as that app's own view.
//
// AS IT IS ANSWERED TODAY, behind a watch. The value a plugin answers live (where an
// account is reached: `lively`, below) is a live query of that app's
// own view. Each other value (the keys that changed, the accounts one may act as, the settings file) is a question
// put when the watch is opened and put again when whoever watches opens it again, for who is signed in then: such an
// answer does not say whose it is, and the session does (`read`). No plugin's event has one asked again: an event is
// handed on to whoever listens for it (`members`). The line marked LIVE over each of those says which live query of
// the app's own view takes its place; a value then goes over to it here and nowhere else. A value answered by a
// question hands `followed: false`.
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
//
// ERASING WHAT THIS BROWSER KEPT (hooks.ts `EraseHooks`) is the supervisor's frame's to do, in its own storage: whether
// it takes the word, and the word, go through the same door (carry.ts `eraseTaken`, `eraseKept`; Supervisor
// host/erase-dock.ts). Nothing here runs on a clock.
import type { PqlPrepared, PqlResponse } from "../../../../../external/psio/js/src/pql-prepared";
import { accountNamePattern, appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { HOSTS_APP, KEY_ROOTS_APP, PROFILE_APP, REGISTRY_APP } from "./asks";
import { DOCK } from "./carry";
import type { BackgroundActed, BackgroundAsked, BackgroundOver, BackgroundRow, ChangedKey, ChangedKeys, Door, HomeHooks, Live, Receipt, SignedAsked, SignedElsewhere, SignedLine, SignedMissed, SignedOver, Watch } from "./hooks";
import { claimantsOf } from "./hosts-core";
import { MEMBERS_CHANGED, SESSION_ENDED } from "./roles-core";
import { rolesAnswered } from "./roles-hooks";

/** A live query as the build prepared it: the bytes of a request with its values, and the reader of its answers' bytes (psio's `loadPrepared`). */
export type Prepared<Values extends object, Data> = Pick<PqlPrepared<Values, Data>, "request" | "read">;
/**
 * THE DOCK'S LIVE QUERIES, each prepared when the page is built against the schema the client plugin of the app it
 * is asked of publishes (queries/<app>/*.graphql, pql-prepared.vite.ts). Nothing is compiled here.
 */
export type Queries = {
    provider: Prepared<{ account: string }, { provider: string | null }>;
};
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

/** WHAT ONE ANSWER OF A LIVE QUERY SAYS OF THE VALUE WATCHED: the value; or why it could not be read (a failure, in the words it came with). */
type Said<T> = { data: T } | { reason: string };
const UNREAD = "it could not be read";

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
     * A VALUE THAT IS ASKED FOR: asked when the watch is opened, and again when the account changes and when its
     * failure's `retry` is pressed. Only the newest asking's answer is handed on.
     * WHOSE THE ANSWER IS, IS THE SESSION'S TO SAY: a plugin answers for who is signed in where it runs, and names
     * nobody. The dock's page says who that is (`began`): an answer on its way when that changes is nobody's, and
     * nothing is asked while nobody is signed in.
     */
    const read =
        <T>(what: () => Promise<T>): Watch<T> =>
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
            go();
            return () => {
                stopped = true;
                opened.delete(anew);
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
     * query) is a failure in the words it came with, and the query stays open. NOTHING HERE RUNS ON A CLOCK, and
     * nothing is asked a second time: the plugin answers again by itself.
     *   OVER (the plugin or the supervisor ended it, or it could not be opened): a failure in their words. Nothing
     *   opens it again by itself; its `retry` does.
     *   THE HOST BECAME ANOTHER SESSION'S (a role was entered or left): what was handed holds no longer, and the
     *   query is opened again at once, on the host there is now. One that ends so before it ever answered is a
     *   failure like any other: a host that ends whatever it is asked is not asked in a circle.
     *   ANOTHER ACCOUNT (`began`): what was handed holds no longer; opened again where somebody is signed in.
     */
    const lively =
        <Values extends object, Data, T>(app: string, query: Prepared<Values, Data>, values: Values, says: (answer: PqlResponse<Data>) => Said<T>): Watch<T> =>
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
                        let said;
                        try {
                            said = says(query.read(item.answer));
                        } catch (why) {
                            return failed(wordsOf(why), marks);
                        }
                        if ("reason" in said) return failed(said.reason, marks);
                        answered = true;
                        onItem({ ...marks, data: said.data });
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

    // ---- ERASING WHAT THIS BROWSER KEPT: the supervisor's frame does it, at the dock's word (hooks.ts `EraseHooks`) ----
    /** Whether the frame of the door in use takes the word; undefined: it has not said (the dock has no supervisor yet, or its frame has not come up). */
    let eraseIs: boolean | undefined;
    /** Whoever asked whether it does: each told when it is said. */
    const eraseHearers = new Set<(taken: boolean) => void>();

    return {
        connect(now) {
            if (door === now) return;
            door = now;
            // (Whether THIS door's frame takes the word to erase what this browser kept: asked once, and said when its
            // hello has come. What a door before said holds no longer, and its late word is told to nobody.)
            eraseIs = undefined;
            now.eraseTaken((taken) => {
                if (door !== now) return;
                eraseIs = taken;
                for (const hear of [...eraseHearers]) hear(taken);
            });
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

        // WHETHER THE WORD IS TAKEN is said when the frame has said (at once, to whoever asks after); nothing before.
        eraseTaken: (onSaid) => {
            eraseHearers.add(onSaid);
            if (eraseIs !== undefined) onSaid(eraseIs);
            return () => void eraseHearers.delete(onSaid);
        },
        // THE WORD is the door's: the frame's answer ends it, and nothing here does. No supervisor yet: not taken.
        eraseKept: () => (door ? door.eraseKept() : Promise.resolve({ ok: false, why: "not-taken" })),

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

        // LIVE: home's own view, `settings { bytes }`, once its plugin follows the Files event (which must name the path).
        settingsFile: read(() => ask(DOCK, "settings_read").then((said) => (typeof said === "string" ? fromHex(said) : null))),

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

        // (`false`: it is no longer the key that was shown, or nothing was held: refused, with no words of the plugin's.)
        adoptKey: (key) => intent(KEY_ROOTS_APP, "adopt_key", { account: key.account, app: key.app, now: key.now }, (said) => said === true),
        dismissKey: (key) => intent(KEY_ROOTS_APP, "dismiss_key", { account: key.account, app: key.app, now: key.now }, (said) => said === true),
        writeSettings: (bytes) => intent(DOCK, "settings_write", { bytes: toHex(bytes) }),
    };
};

/** The dock's own: the one set of hooks its page is built with (`#hooks`). */
export const hooks: HomeHooks = hooksLive();
