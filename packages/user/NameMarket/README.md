# NameMarket

A voucher reserves an unused account, not ownership of an active one. Buying registers the account immediately with AuthDelegate pointing at `namemarket`. Transfer or gift the voucher through Nft before claiming. Claiming burns it and delegates the account to the claimant. **Burning it outside a claim permanently retires the name**: the account stays registered with `auth-none`.

The `namemarket:plugin/user` calls compose one transaction each:

- `buy(name, max-cost)` sets aside the exact price if paid, buys the voucher and debits it to the buyer.
- `claim(nft-id)` credits the voucher to `namemarket` and claims it.
- `buy-and-activate(name, max-cost)` queues both sequences together. The returned ID has already been burned.

`max-cost` is a decimal amount in the billing token. The plugin uses explicit NFT credit and debit regardless of auto-debit settings. If the quote changes or the chosen ID is taken, retry with a fresh quote; the whole transaction rolls back.

The GraphQL `quote(name: ...)` returns availability, raw units as a decimal string, token ID and precision. Use Nft's authenticated `nfts(issuer: "namemarket", user: ...)` and resolve IDs with `voucher(nftId: ...)`, or look up a spelling with `voucherByName(name: ...)`.

Each primary name length from 1 through 24 has its own DiffAdjust market. Lengths 1–7 start at 1000 raw units with a floor of 100. Longer names start free and require no billing token. Every purchase increments its length's activity, including free purchases. Registrations through other services are unaffected and don't count toward these markets. Only `namemarket` can configure, enable or disable a market. Disabling sales does not prevent redemption.
