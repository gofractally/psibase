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
    const check = useCallback(() => setAsked((n) => n + 1), []);
    useEffect(() => plugin.on("status", check), [plugin, check]);
    useEffect(() => plugin.onSession(check), [plugin, check]);
    useEffect(() => {
        if (user === undefined) return;
        if (running.current) return void (again.current = true);
        const session = state.session;
        if (!user) return setIdentity({ user, session, is: { kind: "signed-out" } });
        running.current = true;
        setBusy(true);
        let memo = memos.current.get(user);
        if (!memo) memos.current.set(user, (memo = {}));
        void bootstrap(plugin, seeds(user), memo).then((is) => {
            running.current = false;
            setBusy(false);
            setIdentity({ user, session, is });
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
            <Gate
                identity={found}
                user={user}
                ownTab={ownTab}
                busy={busy}
                onSignIn={onSignIn}
                onRetry={check}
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
        );
    return (
        // (Everything below is drawn again from nothing for another account or session: what was read is void.)
        <ChatProvider key={`${user}.${state.session}`} plugin={plugin} user={user} rtc={rtc} ownTab={ownTab} behind={behindOf(state)}>
            <RouterProvider router={router} />
        </ChatProvider>
    );
};
