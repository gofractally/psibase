// The plugin, as the page's components reach it: who is signed in, the
// carriers' module, whether the frame is a phone's width, the people the
// account knows (for a face in the list), the calls the plugin told of,
// and the reads every screen makes: the list of conversations, one
// conversation's facts, one thread.
//
// NOTHING IS KEPT HERE THAT THE PLUGIN DOES NOT SAY: every list is read
// again when the plugin's `changed` says so, a page at a time, with the
// plugin's own cursors.
import { type ReactNode, createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";

import { type CallLine, type ChatPlugin, type Connection, type ConvInfo, type ConvLine, type Edge, type EventName, type Events, type Hex, type MessageLine, type Page, type Person, first, last, why } from "@/plugin";
import { type RingPort, dockRinger } from "@/rtc/dock-ring";
import { MediaRefused, type MediaRefusal, type Rtc } from "@/rtc/types";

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
    /** The account signed in (this is only drawn for one). */
    user: string;
    rtc: Rtc;
    narrow: boolean;
    /** This page is the top of its tab; false: it is in the dock's frame. */
    ownTab: boolean;
    /** A sentence when what the plugin answers may be behind; "": it is current. */
    behind: string;
    /** What Contacts and Profiles say of an account the user knows; undefined: not one of them (or not read yet). */
    person: (account: string) => Person | undefined;
    /** The calls the plugin told of that are not over and dismissed, the newest last. */
    calls: CallLine[];
    dismissCall: (call: Hex) => void;
    /**
     * THE CALL BUTTONS. The microphone (and the camera) is asked for in the press; where it cannot be had the
     * typed reason is `refused` (a screen says it, and how to allow it), and no call was started. Any other
     * failure is thrown, to be said where the button is.
     */
    startCall: (conv: Hex, video: boolean) => Promise<void>;
    acceptCall: (call: Hex, video: boolean) => Promise<void>;
    setCamera: (call: Hex, on: boolean) => Promise<void>;
    refused: { kind: MediaRefusal; video: boolean } | null;
    dismissRefused: () => void;
    /** The call's own screen is shown (false: the bar that leads back to it). */
    callShown: boolean;
    showCall: (shown: boolean) => void;
    lookup: Lookup;
    setLookup: (lookup: Lookup) => void;
    /** The one button of a request another app must decide, on a page of its own (common-lib `proceed`). */
    proceed: (hop: string) => void;
    /** Goes to Files, where the room an app has is the person's to give. */
    openFiles: () => void;
    /** The dock this page is in; null: a page of its own. */
    dockPort: DockPort | null;
};

/**
 * WHAT ONLY THE PERSON MAY ALLOW, IN THE DOCK'S SETTINGS. No app has the camera and microphone, or is reached while
 * its page is closed, until the person turns it on there for that app. The page cannot turn either on: it says
 * plainly what is off and asks the dock to show its Settings.
 */
export type DockPort = {
    /** Asks the dock to show its Settings (inside the person's press). */
    settings(): void;
    /** Whether the account lets Chat be reached while it is closed. */
    reachesClosed(): Promise<boolean>;
    /** Whether the account lets Chat ring it through the dock (`dock.ring.allowed`). */
    ringAllowed(): Promise<boolean>;
    /** The dock's ring, for a call that comes in while this page is not shown (rtc/dock-ring.ts). */
    ring: RingPort;
    /** Told whenever the page is shown or hidden (`dock.onVisibility`). Returns how to stop. */
    onVisibility(handler: (visible: boolean) => void): () => void;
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
    user,
    rtc,
    ownTab,
    behind,
    proceed,
    openFiles,
    dockPort = null,
    children,
}: {
    plugin: ChatPlugin;
    user: string;
    rtc: Rtc;
    ownTab: boolean;
    behind: string;
    proceed: (hop: string) => void;
    openFiles: () => void;
    dockPort?: DockPort | null;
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

    // (Only a call that ENDED is ever taken off the screen: a group's call that was left and joined again has the
    // same id, and the line that said it ended must not take the call that is on with it.)
    const dismissCall = useCallback((call: Hex) => setCalls((had) => had.filter((c) => c.call !== call || c.state !== "ended")), []);
    const [refused, setRefused] = useState<Chat["refused"]>(null);
    const [callShown, showCall] = useState(true);
    const dismissRefused = useCallback(() => setRefused(null), []);
    const media = useCallback(async (run: () => Promise<unknown>) => {
        setRefused(null);
        try {
            await run();
        } catch (error) {
            if (!(error instanceof MediaRefused)) throw error;
            setRefused({ kind: error.kind, video: error.video });
        }
    }, []);
    const startCall = useCallback((conv: Hex, video: boolean) => media(() => rtc.startCall(conv, video).then(() => showCall(true))), [rtc, media]);
    const acceptCall = useCallback((call: Hex, video: boolean) => media(() => rtc.accept(call, video).then(() => showCall(true))), [rtc, media]);
    const setCamera = useCallback((call: Hex, on: boolean) => media(() => rtc.setCamera(call, on)), [rtc, media]);
    // A CALL THAT RINGS IN WHILE THIS PAGE IS NOT SHOWN RINGS IN THE DOCK (rtc/dock-ring.ts), where the person lets it.
    const ringer = useMemo(() => (dockPort ? dockRinger({ port: dockPort.ring, accept: (call, video) => acceptCall(call, video), decline: (call) => rtc.decline(call).catch(() => undefined) }) : undefined), [dockPort, acceptCall, rtc]);
    const callsNow = useRef(calls);
    callsNow.current = calls;
    useEffect(() => ringer?.see(calls), [ringer, calls]);
    useEffect(() => dockPort?.onVisibility(() => ringer?.see(callsNow.current)), [dockPort, ringer]);
    useEvent(plugin, "call", ({ info: line }) => {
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
    useEffect(() => {
        void plugin.call("status", {}).then(
            (status) => status.pending > 0 && sync.current(),
            () => undefined,
        );
    }, [plugin]);

    // The carriers, for as long as the page is shown as this account.
    useEffect(() => rtc.start(plugin, user), [rtc, plugin, user]);

    const chat = useMemo<Chat>(
        () => ({ plugin, user, rtc, narrow, ownTab, behind, person: (account) => people.get(account), calls, dismissCall, startCall, acceptCall, setCamera, refused, dismissRefused, callShown, showCall, lookup, setLookup, proceed, openFiles, dockPort }),
        [plugin, user, rtc, narrow, ownTab, behind, people, calls, dismissCall, startCall, acceptCall, setCamera, refused, dismissRefused, callShown, lookup, proceed, openFiles, dockPort],
    );
    return <Context.Provider value={chat}>{children}</Context.Provider>;
};

// ------------------------------------------------------------------ reads

/** The most rows asked for in one page. */
const MAX_PAGE = 100;

/** The first `want` rows of a connection, a page at a time. */
const readFirst = async <T,>(read: (page: Page) => Promise<Connection<T>>, want: number) => {
    let edges: Edge<T>[] = [];
    let after: string | null = null;
    let more = false;
    for (;;) {
        const page: Connection<T> = await read(first(Math.min(MAX_PAGE, want - edges.length), after));
        edges = [...edges, ...page.edges];
        more = page.pageInfo.hasNextPage;
        after = page.pageInfo.endCursor || page.edges.at(-1)?.cursor || null;
        if (!more || !page.edges.length || !after || edges.length >= want) break;
    }
    return { edges, more };
};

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

const LIST_PAGE = 50;

export type Conversations = {
    lines: ConvLine[];
    loading: boolean;
    error: string | null;
    hasMore: boolean;
    more: () => void;
};

/** The conversations, in the plugin's order (newest first): read again at every `changed`. */
export const useConversations = (): Conversations => {
    const { plugin } = useChat();
    const [lines, setLines] = useState<ConvLine[] | null>(null);
    const [hasMore, setHasMore] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [version, setVersion] = useState(0);
    const want = useRef(LIST_PAGE);
    const reading = useRef(0);
    useEvent(plugin, "changed", () => setVersion((n) => n + 1));
    useEffect(() => {
        const mine = ++reading.current;
        readFirst((page) => plugin.call("conversations", { page }), want.current).then(
            ({ edges, more }) => {
                if (mine !== reading.current) return;
                setLines(edges.map((edge) => edge.node));
                setHasMore(more);
                setError(null);
            },
            (failure) => mine === reading.current && setError(why(failure)),
        );
    }, [plugin, version]);
    const more = useCallback(() => {
        want.current += LIST_PAGE;
        setVersion((n) => n + 1);
    }, []);
    return { lines: lines ?? [], loading: lines === null && !error, error, hasMore, more };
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
