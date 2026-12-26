# Signed deployment directory benchmark

The benchmark runs two disposable, single-producer nodes in sequence. Both run a copy of the same executable and install the same packages. The candidate sets `PSIBASE_DEPLOYMENT_GENESIS=1`, `PSIBASE_DEPLOYMENT_PROOFS=1`, and `PSIBASE_DEPLOYMENT_METRICS=1`. The control clears all three. Use a new data directory for each chain. This tests activation at genesis.

## Run

Use Python 3.10 or newer with Requests, the repository's PSIO Python bindings, OpenSSL 3 on PATH, a compatible psibase CLI, a release psinode-rs build and its package repository. From the project root, after setting BUILD to the product prefix containing bin and share/psibase, run

```sh
python3 programs/psinode/tests/deployment_benchmark.py \
  --node "$BUILD/bin/psinode-rs" \
  --cli "$BUILD/bin/psibase" \
  --packages "$BUILD/share/psibase/packages" \
  --work "$PWD/run1" --pssz
```

`--work` must be a new directory. Use a shorter absolute path if the Unix socket path would be 100 bytes or longer. Omit `--pssz` on a build with only JSON proof responses. The paired run takes several minutes and a few GB of storage. The script stops each node before auditing its dump. An interrupted run should be repeated with another unused directory.

The node listens only on a Unix socket in a private directory. Test mode allows automatic boot. Each disposable producer signs blocks with a freshly generated P-256 key. Transactions use test accounts with auth-any. Use this fixture only on an isolated test machine. Treat the work directory as sensitive because its node configuration contains the disposable producer key. Share the report without copying the node databases or configurations.

## Workload

Each chain boots DevDefault, TestUsers and VerifyR1. After warming both actions with 101 accounts, the harness creates 10,000 more accounts, then points each account's /site entry at the installed Accounts folder. The latter phase isolates directory growth for distinct names sharing the same content. A site transaction begins with a root keep-existing action so root pays for the batch. Each phase submits 100 transactions containing 100 creations or 100 deployments apiece, in groups of four. This is a paced batch workload. Throughput limits require a separate saturation test.

The harness resolves every /site again, requests each host's root HTML and compares its bytes and site version with the reference. The enabled run fetches each JSON receipt, binds the expected site and account to the root and verifies the unique signed headers with the local producer public key. With `--pssz`, the same checks apply to all binary receipts. The generated names share a prefix and use three varying suffix letters. Proof depths depend on the account numbers and may differ for other name distributions.

A separate warm-up account then switches sites, restores the first site, unpins it, and restores it again. The enabled run requires the directory root to return exactly to its earlier value after each restoration, and a 404 after removal. The dumped workload blocks must match the pushed block IDs and pass producer signature verification. This checks an enrolled single-producer setup. Multi-producer finality and rotation need their own tests.

## Interpreting report.json

The top-level keys are `control` and `candidate`. Compare the two `sites` objects for deployment cost. `accounts` covers the preceding account creation phase.

| Field | Meaning |
|---|---|
| `sites.elapsed` | Elapsed seconds with the specified concurrency, block pacing and transaction publication waits. |
| `sites.traceNs` | Sum of the first, outer action's execution times, in ns. Check `traceCount` for coverage. This excludes block-level index finalization. No token-denominated fee or gas estimate is inferred. |
| `sites.txbytes` | Signed transaction envelope bytes sent by the client. User transaction proofs are empty on this fixture. |
| `storage.sites.packedBlockBytes` | Canonical unpacked block-log payload sizes after decompression, measured by dumping the stopped node. The header and signature totals are reported separately. The header is already part of the payload. |
| `sites.blockBytes` | Stored row size reported by Explorer, subject to the node's compression timing. |
| `sites.stateDeltaBytes` | Sum of the next headers' previousDelta.size for the blocks carrying the transactions. |
| `sites.diskGrowth` | Allocated disk changes in bytes from st_blocks. Engine segment allocations happen in large steps. Compare both endpoints, not a per-key estimate from one allocation step. |
| `directory.added_bytes` | Net index bytes added by the workload, counting the raw database keys and values. `storage.table30` also counts the pre-existing system apps and the warm-up. |
| `directory.write_bytes` | Total logical key/value bytes written before coalescing repeated writes in a block. Reads and writes count index operations only. |
| `directory.us` | Time inside instrumented directory finalization, in µs. Includes source-row lookups, excludes transaction execution. |
| `proof`, `pssz`, `html` | Serial HTTP/1.1 Unix-socket requests. Timing excludes verification, optional gzip size calculation and remote-network costs. The gzip size is hypothetical. Header byte counts are estimates. |

Independent chains differ in keys and timing. Compare identical executables and the same package set. Use repeated trials on an otherwise idle machine for timing comparisons.
