import { addressHistoryQuery } from "@/generated/addressHistory.pql";
import { type AddressArg } from "@/lib/commands";

import { addressVariables } from "./use-address-state";
import { activityPageOfAnswer } from "./use-history";
import { useLiveQuery } from "./use-live-query";

// (The rows of one token that the user is a party of were read here, for
// the addresses page. They are the wallet's client plugin's answer now,
// in three groups: hooks/use-groups.ts.)

/**
 * The history of one address: the movements in and out of it, newest
 * first. For a payment that waits these are the event that sent it and,
 * once it ended, the one that ended it, each with its own memo. A live
 * query, open while the row's history is shown: the plugin answers it
 * again when a movement that names the user was taken.
 *
 * A PAGE CAN HOLD FEWER ROWS THAN WERE ASKED, OR NONE: the token service's
 * history takes no filter by address, so the plugin reads the user's
 * history of the token (its newest `first` entries, by the service's
 * index) and keeps the entries in or out of this address. `next` is not
 * empty where the token has older entries that were not read; the list
 * says so instead of saying that nothing ever moved.
 */
/** How many of the token's newest entries are read for one address's history: the most a page has. */
export const ADDRESS_HISTORY_READ = 100;

export const useAddressHistory = (
    user: string,
    tokenId: number,
    address: AddressArg,
    enabled: boolean,
) =>
    useLiveQuery(
        "addressHistory",
        addressHistoryQuery,
        enabled && user !== "" ? { ...addressVariables(tokenId, address), first: ADDRESS_HISTORY_READ } : undefined,
        user,
        (data, block) => (data.addressHistory ? activityPageOfAnswer(data.addressHistory, block) : undefined),
    );
