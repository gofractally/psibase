import { useQuery } from "@tanstack/react-query";

import { hostOnlyPage } from "../lib/host-only";
import { supervisor } from "../lib/supervisor";

/**
 * Whether `app` is entered, on this browser, as the account this page's
 * app is entered as: `true`, `false`, or `undefined` while that is not
 * known or cannot be asked.
 *
 * For the token wallet's own page alone (the accounts plugin refuses any
 * other app). It asks about the one app named and nothing else.
 *
 * A page that uses only the host (../lib/host-only.ts) has nobody to ask
 * yet: the host does not answer this, and such a page does not load the
 * legacy supervisor for it. It then knows nothing, and says nothing.
 */
export const useEnteredAsMe = (
    user: string | null | undefined,
    app: string,
    enabled = true,
) =>
    useQuery({
        queryKey: ["enteredAsMe", user, app] as const,
        enabled: enabled && !!user && !hostOnlyPage(),
        // What it says is shown before money moves: asked each time.
        staleTime: 0,
        gcTime: 0,
        queryFn: async (): Promise<boolean> =>
            (await supervisor.functionCall({
                service: "host",
                plugin: "accounts",
                intf: "activeApp",
                method: "enteredAsMe",
                params: [app],
            })) === true,
    });
