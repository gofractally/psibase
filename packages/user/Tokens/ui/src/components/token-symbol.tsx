import type { TokenInfo } from "@/lib/schemas";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { z } from "zod";

import { BuySymbol } from "@/components/buy-symbol";

import QueryKey from "@/lib/query-keys";

import {
    callPluginFunction,
    symbol,
    usePluginFunctionMutation,
} from "@shared/lib/plugins";
import { type PluginCall } from "@shared/lib/plugins/lib/call-plugin-function";
import { Button } from "@shared/shadcn/ui/button";
import { Label } from "@shared/shadcn/ui/label";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@shared/shadcn/ui/select";

// The symbol service's plugin hands the symbol's NFT over through the NFT
// app's plugin, which asks the user whether it may. Only the app the user
// is in, or an app it names, may put such a question to the user: this
// app names the symbol service, which it sends the user to for nothing
// else. Said once; it is kept until taken back.
const setAllowedCallers: PluginCall<[callers: string[]], void> = {
    service: "perms",
    intf: "api",
    method: "setAllowedCallers",
};
const letSymbolAsk = () => callPluginFunction(setAllowedCallers, [["symbol"]]);

/**
 * The symbol a token is known by, for the token's owner: shown, put on,
 * or taken off.
 *
 * Symbols belong to the symbol service, which sells them; this only puts
 * one the owner already holds on the token, through that service's own
 * plugin. The token service is told by the symbol service and reports the
 * change to everybody, so every open wallet follows it.
 */
export const TokenSymbol = ({
    token,
    user,
    onDone,
}: {
    token: TokenInfo;
    user: string;
    onDone: () => void;
}) => {
    const queryClient = useQueryClient();
    const [chosen, setChosen] = useState("");
    const free = useQuery({
        queryKey: QueryKey.freeSymbols(user),
        enabled: token.symbol === "",
        queryFn: async () =>
            z
                .array(z.string())
                .parse(
                    await callPluginFunction(symbol.api.freeSymbols, [user]),
                ),
    });
    const done = () => {
        void queryClient.invalidateQueries({
            queryKey: QueryKey.freeSymbols(user),
        });
        onDone();
    };
    const assign = usePluginFunctionMutation(symbol.api.assign, {
        toast: {
            loading: "Putting the symbol on",
            success: "The token has its symbol",
            error: "Could not put the symbol on",
        },
        onSuccess: done,
    });
    const unassign = usePluginFunctionMutation(symbol.api.unassign, {
        toast: {
            loading: "Taking the symbol off",
            success: "The symbol is off the token; you hold it again",
            error: "Could not take the symbol off",
        },
        onSuccess: done,
    });

    if (token.symbol !== "") {
        return (
            <div className="space-y-2" data-testid="token-symbol">
                <Label>Symbol</Label>
                <div className="flex flex-wrap items-center gap-2">
                    <span className="font-mono text-lg">
                        {token.symbol.toUpperCase()}
                    </span>
                    <Button
                        variant="ghost"
                        disabled={unassign.isPending}
                        onClick={async () => {
                            await letSymbolAsk();
                            unassign.mutate([token.id]);
                        }}
                    >
                        Take it off
                    </Button>
                </div>
                <p className="text-muted-foreground text-sm">
                    Everyone sees this token by this symbol. Taken off, the
                    token is known by its number again, and you hold the
                    symbol to put on another.
                </p>
            </div>
        );
    }

    // By name: the list comes in the order of the service's table.
    const symbols = [...(free.data ?? [])].sort((a, b) => a.localeCompare(b));
    const picked = symbols.includes(chosen) ? chosen : (symbols[0] ?? "");
    return (
        <div className="space-y-2" data-testid="token-symbol">
            <Label htmlFor={`symbol-${token.id}`}>Symbol</Label>
            {symbols.length === 0 ? (
                <p className="text-muted-foreground text-sm">
                    {free.isPending
                        ? "Looking for the symbols you hold."
                        : free.isError
                          ? "The symbols you hold could not be read."
                          : `This token is known as Token #${token.id} until it has a symbol.`}
                </p>
            ) : (
                <>
                    <div className="flex flex-wrap items-center gap-2">
                        <Select value={picked} onValueChange={setChosen}>
                            <SelectTrigger
                                id={`symbol-${token.id}`}
                                className="w-40"
                            >
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {symbols.map((name) => (
                                    <SelectItem key={name} value={name}>
                                        {name.toUpperCase()}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                        <Button
                            variant="outline"
                            disabled={assign.isPending}
                            onClick={async () => {
                                await letSymbolAsk();
                                assign.mutate([token.id, picked]);
                            }}
                        >
                            Put on this token
                        </Button>
                    </div>
                    <p className="text-muted-foreground text-sm">
                        Everyone will see this token by the symbol instead of
                        Token #{token.id}. You can take it off again.
                    </p>
                </>
            )}
            <BuySymbol token={token} onDone={done} />
        </div>
    );
};
