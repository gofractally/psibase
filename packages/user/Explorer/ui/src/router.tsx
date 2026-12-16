import { Navigate, createBrowserRouter } from "react-router-dom";

import { AccountPage } from "@/pages/account";
import { BlockDetailPage } from "@/pages/block-detail";
import { BlocksPage } from "@/pages/blocks";
import { ConsensusPage } from "@/pages/consensus";
import { DashboardPage } from "@/pages/dashboard";
import { ForksPage } from "@/pages/forks";
import { MerkleEventsPage } from "@/pages/merkle-events";
import { MyDashboardPage } from "@/pages/me";
import { NetworkPage } from "@/pages/network";
import { NotFoundPage } from "@/pages/not-found";
import { ProvidersPage } from "@/pages/providers";
import { SearchPage } from "@/pages/search";
import { ServicesPage } from "@/pages/services";
import { TimeGapsPage } from "@/pages/time-gaps";

import { Layout } from "@/components/layout";

import { ProtectedRoute } from "@shared/components/protected-route";

import { leavingOnViewChange } from "@/lib/quiet";

export const router = createBrowserRouter([
    {
        path: "/",
        element: <Layout />,
        children: [
            { index: true, element: <DashboardPage /> },
            {
                path: "me",
                element: (
                    <ProtectedRoute>
                        <MyDashboardPage />
                    </ProtectedRoute>
                ),
            },
            { path: "blocks", element: <BlocksPage /> },
            { path: "blocks/:blockNum", element: <BlockDetailPage /> },
            { path: "merkle-events", element: <MerkleEventsPage /> },
            { path: "consensus", element: <ConsensusPage /> },
            { path: "forks", element: <ForksPage /> },
            { path: "time-gaps", element: <TimeGapsPage /> },
            { path: "providers", element: <ProvidersPage /> },
            {
                path: "producers",
                element: <Navigate to="/providers" replace />,
            },
            { path: "services", element: <ServicesPage /> },
            { path: "network", element: <NetworkPage /> },
            { path: "accounts/:name", element: <AccountPage /> },
            { path: "search", element: <SearchPage /> },
            { path: "*", element: <NotFoundPage /> },
        ],
    },
]);

// A field the person was in is left as the place changes (a browser's own list under it goes with the focus).
router.subscribe(leavingOnViewChange());
