import { ExternalLink } from "lucide-react";

import { type Asked, CONTINUE, PUBLISH, PUBLISHING, type SiteNote, notAnswered, siteLine, siteOf, siteState } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";

/**
 * "This folder keeps the files of your website": shown in `site` and in
 * every folder inside it (`Opened.site`). Its first line says where the
 * files are KEPT. The line under it says what `<account>.<network>` SHOWS
 * now, which is what the account PUBLISHED and is read apart from the
 * path: `kept` is the id of the folder at `site`, `shown` the id of the
 * folder the address shows (empty: none). Three states (../../MOCK.md,
 * "The banner's three states"): nothing is published; published, and the
 * same as kept; kept differs from what is published.
 *
 * The account's owner gets ONE button, Publish, wherever the address does
 * not show what is kept. It calls `onPublish` and nothing else does: this
 * component publishes by no other way, and it is drawn from what it is
 * given alone. The link to the address is drawn only where the address
 * shows pages.
 */
export const SiteBanner = ({
    account,
    mine,
    location,
    kept,
    shown,
    publishing = false,
    note = null,
    onPublish,
    onContinue,
}: {
    account: string;
    mine: boolean;
    location: { protocol: string; host: string };
    /** `Opened.site_kept`. */
    kept: string;
    /** `Opened.site_shown`. */
    shown: string;
    /** The one publish is under way: the button cannot be pressed again. */
    publishing?: boolean;
    note?: SiteNote | null;
    onPublish?: () => void;
    /** The one button beside another app's question: the library goes to that app's page. */
    onContinue?: (asked: Asked) => void;
}) => {
    const site = siteOf(account, location);
    const state = siteState(kept, shown);
    // (Nothing to publish where no folder was read at `site`.)
    const offered = mine && kept !== "" && state !== "same";
    const asked = note?.asked;
    return (
        <div
            data-testid="site-banner"
            data-state={state}
            className="border-b bg-emerald-500/10 px-4 py-3 text-sm"
        >
            <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
                <div className="min-w-0">
                    <p className="flex items-center gap-2 font-medium">
                        <span
                            aria-hidden
                            className={cn(
                                "size-2 rounded-full",
                                state === "same" ? "bg-emerald-500" : "border border-emerald-600",
                            )}
                        />
                        This folder keeps the files of{" "}
                        {mine ? "your" : `${account}'s`} website.
                    </p>
                    <p className="text-muted-foreground mt-1 text-xs" data-testid="site-shown">
                        {siteLine(state, site.name, mine)}
                    </p>
                    {state !== "none" && (
                        <a
                            href={site.url}
                            target="_blank"
                            rel="noreferrer"
                            data-testid="open-site"
                            className="text-primary mt-1 inline-flex items-center gap-1 text-xs underline-offset-4 hover:underline"
                        >
                            Open {site.name}
                            <ExternalLink className="size-3.5" aria-hidden />
                        </a>
                    )}
                </div>
                {offered && (
                    <Button size="sm" data-testid="publish-site" disabled={publishing} onClick={onPublish}>
                        {publishing ? PUBLISHING : PUBLISH}
                    </Button>
                )}
            </div>
            {note && !asked && (
                <p role="alert" className="text-destructive mt-2 text-xs" data-testid="publish-refused">
                    {note.text}
                </p>
            )}
            {asked && (
                <p role="status" className="mt-2 flex flex-wrap items-center gap-2 text-xs" data-testid="publish-asked">
                    <span>{asked.hop ? asked.sentence : notAnswered(asked.sentence)}</span>
                    {asked.hop && (
                        <Button
                            size="sm"
                            variant="outline"
                            data-testid="publish-continue"
                            onClick={() => onContinue?.(asked)}
                        >
                            {CONTINUE}
                        </Button>
                    )}
                </p>
            )}
        </div>
    );
};
