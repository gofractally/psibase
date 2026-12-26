import { CircleCheck, TriangleAlert } from "lucide-react";

import { QueryError } from "@/components/query-error";

import { useTallyContacts } from "@/hooks/use-tally-contacts";
import { useCreditLines, useObligations } from "@/hooks/use-tally-data";
import { tokenBuyFillers, twoWayFillers } from "@/lib/fillers";

import { cn } from "@shared/lib/utils";

const NAMES_SHOWN = 3;

type Props =
    | {
          kind: "two-way";
          a: number | undefined;
          b: number | undefined;
          symbols: { a: string; b: string };
      }
    | { kind: "token-buy"; asset: number | undefined; symbol: string }
    | { kind: "token-sell" };

/**
 * Says who could fill an order before it is posted.
 *
 * Two-way rate: anyone with a debt to or from you in either asset can settle
 * it, with no credit line. A new trade also needs your line to them in one
 * asset and theirs to you in the other.
 * Buying an IOU with tokens: the taker draws on your line, or unwinds an IOU
 * you already owe them.
 * Selling an IOU for tokens: anyone with the tokens in their wallet. No line.
 */
export function CanFillHint(props: Props) {
    const { user, label } = useTallyContacts("/trade");
    const credit = useCreditLines();
    const balances = useObligations();

    if (props.kind === "token-sell") {
        return (
            <Note ok>
                Anyone with the tokens in their wallet can fill this. No credit
                line is needed.
            </Note>
        );
    }
    if (credit.isError || balances.isError) {
        return (
            <QueryError
                what="your balances and credit lines"
                onRetry={() => {
                    if (credit.isError) void credit.refetch();
                    if (balances.isError) void balances.refetch();
                }}
            />
        );
    }
    if (!user || !credit.isSuccess || !balances.isSuccess) return null;
    const lines = credit.data;
    const obligations = balances.data;

    let accounts: string[] = [];
    let empty: string;
    if (props.kind === "two-way") {
        if (props.a === undefined || props.b === undefined) return null;
        if (props.a === props.b) return null;
        accounts = twoWayFillers(
            lines,
            obligations,
            user,
            props.a,
            props.b,
        ).map((f) => f.account);
        empty = `Nobody can fill this yet. It needs someone who owes you, or is owed by you, in ${props.symbols.a} or ${props.symbols.b}. Or a pair of credit lines: yours to them in one asset and theirs to you in the other.`;
    } else {
        if (props.asset === undefined) return null;
        accounts = tokenBuyFillers(lines, obligations, user, props.asset);
        empty = `Nobody can fill this yet. It needs someone you have given a ${props.symbol} credit line, or someone you owe ${props.symbol}.`;
    }

    if (accounts.length === 0) return <Note>{empty}</Note>;

    const names = accounts.slice(0, NAMES_SHOWN).map(label);
    const more = accounts.length - names.length;
    return (
        <Note ok>
            {accounts.length === 1 ? "1 person" : `${accounts.length} people`}{" "}
            can fill this: {names.join(", ")}
            {more > 0 ? ` and ${more} more` : ""}.
        </Note>
    );
}

function Note({
    ok = false,
    children,
}: {
    ok?: boolean;
    children: React.ReactNode;
}) {
    const Icon = ok ? CircleCheck : TriangleAlert;
    return (
        <p
            className={cn(
                "flex items-start gap-2 text-sm",
                ok
                    ? "text-muted-foreground"
                    : "text-amber-800 dark:text-amber-300",
            )}
        >
            <Icon aria-hidden className="mt-0.5 size-4 shrink-0" />
            <span>{children}</span>
        </p>
    );
}
