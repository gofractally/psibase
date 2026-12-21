import { createBrowserRouter, Navigate } from "react-router-dom";

import { Layout } from "@/components/layout";
import { LoginGate } from "@/components/login-gate";

import { AccountsPage } from "@/pages/accounts";

function withGate(page: React.ReactNode) {
    return <LoginGate>{page}</LoginGate>;
}

// Accounts is where everyone lands, so it ships in the main bundle. Every
// other page is its own chunk, fetched the first time it is visited. Route
// `lazy` loads it before the navigation commits, so there is no loading flash
// and the view transition still runs.
export const router = createBrowserRouter([
    {
        path: "/",
        element: <Layout />,
        children: [
            { index: true, element: <Navigate to="/accounts" replace /> },
            { path: "accounts", element: <AccountsPage /> },
            {
                path: "swap",
                lazy: async () => {
                    const { SwapPage } = await import("@/pages/swap");
                    return { element: withGate(<SwapPage />) };
                },
            },
            {
                path: "accounts/:account",
                lazy: async () => {
                    const { AccountDetailPage } = await import(
                        "@/pages/account-detail"
                    );
                    return { element: withGate(<AccountDetailPage />) };
                },
            },
            {
                path: "history",
                lazy: async () => {
                    const { HistoryPage } = await import("@/pages/history");
                    return { element: withGate(<HistoryPage />) };
                },
            },
            {
                path: "payees",
                element: <Navigate to="/accounts?view=all" replace />,
            },
            {
                path: "settings",
                lazy: async () => {
                    const { SettingsPage } = await import("@/pages/settings");
                    return { element: withGate(<SettingsPage />) };
                },
            },
            {
                path: "invite",
                lazy: async () => {
                    const { InvitePage } = await import("@/pages/invite");
                    return { element: <InvitePage /> };
                },
            },
            {
                path: "pay/:id?",
                lazy: async () => {
                    const { PayPage } = await import("@/pages/pay");
                    return { element: withGate(<PayPage />) };
                },
            },
            {
                path: "groups/:id?",
                lazy: async () => {
                    const { GroupsPage } = await import("@/pages/groups");
                    return { element: withGate(<GroupsPage />) };
                },
            },
            {
                path: "requests",
                lazy: async () => {
                    const { RequestsPage } = await import("@/pages/requests");
                    return { element: withGate(<RequestsPage />) };
                },
            },
            {
                path: "tokens",
                lazy: async () => {
                    const { TokensPage } = await import("@/pages/tokens");
                    return { element: withGate(<TokensPage />) };
                },
            },
            {
                path: "trade",
                lazy: async () => {
                    const { PoliciesPage } = await import("@/pages/policies");
                    return { element: withGate(<PoliciesPage />) };
                },
            },
        ],
    },
]);
