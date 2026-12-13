// THE PAGE: who is signed in (the plugin's state), whether Chat is open
// for that account on this device (./keys.ts), and then the screens
// (./pages) over the plugin.
//
// Everything the page is given comes through `App`'s properties, so that
// the tests draw the same page over a plugin and an rtc module of their
// own.
import type { ClientPluginState } from "@psibase/common-lib";

import { useCallback, useEffect, useRef, useState } from "react";
import { type RouteObject, RouterProvider } from "react-router-dom";

import { ChatProvider, type DockPort } from "@/hooks/use-chat";
import { type Keys, PENDING_MS, openChat } from "@/keys";
import { ConversationPage } from "@/pages/conversation";
import { Gate, Starting } from "@/pages/gate";
import { InfoPage } from "@/pages/info";
import { NewGroup, NewMessage } from "@/pages/new";
import { Nothing, Shell } from "@/pages/shell";
import { SettingsPage } from "@/pages/settings";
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
            { path: "settings", element: <SettingsPage /> },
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
    /** This page is the top of its tab (common-lib `ownsTab`); false: it is in the dock's frame. */
    ownTab: boolean;
    /** The round of signing in, made by leaving for the network's sign-in page (a page of its own only). */
    onSignIn: () => void;
    /** The person pressed the one button of a request another app must decide (common-lib `proceed`). */
    onProceed: (hop: string) => void;
    /** Goes to Files (in the dock: the dock opens it; on a page of its own: a new tab). */
    openFiles: () => void;
    /** The dock this page is in (`DockPort`); null or absent: a page of its own. */
    dockPort?: DockPort | null;
};

const behindOf = (state: ClientPluginState): string =>
    state.status === "stale"
        ? `What is shown may be behind: ${state.reason || "the connection is being made again"}.`
        : state.status === "not live"
          ? `What is shown is not being kept current: ${state.reason}.`
          : "";

/**
 * WHO KNOCKED, while Chat is not open here: "X wants to write to you" and nothing else, because that is all a
 * knock says (it is sent where nothing could be sealed yet, so nothing was sent but this).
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
                    <strong>{account}</strong> wants to write to you.
                </p>
            ))}
        </aside>
    );
};

export const App = ({ plugin, rtc, router, ownTab, onSignIn, onProceed, openFiles, dockPort = null }: AppProps) => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    useEffect(() => plugin.onState(setState), [plugin]);
    /** Signed in: the account; nobody: ""; not known yet: undefined. */
    const user = state.status === "starting" ? undefined : state.user;

    // CHAT IS OPENED when the account is known, again when the plugin says its status changed (the vault locked,
    // or opened), and again when the session the page talked to is over (another account; the plugin started
    // again). Nobody is asked anything: `open` answers a state.
    const [opened, setFound] = useState<{ user: string; session: number; is: Keys } | null>(null);
    const [busy, setBusy] = useState(false);
    const [asked, setAsked] = useState(0);
    const running = useRef(false);
    const again = useRef(false);
    const check = useCallback(() => setAsked((n) => n + 1), []);
    useEffect(() => plugin.on("status", check), [plugin, check]);
    useEffect(() => plugin.onSession(check), [plugin, check]);
    useEffect(() => {
        if (user === undefined) return;
        if (running.current) return void (again.current = true);
        const session = state.session;
        if (!user) return setFound({ user, session, is: { kind: "signed-out" } });
        running.current = true;
        setBusy(true);
        void openChat(plugin).then((is) => {
            running.current = false;
            setBusy(false);
            setFound({ user, session, is });
            if (again.current) {
                again.current = false;
                check();
            }
        });
    }, [plugin, user, state.session, asked, check]);

    // (What was found for another account or an ended session is void.)
    const found = opened && opened.user === user && opened.session === state.session ? opened.is : null;
    // THE ACCOUNT'S KEY ROOTS ARE NOT ON THE NETWORK YET: the platform publishes them a moment after sign-in. Chat
    // is opened again by itself until they are; the person does nothing.
    const pending = found?.kind === "pending";
    useEffect(() => {
        if (!pending) return;
        const timer = setInterval(check, PENDING_MS);
        return () => clearInterval(timer);
    }, [pending, check]);

    if (user === undefined || !found) return <Starting />;
    if (found.kind !== "ready")
        return (
            <>
                {/* (Nobody signed in: the plugin is asked nothing.) */}
                {found.kind !== "signed-out" && <Knocks plugin={plugin} />}
                <Gate keys={found} user={user} ownTab={ownTab} busy={busy} onSignIn={onSignIn} onRetry={check} />
            </>
        );
    return (
        // (Everything below is drawn again from nothing for another account or session: what was read is void.)
        <ChatProvider key={`${user}.${state.session}`} plugin={plugin} user={user} rtc={rtc} ownTab={ownTab} behind={behindOf(state)} proceed={onProceed} openFiles={openFiles} dockPort={dockPort}>
            <RouterProvider router={router} />
        </ChatProvider>
    );
};
