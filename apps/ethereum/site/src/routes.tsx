import type { RouteObject } from "react-router-dom";

import { Layout } from "@/components/layout";
import { AboutScreen } from "@/screens/about";
import { BridgeScreen } from "@/screens/bridge";
import { RelayScreen } from "@/screens/relay";
import { SettingsScreen } from "@/screens/settings";
import { WalletScreen } from "@/screens/wallet";

/** The page's four places, and About. (The site is served single-page: each is an address that can be opened by itself.) */
export const routes: RouteObject[] = [
    {
        path: "/",
        element: <Layout />,
        children: [
            { path: "", element: <WalletScreen /> },
            { path: "bridge", element: <BridgeScreen /> },
            { path: "relay", element: <RelayScreen /> },
            { path: "settings", element: <SettingsScreen /> },
            { path: "about", element: <AboutScreen /> },
            { path: "*", element: <WalletScreen /> },
        ],
    },
];
