# WasmPow full-page benchmark

The v2 generator uses a single 64 KiB page for each nonce. On this Apple M5 Max in headless Chrome 159.0.8154.113, all 31 workload sizes averaged under 0.5 ms. A small number of individual calls exceeded that target. This is a local measurement on one machine.

## Warm latency

Each size used a new isolated browser worker, one compilation, 512 untimed complete attempts and 512 timed attempts for each path. The two timing paths used the same inputs. The raw path timed the Wasm call alone. The complete path used the app's `evaluate` function, including both WebCrypto hashes, Wasm, output reads, checks and serialization. Neither timed path includes rendering, scoring, wallet or network time.

| Path | Mean ms | Median ms | p95 ms | p99 ms | Max ms | Below 0.5 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Wasm | 0.1994 | 0.2000 | 0.2400 | 0.3000 | 1.1800 | 15,860 of 15,872 (99.92%) |
| Complete attempt | 0.2101 | 0.2100 | 0.2600 | 0.3650 | 0.8550 | 15,822 of 15,872 (99.68%) |

Percentiles use nearest ranks across individual calls, including delays and outliers. The cutoff comparison uses timings rounded to a microsecond. Generation and compilation are measured separately. A new worker's first generation, after loading the generator, took 1.385–1.655 ms. The first Wasm execution took 0.400–1.685 ms.

## Old and new workloads

These independent comparison runs use matching helper counts. Each version chooses its own seed prefix. Each cell pools 3 fresh browser runs of 512 timed calls each. The v1 workload executed 132 helper rounds with a read-only 1 KiB table and helper-local scratch. The v2 workload executes 96 helper rounds plus initialization, two full-page sweeps and a final full-page fold. The changed instruction mix and seeds also affect latency, so this comparison cannot isolate memory cost alone.

| Helpers | v1 raw mean ms | v2 raw mean ms | v1 full mean ms | v2 full mean ms | v2 full p95 ms |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 33 | 0.1425 | 0.1569 | 0.1614 | 0.1725 | 0.2500 |
| 47 | 0.2050 | 0.2046 | 0.2628 | 0.2166 | 0.3000 |
| 63 | 0.2735 | 0.2549 | 0.2923 | 0.2690 | 0.3600 |

## All generated sizes

The seed is the indicated hexadecimal byte followed by 31 zero bytes. Code bytes are the payload of section 10. Generate is the mean across 64 warm generations with byte copying. Compile measures one asynchronous compilation per seed. Wasm and full columns show the warm means. Gas is the integer logical instruction charge for each full attempt. Times are milliseconds.

| Seed | Helpers | Code bytes | Generate | Compile | Wasm | Full | Full p95 | Min gas | Mean gas | Max gas |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `1d` | 33 | 17,286 | 0.120 | 0.145 | 0.150 | 0.159 | 0.170 | 1,414,742 | 1,415,036.5 | 1,415,374 |
| `10` | 34 | 17,797 | 0.108 | 0.135 | 0.155 | 0.162 | 0.170 | 1,427,982 | 1,428,384.9 | 1,428,706 |
| `0c` | 35 | 18,308 | 0.111 | 0.170 | 0.159 | 0.167 | 0.180 | 1,441,838 | 1,442,151.8 | 1,442,578 |
| `59` | 36 | 18,819 | 0.117 | 0.180 | 0.164 | 0.180 | 0.270 | 1,455,834 | 1,456,348.8 | 1,456,678 |
| `40` | 37 | 19,330 | 0.118 | 0.240 | 0.164 | 0.175 | 0.215 | 1,469,526 | 1,469,875.5 | 1,470,226 |
| `13` | 38 | 19,841 | 0.121 | 0.145 | 0.168 | 0.177 | 0.205 | 1,483,694 | 1,484,043.3 | 1,484,478 |
| `06` | 39 | 20,352 | 0.124 | 0.200 | 0.169 | 0.178 | 0.195 | 1,497,358 | 1,497,661.6 | 1,498,006 |
| `08` | 40 | 20,863 | 0.125 | 0.135 | 0.173 | 0.183 | 0.205 | 1,510,974 | 1,511,375.1 | 1,511,818 |
| `00` | 41 | 21,374 | 0.127 | 0.135 | 0.178 | 0.191 | 0.240 | 1,524,858 | 1,525,236.8 | 1,525,614 |
| `02` | 42 | 21,885 | 0.128 | 0.150 | 0.184 | 0.195 | 0.230 | 1,538,662 | 1,538,994.4 | 1,539,302 |
| `93` | 43 | 22,396 | 0.128 | 0.160 | 0.181 | 0.191 | 0.210 | 1,552,674 | 1,553,026.5 | 1,553,338 |
| `2c` | 44 | 22,907 | 0.132 | 0.125 | 0.186 | 0.196 | 0.225 | 1,566,182 | 1,566,532.5 | 1,566,906 |
| `04` | 45 | 23,418 | 0.141 | 0.170 | 0.189 | 0.201 | 0.245 | 1,580,686 | 1,580,999.5 | 1,581,362 |
| `09` | 46 | 23,929 | 0.135 | 0.160 | 0.196 | 0.211 | 0.290 | 1,594,250 | 1,594,662.5 | 1,595,090 |
| `16` | 47 | 24,440 | 0.142 | 0.220 | 0.202 | 0.212 | 0.270 | 1,607,858 | 1,608,233.9 | 1,608,658 |
| `03` | 48 | 24,951 | 0.187 | 0.225 | 0.198 | 0.211 | 0.250 | 1,621,534 | 1,621,954.4 | 1,622,366 |
| `07` | 49 | 25,462 | 0.152 | 0.175 | 0.209 | 0.225 | 0.315 | 1,635,490 | 1,635,967.7 | 1,636,382 |
| `12` | 50 | 25,973 | 0.160 | 0.160 | 0.210 | 0.222 | 0.295 | 1,649,550 | 1,649,996.4 | 1,650,378 |
| `01` | 51 | 26,484 | 0.147 | 0.175 | 0.206 | 0.218 | 0.250 | 1,663,198 | 1,663,560.4 | 1,663,918 |
| `1b` | 52 | 26,995 | 0.151 | 0.160 | 0.208 | 0.217 | 0.225 | 1,677,558 | 1,677,904.5 | 1,678,254 |
| `1e` | 53 | 27,506 | 0.152 | 0.160 | 0.212 | 0.220 | 0.225 | 1,690,702 | 1,691,069.5 | 1,691,558 |
| `0e` | 54 | 28,017 | 0.152 | 0.150 | 0.216 | 0.225 | 0.235 | 1,703,946 | 1,704,379.8 | 1,704,866 |
| `19` | 55 | 28,528 | 0.156 | 0.185 | 0.220 | 0.232 | 0.275 | 1,718,222 | 1,718,658.2 | 1,719,058 |
| `05` | 56 | 29,039 | 0.167 | 0.170 | 0.222 | 0.230 | 0.250 | 1,732,470 | 1,732,839.1 | 1,733,318 |
| `3e` | 57 | 29,550 | 0.159 | 0.140 | 0.230 | 0.235 | 0.260 | 1,746,078 | 1,746,443.7 | 1,746,910 |
| `1a` | 58 | 30,061 | 0.222 | 0.335 | 0.230 | 0.240 | 0.270 | 1,760,238 | 1,760,598.2 | 1,761,002 |
| `3b` | 59 | 30,572 | 0.166 | 0.165 | 0.231 | 0.243 | 0.280 | 1,773,666 | 1,774,056.2 | 1,774,462 |
| `3c` | 60 | 31,083 | 0.171 | 0.150 | 0.241 | 0.254 | 0.315 | 1,787,330 | 1,787,789.9 | 1,788,162 |
| `23` | 61 | 31,594 | 0.173 | 0.175 | 0.243 | 0.257 | 0.320 | 1,801,050 | 1,801,474.0 | 1,801,886 |
| `0a` | 62 | 32,105 | 0.171 | 0.190 | 0.240 | 0.250 | 0.260 | 1,815,346 | 1,815,722.7 | 1,816,218 |
| `15` | 63 | 32,616 | 0.177 | 0.130 | 0.247 | 0.257 | 0.290 | 1,828,870 | 1,829,329.9 | 1,829,758 |

## Correctness and scope

- The page trace check covered 33, 47 and 63 helpers, four inputs apiece. Each trace initialized all 8,192 words, recorded reads of previous rounds’ writes and two sweeps that each updated every word exactly once, and read every final word.
- For each of the three modules, the check flipped the low bit of one word at a time immediately before the final fold. All 24,576 changes affected the pair of output lanes. Gas stayed the same.
- The admission test accepted all 256 seed prefixes. Node and JavaScriptCore agreed on the generated bytes, both outputs and gas. The Wasmtime CLI independently checked the returned low output and short-budget behavior.
- The full-page result dependency does not prove that a miner used a particular runtime, allocated physical RAM, or spent any minimum amount of time. A native implementation is free to compute the same result.

[Benchmark commands](README.md) · [Memory trace and perturbation test](../checks/page.mjs) · [Generator](../src/lib.rs)

Generator SHA-256 values for these runs

- v1 `f41824652983aad1054ac836da21660870525e1bb43b8abc70eda4537b4ac317`
- v2 `09ecfd1ebc317002058c3787310d65037634af98d64221e54d68348f9428ab6d`
