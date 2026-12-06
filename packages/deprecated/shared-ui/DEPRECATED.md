# shared-ui: deprecated

What this is: the parts of `packages/shared-ui` that only the deprecated apps used (old-ledger hooks and plugin entries, the name-market and fractal pieces).

What replaced it: nothing; staying apps use what is left in `packages/shared-ui`.

Moved out of the build by gofractally/psibase#2428. Nothing here is built,
installed, tested or listed in a workspace, a package set or the package
index. It is kept as reference for the rework: nothing new is modelled on it
or linked against it.
