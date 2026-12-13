import {
    Activity,
    FileText,
    HeartPulse,
    LayoutDashboard,
    Network,
    Package,
    Settings,
} from "lucide-react";
import { Navigate, Route, Routes } from "react-router-dom";

import App from "./app";
import { ConfigurationPage } from "./configuration/configuration-page";
import { HealthPage } from "./health/health-page";
import { useClaimable } from "./hooks/use-claimable";
import { useStatuses } from "./hooks/use-statuses";
import { Layout } from "./layout";
import { LogsPage } from "./log/logs-page";
import { ClaimPage } from "./pages/claim-page";
import { CreatePage } from "./pages/create-page";
import { DashboardPage } from "./pages/dashboard-page";
import { JoinPage } from "./pages/join-page";
import { NodeLocalPage } from "./pages/node-local-page";
import { SetupPage } from "./pages/setup-page";
import { UsagePage } from "./pages/usage-page";
import { PeersPage } from "./peers/peers-page";

export const routes = [
    {
        name: "Dashboard",
        icon: LayoutDashboard,
        path: "dashboard",
        element: <DashboardPage />,
    },
    {
        name: "Setup",
        icon: Settings,
        path: "configuration",
        element: <ConfigurationPage />,
    },
    {
        name: "Peers",
        icon: Network,
        path: "peers",
        element: <PeersPage />,
    },
    {
        name: "Logs",
        icon: FileText,
        path: "logs",
        element: <LogsPage />,
    },
    {
        name: "Database health",
        icon: HeartPulse,
        path: "health",
        element: <HealthPage />,
    },
    {
        name: "Usage",
        icon: Activity,
        path: "usage",
        element: <UsagePage />,
    },
    {
        name: "Packages",
        icon: Package,
        path: "packages",
        element: <NodeLocalPage />,
    },
];

/**
 * Where an admin who opens these pages lands: the setup of a node with no
 * chain; the claim step on a booted node whose producer's account nobody
 * has claimed (src/pages/claim-page.tsx); the dashboard otherwise. (Asked
 * here and not in `Routing`: a page that is open, the Create flow in the
 * middle of a boot above all, is never taken away while this is read.)
 */
const Landing = ({ isBootable }: { isBootable: boolean }) => {
    const claim = useClaimable();
    if (isBootable) return <Navigate to="/setup" replace />;
    if (claim.isLoading) return null;
    return (
        <Navigate to={claim.account ? "/setup/claim" : "/dashboard"} replace />
    );
};

export const Routing = () => {
    const { data: status, isLoading } = useStatuses();

    const isBootable = status && status.includes("needgenesis");

    if (isLoading) {
        return null;
    }

    return (
        <Routes>
            <Route path="setup">
                <Route path="" element={<SetupPage />} />
                <Route path="join" element={<JoinPage />} />
                <Route path="create" element={<CreatePage />} />
                <Route path="claim" element={<ClaimPage />} />
            </Route>

            <Route path="" element={<Layout />}>
                <Route path="" element={<App />}>
                    {routes.map((route) => (
                        <Route
                            key={route.path}
                            path={route.path}
                            element={route.element}
                        />
                    ))}
                    <Route
                        path=""
                        element={<Landing isBootable={!!isBootable} />}
                    />
                </Route>
            </Route>
        </Routes>
    );
};
