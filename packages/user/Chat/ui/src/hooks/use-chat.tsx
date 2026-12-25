// The plugin, as the page's components reach it: who is signed in, the
// carriers' module, whether the frame is a phone's width, the people the
// account knows (for a face in the list), the calls the plugin told of,
// and what every screen shows of it: the lists of conversations, one
// conversation's facts, one thread.
//
// NOTHING IS KEPT HERE THAT THE PLUGIN DOES NOT SAY. The lists, a
// conversation's facts and its thread are LIVE QUERIES (../reads.ts): open
// for as long as they are shown, answered by the plugin whenever its answer
// is another, the lists and the thread a page at a time with the plugin's
// own cursors (../lib/chain.ts). Nothing is read a second time, after a
// command or otherwise.
import { type ReactNode, createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import { sameAccount } from "@/lib/account";
import { type Asked, Chain, type OpenPage, type Shown, WAITING } from "@/lib/chain";
import type { CallLine, ChatPlugin, ConvInfo, ConvLine, EventName, Events, Hex, MessageLine, Person } from "@/plugin";
import type { ChatReads, ListName, Live, Numbered, Place } from "@/reads";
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
    /** The call the person is in, or rings somebody for: there is at most one, and no other is begun or joined meanwhile. */
    inCall: CallLine | undefined;
    /**
     * THE PERSON LEAVES A CALL, OR DECLINES ONE THAT RINGS HERE: the module is told, and when the plugin then says
     * that the call ended nothing is drawn of it (they know: it was their own press).
     */
    endCall: (call: Hex, how: "leave" | "decline") => Promise<void>;
    /** The way to Home's setting "May use the camera and microphone"; undefined: this page has none to offer. */
    mediaSettings: (() => void) | undefined;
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
    mediaSettings,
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
    mediaSettings?: () => void;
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
    /** The calls the person ended here by a press of their own. */
    const endedHere = useRef(new Set<Hex>());
    useEvent(plugin, "call", (line) => {
        // AN END WITH NOTHING TO SAY IS NOT DRAWN: one the person pressed themselves, and one the plugin gives no
        // reason for (nobody answered: the thread's own line says that).
        if (line.state === "ended" && (endedHere.current.delete(line.call) || !line.reason)) return dismissCall(line.call);
        setCalls((had) => (had.some((c) => c.call === line.call) ? had.map((c) => (c.call === line.call ? line : c)) : [...had, line]));
        if (line.state === "ended") setTimeout(() => dismissCall(line.call), ENDED_SHOWN_MS);
    });
    const endCall = useCallback(
        async (call: Hex, how: "leave" | "decline") => {
            endedHere.current.add(call);
            try {
                await (how === "leave" ? rtc.hangup(call) : rtc.decline(call));
            } catch (e) {
                endedHere.current.delete(call);
                throw e;
            }
        },
        [rtc],
    );
    const inCall = calls.find((c) => c.state === "ringing-out" || c.state === "connecting" || c.state === "active");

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
        () => ({ plugin, reads, user, me: (account) => account !== null && sameAccount(account, user), rtc, narrow, behind, person: (account) => people.get(account), calls, dismissCall, inCall, endCall, mediaSettings, lookup, setLookup, proceed }),
        [plugin, reads, user, rtc, narrow, behind, people, calls, dismissCall, inCall, endCall, mediaSettings, lookup, proceed],
    );
    return <Context.Provider value={chat}>{children}</Context.Provider>;
};

/**
 * The carriers' module, for a component that draws what it says of a call's media (`media`, `route`, `access`):
 * the component is drawn again whenever any of that changed. (A number that moves is all the store is asked for.)
 */
export const useRtc = (): Rtc => {
    const { rtc } = useChat();
    const stamp = useRef(0);
    useSyncExternalStore(
        useCallback(
            (changed: () => void) =>
                rtc.subscribe(() => {
                    stamp.current++;
                    changed();
                }),
            [rtc],
        ),
        () => stamp.current,
    );
    return rtc;
};

// ------------------------------------------------------------------ reads

/** How many lines of each list the page opens with, and how many more a press of "Earlier conversations" asks for. */
export const LIST_PAGE = 50;

/**
 * `want` rows of a list the plugin gives by pages, from `start` on (null: from where it begins), each page a live
 * query (../lib/chain.ts), for as long as the component is shown. Another `turn` opens it anew; what was shown stays
 * until the new answer is here. `of`: the window that what is shown answers.
 */
const useChain = <R, C>(open: OpenPage<R, C>, want: number, turn: number, start: C | null = null, backwards = false): Shown<R> & { of: Asked<C> } => {
    const [said, setSaid] = useState<{ shown: Shown<R>; of: Asked<C> }>({ shown: WAITING, of: { want: 0, start: null } });
    const chain = useRef<Chain<R, C> | null>(null);
    const wanted = useRef({ want, start });
    wanted.current = { want, start };
    useEffect(() => {
        const made = new Chain<R, C>(open, (shown, of) => setSaid({ shown, of }), backwards);
        chain.current = made;
        made.ask(wanted.current.want, wanted.current.start);
        return () => {
            chain.current = null;
            made.close();
        };
    }, [open, turn, backwards]);
    useEffect(() => chain.current?.ask(want, start), [want, start]);
    return { ...said.shown, of: said.of };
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

export type Info = {
    /** null: not answered yet, or the plugin has no such conversation (`missing`), or it did not say (`error`). */
    info: ConvInfo | null;
    missing: boolean;
    error: string | null;
};

/**
 * One conversation's facts: the live query `conversation(conv)`, for as long as the component is shown. (A component
 * shows ONE conversation for as long as it is there: the screens that use this are made anew for another.)
 */
export const useInfo = (conv: Hex): Info => {
    const { reads } = useChat();
    const [now, setNow] = useState<Live<ConvInfo | null> | null>(null);
    useEffect(() => reads.conversation(conv, setNow), [reads, conv]);
    return { info: now?.data ?? null, missing: now?.data === null, error: now?.error ?? null };
};

/** How many messages a thread opens with and takes more at a time, and the most it keeps drawn. */
export const THREAD_PAGE = 40;
export const THREAD_MAX = 200;

export type Thread = {
    messages: MessageLine[];
    loading: boolean;
    error: string | null;
    hasEarlier: boolean;
    /** Newer messages are not drawn (the window was moved up to stay bounded): `latest` goes back to the end. */
    hasLater: boolean;
    /** What was asked for last (the first lines, `earlier`, `latest`) is not answered yet. */
    busy: boolean;
    /** A page's worth more, above what is drawn. Asked for where `hasEarlier` and not `busy`. */
    earlier: () => void;
    latest: () => void;
};

/**
 * A WINDOW ON ONE THREAD: its last `want` lines below the line numbered `below` (null: up to its newest), each page
 * of them a live query (../lib/chain.ts, backwards). It opens at the thread's end with a page's worth, grows by a
 * page's worth as the person scrolls up, and never holds more than `THREAD_MAX`: from there the window MOVES up by a
 * page's worth instead (its newest lines are no longer drawn), and `latest` brings it back to the end.
 *
 * A line that comes, a state that changes, a line that is deleted: the plugin answers the open pages, and what is
 * drawn follows. At the end the window stays at the end; moved up, it shows the same lines.
 */
export const useThread = (conv: Hex): Thread => {
    const { reads } = useChat();
    const [window, setWindow] = useState<{ want: number; below: number | null }>({ want: THREAD_PAGE, below: null });
    const open = useCallback<OpenPage<Numbered, number>>((size, before, tell) => reads.messages(conv, size, before, tell), [reads, conv]);
    const shown = useChain(open, window.want, 0, window.below, true);
    /** What is drawn answers the window that is asked for. */
    const settled = shown.of.want === window.want && shown.of.start === window.below;
    const held = useRef({ window, rows: shown.rows });
    held.current = { window, rows: shown.rows };

    const earlier = useCallback(() => {
        const { window, rows } = held.current;
        if (window.want < THREAD_MAX) return setWindow({ want: Math.min(THREAD_MAX, window.want + THREAD_PAGE), below: window.below });
        // THE BOUND: the window ends before what was the first of its last page's worth of lines.
        const first = rows?.[rows.length - THREAD_PAGE];
        if (first) setWindow({ want: THREAD_MAX, below: first.n });
    }, []);
    const latest = useCallback(() => setWindow({ want: THREAD_PAGE, below: null }), []);

    const messages = useMemo(() => (shown.rows ?? []).map((row) => row.line), [shown.rows]);
    return {
        messages,
        loading: shown.rows === null && shown.error === undefined,
        error: shown.error ?? null,
        hasEarlier: shown.more,
        hasLater: shown.of.start !== null,
        busy: !settled,
        earlier,
        latest,
    };
};
