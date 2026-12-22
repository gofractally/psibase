# Two full-page SHA-256 checkpoints per attempt

In Chrome 159.0.8154.113 on an Apple M5 Max, a full warm v3 attempt averaged **0.274 ms**.
The same seeds on v2 averaged 0.215 ms. Adding the two host calls and digest mixing
cost 0.058 ms per attempt on average (27.1%).
All 31 v3 seed averages were below 0.5 ms, ranging from 0.211 to 0.386 ms.
The individual call times have a longer tail. 15,561 of 15,872 attempts
finished in under 0.5 ms. The 95th percentile reached or exceeded 0.5 ms for the
44 and 51 helper profiles.

## Warm timings

All times are milliseconds per call. The Wasm measurement includes the guest
and any host calls. The full attempt adds both outer WebCrypto hashes, result
checks and transcript construction. Neither includes compilation, UI rendering,
scoring, or transaction submission.

| Version and timed work | Mean | Median | p95 | p99 | Max | Under 0.5 ms |
|---|---:|---:|---:|---:|---:|---:|
| v2 page only, Wasm | 0.202 | 0.200 | 0.245 | 0.355 | 0.775 | 99.85% |
| v2 page only, full attempt | 0.215 | 0.205 | 0.290 | 0.470 | 3.835 | 99.18% |
| v3 WebCrypto, Wasm | 0.262 | 0.250 | 0.370 | 0.520 | 4.135 | 98.76% |
| v3 WebCrypto, full attempt | 0.274 | 0.260 | 0.390 | 0.580 | 5.260 | 98.04% |

## Synchronous fallback

Forcing RustCrypto in the same Chrome setup gave the following full attempt
times. This path copies the page into the generator and calls its SHA-256
export. The middle and largest profiles exceeded 0.5 ms on average. These
measurements cover three seeds and do not predict timings in other browsers.

| Seed | Helpers | Mean | Median | p95 | p99 | Under 0.5 ms |
|---|---:|---:|---:|---:|---:|
| `1d` | 33 | 0.429 | 0.415 | 0.490 | 0.595 | 96.09% |
| `16` | 47 | 0.501 | 0.470 | 0.670 | 0.835 | 70.12% |
| `15` | 63 | 0.541 | 0.515 | 0.650 | 0.830 | 0.20% |

## Per-seed results

Each seed is the hex byte shown followed by 31 zero bytes. Timings in this
table measure full attempts. The code section and gas columns refer to v3.
Both checkpoints together cost 131,120 gas. The remaining variation comes
from the generated code and branches taken by each nonce. The gas limits
ranged from 1,552,150 to 1,972,630. Initial module generation including the byte copy
took 1.410–2.670 ms.

| Seed | Helpers | Code bytes | Gas min | Gas mean | Gas max | v2 mean | v3 mean | v3 p95 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `1d` | 33 | 17,377 | 1,545,866 | 1,546,166.8 | 1,546,478 | 0.165 | 0.233 | 0.410 |
| `10` | 34 | 17,888 | 1,559,178 | 1,559,507.8 | 1,559,774 | 0.169 | 0.211 | 0.230 |
| `0c` | 35 | 18,399 | 1,572,950 | 1,573,275.8 | 1,573,566 | 0.170 | 0.212 | 0.225 |
| `59` | 36 | 18,910 | 1,587,170 | 1,587,470.0 | 1,587,806 | 0.171 | 0.222 | 0.270 |
| `40` | 37 | 19,421 | 1,600,666 | 1,600,999.4 | 1,601,326 | 0.174 | 0.270 | 0.445 |
| `13` | 38 | 19,932 | 1,614,830 | 1,615,165.5 | 1,615,522 | 0.182 | 0.244 | 0.390 |
| `06` | 39 | 20,443 | 1,628,370 | 1,628,785.1 | 1,629,090 | 0.179 | 0.239 | 0.330 |
| `08` | 40 | 20,954 | 1,642,138 | 1,642,485.6 | 1,642,830 | 0.189 | 0.229 | 0.245 |
| `00` | 41 | 21,465 | 1,655,974 | 1,656,359.5 | 1,656,698 | 0.183 | 0.233 | 0.250 |
| `02` | 42 | 21,976 | 1,669,654 | 1,670,112.8 | 1,670,486 | 0.192 | 0.240 | 0.275 |
| `93` | 43 | 22,487 | 1,683,814 | 1,684,147.2 | 1,684,530 | 0.200 | 0.246 | 0.305 |
| `2c` | 44 | 22,998 | 1,697,274 | 1,697,643.8 | 1,698,046 | 0.196 | 0.386 | 0.730 |
| `04` | 45 | 23,509 | 1,711,794 | 1,712,119.5 | 1,712,590 | 0.202 | 0.256 | 0.310 |
| `09` | 46 | 24,020 | 1,725,426 | 1,725,788.5 | 1,726,210 | 0.206 | 0.253 | 0.300 |
| `16` | 47 | 24,531 | 1,738,902 | 1,739,344.6 | 1,739,774 | 0.218 | 0.254 | 0.285 |
| `03` | 48 | 25,042 | 1,752,718 | 1,753,071.0 | 1,753,482 | 0.212 | 0.263 | 0.320 |
| `07` | 49 | 25,553 | 1,766,646 | 1,767,091.0 | 1,767,490 | 0.211 | 0.272 | 0.390 |
| `12` | 50 | 26,064 | 1,780,694 | 1,781,115.1 | 1,781,626 | 0.211 | 0.266 | 0.310 |
| `01` | 51 | 26,575 | 1,794,250 | 1,794,662.3 | 1,795,102 | 0.214 | 0.323 | 0.520 |
| `1b` | 52 | 27,086 | 1,808,586 | 1,809,018.2 | 1,809,374 | 0.220 | 0.285 | 0.390 |
| `1e` | 53 | 27,597 | 1,821,754 | 1,822,193.8 | 1,822,610 | 0.222 | 0.285 | 0.400 |
| `0e` | 54 | 28,108 | 1,835,002 | 1,835,494.8 | 1,836,034 | 0.223 | 0.286 | 0.360 |
| `19` | 55 | 28,619 | 1,849,402 | 1,849,780.5 | 1,850,126 | 0.252 | 0.310 | 0.455 |
| `05` | 56 | 29,130 | 1,863,534 | 1,863,953.7 | 1,864,354 | 0.241 | 0.289 | 0.350 |
| `3e` | 57 | 29,641 | 1,877,058 | 1,877,538.4 | 1,877,922 | 0.245 | 0.311 | 0.475 |
| `1a` | 58 | 30,152 | 1,891,210 | 1,891,707.4 | 1,892,094 | 0.241 | 0.308 | 0.435 |
| `3b` | 59 | 30,663 | 1,904,706 | 1,905,182.6 | 1,905,638 | 0.330 | 0.304 | 0.395 |
| `3c` | 60 | 31,174 | 1,918,450 | 1,918,901.9 | 1,919,314 | 0.264 | 0.312 | 0.420 |
| `23` | 61 | 31,685 | 1,932,262 | 1,932,590.2 | 1,932,982 | 0.268 | 0.317 | 0.435 |
| `0a` | 62 | 32,196 | 1,946,434 | 1,946,833.4 | 1,947,214 | 0.259 | 0.305 | 0.350 |
| `15` | 63 | 32,707 | 1,959,990 | 1,960,447.4 | 1,960,810 | 0.265 | 0.318 | 0.400 |

## Method

The [worker benchmark](browser-memory.mjs) uses the app's host adapter and proof
calculation. Each isolated worker compiled one generated module, warmed up with
512 attempts and measured nonces 0 through 511 on the same instance. Each
timed attempt reproduced the warmup digest and gas. WebCrypto and RustCrypto
agreed on both output lanes, gas and final digest for three nonces per seed.
The pooled percentiles use nearest rank over individual timings. Counts below
the threshold use times rounded to the nearest microsecond to remove subtraction
noise at exactly 0.5 ms. Browser scheduling and JIT compilation can affect the
tail. Gas bounds work independently of elapsed time.

Run from `experiments/wasm-pow` with [the benchmark prerequisites](README.md).
The comparison requires a saved v2 generator. Omit `--baseline target/pow-v2.wasm`
for a v3-only sweep.

```sh
node bench/browser-memory.mjs --all-sizes --baseline target/pow-v2.wasm --out target/checkpoint-v3-sweep.json
node bench/browser-memory.mjs --sync-host --out target/checkpoint-v3-sync.json
```

| Generator | SHA-256 |
|---|---|
| v2 | `09ecfd1ebc317002058c3787310d65037634af98d64221e54d68348f9428ab6d` |
| v3 | `5df0c2126fcbfffaaf703c4323ae27ca1666114b32a2410f9d64ac79501b8cd1` |
