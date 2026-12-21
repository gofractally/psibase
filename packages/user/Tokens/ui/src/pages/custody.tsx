import { rootHost } from "@/lib/host";
import type { Custody } from "@/lib/schemas";

import { useState } from "react";
import { Link, useLocation, useSearchParams } from "react-router-dom";

import { siblingUrl } from "@psibase/common-lib";

import { FormScreen } from "@/components/screen";
import { TokenIcon } from "@/components/token-icon";

import { useCommand } from "@/hooks/use-command";
import { useCustody } from "@/hooks/use-custody";
import { useToken } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { NO_TAG } from "@/lib/addresses";
import { commands } from "@/lib/commands";
import {
    formatAmount,
    isZero,
    normalizeAmount,
    notAnAmount,
    sumAmounts,
    toUnits,
} from "@/lib/decimal";
import {
    type CustodyRequest,
    invoiceReturn,
    openedByLink,
    parseCustody,
} from "@/lib/request-link";
import { balanceOf, iconShownFor, tokenName, tokenOf } from "@/lib/wallet";

import { Avatar } from "@shared/components/avatar";
import { useProfile } from "@shared/hooks/use-profile";
import { Alert, AlertDescription } from "@shared/shadcn/ui/alert";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

/** The network's host, which this app's host is a subdomain of. */

type Way = "deposit" | "withdraw";

const WORDS = {
    deposit: {
        title: "Deposit",
        doing: "Depositing",
        done: "Deposited",
        failed: "Could not deposit",
        status: "deposited",
    },
    withdraw: {
        title: "Withdraw",
        doing: "Withdrawing",
        done: "It is in your balance",
        failed: "Could not withdraw",
        status: "withdrawn",
    },
} as const;

/**
 * What becomes of a deposit, said before the user makes one. It is said
 * from the holding's own terms, read from the chain.
 */
const keeps = (terms: Custody, custodian: string) =>
    !terms.withdrawable
        ? `Once it is there, only ${custodian} can move it. You cannot take it back yourself.`
        : `It stays yours while ${custodian} holds it, and ${custodian} can move it as its own rules say. What it still holds you can take back here, ${terms.wholeOnly ? "all at once" : "in part or in full"}.`;

/**
 * Puts some of the user's balance into what a custodian (an exchange, a
 * bridge) holds for them. The custodian's own app sends the user here, and
 * so does the wallet's list of what is held (lib/request-link.ts has the
 * address and its rules).
 *
 * The address says which holding and suggests an amount; everything the
 * page says about the holding is read from the chain, the amount is the
 * user's to change, and nothing moves until they press the button.
 */
export const DepositPage = () => <CustodyPage way="deposit" />;

/** Takes back into the user's balance what a custodian holds for them. */
export const WithdrawPage = () => <CustodyPage way="withdraw" />;

const CustodyPage = ({ way }: { way: Way }) => {
    const [searchParams] = useSearchParams();
    // Read once: what the page shows is what the address said when it
    // was opened.
    const [asked] = useState(() => parseCustody(searchParams, rootHost()));
    if ("request" in asked)
        return <Holding way={way} request={asked.request} />;
    return (
        <FormScreen
            title={WORDS[way].title}
            lede="A link sent you here, but it cannot be read."
        >
            <p className="text-sm" data-testid="custody-problem">
                {asked.problem}
            </p>
            <Button asChild variant="secondary">
                <Link to="/">To your wallet</Link>
            </Button>
        </FormScreen>
    );
};

const Holding = ({ way, request }: { way: Way; request: CustodyRequest }) => {
    const { user, wallet } = useWallet();
    const words = WORDS[way];
    const { custodian, kind } = request;
    // An address filled this page, unless the wallet's own press led here.
    const byLink = openedByLink(useLocation().state);

    // The token, by its number in the address; from the wallet if it
    // mentions it, otherwise read once.
    const tokenId = request.token;
    const mentioned = tokenOf(wallet, tokenId);
    const looked = useToken(tokenId, !mentioned);
    const token = mentioned ?? looked.data ?? undefined;

    // What an account holds for itself is its balance.
    const own = custodian === user;
    const custody = useCustody(
        user,
        token ? tokenId : undefined,
        custodian,
        kind,
        !own,
    );
    const terms = custody.data;

    const [amount, setAmount] = useState(request.amount ?? "");
    // What was moved, once it was.
    const [moved, setMoved] = useState<string | undefined>();

    const toast = {
        loading: words.doing,
        success: words.done,
        error: words.failed,
    };
    // After either, what is held is the plugin's to say again (the live
    // query is answered when the command was applied): the page then says
    // what the chain says, not what it expected.
    const deposit = useCommand(commands.deposit, {
        toast,
        onSuccess: (_, [, , , sent]) => setMoved(sent),
    });
    const withdraw = useCommand(commands.withdraw, {
        toast,
        onSuccess: (_, [, , , , taken]) => setMoved(taken),
    });
    const pending = deposit.isPending || withdraw.isPending;

    const name = tokenId === undefined ? "" : tokenName(tokenId);
    const precision = token?.precision;
    const balance =
        tokenId === undefined ? undefined : balanceOf(wallet, tokenId);

    // What was sent to the user and waits for them to accept it is not in
    // their balance: somebody new to a token is sent their first of it so.
    const waiting =
        way === "deposit" && tokenId !== undefined && precision !== undefined
            ? sumAmounts(
                  wallet.pending
                      .filter(
                          (p) => p.tokenId === tokenId && p.debitor === user,
                      )
                      .map((p) => p.amount),
                  precision,
              )
            : "0";

    // WHO THE CUSTODIAN IS. The address names it, and an address can name a
    // look-alike. The one thing here that nobody but the network decides is
    // the account's own name, which is unique: it is the largest thing in
    // the card and again on the button, and before every deposit the page
    // tells the user to read it letter by letter.
    //
    // NOTHING ELSE ON THIS PAGE MAKES A CUSTODIAN KNOWN, because everything
    // else the custodian can cause itself. What it holds for the user: a
    // trustee's own payment into the holding it keeps for somebody lands
    // whatever that person has done or said, so a look-alike can put a
    // little there. What it says of itself (its profile's name,
    // its picture): anybody's to choose. Both are shown as what they are,
    // smaller than the name and never in its place, and neither takes the
    // caution away. (An earlier form dropped the caution once the account
    // held something for the user; a look-alike could then switch it off.)
    const profile = useProfile(own ? undefined : custodian);
    const callsItself = profile.data?.profile?.displayName?.trim();
    // What else it holds for the user, of any token and in any holding.
    const elsewhere = wallet.heldForMe.filter(
        (held) =>
            held.custodian === custodian &&
            !isZero(held.amount) &&
            !(
                held.tokenId === tokenId &&
                held.kind === kind &&
                held.tag === NO_TAG
            ),
    );
    const alsoHolds = [...new Set(elsewhere.map((held) => held.tokenId))].map(
        (id) => {
            const amounts = elsewhere
                .filter((held) => held.tokenId === id)
                .map((held) => held.amount);
            const places = tokenOf(wallet, id)?.precision;
            const total =
                places === undefined || amounts.length === 1
                    ? amounts[0]
                    : sumAmounts(amounts, places);
            return `${formatAmount(total)} ${tokenName(id)}`;
        },
    );

    const searching = !token && looked.isPending;
    const reading = !searching && !!token && !own && custody.isPending;

    // Why nothing can be done here at all, in the order a person would
    // check. Said before any button is offered.
    let problem: string | null = null;
    if (searching || reading) problem = null;
    else if (!token || tokenId === undefined)
        problem = "There is no such token.";
    else if (own)
        problem =
            "That is your own account: what you hold for yourself is your balance.";
    else if (custody.isError)
        problem = `What ${custodian} holds for you could not be read: ${custody.error?.message ?? ""}`;
    else if (!terms) problem = null;
    else if (way === "deposit") {
        if (!terms.takesDeposits)
            problem = `${custodian} has not opened this holding to deposits of ${name}.`;
        else if (balance === undefined || isZero(balance))
            problem = `You have no ${name}.`;
    } else if (isZero(terms.held))
        problem = `${custodian} holds no ${name} for you there.`;
    else if (!terms.withdrawable)
        problem = `Only ${custodian} can move what it holds for you there. You cannot take it back yourself.`;

    // The most that can be moved, and whether the amount is the user's to
    // choose: what leaves only all at once is taken back whole.
    const most = way === "deposit" ? (balance ?? "0") : (terms?.held ?? "0");
    const whole = way === "withdraw" && !!terms?.wholeOnly;
    const typed = whole ? most : amount;
    const normalized =
        precision === undefined ? null : normalizeAmount(typed, precision);
    let amountError: string | null = null;
    if (problem === null && precision !== undefined && typed.trim() !== "") {
        if (normalized === null) amountError = notAnAmount(typed, precision);
        else if (isZero(normalized)) amountError = "Enter more than zero.";
        else if (
            (toUnits(normalized, precision) ?? 0n) >
            (toUnits(most, precision) ?? 0n)
        )
            amountError =
                way === "deposit"
                    ? `You have ${formatAmount(most)}.`
                    : `${custodian} holds ${formatAmount(most)} for you.`;
    }
    const ready =
        !searching &&
        !reading &&
        !!terms &&
        problem === null &&
        tokenId !== undefined &&
        normalized !== null &&
        !isZero(normalized) &&
        amountError === null;

    // The way back: a page of the custodian's own site that the address
    // named, or that site's first page, built here from its name.
    const back = (status: "deposited" | "withdrawn" | "cancelled") =>
        request.returnTo
            ? invoiceReturn(request.returnTo, status)
            : siblingUrl(null, custodian);

    return (
        <FormScreen
            title={words.title}
            // Once something has moved the page says what happened, below.
            lede={
                moved !== undefined
                    ? undefined
                    : way === "deposit"
                      ? `Move some of your balance into what ${custodian} holds for you. Check who will hold it and how much: nothing moves until you press Deposit.`
                      : `Take back into your balance what ${custodian} holds for you. Nothing moves until you press Withdraw.`
            }
        >
            {byLink && moved === undefined && (
                <Alert data-testid="custody-by-link">
                    <AlertDescription>
                        The link you opened filled in this form.{" "}
                        {way === "deposit"
                            ? "Check who will hold it and how much before you deposit."
                            : "Check who holds it and how much before you withdraw."}
                    </AlertDescription>
                </Alert>
            )}
            <div
                className="bg-muted/60 space-y-3 rounded-2xl p-4"
                data-testid="custody"
            >
                <div className="flex items-start gap-3">
                    <Avatar
                        account={custodian}
                        className="size-10 border-0 shadow-none"
                        alt=""
                    />
                    <div className="min-w-0">
                        <div className="text-muted-foreground text-sm">
                            Held for you by
                        </div>
                        <div
                            className="break-all text-xl font-bold leading-tight tracking-tight"
                            data-testid="custody-custodian"
                        >
                            {custodian}
                        </div>
                        {callsItself && callsItself !== custodian && (
                            <div
                                className="text-muted-foreground text-xs"
                                data-testid="custody-calls-itself"
                            >
                                calls itself “{callsItself}”
                            </div>
                        )}
                        {alsoHolds.length > 0 && (
                            <div
                                className="text-muted-foreground mt-0.5 text-xs"
                                data-testid="custody-also-holds"
                            >
                                It also holds {alsoHolds.slice(0, 3).join(", ")}
                                {alsoHolds.length > 3 &&
                                    ` and ${alsoHolds.length - 3} more`}{" "}
                                for you.
                            </div>
                        )}
                    </div>
                </div>
                <div className="flex items-center gap-3">
                    {tokenId !== undefined && (
                        <TokenIcon
                            tokenId={tokenId}
                            icon={token?.icon}
                            accepted={iconShownFor(wallet, user, tokenId)}
                            className="size-10 text-sm"
                        />
                    )}
                    <div>
                        <div
                            className="text-2xl font-bold tabular-nums tracking-tight"
                            data-testid="custody-held"
                        >
                            {terms ? formatAmount(terms.held) : "…"} {name}
                        </div>
                        <div className="text-muted-foreground text-xs">
                            is held there for you now
                        </div>
                    </div>
                </div>
                {way === "deposit" &&
                    terms?.takesDeposits &&
                    moved === undefined && (
                        <p
                            className={
                                terms.withdrawable
                                    ? "text-sm"
                                    : "text-destructive text-sm font-medium"
                            }
                            data-testid="custody-terms"
                        >
                            {keeps(terms, custodian)}
                        </p>
                    )}
                {balance !== undefined && (
                    <div
                        className="text-muted-foreground text-xs"
                        data-testid="custody-balance"
                    >
                        You have {formatAmount(balance)} {name} in your balance.
                    </div>
                )}
            </div>

            {problem && moved === undefined && (
                <p
                    className="text-destructive text-sm"
                    data-testid="custody-problem"
                >
                    {problem}
                </p>
            )}

            {way === "deposit" &&
                problem === null &&
                terms?.takesDeposits &&
                moved === undefined && (
                    <p
                        className="rounded-2xl border border-amber-500/40 bg-amber-500/10 px-3.5 py-2.5 text-[13px] text-amber-700 dark:text-amber-300"
                        data-testid="custody-caution"
                    >
                        Read the name before you deposit: <b>{custodian}</b>
                        <br />
                        Anyone can make an account with a name close to one you
                        know.
                    </p>
                )}

            {!isZero(waiting) && moved === undefined && (
                <p className="text-sm" data-testid="custody-waiting">
                    {formatAmount(waiting)} {name} was sent to you and waits for
                    you to accept it. It is not in your balance until you do:{" "}
                    <Link
                        className="underline underline-offset-2"
                        to={`/token/${tokenId}`}
                    >
                        accept it on the token's screen
                    </Link>
                    , then come back to this page.
                </p>
            )}

            {moved !== undefined ? (
                <div className="space-y-3" data-testid="custody-done">
                    <p className="text-sm">
                        {way === "deposit"
                            ? `Deposited ${formatAmount(moved)} ${name} with ${custodian}.`
                            : `${formatAmount(moved)} ${name} is back in your balance.`}
                    </p>
                    <div className="flex flex-wrap gap-2.5">
                        <Button asChild className="rounded-xl">
                            <a
                                href={back(words.status)}
                                data-testid="custody-back"
                            >
                                Back to {custodian}
                            </a>
                        </Button>
                        {tokenId !== undefined && (
                            <Button
                                asChild
                                variant="secondary"
                                className="rounded-xl"
                            >
                                <Link to={`/token/${tokenId}`}>
                                    See it in your wallet
                                </Link>
                            </Button>
                        )}
                    </div>
                </div>
            ) : (
                <form
                    className="space-y-4"
                    onSubmit={(e) => {
                        e.preventDefault();
                        if (!ready || pending) return;
                        if (tokenId === undefined || normalized === null)
                            return;
                        if (way === "deposit")
                            deposit.mutate([
                                tokenId,
                                custodian,
                                kind,
                                normalized,
                                "",
                            ]);
                        else
                            withdraw.mutate([
                                tokenId,
                                custodian,
                                kind,
                                "",
                                normalized,
                            ]);
                    }}
                >
                    {problem === null && terms && (
                        <div className="space-y-1.5">
                            <Label htmlFor="custody-amount">Amount</Label>
                            <div className="flex gap-2">
                                <Input
                                    id="custody-amount"
                                    value={typed}
                                    onChange={(e) => setAmount(e.target.value)}
                                    disabled={whole}
                                    inputMode="decimal"
                                    autoComplete="off"
                                    placeholder="0"
                                />
                                {!whole && (
                                    <Button
                                        type="button"
                                        variant="outline"
                                        onClick={() => setAmount(most)}
                                    >
                                        Max
                                    </Button>
                                )}
                            </div>
                            {whole && (
                                <p
                                    className="text-muted-foreground text-sm"
                                    data-testid="custody-whole"
                                >
                                    What {custodian} holds for you there leaves
                                    only all at once.
                                </p>
                            )}
                            {amountError && (
                                <p
                                    className="text-destructive text-sm"
                                    data-testid="custody-amount-error"
                                >
                                    {amountError}
                                </p>
                            )}
                        </div>
                    )}
                    <div className="flex gap-2.5">
                        {problem === null && (
                            <Button
                                type="submit"
                                // The custodian's name is on the button: the
                                // last thing read before pressing it. A long
                                // name wraps rather than being cut.
                                className="h-auto min-h-9 flex-1 whitespace-normal break-words rounded-xl bg-indigo-500 py-2 text-white hover:bg-indigo-500/90"
                                disabled={!ready || pending}
                            >
                                {words.title}
                                {ready && normalized !== null
                                    ? ` ${formatAmount(normalized)} ${name}`
                                    : ""}{" "}
                                {way === "deposit" ? "with" : "from"}{" "}
                                {custodian}
                            </Button>
                        )}
                        {request.returnTo && pending ? (
                            <Button
                                type="button"
                                variant="secondary"
                                className="rounded-xl"
                                disabled
                            >
                                Cancel
                            </Button>
                        ) : request.returnTo ? (
                            <Button
                                asChild
                                variant="secondary"
                                className="rounded-xl"
                            >
                                <a
                                    href={back("cancelled")}
                                    data-testid="custody-cancel"
                                >
                                    Cancel
                                </a>
                            </Button>
                        ) : (
                            <Button
                                asChild
                                variant="secondary"
                                className="rounded-xl"
                            >
                                <Link to="/">Cancel</Link>
                            </Button>
                        )}
                    </div>
                </form>
            )}

            {moved === undefined &&
                (request.returnTo || request.refusedReturn) && (
                    <p
                        className="text-muted-foreground text-xs"
                        data-testid="custody-return"
                    >
                        {request.returnTo
                            ? `Afterwards you can go back to ${new URL(request.returnTo).host}, the site of ${custodian}.`
                            : `It asked to send you on to another address afterwards. That address is not the site of ${custodian}, so it is not followed.`}
                    </p>
                )}
        </FormScreen>
    );
};
