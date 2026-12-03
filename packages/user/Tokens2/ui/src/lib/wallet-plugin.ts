// The page's one connection to the wallet's client plugin.
//
// The legacy supervisor is asked for FIRST (the import below does it): the
// page's writes still go through the legacy plugin, and a page that has
// the supervisor's frame shares it with `clientPlugin()`: one frame.
import type { Events, Methods, WalletPlugin } from "./plugin";

import { clientPlugin } from "@psibase/common-lib";

import "@shared/lib/supervisor";

let made: WalletPlugin | undefined;

/** Made when first asked for. */
export const walletPlugin = (): WalletPlugin =>
    (made ??= clientPlugin<Methods, Events>());
