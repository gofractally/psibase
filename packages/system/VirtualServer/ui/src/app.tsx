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
import { Reserve } from "@/components/reserve";
import { type Network, type Own, useResources } from "@/hooks/use-resources";
import { type Day, type Move, type Overview, RANGES, type ResourcesPlugin } from "@/lib/plugin";
import { changeText, diskText, num, priceText, whenText } from "@/lib/words";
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
    const days = network.days.value ?? [];
    const prices = network.prices.value ?? [];
    const over = <T,>(rows: T[], of: (row: T) => string) => (rows.length ? changeText(num(of(rows[0])), num(of(rows[rows.length - 1])), rows.length, label) : "");
    const highest = Math.max(0, ...days.map((d) => num(d.surge_high)));
    return (
        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-6" data-testid="tiles">
            <Tile id="tile-cpu" label="CPU" text={overview.cpu_text} below={over(prices, (p) => p.cpu_close) || `${overview.cpu_usage_pct}% in use`} />
            <Tile id="tile-net" label="Network" text={overview.net_text} below={over(prices, (p) => p.net_close) || `${overview.net_usage_pct}% in use`} />
            <Tile id="tile-spot" label="Disk, spot" text={overview.spot_text} below={over(days, (d) => d.spot_close) || "from the curve"} />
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

const History = ({ rows, more, onOlder }: { rows: Move[]; more: boolean; onOlder: () => void }) =>
    rows.length === 0 ? (
        <p className="text-muted-foreground py-4 text-sm" data-testid="no-history">
            Nothing yet. Every reserve, use, free and give back of yours is listed here.
        </p>
    ) : (
        <>
            <div className="overflow-x-auto">
                <table className="w-full text-sm tabular-nums">
                    <thead>
                        <tr className="text-muted-foreground text-left text-xs">
                            <th className="py-1 pr-3 font-medium">When</th>
                            <th className="py-1 pr-3 font-medium">Action</th>
                            <th className="py-1 pr-3 text-right font-medium">Disk</th>
                            <th className="py-1 pr-3 text-right font-medium">Tokens</th>
                            <th className="py-1 pr-3 text-right font-medium">Reserved after</th>
                            <th className="py-1 pr-3 text-right font-medium">Average cost after</th>
                            <th className="py-1 font-medium">Detail</th>
                        </tr>
                    </thead>
                    <tbody>
                        {rows.map((move, i) => (
                            <tr key={`${move.block}-${i}`} className="border-t" data-testid="history-row" data-kind={move.kind}>
                                <td className="py-1 pr-3 whitespace-nowrap">{whenText(move.time) || `block ${move.block}`}</td>
                                <td className="py-1 pr-3 whitespace-nowrap">{move.action}</td>
                                <td className="py-1 pr-3 text-right whitespace-nowrap">{move.disk_text}</td>
                                <td className="py-1 pr-3 text-right whitespace-nowrap">{move.tokens_text || "—"}</td>
                                <td className="py-1 pr-3 text-right whitespace-nowrap">{move.reserved_text}</td>
                                <td className="py-1 pr-3 text-right whitespace-nowrap">{move.avg_cost_text || "—"}</td>
                                <td className="text-muted-foreground min-w-64 py-1">{move.detail}</td>
                            </tr>
                        ))}
                    </tbody>
                </table>
            </div>
            {more && (
                <p className="pt-2 text-center">
                    <Button variant="outline" size="sm" onClick={onOlder} data-testid="show-older">
                        Show older
                    </Button>
                </p>
            )}
        </>
    );

const Positions = ({ own }: { own: Own }) => {
    const holding = own.holding.value;
    if (!holding) return <Unread problem={own.holding.problem ?? ""} />;
    return (
        <>
            <div className="overflow-x-auto">
                <table className="w-full text-sm tabular-nums">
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
                            <td className="py-1 pr-3 whitespace-nowrap">Disk reserved</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap">{holding.reserved_text}</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap">{holding.avg_cost_text || "—"}</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap">{holding.spot_text}</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap" data-testid="position-value">
                                {holding.give_back_text}
                            </td>
                            <td className="text-muted-foreground min-w-64 py-1">
                                What giving it back pays: your average cost less {holding.give_back_fee_pct}, and never more than the curve releases. A
                                rise in the price adds nothing.
                            </td>
                        </tr>
                        {Number(holding.waiting) > 0 && (
                            <tr className="border-t" data-testid="position-waiting">
                                <td className="py-1 pr-3 whitespace-nowrap">Freed disk, waiting</td>
                                <td className="py-1 pr-3 text-right whitespace-nowrap">{holding.waiting_text}</td>
                                <td className="py-1 pr-3 text-right">—</td>
                                <td className="py-1 pr-3 text-right">—</td>
                                <td className="py-1 pr-3 text-right">—</td>
                                <td className="text-muted-foreground min-w-64 py-1">
                                    Your share of disk that others freed. It becomes reserved with your next transaction, by itself.
                                </td>
                            </tr>
                        )}
                        <tr className="border-t" data-testid="position-in-use">
                            <td className="py-1 pr-3 whitespace-nowrap">Disk in use</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap">{holding.in_use_text}</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap">{holding.cost_in_use_per_mb_text || "—"}</td>
                            <td className="py-1 pr-3 text-right whitespace-nowrap">{holding.spot_text}</td>
                            <td className="py-1 pr-3 text-right">—</td>
                            <td className="text-muted-foreground min-w-64 py-1">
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

/** What the charts of the network's disk draw, from its days. */
const diskSeries = (days: Day[]) => ({
    at: days.map((d) => d.day),
    system: days.map((d) => Number(d.system)),
    inUse: days.map((d) => Number(d.in_use)),
    reserved: days.map((d) => Number(d.reserved)),
    pool: days.map((d) => Number(d.pool)),
    capacity: days.map((d) => Number(d.capacity)),
    spot: days.map((d) => num(d.spot_close)),
    surge: days.map((d) => ({ open: num(d.surge_open), high: num(d.surge_high), low: num(d.surge_low), close: num(d.surge_close) })),
});

export const App = ({ plugin }: { plugin: ResourcesPlugin }) => {
    const [range, setRange] = useState<(typeof RANGES)[number]>(RANGES[2]);
    const { user, network, own, history, moreHistory, showOlder, again } = useResources(plugin, range.days);
    const { mutate: connect } = useConnectAccount();
    const signIn = () => connect();

    const overview = network?.overview.value ?? null;
    const symbol = overview?.symbol ?? "";
    const perMb = symbol ? `${symbol} per MB` : "per MB";
    const fuel = own?.fuel.value ?? null;

    const body = () => {
        if (user === undefined || !network) return <p className="text-muted-foreground p-6 text-sm">Reading the network…</p>;
        if (!overview) return <div className="p-4"><Unread problem={network.overview.problem ?? ""} /></div>;
        if (!overview.billing) {
            return (
                <div className="mx-auto w-full max-w-6xl space-y-2 p-3">
                    <Card id="no-billing" title="This network does not bill">
                        <p className="py-2 text-sm">
                            Using this network costs nothing now: CPU time, network use and disk have no price, and no disk is sold or reserved. If
                            billing is switched on, the prices and your disk are shown here.
                        </p>
                    </Card>
                    {parameters()}
                </div>
            );
        }
        const disk = diskSeries(network.days.value ?? []);
        const prices = network.prices.value ?? [];
        const priceAt = prices.map((p) => p.day);
        const ownDays = own?.days.value ?? [];
        const noDays = network.days.problem;
        return (
            <div className="mx-auto w-full max-w-6xl space-y-2 p-3">
                <Tiles overview={overview} network={network} label={range.label} />

                <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
                    <Card id="cpu-price" title="CPU price" sub={`${symbol} per ms`.trim()}>
                        {network.prices.problem ? (
                            <Unread problem={network.prices.problem} />
                        ) : (
                            <Chart
                                kind="line"
                                id="cpu"
                                title="CPU price by day"
                                days={priceAt}
                                series={{ label: "end of day", color: 1, values: prices.map((p) => num(p.cpu_close)) }}
                                format={priceText}
                            />
                        )}
                    </Card>
                    <Card id="net-price" title="Network price" sub={`${symbol} per kB`.trim()}>
                        {network.prices.problem ? (
                            <Unread problem={network.prices.problem} />
                        ) : (
                            <Chart
                                kind="line"
                                id="net"
                                title="Network price by day"
                                days={priceAt}
                                series={{ label: "end of day", color: 1, values: prices.map((p) => num(p.net_close)) }}
                                format={priceText}
                            />
                        )}
                    </Card>
                </div>

                <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
                    <Card id="disk-allocated" title="Disk allocated, whole network" sub="at each day's end">
                        <Key
                            entries={[
                                { label: "system, unpaid", swatch: "k3" },
                                { label: "in use", swatch: "k1" },
                                { label: "reserved", swatch: "k2" },
                                { label: "freed, waiting", swatch: "k4" },
                                { label: "dashed: capacity", swatch: null },
                            ]}
                        />
                        {noDays ? (
                            <Unread problem={noDays} />
                        ) : (
                            <Chart
                                kind="stack"
                                id="allocated"
                                title="Disk allocated by day"
                                days={disk.at}
                                series={[
                                    { label: "system", color: 3, values: disk.system },
                                    { label: "in use", color: 1, values: disk.inUse },
                                    { label: "reserved", color: 2, values: disk.reserved },
                                    { label: "freed, waiting", color: 4, values: disk.pool },
                                ]}
                                ceiling={{ label: "capacity", values: disk.capacity }}
                                format={diskText}
                            />
                        )}
                    </Card>
                    <Card id="disk-spot" title="Disk spot price" sub={`${perMb}, from the curve`}>
                        {noDays ? (
                            <Unread problem={noDays} />
                        ) : (
                            <Chart
                                kind="line"
                                id="spot"
                                title="Disk spot price by day"
                                days={disk.at}
                                series={{ label: "end of day", color: 1, values: disk.spot }}
                                format={priceText}
                            />
                        )}
                    </Card>
                </div>

                <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
                    <Card id="disk-surge" title="Disk surge fee" sub={`${perMb} · one candle a day`}>
                        <Key
                            entries={[
                                { label: "ended higher", swatch: "k1" },
                                { label: "ended lower", swatch: "hollow" },
                                { label: "wick: the day's high and low", swatch: null },
                            ]}
                        />
                        {noDays ? (
                            <Unread problem={noDays} />
                        ) : (
                            <Chart kind="candle" id="surge" title="Disk surge fee by day" days={disk.at} candles={disk.surge} format={priceText} fromZero />
                        )}
                    </Card>
                    <Card id="own-disk" title="Your disk" sub="at each day's end">
                        {!user ? (
                            <SignIn what="the disk you use and hold reserved" onSignIn={signIn} />
                        ) : !own ? (
                            <p className="text-muted-foreground py-4 text-sm">Reading your disk…</p>
                        ) : own.days.problem ? (
                            <Unread problem={own.days.problem} />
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
                                    title="Your disk by day"
                                    days={ownDays.map((d) => d.day)}
                                    series={[
                                        { label: "in use", color: 1, values: ownDays.map((d) => Number(d.in_use)) },
                                        { label: "reserved", color: 2, values: ownDays.map((d) => Number(d.reserved)) },
                                    ]}
                                    format={diskText}
                                    least={1_000_000}
                                    empty="You have used and reserved no disk in this range."
                                />
                                {Number(own.holding.value?.waiting ?? 0) > 0 && (
                                    <p className="text-muted-foreground pt-1 text-xs" data-testid="own-waiting">
                                        {own.holding.value?.waiting_text} waiting: your share of freed disk becomes reserved with your next transaction.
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
                    <Reserve plugin={plugin} user={user} holding={own?.holding.value ?? null} fuel={fuel?.enabled ? fuel : null} symbol={symbol} onSignIn={signIn} />
                    <Soon id="trade" title="Trade disk price" what="Protection against a rise in the price of disk without taking any disk from the network." />
                    <Soon id="fund" title="Fund the pool" what="Supplying the market's pool, which takes the other side of every trade and keeps its fee." />
                </div>

                <Card id="positions" title="Your positions" sub={user || undefined}>
                    {!user ? (
                        <SignIn what="what you hold and what giving it back would pay" onSignIn={signIn} />
                    ) : !own ? (
                        <p className="text-muted-foreground py-4 text-sm">Reading your disk…</p>
                    ) : (
                        <Positions own={own} />
                    )}
                </Card>

                <Card id="history" title="History" sub="your disk">
                    {!user ? (
                        <SignIn what="every reserve, use, free and give back of yours" onSignIn={signIn} />
                    ) : !own ? (
                        <p className="text-muted-foreground py-4 text-sm">Reading your history…</p>
                    ) : own.history.problem ? (
                        <Unread problem={own.history.problem} />
                    ) : (
                        <History rows={history} more={moreHistory} onOlder={() => void showOlder()} />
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
                    <Unread problem={network?.params.problem ?? ""} />
                )}
                <p className="text-muted-foreground pt-2 text-xs">To read. Proposing a change is not available here yet.</p>
            </Card>
            <Soon id="changes" title="History of changes" what="Every proposal, passed or not, with the value before and after." />
        </>
    );

    return (
        <div className="bg-background text-foreground flex min-h-svh flex-col">
            <header className="flex min-h-14 shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-b px-4 py-2">
                <h1 className="text-base font-semibold">Resources</h1>
                <div className="inline-flex overflow-hidden rounded-md border" role="group" aria-label="The range every chart is drawn over">
                    {RANGES.map((r) => (
                        <button
                            key={r.days}
                            type="button"
                            aria-pressed={range.days === r.days}
                            className={`px-2.5 py-1 text-xs ${range.days === r.days ? "bg-muted font-semibold" : "text-muted-foreground"}`}
                            onClick={() => setRange(r)}
                            data-testid={`range-${r.days}`}
                        >
                            {r.label}
                        </button>
                    ))}
                </div>
                {overview?.billing && (
                    <button type="button" className="text-muted-foreground text-xs underline-offset-2 hover:underline" onClick={again} data-testid="again">
                        as of block {overview.block} · read again
                    </button>
                )}
                <span className="ml-auto" />
                {user ? (
                    <>
                        <span className="text-muted-foreground text-sm" data-testid="whoami">
                            {user}
                            {fuel?.enabled ? ` · fuel ${fuel.balance_text}${symbol ? ` ${symbol}` : ""}` : ""}
                        </span>
                        <AccountMenu />
                    </>
                ) : user === "" ? (
                    <Button size="sm" variant="outline" onClick={signIn} data-testid="header-sign-in">
                        Sign in
                    </Button>
                ) : null}
            </header>
            <main className="flex min-h-0 flex-1 flex-col">{body()}</main>
        </div>
    );
};
