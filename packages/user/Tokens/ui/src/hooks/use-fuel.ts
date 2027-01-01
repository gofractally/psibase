import { type Fuel } from "@/lib/schemas";

// WHAT AN ACCOUNT HAS TO SPEND ON RESOURCES is the billing service's to
// say (its credit there, which the token service knows nothing of). The
// wallet's page asks no other app's plugin: a page reaches its own app's
// plugin and no other, and the legacy path that asked the billing
// service's plugin gave the page a supervisor of its own, which has no
// session under the dock. So the page is told nothing here, and the fuel
// row shows what the token service holds (the escrow), with the plugin's
// own sentence that the credit is not in it. When the billing service
// has a client plugin the WALLET'S plugin can ask, this is where its
// answer comes in, and with it WHO SAID IT (`service`): the account the
// chain names as the one that bills, which whoever asks has to know to
// ask it. The page names no account itself.

/**
 * The user's fuel as the billing service says it, and the account of that
 * service: neither is asked (see above).
 */
export const useFuel = (
    _user: string | null | undefined,
): { data: Fuel | undefined; service: string | undefined } => ({
    data: undefined,
    service: undefined,
});
