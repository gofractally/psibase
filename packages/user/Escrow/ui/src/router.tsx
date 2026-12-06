import { createBrowserRouter } from "react-router-dom";

import { AgentsPage } from "@/pages/agents";
import { DealsPage } from "@/pages/deals";
import { NewDealPage } from "@/pages/new-deal";
import { TicketPage } from "@/pages/ticket";

import { Layout } from "@/components/layout";

// Every page is inside the layout, which shows the sign-in prompt, and
// nothing else, to a visitor who is not signed in.
export const router = createBrowserRouter([
    {
        path: "/",
        element: <Layout />,
        children: [
            { path: "", element: <DealsPage /> },
            { path: "new", element: <NewDealPage /> },
            { path: "agents", element: <AgentsPage /> },
            { path: "ticket/:id", element: <TicketPage /> },
            { path: "*", element: <DealsPage /> },
        ],
    },
]);
