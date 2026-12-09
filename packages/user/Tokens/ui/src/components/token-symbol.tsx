import type { TokenInfo } from "@/lib/schemas";

import { Info } from "@/components/info";

import { appLink } from "@/lib/host";

import { Label } from "@shared/shadcn/ui/label";

/**
 * The symbol a token is known by, for the token's issuer: shown here, and
 * bought, put on and taken off IN THE SYMBOL APP, which owns symbols and
 * sells them. The wallet's page links there (a plain link: followed by
 * the browser on the wallet's own host, handed to the dock under it) and
 * does nothing of the symbol service's itself.
 */
export const TokenSymbol = ({ token }: { token: TokenInfo }) => (
    <div className="space-y-2" data-testid="token-symbol">
        <Label className="flex items-center gap-1">
            Symbol
            <Info about="About symbols">
                A symbol is a short name, like PSI, registered on this network
                for one token. Everyone then sees the token by its symbol.
                Without one, a token is shown as its issuer and the name the
                issuer gave it, like <b>{token.issuerName || `${token.issuer}.GOLD`}</b>.
            </Info>
        </Label>
        {token.symbol !== "" ? (
            <p className="text-sm">
                <span className="font-mono text-lg" data-testid="token-symbol-name">
                    {token.symbol.toUpperCase()}
                </span>
            </p>
        ) : (
            <p className="text-muted-foreground text-sm" data-testid="token-symbol-none">
                This token has no symbol. It is shown as{" "}
                <b>{token.issuerName}</b>.
            </p>
        )}
        <p className="text-sm">
            <a
                href={appLink("symbol", `/?token=${token.id}`)}
                className="underline underline-offset-2"
                data-testid="token-symbol-link"
            >
                {token.symbol !== ""
                    ? "Change it in the Symbol app"
                    : "Get a symbol in the Symbol app"}
            </a>
        </p>
    </div>
);
