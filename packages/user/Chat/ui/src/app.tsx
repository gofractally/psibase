// THE PAGE: who is signed in (the plugin's state), the account's chat key
// (./identity.ts), and then the screens (./pages) over the plugin.
//
// Everything the page is given comes through `App`'s properties, so that
// the tests draw the same page over a plugin, a seed store and an rtc
// module of their own.
import type { ClientPluginState } from "@psibase/common-lib";

import { useCallback, useEffect, useRef, useState } from "react";
import { type RouteObject, RouterProvider } from "react-router-dom";

import { ChatProvider } from "@/hooks/use-chat";
import { type Identity, type Memo, type SeedStore, bootstrap, publishThisDevice } from "@/identity";
import { ConversationPage } from "@/pages/conversation";
import { Gate, Starting } from "@/pages/gate";
import { InfoPage } from "@/pages/info";
import { NewGroup, NewMessage } from "@/pages/new";
import { Nothing, Shell } from "@/pages/shell";
import type { ChatPlugin } from "@/plugin";
import type { Rtc } from "@/rtc/types";

/** The addresses: `/` the list (and, wide, the list beside what is open), a conversation, its sheet, the two "new". */
export const routes: RouteObject[] = [
    {
        path: "/",
        element: <Shell />,
        children: [
            { path: "", element: <Nothing /> },
            { path: "new", element: <NewMessage /> },
            { path: "new-group", element: <NewGroup /> },
            { path: "c/:conv", element: <ConversationPage /> },
            { path: "c/:conv/info", element: <InfoPage /> },
            { path: "*", element: <Nothing /> },
        ],
    },
];

export type Router = Parameters<typeof RouterProvider>[0]["router"];

export type AppProps = {
    plugin: ChatPlugin;
    rtc: Rtc;
    router: Router;
    /** Where the account's chat seed is kept (./identity.ts `vaultSeedStore`). */
    seeds: (account: string) => SeedStore;
    /** This page is the top of its tab (common-lib `ownsTab`); false: it is in the dock's frame. */
    ownTab: boolean;
    /** The round of signing in, made by leaving for the network's sign-in page (a page of its own only). */
    onSignIn: () => void;
    /** The person pressed the one button of a request another app must decide (common-lib `proceed`). */
    onProceed: (hop: string) => void;
};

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
const Knocks = ({ plugin }: { plugin: ChatPlugin }) => {
    const [from, setFrom] = useState<string[]>([]);
    useEffect(() => {
        const read = () => void plugin.call("knocks", {}).then(setFrom, () => undefined);
        read();
        return plugin.on("knock", read);
    }, [plugin]);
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

export const App = ({ plugin, rtc, router, seeds, ownTab, onSignIn, onProceed }: AppProps) => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    useEffect(() => plugin.onState(setState), [plugin]);
    /** Signed in: the account; nobody: ""; not known yet: undefined. */
    const user = state.status === "starting" ? undefined : state.user;

    // THE CHAT KEY: asked for when the account is known, again when the plugin says its status changed, and again
    // when the session the page talked to is over (another account; the plugin started again).
    const [identity, setIdentity] = useState<{ user: string; session: number; is: Identity } | null>(null);
    const [busy, setBusy] = useState(false);
    const [asked, setAsked] = useState(0);
    const running = useRef(false);
    /** What this page remembers of each account's key between two checks (./identity.ts `Memo`). */
    const memos = useRef(new Map<string, Memo>());
    const again = useRef(false);
    /**
     * THE PERSON PUT FILES' QUESTION OFF (the account and session it was for): nothing asks it again but their own
     * press. (A check asks Files to write, and in the dock that IS the question, over this page: one that the
     * plugin's `status` event starts would put it back up the moment they said "Not now".)
     */
    const putOff = useRef("");
    const check = useCallback(() => setAsked((n) => n + 1), []);
    const askAgain = useCallback(() => {
        putOff.current = "";
        check();
    }, [check]);
    useEffect(() => plugin.on("status", check), [plugin, check]);
    useEffect(() => plugin.onSession(check), [plugin, check]);
    useEffect(() => {
        if (user === undefined) return;
        if (running.current) return void (again.current = true);
        const session = state.session;
        if (!user) return setIdentity({ user, session, is: { kind: "signed-out" } });
        if (putOff.current === `${user}.${session}`) return;
        running.current = true;
        setBusy(true);
        let memo = memos.current.get(user);
        if (!memo) memos.current.set(user, (memo = {}));
        void bootstrap(plugin, seeds(user), memo).then((is) => {
            running.current = false;
            setBusy(false);
            setIdentity({ user, session, is });
            putOff.current = is.kind === "grant" ? `${user}.${session}` : "";
            if (again.current) {
                again.current = false;
                check();
            }
        });
    }, [plugin, seeds, user, state.session, asked, check]);

    // (What was found for another account or an ended session is void.)
    const found = identity && identity.user === user && identity.session === state.session ? identity.is : null;
    if (user === undefined || !found) return <Starting />;
    if (found.kind !== "ready")
        return (
            <>
                {/* (Nobody signed in: the plugin is asked nothing.) */}
                {found.kind !== "signed-out" && <Knocks plugin={plugin} />}
            <Gate
                identity={found}
                user={user}
                ownTab={ownTab}
                busy={busy}
                onSignIn={onSignIn}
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
                    if (running.current) return;
                    running.current = true;
                    setBusy(true);
                    const session = state.session;
                    void publishThisDevice(plugin, seeds(user), memos.current.get(user)).then((is) => {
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
        <ChatProvider key={`${user}.${state.session}`} plugin={plugin} user={user} rtc={rtc} ownTab={ownTab} behind={behindOf(state)} proceed={onProceed}>
            <RouterProvider router={router} />
        </ChatProvider>
    );
};
