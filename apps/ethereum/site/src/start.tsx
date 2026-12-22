// THE PAGE ITSELF: everything the Ethereum app's page draws and asks starts
// in `start`. This file is loaded by main.tsx, and only where the page may
// run (in Home's frame, or on a host with no network above it); opened at
// the app's own address it is never fetched.
//
// It is the one file of the page that reaches for the supervisor and for
// Home: the app's client plugin, who is signed in, when the person comes
// back to the page, where the client's own pages for the vault are, and
// Home's question about hosts, all by the page library. The screens are
// given them (hooks/use-session.ts).
import { StrictMode, useEffect, useMemo, useState } from "react";
import { createRoot } from "react-dom/client";
import { RouterProvider, createBrowserRouter } from "react-router-dom";

import { account, appAddressInDock, clientPlugin, dock, siblingUrl } from "@psibase/common-lib";

import { type Session, SessionContext } from "@/hooks/use-session";
import { askHome } from "@/lib/ask-home";
import type { EthPlugin, Methods } from "@/lib/plugin";
import { vaultPages } from "@/lib/vault-pages";

import { routes } from "./routes";
import "./styles.css";

/** Who is signed in, as the page library says it: undefined until it has; null for nobody. */
const useAccount = (): string | null | undefined => {
    const [who, setWho] = useState<string | null | undefined>(undefined);
    useEffect(() => {
        let shown = true;
        const told = (name: string | null) => void (shown && setWho(name));
        account.on("change", told);
        void account.ready.then((first) => shown && setWho(first ?? null));
        return () => {
            shown = false;
            account.off("change", told);
        };
    }, []);
    return who;
};

/** Told when the page is shown to the person again (the library's word: in Home, this app in front and the tab seen). */
const onFront = (handler: () => void) => dock.onVisibility((visible) => void (visible && handler()));
/** Another app's origin on this network; this app's address in Home for a place of its own. */
const pages = vaultPages({ origin: (app) => siblingUrl(null, app, null), inHome: (path) => appAddressInDock(path) });

const Page = ({ plugin, router }: { plugin: EthPlugin; router: ReturnType<typeof createBrowserRouter> }) => {
    const who = useAccount();
    const session = useMemo<Session>(
        () => ({
            plugin,
            account: who,
            signIn: { href: account.links.signIn(), go: () => void account.signIn() },
            onFront,
            vaultPages: pages,
            // (Home's question for a list of hosts, where the library has it: lib/ask-home.ts.)
            askHosts: askHome(dock.hosts),
        }),
        [plugin, who],
    );
    return (
        <SessionContext.Provider value={session}>
            <RouterProvider router={router} future={{ v7_startTransition: true }} />
        </SessionContext.Provider>
    );
};

/** Draws the page into its element. */
export const start = () =>
    createRoot(document.getElementById("root")!).render(
        <StrictMode>
            <Page plugin={clientPlugin<Methods>()} router={createBrowserRouter(routes)} />
        </StrictMode>,
    );
