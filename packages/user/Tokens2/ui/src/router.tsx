import { createBrowserRouter } from "react-router-dom";

import { Balances } from "@/pages/balances";
import { History } from "@/pages/history";
import { Issuer } from "@/pages/issuer";
import { Receive } from "@/pages/receive";
import { Send } from "@/pages/send";
import { SettingsPage } from "@/pages/settings";
import { SubAccounts } from "@/pages/sub-accounts";
import { TokenPage } from "@/pages/token";

import { Layout } from "@/components/layout";

// Every page is inside the layout, which shows the sign-in prompt, and
// nothing else, to a visitor who is not signed in.
export const router = createBrowserRouter([
    {
        path: "/",
        element: <Layout />,
        children: [
            { path: "", element: <Balances /> },
            { path: "send", element: <Send /> },
            { path: "receive", element: <Receive /> },
            { path: "history", element: <History /> },
            { path: "token/:id", element: <TokenPage /> },
            { path: "subs", element: <SubAccounts /> },
            { path: "settings", element: <SettingsPage /> },
            { path: "issuer", element: <Issuer /> },
            { path: "*", element: <Balances /> },
        ],
    },
]);
