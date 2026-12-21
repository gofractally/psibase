import { ActivityFeed } from "@/components/activity-feed";
import { PageHeader } from "@/components/page-header";

export function HistoryPage() {
    return (
        <div className="space-y-6">
            <PageHeader title="Activity" />
            <ActivityFeed />
        </div>
    );
}
