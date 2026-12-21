import type { RouteObject } from "react-router-dom";

import { Layout } from "@/components/layout";
import { AboutScreen } from "@/screens/about";
import { BridgeScreen } from "@/screens/bridge";
import { RelayScreen } from "@/screens/relay";

/** The page's three places. (The site is served single-page: each is an address that can be opened by itself.) */
export const routes: RouteObject[] = [
    {
        path: "/",
        element: <Layout />,
        children: [
            { path: "", element: <BridgeScreen /> },
            { path: "relay", element: <RelayScreen /> },
            { path: "about", element: <AboutScreen /> },
            { path: "*", element: <BridgeScreen /> },
        ],
    },
];
