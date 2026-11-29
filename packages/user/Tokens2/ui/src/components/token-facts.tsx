import type { TokenInfo } from "@/lib/schemas";

import { formatAmount, fromUnits, toUnits } from "@/lib/decimal";

const Fact = ({ label, value }: { label: string; value: string }) => (
    <div className="flex justify-between gap-4 py-1.5 text-sm">
        <dt className="text-muted-foreground">{label}</dt>
        <dd className="text-right tabular-nums">{value}</dd>
    </div>
);

/** What is left of what was minted. */
const circulating = (token: TokenInfo) => {
    const issued = toUnits(token.issued, token.precision);
    const burned = toUnits(token.burned, token.precision);
    if (issued === null || burned === null || burned > issued) return null;
    return fromUnits(issued - burned, token.precision);
};

/** A token's rules, as sentences. */
export const tokenRules = (token: TokenInfo): string[] => [
    token.untransferable
        ? "Only the issuer can send it; holders cannot pass it on."
        : "Holders can send it to anyone.",
    token.unrecallable
        ? "The issuer can never take it back from holders."
        : "The issuer can take it back from holders.",
    token.policy === ""
        ? "No policy service is asked before its actions."
        : `The service "${token.policy}" is asked before its actions${
              token.policyOverrides
                  ? ", and it can move balances: it may move, mint and destroy any holder's tokens"
                  : ", and it cannot move balances"
          }.`,
    token.policyLocked
        ? "The policy can never be changed."
        : "The issuer can change the policy.",
];

/** A token's public details: supply and rules. */
export const TokenFacts = ({ token }: { token: TokenInfo }) => {
    const left = circulating(token);
    return (
        <div className="space-y-4">
            <dl className="divide-y">
                {left !== null && (
                    <Fact label="In circulation" value={formatAmount(left)} />
                )}
                <Fact label="Ever minted" value={formatAmount(token.issued)} />
                <Fact
                    label="Destroyed (burned or recalled)"
                    value={formatAmount(token.burned)}
                />
                <Fact
                    label="Most that can ever be minted"
                    value={formatAmount(token.maxIssued)}
                />
                <Fact label="Decimal places" value={String(token.precision)} />
            </dl>
            <ul className="list-disc space-y-1 pl-5 text-sm">
                {tokenRules(token).map((rule) => (
                    <li key={rule}>{rule}</li>
                ))}
            </ul>
        </div>
    );
};
