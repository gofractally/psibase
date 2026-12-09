// THE ONE SWITCH between the page's two ways of doing what moves an amount
// into or out of the person's balance.
//
// WHAT IT WATCHES: the browser host refuses a transaction that holds
// another app's action, because it cannot yet ask the person to confirm
// it: "this needs your confirmation, which this client cannot ask for
// yet" (packages/user/Supervisor/ui/src/supervisor.ts and
// src/host/consent.ts). The bridge's `send`, `take` and `take_back`, and
// the second transaction of `receive`, each hold the wallet's own action
// (the transfer into or out of the deposit), so from a page they are
// refused.
//
// TRUE (today): TWO STEPS. The wallet confirms what leaves and enters the
// balance on its own pages (`lib/wallet.ts`), and the bridge's plugin is
// asked only for what is the bridge's own (`open_deposits`,
// `send_from_deposit`, `refund`, `receive`).
//
// FALSE, WHEN THE HOST CAN ASK: one transaction each, as the terminal
// view does it (`send`, `take`, `take_back`). Nothing else in the page
// changes: set this to false and delete nothing.
export const WALLET_CONFIRMS_ON_ITS_OWN_PAGES = true;
