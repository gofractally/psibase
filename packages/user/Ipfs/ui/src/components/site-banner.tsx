import { ExternalLink } from "lucide-react";

import { siteOf } from "@/lib/words";

/**
 * "This folder is your website": shown in `site` and in every folder
 * inside it (`Opened.site`), with the link to `<account>.<network>`.
 */
export const SiteBanner = ({
    account,
    mine,
    location,
}: {
    account: string;
    mine: boolean;
    location: { protocol: string; host: string };
}) => {
    const site = siteOf(account, location);
    return (
        <div
            data-testid="site-banner"
            className="border-b bg-emerald-500/10 px-4 py-3 text-sm"
        >
            <p className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <span className="flex items-center gap-2 font-medium">
                    <span aria-hidden className="size-2 rounded-full bg-emerald-500" />
                    This folder is {mine ? "your" : `${account}'s`} website.
                </span>
                <a
                    href={site.url}
                    target="_blank"
                    rel="noreferrer"
                    data-testid="open-site"
                    className="text-primary inline-flex items-center gap-1 underline-offset-4 hover:underline"
                >
                    Open {site.name}
                    <ExternalLink className="size-3.5" aria-hidden />
                </a>
            </p>
            {mine && (
                <p className="text-muted-foreground mt-1 text-xs">
                    What you put here is your website as soon as it is uploaded.
                    Showing it at that address is not switched on yet on this
                    network.
                </p>
            )}
        </div>
    );
};
