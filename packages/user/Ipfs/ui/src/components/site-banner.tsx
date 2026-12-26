import { ExternalLink } from "lucide-react";

import { siteOf } from "@/lib/words";

/**
 * "This folder keeps the files of your website": shown in `site` and in
 * every folder inside it (`Opened.site`), with the link to
 * `<account>.<network>`, where the folder is shown once it is published.
 * Its owner is told how to publish it. The page does not read what is
 * published: it says where the site is kept, never that it is shown.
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
                    This folder keeps the files of{" "}
                    {mine ? "your" : `${account}'s`} website.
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
                    It is shown at {site.name} once it is published. To
                    publish it, run psibase files upload --to site or psibase
                    files deploy. The address opens the folder&apos;s
                    index.html.
                </p>
            )}
        </div>
    );
};
