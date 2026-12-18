import QueryKey from "@/lib/query-keys";

import { queryClient } from "@shared/lib/query-client";

// What this app reads again after its own commands on proposals
// (gofractally/psibase#2583). The shared query client reads nothing again
// by itself: not on a return to the tab, not because a page mounted. So a
// command says what it changed, here. Nothing tells this app of another
// account's answer to a proposal: that needs an event from the service
// that stages transactions.

/** A proposal was made, answered or removed: the list, each proposal's page, its history. */
export const proposalsChanged = () => {
    void queryClient.invalidateQueries({
        queryKey: QueryKey.stagedTransactions(),
    });
    void queryClient.invalidateQueries({ queryKey: ["transactionHistory"] });
};

/**
 * A proposal may have run (it was executed, or it was accepted and runs by
 * itself when enough have accepted): what it changed can be anything this
 * app shows, so all of it is read again, what is shown now and the rest
 * when a page next shows it.
 */
export const proposalMayHaveRun = () => {
    void queryClient.invalidateQueries();
};
