import { Activity } from "@/components/activity";
import { BackupReminder } from "@/components/backup-reminder";
import { Overview } from "@/components/overview";

import { useIsDesktop } from "@/hooks/use-is-desktop";

/**
 * The wallet's first screen. On a phone the balance is at the top and the
 * activity under it; on a wide window the balance is already in the left
 * column, so this is the activity alone.
 */
export const Home = () => {
    const desktop = useIsDesktop();
    return (
        <div className="flex flex-1 flex-col">
            {!desktop && (
                <div className="border-b px-5 pb-7 pt-6">
                    <Overview />
                </div>
            )}
            <BackupReminder />
            <Activity />
        </div>
    );
};
