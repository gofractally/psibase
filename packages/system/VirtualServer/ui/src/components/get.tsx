// "Get resources": the account's FUEL, what every transaction it sends is
// paid from. Fill it now from the account's balance of the billing token;
// have the client keep it filled (auto-fill), or not. It is where Home's
// "Get resources" link lands: the page's address `/#get` (GET_ADDRESS).
//
// EVERY FIGURE HERE IS THE PLUGIN'S, or one subtraction of two of them:
// `fuel()` says the fuel, its capacity and the auto-fill threshold;
// `overview()` says what a transaction is charged for each resource now.
// A fill moves, at most, what is missing to the capacity (capacity less
// fuel): that is the plugin's own rule (`fill`), and the one figure worked
// out here. THE PLUGIN REPORTS NO OTHER COST: not the account's balance of
// the token (that is the wallet's to say), not what the transaction that
// carries a fill or a setting will itself be charged. Neither is shown as
// a figure; each is said in words.
import { type ReactNode, useEffect, useRef, useState } from "react";

import type { Fuel, Overview, ResourcesPlugin } from "@/lib/plugin";
import { decimalsOf, unitsOf, why, written } from "@/lib/words";
import { Button } from "@shared/shadcn/ui/button";

import { Card, Unread } from "./card";

/** The section's address within the page: `/#get` (in the dock: `/@vserver/#get`). */
export const GET_HASH = "#get";
export const GET_ID = "get";

/**
 * The threshold auto-fill is turned on with, where the account's own is not known (it is off: the plugin says 0).
 * It is the resource service's default for a new account (`DEFAULT_AUTO_FILL_THRESHOLD_PERCENT`), and is said
 * beside the button before it is pressed.
 */
export const DEFAULT_THRESHOLD = 20;

/** " Transaction 1a2b…", where the client said the transaction's id (the browser's does not always). */
const tx = (id: string) => (id ? ` Transaction ${id.slice(0, 12)}…` : "");

/** The part of the capacity the fuel fills, 0 to 100, for the meter alone. */
const percentOf = (balance: bigint, capacity: bigint): number => (capacity > 0n ? Number((balance * 100n) / capacity) : 0);

export const Get = ({
    plugin,
    user,
    billing,
    fuel,
    problem,
    reading,
    overview,
    onSignIn,
    onChanged,
}: {
    plugin: ResourcesPlugin;
    /** "": nobody is signed in. */
    user: string;
    /** Whether the network bills at all. */
    billing: boolean;
    fuel: Fuel | null;
    /** Why the fuel could not be read, if it could not. */
    problem: string | null;
    /** The account's part is being read. */
    reading: boolean;
    overview: Overview | null;
    onSignIn: () => void;
    /** A command was applied: the page reads again. */
    onChanged: () => void;
}) => {
    const [busy, setBusy] = useState<"fill" | "auto" | null>(null);
    const [filled, setFilled] = useState<string | null>(null);
    const [fillProblem, setFillProblem] = useState<string | null>(null);
    const [set, setSet] = useState<string | null>(null);
    const [setProblem, setSetProblem] = useState<string | null>(null);
    /** The threshold the account had while this page was open: what "on" goes back to. */
    const lastThreshold = useRef(0);
    if (fuel && fuel.threshold_percent > 0) lastThreshold.current = fuel.threshold_percent;

    // OPENED AT THIS SECTION'S ADDRESS (`/#get`, from Home's "Get resources"): it is brought into view and takes
    // the focus, when the section is first drawn and whenever the address becomes it again.
    useEffect(() => {
        const arrive = () => {
            if (window.location.hash !== GET_HASH) return;
            const el = document.getElementById(GET_ID);
            if (!el) return;
            el.scrollIntoView({ block: "start" });
            // The focus too, where the browser lets a page take it: at the top of its own tab, in a frame that
            // HAS the focus (the dock hands the app in front the keyboard: Home `main.ts keyboardTo`), or in one
            // the person has just pressed in. (A frame of another site without the focus may not take it by
            // itself: the browser refuses, "focus-without-user-activation". The section is marked for a moment
            // either way.)
            const activation = (navigator as { userActivation?: { isActive: boolean } }).userActivation;
            if (window.top === window || document.hasFocus() || activation?.isActive) el.focus({ preventScroll: true });
            el.setAttribute("data-arrived", "");
            window.setTimeout(() => el.removeAttribute("data-arrived"), 2400);
        };
        arrive();
        window.addEventListener("hashchange", arrive);
        return () => window.removeEventListener("hashchange", arrive);
    }, []);

    const symbol = overview?.symbol ?? "";
    const of = (amount: string) => `${amount} ${symbol}`.trim();

    const frame = (children: ReactNode, sub?: string) => (
        <Card id="get" anchor={GET_ID} title="Get resources" sub={sub}>
            {children}
        </Card>
    );

    if (!billing || (fuel && !fuel.enabled)) {
        return frame(
            <p className="rs-prose py-2 text-sm" data-testid="get-no-billing">
                This network does not bill: there is no fuel to buy, and nothing to get. Every transaction is free.
            </p>,
        );
    }
    if (!user) {
        return frame(
            <p className="flex flex-wrap items-center gap-3 py-2 text-sm" data-signed-out data-testid="get-signed-out">
                Sign in to see your fuel, fill it, and have it kept filled.
                <Button size="sm" variant="outline" onClick={onSignIn} data-testid="get-sign-in">
                    Sign in
                </Button>
            </p>,
            "fuel pays for every transaction you send",
        );
    }
    if (reading) return frame(<p className="text-muted-foreground py-2 text-sm">Reading your fuel…</p>);
    if (!fuel) return frame(<Unread problem={problem ?? ""} />);

    const decimals = decimalsOf(fuel.capacity_text);
    const [balance, capacity] = [unitsOf(fuel.balance), unitsOf(fuel.capacity)];
    const missing = capacity > balance ? capacity - balance : 0n;
    const percent = percentOf(balance, capacity);
    const on = fuel.threshold_percent > 0;
    const threshold = on ? fuel.threshold_percent : lastThreshold.current || DEFAULT_THRESHOLD;
    /** (The plugin keeps the breakdown only as of its last read: after a transaction it is not said again.) */
    const waits = fuel.waiting_text !== "" && unitsOf(fuel.waiting) > 0n;

    const fill = async () => {
        setBusy("fill");
        setFilled(null);
        setFillProblem(null);
        // (What the other command said was of the fuel as it then was.)
        setSet(null);
        setSetProblem(null);
        try {
            // The fuel as it is now, read again: what an empty answer means depends on it.
            const before = await plugin.call("fuel", {});
            const id = await plugin.call("fill", {});
            // (The answer is the transaction's id, and empty where nothing was moved. A client that does not say
            // the id of an applied transaction answers empty too: whether the fuel grew is read, not assumed.)
            const after = id ? null : await plugin.call("fuel", {});
            const [had, room] = [unitsOf(before.balance), unitsOf(before.capacity)];
            if (id || (after && unitsOf(after.balance) > had)) {
                setFilled(`Your fuel was filled from your balance.${tx(id)}`);
            } else {
                setFilled(
                    room > had
                        ? `Nothing was added. Your fuel is ${of(written(room - had, decimalsOf(before.capacity_text)))} short of full, and nothing was moved into it: that is the answer when your balance of ${symbol || "the billing token"} has nothing to buy fuel with.`
                        : "Nothing was added: your fuel is already full.",
                );
            }
            onChanged();
        } catch (error) {
            setFillProblem(why(error));
        } finally {
            setBusy(null);
        }
    };

    const autoFill = async (turnOn: boolean) => {
        setBusy("auto");
        setSet(null);
        setSetProblem(null);
        setFilled(null);
        setFillProblem(null);
        try {
            // The capacity stays as it is: said back to the plugin as the decimal the service writes it as.
            const id = await plugin.call("set_auto_fill", { threshold_percent: turnOn ? threshold : 0, capacity: written(capacity, decimals) });
            setSet(`Auto-fill is ${turnOn ? "on" : "off"}.${tx(id)}`);
            onChanged();
        } catch (error) {
            setSetProblem(why(error));
        } finally {
            setBusy(null);
        }
    };

    return frame(
        <div className="grid grid-cols-1 gap-x-8 gap-y-5 py-1 lg:grid-cols-3">
            <div className="min-w-0 space-y-2" data-testid="get-fuel">
                <h3 className="text-muted-foreground text-xs font-medium">Your fuel</h3>
                <p className="text-2xl leading-tight font-semibold tabular-nums" data-testid="fuel-balance">
                    {fuel.balance_text}
                    {symbol && <span className="text-muted-foreground ml-1 text-xs font-normal">{symbol}</span>}
                </p>
                <div
                    className="bg-muted h-2 overflow-hidden rounded-full"
                    role="meter"
                    aria-label="How full your fuel is"
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={Math.min(100, percent)}
                    data-testid="fuel-meter"
                >
                    <div className="bg-primary h-full rounded-full" style={{ width: `${Math.min(100, percent)}%` }} />
                </div>
                <p className="text-muted-foreground text-xs tabular-nums" data-testid="fuel-of">
                    {percent}% of {of(fuel.capacity_text)}, what a full fuel holds
                    {waits ? `. ${of(fuel.credit_text)} is credit with the network; ${of(fuel.waiting_text)} is bought and waits to be taken into it` : ""}.
                </p>
                <p className="rs-prose text-muted-foreground text-xs" data-testid="fuel-what">
                    Fuel is {symbol || "the billing token"} the network holds for you
                    {overview ? `. The prices now: ${overview.cpu_text} of CPU time, ${overview.net_text} of network use, and ${overview.spot_text} for disk beyond what you hold reserved` : ""}.
                </p>
            </div>

            <div className="min-w-0 space-y-2" data-testid="get-fill">
                <h3 className="text-muted-foreground text-xs font-medium">Fill now</h3>
                <p className="rs-prose text-sm" data-testid="fill-cost">
                    {missing > 0n ? (
                        <>
                            Filling moves <b className="font-semibold tabular-nums">{of(written(missing, decimals))}</b> from your balance into your fuel: what is
                            missing to {of(fuel.capacity_text)}. If your balance holds less, all of it is moved.
                        </>
                    ) : (
                        <>Your fuel is full: there is nothing to fill, and filling costs nothing.</>
                    )}
                </p>
                <p className="rs-prose text-muted-foreground text-xs" data-testid="fill-unknown">
                    Fuel is {symbol || "the billing token"}: what leaves your balance is what your fuel grows by. This page is not told your balance (the wallet
                    shows it), nor what the transaction that carries the fill will be charged: neither is reported before it is applied.
                </p>
                <Button type="button" variant={missing > 0n ? "default" : "outline"} disabled={busy !== null} onClick={() => void fill()} data-testid="fill">
                    {busy === "fill" ? "Waiting for the network…" : missing > 0n ? `Fill to ${of(fuel.capacity_text)}` : "Fill now"}
                </Button>
                {filled && (
                    <p className="rs-prose text-sm" role="status" data-testid="fill-done">
                        {filled}
                    </p>
                )}
                {fillProblem && (
                    <p role="alert" className="rs-prose text-sm" data-testid="fill-problem">
                        {fillProblem}
                    </p>
                )}
            </div>

            <div className="min-w-0 space-y-2" data-testid="get-auto">
                <h3 className="text-muted-foreground text-xs font-medium">Auto-fill</h3>
                <p className="rs-prose text-sm" data-testid="auto-state" data-on={on}>
                    {on ? (
                        <>
                            <b className="font-semibold">On.</b> Before a transaction of yours is signed, if your fuel is below {fuel.threshold_percent}% of{" "}
                            {of(fuel.capacity_text)}, it is filled to {of(fuel.capacity_text)} from your balance, in the same transaction.
                        </>
                    ) : (
                        <>
                            <b className="font-semibold">Off.</b> Nothing is filled for you: when your fuel runs out, your transactions are refused until you fill it.
                            Turning it on fills your fuel to {of(fuel.capacity_text)} whenever it is below {threshold}% of that.
                        </>
                    )}
                </p>
                <p className="rs-prose text-muted-foreground text-xs" data-testid="auto-unknown">
                    Changing this is a transaction, paid from your fuel like any other. No price is reported for the setting itself.
                </p>
                <Button type="button" variant="outline" disabled={busy !== null} onClick={() => void autoFill(!on)} data-testid="auto-fill" aria-pressed={on}>
                    {busy === "auto" ? "Waiting for the network…" : on ? "Turn auto-fill off" : "Turn auto-fill on"}
                </Button>
                {set && (
                    <p className="rs-prose text-sm" role="status" data-testid="auto-done">
                        {set}
                    </p>
                )}
                {setProblem && (
                    <p role="alert" className="rs-prose text-sm" data-testid="auto-problem">
                        {setProblem}
                    </p>
                )}
            </div>
        </div>,
        "fuel pays for every transaction you send",
    );
};
