# TokenUsers: deprecated

What this is: the test package that created `alice` and `bob` and funded them from `faucet-tok` on the old ledger.

What replaced it: the package `TestUsers` (`packages/user/Tokens/src/TestUsers.json`): the same two accounts, funded on the new ledger.

Moved out of the build by gofractally/psibase#2428. Nothing here is built,
installed, tested or listed in a workspace, a package set or the package
index. It is kept as reference for the rework: nothing new is modelled on it
or linked against it.
