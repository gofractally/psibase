# Lanes: state of this branch

gofractally/psibase#2449, bridge.md BR-O7 ("May a transfer use a channel
that is not endorsed?"). Not adopted: `claude/bridge` is endorsed-only.
This branch keeps the lane design as far as it was built, for that
decision.

What a lane is: the pair (the channel on the token's home chain that a
`Return` must be proven on, the channel on the foreign chain that a `Lock`
must be proven on), each named or absent for "the one that chain's
producers endorsed". It travels in `Lock` and `Return` as two optional
last members, `homeChannel` and `foreignChannel`. Vault and wrapped token
are per lane. A message is accepted only when it was proven on its lane's
channel for the receiving side. A lane other than the default reaches only
a receiver who chose exactly that lane (`useChannel(chain, mine, theirs)`).
The default lane is pinned to the first endorsed channel used.

Built: `core/` only (the rules, the payload, the model, the tests).
Written against relay's first interface (`relay.delivering()`, `onMessage`
with three arguments, an endorsement that could move), which has since
changed: the channel is now `onMessage`'s first argument and `endorse` is
once per chain id, so the pin is no longer needed.

Tests: 19 native tests, among them the two attacks (`attack_...`) and the
invariant per lane over 12 random runs of 2500 steps on four chains. Last
run: 18 passed and one failed on a refusal's wording, fixed in this commit
and not run again. The random run is slow (about three minutes).

Not built: the service, the stand-in relay, tester-chain tests.
