import type { Granted } from "@/lib/plugin";

import { dayOf } from "@/lib/words";
import { Button } from "@shared/shadcn/ui/button";
import { DialogHeader, DialogTitle } from "@shared/shadcn/ui/dialog";

/** The apps that may ask which account a name stands for (the watch of `permissions`). */
export const Apps = ({
    apps,
    onTakeBack,
}: {
    apps: Granted[];
    onTakeBack: (app: string) => void;
}) => (
    <div className="space-y-4 text-sm" data-testid="apps">
        <DialogHeader>
            <DialogTitle>Apps that may look up names in your contacts</DialogTitle>
        </DialogHeader>
        <ul className="space-y-2">
            {apps.map((granted) => (
                <li key={granted.app} className="flex items-center gap-4" data-testid="app-row" data-app={granted.app}>
                    <span className="font-medium">{granted.app}</span>
                    <span className="text-muted-foreground">since {dayOf(granted.since)}</span>
                    <Button type="button" size="sm" variant="outline" className="ml-auto" onClick={() => onTakeBack(granted.app)}>
                        Take it back
                    </Button>
                </li>
            ))}
        </ul>
        <p className="text-muted-foreground">An app that is not here is asked about the first time it wants to.</p>
    </div>
);
