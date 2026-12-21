// THE PAGE: who is signed in (the plugin's state), how the account's chat
// identity stands (a live query, ./reads.ts), the account's chat key
// (./identity.ts), and then the screens (./pages) over the plugin.
//
// Everything the page is given comes through `App`'s properties, so that
// the tests draw the same page over a plugin, live queries, a seed store
// and an rtc module of their own.
import type { ClientPluginState } from "@psibase/common-lib";

import { useCallback, useEffect, useRef, useState } from "react";
import { type RouteObject, RouterProvider } from "react-router-dom";

import { ChatProvider } from "@/hooks/use-chat";
import { type Identity, type Memo, type SeedStore, bootstrap, publishThisDevice } from "@/identity";
import { ConversationPage, Opened } from "@/pages/conversation";
import { Gate, Starting } from "@/pages/gate";
import { InfoPage } from "@/pages/info";
import { NewGroup, NewMessage } from "@/pages/new";
import { RoomPage, RoomsOnly } from "@/pages/room";
import { RoomInfoPage } from "@/pages/room-info";
import { FindRooms, NewRoom } from "@/pages/rooms";
import { Broken, Nothing, Shell } from "@/pages/shell";
import type { ChatPlugin } from "@/plugin";
import type { ChatReads, Live, Standing } from "@/reads";
import type { Rooms } from "@/rooms";
import type { Rtc } from "@/rtc/types";

/** The addresses: `/` the list (and, wide, the list beside what is open), a conversation, its sheet, the two "new". */
export const routes: RouteObject[] = [
    {
        path: "/",
        element: <Shell />,
        // WHATEVER THROWS WHILE A ROUTE IS DRAWN is said in this page's own words (`Broken`), never on the router's
        // screen: here for the frame itself, and below for what the frame holds.
        errorElement: <Broken />,
        children: [
            {
                // (No address of its own.) What throws in the pane beside the list is said in that pane: the list stays.
                errorElement: <Broken />,
                children: [
                    { path: "", element: <Nothing /> },
                    { path: "new", element: <NewMessage /> },
                    { path: "new-group", element: <NewGroup /> },
                    {
                        path: "c/:conv",
                        element: <Opened />,
                        children: [
                            { path: "", element: <ConversationPage /> },
                            { path: "info", element: <InfoPage /> },
                        ],
                    },
                    {
                        // PUBLIC ROOMS: drawn only where the page was given rooms; to the page a node serves these
                        // are addresses it does not know.
                        element: <RoomsOnly />,
                        children: [
                            { path: "rooms", element: <FindRooms /> },
                            { path: "new-room", element: <NewRoom /> },
                            { path: "r/:handle", element: <RoomPage /> },
                            { path: "r/:handle/info", element: <RoomInfoPage /> },
                        ],
                    },
                    { path: "*", element: <Nothing /> },
                ],
            },
        ],
    },
];

export type Router = Parameters<typeof RouterProvider>[0]["router"];

export type AppProps = {
    plugin: ChatPlugin;
    /** The page's live queries (./reads.ts): ./reads-live.ts opens them on the plugin. */
    reads: ChatReads;
    rtc: Rtc;
    router: Router;
    /** Where the account's chat seed is kept (./identity.ts `vaultSeedStore`). */
    seeds: (account: string) => SeedStore;
    /** The person pressed the one button of a request another app must decide (common-lib `proceed`). */
    onProceed: (hop: string) => void;
    /** Public rooms (./rooms.ts). Only the page on made-up data is given any: the page a node serves draws none. */
    rooms?: Rooms;
};

/** Why what is shown may be behind, for the mark that says so (pages/shell.tsx); "": the plugin says it is current. */
const behindOf = (state: ClientPluginState): string =>
    state.status === "stale"
        ? `What is shown may be behind: ${state.reason || "the connection is being made again"}.`
        : state.status === "not live"
          ? `What is shown is not being kept current: ${state.reason}.`
          : "";

/**
 * WHO KNOCKED, for an account that has no chat key yet: "X wants to write to you" and nothing else, because that
 * is all a knock says (nothing can be sealed to an account without a key, so nothing was sent but this).
 */
const Knocks = ({ from }: { from: string[] }) => {
    if (from.length === 0) return null;
    return (
        <aside className="knocks" role="status" data-knocks={from.join(" ")}>
            {from.map((account) => (
                <p key={account}>
                    <strong>{account}</strong> wants to write to you. Set up Chat on this device to read it.
                </p>
            ))}
        </aside>
    );
};

export const App = ({ plugin, reads, rtc, router, seeds, onProceed, rooms }: AppProps) => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    useEffect(() => plugin.onState(setState), [plugin]);
    /** Signed in: the account; nobody: ""; not known yet: undefined. */
    const user = state.status === "starting" ? undefined : state.user;

    // HOW THE ACCOUNT STANDS (./reads.ts `Standing`): ONE LIVE QUERY for as long as somebody is signed in, opened anew
    // for another account and when the session the page talked to is over. The plugin answers it at once and again
    // whenever the answer is another; the page asks nothing a second time. (Nobody signed in: nothing is opened.)
    const [stood, setStood] = useState<{ of: string; now: Live<Standing> } | null>(null);
    const [turn, setTurn] = useState(0);
    const of = `${user}.${state.session}.${turn}`;
    useEffect(() => {
        if (!user) return;
        return reads.standing((now) => setStood({ of, now }));
    }, [reads, user, of]);
    // (What was said to another account, session or opening is void.)
    const standing = stood && stood.of === of ? stood.now : null;
    const stands = standing?.data?.status ?? null;
    const latest = useRef(stands);
    latest.current = stands;
    /** What of the standing the chat key depends on: work that waits for a transaction comes and goes without it. */
    const keyed = stands ? `${stands.unlocked}.${stands.published}.${stands.mismatch}.${stands.key_version}` : "";

    // THE CHAT KEY: looked at when the account's standing is known, and again whenever it stands otherwise.
    const [identity, setIdentity] = useState<{ user: string; session: number; is: Identity } | null>(null);
    const [busy, setBusy] = useState(false);
    const [asked, setAsked] = useState(0);
    const running = useRef(false);
    /** What this page remembers of each account's key between two checks (./identity.ts `Memo`). */
    const memos = useRef(new Map<string, Memo>());
    const again = useRef(false);
    /**
     * THE PERSON PUT FILES' QUESTION OFF (the account and session it was for): nothing asks it again but their own
     * press. (A check asks Files to write, and in the dock that IS the question, over this page: one that another
     * standing of the account starts would put it back up the moment they said "Not now".)
     */
    const putOff = useRef("");
    const check = useCallback(() => setAsked((n) => n + 1), []);
    const askAgain = useCallback(() => {
        putOff.current = "";
        check();
    }, [check]);
    useEffect(() => {
        if (user === undefined) return;
        if (running.current) return void (again.current = true);
        const session = state.session;
        if (!user) return setIdentity({ user, session, is: { kind: "signed-out" } });
        const now = latest.current;
        if (!now) return;
        if (putOff.current === `${user}.${session}`) return;
        running.current = true;
        setBusy(true);
        let memo = memos.current.get(user);
        if (!memo) memos.current.set(user, (memo = {}));
        void bootstrap(plugin, now, seeds(user), memo).then((is) => {
            running.current = false;
            setBusy(false);
            setIdentity({ user, session, is });
            putOff.current = is.kind === "grant" ? `${user}.${session}` : "";
            if (again.current) {
                again.current = false;
                check();
            }
        });
    }, [plugin, seeds, user, state.session, asked, keyed, check]);

    // (What was found for another account or an ended session is void.)
    const found = identity && identity.user === user && identity.session === state.session ? identity.is : null;
    if (user === undefined) return <Starting />;
    if (!found) {
        // The plugin did not say how the account stands: said in its words, with the one button that opens the query anew.
        if (standing?.error === undefined) return <Starting />;
        const nothing = () => undefined;
        return <Gate identity={{ kind: "error", text: standing.error }} user={user} busy={false} onRetry={() => setTurn((n) => n + 1)} onSetup={nothing} onProceed={onProceed} onPublish={nothing} />;
    }
    if (found.kind !== "ready")
        return (
            <>
                {/* (Nobody signed in: the plugin is asked nothing.) */}
                {found.kind !== "signed-out" && <Knocks from={standing?.data?.knocks ?? []} />}
            <Gate
                identity={found}
                user={user}
                busy={busy}
                onRetry={askAgain}
                onSetup={() => {
                    // THE PRESS a first key waits for (./identity.ts `Memo.setup`): it is made, saved and published now.
                    let memo = memos.current.get(user);
                    if (!memo) memos.current.set(user, (memo = {}));
                    memo.setup = true;
                    askAgain();
                }}
                onProceed={onProceed}
                onPublish={() => {
                    // (One thing at a time about the key: a check the plugin asks for meanwhile is made after this.)
                    const now = latest.current;
                    if (running.current || !now) return;
                    running.current = true;
                    setBusy(true);
                    const session = state.session;
                    void publishThisDevice(plugin, now, seeds(user), memos.current.get(user)).then((is) => {
                        running.current = false;
                        setBusy(false);
                        setIdentity({ user, session, is });
                        if (again.current) {
                            again.current = false;
                            check();
                        }
                    });
                }}
            />
            </>
        );
    return (
        // (Everything below is drawn again from nothing for another account or session: what was read is void.)
        <ChatProvider key={`${user}.${state.session}`} plugin={plugin} reads={reads} user={user} rtc={rtc} behind={behindOf(state)} owed={stands?.pending ?? 0} proceed={onProceed} rooms={rooms ?? null}>
            <RouterProvider router={router} />
        </ChatProvider>
    );
};
