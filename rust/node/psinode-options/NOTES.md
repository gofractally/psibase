# psinode-options: notes

What the psibase node reads before it starts: the command line (a port of
the part of `boost::program_options` that `psinode` uses), the option table
of `programs/psinode/main.cpp`, listen specs, the host configuration and
its JSON, and the rewriting of the config file. Plan task T22, with
`../psinode-config` (config file, loggers).

This crate was `rust/node/psinode` on branch `rust-node`, when `psinode-rs` was
the program that printed its configuration. The node is `rust/node/psinode` now
(node workspace) and uses this crate as a library; **the notes of both are
one document: `../psinode/NOTES.md`**. In it:

* "How the options are read: the interface, as the C++ has it": the command
  line rules, the value forms, the environment, the files, the
  configuration document, rewriting;
* "The binary": what the node does with each option, and the options of
  `psinode-rs` only (they are in this crate's table as exact-only entries);
* "How the C++ configuration is observed" and "Results of the option check
  against the C++ node": the differential check (`capture/config_check.py`,
  `capture/config_corpus.py`) and what it found (`fixtures/`);
* "What differs from the C++ in reading the configuration", "In the C++",
  "Not verified".

```sh
# from rust/
perl -e 'alarm 900; exec @ARGV' cargo test --offline -p psinode-options -p psinode-config
cargo clippy --offline --no-deps -p psinode-options -p psinode-config --all-targets -- -D warnings
```

`tests/cpp_corpus.rs` and `tests/cpp_help.rs` replay the record through the
library; `../psinode/tests/cli.rs` replays it through the node's binary.
The binary of this crate, `psinode-config-tool`, is for the check and is
not installed.
