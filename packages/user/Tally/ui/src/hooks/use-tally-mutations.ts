import type { TokenSalePlan } from "@/hooks/use-token-swap-quote";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";

import { humanToRaw } from "@/lib/amount";
import { TALLY_SERVICE } from "@/lib/constants";
import { type SettlementOpportunity, tallyAuthorized } from "@/lib/graphql";
import { forgetInviteToken } from "@/lib/invite";
import { QueryKey } from "@/lib/query-keys";
import { tallyErrorMessage } from "@/lib/tally-errors";

import { getCurrentUser, useCurrentUser } from "@shared/hooks/use-current-user";
import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import { supervisor } from "@shared/lib/supervisor";
import { toast } from "@shared/shadcn/ui/sonner";

/** Balances and lines. Skips activity queries so a feed poll cannot refetch itself. */
export function useInvalidateLedger() {
    const qc = useQueryClient();
    const { data: user } = useCurrentUser();
    return useCallback(() => {
        void qc.invalidateQueries({ queryKey: QueryKey.assets() });
        if (!user) return;
        void qc.invalidateQueries({ queryKey: QueryKey.creditLines(user) });
        void qc.invalidateQueries({ queryKey: QueryKey.bookAuths(user) });
        void qc.invalidateQueries({ queryKey: QueryKey.obligations(user) });
        // A balance change can invalidate a proposal before its expiry.
        void qc.resetQueries({
            queryKey: ["tally", "settlementOpportunities", user],
        });
        void qc.invalidateQueries({
            queryKey: QueryKey.forwardOffers(user),
        });
        void qc.invalidateQueries({
            queryKey: QueryKey.claimOffers(user),
        });
        void qc.invalidateQueries({
            queryKey: ["tally", "fxOffers"],
        });
        void qc.invalidateQueries({
            queryKey: QueryKey.requests(user),
        });
        void qc.invalidateQueries({
            queryKey: QueryKey.payAuths(user),
        });
        void qc.invalidateQueries({ queryKey: QueryKey.invites(user) });
        void qc.invalidateQueries({ queryKey: ["tally", "cashQuotes"] });
        void qc.invalidateQueries({ queryKey: ["tally", "tallyRelays"] });
        void qc.invalidateQueries({ queryKey: ["tally", "tokenRelays"] });
        // A pool posted or removed changes what the swap page can offer.
        void qc.invalidateQueries({ queryKey: ["tally", "tokenSwapPairs"] });
        void qc.invalidateQueries({
            queryKey: QueryKey.cashVault(user),
        });
        void qc.invalidateQueries({ queryKey: ["tally", "walletBalance"] });
        void qc.invalidateQueries({
            queryKey: ["tally", "pendingTokenBalance"],
        });
    }, [qc, user]);
}

function useInvalidateTally() {
    const qc = useQueryClient();
    const { data: user } = useCurrentUser();
    const invalidateLedger = useInvalidateLedger();
    return () => {
        invalidateLedger();
        if (!user) return;
        void qc.invalidateQueries({
            queryKey: QueryKey.activityFeed(user),
        });
        void qc.invalidateQueries({ queryKey: ["tally", "activityWith"] });
        void qc.invalidateQueries({ queryKey: ["tally", "activity"] });
    };
}

type OfferSide = "buy" | "sell";
type CashDirection = "in" | "out";

// The picker and GraphQL use zero for no expiry; WIT uses none.
function optionalExpiry(seconds?: number) {
    if (seconds === undefined || seconds === 0) return undefined;
    if (!Number.isInteger(seconds) || seconds < 0 || seconds > 0xffffffff)
        throw new RangeError("Expiry must fit in unsigned 32-bit seconds");
    return seconds;
}

async function tallyCall(method: string, params: unknown[]) {
    await supervisor.functionCall({
        service: TALLY_SERVICE,
        intf: "api",
        method,
        params,
    });
}

export function useSetCreditLine() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            debtor: string;
            assetId: number;
            /** Human decimal, e.g. `"100.00"` */
            limit: string;
            depleteOnDebit: boolean;
        }) =>
            tallyCall("setCreditLine", [
                p.debtor,
                p.assetId,
                p.limit,
                p.depleteOnDebit,
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Credit line saved");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useRemoveCreditLine() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: { debtor: string; assetId: number }) =>
            tallyCall("removeCreditLine", [p.debtor, p.assetId]),
        onSuccess: () => {
            invalidate();
            toast.success("Credit line removed");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useSetBookAuth() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            creditor: string;
            assetId: number;
            remaining: string;
            expiresAtSeconds?: number;
        }) =>
            tallyCall("setBookAuth", [
                p.creditor,
                p.assetId,
                p.remaining,
                optionalExpiry(p.expiresAtSeconds),
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Expense permission saved");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useRemoveBookAuth() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: { creditor: string; assetId: number }) =>
            tallyCall("removeBookAuth", [p.creditor, p.assetId]),
        onSuccess: () => {
            invalidate();
            toast.success("Expense permission removed");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useBook() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            debtor: string;
            assetId: number;
            amount: string;
            memo: string;
        }) => tallyCall("book", [p.debtor, p.assetId, p.amount, p.memo]),
        onSuccess: () => {
            invalidate();
            toast.success("Expense recorded");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useDeposit() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            depositor: string;
            assetId: number;
            amount: string;
            requestId?: number;
        }) =>
            tallyCall("deposit", [
                p.depositor,
                p.assetId,
                p.amount,
                p.requestId,
            ]),
        onSuccess: (_, { requestId }) => {
            invalidate();
            toast.success(requestId ? "Payment confirmed" : "Expense recorded");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useCreateRequest() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            kind: "invoice" | "please-book";
            counterparty?: string;
            assetId: number;
            amount: string;
            memo: string;
            expiresAtSeconds?: number;
        }) =>
            tallyCall("createRequest", [
                p.kind,
                p.counterparty,
                p.assetId,
                p.amount,
                p.memo,
                optionalExpiry(p.expiresAtSeconds),
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Request posted");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useCancelRequest() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (id: number) => tallyCall("cancelRequest", [id]),
        onSuccess: () => {
            invalidate();
            toast.success("Request cancelled");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

/** The debtor reduces their own debt to one account. Never below zero. */
export function useDisown() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            creditor: string;
            assetId: number;
            amount: string;
            /** Why. Up to 80 bytes. Shown in both parties' history. */
            memo: string;
        }) => tallyCall("disown", [p.creditor, p.assetId, p.amount, p.memo]),
        onSuccess: () => {
            invalidate();
            toast.success("Debt disowned");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useForgive() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            debtor: string;
            assetId: number;
            amount: string;
        }) => tallyCall("forgive", [p.debtor, p.assetId, p.amount]),
        onSuccess: () => {
            invalidate();
            toast.success("Claim written off");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

function useRefreshSettlement() {
    const invalidate = useInvalidateTally();
    const qc = useQueryClient();
    const { data: user } = useCurrentUser();
    return () => {
        invalidate();
        return qc.invalidateQueries({
            queryKey: QueryKey.nettingSettings(user),
        });
    };
}

export function useSetNetting() {
    const refresh = useRefreshSettlement();
    return useMutation({
        networkMode: "always",
        mutationFn: (p: {
            counterparty?: string;
            assetId: number;
            allowed: boolean | undefined;
        }) => tallyCall("setNetting", [p.counterparty, p.assetId, p.allowed]),
        onSuccess: async () => {
            await refresh();
            toast.success("Circular settlement settings saved");
        },
        onError: (e: Error) => toast.error(tallyErrorMessage(e.message)),
    });
}

export function useSettle(assetId: number) {
    const { data: user } = useCurrentUser();
    const qc = useQueryClient();
    const refresh = useRefreshSettlement();
    return useMutation({
        // Never queue a signed action for a later reconnect.
        networkMode: "always",
        retry: false,
        gcTime: 0,
        mutationFn: (p: SettlementOpportunity) => {
            // Timers can be delayed, and a refetch can replace the clicked match.
            const current = qc.getQueryState(
                QueryKey.settlementOpportunities(user, assetId),
            );
            if (
                !user ||
                getCurrentUser(qc) !== user ||
                p.assetId !== assetId ||
                current?.status !== "success" ||
                current.fetchStatus !== "idle" ||
                current.data !== p ||
                p.expiresAt * 1000 <= Date.now()
            ) {
                throw new Error("This settlement is no longer available.");
            }
            return tallyCall("settle", [assetId, p.amount, p.settlement]);
        },
        onSuccess: () => toast.success("Circular settlement complete"),
        onError: () =>
            toast.error("Could not clear debts. Checking for a new match."),
        onSettled: refresh,
    });
}

export function usePathPay() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            route: string;
            /** Raw units from the quote. */
            amount: string;
            minReturn: string;
            requestId?: number;
        }) =>
            tallyCall("pathPay", [
                p.route,
                p.amount,
                p.minReturn,
                p.requestId,
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Payment sent");
        },
        onError: (e: Error) => toast.error(tallyErrorMessage(e.message)),
    });
}

export function useSetPayAuth() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            payee: string;
            assetId: number;
            amount: string;
            maxSpend: string;
            periodSeconds: number;
            nextDueSeconds: number;
            endsAtSeconds: number;
        }) =>
            tallyCall("setPayAuth", [
                p.payee,
                p.assetId,
                p.amount,
                p.maxSpend,
                p.periodSeconds,
                p.nextDueSeconds,
                p.endsAtSeconds,
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Repeating payment saved");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useRunPayAuth() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: { id: number; route: string }) =>
            tallyCall("runPayAuth", [p.id, p.route]),
        onSuccess: () => {
            invalidate();
            toast.success("Repeating payment collected");
        },
        onError: (e: Error) => toast.error(tallyErrorMessage(e.message)),
    });
}

export function useCancelPayAuth() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: { id: number; forceCancel: boolean }) =>
            tallyCall("cancelPayAuth", [p.id, p.forceCancel]),
        onSuccess: () => {
            invalidate();
            toast.success("Repeating payment deleted");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function usePayInvoice() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            route: string;
            /** Raw units, the most the payer will be drawn. */
            maxSpend: string;
            requestId: number;
        }) => tallyCall("payInv", [p.route, p.maxSpend, p.requestId]),
        onSuccess: () => {
            invalidate();
            toast.success("Invoice paid");
        },
        onError: (e: Error) => toast.error(tallyErrorMessage(e.message)),
    });
}

export type PathQuote = {
    /** Sealed blob. Submit this; do not build a hop list. */
    route: string;
    /** Raw units. */
    amountIn: string;
    amountOut: string;
    expiresAt: number;
    hopCount: number;
    /** Suggested path_pay min-return (last-hop asset). */
    minReturn: string;
};

/** Curve output or required input. The plugin calls the service math. */
export function useCurveQuote(
    reserveIn: bigint,
    reserveOut: bigint,
    amount: bigint,
    feePpm: number,
    exactOut: boolean,
) {
    const enabled =
        reserveIn > 0n &&
        reserveOut > 0n &&
        amount > 0n &&
        feePpm >= 0 &&
        feePpm < 1_000_000;
    return useQuery({
        queryKey: [
            "tally",
            "curveQuote",
            exactOut ? "in" : "out",
            reserveIn.toString(),
            reserveOut.toString(),
            amount.toString(),
            feePpm,
        ],
        enabled,
        staleTime: Infinity,
        queryFn: async (): Promise<bigint | null> => {
            const res = await supervisor.functionCall({
                service: TALLY_SERVICE,
                intf: "helpers",
                method: exactOut ? "quoteCurveIn" : "quoteCurveOut",
                params: [
                    reserveIn.toString(),
                    reserveOut.toString(),
                    amount.toString(),
                    feePpm,
                ],
            });
            if (res == null || res === "") return null;
            return BigInt(String(res));
        },
    });
}

/** `graphqlAuth` with the operator-only errors worded for users. */
async function quoteGraphql<T>(
    call: Parameters<typeof graphqlAuth>[0],
    query: string,
): Promise<T> {
    try {
        return await graphqlAuth<T>(call, query);
    } catch (e) {
        throw new Error(tallyErrorMessage((e as Error).message));
    }
}

/** Sealed path quote. Hops stay on the query service. */
export function useQuotePath() {
    return useMutation({
        mutationFn: async (p: {
            fromAccount: string;
            toAccount: string;
            /** Human decimal. */
            amount: string;
            fromAsset: number;
            /** Final hop must be in this asset. */
            toAsset: number;
            /** Search depth. Omit to use the service default. */
            maxHops?: number;
            /**
             * false: `amount` is what you send (fees reduce receive).
             * true: `amount` is what payee receives (you absorb hop/FX fees).
             */
            exactOut?: boolean;
        }): Promise<PathQuote> => {
            const exactOut = p.exactOut === true;
            // JSON.stringify gives a valid GraphQL string literal, so free
            // text such as a typed payee cannot break out of the query.
            const data = await quoteGraphql<{
                quotePath: {
                    route: string;
                    amountIn: string;
                    amountOut: string;
                    minReturn: string;
                    expiresAt: number;
                    hopCount: number;
                };
            }>(
                tallyAuthorized.authorized.graphql,
                `{ quotePath(from: ${JSON.stringify(p.fromAccount)}, to: ${JSON.stringify(p.toAccount)}, amount: ${JSON.stringify(p.amount)}, fromAsset: ${p.fromAsset}, toAsset: ${p.toAsset}, ${p.maxHops === undefined ? "" : `maxHops: ${p.maxHops}, `}exactOut: ${exactOut}) {
                    route amountIn amountOut minReturn expiresAt hopCount
                } }`,
            );
            const q = data.quotePath;
            return {
                route: q.route,
                amountIn: q.amountIn,
                amountOut: q.amountOut,
                minReturn: q.minReturn,
                expiresAt: q.expiresAt,
                hopCount: q.hopCount,
            };
        },
    });
}

type SwapQuote = Omit<PathQuote, "route" | "hopCount"> & {
    legs: PathQuote[];
};

export type PaymentSimulation = {
    claimsBefore: string;
    claimsAfter: string;
    debtBefore: string;
    debtAfter: string;
    availableBefore: string;
    availableAfter: string;
    unwound: string;
    newDebt: string;
};

export type PaymentQuote = SwapQuote & { simulation: PaymentSimulation };

function unsignedRaw(value: string) {
    return typeof value === "string" && /^(0|[1-9]\d*)$/.test(value);
}

function validSimulation(s: PaymentSimulation) {
    return (
        s &&
        [
            s.claimsBefore,
            s.claimsAfter,
            s.debtBefore,
            s.debtAfter,
            s.availableBefore,
            s.availableAfter,
            s.unwound,
            s.newDebt,
        ].every(unsignedRaw)
    );
}

function checkedPaymentExpiry(q: PaymentQuote) {
    const invalid = new Error("Invalid payment quote. Try again.");
    if (!Array.isArray(q?.legs) || q.legs.length < 1 || q.legs.length > 4)
        throw invalid;

    const routes = new Set<string>();
    let totalIn = 0n;
    let totalOut = 0n;
    let minimum = 0n;
    for (const part of [q, ...q.legs]) {
        if (
            !part ||
            !Number.isSafeInteger(part.expiresAt) ||
            ![part.amountIn, part.amountOut, part.minReturn].every(
                (v) => unsignedRaw(v) && v !== "0" && BigInt(v) < 1n << 64n,
            ) ||
            BigInt(part.minReturn) > BigInt(part.amountOut)
        )
            throw invalid;
    }
    for (const leg of q.legs) {
        if (
            typeof leg.route !== "string" ||
            !leg.route.trim() ||
            routes.has(leg.route) ||
            !Number.isSafeInteger(leg.hopCount) ||
            leg.hopCount < 1
        )
            throw invalid;
        routes.add(leg.route);
        totalIn += BigInt(leg.amountIn);
        totalOut += BigInt(leg.amountOut);
        minimum += BigInt(leg.minReturn);
    }
    if (
        totalIn !== BigInt(q.amountIn) ||
        totalOut !== BigInt(q.amountOut) ||
        minimum !== BigInt(q.minReturn)
    )
        throw invalid;
    const expiresAt = Math.min(q.expiresAt, ...q.legs.map((l) => l.expiresAt));
    if (expiresAt * 1000 <= Date.now())
        throw new Error("Payment quote expired.");
    return expiresAt;
}

/** The signed-in payer is implicit. Only sealed routes and payer totals leave the service. */
export function useQuotePayment() {
    return useMutation({
        mutationFn: async (p: {
            to: string;
            /** Raw spend units, or raw receive units for exact-out. */
            amount: string;
            fromAsset: number;
            toAsset: number;
            maxHops?: number;
            exactOut?: boolean;
        }): Promise<PaymentQuote> => {
            const exactOut = p.exactOut === true;
            const { quotePayment: q } = await quoteGraphql<{
                quotePayment: PaymentQuote;
            }>(
                tallyAuthorized.authorized.graphql,
                `{ quotePayment(to: ${JSON.stringify(p.to)}, amount: ${JSON.stringify(p.amount)}, fromAsset: ${p.fromAsset}, toAsset: ${p.toAsset}, ${p.maxHops === undefined ? "" : `maxHops: ${p.maxHops}, `}exactOut: ${exactOut}) {
                    amountIn amountOut minReturn expiresAt
                    legs { route amountIn amountOut minReturn expiresAt hopCount }
                    simulation {
                        claimsBefore claimsAfter debtBefore debtAfter
                        availableBefore availableAfter unwound newDebt
                    }
                } }`,
            );
            const expiresAt = checkedPaymentExpiry(q);
            if ((exactOut ? q.amountOut : q.amountIn) !== p.amount) {
                throw new Error("Invalid payment quote. Try again.");
            }
            if (!validSimulation(q.simulation)) {
                throw new Error("Invalid payment simulation. Try again.");
            }
            return { ...q, expiresAt };
        },
    });
}

export function usePaySplit() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: ({
            quote,
            requestId,
        }: {
            quote: PaymentQuote;
            requestId?: number;
        }) => {
            checkedPaymentExpiry(quote);
            if (quote.legs.length < 2)
                throw new Error("Expected a split payment.");
            return tallyCall("paySplit", [
                quote.legs.map((leg) => leg.route),
                quote.amountIn,
                quote.amountOut,
                requestId,
            ]);
        },
        onSuccess: (_, { requestId }) => {
            invalidate();
            toast.success(requestId ? "Invoice paid" : "Payment sent");
        },
        onError: (e: Error) => toast.error(tallyErrorMessage(e.message)),
    });
}

function validSwapQuote(q: SwapQuote, expectedIn: bigint, maxHops: number) {
    if (!Array.isArray(q?.legs) || q.legs.length < 1 || q.legs.length > 4) {
        return false;
    }
    const positiveRaw = (s: string) =>
        typeof s === "string" &&
        /^[1-9]\d{0,19}$/.test(s) &&
        BigInt(s) < 1n << 64n;
    // Exact-in has no slippage: the output sum must also be the minimum.
    for (const part of [q, ...q.legs]) {
        if (
            !part ||
            !positiveRaw(part.amountIn) ||
            !positiveRaw(part.amountOut) ||
            part.minReturn !== part.amountOut ||
            !Number.isSafeInteger(part.expiresAt)
        ) {
            return false;
        }
    }

    const routes = new Set<string>();
    let totalIn = 0n;
    let totalOut = 0n;
    for (const leg of q.legs) {
        if (
            typeof leg.route !== "string" ||
            !leg.route.trim() ||
            routes.has(leg.route) ||
            !Number.isInteger(leg.hopCount) ||
            leg.hopCount < 2 ||
            leg.hopCount > maxHops ||
            (q.legs.length > 1 && ![2, 4].includes(leg.hopCount))
        ) {
            return false;
        }
        routes.add(leg.route);
        totalIn += BigInt(leg.amountIn);
        totalOut += BigInt(leg.amountOut);
    }
    return (
        totalIn === expectedIn &&
        totalIn === BigInt(q.amountIn) &&
        totalOut === BigInt(q.amountOut)
    );
}

function checkSwapExpiry(expiresAt: number) {
    if (expiresAt * 1000 <= Date.now()) {
        throw new Error("That quote expired. Try again.");
    }
}

export function useQuoteSwap() {
    return useMutation({
        mutationFn: async (p: {
            amount: string;
            precision: number;
            fromAsset: number;
            toAsset: number;
            maxHops: number;
        }) => {
            const data = await quoteGraphql<{ quoteSwap: SwapQuote }>(
                tallyAuthorized.authorized.graphql,
                `{ quoteSwap(amount: ${JSON.stringify(p.amount)}, fromAsset: ${p.fromAsset}, toAsset: ${p.toAsset}, maxHops: ${p.maxHops}) {
                    amountIn amountOut minReturn expiresAt
                    legs { route amountIn amountOut minReturn expiresAt hopCount }
                } }`,
            );
            const q = data.quoteSwap;
            const expectedIn = humanToRaw(p.amount, p.precision);
            if (!validSwapQuote(q, expectedIn, p.maxHops)) {
                throw new Error("Invalid swap quote. Try again.");
            }
            const expiresAt = Math.min(
                q.expiresAt,
                ...q.legs.map((leg) => leg.expiresAt),
            );
            checkSwapExpiry(expiresAt);
            return {
                ...q,
                fromAsset: p.fromAsset,
                toAsset: p.toAsset,
                expiresAt,
            };
        },
    });
}

export function useIouSwap() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: (q: SwapQuote & { fromAsset: number; toAsset: number }) => {
            // A background tab can delay the page's refresh timer.
            checkSwapExpiry(q.expiresAt);
            return tallyCall("iouSwap", [
                q.fromAsset,
                q.toAsset,
                q.amountIn,
                q.minReturn,
                q.legs.map((leg) => leg.route),
            ]);
        },
        onSuccess: () => {
            invalidate();
            toast.success("Swap succeeded");
        },
        onError: (e: Error) => toast.error(tallyErrorMessage(e.message)),
    });
}

export function useSetForwardOffer() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            nextHop?: string;
            assetId: number;
            feeFixed: string;
            feePpm: number;
            expiresAtSeconds?: number;
            allowUnknown: boolean;
        }) => {
            await tallyCall("setForwardOffer", [
                p.nextHop,
                p.assetId,
                p.feeFixed,
                p.feePpm,
                optionalExpiry(p.expiresAtSeconds),
                p.allowUnknown,
            ]);
        },
        onSuccess: () => {
            invalidate();
            toast.success("Forwarding saved");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useRemoveForwardOffer() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: { nextHop?: string; assetId: number }) =>
            tallyCall("removeForwardOffer", [p.nextHop, p.assetId]),
        onSuccess: () => {
            invalidate();
            toast.success("Forwarding removed");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useSetClaimOffer() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            debtor?: string;
            assetId: number;
            side: OfferSide;
            feeFixed: string;
            feePpm: number;
            remaining: string;
            expiresAtSeconds?: number;
        }) =>
            tallyCall("setClaimOffer", [
                p.debtor,
                p.assetId,
                p.side,
                p.feeFixed,
                p.feePpm,
                p.remaining,
                optionalExpiry(p.expiresAtSeconds),
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Claim offer saved");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useRemoveClaimOffer() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            debtor?: string;
            assetId: number;
            side: OfferSide;
        }) =>
            tallyCall("removeClaimOffer", [p.debtor, p.assetId, p.side]),
        onSuccess: () => {
            invalidate();
            toast.success("Claim offer removed");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useSellClaim() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            buyer: string;
            debtor: string;
            assetId: number;
            amount: string;
            minProceeds: string;
        }) =>
            tallyCall("sellClaim", [
                p.buyer,
                p.debtor,
                p.assetId,
                p.amount,
                p.minProceeds,
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Claim sold");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useBuyClaim() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            seller: string;
            debtor: string;
            assetId: number;
            amount: string;
            maxCost: string;
        }) =>
            tallyCall("buyClaim", [
                p.seller,
                p.debtor,
                p.assetId,
                p.amount,
                p.maxCost,
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Claim bought");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useSetFxOffer() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            fromAsset: number;
            toAsset: number;
            side: OfferSide;
            feeFixed: string;
            /** Human to-asset units per 1 from-asset unit, e.g. `"0.45"`. */
            toRate: string;
            /** From-asset still accepted on this side. Saving replaces what is left. */
            remaining: string;
            expiresAtSeconds?: number;
            /**
             * Creditor side only. The offer settles debt the taker already owes
             * you. It never opens a new trade and path pay does not use it.
             */
            rebookOnly?: boolean;
        }) =>
            tallyCall("setFxOffer", [
                p.fromAsset,
                p.toAsset,
                p.side,
                p.feeFixed,
                p.toRate,
                p.remaining,
                optionalExpiry(p.expiresAtSeconds),
                p.rebookOnly ?? false,
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("FX offer saved");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useSetExchangeQuotes() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            assetA: number;
            assetB: number;
            /** Human units of B per 1 A. The real market rate. */
            marketRate: string;
            /** Percent taken off each direction, in ppm. 5% is 50_000. */
            spreadPpm: number;
            remainingA: string;
            remainingB: string;
            expiresAtSeconds?: number;
        }) =>
            tallyCall("setExchangeQuotes", [
                p.assetA,
                p.assetB,
                p.marketRate,
                p.spreadPpm,
                p.remainingA,
                p.remainingB,
                optionalExpiry(p.expiresAtSeconds),
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Both rates saved");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useRemoveFxOffer() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            fromAsset: number;
            toAsset: number;
            side: OfferSide;
        }) =>
            tallyCall("removeFxOffer", [
                p.fromAsset,
                p.toAsset,
                p.side,
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("FX offer removed");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

/** Remove several FX rows in turn, with one toast. A two-way rate is four rows. */
export function useRemoveFxOffers() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (
            rows: {
                fromAsset: number;
                toAsset: number;
                side: OfferSide;
            }[],
        ) => {
            for (const p of rows) {
                await tallyCall("removeFxOffer", [
                    p.fromAsset,
                    p.toAsset,
                    p.side,
                ]);
            }
        },
        onSuccess: () => {
            invalidate();
            toast.success("Rate removed");
        },
        onError: (e: Error) => {
            invalidate();
            toast.error(e.message);
        },
    });
}

/**
 * Post a rate. `fundTokens` is added to your cash vault, which an out rate
 * pays from. It comes from your wallet, and `"0"` adds none.
 */
export function useSetCashQuote() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            assetId: number;
            tokenId: number;
            direction: CashDirection;
            feeFixed: string;
            toRate: string;
            remaining: string;
            expiresAtSeconds?: number;
            fundTokens: string;
        }) => {
            const post = () =>
                tallyCall("setCashQuote", [
                    p.assetId,
                    p.tokenId,
                    p.direction,
                    p.feeFixed,
                    p.toRate,
                    p.remaining,
                    optionalExpiry(p.expiresAtSeconds),
                    p.fundTokens,
                ]);
            if (!isPositive(p.fundTokens)) return post();
            return withTokenCredit(
                {
                    tokenId: p.tokenId,
                    amount: p.fundTokens,
                    memo: "cash_quote",
                    failure: "The rate was not saved.",
                },
                post,
            );
        },
        onSuccess: () => {
            invalidate();
            toast.success("Rate saved");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useRemoveCashQuote() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            assetId: number;
            tokenId: number;
            direction: CashDirection;
        }) => tallyCall("removeCashQuote", [p.assetId, p.tokenId, p.direction]),
        onSuccess: () => {
            invalidate();
            toast.success("Rate removed");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

async function tokensCredit(tokenId: number, amount: string, memo: string) {
    await supervisor.functionCall({
        service: "tokens",
        intf: "user",
        method: "credit",
        params: [tokenId, TALLY_SERVICE, amount, memo],
    });
}

async function tokensUncredit(tokenId: number, amount: string, memo: string) {
    await supervisor.functionCall({
        service: "tokens",
        intf: "user",
        method: "uncredit",
        params: [tokenId, TALLY_SERVICE, amount, memo],
    });
}

export function useDebitTokens() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: { tokenId: number; amount: string }) =>
            supervisor.functionCall({
                service: "tokens",
                intf: "user",
                method: "debit",
                params: [
                    p.tokenId,
                    TALLY_SERVICE,
                    p.amount,
                    "Claim from tally",
                ],
            }),
        onSuccess: () => {
            invalidate();
            toast.success("Tokens claimed to your wallet");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

/** True when a human decimal amount is more than zero. */
function isPositive(amount: string): boolean {
    return /[1-9]/.test(amount);
}

/**
 * Tally takes tokens only inside the action that needs them, from the credit
 * the signer gave it first: there is no standalone deposit. Credit `amount`,
 * run `call`, and take the credit back if `call` fails. `failure` leads the
 * message when even that rollback fails.
 */
async function withTokenCredit<T>(
    credit: { tokenId: number; amount: string; memo: string; failure: string },
    call: () => Promise<T>,
): Promise<T> {
    await tokensCredit(credit.tokenId, credit.amount, credit.memo);
    try {
        return await call();
    } catch (e) {
        try {
            await tokensUncredit(credit.tokenId, credit.amount, credit.memo);
        } catch {
            throw new Error(
                `${credit.failure} Tokens are still credited to ${TALLY_SERVICE} and the rollback failed.`,
            );
        }
        throw e;
    }
}

export function useCashWithdraw() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: { tokenId: number; amount: string }) =>
            tallyCall("cashWithdraw", [p.tokenId, p.amount]),
        onSuccess: () => {
            invalidate();
            toast.success("Tokens withdrawn");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useCashOut() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            cashier: string;
            assetId: number;
            tokenId: number;
            amountTally: string;
            minTokens: string;
        }) =>
            tallyCall("cashOut", [
                p.cashier,
                p.assetId,
                p.tokenId,
                p.amountTally,
                p.minTokens,
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Tokens received");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

/** Sell tokens from your wallet at a cashier's rate. */
export function useCashIn() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            cashier: string;
            assetId: number;
            tokenId: number;
            amountTokens: string;
            minTally: string;
        }) =>
            withTokenCredit(
                {
                    tokenId: p.tokenId,
                    amount: p.amountTokens,
                    memo: "cash_in",
                    failure: "The sale did not go through.",
                },
                () =>
                    tallyCall("cashIn", [
                        p.cashier,
                        p.assetId,
                        p.tokenId,
                        p.amountTokens,
                        p.minTally,
                    ]),
            ),
        onSuccess: () => {
            invalidate();
            toast.success("IOU received");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useCreateInvite() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            assetId: number;
            /** Credit line the claimee gets. `"0"` for none. */
            limit: string;
            depleteOnDebit: boolean;
            /** What you will owe the claimee, booked at the claim. `"0"` for none. */
            deposit?: string;
        }): Promise<{ inviteId: number; inviteToken: string }> => {
            const res = (await supervisor.functionCall({
                service: TALLY_SERVICE,
                intf: "api",
                method: "createInvite",
                params: [
                    p.assetId,
                    p.limit,
                    p.depleteOnDebit,
                    p.deposit ?? "0",
                ],
            })) as Record<string, unknown>;
            const inviteId = Number(res.inviteId ?? res.invite_id);
            const inviteToken = String(
                res.inviteToken ?? res.invite_token ?? "",
            );
            if (!Number.isFinite(inviteId) || !inviteToken) {
                throw new Error("Invite plugin returned an empty token");
            }
            return { inviteId, inviteToken };
        },
        onSuccess: () => {
            invalidate();
            toast.success("Invite created");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useAddAsset() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            symbol: string;
            precision: number;
            description: string;
        }) => tallyCall("addAsset", [p.symbol, p.precision, p.description]),
        onSuccess: () => {
            invalidate();
            toast.success("Asset registered");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useDeleteInvite(successMessage = "Invite revoked") {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: { inviteId: number }) =>
            tallyCall("deleteInvite", [p.inviteId]),
        onSuccess: (_data, p) => {
            forgetInviteToken(p.inviteId);
            invalidate();
            toast.success(successMessage);
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

type FxBound = {
    tag: "min-receive" | "max-debt";
    val: string;
};

export function useRebookFx() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            poster: string;
            fromAsset: number;
            toAsset: number;
            amountFrom: string;
            bound: FxBound;
        }) =>
            tallyCall("rebookFx", [
                p.poster,
                p.fromAsset,
                p.toAsset,
                p.amountFrom,
                p.bound,
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Convert succeeded");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useTakeFx() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            poster: string;
            fromAsset: number;
            toAsset: number;
            side: OfferSide;
            amountFrom: string;
            bound: FxBound;
        }) =>
            tallyCall("takeFx", [
                p.poster,
                p.fromAsset,
                p.toAsset,
                p.side,
                p.amountFrom,
                p.bound,
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Trade taken");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useSetRelay() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            assetA: number;
            assetB: number;
            reserveA: string;
            reserveB: string;
            feePpm: number;
        }) =>
            tallyCall("setRelay", [
                p.assetA,
                p.assetB,
                p.reserveA,
                p.reserveB,
                p.feePpm,
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Pool posted");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useSetRelayFee() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            assetA: number;
            assetB: number;
            feePpm: number;
        }) => tallyCall("setRelayFee", [p.assetA, p.assetB, p.feePpm]),
        onSuccess: () => {
            invalidate();
            toast.success("Swap fee updated");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useRemoveRelay() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: { assetA: number; assetB: number }) =>
            tallyCall("removeRelay", [p.assetA, p.assetB]),
        onSuccess: () => {
            invalidate();
            toast.success("Pool removed");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useSetTokenRelay() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            assetId: number;
            tokenId: number;
            reserveTally: string;
            reserveTokens: string;
            feePpm: number;
        }) =>
            // The service debits this credit into `{sender}/{asset}/{token}`.
            withTokenCredit(
                {
                    tokenId: p.tokenId,
                    amount: p.reserveTokens,
                    memo: "relay",
                    failure: "The pool was not posted.",
                },
                () =>
                    tallyCall("setTokenRelay", [
                        p.assetId,
                        p.tokenId,
                        p.reserveTally,
                        p.reserveTokens,
                        p.feePpm,
                    ]),
            ),
        onSuccess: () => {
            invalidate();
            toast.success("Token pool posted");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useSetTokenRelayFee() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            assetId: number;
            tokenId: number;
            feePpm: number;
        }) => tallyCall("setTokenRelayFee", [p.assetId, p.tokenId, p.feePpm]),
        onSuccess: () => {
            invalidate();
            toast.success("Swap fee updated");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

export function useRemoveTokenRelay() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: { assetId: number; tokenId: number }) =>
            tallyCall("removeTokenRelay", [p.assetId, p.tokenId]),
        onSuccess: () => {
            invalidate();
            toast.success("Token pool closed");
        },
        onError: (e: Error) => toast.error(e.message),
    });
}

function submitTokenSale(plan: TokenSalePlan) {
    const { assetId, tokenId, amountTokens, minReturnRaw } = plan;
    if (plan.legs.length) {
        return tallyCall("tokenSellSplit", [
            assetId,
            tokenId,
            amountTokens,
            plan.legs.map(({ owner, tokens }) => ({ owner, tokens })),
            minReturnRaw,
        ]);
    }
    if (plan.route) {
        return tallyCall("tokenSellPath", [
            plan.route,
            tokenId,
            amountTokens,
            minReturnRaw,
        ]);
    }
    return tallyCall("tokenRelayIn", [
        plan.owner,
        assetId,
        tokenId,
        amountTokens,
        plan.minTally,
    ]);
}

/** Credit the full sale once and undo that credit if the signed action fails. */
export function useTokenSale() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: (plan: TokenSalePlan) =>
            withTokenCredit(
                {
                    tokenId: plan.tokenId,
                    amount: plan.amountTokens,
                    memo: "relay",
                    failure: "The swap did not go through.",
                },
                () => submitTokenSale(plan),
            ),
        onSuccess: () => {
            invalidate();
            toast.success("Swap succeeded");
        },
        onError: (e: Error, plan) => {
            const message = tallyErrorMessage(e.message);
            if (
                plan.legs.length &&
                /split pool no longer available|split tally below min_tally|insufficient path capacity|relay swap produced nothing|spread reduced amount to zero/i.test(
                    message,
                )
            ) {
                toast.error(
                    "The price or available credit changed. Review the new quote before swapping again.",
                );
                return;
            }
            toast.error(message);
        },
    });
}

export function usePathCash() {
    const invalidate = useInvalidateTally();
    return useMutation({
        mutationFn: async (p: {
            route: string;
            /** Raw units. */
            amount: string;
            tokenId: number;
            recipient: string;
            minTokens: string;
            maxOwed: string;
        }) =>
            tallyCall("pathCash", [
                p.route,
                p.amount,
                p.tokenId,
                p.recipient,
                p.minTokens,
                p.maxOwed,
            ]),
        onSuccess: () => {
            invalidate();
            toast.success("Swap succeeded");
        },
        onError: (e: Error) => toast.error(tallyErrorMessage(e.message)),
    });
}
