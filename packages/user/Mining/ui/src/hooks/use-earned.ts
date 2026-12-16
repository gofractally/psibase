// What the account has earned and not claimed, as the plugin holds it, and the one press that claims it
// (lib/earned.ts). Nothing is computed here: the amount, and whether a claim is on its way, are the plugin's.
import { useCallback, useEffect, useState } from "react";

import { type Earned, claimedWords, followEarned } from "@/lib/earned";
import { type MiningPlugin, why } from "@/lib/plugin";

export const useEarned = (plugin: MiningPlugin, user: string | undefined) => {
    const [earned, setEarned] = useState<Earned | null>(null);
    /** What the last press of Claim came to, in words. */
    const [said, setSaid] = useState<{ ok: boolean; words: string } | null>(null);

    // Another account, or nobody: what was shown was the other account's.
    useEffect(() => {
        setEarned(null);
        setSaid(null);
        if (!user) return;
        return followEarned(plugin, setEarned);
    }, [plugin, user]);

    /** THE ONE PRESS: all of it, in one transaction. */
    const claim = useCallback(async () => {
        if (!earned) return;
        setSaid(null);
        try {
            const amount = BigInt(await plugin.call("claim", {}));
            setSaid({ ok: true, words: claimedWords(earned, amount) });
        } catch (error) {
            setSaid({ ok: false, words: why(error) });
        }
    }, [plugin, earned]);

    return { earned, said, claim };
};
