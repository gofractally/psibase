import { useEffect, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { useLocalStorage } from "usehooks-ts";
import { z } from "zod";

import { PageHeading } from "@/components/page-heading";

import { Alert, AlertDescription } from "@shared/shadcn/ui/alert";
import { Badge } from "@shared/shadcn/ui/badge";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { Switch } from "@shared/shadcn/ui/switch";
import {
    Table,
    TableBody,
    TableCell,
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@shared/shadcn/ui/table";

import { websocketURL } from "../helpers";
import { adminWebSocket } from "../lib/admin-fetch";
import { LogFilterInputs, LogRecord } from "./interfaces";
import { filterSocket } from "./filter-socket.ts";
import { LEVELS, filterNote, levelFilter, levelOf } from "./level";

const MAX_LOGS_ROWS = 20;

const utcLogTimeFormat = new Intl.DateTimeFormat("sv-SE", {
    timeZone: "UTC",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hourCycle: "h23",
});

const formatLogTimestamp = (timestamp: Date, useUtc: boolean) =>
    useUtc ? utcLogTimeFormat.format(timestamp) : timestamp.toLocaleString();

export const LogRecordSchema = z.object({
    TimeStamp: z
        .string()
        .datetime()
        .transform((timestamp) => new Date(timestamp)),
    Severity: z.string(),
    Message: z.string(),
    RemoteEndpoint: z.string().optional(),
    BlockId: z.string().optional(),
    Request: z
        .object({
            Method: z.string(),
            Target: z.string(),
            Host: z.string(),
        })
        .optional(),
    Response: z
        .object({
            Status: z.number(),
            Bytes: z.number().optional(),
            Time: z.number().optional(),
        })
        .optional(),
});

export const LogsPage = () => {
    const [logFilter, setLogFilter] = useState(levelFilter("info"));
    const [logData, setLogData] = useState<LogRecord[]>([]);

    const [logConnectionError, setLogConnectionError] = useState<string>();
    const [logSocket, setLogSocket] = useState<WebSocket | null>(null);
    const [logTimeout, setLogTimeout] = useState<ReturnType<
        typeof setTimeout
    > | null>(null);

    const [filterError, setFilterError] = useState<string>();
    const [useUtc, setUseUtc] = useLocalStorage("utc-timestamps", false);

    const filterForm = useForm<LogFilterInputs>({
        defaultValues: {
            filter: logFilter,
        },
    });

    const keepAllLogs = useRef(false);
    // What the socket is sent: the page's filter, when the socket opens and
    // at each change (src/log/filter-socket.ts).
    const sender = useRef(filterSocket(logFilter));

    useEffect(() => {
        if (logSocket === null && logTimeout === null) {
            // (In development the log's socket is proxied under /ws.)
            const newSocket =
                import.meta.env.MODE === "development"
                    ? new WebSocket(websocketURL("/native/admin/log"))
                    : adminWebSocket("/native/admin/log");
            setLogSocket(newSocket);
            sender.current.attach(newSocket);
            newSocket.addEventListener("open", () => {
                setLogConnectionError(undefined);
                if (sender.current.current()) setFilterError(undefined);
            });
            newSocket.addEventListener("message", (event: MessageEvent) => {
                setLogData((prev) => {
                    const newRecord = LogRecordSchema.parse(
                        JSON.parse(event.data),
                    );
                    return [
                        newRecord,
                        ...(keepAllLogs.current
                            ? prev
                            : prev.slice(0, MAX_LOGS_ROWS - 1)),
                    ];
                });
            });
            newSocket.addEventListener("close", (event: CloseEvent) => {
                if (event.code == 1008) {
                    setFilterError(event.reason);
                } else {
                    setLogConnectionError(`No connection to ${newSocket.url}`);
                }
                setLogTimeout(setTimeout(() => setLogTimeout(null), 10000));
                setLogSocket(null);
            });
        }
        //  else if (!logEnabled && logSocket) {
        //     logSocket.close();
        // }
    }, [logSocket, logTimeout, keepAllLogs, logFilter]);

    const onFilter = (input: LogFilterInputs) => {
        setLogFilter(input.filter);
        if (filterError !== undefined && logTimeout) {
            clearTimeout(logTimeout);
            setLogTimeout(null);
        }
        // Sent now if the socket is open; if it is not yet, when it opens.
        if (sender.current.set(input.filter)) setFilterError(undefined);
    };

    return (
        <div className="flex min-h-0 flex-col">
            {logConnectionError && (
                <Alert variant="destructive" className="mb-4">
                    <AlertDescription>
                        {logConnectionError || "Unknown log connection error"}
                    </AlertDescription>
                </Alert>
            )}
            <PageHeading
                title="Logs"
                description="Live node logs. Press Enter to apply a filter."
                actions={
                    <div className="flex items-center gap-4">
                        <div className="flex items-center gap-2">
                            <Label
                                htmlFor="utc-timestamps"
                                className="text-muted-foreground font-normal"
                                title="Show timestamps in 24-hour UTC (yyyy-mm-dd) for timezone-independent screenshots"
                            >
                                UTC
                            </Label>
                            <Switch
                                id="utc-timestamps"
                                checked={useUtc}
                                onCheckedChange={setUseUtc}
                            />
                        </div>
                        <div className="flex items-center gap-2">
                            <Label htmlFor="keep-all-logs">Keep all logs</Label>
                            <Switch
                                id="keep-all-logs"
                                onCheckedChange={(checked) =>
                                    (keepAllLogs.current = checked)
                                }
                            />
                        </div>
                    </div>
                }
            />

            <form
                onSubmit={filterForm.handleSubmit(onFilter)}
                className="mb-4 space-y-1.5"
            >
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <Label htmlFor="log-filter">Filter</Label>
                    {/* The level is this connection's filter (src/log/level.ts): the node's own loggers are not changed. */}
                    <div
                        className="flex items-center gap-2"
                        role="group"
                        aria-label="The least severe records shown"
                    >
                        <span className="text-muted-foreground text-xs">
                            Level
                        </span>
                        {LEVELS.map((level) => (
                            <button
                                key={level}
                                type="button"
                                data-testid={`log-level-${level}`}
                                aria-pressed={levelOf(logFilter) === level}
                                onClick={() => {
                                    filterForm.setValue(
                                        "filter",
                                        levelFilter(level),
                                    );
                                    onFilter({ filter: levelFilter(level) });
                                }}
                                className={`rounded-md border px-2.5 py-1 text-xs ${levelOf(logFilter) === level ? "bg-primary text-primary-foreground border-transparent font-medium" : "hover:bg-muted"}`}
                            >
                                {level}
                            </button>
                        ))}
                    </div>
                </div>
                <Input
                    id="log-filter"
                    placeholder="Severity >= info"
                    {...filterForm.register("filter")}
                />
                <p
                    className="text-muted-foreground text-xs"
                    data-testid="log-filter-note"
                >
                    {filterNote(logFilter)}
                </p>
                {filterError && (
                    <p className="text-destructive text-sm">{filterError}</p>
                )}
            </form>
            <div className="overflow-y-auto rounded-lg border">
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead className={useUtc ? "w-56" : "w-48"}>
                                {useUtc ? "Time (UTC)" : "Time"}
                            </TableHead>
                            <TableHead className="w-28">Severity</TableHead>
                            <TableHead>Message</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {(logData || []).map((row: LogRecord, index) => (
                            <TableRow
                                key={index}
                                className={`log log-${row.Severity}`}
                            >
                                <TableCell className="text-muted-foreground whitespace-nowrap tabular-nums">
                                    {formatLogTimestamp(row.TimeStamp, useUtc)}
                                </TableCell>
                                <TableCell>
                                    <Badge
                                        variant={severityVariant(row.Severity)}
                                    >
                                        {row.Severity}
                                    </Badge>
                                </TableCell>
                                <TableCell className="log-message whitespace-normal">
                                    {formatLog(row)}
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                    {(logData || []).length == 0 && (
                        <TableFooter>
                            <TableRow>
                                <TableCell colSpan={3}>
                                    No logs to display.
                                </TableCell>
                            </TableRow>
                        </TableFooter>
                    )}
                </Table>
            </div>
        </div>
    );
};

function severityVariant(
    severity: string,
): "default" | "secondary" | "destructive" | "outline" {
    const value = severity.toLowerCase();
    if (value.includes("error") || value.includes("fatal")) {
        return "destructive";
    }
    if (value.includes("warn")) {
        return "outline";
    }
    return "secondary";
}

function formatLog(row: LogRecord): string {
    let result = row.Message;
    if (row.RemoteEndpoint) {
        result = `[${row.RemoteEndpoint}]: ${result}`;
    }
    if (row.BlockId) {
        result = `${result} ${row.BlockId}`;
    }
    if (row.Request) {
        result = `${result}: ${row.Request.Method} ${row.Request.Host}${row.Request.Target}`;
        if (row.Response) {
            result += ` ${row.Response.Status}`;
            if (row.Response.Bytes) {
                result += ` ${row.Response.Bytes}`;
            }
            if (row.Response.Time) {
                result += ` ${row.Response.Time} \u00B5s`;
            }
        }
    }
    return result;
}
