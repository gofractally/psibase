import dayjs from "dayjs";

import { useAddressHistory } from "@/hooks/use-addresses";
import { describeActivity, sameAccount } from "@/lib/activity";
import { type AddressArg } from "@/lib/commands";
import { formatAmount } from "@/lib/decimal";

import { Skeleton } from "@shared/shadcn/ui/skeleton";

/**
 * The history of one address. A payment that waited has two entries, each
 * with what was said by whoever made it: they are shown side by side.
 */
export const AddressHistory = ({
    user,
    tokenId,
    address,
}: {
    user: string;
    tokenId: number;
    address: AddressArg;
}) => {
    const history = useAddressHistory(user, tokenId, address, true);
    if (history.isError) {
        return (
            <p className="text-muted-foreground mt-2 text-xs">
                Its history could not be read.
            </p>
        );
    }
    if (history.data === undefined) return <Skeleton className="mt-2 h-10 w-full" />;
    // (The rows shown are those of this address among the token's newest
    // entries that were read: a page can hold fewer rows than it read, or
    // none while older entries exist. See useAddressHistory.)
    if (history.data.items.length === 0) {
        return (
            <p className="text-muted-foreground mt-2 text-xs">
                {history.data.next === ""
                    ? "Nothing has moved in or out of it yet."
                    : "Nothing has moved in or out of it among this token's latest movements."}
            </p>
        );
    }
    // (Whose it is by the accounts' numbers: lib/activity.)
    const who = (account: string) =>
        sameAccount(account, user) ? "You" : account;
    return (
        <ul className="mt-2 space-y-2" data-testid="address-history">
            {history.data.items.map((item) => (
                <li
                    key={item.cursor}
                    className="border-t pt-2 text-xs"
                    data-testid="address-history-entry"
                >
                    <div className="flex justify-between gap-3">
                        <span className="font-medium">
                            {describeActivity(item, user).title}
                        </span>
                        <span className="tabular-nums">
                            {formatAmount(item.amount)}
                        </span>
                    </div>
                    <div className="text-muted-foreground">
                        {item.by &&
                            `By ${sameAccount(item.by, user) ? "you" : item.by}`}
                        {item.by && item.time && " · "}
                        {item.time && dayjs(item.time).isValid()
                            ? dayjs(item.time).format("D MMM LT")
                            : ""}
                    </div>
                    {item.sentMemo !== "" ? (
                        // The entry that ended a payment that waited: what
                        // its sender said, beside what was said on ending it.
                        <div
                            className="mt-1 grid grid-cols-2 gap-2"
                            data-testid="both-memos"
                        >
                            <div
                                className="bg-muted rounded-xl px-2.5 py-1.5"
                                data-testid="sent-memo"
                            >
                                <div className="text-muted-foreground">
                                    {who(item.fromHolder)} said, sending it
                                </div>
                                “{item.sentMemo}”
                            </div>
                            <div
                                className="bg-muted rounded-xl px-2.5 py-1.5"
                                data-testid="ending-memo"
                            >
                                <div className="text-muted-foreground">
                                    {who(item.by)} said
                                </div>
                                {item.memo ? `“${item.memo}”` : "(nothing)"}
                            </div>
                        </div>
                    ) : (
                        item.memo !== "" && (
                            <div className="mt-1" data-testid="memo">
                                “{item.memo}”
                            </div>
                        )
                    )}
                </li>
            ))}
        </ul>
    );
};
