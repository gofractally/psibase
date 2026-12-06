# Tokens: deprecated

What this is: the old token ledger (service `tokens`, query service `r-tokens`, plugin `tokens:plugin`, its transfer-confirmation page and tests).

What replaced it: the one-transfer ledger in `packages/user/Tokens` (it was built as `Tokens2` and took the name). The shared types (`Quantity`, `Decimal`, `Precision`, `TID`) live in `psibase::services::token_types` and `<services/user/tokenTypes.hpp>`. The Rust wrapper of the old service (`psibase::services::tokens` as it was) is in `rust-wrapper/`.

Moved out of the build by gofractally/psibase#2428. Nothing here is built,
installed, tested or listed in a workspace, a package set or the package
index. It is kept as reference for the rework: nothing new is modelled on it
or linked against it.
