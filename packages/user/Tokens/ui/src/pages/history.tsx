import { ActivityList } from "@/components/activity-list";
import {
    AwaitingAcceptance,
    WaitingForYou,
} from "@/components/pending-transfers";
import { Panel } from "@/components/screen";

import { useWallet } from "@/hooks/use-wallet";

/**
 * Everything that happened, across every token, newest first: for people
 * who want the whole feed. What still needs a decision is pinned above it.
 */
export const History = () => {
    const { user, wallet } = useWallet();
    return (
        <div className="flex flex-1 flex-col">
            <div className="px-5 pb-3.5 pt-1.5 lg:px-7 lg:pt-6">
                <h1 className="text-3xl font-bold tracking-tight">Activity</h1>
                <div className="text-muted-foreground text-[13px]">
                    Every token, newest first
                </div>
            </div>
            <WaitingForYou wallet={wallet} user={user} />
            <AwaitingAcceptance wallet={wallet} user={user} />
            <Panel>
                <ActivityList user={user} wallet={wallet} tokenId={0} />
            </Panel>
        </div>
    );
};
