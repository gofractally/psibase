import { createBrowserRouter } from "react-router-dom";

import { AboutPage } from "@/pages/about";
import { BridgePage, WalletPage } from "@/pages/home";
import { MoveIn } from "@/pages/move-in";
import { MoveOut } from "@/pages/move-out";
import { Receive } from "@/pages/receive";
import { RelayPage } from "@/pages/relay";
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
            // Three screens for three things: a person's own bitcoin, the
            // token the bridge holds for the account, and the Bitcoin
            // headers this network has.
            { path: "", element: <WalletPage /> },
            { path: "bridge", element: <BridgePage /> },
            { path: "relay", element: <RelayPage /> },
            { path: "about", element: <AboutPage /> },
            { path: "bridge/in", element: <MoveIn /> },
            { path: "bridge/out", element: <MoveOut /> },
            { path: "send", element: <Send /> },
            { path: "receive", element: <Receive /> },
            { path: "tx/:txid", element: <TransactionPage /> },
            { path: "settings", element: <SettingsPage /> },
            { path: "*", element: <WalletPage /> },
        ],
    },
]);
