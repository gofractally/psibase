// "Reserve disk": an amount, the three parts of its price and their total,
// and what giving it back would pay; or, the other way, what giving an
// amount back pays now. Every figure is the plugin's quote, an estimate,
// and is said to be one.
import { useEffect, useRef, useState } from "react";

import type { Fuel, Holding, Quote, ResourcesPlugin } from "@/lib/plugin";
import { bytesOf, num, why } from "@/lib/words";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";

import { Card } from "./card";

type Mode = "reserve" | "give-back";

const Row = ({ id, label, value, total }: { id: string; label: string; value: string; total?: boolean }) => (
    <>
        <dt className={total ? "border-t pt-1 font-semibold" : "text-muted-foreground"}>{label}</dt>
        <dd className={`text-right tabular-nums ${total ? "border-t pt-1 font-semibold" : ""}`} data-testid={id}>
            {value}
        </dd>
    </>
);

export const Reserve = ({
    plugin,
    user,
    holding,
    fuel,
    tokenLabel,
    onSignIn,
}: {
    plugin: ResourcesPlugin;
    /** "": nobody is signed in. */
    user: string;
    holding: Holding | null;
    fuel: Fuel | null;
    /** What the billing token is called; empty: the network does not bill. */
    tokenLabel: string;
    onSignIn: () => void;
}) => {
    const [mode, setMode] = useState<Mode>("reserve");
    const [typed, setTyped] = useState("1");
    const [quote, setQuote] = useState<Quote | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [done, setDone] = useState<string | null>(null);
    const asked = useRef(0);

    const bytes = bytesOf(typed);
    // The holding changes when a command was applied: the quote is asked again.
    const held = holding ? `${holding.reserved}/${holding.in_use}` : "";

    useEffect(() => {
        const mine = ++asked.current;
        if (bytes === null) {
            setQuote(null);
            setProblem(typed.trim() ? "An amount is megabytes, as a number: 64, or 0.5." : null);
            return;
        }
        void plugin
            .call("quote", { bytes })
            .then((answer) => {
                if (mine !== asked.current) return;
                setQuote(answer);
                setProblem(null);
            })
            .catch((error) => {
                if (mine !== asked.current) return;
                setQuote(null);
                setProblem(why(error));
            });
    }, [plugin, bytes, typed, user, held]);

    const send = async () => {
        if (bytes === null || !quote) return;
        setBusy(true);
        setDone(null);
        try {
            const id = await plugin.call(mode === "reserve" ? "reserve" : "give_back", { bytes });
            setDone(`${mode === "reserve" ? "Reserved" : "Given back"} ${quote.disk_text}. Transaction ${id.slice(0, 12)}…`);
            setProblem(null);
        } catch (error) {
            setProblem(why(error));
        } finally {
            setBusy(false);
        }
    };

    const fuelUnits = fuel ? num(fuel.balance) : null;
    const short = mode === "reserve" && quote && fuelUnits !== null && num(quote.total) > fuelUnits;
    const tooMuch = mode === "give-back" && quote && Number(quote.give_back_bytes) < Number(quote.bytes);

    return (
        <Card id="reserve" title="Reserve disk" sub="from the curve">
            <div className="flex flex-col gap-2 text-sm">
                <div className="inline-flex self-start overflow-hidden rounded-md border" role="tablist" aria-label="Reserve or give back">
                    {(["reserve", "give-back"] as const).map((m) => (
                        <button
                            key={m}
                            type="button"
                            role="tab"
                            aria-selected={mode === m}
                            className={`px-3 py-1 text-sm ${mode === m ? "bg-muted font-semibold" : "text-muted-foreground"}`}
                            onClick={() => {
                                setMode(m);
                                setDone(null);
                            }}
                            data-testid={`mode-${m}`}
                        >
                            {m === "reserve" ? "Reserve" : "Give back"}
                        </button>
                    ))}
                </div>
                <label className="flex items-center gap-2">
                    <span className="text-muted-foreground">Amount</span>
                    <Input
                        value={typed}
                        onChange={(event) => setTyped(event.target.value)}
                        inputMode="decimal"
                        autoComplete="off"
                        className="text-right tabular-nums"
                        aria-label="Amount of disk, in MB"
                        data-testid="amount"
                    />
                    <span className="text-muted-foreground">MB</span>
                </label>

                {quote && mode === "reserve" && (
                    <>
                        <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
                            <Row id="quote-curve" label="Curve" value={quote.curve_text} />
                            <Row id="quote-network-surge" label="Network surge" value={quote.network_surge_text} />
                            <Row id="quote-account-surge" label="Your surge" value={user ? quote.account_surge_text : "sign in to see"} />
                            <Row id="quote-total" label="You pay, about" value={quote.total_text} total />
                        </dl>
                        <p className="text-muted-foreground text-xs" data-testid="reserve-note">
                            {quote.back_text
                                ? `Giving these ${quote.disk_text} back straight away would pay about ${quote.back_text}: your average cost less ${holding?.give_back_fee_pct ?? "the network's fee"}. `
                                : ""}
                            The surge fee is not returned.
                        </p>
                        {user && fuel && (
                            <p className="text-muted-foreground text-xs" data-testid="fuel-note">
                                Paid from your fuel ({`${fuel.balance_text} ${tokenLabel}`.trim()}).
                                {short ? " That is less than this costs: what is missing is moved from your balance in the same transaction, and you are asked first." : ""}
                            </p>
                        )}
                    </>
                )}
                {quote && mode === "give-back" && (
                    <>
                        <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
                            <Row id="held" label="You hold reserved" value={user ? (holding?.reserved_text ?? "…") : "sign in to see"} />
                            <Row id="quote-fee" label="The network keeps" value={quote.give_back_fee_text} />
                            <Row id="quote-paid" label="You are paid, about" value={quote.give_back_text} total />
                        </dl>
                        <p className="text-muted-foreground text-xs" data-testid="give-back-note">
                            {tooMuch
                                ? `You hold ${quote.give_back_disk_text} reserved: that is the most you can give back. `
                                : ""}
                            Giving back pays the lesser of your average cost less {holding?.give_back_fee_pct ?? "the network's fee"} and what the curve
                            releases, into your fuel. A rise in the price adds nothing.
                        </p>
                    </>
                )}
                {quote && <p className="text-muted-foreground text-xs" data-testid="estimate">{quote.estimate}</p>}
                {problem && <p role="alert" className="text-sm" data-testid="reserve-problem">{problem}</p>}
                {done && <p className="text-sm" data-testid="reserve-done">{done}</p>}

                {user ? (
                    <Button
                        type="button"
                        disabled={busy || !quote || Boolean(tooMuch)}
                        onClick={() => void send()}
                        data-testid="send"
                    >
                        {busy ? "Waiting for the network…" : mode === "reserve" ? `Reserve ${quote?.disk_text ?? ""}` : `Give back ${quote?.disk_text ?? ""}`}
                    </Button>
                ) : (
                    <Button type="button" variant="outline" onClick={onSignIn} data-testid="reserve-sign-in">
                        Sign in to reserve disk
                    </Button>
                )}
            </div>
        </Card>
    );
};
