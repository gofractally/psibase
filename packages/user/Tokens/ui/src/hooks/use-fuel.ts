import { useQuery } from "@tanstack/react-query";

import QueryKey from "@/lib/query-keys";
import { type Fuel, zFuel } from "@/lib/schemas";
import { BILLING_SERVICE } from "@/lib/wallet";

import { callPluginFunction } from "@shared/lib/plugins";
import { type PluginCall } from "@shared/lib/plugins/lib/call-plugin-function";

// The billing service's own plugin says what the signed-in user has to
// spend on resources: its credit with the service, which the token service
// knows nothing of, and what waits in its fuel escrow
// (gofractally/psibase#2408). It answers nothing on a network that does not
// bill.
// (The plugin is asked for by the ACCOUNT that serves it, `vserver`;
// `virtual-server` is the name of its interface package, and no host: asked
// for by that name, the supervisor fetched a plugin from a site that does
// not exist and the whole wallet's plugin failed with it.)
const fuelOf: PluginCall<[], unknown> = {
    service: BILLING_SERVICE,
    intf: "billing",
    method: "fuel",
};

/**
 * The user's fuel as the billing service says it. Every transaction of
 * the account lowers its credit, whichever app sent it, and nothing tells
 * the wallet: it is read when a page opens, when the window is looked at
 * again, and whenever the wallet itself did something or saw something of
 * the account's change (`stamp`).
 *
 * A wallet that cannot be told (an older network; the plugin refusing)
 * shows what the token service holds, as before.
 */
export const useFuel = (user: string | null | undefined, stamp: unknown) =>
    useQuery<Fuel>({
        queryKey: [...QueryKey.fuel(user), stamp],
        enabled: !!user,
        staleTime: 0,
        retry: false,
        placeholderData: (previous) => previous,
        queryFn: async () => {
            try {
                return zFuel.parse(
                    (await callPluginFunction(fuelOf, [])) ?? null,
                );
            } catch (error) {
                console.warn("The billing service did not say the fuel:", error);
                return null;
            }
        },
    });
