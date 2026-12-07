// Sets the example issuer services up for addresses.mjs steps 8 and 9: on
// a chain where the test package `TestIssuers` is installed
//
//   psibase install -a http://<host>/ --package-source <build>/share/psibase/packages \
//       -y TestIssuers --proxy unix:<chain dir>/socket
//
// it gives `fee-issuer` and `bk-issuer` fuel (a network that bills) and
// has each create its token (`newToken`, as the service's own account),
// once. Prints the two token numbers.
//
//   PSIBASE_HOST=<host> PSIBASE=<build>/rust/release/psibase CHAIN_DIR=<chain dir> \
//   node issuers.mjs <port>
import { findCli } from "./chain-cli.mjs";

const cli = findCli(process.argv[2]);
if (!cli) {
    console.error("usage: issuers.mjs <port>, with PSIBASE and CHAIN_DIR naming the client and the node's directory");
    process.exit(2);
}
for (const service of ["fee-issuer", "bk-issuer"]) {
    const token = () => Number(cli.pushed([{ sender: "prod", service, method: "getToken", data: {} }], service, "getToken")) || 0;
    cli.fuel(service);
    if (!token()) cli.push([{ sender: service, service, method: "newToken", data: {} }]);
    console.log(`${service}: token ${token()}`);
}
