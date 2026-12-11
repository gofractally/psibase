import { useEffect, useState } from "react";

import { proxyUrl } from "@psibase/common-lib";

import { brandingNotAsked, useBranding } from "@shared/hooks/use-branding";
import { logoPath } from "@shared/lib/pictures";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

interface Props extends React.ComponentProps<"div"> {
    producerName?: string;
    enableBranding?: boolean;
    /** Content hash of the logo; changing it reloads the image */
    logoHash?: string;
    /**
     * For a page whose visitor may have no chain account (the node's admin
     * pages): the network's name is asked for once, and if it cannot be
     * had this is shown in its place, with no logo. The logo is not asked
     * for before the name has come.
     */
    fallbackName?: string;
}

/** Whether the logo's file is asked for, by what branding said of it (lib/pictures.ts): not before it has answered, and not when it has none. */
export const logoIsAskedFor = (said: string | undefined): boolean =>
    said !== "pending" && said !== "";

/** Intentionally crude placeholder — encourages networks to upload their own logo. */
const PlaceholderNetworkIcon = () => (
    <span
        aria-hidden
        className="flex size-4 items-center justify-center border border-current font-mono text-[11px] font-bold leading-none"
    >
        ?
    </span>
);

export const NetworkLogo = ({
    producerName,
    enableBranding = true,
    logoHash,
    fallbackName,
    ...props
}: Props) => {
    const quiet = fallbackName !== undefined;
    const {
        data: asked,
        isLoading,
        isSuccess,
    } = useBranding({
        enabled: enableBranding,
        ...(quiet ? { retry: false, refetchOnWindowFocus: false } : {}),
    });
    const branding =
        asked ?? (enableBranding && !isLoading ? fallbackName : undefined);
    const [failedSrc, setFailedSrc] = useState<string>();

    // (Where branding was not asked for the name, no chain account being entered, its logo is not asked for either.)
    const asksLogo = enableBranding && (!quiet || isSuccess) && !(isSuccess && brandingNotAsked());
    // Whether the network HAS a logo is asked as data first (lib/pictures.ts):
    // most have none, and asking for a logo that is not there was an error
    // in the console of every page, on every load. "pending": not answered
    // yet; "": none, nothing is asked for; undefined: a branding service
    // that does not say, which is asked for the logo itself, as before.
    const [said, setSaid] = useState<string | undefined>("pending");
    useEffect(() => {
        if (!asksLogo) return;
        let cancelled = false;
        void logoPath(logoHash ?? "").then((path) => !cancelled && setSaid(path));
        return () => {
            cancelled = true;
        };
    }, [asksLogo, logoHash]);
    const logoSrc = asksLogo && logoIsAskedFor(said)
        ? proxyUrl(
              "branding",
              logoHash ? `/network_logo?v=${logoHash}` : "/network_logo",
          )
        : undefined;

    let networkName = branding;
    if (producerName && networkName) {
        networkName = `${producerName}@${networkName}`;
    } else if (producerName) {
        networkName = producerName;
    }

    return (
        <div
            role="button"
            className="hover:bg-sidebar-accent hover:text-sidebar-accent-foreground inline-flex w-fit cursor-pointer items-center gap-2 rounded-md p-2"
            {...props}
        >
            <div className="bg-sidebar-primary text-sidebar-primary-foreground flex aspect-square size-8 items-center justify-center overflow-hidden rounded-lg">
                {logoSrc && logoSrc !== failedSrc ? (
                    <img
                        src={logoSrc}
                        alt=""
                        className="size-full object-cover"
                        onError={() => setFailedSrc(logoSrc)}
                    />
                ) : (
                    <PlaceholderNetworkIcon />
                )}
            </div>
            <div className="grid flex-1 select-none text-left text-sm leading-tight">
                {isLoading ? (
                    <Skeleton className="h-4 w-[100px]" />
                ) : (
                    <span className="truncate font-semibold">
                        {networkName}
                    </span>
                )}
            </div>
        </div>
    );
};
