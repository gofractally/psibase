# Test Tickets in PsiDE

Select **Test chain** and choose a script. Click **Run tests**. Open any row to see calls in order and the reason for an expected refusal. The service list includes code hashes. **Report JSON** downloads the results. Each run gets a new private copy of the same funded Psibase test state. No wallet or node is required.

- **chain.json** drives 22 transactions. A one-seat event is created, sold, resold, transferred and checked in. It tests failed checkouts, unauthorized actions, visibility, pass expiry, changed signatures and replay. Admission takes the original 72-byte test presentation, asks the query service for the current binding and uses the Tickets scanner to recover proof. Both verifier services run before the chain consumes the ticket.
- **branch.chain.json** takes a checkpoint before an appointment. Query the roster, rewind, query it again, then move the clock beyond closing time and try to buy. Expand the query steps to see their answers. This is a useful starting point for new scenarios.

**Try breaking a test.** In the second step of chain.json, change the sender from alice to other. Run the script again. The transaction must fail with the organizer-only rule. Undo the edit and repeat. The original scenario compares data against a reference run by native psitest. Any changed transaction, order, extra service or branch removes the full reference-match badge.

## Writing a scenario

Save JSON as tests/chain.json or tests/NAME.chain.json. The suite selects the installed network kit. Its optional kit digest locks both service versions and the starting fixture. For this kit, the test accounts alice, bob, carol, door, other and mint have AuthAny authorization. Use as to change the acting account. The signing keys and permissions of a live account are never imported.

```json
{
  "suite": "tickets",
  "steps": [
    { "run": "Create a one-seat event", "as": "alice", "expect": "ok" },
    { "save": "before" },
    {
      "name": "Appoint a second usher",
      "as": "alice",
      "actions": [
        { "service": "tickets", "method": "assign",
          "args": { "event": 1, "account": "carol", "active": true } }
      ],
      "expect": "ok"
    },
    { "as": "alice", "query": "{ roster(event:1) { account } }",
      "equals": { "roster": [{"account": "carol"}] } },
    { "restore": "before" },
    { "advance": 60 }
  ]
}
```

One actions list is one atomic transaction. Expect "ok" or a nonempty substring of a service refusal. A trap, invalid script, missing module or resource failure always fails. A named run uses the matching native transaction as a template, including any proof. The actions array overrides its actions. For a new transaction specify name, as, actions and expect. Optional returns asserts one lowercase PSSZ hex value per action. Identical transactions in the same pending block can trigger Transact's duplicate protection.

Use typed arguments for Tickets, NFT, Tokens, Terms and Accounts. PQL text queries target the actual Tickets query service. Optional equals compares the complete data object. Advance moves the pending block's Unix clock in seconds while keeping the committed head. Restore rolls back the clock, events, and all rows together. The script limit is 64 steps, 32 actions per transaction, eight named checkpoints and 2 MiB of JSON.

## Testing another service

The optional top-level install array accepts up to four extra compatible Psibase action modules. Each entry has account, sha256 and wasm fields. Supply the lowercase SHA-256 and the original service binary as hex. Choose an unused service name. A local module cannot replace a pinned service. Its action takes bytes containing PSSZ hex in place of args. The starter Rust and C++ calculation modules have a different ABI. They do not implement Psibase services. The source archive includes a tested installation example under test/profiles-chain.json. The installed files exist only in the disposable interpreter.

## Command line

On a chain with the matching PsiDE command plugin, run the following from the project.

```sh
clpsi pside test tickets
clpsi pside test file tests/chain.json --report json
clpsi pside test file tests/branch.chain.json
```

The offline CLI kit ships a test-chain.sh launcher that supplies the local modules and a temporary isolated clpsi profile. Use it when the network has an older PsiDE or when disconnected. Failures produce a nonzero exit code. Compare the report digest across hosts to detect divergence.
