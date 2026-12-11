// The wallet's coins as the browser opens them. Everything BDK is behind
// this one import, which the app makes only once it has an account's public
// keys: the library's script, and its WebAssembly module as a file of its
// own, fetched from this app's origin. Neither is part of the first load.
import wasmUrl from "@bitcoindevkit/bdk-wallet-web/bitcoindevkit_bg.wasm?url";

import type { Account, AccountType } from "./accounts";
import { instantiateBdk } from "./bdk";
import { Coins } from "./coins";
import type { Network } from "./networks";
import { browserStore } from "./store";

export const openCoins = async (
    network: Network,
    accounts: Record<AccountType, Account>,
): Promise<Coins> =>
    Coins.open({
        bdk: await instantiateBdk(() => fetch(wasmUrl)),
        network,
        accounts,
        store: browserStore(),
    });
