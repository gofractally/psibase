import type { TokenInfo } from "@/lib/schemas";

import { formatAmount, fromUnits, toUnits } from "@/lib/decimal";
import { issuerRights, termsUrl } from "@/lib/issuer";

const Fact = ({ label, value }: { label: string; value: string }) => (
    <div className="flex justify-between gap-4 py-1.5 text-sm">
        <dt className="text-muted-foreground">{label}</dt>
        <dd className="text-right tabular-nums">{value}</dd>
    </div>
);

/** What is left of what was minted. */
const circulating = (token: TokenInfo) => {
    const issued = toUnits(token.issued, token.precision);
    const retired = toUnits(token.retired, token.precision);
    if (issued === null || retired === null || retired > issued) return null;
    return fromUnits(issued - retired, token.precision);
};

/**
 * A token's rules, as sentences: what holders can do, then each right its
 * issuer holds or gave up (`issuerRights`, the same words a user is shown
 * before accepting the token).
 */
export const tokenRules = (token: TokenInfo): string[] => [
    "Holders can send it to anyone who has accepted it; what is sent to anyone else waits for them.",
    ...issuerRights(token).map((right) => right.text),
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
                    label="Destroyed (burned, or taken by the issuer)"
                    value={formatAmount(token.retired)}
                />
                <Fact
                    label="Most that can ever be minted"
                    value={formatAmount(token.maxIssued)}
                />
                <Fact label="Decimal places" value={String(token.precision)} />
                <Fact label="Issuer" value={token.issuer} />
                {token.issuerName !== "" && (
                    <Fact label="Its issuer calls it" value={token.issuerName} />
                )}
                {token.symbol !== "" && (
                    <Fact
                        label="Registered name on this network"
                        value={token.symbol.toUpperCase()}
                    />
                )}
                <Fact label="Number" value={`#${token.id}`} />
            </dl>
            <a
                href={termsUrl(token.issuer, token)}
                target="_blank"
                rel="noopener noreferrer"
                className="block break-all text-sm underline underline-offset-2"
                data-testid="token-terms-link"
            >
                The issuer's terms for this token
            </a>
            <ul className="list-disc space-y-1 pl-5 text-sm">
                {tokenRules(token).map((rule) => (
                    <li key={rule}>{rule}</li>
                ))}
            </ul>
        </div>
    );
};
