import { useState } from "react";

import type { ChainSeen } from "@/lib/plugin";
import { SAME_NAME, chainNameWords, providerWords, shortId } from "@/lib/words";

/**
 * A CHAIN, AS IT IS SHOWN EVERYWHERE ON THE PAGE (the rule is
 * `ChainSeen`'s, in the plugin's interface): two things side by side,
 * neither judged against the other.
 *
 * 1. The name the other chain has proven, and when: "calls itself <name>,
 *    as of <date>"; with none, "name not proven yet".
 * 2. The provider the person entered for it: the host their device
 *    actually reaches; with none, "no provider entered".
 *
 * WHERE ANOTHER CHAIN HERE USES THE SAME NAME the name is never left to
 * stand alone: a short chain id is shown with it, and one plain line says
 * so. What the relay app could not say is shown small beside it. The full
 * chain id is never the label: it is behind "details".
 */
export const ChainName = ({ chain, seen }: { chain: string; seen?: ChainSeen }) => {
    const [open, setOpen] = useState(false);
    const name = seen?.name ?? "";
    const provider = seen?.provider ?? "";
    const attested = (
        <span data-testid="chain-attested" className={name ? "font-medium" : "text-muted-foreground"}>
            {chainNameWords(name, seen?.name_time)}
        </span>
    );
    const reached = (
        <span data-testid="chain-provider" className={provider ? "font-medium" : "text-muted-foreground"}>
            {providerWords(provider)}
        </span>
    );
    const dot = <span aria-hidden="true" className="text-muted-foreground">·</span>;
    return (
        <span className="inline-flex flex-wrap items-baseline gap-x-2 gap-y-0.5" data-testid="chain-name" data-chain={chain}>
            {seen?.same_name && name ? (
                // The same name as another chain here: the provider and a
                // short id FIRST, the name after them (the terminal view's order).
                <>
                    {reached}
                    {dot}
                    <span className="font-mono text-xs" data-testid="chain-short-id">id {shortId(chain)}</span>
                    {dot}
                    {attested}
                </>
            ) : (
                <>
                    {attested}
                    {dot}
                    {reached}
                </>
            )}
            <button
                type="button"
                className="text-muted-foreground text-xs underline underline-offset-2"
                aria-expanded={open}
                data-testid="chain-details"
                onClick={() => setOpen((was) => !was)}
            >
                details
            </button>
            {seen?.same_name && name && (
                <span className="w-full text-xs" data-testid="chain-same-name">{SAME_NAME}</span>
            )}
            {seen?.problem && (
                <span className="text-muted-foreground w-full text-xs" data-testid="chain-problem">{seen.problem}</span>
            )}
            {open && (
                <span className="text-muted-foreground w-full break-all font-mono text-xs" data-testid="chain-id">
                    chain id {chain}
                </span>
            )}
        </span>
    );
};
