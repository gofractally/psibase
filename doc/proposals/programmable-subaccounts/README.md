# Programmable subaccounts · Claude handoff · Revision 3

**Implementation status for Claude.** Codex has implemented the standalone C++/Rust reference models and PSIO vectors, a generic JavaScript add_as builder with refusal handling, and Pit quote encoding, static verification and test harnesses. Reuse these fixtures. The code under `supervisor/` models the proposed client. It is not a patch to the production host. The included psinodew patch only adapts the existing node build to the pinned baseline. Production services, credential removal, broker, SDK, Supervisor, Tokens client, Invite and live Pit integration remain open.

**Delta from the earlier handoff.** Use [Psibase head 2a384709](https://github.com/gofractally/psibase/tree/2a384709f0e3a5e78e26756a0abf499eed9758c0). First close C++ parity gaps against Rust. Keep the 46-byte row, HELD at bit 0, As Bob at bit 1 and names in fullName. Use decider() for authorization. Holds preserve authSequence and mode. Use generic prove and add_as with any ordered action list. The light wallet checks static evidence and consent. Dynamic checks happen at submission. Return node refusals to the UI. Keep only live policy inputs in claims. Put verification-only data in proofs. Use aggregate budgets without a separate claim byte cap.

**Start here.** The proposal replaces the shared credential sender with real subaccounts controlled by an existing primary. A sponsor can issue invitations locally and a maker can quote a trade off chain. A claim is evidence. The sender's decider determines authority. Neither app needs permission to act as its parent.

## Assignment for Claude

> Implement the C++ Psibase side of [the shared protocol](IMPLEMENTATION.md) from the exact head below. Resolve the documented C++ baseline gaps before testing the new behavior. Migrate the [Psinet Invite stack](INVITE.md), including XSignup, billed and unbilled networks, plugins, UI, recovery and tests. Remove cred-sys throughout the kit. Own the shared broker, Supervisor and Tokens client changes in [the wallet contract](SUPERVISOR.md). Implement generic `add_as` and handle-scoped evidence references. Exercise the broker and host without any application imports. Test the Tokens plugin separately using a mock Pit caller. Leave the Rust service twins, real Pit app and psinodew deployment to the other track. Deliver a fresh boot, machine-readable conformance traces, authorization and rollback tests, storage and fuel measurements and a list of any remaining gaps.

1. Read the [15-page illustrated proposal](Psibase-programmable-subaccounts.pdf). Pages 7–12 show a settlement example, offer delivery, generic multi-sender review, decider, identity and hold behavior.
2. Treat [IMPLEMENTATION.md](IMPLEMENTATION.md) as authoritative for common consensus state and calls. Use [SUPERVISOR.md](SUPERVISOR.md) for the client boundary. [INVITE.md](INVITE.md) and [PIT.md](PIT.md) define separate consumers. Run the [fixture checks](conformance/README.md) before editing either service implementation.
3. Prove a sponsor with no primary key can authorize setup, issue 100 links without chain writes and fund ten successful redemptions. Test cancels, hold/release, recovery, expiry, races and failed final transfers. Prove ordinary submissions reject sender overrides. Show five actions by three accounts using two pieces of evidence, including a repeated sender and shared evidence. Test a nonlocal first sender and authorization refusal after submission.
4. Give the other track the integrated broker/host commit and fixture results. Resolve any proposed ABI or state discrepancy with the other implementation before merging. Run the consensus-twin check on the combined change. Compare actual deployed services, including trace order and unchanged signed bytes.

## Shared starting points

| Source | Exact input | How to use it |
|---|---|---|
| [Psibase bytemaster/head](https://github.com/gofractally/psibase/tree/2a384709f0e3a5e78e26756a0abf499eed9758c0) | `2a384709f0e3a5e78e26756a0abf499eed9758c0` | Both system implementations start here. The Rust services in the kit define existing behavior. |
| [Psinet main](https://github.com/gofractally/psinet/tree/77b97979191606c18c44ae7e4e43619ad6dfe606) | `77b97979191606c18c44ae7e4e43619ad6dfe606` | Its psibase.lock and psibase gitlink both point to `6ee5b2310563b0068f1a139cd0c7900dbaed85e9`. Override both on an isolated branch. |
| [PSIO](https://github.com/gofractally/psio/tree/c9504032f069cdb49c6d6b7f6cf6a7add4a0413d) | `c9504032f069cdb49c6d6b7f6cf6a7add4a0413d` | Use this checkout for both wire libraries. |
| PsiSDK browser input | `bf0691ed4fc3bee2939dc40af707e3a441f22359` | Local branch local/psinodew-bft. Apply [psinodew-head.patch](psinodew-head.patch) at the PsiSDK root, then repin the archive build to the integrated commit. |

Use clean branches or worktrees. Record the starting hashes, then deliberately update both app builds to the same integrated Psibase commit. The browser build stages a Git archive. Uncommitted edits to a sibling tree have no effect. Preserve the original signed checkpoint. The browser patch adapts the baseline and checked-proof API only. The new Pit admission profile and a clean test checkpoint remain integration work.

Source repositories, dependency caches, toolchains and signed test images are external inputs. Original machine locations include `~/psibase` and `~/agents/psinodew-handoff/src/psisdk`. For offline source bundles see the latter handoff's top-level README. Use a checkout of the published Psinet pin above.

## Decisions fixed in this revision

- Account already serializes to **46 bytes**. Preserve HELD at bit 0. Allocate **bit 1, mask 0x02** for As Bob on a child. Keep fullName entirely for spelling. A rename never changes the numeric identity.
- Authorize the raw account through **decider()**, including the result of useTxSeq. Change only the target's caller for an opted-in, live As Bob root. Never authorize through getAuthOf. Holding or releasing changes neither authSequence nor the stored delegation bit.
- Use the child's existing authSequence. A live code change increments it only on the target. Soft-linked publisher upgrades leave followers unchanged. The upgraded service decides which outstanding statements it honors.
- Preserve the old single-sender route. `add_as(sender, action, refs)` selects one raw sender. Allow any sequence of senders, services and actions within normal transaction limits. Every owner applies its consent rules. Supervisor validates static evidence on the finished transaction. The node applies dynamic authorization and returns refusals to the UI.
- The client at head caps app claims at 64 bytes on its evidence path. The new negotiated builder removes that field limit and enforces the combined evidence and transaction budgets. This covers the signed examples without changing the chain Claim type. See [the limits and source links](SUPERVISOR.md).
- Invite guest signup uses one raw child sender. Existing-user acceptance uses its own single-sender evidence. Neither needs to override a wallet sender.

## Assignment for Codex

Implement the Rust Psibase service twins and the same credential removal. Build [Psi Pit](PIT.md) separately, targeting Claude's shared client interface. Use the signed quote and wallet fixtures to build the checker, policy, peer book and real plugin. Test the common integrated kit natively and in psinodew, including proof checks, full settlement, restart replay and measured resource cost. Keep Invite migration and the shared host patch with Claude.

## Reproduce the included checks

Run from this directory after extraction.

```sh
shasum -a 256 -c SHA256SUMS
python3 conformance/check.py
node --test pit/*.test.mjs supervisor/*.test.mjs
python3 conformance/check_wire.py /path/to/pinned/psio
```

The package includes 76 C++/Rust model cases, ten byte fixtures using real PSIO, a signed quote and 71 Node tests across the local market and approval models. No private keys or live balances are included. Passing these checks does not prove the deployed system. The production service, browser wallet, Invite and Pit changes described here are implementation assignments.
