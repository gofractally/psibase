import type { TokenInfo } from "@/lib/schemas";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { z } from "zod";

import { useAccountChanged } from "@/hooks/use-command";
import { useToken } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { commands, give } from "@/lib/commands";
import { formatAmount, fromUnits, toUnits } from "@/lib/decimal";
import QueryKey from "@/lib/query-keys";
import {
    balanceOf,
    tokenName,
    tokenOf,
    waitingToClaim,
} from "@/lib/wallet";

import { callPluginFunction, symbol } from "@shared/lib/plugins";
import { SYMBOL_PAYMENT } from "@shared/lib/plugins/symbol";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { toast } from "@shared/shadcn/ui/sonner";

const zQuote = z.object({
    taken: z.boolean(),
    onSale: z.boolean(),
    price: z.string().regex(/^\d{1,20}$/),
    tokenId: z.number().int(),
    open: z.boolean(),
});

/** The account of the service that sells symbols. */
const SELLER = "symbol";

/**
 * Buying a symbol for a token, where the token is: type a name, see
 * whether it is free and what it costs, and buy it onto the token.
 *
 * The symbol service sells symbols and is paid in a token it names.
 * Nothing is pulled from a balance: the wallet first pays the price in to
 * the symbol service (a deposit, which stays the user's until it is
 * spent), and then asks the symbol service to take the price from there
 * and put the symbol on the token. If the second step does not happen,
 * what was paid in shows on the network token's screen as held for the
 * user, to use on another try or to take back.
 */
export const BuySymbol = ({
    token,
    onDone,
}: {
    token: TokenInfo;
    onDone: () => void;
}) => {
    const { user, wallet } = useWallet();
    const accountChanged = useAccountChanged();
    const queryClient = useQueryClient();
    const [text, setText] = useState("");
    const name = text.trim().toLowerCase();
    const NAME = name.toUpperCase();
    const wellFormed = /^[a-z]{3,7}$/.test(name);

    const quote = useQuery({
        queryKey: QueryKey.symbolQuote(name),
        enabled: wellFormed,
        // A price moves with demand: an old one is asked for again.
        staleTime: 5000,
        queryFn: async () =>
            zQuote.parse(await callPluginFunction(symbol.api.quote, [name])),
    });
    const q = wellFormed ? quote.data : undefined;

    // The token symbols are sold for, which the price is in: from the
    // wallet if it mentions it, otherwise read once.
    const netId = q?.tokenId ?? 0;
    const mentioned = netId ? tokenOf(wallet, netId) : undefined;
    const looked = useToken(netId || undefined, netId !== 0 && !mentioned);
    const precision = (mentioned ?? looked.data ?? undefined)?.precision;

    const units = (amount: string | undefined) =>
        precision === undefined
            ? 0n
            : (toUnits(amount ?? "0", precision) ?? 0n);
    const price = q ? BigInt(q.price) : 0n;
    const have = units(balanceOf(wallet, netId));
    // What the user has already paid in to the symbol service and not
    // spent: it counts toward the price.
    const paidIn = units(
        wallet.heldForMe.find(
            (h) =>
                h.custodian === SELLER &&
                h.kind === SYMBOL_PAYMENT &&
                h.tokenId === netId &&
                h.tag === "",
        )?.amount,
    );
    const need = price > paidIn ? price - paidIn : 0n;
    const written = (amount: bigint) =>
        `${formatAmount(fromUnits(amount, precision ?? 0))} ${tokenName(netId)}`;

    const forSale =
        q !== undefined &&
        !q.taken &&
        q.onSale &&
        q.open &&
        precision !== undefined;
    const canPay = forSale && have >= need;

    const buy = useMutation({
        mutationFn: async () => {
            if (!q || precision === undefined) return;
            let paid = false;
            const run = async () => {
                if (need > 0n) {
                    // The payment is the wallet's own command, made as
                    // the account this page shows or not at all.
                    await give(user, commands.deposit, [
                        netId,
                        SELLER,
                        SYMBOL_PAYMENT,
                        fromUnits(need, precision),
                        `for the symbol ${name}`,
                    ]);
                    paid = true;
                }
                await callPluginFunction(symbol.api.buyForToken, [
                    token.id,
                    name,
                    q.price,
                ]);
            };
            const done = run();
            toast.promise(done, {
                loading: `Buying ${NAME}`,
                success: `${NAME} is on the token`,
                error: (error: Error) => ({
                    message: `${NAME} was not bought`,
                    description: paid
                        ? `${error.message} What you paid in is held for you by the symbol service: it is used when you try again, or you can take it back on the screen of ${tokenName(netId)}.`
                        : error.message,
                }),
            });
            await done;
        },
        onSuccess: () => {
            setText("");
            void queryClient.invalidateQueries({
                queryKey: QueryKey.symbolQuote(name),
            });
            onDone();
        },
        onError: (error) => {
            if (accountChanged(error)) return;
            void queryClient.invalidateQueries({
                queryKey: QueryKey.symbolQuote(name),
            });
        },
    });

    let says: string | null = null;
    if (name !== "" && !wellFormed) {
        says = "A symbol is 3 to 7 letters.";
    } else if (wellFormed && quote.isPending) {
        says = "Looking it up.";
    } else if (wellFormed && quote.isError) {
        says = "Its price could not be looked up.";
    } else if (q) {
        if (q.taken) says = `${NAME} is taken.`;
        else if (!q.onSale)
            says = `Symbols of ${name.length} letters are not sold.`;
        else if (q.tokenId === 0)
            says =
                "This network has not named the token symbols are sold in, so none can be bought yet.";
        else if (!q.open)
            says = "The symbol service does not take payment yet.";
        else if (precision === undefined) says = "Looking it up.";
        else {
            says = `${NAME} is free. It costs ${written(price)}.`;
            if (paidIn > 0n) {
                says += ` You have ${written(paidIn)} paid in already, which counts toward it.`;
            }
            if (!canPay) {
                says += ` You have ${written(have)}.`;
                // The price is paid from the user's own balance: what
                // waits of a token not accepted yet is not in it.
                const toClaim = waitingToClaim(wallet, user, netId);
                if (toClaim) says += ` ${toClaim}, on its screen in this wallet.`;
            }
        }
    }

    return (
        <div className="space-y-2" data-testid="buy-symbol">
            <div className="text-sm font-medium">Get a new symbol</div>
            <form
                className="flex flex-wrap items-center gap-2"
                onSubmit={(e) => {
                    e.preventDefault();
                    if (canPay && !buy.isPending) buy.mutate();
                }}
            >
                <Input
                    id={`buy-symbol-${token.id}`}
                    aria-label="A new symbol"
                    value={text}
                    onChange={(e) => setText(e.target.value)}
                    placeholder="3 to 7 letters"
                    autoComplete="off"
                    autoCapitalize="none"
                    spellCheck={false}
                    maxLength={7}
                    className="w-40 uppercase placeholder:normal-case"
                />
                <Button
                    type="submit"
                    variant="outline"
                    disabled={!canPay || buy.isPending}
                >
                    Buy and put on this token
                </Button>
            </form>
            <p
                className="text-muted-foreground text-sm"
                data-testid="symbol-quote"
            >
                {says ??
                    "Type a name to see whether it is free and what it costs. Symbols are sold by the symbol service, for the token it names."}
            </p>
        </div>
    );
};
