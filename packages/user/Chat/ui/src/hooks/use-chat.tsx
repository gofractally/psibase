// The plugin, as the page's components reach it: who is signed in, the
// carriers' module, whether the frame is a phone's width, the people the
// account knows (for a face in the list), the calls the plugin told of,
// and what every screen shows of it: the lists of conversations, one
// conversation's facts, one thread.
//
// NOTHING IS KEPT HERE THAT THE PLUGIN DOES NOT SAY. The lists are LIVE
// QUERIES (../reads.ts): open for as long as they are shown, answered by
// the plugin whenever its answer is another, a page at a time with the
// plugin's own cursors (../lib/chain.ts).
import { type ReactNode, createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";

import { sameAccount } from "@/lib/account";
import { Chain, type OpenPage, type Shown, WAITING } from "@/lib/chain";
import { type CallLine, type ChatPlugin, type Connection, type ConvInfo, type ConvLine, type Edge, type EventName, type Events, type Hex, type MessageLine, type Page, type Person, last, why } from "@/plugin";
import type { ChatReads, ListName, Place } from "@/reads";
import type { Rtc } from "@/rtc/types";

/** The dock calls a frame this wide or narrower "narrow": a phone. One pane at a time, the navigation at the bottom. */
export const NARROW = "(max-width: 700px)";

export const useNarrow = (): boolean => {
    const [narrow, setNarrow] = useState(() => window.matchMedia(NARROW).matches);
    useEffect(() => {
        const query = window.matchMedia(NARROW);
        const changed = () => setNarrow(query.matches);
        changed();
        query.addEventListener("change", changed);
        return () => query.removeEventListener("change", changed);
    }, []);
    return narrow;
};

/**
 * NAMES LOOKED UP IN CONTACTS, as this session of the page knows it (components/people-picker.tsx):
 *   "unknown"  not asked yet;
 *   "allowed"  Contacts lets Chat look names up: a nickname is found as it is typed;
 *   "ask"      it does not (yet): the picker offers ONE button, and only that press makes Contacts ask the person;
 *   "declined" they answered "Not now" there: nothing is offered again in this session;
 *   "put-off"  Contacts' question was closed without an answer: `sentence` is Contacts', and one button asks again
 *              (on a page of its own, `hop`: the button goes to Contacts).
 */
export type Lookup = { kind: "unknown" | "allowed" | "ask" | "declined" } | { kind: "put-off"; sentence: string; hop: string };

type Chat = {
    plugin: ChatPlugin;
    /** The page's live queries (../reads.ts). */
    reads: ChatReads;
    /** The account signed in (this is only drawn for one): its name as it was typed. */
    user: string;
    /** Whether an account the plugin names is the one signed in: by its number (the plugin words a hashed name otherwise than it was typed). */
    me: (account: string | null) => boolean;
    rtc: Rtc;
    narrow: boolean;
    /** Why what the plugin answers may be behind; "": it is current. */
    behind: string;
    /** What Contacts and Profiles say of an account the user knows; undefined: not one of them (or not read yet). */
    person: (account: string) => Person | undefined;
    /** The calls the plugin told of that are not over and dismissed, the newest last. */
    calls: CallLine[];
    dismissCall: (call: Hex) => void;
    lookup: Lookup;
    setLookup: (lookup: Lookup) => void;
    /** The one button of a request another app must decide, on a page of its own (common-lib `proceed`). */
    proceed: (hop: string) => void;
};

const Context = createContext<Chat | null>(null);

export const useChat = (): Chat => {
    const chat = useContext(Context);
    if (!chat) throw new Error("no chat plugin");
    return chat;
};

/** Hears one of the plugin's events for as long as the component is shown. */
export const useEvent = <K extends EventName>(plugin: ChatPlugin, event: K, handler: (args: Events[K]) => void) => {
    const latest = useRef(handler);
    latest.current = handler;
    useEffect(() => plugin.on(event, (args) => latest.current(args)), [plugin, event]);
};

/** How long a call that ended stays on the screen, saying why. */
const ENDED_SHOWN_MS = 6000;

export const ChatProvider = ({
    plugin,
    reads,
    user,
    rtc,
    behind,
    owed,
    proceed,
    children,
}: {
    plugin: ChatPlugin;
    reads: ChatReads;
    user: string;
    rtc: Rtc;
    behind: string;
    /** The work that waits for a transaction (the standing's `pending`): what it is when this is first drawn is done at once. */
    owed: number;
    proceed: (hop: string) => void;
    children: ReactNode;
}) => {
    const narrow = useNarrow();
    const [lookup, setLookup] = useState<Lookup>({ kind: "unknown" });
    const [people, setPeople] = useState<Map<string, Person>>(new Map());
    const [calls, setCalls] = useState<CallLine[]>([]);

    useEffect(() => {
        let shown = true;
        void plugin.call("people", { filter: "" }).then(
            (list) => shown && setPeople(new Map(list.map((p) => [p.account, p]))),
            () => undefined,
        );
        return () => {
            shown = false;
        };
    }, [plugin]);

    const dismissCall = useCallback((call: Hex) => setCalls((had) => had.filter((c) => c.call !== call)), []);
    useEvent(plugin, "call", (line) => {
        setCalls((had) => (had.some((c) => c.call === line.call) ? had.map((c) => (c.call === line.call ? line : c)) : [...had, line]));
        if (line.state === "ended") setTimeout(() => dismissCall(line.call), ENDED_SHOWN_MS);
    });

    // WHAT THE PLUGIN OWES THE CHAIN after it received something (the acknowledgement that deletes a mail, receipts)
    // waits for a call of a page: only that can be at the root of a transaction. Asked for when the plugin says so,
    // and once at the start (an event is not told again to a page that came later). One at a time.
    const syncing = useRef(false);
    const wanted = useRef(false);
    const sync = useRef(() => undefined as void);
    sync.current = () => {
        if (syncing.current) return void (wanted.current = true);
        syncing.current = true;
        void plugin
            .call("sync", {})
            .catch(() => undefined)
            .finally(() => {
                syncing.current = false;
                if (wanted.current) {
                    wanted.current = false;
                    sync.current();
                }
            });
    };
    useEvent(plugin, "sync_wanted", () => sync.current());
    const owedAtStart = useRef(owed);
    useEffect(() => {
        if (owedAtStart.current > 0) sync.current();
    }, [plugin]);

    // The carriers, for as long as the page is shown as this account.
    useEffect(() => rtc.start(plugin, user), [rtc, plugin, user]);

    const chat = useMemo<Chat>(
        () => ({ plugin, reads, user, me: (account) => account !== null && sameAccount(account, user), rtc, narrow, behind, person: (account) => people.get(account), calls, dismissCall, lookup, setLookup, proceed }),
        [plugin, reads, user, rtc, narrow, behind, people, calls, dismissCall, lookup, proceed],
    );
    return <Context.Provider value={chat}>{children}</Context.Provider>;
};

// ------------------------------------------------------------------ reads

/** The most rows asked for in one page. */
const MAX_PAGE = 100;

/** The last `want` rows of a connection before `before` (null: its end), a page at a time. */
const readLast = async <T,>(read: (page: Page) => Promise<Connection<T>>, want: number, before: string | null) => {
    let edges: Edge<T>[] = [];
    let earlier = false;
    for (;;) {
        const page: Connection<T> = await read(last(Math.min(MAX_PAGE, want - edges.length), before));
        edges = [...page.edges, ...edges];
        earlier = page.pageInfo.hasPreviousPage;
        before = page.pageInfo.startCursor || page.edges[0]?.cursor || null;
        if (!earlier || !page.edges.length || !before || edges.length >= want) break;
    }
    return { edges, earlier };
};

/** How many lines of each list the page opens with, and how many more a press of "Earlier conversations" asks for. */
export const LIST_PAGE = 50;

/**
 * The first `want` rows of a list the plugin gives by pages, each page a live query (../lib/chain.ts), for as long as
 * the component is shown. Another `turn` opens it anew; what was shown stays until the new answer is here.
 */
const useChain = <R, C>(open: OpenPage<R, C>, want: number, turn: number): Shown<R> => {
    const [shown, setShown] = useState<Shown<R>>(WAITING);
    const chain = useRef<Chain<R, C> | null>(null);
    const wanted = useRef(want);
    wanted.current = want;
    useEffect(() => {
        const made = new Chain<R, C>(open, setShown);
        chain.current = made;
        made.ask(wanted.current);
        return () => {
            chain.current = null;
            made.close();
        };
    }, [open, turn]);
    useEffect(() => chain.current?.ask(want), [want]);
    return shown;
};

export type Conversations = {
    /** The conversations the person accepted or began, the newest first. */
    lines: ConvLine[];
    /** Those from somebody they have not accepted, the newest first. */
    requests: ConvLine[];
    loading: boolean;
    error: string | null;
    hasMore: boolean;
    more: () => void;
    /** Opens the lists anew: what "Try again" presses. Nothing else calls it. */
    again: () => void;
    /** The plugin answered, and says the node sends it no events now: what others send does not arrive by itself. */
    unfollowed: boolean;
};

/**
 * THE TWO LISTS, in the plugin's order (the newest first): `conversations` and `requests`, each a window of live
 * pages. An answer comes when a line of it changed, whoever changed it; nothing is read again here.
 */
export const useConversations = (): Conversations => {
    const { reads } = useChat();
    const [want, setWant] = useState<Record<ListName, number>>({ conversations: LIST_PAGE, requests: LIST_PAGE });
    const [turn, setTurn] = useState(0);
    const openConversations = useCallback<OpenPage<ConvLine, Place>>((size, after, tell) => reads.list("conversations", size, after, tell), [reads]);
    const openRequests = useCallback<OpenPage<ConvLine, Place>>((size, after, tell) => reads.list("requests", size, after, tell), [reads]);
    const conversations = useChain(openConversations, want.conversations, turn);
    const requests = useChain(openRequests, want.requests, turn);
    const goesOn = useRef({ conversations: false, requests: false });
    goesOn.current = { conversations: conversations.more, requests: requests.more };
    // (Each list that goes on is asked for one more page's worth: the window grows, it does not move.)
    const more = useCallback(
        () =>
            setWant((had) => ({
                conversations: had.conversations + (goesOn.current.conversations ? LIST_PAGE : 0),
                requests: had.requests + (goesOn.current.requests ? LIST_PAGE : 0),
            })),
        [],
    );
    const again = useCallback(() => setTurn((n) => n + 1), []);
    const error = conversations.error ?? requests.error ?? null;
    const answered = conversations.rows !== null && requests.rows !== null;
    return {
        lines: conversations.rows ?? [],
        requests: requests.rows ?? [],
        loading: !answered && !error,
        error,
        hasMore: conversations.more || requests.more,
        more,
        again,
        unfollowed: answered && !(conversations.followed && requests.followed),
    };
};

/** One conversation's facts (`conversation(conv)`), read again when it changed. `reload` for after a command. */
export const useInfo = (conv: Hex): { info: ConvInfo | null; error: string | null; reload: () => void } => {
    const { plugin } = useChat();
    const [got, setGot] = useState<{ conv: Hex; info: ConvInfo } | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [version, setVersion] = useState(0);
    const reload = useCallback(() => setVersion((n) => n + 1), []);
    useEvent(plugin, "changed", (said) => said.conv === conv && reload());
    useEffect(() => {
        let shown = true;
        plugin.call("conversation", { conv }).then(
            (info) => {
                if (!shown) return;
                setGot({ conv, info });
                setError(null);
            },
            (failure) => shown && setError(why(failure)),
        );
        return () => {
            shown = false;
        };
    }, [plugin, conv, version]);
    return { info: got?.conv === conv ? got.info : null, error, reload };
};

/** How many messages a thread reads at a time, and the most it keeps drawn. */
export const THREAD_PAGE = 40;
export const THREAD_MAX = 200;

type Window = {
    conv: Hex;
    edges: Edge<MessageLine>[];
    hasEarlier: boolean;
    /** The cursor of the first message dropped below the window; null: the window reaches the newest. */
    below: string | null;
};

export type Thread = {
    messages: MessageLine[];
    loading: boolean;
    error: string | null;
    hasEarlier: boolean;
    /** Newer messages are not drawn (the window was moved up to stay bounded): `latest` goes back to the end. */
    hasLater: boolean;
    busy: boolean;
    earlier: () => Promise<void>;
    latest: () => void;
    reload: () => void;
};

/**
 * A WINDOW ON ONE THREAD. `messages` is a connection in the order sent, oldest first: the page opens at its end
 * (`last: n`), reads earlier pages as the person scrolls up (`last: n, before: <the window's first cursor>`), and
 * never draws more than `THREAD_MAX`: what is read above that is paid for by dropping the newest from the window,
 * which `latest` brings back. At every `changed` of the conversation the window is read again where it is.
 */
export const useThread = (conv: Hex): Thread => {
    const { plugin } = useChat();
    const [shown, setShown] = useState<Window | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [version, setVersion] = useState(0);
    const reading = useRef(0);
    /** A reading again that a press of "earlier" overtook is made once more after it. */
    const overtaken = useRef(false);
    const latestShown = useRef(shown);
    latestShown.current = shown;
    const read = useCallback((page: Page) => plugin.call("messages", { conv, page }), [plugin, conv]);
    const reload = useCallback(() => setVersion((n) => n + 1), []);
    useEvent(plugin, "changed", (said) => said.conv === conv && reload());

    useEffect(() => {
        const mine = ++reading.current;
        const had = latestShown.current?.conv === conv ? latestShown.current : null;
        // (As many rows as are drawn: at the end the window moves down with what was added; moved up, the same rows.)
        const want = had ? Math.max(THREAD_PAGE, had.edges.length) : THREAD_PAGE;
        readLast(read, want, had?.below ?? null).then(
            ({ edges, earlier }) => {
                if (mine !== reading.current) return void (overtaken.current = true);
                setShown({ conv, edges, hasEarlier: earlier, below: had?.below ?? null });
                setError(null);
            },
            (failure) => mine === reading.current && setError(why(failure)),
        );
    }, [read, conv, version]);

    const earlier = useCallback(async () => {
        const had = latestShown.current?.conv === conv ? latestShown.current : null;
        const cursor = had?.edges[0]?.cursor;
        if (!had || !had.hasEarlier || !cursor) return;
        const mine = ++reading.current;
        setBusy(true);
        try {
            const got = await readLast(read, THREAD_PAGE, cursor);
            if (mine !== reading.current) return;
            let edges = [...got.edges, ...had.edges];
            let below = had.below;
            if (edges.length > THREAD_MAX) {
                below = edges[THREAD_MAX].cursor;
                edges = edges.slice(0, THREAD_MAX);
            }
            setShown({ conv, edges, hasEarlier: got.earlier, below });
            setError(null);
        } catch (failure) {
            if (mine === reading.current) setError(why(failure));
        } finally {
            setBusy(false);
            if (overtaken.current) {
                overtaken.current = false;
                reload();
            }
        }
    }, [read, conv, reload]);

    const latest = useCallback(() => {
        setShown(null);
        reload();
    }, [reload]);

    const window = shown?.conv === conv ? shown : null;
    const messages = useMemo(() => (window ? window.edges.map((edge) => edge.node) : []), [window]);
    return { messages, loading: !window && !error, error, hasEarlier: !!window?.hasEarlier, hasLater: !!window && window.below !== null, busy, earlier, latest, reload };
};
