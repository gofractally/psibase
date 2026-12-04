import { useState } from "react";

import { proxyUrl } from "@psibase/common-lib";

import { brandingNotAsked, useBranding } from "@shared/hooks/use-branding";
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
    const logoSrc = enableBranding && (!quiet || isSuccess) && !(isSuccess && brandingNotAsked())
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
