import { createBrowserRouter } from "react-router-dom";

import { BlockDetailPage } from "@/pages/block-detail";
import { BlocksPage } from "@/pages/blocks";
import { ConsensusPage } from "@/pages/consensus";
import { DashboardPage } from "@/pages/dashboard";
import { ForksPage } from "@/pages/forks";
import { MerkleEventsPage } from "@/pages/merkle-events";
import { NetworkPage } from "@/pages/network";
import { NotFoundPage } from "@/pages/not-found";
import { SearchPage } from "@/pages/search";
import { TimeGapsPage } from "@/pages/time-gaps";

import { Layout } from "@/components/layout";

import { leavingOnViewChange } from "@/lib/quiet";

export const router = createBrowserRouter([
    {
        path: "/",
        element: <Layout />,
        children: [
            { index: true, element: <DashboardPage /> },
            { path: "blocks", element: <BlocksPage /> },
            { path: "blocks/:blockNum", element: <BlockDetailPage /> },
            { path: "merkle-events", element: <MerkleEventsPage /> },
            { path: "consensus", element: <ConsensusPage /> },
            { path: "forks", element: <ForksPage /> },
            { path: "time-gaps", element: <TimeGapsPage /> },
            { path: "network", element: <NetworkPage /> },
            { path: "search", element: <SearchPage /> },
            { path: "*", element: <NotFoundPage /> },
        ],
    },
]);

// A field the person was in is left as the place changes (a browser's own list under it goes with the focus).
router.subscribe(leavingOnViewChange());
