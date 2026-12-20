// The Resources page (gofractally/psibase#2445; the design book's
// services/virtual-server-ui.md draws it): what each resource costs, how
// the network's disk is allocated, the signed-in account's own disk, and
// reserving disk and giving it back. Everything shown is an answer of the
// client plugin; the two commands are two of its methods.
//
// The page's rules: disk in MB or GB, never bytes; one measure to a chart;
// a reservation's value is what giving it back pays, never its bytes at
// the market's price; the surge is said apart from the curve's price.
import { useState } from "react";

import { Card, Soon, Tile, Unread } from "@/components/card";
import { Chart, Key } from "@/components/chart";
import { Get } from "@/components/get";
import { Reserve } from "@/components/reserve";
import { type Network, type Own, useResources } from "@/hooks/use-resources";
import { type Bar, type Holding, type Move, type Overview, RANGES, type ResourcesPlugin } from "@/lib/plugin";
import { barText, changeText, diskText, num, priceText, whenText, why } from "@/lib/words";
import { AccountMenu } from "@shared/components/account-menu";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { Button } from "@shared/shadcn/ui/button";

const SignIn = ({ what, onSignIn }: { what: string; onSignIn: () => void }) => (
    <p className="flex flex-wrap items-center gap-3 py-4 text-sm" data-signed-out>
        Sign in to see {what}.
        <Button size="sm" variant="outline" onClick={onSignIn}>
            Sign in
        </Button>
    </p>
);

const Tiles = ({ overview, network, label }: { overview: Overview; network: Network; label: string }) => {
    const bars = network.bars.value ?? [];
    const over = (of: (bar: Bar) => string) => (bars.length ? changeText(num(of(bars[0])), num(of(bars[bars.length - 1])), bars.length, label) : "");
    const highest = Math.max(0, ...bars.map((bar) => num(bar.surge_high)));
    return (
        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-6" data-testid="tiles">
            <Tile id="tile-cpu" label="CPU" text={overview.cpu_text} below={over((bar) => bar.cpu_close) || `${overview.cpu_usage_pct}% in use`} />
            <Tile id="tile-net" label="Network" text={overview.net_text} below={over((bar) => bar.net_close) || `${overview.net_usage_pct}% in use`} />
            <Tile id="tile-spot" label="Disk, spot" text={overview.spot_text} below={over((bar) => bar.spot_close) || "from the curve"} />
            <Tile
                id="tile-surge"
                label="Disk surge"
                text={overview.surge_text}
                below={
                    overview.surge_on
                        ? `${overview.surge_pct} on top of the curve's price`
                        : highest > 0
                          ? `none now; highest ${priceText(highest)} in ${label}`
                          : `none in ${label}`
                }
            />
            <Tile
                id="tile-allocated"
                label="Disk allocated"
                text={`${overview.allocated_pct}% of ${overview.capacity_text}`}
                below={`${overview.in_use_text} in use, ${overview.reserved_text} reserved, ${overview.system_text} system${Number(overview.pool) > 0 ? `, ${overview.pool_text} freed and waiting` : ""}`}
            />
            <Tile id="tile-index" label="Disk index" text={overview.index_text} below={`${overview.index_window} average of spot`} />
        </div>
    );
};

/** What each transaction did to the account's disk, newest first. */
const Rows = ({ rows }: { rows: Move[] }) => (
    <div className="overflow-x-auto">
        <table className="rs-stack w-full text-sm tabular-nums">
            <thead>
                <tr className="text-muted-foreground text-left text-xs">
                    <th className="py-1 pr-3 font-medium">When</th>
                    <th className="py-1 pr-3 font-medium">Action</th>
                    <th className="py-1 pr-3 text-right font-medium">Disk</th>
                    <th className="py-1 pr-3 text-right font-medium">Tokens</th>
                    <th className="py-1 pr-3 text-right font-medium">Reserved after</th>
                    <th className="py-1 pr-3 text-right font-medium">In use after</th>
                    <th className="py-1 pr-3 text-right font-medium">Average cost after</th>
                    <th className="py-1 font-medium">Detail</th>
                </tr>
            </thead>
            <tbody>
                {rows.map((move, i) => (
                    <tr key={`${move.block}-${i}`} className="border-t" data-testid="history-row" data-kind={move.kinds}>
                        <td className="py-1 pr-3 whitespace-nowrap" data-label="When">{whenText(move.time) || `block ${move.block}`}</td>
                        <td className="py-1 pr-3 whitespace-nowrap" data-label="Action">{move.action}</td>
                        <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="Disk">{move.disk_text || "—"}</td>
                        <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="Tokens">{move.tokens_text || "—"}</td>
                        <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="Reserved after">{move.reserved_text}</td>
                        <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="In use after">{move.in_use_text}</td>
                        <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="Average cost after">{move.avg_cost_text || "—"}</td>
                        <td className="rs-note text-muted-foreground min-w-64 py-1">{move.detail}</td>
                    </tr>
                ))}
            </tbody>
        </table>
    </div>
);

/**
 * The account's history. The network keeps a record of a transaction only
 * for an account that asked it to: for one that has, the kept records; for
 * one that has not, what this page has seen since it was opened, and the
 * offer to have it kept.
 */
const History = ({
    holding,
    rows,
    more,
    onOlder,
    onKeep,
}: {
    holding: Holding;
    rows: Move[];
    more: boolean;
    onOlder: () => void;
    onKeep: (on: boolean) => Promise<string | null>;
}) => {
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const keep = async (on: boolean) => {
        setBusy(true);
        setProblem(await onKeep(on));
        setBusy(false);
    };
    const price = holding.history_price_text ? `Each kept record costs ${holding.history_price_text}, with the transaction it is of.` : "Keeping it costs nothing on this network.";
    return (
        <>
            {!holding.history_on && (
                <div className="space-y-2 py-2 text-sm" data-testid="history-off">
                    <p>
                        The network keeps no history of your disk: it bills each transaction and keeps no record of it unless you ask. What is listed here
                        is what this page has seen since you opened it.
                    </p>
                    <p className="flex flex-wrap items-center gap-3">
                        <span className="text-muted-foreground">{price}</span>
                        <Button size="sm" variant="outline" disabled={busy} onClick={() => void keep(true)} data-testid="keep-history">
                            {busy ? "Waiting for the network…" : "Keep my history from now on"}
                        </Button>
                    </p>
                </div>
            )}
            {problem && <p role="alert" className="text-sm" data-testid="history-problem">{problem}</p>}
            {rows.length === 0 ? (
                <p className="text-muted-foreground py-4 text-sm" data-testid="no-history">
                    {holding.history_on
                        ? "Nothing yet. Every transaction that reserves, uses, frees or gives back disk of yours is listed here."
                        : "Nothing since you opened this page."}
                </p>
            ) : (
                <Rows rows={rows} />
            )}
            {more && (
                <p className="pt-2 text-center">
                    <Button variant="outline" size="sm" onClick={onOlder} data-testid="show-older">
                        Show older
                    </Button>
                </p>
            )}
            {holding.history_on && (
                <p className="text-muted-foreground flex flex-wrap items-center gap-3 pt-2 text-xs">
                    The network keeps a record of each of your transactions. {price}
                    <button type="button" className="underline underline-offset-2" disabled={busy} onClick={() => void keep(false)} data-testid="stop-history">
                        Stop keeping it
                    </button>
                </p>
            )}
        </>
    );
};

const Positions = ({ own, onRetry }: { own: Own; onRetry: () => void }) => {
    const holding = own.holding.value;
    if (!holding) return <Unread problem={own.holding.problem ?? ""} onRetry={onRetry} />;
    return (
        <>
            <div className="overflow-x-auto">
                <table className="rs-stack w-full text-sm tabular-nums">
                    <thead>
                        <tr className="text-muted-foreground text-left text-xs">
                            <th className="py-1 pr-3 font-medium">Position</th>
                            <th className="py-1 pr-3 text-right font-medium">Amount</th>
                            <th className="py-1 pr-3 text-right font-medium">Average cost</th>
                            <th className="py-1 pr-3 text-right font-medium">Price now</th>
                            <th className="py-1 pr-3 text-right font-medium">Value now</th>
                            <th className="py-1 font-medium">Note</th>
                        </tr>
                    </thead>
                    <tbody>
                        <tr className="border-t" data-testid="position-reserved">
                            <td className="py-1 pr-3 whitespace-nowrap" data-label="Position">Disk reserved</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="Amount">{holding.reserved_text}</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="Average cost">{holding.avg_cost_text || "—"}</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="Price now">{holding.spot_text}</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="Value now" data-testid="position-value">
                                {holding.give_back_text}
                            </td>
                            <td className="rs-note text-muted-foreground min-w-64 py-1">
                                What giving it back pays: your average cost less {holding.give_back_fee_pct}, and never more than the curve releases. A
                                rise in the price adds nothing.
                            </td>
                        </tr>
                        {Number(holding.waiting) > 0 && (
                            <tr className="border-t" data-testid="position-waiting">
                                <td className="py-1 pr-3 whitespace-nowrap" data-label="Position">Freed disk, waiting</td>
                                <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="Amount">{holding.waiting_text}</td>
                                <td className="py-1 pr-3 text-right" data-label="Average cost">—</td>
                                <td className="py-1 pr-3 text-right" data-label="Price now">—</td>
                                <td className="py-1 pr-3 text-right" data-label="Value now">—</td>
                                <td className="rs-note text-muted-foreground min-w-64 py-1">
                                    Your share of disk that others freed. It becomes reserved with your next transaction, by itself.
                                </td>
                            </tr>
                        )}
                        <tr className="border-t" data-testid="position-in-use">
                            <td className="py-1 pr-3 whitespace-nowrap" data-label="Position">Disk in use</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="Amount">{holding.in_use_text}</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="Average cost">{holding.cost_in_use_per_mb_text || "—"}</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap" data-label="Price now">{holding.spot_text}</td>
                            <td className="py-1 pr-3 text-right" data-label="Value now">—</td>
                            <td className="rs-note text-muted-foreground min-w-64 py-1">
                                {holding.cost_in_use_per_mb_text ? `It cost you ${holding.cost_in_use_text}. ` : ""}If freed: returns to your reserved disk at
                                what it cost you. No tokens are paid.
                            </td>
                        </tr>
                    </tbody>
                </table>
            </div>
            <p className="text-muted-foreground pt-2 text-xs" data-testid="own-surge">
                {holding.surge_on
                    ? `Your own surge is ${holding.surge_pct} of the curve's price on your next byte from the market: you took ${holding.taken_text} of late, and ${holding.allowance_text} is free of it.`
                    : `You pay no surge of your own now: you took ${holding.taken_text} from the market of late, and up to ${holding.allowance_text} is free of it.`}{" "}
                Claims on the price of disk and a share of the pool are not available yet.
            </p>
        </>
    );
};

/** What the charts draw, from the bars of the range. */
const series = (bars: Bar[]) => ({
    at: bars.map((bar) => bar.time),
    system: bars.map((bar) => Number(bar.system)),
    inUse: bars.map((bar) => Number(bar.in_use)),
    reserved: bars.map((bar) => Number(bar.reserved)),
    pool: bars.map((bar) => Number(bar.pool)),
    capacity: bars.map((bar) => Number(bar.capacity)),
    spot: bars.map((bar) => num(bar.spot_close)),
    cpu: bars.map((bar) => num(bar.cpu_close)),
    net: bars.map((bar) => num(bar.net_close)),
    surge: bars.map((bar) => ({ open: num(bar.surge_open), high: num(bar.surge_high), low: num(bar.surge_low), close: num(bar.surge_close) })),
});

/**
 * `ownTab`: this page is the top of its own tab (common-lib `ownsTab()`, the browser's word). ONLY THERE DOES IT DRAW
 * A HEADER. Inside the dock (`home.<network>`) there is one bar, the dock's, which names the app and the account; a
 * strip of this page's under it is the "double bar" (packages/user/Supervisor/DOCK-APPS.md, section 3). What the
 * header held is in the page itself in both places: the range and "read again" stand over the figures they govern,
 * and the fuel is in "Get resources".
 */
export const App = ({ plugin, ownTab = true }: { plugin: ResourcesPlugin; ownTab?: boolean }) => {
    const [range, setRange] = useState<(typeof RANGES)[number]>(RANGES[2]);
    const { user, network, own, history, moreHistory, showOlder, again, autoFill } = useResources(plugin, range.days);
    const stamp = (time: number) => barText(time, range.seconds);
    /** Has the network keep the account's history, or stop: the plugin's sentence if it could not. */
    const keepHistory = async (on: boolean): Promise<string | null> => {
        try {
            await plugin.call("keep_history", { on });
            return null;
        } catch (error) {
            return why(error);
        }
    };
    const { mutate: connect } = useConnectAccount();
    const signIn = () => connect();

    const overview = network?.overview.value ?? null;
    const tokenLabel = overview?.token_label ?? "";
    const perMb = tokenLabel ? `${tokenLabel} per MB` : "per MB";
    const fuel = own?.fuel.value ?? null;

    const body = () => {
        if (!network) return <p className="text-muted-foreground p-6 text-sm">Reading the network…</p>;
        // THE PLUGIN COULD NOT BE STARTED, OR ITS FIRST QUERY FAILED: why, and the one thing to press. Never a page
        // that goes on "Reading" for ever.
        if (!overview) return <div className="p-4" data-testid="page-failed"><Unread problem={network.overview.problem ?? ""} onRetry={again} /></div>;
        if (user === undefined) return <p className="text-muted-foreground p-6 text-sm">Reading the network…</p>;
        if (!overview.billing) {
            return (
                <div className="rs-body space-y-2 p-3">
                    {get()}
                    <Card id="no-billing" title="This network does not bill">
                        <p className="rs-prose py-2 text-sm">
                            Using this network costs nothing now: CPU time, network use and disk have no price, and no disk is sold or reserved. If
                            billing is switched on, the prices and your disk are shown here.
                        </p>
                    </Card>
                    {parameters()}
                </div>
            );
        }
        const drawn = series(network.bars.value ?? []);
        const ownBars = own?.bars.value ?? [];
        const noBars = network.bars.problem;
        const holding = own?.holding.value ?? null;
        const ending = `at each ${range.bar === "day" ? "day's" : "bar's"} end`;
        return (
            <div className="rs-body space-y-2 p-3">
                {get()}
                {controls()}
                <Tiles overview={overview} network={network} label={range.label} />

                <div className="grid grid-cols-1 gap-2 md:grid-cols-2 2xl:grid-cols-3">
                    <Card id="cpu-price" title="CPU price" sub={`${tokenLabel} per ms`.trim()}>
                        {noBars ? (
                            <Unread problem={noBars} onRetry={again} />
                        ) : (
                            <Chart kind="line" id="cpu" title="CPU price over time" times={drawn.at} stamp={stamp} series={{ label: "at the end", color: 1, values: drawn.cpu }} format={priceText} />
                        )}
                    </Card>
                    <Card id="net-price" title="Network price" sub={`${tokenLabel} per kB`.trim()}>
                        {noBars ? (
                            <Unread problem={noBars} onRetry={again} />
                        ) : (
                            <Chart kind="line" id="net" title="Network price over time" times={drawn.at} stamp={stamp} series={{ label: "at the end", color: 1, values: drawn.net }} format={priceText} />
                        )}
                    </Card>
                    <Card id="disk-allocated" title="Disk allocated, whole network" sub={ending}>
                        <Key
                            entries={[
                                { label: "system, unpaid", swatch: "k3" },
                                { label: "in use", swatch: "k1" },
                                { label: "reserved", swatch: "k2" },
                                { label: "freed, waiting", swatch: "k4" },
                                { label: "dashed: capacity", swatch: null },
                            ]}
                        />
                        {noBars ? (
                            <Unread problem={noBars} onRetry={again} />
                        ) : (
                            <Chart
                                kind="stack"
                                id="allocated"
                                title="Disk allocated over time"
                                times={drawn.at}
                                stamp={stamp}
                                series={[
                                    { label: "system", color: 3, values: drawn.system },
                                    { label: "in use", color: 1, values: drawn.inUse },
                                    { label: "reserved", color: 2, values: drawn.reserved },
                                    { label: "freed, waiting", color: 4, values: drawn.pool },
                                ]}
                                ceiling={{ label: "capacity", values: drawn.capacity }}
                                format={diskText}
                            />
                        )}
                    </Card>
                    <Card id="disk-spot" title="Disk spot price" sub={`${perMb}, from the curve`}>
                        {noBars ? (
                            <Unread problem={noBars} onRetry={again} />
                        ) : (
                            <Chart kind="line" id="spot" title="Disk spot price over time" times={drawn.at} stamp={stamp} series={{ label: "at the end", color: 1, values: drawn.spot }} format={priceText} />
                        )}
                    </Card>
                    <Card id="disk-surge" title="Disk surge fee" sub={`${perMb} · one candle for each ${range.bar}`}>
                        <Key
                            entries={[
                                { label: "ended higher", swatch: "k1" },
                                { label: "ended lower", swatch: "hollow" },
                                { label: "wick: the highest and lowest", swatch: null },
                            ]}
                        />
                        {noBars ? (
                            <Unread problem={noBars} onRetry={again} />
                        ) : (
                            <Chart kind="candle" id="surge" title="Disk surge fee over time" times={drawn.at} stamp={stamp} candles={drawn.surge} format={priceText} fromZero />
                        )}
                    </Card>
                    <Card id="own-disk" title="Your disk" sub={holding?.history_on ? ending : "now"}>
                        {!user ? (
                            <SignIn what="the disk you use and hold reserved" onSignIn={signIn} />
                        ) : !own ? (
                            <p className="text-muted-foreground py-4 text-sm">Reading your disk…</p>
                        ) : !holding ? (
                            <Unread problem={own.holding.problem ?? ""} onRetry={again} />
                        ) : (
                            <>
                                {holding.history_on ? (
                                    own.bars.problem ? (
                                        <Unread problem={own.bars.problem} onRetry={again} />
                                    ) : (
                                        <>
                                            <Key
                                                entries={[
                                                    { label: "in use", swatch: "k1" },
                                                    { label: "reserved", swatch: "k2" },
                                                ]}
                                            />
                                            <Chart
                                                kind="stack"
                                                id="own"
                                                title="Your disk over time"
                                                times={ownBars.map((bar) => bar.time)}
                                                stamp={stamp}
                                                series={[
                                                    { label: "in use", color: 1, values: ownBars.map((bar) => Number(bar.in_use)) },
                                                    { label: "reserved", color: 2, values: ownBars.map((bar) => Number(bar.reserved)) },
                                                ]}
                                                format={diskText}
                                                least={1_000_000}
                                                empty="You have used and reserved no disk in this range."
                                            />
                                        </>
                                    )
                                ) : (
                                    <div className="space-y-2 py-2" data-testid="own-now">
                                        <dl className="grid grid-cols-2 gap-2">
                                            <div>
                                                <dt className="text-muted-foreground text-xs">In use</dt>
                                                <dd className="text-lg font-semibold tabular-nums">{holding.in_use_text}</dd>
                                            </div>
                                            <div>
                                                <dt className="text-muted-foreground text-xs">Reserved</dt>
                                                <dd className="text-lg font-semibold tabular-nums">{holding.reserved_text}</dd>
                                            </div>
                                        </dl>
                                        <p className="text-muted-foreground text-xs">
                                            As it is now, and kept up with each transaction of yours while this page is open. Your disk over time is drawn
                                            only for an account whose history the network keeps: see History, below.
                                        </p>
                                    </div>
                                )}
                                {Number(holding.waiting) > 0 && (
                                    <p className="text-muted-foreground pt-1 text-xs" data-testid="own-waiting">
                                        {holding.waiting_text} waiting: your share of freed disk becomes reserved with your next transaction.
                                    </p>
                                )}
                            </>
                        )}
                    </Card>
                </div>

                <Soon
                    id="index-market"
                    title="Price of disk: index and market"
                    what="The index beside the market's price for a claim on the price of disk, the cap, and each settlement."
                />

                <div className="grid grid-cols-1 gap-2 md:grid-cols-3">
                    <Reserve plugin={plugin} user={user} holding={own?.holding.value ?? null} fuel={fuel?.enabled ? fuel : null} tokenLabel={tokenLabel} onSignIn={signIn} />
                    <Soon id="trade" title="Trade disk price" what="Protection against a rise in the price of disk without taking any disk from the network." />
                    <Soon id="fund" title="Fund the pool" what="Supplying the market's pool, which takes the other side of every trade and keeps its fee." />
                </div>

                <Card id="positions" title="Your positions" sub={user || undefined}>
                    {!user ? (
                        <SignIn what="what you hold and what giving it back would pay" onSignIn={signIn} />
                    ) : !own ? (
                        <p className="text-muted-foreground py-4 text-sm">Reading your disk…</p>
                    ) : (
                        <Positions own={own} onRetry={again} />
                    )}
                </Card>

                <Card id="history" title="History" sub="what each transaction did to your disk">
                    {!user ? (
                        <SignIn what="every reserve, use, free and give back of yours" onSignIn={signIn} />
                    ) : !own ? (
                        <p className="text-muted-foreground py-4 text-sm">Reading your history…</p>
                    ) : !own.holding.value ? (
                        <Unread problem={own.holding.problem ?? ""} onRetry={again} />
                    ) : own.history.problem ? (
                        <Unread problem={own.history.problem} onRetry={again} />
                    ) : (
                        <History holding={own.holding.value} rows={history} more={moreHistory} onOlder={() => void showOlder()} onKeep={keepHistory} />
                    )}
                </Card>

                {parameters()}
            </div>
        );
    };

    /** The producers' part: the settings, to read; the voting is not built. */
    const parameters = () => (
        <>
            <h2 className="pt-4 text-base font-semibold">Parameters</h2>
            <Soon id="proposals" title="Proposals" what="Each proposal to change a setting, who proposed it, and the producers' approvals." />
            <Card id="params" title="Parameters now" sub="every value a producer vote can change">
                {network?.params.value ? (
                    <table className="w-full text-sm">
                        <tbody>
                            {network.params.value.map((param) => (
                                <tr key={param.name} className="border-t first:border-t-0" data-testid="param">
                                    <td className="py-1 pr-3">{param.name}</td>
                                    <td className="py-1 text-right tabular-nums">{param.value}</td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                ) : (
                    <Unread problem={network?.params.problem ?? ""} onRetry={again} />
                )}
                <p className="text-muted-foreground pt-2 text-xs">To read. Proposing a change is not available here yet.</p>
            </Card>
            <Soon id="changes" title="History of changes" what="Every proposal, passed or not, with the value before and after." />
        </>
    );

    /** "Get resources": the account's fuel, filling it, auto-fill. First on the page: Home's link lands on it. */
    const get = () => (
        <Get
            plugin={plugin}
            user={user ?? ""}
            billing={overview?.billing === true}
            fuel={fuel}
            problem={own?.fuel.problem ?? autoFill?.problem ?? null}
            reading={Boolean(user) && overview?.billing === true && (!own || !autoFill)}
            overview={overview}
            kept={autoFill?.value ?? null}
            onSignIn={signIn}
            onRetry={again}
        />
    );

    /** What the figures below are drawn over, and as of which block: over them, in the page. */
    const controls = () => (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 pt-2" data-testid="controls">
            <div className="inline-flex overflow-hidden rounded-md border" role="group" aria-label="The range every chart is drawn over">
                {RANGES.map((r) => (
                    <button
                        key={r.days}
                        type="button"
                        aria-pressed={range.days === r.days}
                        className={`px-3 py-1 text-xs ${range.days === r.days ? "bg-muted font-semibold" : "text-muted-foreground"}`}
                        onClick={() => setRange(r)}
                        data-testid={`range-${r.days}`}
                    >
                        {r.label}
                    </button>
                ))}
            </div>
            {overview?.billing && (
                <button type="button" className="text-muted-foreground text-xs underline-offset-2 hover:underline" onClick={again} data-testid="again">
                    block {overview.block} · read again
                </button>
            )}
        </div>
    );

    return (
        <div className="rs-page bg-background text-foreground flex min-h-svh flex-col">
            {ownTab ? (
                <header className="rs-header flex min-h-14 shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-b px-4 py-2" data-testid="own-header">
                    <h1 className="text-base font-semibold">Resources</h1>
                    <span className="ml-auto" />
                    {user ? (
                        <>
                            <span className="text-muted-foreground text-sm" data-testid="whoami">
                                {user}
                            </span>
                            <AccountMenu />
                        </>
                    ) : user === "" ? (
                        <Button size="sm" variant="outline" onClick={signIn} data-testid="header-sign-in">
                            Sign in
                        </Button>
                    ) : null}
                </header>
            ) : (
                // (The dock's bar names the app; the page still has a first heading for whoever reads it by its headings.)
                <h1 className="sr-only">Resources</h1>
            )}
            <main className="flex min-h-0 flex-1 flex-col">{body()}</main>
        </div>
    );
};
