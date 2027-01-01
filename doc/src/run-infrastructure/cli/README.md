# Psinode and Psibase

psidk comes with two executables for working with chains:

- [psinode](psinode.md) runs a chain. It can optionally be a producer or a non-producer node on a chain. It also optionally hosts an http interface which provides RPC services, GraphQL services, and hosts web UIs. On-chain services define most of the http interface.
- [psibase](psibase.md) is a command-line client for interacting with the chain. It connects to the http interface on a running node.

## Names of the programs

The node and the tester each exist in two languages, and a program's name says which:

- `psinoder` and `psitestr` are written in Rust.
- `psinodec` and `psitestc` are written in C++. They are built only with `-DPSIBASE_BUILD_CPP_NODE=ON`.
- `psinode` and `psitest` are links to an installation's default: the Rust program, unless the build chose the other (`-DPSIBASE_DEFAULT_NODE=cpp`, `-DPSIBASE_TESTER=cpp`).

These pages say `psinode` for the node, whichever program it is. The tools installed beside the Rust node carry its name: `psinoder-create-snapshot`, `psinoder-load-snapshot`, `psinoder-truncate-block-log`, `psinoder-verify-store` and `psinoder-delta-sync`.
