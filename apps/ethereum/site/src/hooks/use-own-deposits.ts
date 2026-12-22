// THE DEPOSITS THE PERSON BRINGS OVER THEMSELVES, as a screen holds them:
// the plugin's live answers (the list; the beacon nodes, for the one thing
// a screen says of them: that a host is not allowed) and the three presses
// (read, bring it over, take off the list), each an intent of the
// plugin's.
//
// NOTHING HERE READS BECAUSE TIME PASSED. `arrive` is what a screen calls
// when the person opens it or comes back to it: a read is asked for then,
// if a deposit is on its way (once the list is known: the read is still
// that arrival's, asked once). `read` is the press "Read again".
import { useCallback, useEffect, useRef, useState } from "react";

import { beaconsQuery } from "@/generated/beacons.pql";
import { type MovesData, movesQuery } from "@/generated/moves.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import { useSession } from "@/hooks/use-session";
import { depositBring, depositForget, depositRead, refusalOf } from "@/lib/plugin";
import { moveOver } from "@/lib/words";

const NO_VARIABLES = {};

export type Moves = NonNullable<MovesData["moves"]>;
export type Move = Moves["deposits"][number];

export type OwnDeposits = {
    /** The list as the plugin says it; undefined: not said yet, or there is none (nobody signed in, no bridge). */
    moves: Moves | undefined;
    /** The beacon nodes, for what is not allowed among them. */
    beacons: readonly { host: string; allowed: boolean | null }[];
    /** Why the list could not be had, and the press that opens its query anew. */
    error: string | undefined;
    retry: () => void;
    /** Why the plugin did not do what was pressed, in its words. */
    refusal: string | undefined;
    /** The person opened the screen, or came back to it. */
    arrive: () => void;
    read: () => void;
    bring: (hash: string) => void;
    forget: (hash: string) => void;
};

export const useOwnDeposits = (): OwnDeposits => {
    const { plugin, account } = useSession();
    const shown = useLiveQuery(plugin, "moves", movesQuery, account ? NO_VARIABLES : undefined, account ?? null);
    const nodes = useLiveQuery(plugin, "beacons", beaconsQuery, account ? NO_VARIABLES : undefined, account ?? null);
    const [refusal, setRefusal] = useState<string>();
    const moves = shown.data?.moves ?? undefined;
    const known = shown.data !== undefined;
    // (As the last answer says them: an arrival asks by what is on the list then.)
    const now = useRef({ known, onWay: false });
    now.current = { known, onWay: !!moves?.deposits.some((move) => !moveOver(move.state)) };
    const owed = useRef(false);

    const done = useCallback((call: Promise<unknown>) => {
        setRefusal(undefined);
        call.catch((error) => setRefusal(refusalOf(error)));
    }, []);
    const read = useCallback(() => {
        if (account) done(depositRead(plugin, account));
    }, [plugin, account, done]);
    const arrive = useCallback(() => {
        if (!account) return;
        if (!now.current.known) owed.current = true;
        else if (now.current.onWay) read();
    }, [account, read]);
    // The list was not known when the person arrived: the read that arrival is owed is asked for now, once.
    useEffect(() => {
        if (!known || !owed.current) return;
        owed.current = false;
        if (now.current.onWay) read();
    }, [known, read]);
    const bring = useCallback(
        (hash: string) => {
            if (account) done(depositBring(plugin, account, hash));
        },
        [plugin, account, done],
    );
    const forget = useCallback(
        (hash: string) => {
            if (account) done(depositForget(plugin, account, hash));
        },
        [plugin, account, done],
    );
    return { moves, beacons: nodes.data?.beacons?.servers ?? [], error: shown.error, retry: shown.retry, refusal, arrive, read, bring, forget };
};
