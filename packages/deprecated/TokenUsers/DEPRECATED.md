# TokenUsers: deprecated

What this is: the test package that created `alice` and `bob` and funded them from `faucet-tok` on the old ledger.

What replaced it: the package `TestUsers` (`packages/user/Tokens/src/TestUsers.json`), which creates the same two accounts, and the node tests' `fund_test_users` (`programs/psinode/tests/psinode.py`), which gives them a token on the new ledger after the boot. (A package's postinstall can act only as the package's own accounts, which stay under the installer's authority; the old package acted as its faucet service.)

Moved out of the build by gofractally/psibase#2428. Nothing here is built,
installed, tested or listed in a workspace, a package set or the package
index. It is kept as reference for the rework: nothing new is modelled on it
or linked against it.
