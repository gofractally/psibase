# The resource service's client plugin

`vserver`'s `/client-plugin.wasm`: the client side of the network's resource
service for a client that runs client plugins (`clpsi` today). See
`doc/src/specifications/app-architecture/client-plugins.md`, "Fuel".

| Method | For | What it does |
|---|---|---|
| `fuel() -> Fuel` | the app's own view, the landing page | the signed-in user's fuel: whether the network bills, the billing token, the balance, the capacity, the auto-fill threshold (percent; 0: off) |
| `top_up(tx: u64) -> String` | the client's broker only, before a transaction is signed | if billing is on, auto-fill is on and the fuel is below `capacity * threshold / 100`: has the wallet's plugin add a transfer of what is missing (no more than the user has) into the user's fuel (`tokens2.refuel`), and adds this service's `refresh_res`. Answers what was added in words; empty: nothing |

The rules are the legacy plugin's (`../plugin`: `auto_fill_gas_tank`,
`refill_to_capacity`). The billing configuration is read once in five
minutes and the user's resources at most once in ten seconds (and again
after a refill), so a transaction does not cost two queries.

It is a plain wasm module for `wasm32-unknown-unknown` (imports only
`psi.*`), and a cargo workspace of its own: `packages/system`'s workspace is
what CMake builds the system packages from.

```sh
cargo build --release --target wasm32-unknown-unknown     # here; or rust/clpsi/dev-build.sh
cargo test --target "$(rustc -vV | sed -n 's/host: //p')"   # native (packages/ builds for wasm by default): the refill rule, reading an amount
clpsi --dev vserver=<dir with client-plugin.wasm> call vserver fuel
```

Not built: a view; buying fuel or changing the buffer from here (the web
app's pages do that); serving this file from the `VirtualServer` package.
