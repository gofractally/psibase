// "Get resources": the account's FUEL, what every transaction it sends is
// paid from. Fill it now from the account's balance of the billing token;
// have the client keep it filled (auto-fill), or not. It is where Home's
// "Get resources" link lands: the page's address `/#get` (GET_ADDRESS).
//
// EVERY FIGURE HERE IS THE PLUGIN'S, or one step of arithmetic on them:
// `fuel()` says the fuel, the account's initial amount (the first fuel it
// was given, which the chain's history keeps) and the least a top-up level
// may be; `overview()` says what a transaction is charged for each
// resource now. A fill moves, at most, what is missing to the top-up level
// (level less fuel): that is the plugin's own rule (`fill`). THE PLUGIN
// REPORTS NO OTHER COST: not the account's balance of the token (that is
// the wallet's to say), not what the transaction that carries a fill will
// itself be charged. Neither is shown as a figure; each is said in words.
//
// AUTO-FILL IS KEPT ON THIS DEVICE (`@/lib/auto-fill`): on or off, the
// percent below which the fuel is filled, the level it is topped up to.
// Each is one press, shown at once, and sends no transaction: there is no
// approval page and nothing to wait for. THE FUEL'S "100%" IS THE TOP-UP
// LEVEL ON THIS DEVICE (the account's own, or its initial amount): the
// meter here, Home's bar and the terminal view all read it from `fuel()`.
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";

import { type AutoFill, DEFAULTS, fillBelow, levelOf, openAutoFill, stepped, typedUnits } from "@/lib/auto-fill";
import type { AutoFillSetting, Fuel, Overview, ResourcesPlugin } from "@/lib/plugin";
import { decimalsOf, unitsOf, why, written } from "@/lib/words";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";

import { Card, Unread } from "./card";

/** The section's address within the page: `/#get` (in the dock: `/@vserver/#get`). */
export const GET_HASH = "#get";
export const GET_ID = "get";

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
    kept,
    onSignIn,
    onRetry,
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
    /** The auto-fill setting on this device as the plugin's live query answers it; null: not answered yet. */
    kept: AutoFillSetting | null;
    onSignIn: () => void;
    /** The person's "Try again": the page's queries are opened anew. */
    onRetry: () => void;
}) => {
    const [busy, setBusy] = useState<"fill" | null>(null);
    const [filled, setFilled] = useState<string | null>(null);
    const [fillProblem, setFillProblem] = useState<string | null>(null);
    const [set, setSet] = useState<string | null>(null);
    const [setProblem, setSetProblem] = useState<string | null>(null);
    /** The level being typed; null: the field shows the level that is kept. */
    const [typed, setTyped] = useState<string | null>(null);
    // A FILL THAT ANSWERED NO ID (nothing was moved; or a client that does not say the id of an applied
    // transaction): the fuel it was pressed at. Whether the fuel grew is not asked: if the plugin's next answer
    // shows more fuel than that, the fill was made, and what the page said of it is put right.
    const [unsaid, setUnsaid] = useState<bigint | null>(null);
    const balanceNow = fuel ? fuel.balance : null;
    useEffect(() => {
        if (unsaid === null || balanceNow === null) return;
        if (unitsOf(balanceNow) > unsaid) {
            setFilled("Your fuel was filled from your balance.");
            setUnsaid(null);
        }
    }, [unsaid, balanceNow]);

    // THE SETTING ON THIS DEVICE, for this account: taken once from what the plugin's live query answered, then
    // held here. (`opened`: opened anew after a change the plugin refused, so that what is shown is what is kept.)
    const [opened, setOpened] = useState(0);
    const keptNow = useRef(kept);
    keptNow.current = kept;
    const answered = kept !== null;
    const settings = useMemo(
        () => (user && billing && answered ? openAutoFill(plugin, user, () => keptNow.current ?? { on: true, threshold_percent: DEFAULTS.thresholdPercent, top_up: "", at: 0 }) : null),
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [plugin, user, billing, answered, opened],
    );
    const [setting, setSetting] = useState<AutoFill | null>(null);
    useEffect(() => {
        setSetting(null);
        setTyped(null);
        if (!settings) return;
        let current = true;
        const stop = settings.subscribe((values) => current && setSetting(values));
        // (Read or not, what is held is shown: with nothing kept, and where the row could not be read, the defaults.)
        void settings.load().then(
            () => current && setSetting(settings.get()),
            () => current && setSetting(settings.get()),
        );
        return () => {
            current = false;
            stop();
        };
    }, [settings]);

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

    const tokenLabel = overview?.token_label ?? "";
    const of = (amount: string) => `${amount} ${tokenLabel}`.trim();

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
    if (reading || (fuel && !setting && !problem)) return frame(<p className="text-muted-foreground py-2 text-sm">Reading your fuel…</p>);
    if (!fuel || !setting) return frame(<Unread problem={problem ?? ""} onRetry={onRetry} />);

    const decimals = decimalsOf(fuel.balance_text);
    const amount = (units: bigint) => of(written(units, decimals));
    const [balance, initial, least] = [unitsOf(fuel.balance), unitsOf(fuel.initial), unitsOf(fuel.least)];
    // What is shown follows the setting held here (a press shows at once); `fuel()` says the same on its next read.
    const capacity = levelOf(setting, initial);
    const capacityText = written(capacity, decimals);
    const missing = capacity > balance ? capacity - balance : 0n;
    const percent = percentOf(balance, capacity);
    const { on, thresholdPercent: threshold } = setting;
    const below = fillBelow(capacity, threshold);
    const own = setting.topUp !== "";
    /** (The plugin keeps the breakdown only as of its last read: after a transaction it is not said again.) */
    const waits = fuel.waiting_text !== "" && unitsOf(fuel.waiting) > 0n;

    const fill = async () => {
        setBusy("fill");
        setFilled(null);
        setUnsaid(null);
        setFillProblem(null);
        // (What the other command said was of the fuel as it then was.)
        setSet(null);
        setSetProblem(null);
        try {
            // The fuel as the plugin's live query last answered it: what an empty answer means depends on it.
            const before = fuel;
            const id = await plugin.call("fill", {});
            // (The answer is the transaction's id, and empty where nothing was moved. Whether the fuel grew is
            // not asked: if it did, the plugin's next answer shows it above, by itself.)
            const [had, room] = [unitsOf(before.balance), unitsOf(before.capacity)];
            if (id) {
                setFilled(`Your fuel was filled from your balance.${tx(id)}`);
            } else {
                setUnsaid(had);
                setFilled(
                    room > had
                        ? `Nothing was added. Your fuel is ${of(written(room - had, decimalsOf(before.capacity_text)))} short of full, and nothing was moved into it: that is the answer when your balance of ${tokenLabel || "the billing token"} has nothing to buy fuel with.`
                        : "Nothing was added: your fuel is already full.",
                );
            }
        } catch (error) {
            setFillProblem(why(error));
        } finally {
            setBusy(null);
        }
    };

    /** One change of the setting: shown at once, kept on this device by the plugin, and nothing is sent. */
    const keep = async (patch: Partial<AutoFill>, done: string) => {
        if (!settings) return;
        setSet(null);
        setSetProblem(null);
        setFilled(null);
        setUnsaid(null);
        setFillProblem(null);
        try {
            settings.set(patch);
            await settings.flush();
            setSet(done);
            // (The fuel's figures follow the setting: the plugin answers its queries again, by itself.)
        } catch (error) {
            // Not kept: what is shown goes back to what the device has.
            setSetProblem(why(error));
            setOpened((n) => n + 1);
        }
    };

    /** The level as typed, in the smallest unit; why it cannot be kept, in words. */
    const typedLevel = typed === null ? null : typedUnits(typed, decimals);
    const typedProblem =
        typed === null || typed.trim() === ""
            ? null
            : typedLevel === null
              ? `An amount of ${tokenLabel || "the billing token"} with at most ${decimals} decimals.`
              : typedLevel === 0n
                ? "A top-up level is more than nothing."
                : typedLevel < least
                  ? `At least ${amount(least)}: what the network says an account needs to act.`
                  : null;
    const keepLevel = () => {
        if (typedLevel === null || typedProblem || typed === null || typed.trim() === "") return;
        setTyped(null);
        void keep({ topUp: typedLevel.toString() }, `Your fuel is topped up to ${amount(typedLevel)}. Kept on this device.`);
    };

    return frame(
        <div className="grid grid-cols-1 gap-x-8 gap-y-5 py-1 lg:grid-cols-3">
            <div className="min-w-0 space-y-2" data-testid="get-fuel">
                <h3 className="text-muted-foreground text-xs font-medium">Your fuel</h3>
                <p className="text-2xl leading-tight font-semibold tabular-nums" data-testid="fuel-balance">
                    {fuel.balance_text}
                    {tokenLabel && <span className="text-muted-foreground ml-1 text-xs font-normal">{tokenLabel}</span>}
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
                    {capacity > 0n ? `${percent}% of ${of(capacityText)}, what your fuel is topped up to` : "No top-up level is set"}
                    {waits ? `. ${of(fuel.credit_text)} is credit with the network; ${of(fuel.waiting_text)} is bought and waits to be taken into it` : ""}.
                </p>
                <p className="rs-prose text-muted-foreground text-xs" data-testid="fuel-what">
                    Fuel is {tokenLabel || "the billing token"} the network holds for you
                    {overview ? `. The prices now: ${overview.cpu_text} of CPU time, ${overview.net_text} of network use, and ${overview.spot_text} for disk beyond what you hold reserved` : ""}.
                </p>
            </div>

            <div className="min-w-0 space-y-2" data-testid="get-fill">
                <h3 className="text-muted-foreground text-xs font-medium">Fill now</h3>
                <p className="rs-prose text-sm" data-testid="fill-cost">
                    {missing > 0n ? (
                        <>
                            Filling moves <b className="font-semibold tabular-nums">{of(written(missing, decimals))}</b> from your balance into your fuel: what is
                            missing to {of(capacityText)}. If your balance holds less, all of it is moved.
                        </>
                    ) : capacity > 0n ? (
                        <>Your fuel is full: there is nothing to fill, and filling costs nothing.</>
                    ) : (
                        <>There is no level to fill to: choose what to top up to.</>
                    )}
                </p>
                <p className="rs-prose text-muted-foreground text-xs" data-testid="fill-unknown">
                    Fuel is {tokenLabel || "the billing token"}: what leaves your balance is what your fuel grows by. This page is not told your balance (the wallet
                    shows it), nor what the transaction that carries the fill will be charged: neither is reported before it is applied.
                </p>
                <Button type="button" variant={missing > 0n ? "default" : "outline"} disabled={busy !== null} onClick={() => void fill()} data-testid="fill">
                    {busy === "fill" ? "Waiting for the network…" : missing > 0n ? `Fill to ${of(capacityText)}` : "Fill now"}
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

            <div className="min-w-0 space-y-3" data-testid="get-auto">
                <h3 className="text-muted-foreground text-xs font-medium">Auto-fill</h3>
                <p className="rs-prose text-sm" data-testid="auto-state" data-on={on}>
                    {!on ? (
                        <>
                            <b className="font-semibold">Off.</b> Nothing is filled for you: when your fuel runs out, your transactions are refused until you fill it.
                        </>
                    ) : capacity > 0n ? (
                        <>
                            <b className="font-semibold">On.</b> Before a transaction of yours is signed, if your fuel is below {amount(below)}, it is filled to{" "}
                            {of(capacityText)} from your balance, in the same transaction.
                        </>
                    ) : (
                        <>
                            <b className="font-semibold">On,</b> with no level to fill to: the network keeps no initial amount for this account. Choose what to top up
                            to.
                        </>
                    )}
                </p>
                <Button type="button" variant="outline" onClick={() => void keep({ on: !on }, `Auto-fill is ${on ? "off" : "on"}. Kept on this device.`)} data-testid="auto-fill" aria-pressed={on}>
                    {on ? "Turn auto-fill off" : "Turn auto-fill on"}
                </Button>

                <div className="space-y-1" data-testid="auto-below">
                    <p className="text-sm font-medium" id="auto-below-label">
                        Fill when below
                    </p>
                    <div className="flex items-center gap-2" role="group" aria-labelledby="auto-below-label">
                        <Button
                            type="button"
                            variant="outline"
                            size="icon"
                            disabled={stepped(threshold, false) === threshold}
                            onClick={() => void keep({ thresholdPercent: stepped(threshold, false) }, `Filled when below ${stepped(threshold, false)}%. Kept on this device.`)}
                            aria-label={`Lower to ${stepped(threshold, false)} percent`}
                            data-testid="below-less"
                        >
                            −
                        </Button>
                        <span className="min-w-[4ch] text-center text-sm font-semibold tabular-nums" data-testid="below-percent">
                            {threshold}%
                        </span>
                        <Button
                            type="button"
                            variant="outline"
                            size="icon"
                            disabled={stepped(threshold, true) === threshold}
                            onClick={() => void keep({ thresholdPercent: stepped(threshold, true) }, `Filled when below ${stepped(threshold, true)}%. Kept on this device.`)}
                            aria-label={`Raise to ${stepped(threshold, true)} percent`}
                            data-testid="below-more"
                        >
                            +
                        </Button>
                    </div>
                    <p className="text-muted-foreground text-xs tabular-nums" data-testid="below-amount">
                        {capacity > 0n ? `${threshold}% of ${of(capacityText)} is ${amount(below)}.` : `${threshold}% of the level you top up to.`}
                    </p>
                </div>

                <div className="space-y-1" data-testid="auto-level">
                    <label className="block text-sm font-medium" htmlFor="auto-level-input">
                        Top up to
                    </label>
                    <form
                        className="flex flex-wrap items-center gap-2"
                        onSubmit={(event) => {
                            event.preventDefault();
                            keepLevel();
                        }}
                    >
                        <Input
                            id="auto-level-input"
                            value={typed ?? (capacity > 0n ? capacityText : "")}
                            onChange={(event) => setTyped(event.target.value)}
                            inputMode="decimal"
                            autoComplete="off"
                            className="w-36 text-right tabular-nums"
                            aria-describedby="auto-level-says"
                            aria-invalid={typedProblem ? true : undefined}
                            data-testid="level"
                        />
                        {tokenLabel && <span className="text-muted-foreground text-sm">{tokenLabel}</span>}
                        <Button type="submit" variant="outline" disabled={typed === null || typed.trim() === "" || typedProblem !== null} data-testid="level-keep">
                            Set
                        </Button>
                    </form>
                    <p className="rs-prose text-muted-foreground text-xs tabular-nums" id="auto-level-says" data-testid="level-says">
                        {typedProblem ??
                            (own
                                ? `Your own choice.${initial > 0n ? ` Your initial amount, the fuel this account was created with, is ${amount(initial)}.` : ""}`
                                : initial > 0n
                                  ? "Your initial amount: the fuel this account was created with."
                                  : "The network keeps no initial amount for this account.")}
                        {!typedProblem &&
                            capacity > 0n &&
                            (missing > 0n
                                ? ` A fill to that level now would move ${amount(missing)}: the level less your fuel. A fill only takes what your balance has.`
                                : " Your fuel is at that level now: a fill would move nothing.")}
                    </p>
                    {own && initial > 0n && (
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() => {
                                setTyped(null);
                                void keep({ topUp: DEFAULTS.topUp }, `Your fuel is topped up to your initial amount, ${amount(initial)}. Kept on this device.`);
                            }}
                            data-testid="level-initial"
                        >
                            Use your initial amount, {amount(initial)}
                        </Button>
                    )}
                </div>

                <p className="rs-prose text-muted-foreground text-xs" data-testid="auto-kept">
                    Kept on this device. Changing it sends no transaction and costs nothing; another device starts from on, below {DEFAULTS.thresholdPercent}%,
                    up to your initial amount.
                </p>
                {set && (
                    <p role="status" className="rs-prose text-sm" data-testid="auto-done">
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
