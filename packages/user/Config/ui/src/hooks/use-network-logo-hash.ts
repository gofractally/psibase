import { useQuery } from "@tanstack/react-query";

import QueryKey from "@/lib/query-keys";

import { askPicture } from "@shared/lib/pictures";

/**
 * The content id of the network's logo, or `null` if there is none. The
 * logo is a file of the `branding` account's own files in the file store
 * (gofractally/psibase#2524); the branding service says which it is
 * (`logoId`), asked through this page's own host.
 */
export const useNetworkLogoHash = () =>
    useQuery({
        queryKey: QueryKey.brandingFiles(),
        queryFn: async () =>
            (await askPicture("branding", "{ logoId }", "logoId")) || null,
    });
