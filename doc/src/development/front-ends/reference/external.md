# External apps

An external app is any client code that is not served from a psibase service. This implies that the client code is untrusted, and therefore it cannot interact with any of the client-side psibase infrastructure, such as that which automates transaction packing, digital signing, or transaction submission. All of this must be done manually by those building external apps.

External apps are also unable to use [plugins](../../../specifications/app-architecture/plugins.md).

## Basic transaction execution script

This example works directly in the browser without bundling, transpiling, etc.

<!-- prettier-ignore -->
```html
<!DOCTYPE html>
<html>
    <body>
        See the console

        <!-- type="module" enables es6 imports -->
        <!-- it also allows using await outside of functions -->
        <script src="script.mjs" type="module"></script>
    </body>
</html>
```

<!-- prettier-ignore -->
```js
// Use these if your script is NOT hosted by psinode:
import { fetchHead, hashTapos, signAndPushTransactionToBlock }
    from 'http://psibase.localhost:8080/common/common-lib.js';
const baseUrl = 'http://psibase.localhost:8080';

try {
    const privateKeys = [
        // A secp256k1 private key in WIF
        'KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617',
    ];

    // The node's head, read once for this signing.
    const head = await fetchHead(baseUrl);
    const transaction = {
        // The whole header: the block the head names, an expiration
        // 8 seconds after the HEAD BLOCK'S time (not this computer's
        // clock), and the budget for one signature for each key.
        // Sign and push at once.
        tapos: hashTapos(head, privateKeys.length),
        actions: [
            {
                sender: "sue",          // account requesting action
                service: "example",     // service executing action
                method: "add",          // method to execute
                data: {                 // arguments to method
                    "a": 0,
                    "b": 0
                }
            }
        ],
    };

    // Don't forget the await! (Signed for the same head.)
    const reply = await signAndPushTransactionToBlock(baseUrl, transaction, privateKeys, head);

    console.log("Transaction is in block", reply.block.number);
    console.log("\ntrace:", JSON.stringify(reply.trace, null, 4));
} catch (e) {
    console.log("Caught exception:", e.message);
    if (e.trace)
        console.log(JSON.stringify(e.trace, null, 4));
}
```
