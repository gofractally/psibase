import { createBrowserRouter } from "react-router-dom";

import { Home } from "@/pages/home";
import { MoveIn } from "@/pages/move-in";
import { MoveOut } from "@/pages/move-out";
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
            // The same screen, at its Bridge part.
            { path: "bridge", element: <Home /> },
            { path: "bridge/in", element: <MoveIn /> },
            { path: "bridge/out", element: <MoveOut /> },
            { path: "send", element: <Send /> },
            { path: "receive", element: <Receive /> },
            { path: "tx/:txid", element: <TransactionPage /> },
            { path: "settings", element: <SettingsPage /> },
            { path: "*", element: <Home /> },
        ],
    },
]);
