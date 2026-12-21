import { useEffect, useState } from "react";
import { type RouteObject, createBrowserRouter } from "react-router-dom";

import { dock } from "@psibase/common-lib";

import { AddressesPage } from "@/pages/addresses";
import { DepositPage, WithdrawPage } from "@/pages/custody";
import { History } from "@/pages/history";
import { Home } from "@/pages/home";
import { InvoicePage } from "@/pages/invoice";
import { Issuer } from "@/pages/issuer";
import { PermissionRequestPage } from "@/pages/permission-request";
import { Receive } from "@/pages/receive";
import { Request } from "@/pages/request";
import { Send } from "@/pages/send";
import { SettingsPage } from "@/pages/settings";
import { TokenPage } from "@/pages/token";

import { Layout } from "@/components/layout";

import { leavingOnViewChange } from "@/lib/quiet";

/**
 * The approval page is a document of its own, /approve.html (see that
 * file). An address written without ".html" reaches this page instead, and
 * is sent on with what it asked for; nothing of the request is read here.
 */
// (On a page of its own: a replace on mount, to a document of this same
// origin: no other app's address, and nothing a press decided. In the dock
// a frame does not load another document by itself: the dock is asked to
// (`dock.go`), and what it says if it does not is shown.)
const ToApproval = () => {
    const [refused, setRefused] = useState("");
    useEffect(() => {
        const to = `/approve.html${window.location.search}`;
        if (window.parent === window) return void window.location.replace(to);
        dock.go(to).catch((e: unknown) => setRefused(e instanceof Error ? e.message : "That page was not opened here."));
    }, []);
    return refused ? <p role="alert">{refused}</p> : null;
};

// Every page but that one is inside the layout, which shows the sign-in
// prompt, and nothing else, to a visitor who is not signed in.
const routes: RouteObject[] = [
    { path: "/approve", element: <ToApproval /> },
    {
        path: "/",
        element: <Layout />,
        children: [
            { path: "", element: <Home /> },
            { path: "send", element: <Send /> },
            { path: "receive", element: <Receive /> },
            { path: "request", element: <Request /> },
            { path: "invoice", element: <InvoicePage /> },
            { path: "deposit", element: <DepositPage /> },
            { path: "withdraw", element: <WithdrawPage /> },
            {
                path: "permission-request",
                element: <PermissionRequestPage />,
            },
            { path: "history", element: <History /> },
            { path: "token", element: <TokenPage /> },
            { path: "token/:id", element: <TokenPage /> },
            { path: "token/:id/addresses", element: <AddressesPage /> },
            { path: "settings", element: <SettingsPage /> },
            { path: "issuer", element: <Issuer /> },
            { path: "*", element: <Home /> },
        ],
    },
];

/**
 * THE ROUTER IS MADE WHEN THE PAGE STARTS, NOT WHEN THIS FILE IS LOADED (main.tsx): making one reads the address,
 * writes to the tab's history and listens to it, and a page that is handing its tab to Home does none of that.
 */
export const makeRouter = () => {
    const router = createBrowserRouter(routes);
    // AS THE VIEW CHANGES the field the person was in is left: a list a browser drew over it (its saved accounts,
    // over Send's "To") goes with the focus, and the view that is left takes the field out of the page.
    router.subscribe(leavingOnViewChange());
    return router;
};
