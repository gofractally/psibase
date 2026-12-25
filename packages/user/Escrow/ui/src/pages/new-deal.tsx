import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { useEffect, useState } from "react";
import { Link, useNavigate } from "react-router-dom";

import { AccountName } from "@/components/account-name";

import { act, useAct, useAgents, useOpened, useSetAside, useShown, useToken } from "@/hooks/use-escrow";
import { durationText, memoBytes, newSeed, newestOpened, termSeconds, tokenLabel } from "@/lib/deal";
import { escrow } from "@/lib/plugin";

import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

import { SELLER_WORDS, leaveField, quietProps } from "@/lib/quiet";

const NAME = accountNamePattern;

/**
 * FUNDS SET ASIDE AND NOT OPENED. Opening here is one transaction, so
 * nothing is left set aside by this page; an account that funded a row
 * for the escrow some other way finds it here, per token, and takes it
 * back. The rows are the account's own (it is their trustee): the wallet
 * lists them on the token's Addresses page, under what the account holds
 * for others.
 */
const SetAside = ({ tokenId, label }: { tokenId: number | null; label: string }) => {
    const [asked, setAsked] = useState<number | null>(null);
    const rows = useSetAside(tokenId, tokenId !== null && asked === tokenId);
    const { mutate, isPending } = useAct();
    if (tokenId === null) return null;
    return (
        <div className="text-muted-foreground space-y-2 pt-4 text-xs" data-testid="set-aside">
            {asked !== tokenId ? (
                <button type="button" className="underline" data-testid="look-set-aside" onClick={() => setAsked(tokenId)}>
                    Look for {label} set aside for the escrow with no deal opened
                </button>
            ) : rows.isPending ? (
                <p>Reading your rows from the wallet…</p>
            ) : rows.error ? (
                <p className="text-destructive">{rows.error.message}</p>
            ) : rows.data.length === 0 ? (
                <p data-testid="none-set-aside">Nothing is set aside in {label}.</p>
            ) : (
                <ul className="space-y-1">
                    {rows.data.map((row) => (
                        <li key={row.seed.toString()} data-testid="set-aside-row" className="flex items-center gap-2">
                            <span>
                                {row.amount} {label} under {row.seed.toString()}
                            </span>
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                disabled={isPending}
                                onClick={() => mutate(act(escrow.deals.takeBack, [tokenId, row.seed], { doing: "Taking it back", done: "Taken back", failed: "Not taken back" }))}
                            >
                                Take back
                            </Button>
                        </li>
                    ))}
                </ul>
            )}
        </div>
    );
};

/**
 * Opening a deal, as the buyer. The form is filled in, then THE DEAL IS
 * STATED IN FULL and opened by one press: one transaction of the buyer's
 * set-aside and the escrow's pull. (The first time, the permissions app
 * asks whether the escrow app may use the token wallet for this account;
 * that question does not say what moves, so this page does.)
 */
export const NewDealPage = () => {
    const { user } = useShown();
    const navigate = useNavigate();
    const agents = useAgents();
    const [seller, setSeller] = useState("");
    const [agent, setAgent] = useState("");
    const [tokenText, setTokenText] = useState("");
    const [amount, setAmount] = useState("");
    const [count, setCount] = useState("14");
    const [unit, setUnit] = useState("days");
    const [memo, setMemo] = useState("");
    const [stated, setStated] = useState(false);

    const tokenId = /^\d{1,9}$/.test(tokenText.trim()) ? Number(tokenText.trim()) : null;
    const token = useToken(tokenId);
    const term = termSeconds(count, unit);
    // The escrow gives the ticket its number when the transaction runs;
    // the plugin answers the seed the deal was opened under. The new
    // ticket is found by the buyer and that seed (`useOpened`): read when
    // the plugin has answered, and again at each event of the escrow, at
    // the event's block or after. No pause and no count of tries: the
    // opening's own event is what says the ticket is there, and until the
    // read has it the page says the deal is open and where it will show.
    const [seed, setSeed] = useState<number | null>(null);
    const opened = useOpened(seed);
    const { mutate, isPending } = useAct((answer) => setSeed(Number(answer)));
    const found = seed !== null && opened.data ? newestOpened(opened.data, user, seed) : null;
    const foundId = found?.id;
    useEffect(() => {
        if (foundId !== undefined) navigate(`/ticket/${foundId}`);
    }, [foundId, navigate]);

    const choices = (agents.data?.edges ?? []).map((e) => e.node).filter((a) => a.account !== user);
    const problems: string[] = [];
    if (!NAME.test(seller)) problems.push("Name the seller's account.");
    else if (seller === user) problems.push("You cannot be the seller of your own deal.");
    if (!agent) problems.push("Pick an agent.");
    else if (agent === seller) problems.push("The agent cannot be the seller.");
    if (tokenId === null) problems.push("Give the token's number.");
    else if (token.data === null) problems.push(`There is no token ${tokenId}.`);
    else if (token.data?.cancelled) problems.push("This token is cancelled.");
    if (!/^\d*\.?\d+$|^\d+\.?\d*$/.test(amount.trim()) || !/[1-9]/.test(amount)) problems.push("Give an amount more than zero.");
    if (term === null) problems.push("The term is from 1 second to 365 days.");
    if (memoBytes(memo) > 80) problems.push(`The memo is ${memoBytes(memo)} bytes; at most 80.`);
    const ready = problems.length === 0 && !!token.data;
    const label = tokenId !== null ? tokenLabel(tokenId, token.data ?? null) : "";

    if (seed !== null)
        return (
            <p data-testid="deal-opened">
                The deal is open. Its ticket opens here when the node has it; it is also among{" "}
                <Link to="/" className="underline">your deals</Link>.
            </p>
        );

    if (stated && ready && tokenId !== null && term !== null) {
        return (
            <div className="space-y-4" data-testid="confirm-deal">
                <h2 className="text-lg font-semibold">Open this deal?</h2>
                <p data-testid="deal-words">
                    Let escrow take <strong>{amount.trim()} {label}</strong> from you for a deal with <AccountName name={seller} />, agent <AccountName name={agent} />.
                </p>
                <ul className="text-muted-foreground list-disc space-y-1 pl-5 text-sm">
                    <li data-testid="from-own-balance">
                        It is taken from your own balance of {label}. What still waits for you in your wallet (a new account&apos;s welcome payment) is not in your balance until you accept the token there and claim it.
                    </li>
                    <li>The escrow holds it. You release it to the seller, in part or whole, when you are satisfied; the seller can refund it.</li>
                    <li>After {durationText(term)} the seller may claim what is still held, unless one of you has filed a dispute; then the agent divides it.</li>
                    <li>The seller has {durationText(term)} to collect each release; after that you can take it back.</li>
                    {token.data?.issuerRun && <li data-testid="issuer-run">This token is run by its issuer&apos;s contract.</li>}
                    {memo && <li>Memo: “{memo}”</li>}
                </ul>
                <div className="flex gap-2">
                    <Button
                        disabled={isPending}
                        data-testid="open-deal"
                        onClick={() => mutate(act(escrow.deals.openDeal, [seller, agent, tokenId, amount.trim(), term, memo, newSeed()], { doing: "Opening the deal", done: "The deal is open", failed: "The deal was not opened" }))}
                    >
                        Open deal with @{seller}
                    </Button>
                    <Button variant="ghost" disabled={isPending} onClick={() => setStated(false)}>
                        Back
                    </Button>
                </div>
            </div>
        );
    }

    return (
        <form
            className="space-y-3"
            data-testid="new-deal"
            onSubmit={(e) => {
                e.preventDefault();
                // (The deal as stated takes the form's place: the field is left first.)
                leaveField();
                if (ready) setStated(true);
            }}
        >
            <h2 className="text-lg font-semibold">New deal</h2>
            <div>
                <Label htmlFor="seller">Seller</Label>
                <Input value={seller} onChange={(e) => setSeller(e.target.value.trim().toLowerCase())} {...quietProps(SELLER_WORDS)} />
            </div>
            <div>
                <Label htmlFor="agent">Agent</Label>
                <select id="agent" name="agent" value={agent} onChange={(e) => setAgent(e.target.value)} className="border-input bg-background h-9 w-full rounded-md border px-3 text-sm">
                    <option value="">Pick a registered agent</option>
                    {choices.map((a) => (
                        <option key={a.account} value={a.account}>
                            @{a.account}
                            {a.description ? `: ${a.description}` : ""}
                        </option>
                    ))}
                </select>
            </div>
            <div className="grid grid-cols-2 gap-2">
                <div>
                    <Label htmlFor="token">Token (its number)</Label>
                    <Input id="token" name="token" inputMode="numeric" value={tokenText} onChange={(e) => setTokenText(e.target.value)} />
                    {tokenId !== null && token.data && (
                        <p className="text-muted-foreground text-xs" data-testid="token-facts">
                            {label}, {token.data.precision} decimal places{token.data.issuerRun ? "; run by its issuer's contract" : ""}
                        </p>
                    )}
                </div>
                <div>
                    <Label htmlFor="amount">Amount</Label>
                    <Input id="amount" name="amount" inputMode="decimal" value={amount} onChange={(e) => setAmount(e.target.value)} />
                </div>
            </div>
            <div className="grid grid-cols-2 gap-2">
                <div>
                    <Label htmlFor="term">Term</Label>
                    <Input id="term" name="term" inputMode="numeric" value={count} onChange={(e) => setCount(e.target.value)} />
                </div>
                <div>
                    <Label htmlFor="unit">&nbsp;</Label>
                    <select id="unit" name="unit" value={unit} onChange={(e) => setUnit(e.target.value)} className="border-input bg-background h-9 w-full rounded-md border px-3 text-sm">
                        {["seconds", "minutes", "hours", "days"].map((u) => (
                            <option key={u}>{u}</option>
                        ))}
                    </select>
                </div>
            </div>
            <div>
                <Label htmlFor="memo">Memo (optional, at most 80 bytes)</Label>
                <Input id="memo" name="memo" value={memo} onChange={(e) => setMemo(e.target.value)} />
            </div>
            {problems.length > 0 && (
                <ul className="text-muted-foreground list-disc pl-5 text-xs" data-testid="problems">
                    {problems.map((p) => (
                        <li key={p}>{p}</li>
                    ))}
                </ul>
            )}
            <Button type="submit" disabled={!ready} data-testid="review-deal">
                Review the deal
            </Button>
            <SetAside tokenId={tokenId !== null && token.data ? tokenId : null} label={label} />
        </form>
    );
};
