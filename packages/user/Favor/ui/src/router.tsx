import { createBrowserRouter, Navigate } from "react-router-dom";

import { Layout } from "@/components/layout";
import { LoginGate } from "@/components/login-gate";
import { InvitePage } from "@/pages/invite";

import { AccountDetailPage } from "@/pages/account-detail";
import { AccountsPage } from "@/pages/accounts";
import { HistoryPage } from "@/pages/history";
import { PayeesPage } from "@/pages/payees";
import { PoliciesPage } from "@/pages/policies";
import { RequestsPage } from "@/pages/requests";
import { SwapPage } from "@/pages/swap";
import { TokensPage } from "@/pages/tokens";

function withGate(page: React.ReactNode) {
    return <LoginGate>{page}</LoginGate>;
}

export const router = createBrowserRouter([
    {
        path: "/",
        element: <Layout />,
        children: [
            { index: true, element: <Navigate to="/accounts" replace /> },
            { path: "accounts", element: withGate(<AccountsPage />) },
            { path: "swap", element: withGate(<SwapPage />) },
            { path: "network", element: <Navigate to="/accounts" replace /> },
            {
                path: "accounts/:account",
                element: withGate(<AccountDetailPage />),
            },
            { path: "history", element: withGate(<HistoryPage />) },
            { path: "payees", element: withGate(<PayeesPage />) },
            { path: "invites", element: <Navigate to="/accounts" replace /> },
            { path: "invite", element: <InvitePage /> },
            { path: "requests", element: withGate(<RequestsPage />) },
            { path: "tokens", element: withGate(<TokensPage />) },
            { path: "cash", element: <Navigate to="/tokens" replace /> },
            { path: "trade", element: withGate(<PoliciesPage />) },
            { path: "policies", element: <Navigate to="/trade" replace /> },
            { path: "relays", element: <Navigate to="/swap#pools" replace /> },
            { path: "assets", element: <Navigate to="/accounts" replace /> },
        ],
    },
]);
