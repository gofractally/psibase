// ALL BILLING IN ONE PLACE. What the person pays the network itself (fuel, storage on chain) and each of their
// hosts (storage, transfer, relay): what was used, what is paid ahead, what the host lets run up, what is left, the prices, a
// statement for each month, and a way to add to a balance. Everything shown comes through src/data.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";

import { type HostBill, type NetworkBill, type Psi, data } from "@/data";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@shared/shadcn/ui/dialog";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

import { go, useRoute } from "./route";
import { ago, monthName, size, sum, why } from "./words";

const tall = "narrow:h-11 narrow:px-4";

// (The page's package has no icon set; these few marks are drawn here.)
const CircleAlert = ({ className }: { className?: string }) => (
    <svg aria-hidden viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" className={className}>
        <circle cx="12" cy="12" r="10" />
        <path d="M12 8v4M12 16h.01" />
    </svg>
);
const ArrowLeft = () => <span aria-hidden>←</span>;
const useBilling = () => useQuery({ queryKey: ["billing"], queryFn: () => data.billing() });

const Box = ({ children, className }: { children: ReactNode; className?: string }) => <section className={cn("bg-card rounded-2xl border p-4", className)}>{children}</section>;

const Note = ({ children, tone }: { children: ReactNode; tone: "warn" | "bad" }) => (
    <p role="status" className={cn("mt-3 flex items-start gap-2 rounded-xl border p-3 text-sm", tone === "warn" ? "border-amber-600/60" : "border-destructive/60")}>
        <CircleAlert className={cn("mt-0.5 size-4 flex-none", tone === "warn" ? "text-amber-600" : "text-destructive")} />
        <span>{children}</span>
    </p>
);

const Failed = ({ error, again }: { error: unknown; again: () => void }) => (
    <div role="alert" className="border-destructive/50 mx-auto mt-10 max-w-md rounded-2xl border p-5 text-center">
        <CircleAlert className="text-destructive mx-auto mb-2 size-6" />
        <p className="mb-3">{why(error)}</p>
        <Button variant="outline" size="lg" className={tall} onClick={again}>
            Try again
        </Button>
    </div>
);

/** A quantity against its bound. With no bound, the figure alone. */
const Meter = ({ name, used, of, words }: { name: string; used: number; of?: number; words: string }) => (
    <div>
        <div className="flex justify-between gap-3 text-sm">
            <span className="text-muted-foreground">{name}</span>
            <span>{words}</span>
        </div>
        {of ? (
            <div className="bg-muted mt-1 h-1.5 overflow-hidden rounded-full" role="meter" aria-label={name} aria-valuemin={0} aria-valuemax={of} aria-valuenow={used}>
                <div className={cn("h-full rounded-full", used / of > 0.9 ? "bg-amber-500" : "bg-primary")} style={{ width: `${Math.min(100, (100 * used) / of)}%` }} />
            </div>
        ) : null}
    </div>
);

const Amount = ({ name, psi, sub }: { name: string; psi: Psi; sub?: ReactNode }) => (
    <div>
        <div className="text-muted-foreground text-sm">{name}</div>
        <div className="text-2xl font-semibold tabular-nums">
            {psi} <span className="text-muted-foreground text-base font-normal">PSI</span>
        </div>
        {sub && <div className="text-muted-foreground text-sm">{sub}</div>}
    </div>
);

/** Paying from the wallet: fuel, or a host's balance. */
const PaySheet = ({ title, words, wallet, pay, shut }: { title: string; words: ReactNode; wallet: Psi; pay: (amount: Psi) => Promise<void>; shut: () => void }) => {
    const client = useQueryClient();
    const [amount, setAmount] = useState("10");
    const paying = useMutation({ mutationFn: () => pay(Number(amount).toFixed(2)), onSuccess: () => (client.invalidateQueries({ queryKey: ["billing"] }), shut()) });
    const fault = !(Number(amount) > 0) ? "Give an amount above 0." : Number(amount) > Number(wallet) ? `Your wallet holds ${wallet} PSI.` : "";
    return (
        <Dialog open onOpenChange={(now) => !now && shut()}>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>{title}</DialogTitle>
                    <DialogDescription>{words}</DialogDescription>
                </DialogHeader>
                <div className="flex flex-wrap gap-2">
                    {["5", "10", "25"].map((choice) => (
                        <Button key={choice} variant={amount === choice ? "default" : "outline"} size="lg" className={tall} onClick={() => setAmount(choice)}>
                            {choice} PSI
                        </Button>
                    ))}
                    <label className="flex flex-1 items-center gap-2">
                        <span className="sr-only">Another amount</span>
                        <input inputMode="decimal" className="bg-background h-9 w-full min-w-24 rounded-lg border px-3 narrow:h-11" value={amount} onChange={(e) => setAmount(e.target.value.replace(/[^0-9.]/g, ""))} />
                        <span className="text-muted-foreground">PSI</span>
                    </label>
                </div>
                <p className="text-muted-foreground text-sm">Paid from your wallet ({wallet} PSI). One transaction.</p>
                {(fault || paying.isError) && <p className="text-destructive text-sm">{fault || why(paying.error)}</p>}
                <DialogFooter>
                    <Button variant="ghost" size="lg" className={tall} onClick={shut}>
                        Cancel
                    </Button>
                    <Button size="lg" className={tall} disabled={!!fault || paying.isPending} onClick={() => paying.mutate()}>
                        {paying.isPending ? "Paying…" : `Pay ${Number(amount) > 0 ? Number(amount).toFixed(2) : ""} PSI`}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
};

const lowFuel = (network: NetworkBill) => Number(network.fuel) < 1;

const NetworkCard = ({ network }: { network: NetworkBill }) => (
    <Box>
        <h2 className="flex items-center gap-2 text-lg font-semibold">
            Psinet itself
        </h2>
        <p className="text-muted-foreground text-sm">What every node keeps and does for you: transactions and anything stored on chain.</p>
        <div className="mt-3 grid grid-cols-2 gap-4 narrow:grid-cols-1">
            <div>
                <Amount name="Fuel" psi={network.fuel} sub={`${network.fuelUsedThisMonth} PSI used this month · ${network.autoFill ? `refills to ${network.autoFill.to} when under ${network.autoFill.below}` : "does not refill by itself"}`} />
                <div className="mt-2 flex flex-wrap gap-2">
                    <Button size="lg" className={tall} variant={lowFuel(network) ? "default" : "outline"} onClick={() => go("/?sheet=fuel")}>
                        Buy fuel
                    </Button>
                    <Button variant="ghost" size="lg" className={tall} onClick={() => go("/host/network")}>
                        Statements
                    </Button>
                </div>
            </div>
            <div className="grid content-start gap-2">
                <Meter name="Kept on chain" used={network.storedBytes} of={network.reservedBytes} words={`${size(network.storedBytes)} of ${size(network.reservedBytes)} reserved`} />
                <p className="text-muted-foreground text-sm">
                    One more MB costs {network.pricePerMb} PSI now; giving one back credits {network.creditPerMb} PSI.
                </p>
            </div>
        </div>
        {lowFuel(network) && <Note tone="warn">Fuel is nearly out. Without fuel your transactions wait: nothing you do on Psinet is sent until you buy more.</Note>}
    </Box>
);

/** Reads and relay credentials are stopped: more is used than is paid ahead plus what the host lets run up. */
const refused = (host: HostBill) => !host.unlimited && Number(host.left) < 0;
/** Little is left: under a tenth of what is paid ahead plus what the host lets run up. */
const lowBalance = (host: HostBill) => !host.unlimited && !refused(host) && Number(host.left) < 0.2 * (Number(host.prepaid) + Number(host.grace));

/** What a host says where it has stopped, or is about to. */
const Standing = ({ host }: { host: HostBill }) =>
    refused(host) ? (
        <Note tone="bad">
            {host.name} has stopped reads and its relay for you. You have used {host.owed} PSI there that is not paid for: more than the {host.prepaid} PSI you paid ahead plus the {host.grace} PSI it lets you run up. Nothing is deleted. Pay ahead{" "}
            {(-Number(host.left)).toFixed(2)} PSI or more and it goes on.
        </Note>
    ) : lowBalance(host) ? (
        <Note tone="warn">
            Only {host.left} PSI of use is left at {host.name}. When it is used up, reads and its relay stop until you pay ahead; nothing is deleted.
        </Note>
    ) : null;

const HostFigures = ({ host }: { host: HostBill }) => (
    <div className="mt-3 grid grid-cols-2 gap-4 narrow:grid-cols-1">
        <div className="grid content-start gap-3">
            {host.unlimited ? (
                <div>
                    <div className="text-muted-foreground text-sm">Left before reads stop</div>
                    <div className="text-2xl font-semibold">Unlimited</div>
                    <div className="text-muted-foreground text-sm">The administrator of this host's node set no limit for your account. What you use is still counted and stated.</div>
                </div>
            ) : (
                <Amount name={refused(host) ? "Over by" : "Left before reads stop"} psi={refused(host) ? (-Number(host.left)).toFixed(2) : host.left} sub="Paid ahead, plus what the host lets you run up, less what you have used and it has not drawn." />
            )}
            <dl className="grid grid-cols-[1fr_auto] gap-x-3 gap-y-1 text-sm">
                <dt className="text-muted-foreground">Paid ahead</dt>
                <dd className="text-right tabular-nums">{host.prepaid} PSI</dd>
                <dt className="text-muted-foreground">The host lets you run up</dt>
                <dd className="text-right tabular-nums">{host.unlimited ? "no limit" : `${host.grace} PSI`}</dd>
                <dt className="text-muted-foreground">Used, not yet drawn</dt>
                <dd className="text-right tabular-nums">{host.owed} PSI</dd>
                <dt className="text-muted-foreground">Drawn by the host so far</dt>
                <dd className="text-right tabular-nums">{host.drawn} PSI</dd>
            </dl>
        </div>
        <div className="grid content-start gap-2">
            <Meter name="Storage" used={host.used.storageBytes} of={host.quotaBytes} words={`${size(host.used.storageBytes)}${host.quotaBytes ? ` of ${size(host.quotaBytes)}` : ""}`} />
            <Meter name="Transfer this month" used={host.used.transferBytes} words={size(host.used.transferBytes)} />
            <Meter name="Relay this month" used={host.used.relayBytes} words={host.offersRelay ? size(host.used.relayBytes) : "not offered by this host"} />
        </div>
    </div>
);

const HostCard = ({ host }: { host: HostBill }) => (
    <Box>
        <div className="flex flex-wrap items-center gap-2">
            <h2 className="flex items-center gap-2 text-lg font-semibold">
                {host.name}
            </h2>
            <span className="text-muted-foreground text-sm">{host.domain}</span>
        </div>
        {!host.reachable && (
            <Note tone="warn">
                {host.name} is not answering. These are the figures from {ago(host.asOf)}; nothing can be paid to it until it answers.
            </Note>
        )}
        <Standing host={host} />
        <HostFigures host={host} />
        <div className="mt-3 flex flex-wrap gap-2">
            <Button size="lg" className={tall} variant={lowBalance(host) || refused(host) ? "default" : "outline"} disabled={!host.reachable} onClick={() => go(`/host/${host.account}?sheet=top-up`)}>
                Top up
            </Button>
            <Button variant="ghost" size="lg" className={tall} onClick={() => go(`/host/${host.account}`)}>
                Prices and statements
            </Button>
        </div>
    </Box>
);

const Overview = ({ sheet }: { sheet: string | null }) => {
    const billing = useBilling();
    if (billing.isPending)
        return (
            <div aria-busy className="grid gap-3">
                <Skeleton className="h-10 w-72 rounded-xl" />
                <Skeleton className="h-44 rounded-2xl" />
                <Skeleton className="h-52 rounded-2xl" />
            </div>
        );
    if (billing.isError) return <Failed error={billing.error} again={() => billing.refetch()} />;
    const { wallet, network, hosts } = billing.data;
    return (
        <div className="grid gap-4">
            <header>
                <h1 className="text-2xl font-semibold">What you pay</h1>
                <p className="text-muted-foreground mt-1 max-w-[68ch]">
                    Everything billed to @alice, in one place: Psinet itself, and each host you use. This month so far:{" "}
                    <b className="text-foreground">{sum(network.fuelUsedThisMonth, ...hosts.map((h) => h.chargedThisMonth))} PSI</b>. Your wallet holds <b className="text-foreground">{wallet} PSI</b>.
                </p>
            </header>
            <NetworkCard network={network} />
            {hosts.length ? (
                hosts.map((host) => <HostCard key={host.account} host={host} />)
            ) : (
                <Box className="py-8 text-center">
                    <p className="mx-auto max-w-[50ch]">You use no host, so there is nothing else to pay. A host can keep sealed files for you, hold your mail while you are away and connect your calls.</p>
                    <p className="text-muted-foreground mt-2 text-sm">Hosts are chosen in the Hosts app.</p>
                </Box>
            )}
            {sheet === "fuel" && (
                <PaySheet title="Buy fuel" words="Fuel pays for your transactions on Psinet. It is spent as you use it and is not returned." wallet={wallet} pay={(amount) => data.buyFuel(amount)} shut={() => go("/")} />
            )}
        </div>
    );
};

const Statement = ({ payee, month, name }: { payee: string; month: string; name: string }) => {
    const statement = useQuery({ queryKey: ["statement", payee, month], queryFn: () => data.statement(payee, month) });
    if (statement.isPending) return <Skeleton className="mt-3 h-48 rounded-2xl" />;
    if (statement.isError) return <Failed error={statement.error} again={() => statement.refetch()} />;
    const s = statement.data;
    return (
        <Box className="mt-3">
            <h2 className="text-lg font-semibold">
                {name}, {monthName(s.month)} {s.open && <span className="text-muted-foreground text-sm font-normal">· so far</span>}
            </h2>
            <table className="mt-2 w-full text-left">
                <thead className="text-muted-foreground text-sm narrow:hidden">
                    <tr>
                        <th className="py-1 font-normal">What</th>
                        <th className="font-normal">How much</th>
                        <th className="font-normal">Price</th>
                        <th className="text-right font-normal">PSI</th>
                    </tr>
                </thead>
                <tbody>
                    {s.lines.map((line, i) => (
                        <tr key={i} className="border-t narrow:grid narrow:grid-cols-[1fr_auto] narrow:py-2">
                            <td className="py-2 capitalize narrow:py-0 narrow:font-medium">{line.what}</td>
                            <td className="narrow:order-3 narrow:col-span-2 narrow:text-sm">{line.quantity}</td>
                            <td className="text-muted-foreground narrow:order-4 narrow:col-span-2 narrow:text-sm">{line.price}</td>
                            <td className="text-right tabular-nums narrow:order-2">{line.psi}</td>
                        </tr>
                    ))}
                </tbody>
                <tfoot>
                    <tr className="border-t font-semibold narrow:grid narrow:grid-cols-[1fr_auto] narrow:py-2">
                        <td className="py-2 narrow:py-0" colSpan={3}>
                            Total
                        </td>
                        <td className="text-right tabular-nums">{s.total}</td>
                    </tr>
                </tfoot>
            </table>
            {payee !== "network" && (
                <p className="text-muted-foreground text-sm">
                    {Number(s.drawn) > 0 ? `${name} has drawn ${s.drawn} PSI for this month from what you paid ahead.` : `${name} has drawn nothing for this month yet.`} What is used and not drawn is carried on: it does not start again with a month.
                </p>
            )}
        </Box>
    );
};

const Payee = ({ payee, month, sheet }: { payee: string; month?: string; sheet: string | null }) => {
    const billing = useBilling();
    const months = useQuery({ queryKey: ["months", payee], queryFn: () => data.months(payee) });
    const back = (
        <Button variant="ghost" size="lg" className={cn("-ml-2", tall)} onClick={() => go("/")}>
            <ArrowLeft /> What you pay
        </Button>
    );
    if (billing.isPending) return <div>{back}<Skeleton className="mt-3 h-52 rounded-2xl" /></div>;
    if (billing.isError) return <div>{back}<Failed error={billing.error} again={() => billing.refetch()} /></div>;
    const host = billing.data.hosts.find((h) => h.account === payee);
    if (payee !== "network" && !host) return <div>{back}<p className="text-muted-foreground py-16 text-center">@{payee} is not one of your hosts.</p></div>;
    const name = host?.name ?? "Psinet itself";
    const shown = month ?? months.data?.[0];
    return (
        <div>
            {back}
            {host && month && (
                <h1 className="mt-2 text-2xl font-semibold">
                    {host.name} <span className="text-muted-foreground text-base font-normal">{host.domain}</span>
                </h1>
            )}
            {host && !month && (
                <Box className="mt-2">
                    <div className="flex flex-wrap items-center gap-2">
                        <h1 className="flex items-center gap-2 text-2xl font-semibold">
                            {host.name}
                        </h1>
                        <span className="text-muted-foreground">{host.domain}</span>
                        <Button size="lg" className={cn("ml-auto narrow:ml-0 narrow:w-full", tall)} disabled={!host.reachable} onClick={() => go(`/host/${host.account}?sheet=top-up`)}>
                            Top up
                        </Button>
                    </div>
                    {!host.reachable && (
                        <Note tone="warn">
                            {host.name} is not answering. These are the figures from {ago(host.asOf)}.
                        </Note>
                    )}
                    <Standing host={host} />
                    <HostFigures host={host} />
                    <h3 className="mt-4 mb-1 font-semibold">Its prices</h3>
                    <dl className="grid grid-cols-[10rem_1fr] gap-x-3 gap-y-1 text-sm narrow:grid-cols-[7rem_1fr]">
                        <dt className="text-muted-foreground">Storage</dt>
                        <dd>{host.prices.storage} PSI per GB kept thirty days</dd>
                        <dt className="text-muted-foreground">Transfer</dt>
                        <dd>{host.prices.transfer} PSI per GB sent or received</dd>
                        <dt className="text-muted-foreground">Relay</dt>
                        <dd>{host.offersRelay ? "offered: what it carries is counted as transfer, at the same price" : "not offered"}</dd>
                        <dt className="text-muted-foreground">Before paying</dt>
                        <dd>{host.unlimited ? "no limit for your account" : `up to ${host.grace} PSI of use, at the host's own risk`}</dd>
                    </dl>
                </Box>
            )}
            {!host && <h1 className="mt-2 text-2xl font-semibold">Psinet itself</h1>}
            <div className="mt-4 flex flex-wrap items-center gap-2">
                <h3 className="font-semibold">Statements</h3>
                {months.data?.map((m) => (
                    <Button key={m} variant={m === shown ? "default" : "outline"} size="lg" className={tall} onClick={() => go(`/host/${payee}/${m}`)}>
                        {monthName(m)}
                    </Button>
                ))}
            </div>
            {shown && <Statement payee={payee} month={shown} name={name} />}
            {host && sheet === "top-up" && (
                <PaySheet
                    title={`Top up ${host.name}`}
                    words={
                        <>
                            What you add is kept on Psinet for {host.name} to take from as you use it, at the prices it posts; it cannot take more than you used. It does not come back by itself: to have what is left returned you close
                            your account with {host.name}, which takes {host.noticeDays} days' notice. {host.prepaid} PSI is there now{Number(host.owed) > 0 ? `, and ${host.owed} PSI of use is not yet drawn from it` : ""}.
                        </>
                    }
                    wallet={billing.data.wallet}
                    pay={(amount) => data.topUpHost(host.account, amount)}
                    shut={() => go(`/host/${host.account}`)}
                />
            )}
        </div>
    );
};

export const Billing = () => {
    const route = useRoute();
    const sheet = route.asked.get("sheet");
    return (
        <main className="bg-background text-foreground h-full overflow-auto p-6 narrow:p-4">
            <div className="mx-auto max-w-[900px]">{route.parts[0] === "host" && route.parts[1] ? <Payee key={route.parts[1]} payee={route.parts[1]} month={route.parts[2]} sheet={sheet} /> : <Overview sheet={sheet} />}</div>
        </main>
    );
};
