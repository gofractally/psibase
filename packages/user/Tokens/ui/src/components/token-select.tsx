import type { Balance, Wallet } from "@/lib/schemas";

import { formatAmount } from "@/lib/decimal";
import { listedBalances, tokenName, tokenOf } from "@/lib/wallet";

import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@shared/shadcn/ui/select";

import { TokenIcon } from "./token-icon";

interface Props {
    id?: string;
    wallet: Wallet;
    /** The tokens to choose among; the user's listed tokens if not given. */
    balances?: Balance[];
    value: number | undefined;
    onChange: (tokenId: number | undefined) => void;
    /** A first choice that stands for no token ("All tokens"). */
    noneLabel?: string;
    placeholder?: string;
}

const NONE = "none";

/** Chooses among the tokens the user holds. */
export const TokenSelect = ({
    id,
    wallet,
    balances = listedBalances(wallet),
    value,
    onChange,
    noneLabel,
    placeholder = "Choose a token",
}: Props) => (
    <Select
        value={value === undefined ? (noneLabel ? NONE : "") : String(value)}
        onValueChange={(v) => {
            // (The select reports "" when its value is none of its items,
            // e.g. a token chosen elsewhere that is not listed here, one
            // whose balances its issuer keeps: that is not a choice.)
            if (v === "") return;
            onChange(v === NONE ? undefined : Number(v));
        }}
    >
        <SelectTrigger id={id} className="w-full">
            <SelectValue placeholder={placeholder} />
        </SelectTrigger>
        <SelectContent>
            {noneLabel && <SelectItem value={NONE}>{noneLabel}</SelectItem>}
            {balances.map((b) => (
                <SelectItem key={b.tokenId} value={String(b.tokenId)}>
                    <span className="flex items-center gap-2">
                        <TokenIcon
                            tokenId={b.tokenId}
                            icon={tokenOf(wallet, b.tokenId)?.icon}
                            accepted={b.accepted}
                            className="size-5 text-[9px]"
                        />
                        {tokenName(b.tokenId)}
                        <span className="text-muted-foreground">
                            {formatAmount(b.amount)}
                        </span>
                    </span>
                </SelectItem>
            ))}
        </SelectContent>
    </Select>
);
