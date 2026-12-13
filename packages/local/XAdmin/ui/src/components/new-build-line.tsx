import { useSyncExternalStore } from "react";

import { newBuildLine } from "@/lib/new-build-page";

import { Button } from "@shared/shadcn/ui/button";

/** One line, when the node serves another build of these pages and the page was not reloaded by itself (src/lib/new-build.ts). */
export const NewBuildLine = () => {
    const shown = useSyncExternalStore(newBuildLine.subscribe, newBuildLine.shown);
    if (!shown) return null;
    return (
        <div
            className="bg-background fixed inset-x-0 top-0 z-[200] flex items-center justify-center gap-3 border-b px-4 py-2 text-sm"
            role="status"
            data-testid="new-build-line"
        >
            <span>This node&apos;s admin page was updated. Reload to use it.</span>
            <Button size="sm" variant="outline" onClick={newBuildLine.reload}>
                Reload
            </Button>
        </div>
    );
};
