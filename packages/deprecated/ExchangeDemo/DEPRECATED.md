# ExchangeDemo: deprecated

What this is: the demo harness of the exchange that predates the new ledger (the former top-level `demo/` directory: the legacy package overlay, the native-wallet publisher, the bridge demo's driver and their recorded evidence).

What replaced it: nothing in the tree. The `Exchange` package whose own tests and demo took its place was a prototype and has been removed with them; the scripts here that name its files no longer find them.

Moved out of the build by gofractally/psibase#2428. Nothing here is built,
installed, tested or listed in a workspace, a package set or the package
index. It is kept as reference for the rework: nothing new is modelled on it
or linked against it.
