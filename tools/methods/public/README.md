# Public RPC and service names

This sample covers 569 RPC methods and 2,198 API operation names from 59 pinned files. It contains 2,753 distinct spellings and 2,737 after lowercasing. The same spelling can occur under more than one provider. Each provider contributes each exact identifier once, regardless of how often it occurs or how often clients invoke it.

The [source manifest](sources.json) pins each file to a Git commit and SHA-256. The [CSV](names.csv) preserves published spellings. Its rows come directly from method declarations and interface metadata. No names were synthesized from URL paths. GitHub contributes the SDK’s method names because its OpenAPI IDs contain slashes. Bitcoin Core’s dotted `rpc.discover` is outside the identifier alphabet and is excluded. The source selections are fixed samples and can include reserved, development and deprecated operations.

| Provider | Sample | Names | Median length | Longest |
| --- | --- | ---: | ---: | ---: |
| bitcoin | [Bitcoin Core RPCMethod constructors](https://github.com/bitcoin/bitcoin/tree/0956e86333dd4511b29854a9bfa5cb83a84a0700) | 171 | 14 | 32 |
| ethereum | [Ethereum execution RPC method declarations](https://github.com/ethereum/execution-apis/tree/ea956d3f4e433b6896d5d7b23fd0e6f96aef424c) | 64 | 18 | 39 |
| solana | [Solana Agave RPC and PubSub attributes](https://github.com/anza-xyz/agave/tree/76eae82a2f3a8dd6ddd73b33a946d0a644aa8d8c) | 64 | 16 | 33 |
| cometbft | [CometBFT route keys](https://github.com/cometbft/cometbft/tree/ed6b8c552209eb654938a2fea031f9dbf8e0375d) | 31 | 11 | 20 |
| lightning | [Lightning LND RPC declarations](https://github.com/lightningnetwork/lnd/tree/a0e55798b8aeea9adfc6b9264c8f6f0d9ed22321) | 86 | 15 | 24 |
| sui | [Sui v2 RPC declarations](https://github.com/MystenLabs/sui-apis/tree/3064dfffcaace08276ddb8478efa5f486aad6c6e) | 21 | 15 | 20 |
| cosmos | [Cosmos bank queries and staking transactions](https://github.com/cosmos/cosmos-sdk/tree/bd2781f1fce03cfcfa4bc67d186da0ebf23fac0e) | 21 | 13 | 26 |
| etcd | [etcd RPC declarations](https://github.com/etcd-io/etcd/tree/7f54168187ec0a0d129e2126afcc9b3dba15fcdb) | 42 | 10 | 20 |
| google | [Google Pub/Sub, Speech, Firestore and Storage RPC declarations](https://github.com/googleapis/googleapis/tree/44ad918362bdde7f074bad6f530febda91ae6150) | 69 | 13 | 25 |
| stripe | [Stripe OpenAPI operation IDs](https://github.com/stripe/openapi/tree/674957dd91796d137b6ec8feb2bd1a34ff539c44) | 612 | 27 | 75 |
| kubernetes | [Kubernetes core v1 and apps v1 OpenAPI operation IDs](https://github.com/kubernetes/kubernetes/tree/b63bb470f728d1215ebf2aa9c11c91ca3cdcd210) | 328 | 34 | 53 |
| aws | [AWS S3, DynamoDB, SQS and Lambda operation keys](https://github.com/boto/botocore/tree/d28159a14c35553d13ce1009327e382eea981cf2) | 292 | 19.5 | 48 |
| github | [GitHub Octokit REST method keys](https://github.com/octokit/plugin-rest-endpoint-methods.js/tree/72b969439000425a16b46c61f369a3c9d52c2b0f) | 926 | 21 | 61 |
| microsoft | [Azure Resource Manager OpenAPI operation IDs](https://github.com/Azure/azure-rest-api-specs/tree/b91250a776d1e3e8c54ab1c2a482d13a4f9c4b96) | 40 | 20 | 40 |

Service operation IDs can encode the API version and resource hierarchy. Kubernetes and Stripe provide particularly long examples. Report results by provider as well as overall so the largest catalogs do not hide behavior on shorter calls. Keep identical lowercase names together across sources when constructing a held-out set.

## Reproduction

Run `python3 tools/methods/public/extract.py` from the Psibase checkout with Python 3.9+ and curl. It refetches the pinned public files over HTTPS, checks their hashes, extracts their identifiers and compares the result byte for byte to the saved CSV. Use `--write` to regenerate the CSV. Ordinary training and evaluation can read the CSV offline.
