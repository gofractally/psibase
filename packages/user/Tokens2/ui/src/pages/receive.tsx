import { useState } from "react";
import { useLocation } from "react-router-dom";

import { MemoField, memoTooLong } from "@/components/memo-field";
import { TokenSelect } from "@/components/token-select";

import { useWallet } from "@/hooks/use-wallet";
import { isZero, normalizeAmount } from "@/lib/decimal";
import { buildRequestLink } from "@/lib/request-link";
import { tokenOf } from "@/lib/wallet";

import { CopyButton } from "@shared/components/copy-button";
import { PageContainer } from "@shared/components/page-container";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

const OTHER = /^[1-9]\d{0,9}$/;

export const Receive = () => {
    const { user, wallet } = useWallet();
    const location = useLocation();
    const preset =
        typeof location.state?.token === "number"
            ? (location.state.token as number)
            : undefined;

    const [tokenId, setTokenId] = useState<number | undefined>(preset);
    // A token the user does not hold yet is named by its number.
    const [otherToken, setOtherToken] = useState("");
    const [amount, setAmount] = useState("");
    const [memo, setMemo] = useState("");

    const token =
        tokenId ?? (OTHER.test(otherToken) ? Number(otherToken) : undefined);
    const precision =
        token === undefined ? undefined : tokenOf(wallet, token)?.precision;

    // With a token whose decimal places are known, the amount is written
    // as that token writes it; otherwise it goes as typed, and the payer's
    // wallet checks it.
    const typed = amount.trim();
    let linkAmount: string | undefined;
    let amountError: string | null = null;
    if (typed !== "") {
        const normalized =
            precision === undefined
                ? /^\d{1,20}(\.\d{1,18})?$/.test(typed)
                    ? typed
                    : null
                : normalizeAmount(typed, precision);
        if (normalized === null) {
            amountError =
                precision === undefined
                    ? "Enter a number."
                    : precision === 0
                      ? "Enter a whole number."
                      : `Enter a number with at most ${precision} decimal places.`;
        } else if (isZero(normalized)) {
            amountError = "Enter more than zero.";
        } else {
            linkAmount = normalized;
        }
    }

    const valid = amountError === null && !memoTooLong(memo);
    const link = buildRequestLink(window.location.origin, {
        to: user,
        token,
        amount: linkAmount,
        memo: memo || undefined,
    });

    return (
        <PageContainer className="max-w-xl space-y-6">
            <Card>
                <CardHeader>
                    <CardTitle>Your account name</CardTitle>
                    <CardDescription>
                        Anyone who knows it can send you tokens.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <div className="bg-muted/40 flex items-center justify-between rounded-md border px-3 py-2">
                        <span className="font-mono text-lg">{user}</span>
                        <CopyButton
                            text={user}
                            ariaLabel="Copy your account name"
                        />
                    </div>
                    {!wallet.autoAccept && (
                        <p className="text-muted-foreground mt-3 text-sm">
                            What you are sent waits on your Balances page until
                            you accept it. You can change that in Settings.
                        </p>
                    )}
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle>Request a payment</CardTitle>
                    <CardDescription>
                        Make a link that opens the payer's wallet with the
                        transfer filled in. Everything you enter here is in the
                        link, readable by whoever you share it with.
                    </CardDescription>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="space-y-1.5">
                        <Label htmlFor="request-token">Token</Label>
                        <TokenSelect
                            id="request-token"
                            wallet={wallet}
                            value={tokenId}
                            onChange={setTokenId}
                            noneLabel="Another token, or let them choose"
                        />
                        {tokenId === undefined && (
                            <Input
                                aria-label="Token number"
                                value={otherToken}
                                onChange={(e) => setOtherToken(e.target.value)}
                                inputMode="numeric"
                                placeholder="Token number (optional)"
                                autoComplete="off"
                            />
                        )}
                    </div>
                    <div className="space-y-1.5">
                        <Label htmlFor="request-amount">
                            Amount (optional)
                        </Label>
                        <Input
                            id="request-amount"
                            value={amount}
                            onChange={(e) => setAmount(e.target.value)}
                            inputMode="decimal"
                            autoComplete="off"
                            placeholder="0"
                        />
                        {amountError && (
                            <p className="text-destructive text-sm">
                                {amountError}
                            </p>
                        )}
                    </div>
                    <MemoField
                        id="request-memo"
                        value={memo}
                        onChange={setMemo}
                    />
                    <div className="space-y-1.5">
                        <Label htmlFor="request-link">Link to share</Label>
                        {valid ? (
                            <div className="flex items-center gap-2">
                                <Input
                                    id="request-link"
                                    readOnly
                                    value={link}
                                    onFocus={(e) => e.target.select()}
                                    className="font-mono text-xs"
                                />
                                <CopyButton
                                    text={link}
                                    ariaLabel="Copy the payment link"
                                />
                            </div>
                        ) : (
                            <p className="text-muted-foreground text-sm">
                                Fix the fields above to get a link.
                            </p>
                        )}
                    </div>
                </CardContent>
            </Card>
        </PageContainer>
    );
};
