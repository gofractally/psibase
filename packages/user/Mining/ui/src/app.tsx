// The Mining page (gofractally/psibase#2506; psi.md "Mining in the
// browser"). One press starts it. The account signed in is the account
// paid. What it shows: hashes a second, the target, how long a proof is
// expected to take at that rate, proofs found, and ONE amount earned with
// ONE Claim button (gofractally/psibase#2550).
import { Pickaxe } from "lucide-react";

import { AccountName } from "@/components/account-name";
import { useEarned } from "@/hooks/use-earned";
import { type Found, useMiner } from "@/hooks/use-miner";
import { earnedShown } from "@/lib/earned";
import type { MiningPlugin } from "@/lib/plugin";
import { amountWords, rateWords, shortHex, waitWords } from "@/lib/words";
import { AccountMenu } from "@shared/components/account-menu";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { Button } from "@shared/shadcn/ui/button";
import { Label } from "@shared/shadcn/ui/label";
import { Switch } from "@shared/shadcn/ui/switch";

const Figure = ({ id, label, value, note }: { id: string; label: string; value: string; note?: string }) => (
    <div className="bg-card rounded-lg border p-3">
        <div className="text-muted-foreground text-xs">{label}</div>
        <div id={id} className="mt-1 break-words text-lg font-semibold tabular-nums">
            {value}
        </div>
        {note && <div className="text-muted-foreground mt-0.5 text-xs">{note}</div>}
    </div>
);

const stateWords: Record<Found["state"], string> = {
    sent: "sent",
    waiting: "waits for its window to close",
    credited: "counted",
    gone: "counted",
    refused: "not taken",
    dropped: "dropped: found too late to send",
};

export const App = ({ plugin }: { plugin: MiningPlugin }) => {
    const m = useMiner(plugin);
    const e = useEarned(plugin, m.user || undefined);
    const earned = earnedShown(e.earned);
    const { mutate: signIn } = useConnectAccount();
    const mining = m.phase === "mining" || m.phase === "paused" || m.phase === "starting";
    const token = m.work?.tokenLabel ?? "";
    const precision = m.work?.precision ?? 0;
    const taken = m.found.filter((f) => f.state !== "refused" && f.state !== "dropped");
    const usesGraphics = m.engine === "gpu" && m.graphics.state === "ready";
    const most = Math.max(1, navigator.hardwareConcurrency || 4);

    return (
        <main aria-label="Mining" className="mx-auto flex min-h-screen w-full max-w-2xl flex-col gap-5 p-4">
            <header data-dock-hide="" className="flex items-center justify-between gap-2">
                <h1 className="flex items-center gap-2 text-xl font-semibold">
                    <Pickaxe className="size-5" aria-hidden /> Mining
                </h1>
                <AccountMenu />
            </header>

            <p id="what" className="text-muted-foreground text-sm">
                A faucet for test networks and a network&apos;s first days: your browser hashes, and proofs share a pot.
            </p>

            {m.user === "" && (
                <div id="signed-out" className="bg-card flex flex-col items-start gap-3 rounded-lg border p-4">
                    <div className="font-medium">Sign in to mine.</div>
                    <Button id="sign-in" onClick={() => signIn()}>
                        Sign in
                    </Button>
                </div>
            )}

            {m.user && (
                <>
                    <div className="flex flex-col gap-3 sm:flex-row sm:items-center">
                        {mining ? (
                            <Button id="stop" size="lg" variant="outline" className="h-14 text-base sm:w-56" onClick={m.stop}>
                                Stop
                            </Button>
                        ) : (
                            <Button id="start" size="lg" className="h-14 text-base sm:w-56" onClick={() => void m.start()}>
                                Start mining
                            </Button>
                        )}
                        <div id="status" className="text-sm">
                            {m.phase === "idle" && (
                                <>
                                    Pays <AccountName name={m.user} />.
                                </>
                            )}
                            {m.phase === "starting" && "Starting…"}
                            {m.phase === "mining" && (
                                <>
                                    Mining for <AccountName name={m.user} />.
                                </>
                            )}
                            {m.phase === "paused" && "Paused while this page is hidden."}
                            {m.phase === "not-started" && "Mining has not been started on this network."}
                        </div>
                    </div>

                    {/* WHAT WAS EARNED: one amount, which grows as proofs are counted, and one press that claims all of it. */}
                    <div id="earned-card" className="bg-card flex flex-col gap-2 rounded-lg border p-4">
                        <div className="flex items-center justify-between gap-3">
                            <div>
                                <div className="text-muted-foreground text-xs">Earned</div>
                                <div id="earned" className="mt-1 break-words text-2xl font-semibold tabular-nums">
                                    {earned.amount}
                                </div>
                            </div>
                            <Button id="claim" size="lg" disabled={!earned.canClaim} onClick={() => void e.claim()}>
                                {earned.button}
                            </Button>
                        </div>
                        <div className="text-muted-foreground text-xs">Each proof adds to it when its window closes. Claim sends all of it to your Wallet in one transfer.</div>
                        {e.said && (
                            <div id="claimed" role={e.said.ok ? "status" : "alert"} className={e.said.ok ? "text-sm" : "text-destructive text-sm"}>
                                {e.said.words}
                            </div>
                        )}
                    </div>

                    {m.failure && (
                        <div id="failure" role="alert" className="text-destructive text-sm">
                            {m.failure}
                        </div>
                    )}

                    <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
                        <Figure id="rate" label="Hashes a second" value={rateWords(m.rate)} note={usesGraphics ? "graphics processor" : `${m.threads} thread${m.threads === 1 ? "" : "s"}`} />
                        <Figure id="wait" label="A proof is expected" value={m.wait ? waitWords(m.wait) : "—"} note={m.wait ? "at this rate" : undefined} />
                        <Figure id="target" label="Target" value={m.work ? shortHex(m.work.target) : "—"} note={m.expected ? `one hash in ${rateWords(m.expected)}` : undefined} />
                        <Figure id="proofs" label="Proofs taken" value={String(taken.length)} note={m.notSent > 0 ? `${m.notSent} more found and not sent: one is sent at a time` : undefined} />
                        <Figure id="pot" label="A window's pot" value={m.work ? `${amountWords(m.work.pot, precision)} ${token}`.trim() : "Shown when you start"} note="shared by its proofs" />
                    </div>

                    {/* THE HONEST LINE: said whenever the wait is long, in plain words. */}
                    {m.wait > 3600 && (
                        <p id="honest" className="rounded-lg border border-amber-500/50 bg-amber-500/10 p-3 text-sm">
                            At this rate a proof is expected {waitWords(m.wait)}. Machines built for this hash mine the same pot; a browser earns next to nothing beside them.
                        </p>
                    )}

                    <div className="bg-card flex flex-col gap-4 rounded-lg border p-4">
                        {m.graphics.state === "ready" && (
                            <div className="flex items-center justify-between gap-3">
                                <Label htmlFor="use-graphics">Use the graphics processor</Label>
                                <Switch id="use-graphics" checked={m.engine === "gpu"} onCheckedChange={(on) => m.setEngine(on ? "gpu" : "threads")} />
                            </div>
                        )}
                        {!usesGraphics && (
                            <div className="flex items-center justify-between gap-3">
                                <Label>Threads</Label>
                                <div className="flex items-center gap-2">
                                    <Button id="fewer" variant="outline" size="icon" aria-label="One thread fewer" disabled={m.threads <= 1} onClick={() => m.setThreads(m.threads - 1)}>
                                        −
                                    </Button>
                                    <span id="threads" className="w-8 text-center font-semibold tabular-nums">
                                        {m.threads}
                                    </span>
                                    <Button id="more" variant="outline" size="icon" aria-label="One thread more" disabled={m.threads >= most} onClick={() => m.setThreads(m.threads + 1)}>
                                        +
                                    </Button>
                                </div>
                            </div>
                        )}
                        <div className="flex flex-col gap-2">
                            <div className="flex items-center justify-between gap-3">
                                <Label htmlFor="effort">Effort</Label>
                                <span id="effort-value" className="text-sm font-semibold tabular-nums">
                                    {Math.round(m.effort * 100)}%
                                </span>
                            </div>
                            <input
                                id="effort"
                                type="range"
                                min={10}
                                max={100}
                                step={10}
                                value={Math.round(m.effort * 100)}
                                onChange={(event) => m.setEffort(Number(event.target.value) / 100)}
                                className="accent-primary w-full"
                            />
                        </div>
                        <div className="flex items-center justify-between gap-3">
                            <Label htmlFor="keep-going">Keep mining when this page is hidden</Label>
                            <Switch id="keep-going" checked={m.keepGoing} onCheckedChange={m.setKeepGoing} />
                        </div>
                    </div>

                    {m.found.length > 0 && (
                        <ul id="found" className="flex flex-col gap-1 text-sm">
                            {m.found.slice(0, 12).map((f, i) => (
                                <li key={i} data-state={f.state} className="flex items-baseline justify-between gap-3 border-b py-1 last:border-b-0">
                                    <span className="font-mono text-xs">{f.state === "refused" || f.state === "dropped" ? "a proof" : shortHex(f.hash)}</span>
                                    <span className={f.state === "refused" || f.state === "dropped" ? "text-muted-foreground" : ""}>
                                        {f.state === "credited" && f.amount > 0n ? `earned ${amountWords(f.amount, precision)} ${token}`.trim() : stateWords[f.state]}
                                        {f.state === "refused" && f.note ? `: ${f.note}` : ""}
                                    </span>
                                </li>
                            ))}
                        </ul>
                    )}

                    {m.graphics.state === "none" && (
                        <p id="graphics" className="text-muted-foreground text-xs">
                            No graphics processor to compute on here ({m.graphics.why}): mining runs on threads.
                        </p>
                    )}
                    {m.graphics.state === "wrong" && (
                        <p id="graphics" className="text-muted-foreground text-xs">
                            The graphics processor ({m.graphics.adapter}) is not used: {m.graphics.why}.
                        </p>
                    )}
                    {m.graphics.state === "ready" && (
                        <p id="graphics" className="text-muted-foreground text-xs">
                            Graphics processor: {m.graphics.adapter}.
                        </p>
                    )}
                </>
            )}
        </main>
    );
};
