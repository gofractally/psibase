import * as React from "react";
import { Link } from "react-router-dom";
import { Label, Pie, PieChart } from "recharts";

import { PageHeading } from "@/components/page-heading";

import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";
import {
    ChartConfig,
    ChartContainer,
    ChartTooltip,
    ChartTooltipContent,
} from "@shared/shadcn/ui/chart";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

import { FLAG } from "../health/record";
import { formatBytes } from "../health/series";
import { useLatestHealth } from "../health/use-health";
import { usePerformance } from "../hooks/use-performance";
import { useStatuses } from "../hooks/use-statuses";
import { useTransactStats } from "../hooks/use-transact-stats";
import { sayError } from "../lib/node-answers";
import { databaseMemoryNotice } from "../lib/storage-diagnostics";

const chartConfig = {
    database: {
        label: "Database",
        color: "var(--chart-1)",
    },
    code: {
        label: "Code",
        color: "var(--chart-2)",
    },
    data: {
        label: "Data",
        color: "var(--chart-5)",
    },
    wasmMemory: {
        label: "WASM Memory",
        color: "var(--chart-3)",
    },
    wasmCode: {
        label: "WASM Code",
        color: "var(--chart-4)",
    },
    unclassified: {
        label: "Unclassified",
        color: "var(--chart-5)",
    },
} satisfies ChartConfig;

const bytesToMb = (bytes: number): number => Math.ceil(bytes / 1024 / 1024);

const Stat = ({
    label,
    value,
}: {
    label: string;
    value: number | undefined;
}) => (
    <div className="bg-muted/40 rounded-lg border p-4">
        <div className="text-muted-foreground text-xs">{label}</div>
        <div className="mt-1 flex items-baseline gap-1.5 text-2xl font-semibold tabular-nums">
            {value ?? "—"}
            <span className="text-muted-foreground text-sm font-normal">
                transactions
            </span>
        </div>
    </div>
);

export function DashboardPage() {
    const { data, isPending: isLoadingPerf, error: perfError } = usePerformance();
    const { data: txStats, isPending: isLoadingTx, error: txError } = useTransactStats();
    const health = useLatestHealth();
    // The store's figures, from the node's health record: nothing where the
    // node does not record health, or the record has no store figures.
    const store =
        health.data && !health.data.absent && health.data.record && !(health.data.record.flags & FLAG.noStore)
            ? health.data.record
            : undefined;
    const { data: status } = useStatuses();
    const needgenesis = Boolean(status?.includes("needgenesis"));

    const chartData = React.useMemo(
        () => [
            {
                memType: "database",
                usage: bytesToMb(data?.memory?.database ?? 0),
                fill: "var(--color-database)",
            },
            {
                memType: "code",
                usage: bytesToMb(data?.memory?.code || 0),
                fill: "var(--color-code)",
            },
            {
                memType: "data",
                usage: bytesToMb(data?.memory?.data || 0),
                fill: "var(--color-data)",
            },
            {
                memType: "wasmMemory",
                usage: bytesToMb(data?.memory?.wasmMemory || 0),
                fill: "var(--color-wasmMemory)",
            },
            {
                memType: "wasmCode",
                usage: bytesToMb(data?.memory?.wasmCode || 0),
                fill: "var(--color-wasmCode)",
            },
            {
                memType: "unclassified",
                usage: bytesToMb(data?.memory?.unclassified || 0),
                fill: "var(--color-unclassified)",
            },
        ].filter((entry) => entry.memType !== "database" || data?.memory?.database != null),
        [data],
    );

    const totalMb = React.useMemo(
        () => chartData.reduce((acc, curr) => acc + curr.usage, 0),
        [chartData],
    );

    if (isLoadingPerf && isLoadingTx) {
        return (
            <div>
                <PageHeading
                    title="Dashboard"
                    description="Node memory use and transaction activity."
                />
                <div className="grid gap-4 lg:grid-cols-2">
                    <Skeleton className="h-80" />
                    <Skeleton className="h-80" />
                </div>
            </div>
        );
    }

    return (
        <div>
            <PageHeading
                title="Dashboard"
                description="Node memory use and transaction activity."
            />
            <div className="grid gap-4 lg:grid-cols-2">
                <Card>
                    <CardHeader>
                        <CardTitle>RAM usage</CardTitle>
                        <CardDescription>
                            Memory consumed by this node process.
                            {" "}
                            {databaseMemoryNotice(data?.memory?.database, data?.memory?.databaseAttribution)}
                        </CardDescription>
                    </CardHeader>
                    <CardContent className="flex items-center justify-center">
                        {perfError ? (
                            // The node answered and the answer was not what this page reads, or it did not answer: said, not left empty.
                            <p className="text-destructive text-sm" role="alert" data-testid="dashboard-perf-error">
                                {sayError(perfError)}
                            </p>
                        ) : data?.memory == null ? (
                            <p className="text-muted-foreground text-sm">
                                Process memory statistics are unavailable on this platform.
                            </p>
                        ) : (
                            <ChartContainer
                                config={chartConfig}
                                className="aspect-square h-[250px] w-[250px]"
                            >
                                <PieChart>
                                    <ChartTooltip
                                        content={
                                            <ChartTooltipContent
                                                hideLabel
                                                indicator="dashed"
                                            />
                                        }
                                    />
                                    <Pie
                                        data={chartData}
                                        dataKey="usage"
                                        nameKey="memType"
                                        innerRadius={60}
                                        strokeWidth={5}
                                    >
                                        <Label
                                            content={({ viewBox }) => {
                                                if (
                                                    viewBox &&
                                                    "cx" in viewBox &&
                                                    "cy" in viewBox
                                                ) {
                                                    return (
                                                        <text
                                                            x={viewBox.cx}
                                                            y={viewBox.cy}
                                                            textAnchor="middle"
                                                            dominantBaseline="middle"
                                                        >
                                                            <tspan
                                                                x={viewBox.cx}
                                                                y={viewBox.cy}
                                                                className="fill-foreground text-3xl font-bold"
                                                            >
                                                                {totalMb.toLocaleString()}
                                                            </tspan>
                                                            <tspan
                                                                x={viewBox.cx}
                                                                y={
                                                                    (viewBox.cy ||
                                                                        0) + 24
                                                                }
                                                                className="fill-muted-foreground"
                                                            >
                                                                MB
                                                            </tspan>
                                                        </text>
                                                    );
                                                }
                                            }}
                                        />
                                    </Pie>
                                </PieChart>
                            </ChartContainer>
                        )}
                    </CardContent>
                </Card>
                <Card>
                    <CardHeader>
                        <CardTitle>Transactions</CardTitle>
                        <CardDescription>
                            Counts reported by the transact service.
                        </CardDescription>
                    </CardHeader>
                    <CardContent className="grid grid-cols-2 gap-3">
                        {txError && !needgenesis ? (
                            <p className="text-destructive col-span-2 text-sm" role="alert" data-testid="dashboard-tx-error">
                                {sayError(txError)}
                            </p>
                        ) : needgenesis ? (
                            <p className="text-muted-foreground col-span-2 text-sm">
                                Transaction counts are unavailable until this
                                node is connected to a chain.
                            </p>
                        ) : (
                            <>
                                <Stat
                                    label="Succeeded"
                                    value={txStats?.succeeded}
                                />
                                <Stat label="Failed" value={txStats?.failed} />
                                <Stat
                                    label="Expired"
                                    value={txStats?.expired}
                                />
                                <Stat
                                    label="Unprocessed"
                                    value={txStats?.unprocessed}
                                />
                            </>
                        )}
                    </CardContent>
                </Card>
                {store ? (
                    <Card className="lg:col-span-2" data-testid="dashboard-storage">
                        <CardHeader>
                            <CardTitle>Storage</CardTitle>
                            <CardDescription>
                                The node's store, from its health record.{" "}
                                <Link className="text-primary font-medium underline underline-offset-4" to="/health">
                                    Database health
                                </Link>{" "}
                                has the rest.
                                {health.data && !health.data.absent && health.data.sample ? " (Sample data: made up by a stand-in, not a node's.)" : ""}
                            </CardDescription>
                        </CardHeader>
                        <CardContent className="grid gap-3 sm:grid-cols-3">
                            <div className="bg-muted/40 rounded-lg border p-4">
                                <div className="text-muted-foreground text-xs">Store size</div>
                                <div className="mt-1 text-2xl font-semibold" data-testid="dashboard-store-size">
                                    {formatBytes(store.store_size)}
                                </div>
                                <div className="text-muted-foreground mt-1 text-xs" data-testid="dashboard-store-limit">
                                    {store.store_limit > 0
                                        ? `${((store.store_size / store.store_limit) * 100).toFixed(store.store_size / store.store_limit < 0.1 ? 1 : 0)}% of its limit of ${formatBytes(store.store_limit)} (${store.limit_kind === 2 ? "the disk's space" : "the size it is configured for"})`
                                        : "no limit known"}
                                </div>
                            </div>
                            <div className="bg-muted/40 rounded-lg border p-4">
                                <div className="text-muted-foreground text-xs">Reclaimable</div>
                                <div className="mt-1 text-2xl font-semibold" data-testid="dashboard-reclaimable">
                                    {formatBytes(store.reclaimable)}
                                </div>
                                <div className="text-muted-foreground mt-1 text-xs">
                                    freed in segments that are in use; {store.segments_compactable.toLocaleString("en-US")} of {store.segments.toLocaleString("en-US")} segments compactable
                                </div>
                            </div>
                            <div className="bg-muted/40 rounded-lg border p-4">
                                <div className="text-muted-foreground text-xs">Room to grow</div>
                                <div className="mt-1 text-2xl font-semibold" data-testid="dashboard-store-grow">
                                    {store.cannot_grow ? "Refused" : store.store_limit > 0 ? formatBytes(Math.max(0, store.store_limit - store.store_size)) : "–"}
                                </div>
                                <div className="text-muted-foreground mt-1 text-xs">
                                    {store.cannot_grow
                                        ? "the store's last attempt to grow was refused"
                                        : store.store_limit > 0
                                          ? "left before the limit"
                                          : "no limit known"}
                                </div>
                            </div>
                        </CardContent>
                    </Card>
                ) : null}
            </div>
        </div>
    );
}

export default DashboardPage;
