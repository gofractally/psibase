import { createBrowserRouter } from "react-router-dom";

import { Home } from "@/pages/home";
import { Receive } from "@/pages/receive";
import { Send } from "@/pages/send";
import { SettingsPage } from "@/pages/settings";
import { TransactionPage } from "@/pages/transaction";

import { Layout } from "@/components/layout";

// Every page is inside the layout, which shows the sign-in, create-vault or
// unlock prompt instead of a page until the keys can be used.
export const router = createBrowserRouter([
    {
        path: "/",
        element: <Layout />,
        children: [
            { path: "", element: <Home /> },
            { path: "send", element: <Send /> },
            { path: "receive", element: <Receive /> },
            { path: "tx/:txid", element: <TransactionPage /> },
            { path: "settings", element: <SettingsPage /> },
            { path: "*", element: <Home /> },
        ],
    },
]);
