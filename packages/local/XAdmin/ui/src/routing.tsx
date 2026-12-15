import {
    Activity,
    FileText,
    HeartPulse,
    LayoutDashboard,
    Network,
    Package,
    Settings,
} from "lucide-react";
import { useRef } from "react";
import { Navigate, Route, Routes, useLocation } from "react-router-dom";

import App from "./app";
import { ConfigurationPage } from "./configuration/configuration-page";
import { HealthPage } from "./health/health-page";
import { useConfig } from "./hooks/use-config";
import { useStatuses } from "./hooks/use-statuses";
import { Layout } from "./layout";
import { chainStanding, landingFor } from "./lib/node-status";
import { LogsPage } from "./log/logs-page";
import { CreatePage } from "./pages/create-page";
import { DashboardPage } from "./pages/dashboard-page";
import { HandoverPage } from "./pages/handover-page";
import { JoinPage } from "./pages/join-page";
import { NodeLocalPage } from "./pages/node-local-page";
import { SetupGate } from "./pages/setup-gate";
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

export const Routing = () => {
    const { data: status, isLoading } = useStatuses();

    const isBootable = status && status.includes("needgenesis");

    // ON A NODE WITH NO CHAIN THE ADMIN LANDS ON THE CHOICE (create or join), whatever address the browser came
    // with: decided once for a load, when the node has said what it has (src/lib/node-status.ts).
    const { data: config, isLoading: configLoading } = useConfig();
    const { pathname } = useLocation();
    const landed = useRef(false);

    if (isLoading) {
        return null;
    }
    if (!landed.current) {
        // (A node whose configuration cannot be read is taken as it says it is: no peers known.)
        const standing = chainStanding(status, config?.peers ?? (configLoading ? undefined : []));
        if (status?.includes("needgenesis") && standing === "unknown") return null;
        if (standing !== "unknown") {
            landed.current = true;
            const to = landingFor(standing, pathname);
            if (to) return <Navigate to={to} replace />;
        }
    }

    return (
        <Routes>
            <Route path="setup" element={<SetupGate />}>
                <Route path="" element={<SetupPage />} />
                <Route path="join" element={<JoinPage />} />
                <Route path="create" element={<CreatePage />} />
            </Route>

            {/* The return from the sign-in page with the producer account's keys: a page of its own. */}
            <Route path="handover" element={<HandoverPage />} />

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
                        element={
                            <Navigate
                                to={isBootable ? "/setup" : "/dashboard"}
                                replace
                            />
                        }
                    />
                </Route>
            </Route>
        </Routes>
    );
};
