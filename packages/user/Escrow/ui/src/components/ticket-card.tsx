import { useState } from "react";
import { Link } from "react-router-dom";

import { siblingUrl } from "@psibase/common-lib";

import { AccountName } from "@/components/account-name";

import { act, useAct, useShown } from "@/hooks/use-escrow";
import {
    STATE_WORDS,
    type Step,
    type Ticket,
    amountText,
    durationText,
    formatUnits,
    memoBytes,
    statesOf,
    stepsOf,
    ticketName,
    ticketNumber,
    tokenLabel,
    walletRowsUrl,
} from "@/lib/deal";
import { escrow } from "@/lib/plugin";

import { useNowUnix } from "@shared/hooks/use-now-unix";
import { Badge } from "@shared/shadcn/ui/badge";
import { Button } from "@shared/shadcn/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@shared/shadcn/ui/card";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

const STEP_WORDS: Record<Step, string> = {
    release: "Release to the seller",
    refund: "Refund the buyer",
    dispute: "File a dispute",
    propose: "Propose a settlement",
    accept: "Accept the settlement",
    withdraw: "Withdraw my proposal",
    claim: "Claim what is held",
    reclaim: "Take back the uncollected release",
    resolve: "Resolve the dispute",
    collect: "Collect",
    finish: "Finish the ticket",
    abandon: "Close the ticket",
};

/** What a step asks of whoever takes it. */
const FIELDS: Record<Step, { amount?: boolean; split?: boolean; memo?: boolean }> = {
    release: { amount: true, memo: true },
    refund: { amount: true, memo: true },
    dispute: { memo: true },
    propose: { split: true, memo: true },
    accept: { memo: true },
    withdraw: { memo: true },
    claim: { memo: true },
    reclaim: { memo: true },
    resolve: { split: true, memo: true },
    collect: {},
    finish: {},
    abandon: { memo: true },
};

const when = (seconds: number) => new Date(seconds * 1000).toLocaleString();

const Row = ({ label, children, testid }: { label: string; children: React.ReactNode; testid?: string }) => (
    <div className="flex items-baseline justify-between gap-4 py-0.5">
        <span className="text-muted-foreground">{label}</span>
        <span data-testid={testid} className="text-right">
            {children}
        </span>
    </div>
);

/**
 * One ticket as the signed-in account reads it: parties, the amounts as
 * the token service's rows have them, the state, and exactly the steps
 * the account may take now.
 */
export const TicketCard = ({ ticket: t, link = true }: { ticket: Ticket; link?: boolean }) => {
    const { user } = useShown();
    const now = useNowUnix();
    const [step, setStep] = useState<Step | null>(null);
    const [amount, setAmount] = useState("");
    const [toSeller, setToSeller] = useState("");
    const [toBuyer, setToBuyer] = useState("");
    const [memo, setMemo] = useState("");
    const close = () => {
        setStep(null);
        setAmount("");
        setToSeller("");
        setToBuyer("");
        setMemo("");
    };
    const { mutate, isPending } = useAct(close);

    const steps = stepsOf(t, user, now);
    const precision = t.token?.precision ?? 0;
    const proposal =
        t.proposer && t.proposalToSeller !== null && t.proposalToBuyer !== null
            ? {
                  toSeller: formatUnits(t.proposalToSeller, precision),
                  toBuyer: formatUnits(t.proposalToBuyer, precision),
              }
            : null;
    const wallet = walletRowsUrl(siblingUrl(null, "tokens", null).replace(/\/$/, ""), t.tokenId);

    const send = (s: Step) => {
        const d = escrow.deals;
        // The plugin takes the ticket's number; the query gave its digits.
        const number = ticketNumber(t.id);
        if (number === null) return;
        const words = (doing: string, done: string) => ({ doing, done, failed: `${STEP_WORDS[s]}: refused` });
        switch (s) {
            case "release":
                return mutate(act(d.release, [number, amount, memo], words("Releasing", "Released")));
            case "refund":
                return mutate(act(d.refund, [number, amount, memo], words("Refunding", "Refunded")));
            case "dispute":
                return mutate(act(d.dispute, [number, memo], words("Filing the dispute", "Disputed")));
            case "propose":
                return mutate(act(d.propose, [number, toSeller, toBuyer, memo], words("Proposing", "Proposed")));
            case "resolve":
                return mutate(act(d.resolve, [number, toSeller, toBuyer, memo], words("Resolving", "Resolved")));
            case "accept":
                if (!proposal) return;
                return mutate(act(d.accept, [number, proposal.toSeller, proposal.toBuyer, memo], words("Accepting", "Settled")));
            case "withdraw":
                return mutate(act(d.withdrawProposal, [number, memo], words("Withdrawing", "Withdrawn")));
            case "claim":
                return mutate(act(d.claim, [number, memo], words("Claiming", "Claimed")));
            case "reclaim":
                return mutate(act(d.reclaim, [number, memo], words("Taking it back", "Taken back")));
            case "collect":
                return mutate(act(d.collect, [number], words("Collecting", "Collected")));
            case "finish":
                return mutate(act(d.finish, [number], words("Finishing", "Finished")));
            case "abandon":
                return mutate(act(d.abandon, [number, memo], words("Closing", "Closed")));
        }
    };
    const press = (s: Step) => {
        const f = FIELDS[s];
        if (!f.amount && !f.split && !f.memo) return send(s);
        setStep(s);
    };
    const fields = step ? FIELDS[step] : null;
    const memoTooLong = memoBytes(memo) > 80;

    return (
        <Card data-testid="ticket" data-ticket={t.id}>
            <CardHeader className="pb-2">
                <CardTitle className="flex flex-wrap items-center justify-between gap-2 text-base">
                    {link ? (
                        <Link to={`/ticket/${t.id}`} className="font-mono text-sm underline-offset-2 hover:underline" data-testid="ticket-link">
                            {ticketName(t.id)}
                        </Link>
                    ) : (
                        <span className="font-mono text-sm">{ticketName(t.id)}</span>
                    )}
                    <span className="flex flex-wrap gap-1" data-testid="state">
                        {statesOf(t).map((s) => (
                            <Badge key={s} variant={s === "disputed" ? "destructive" : "secondary"}>
                                {STATE_WORDS[s]}
                            </Badge>
                        ))}
                    </span>
                </CardTitle>
            </CardHeader>
            <CardContent className="text-sm">
                <Row label="Your part" testid="roles">
                    {t.roles.join(", ") || "none"}
                </Row>
                <Row label="Buyer">
                    <AccountName name={t.buyer} you={t.buyer === user} />
                </Row>
                <Row label="Seller">
                    <AccountName name={t.seller} you={t.seller === user} />
                </Row>
                <Row label="Agent">
                    <AccountName name={t.agent} you={t.agent === user} />
                </Row>
                <Row label="Token" testid="token">
                    {tokenLabel(t.tokenId, t.token)}
                    {t.token?.issuerRun && (
                        <span className="text-muted-foreground" data-testid="issuer-run">
                            {" "}
                            (this token is run by its issuer&apos;s contract)
                        </span>
                    )}
                </Row>
                <Row label={now >= t.expires ? "Expired (the seller may claim)" : "The seller may claim from"} testid="expires">
                    {when(t.expires)}
                </Row>
                {t.full ? (
                    <>
                        <Row label="Held by the escrow" testid="held">
                            {amountText(t.held, t)}
                        </Row>
                        <Row label="Released to the seller, not collected" testid="released-seller">
                            {amountText(t.releasedToSeller, t)}
                        </Row>
                        <Row label="Paid back to the buyer, not collected" testid="released-buyer">
                            {amountText(t.releasedToBuyer, t)}
                        </Row>
                        {t.open && (t.releasedAt ?? 0) > 0 && BigInt(t.releasedToSeller ?? "0") > 0n && (
                            <Row label="The seller collects until" testid="collect-by">
                                {when((t.releasedAt ?? 0) + (t.window ?? 0))}
                            </Row>
                        )}
                        {proposal && t.proposer && (
                            <Row label="Proposed settlement" testid="proposal">
                                <AccountName name={t.proposer} you={t.proposer === user} />: {proposal.toSeller} to the seller, {proposal.toBuyer} to the buyer
                            </Row>
                        )}
                        <div className="text-muted-foreground pt-1 text-xs">
                            These amounts are rows of the token service:{" "}
                            <a href={wallet} className="underline" data-testid="wallet-link">
                                see them in the wallet
                            </a>
                            {t.heldTerms === 1 && " (the held row: only the escrow moves it)"}.
                        </div>
                    </>
                ) : (
                    <p className="text-muted-foreground pt-1" data-testid="agent-brief">
                        You are this deal&apos;s agent. Its amounts and history are shown to you only if a party files a dispute.
                    </p>
                )}

                {steps.length > 0 && !step && (
                    <div className="flex flex-wrap gap-2 pt-3" data-testid="steps">
                        {steps.map((s) => (
                            <Button key={s} size="sm" variant={s === "dispute" || s === "abandon" ? "outline" : "default"} disabled={isPending} data-step={s} onClick={() => press(s)}>
                                {STEP_WORDS[s]}
                            </Button>
                        ))}
                    </div>
                )}
                {step && fields && (
                    <form
                        className="mt-3 space-y-2 rounded-xl border p-3"
                        data-testid="step-form"
                        data-step={step}
                        onSubmit={(e) => {
                            e.preventDefault();
                            send(step);
                        }}
                    >
                        <div className="font-medium">{STEP_WORDS[step]}</div>
                        {step === "accept" && proposal && (
                            <p>
                                {proposal.toSeller} to the seller, {proposal.toBuyer} to the buyer, of {amountText(t.held, t)} held.
                            </p>
                        )}
                        {fields.amount && (
                            <div>
                                <Label htmlFor={`amount-${t.id}`}>Amount (empty: all {amountText(t.held, t)})</Label>
                                <Input id={`amount-${t.id}`} name="amount" inputMode="decimal" placeholder="all" value={amount} onChange={(e) => setAmount(e.target.value)} />
                            </div>
                        )}
                        {fields.split && (
                            <div className="grid grid-cols-2 gap-2">
                                <div>
                                    <Label htmlFor={`seller-${t.id}`}>To the seller</Label>
                                    <Input id={`seller-${t.id}`} name="toSeller" inputMode="decimal" value={toSeller} onChange={(e) => setToSeller(e.target.value)} />
                                </div>
                                <div>
                                    <Label htmlFor={`buyer-${t.id}`}>To the buyer</Label>
                                    <Input id={`buyer-${t.id}`} name="toBuyer" inputMode="decimal" value={toBuyer} onChange={(e) => setToBuyer(e.target.value)} />
                                </div>
                                <p className="text-muted-foreground col-span-2 text-xs">The two parts must add up to what is held: {amountText(t.held, t)}.</p>
                            </div>
                        )}
                        {fields.memo && (
                            <div>
                                <Label htmlFor={`memo-${t.id}`}>Memo (optional, at most 80 bytes)</Label>
                                <Input id={`memo-${t.id}`} name="memo" value={memo} onChange={(e) => setMemo(e.target.value)} aria-invalid={memoTooLong} />
                                {memoTooLong && <p className="text-destructive text-xs">This memo is {memoBytes(memo)} bytes.</p>}
                            </div>
                        )}
                        <div className="flex gap-2">
                            <Button type="submit" size="sm" disabled={isPending || memoTooLong || (fields.split && (!toSeller || !toBuyer))} data-testid="confirm-step">
                                {STEP_WORDS[step]}
                            </Button>
                            <Button type="button" size="sm" variant="ghost" disabled={isPending} onClick={close}>
                                Cancel
                            </Button>
                        </div>
                    </form>
                )}
                {t.open && t.full && t.window !== null && (
                    <p className="text-muted-foreground pt-2 text-xs">The seller has {durationText(t.window)} to collect after each release.</p>
                )}
            </CardContent>
        </Card>
    );
};
