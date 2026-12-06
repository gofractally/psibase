# packages/deprecated

Apps that left the build with gofractally/psibase#2428, when the old `tokens`
service was removed and the one-transfer ledger took its name. Each directory
has a `DEPRECATED.md` that says what the app was and what replaced it.

Nothing under this directory is built, installed or tested: it is in no CMake
list, cargo workspace, yarn workspace, package set or package index. It is
kept as reference for the rework of each app on the current design pattern.
Nothing new is modelled on it or linked against it.
