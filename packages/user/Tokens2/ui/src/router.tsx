import { createBrowserRouter } from "react-router-dom";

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

// Every page is inside the layout, which shows the sign-in prompt, and
// nothing else, to a visitor who is not signed in.
export const router = createBrowserRouter([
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
            { path: "token/:id", element: <TokenPage /> },
            { path: "settings", element: <SettingsPage /> },
            { path: "issuer", element: <Issuer /> },
            { path: "*", element: <Home /> },
        ],
    },
]);
