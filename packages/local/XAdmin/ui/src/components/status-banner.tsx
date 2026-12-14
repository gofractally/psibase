import { TriangleAlert, Unplug } from "lucide-react";
import { Link } from "react-router-dom";

import { Alert, AlertDescription, AlertTitle } from "@shared/shadcn/ui/alert";

import { useConfig } from "../hooks/use-config";
import { usePeers } from "../hooks/use-peers";
import { useBootState } from "../hooks/use-boot-state";
import { useStatuses } from "../hooks/use-statuses";
import { bootStanding, unfinishedWords } from "../lib/boot-state";
import { withoutChain } from "../lib/node-status";

export const StatusBanner = () => {
    const { error: peersError } = usePeers();

    const { data: config, error: configError } = useConfig();
    const { data: status, error: statusError } = useStatuses();
    // A chain part-way through its boot (the node's word, GET /boot): said
    // on every admin page, to whoever did not start the boot in this tab
    // or loaded the tab again.
    const { data: boot } = useBootState();
    const standing = boot ? bootStanding(boot) : undefined;

    // "storage-pressure-unavailable" is not a state of the node's: it says
    // that the storage engine has no word on its own pressure. It is not
    // shown; what the store is doing is read from the node's health record
    // (the dashboard's "Storage", and the "Database health" page).
    const serverStatus = [
        ...(status || []).filter((s) => s !== "storage-pressure-unavailable"),
        ...(!statusError ? [] : [statusError]),
        ...(!peersError ? [] : [peersError]),
        ...(!configError ? [] : [configError]),
    ].map((s) => {
        switch (s) {
            case "startup":
                return <>Initializing</>;
            case "slow":
                return (
                    <>
                        Failed to lock database memory. Performance may be
                        degraded.
                    </>
                );
            case "needgenesis": {
                // A node with no block is not always a node with no
                // network (src/lib/node-status.ts).
                const now = withoutChain(config?.peers);
                if (now.state === "unknown") return null;
                if (now.state === "joining")
                    return (
                        <div data-testid="status-joining">
                            Joining a network through {now.peers.join(", ")}
                            : this node has none of its blocks yet.
                        </div>
                    );
                return (
                    <div>
                        <div>No chain running.</div>
                        <div className="flex gap-1">
                            <Link
                                className="text-primary font-medium underline underline-offset-4"
                                to="/setup/create"
                            >
                                Create a new chain
                            </Link>{" "}
                            or{" "}
                            <Link
                                className="text-primary font-medium underline underline-offset-4"
                                to="/setup/join"
                            >
                                connect to an existing chain
                            </Link>
                        </div>
                    </div>
                );
            }
            default:
                return <>{s}</>;
        }
    }).filter((words) => words !== null);

    if (standing?.is === "unfinished") {
        return (
            <Alert variant="destructive" data-testid="boot-unfinished">
                <TriangleAlert />
                <AlertTitle>The chain&apos;s boot is not finished</AlertTitle>
                <AlertDescription>
                    {unfinishedWords(standing.left)}
                </AlertDescription>
            </Alert>
        );
    }

    if (!serverStatus || serverStatus.length == 0) {
        return null;
    }

    const disconnected = Boolean(peersError && configError && statusError);
    const statusTitle = disconnected ? "Node connection error" : "Warning";

    return (
        <Alert variant={disconnected ? "destructive" : "warning"}>
            {disconnected ? <Unplug /> : <TriangleAlert />}
            <AlertTitle>{statusTitle}</AlertTitle>
            {serverStatus.map((status, idx) => (
                <AlertDescription key={idx}>{status}</AlertDescription>
            ))}
        </Alert>
    );
};
