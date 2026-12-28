// CLI side of the isolated developer sign-in. The only key this accepts is
// generated for this development chain by the native bootstrap. It is never
// passed as a command argument, returned to a page or printed to a log.
import fs from "node:fs/promises";
import path from "node:path";
import { createPrivateKey, createPublicKey, createHash } from "node:crypto";
import { devContext, appName } from "./deploy.mjs";
const check = (v, m) => {
  if (!v) throw Error(m);
};
export async function register({
  chain,
  prefix,
  account = "deskdev",
  app,
  publicKey,
  privateKey,
  onLog = () => {},
}) {
  check(account === "deskdev", "Expected local @deskdev");
  if (app !== undefined) appName(app);
  const { root, cli, gql, request, provision } = await devContext({ chain, prefix });
  const chainId = chain.chainId.toLowerCase();
  const pub = createPublicKey(publicKey),
    secret = createPrivateKey(privateKey);
  check(
    pub.asymmetricKeyDetails?.namedCurve === "secp256k1" && pub.equals(createPublicKey(secret)),
    "Expected the development K1 key pair",
  );
  const id = createHash("sha256")
    .update(pub.export({ format: "der", type: "spki" }))
    .digest("hex");
  const owner = path.join(root, "developer-" + account + ".json");
  const known = await fs
    .readFile(owner, "utf8")
    .then(JSON.parse)
    .catch((e) => {
      if (e.code !== "ENOENT") throw e;
      return null;
    });
  const user = async () =>
    (await gql("accounts", '{getAccount(accountName:"deskdev"){authService}}')).getAccount;
  const found = await user();
  check(known ? known.chainId === chainId && known.id === id : !found, "Unrelated developer identity");
  if (!known) await fs.writeFile(owner, JSON.stringify({ id, chainId }), { flag: "wx", mode: 0o600 });
  const dir = await fs.mkdtemp(path.join(root, "developer-enroll-"));
  try {
    const output = path.join(dir, "public.pem"),
      input = path.join(dir, "signer.pem");
    await fs.writeFile(output, pub.export({ format: "pem", type: "spki" }), { flag: "wx", mode: 0o600 });
    if (!found) {
      onLog("Setting up a local developer account");
      await cli(["create", "-k", output, account]);
    }
    check((await user())?.authService === "auth-sig", "The test account must use auth-sig");
    await fs.writeFile(input, secret.export({ format: "pem", type: "pkcs8" }), { flag: "wx", mode: 0o600 });
    const match = /^bearer\s+([A-Za-z0-9_.-]+)$/i.exec((await cli(["login", account, "-s", input])).trim());
    check(
      match && (await request("home", "/common/whoami", { cookie: match[1] })).account === account,
      "The development identity was not accepted",
    );
    await provision(account, 1000000);
    if (app === undefined) return { account };
    const record = JSON.parse(await fs.readFile(path.join(root, "deployment-" + app + ".json"), "utf8"));
    const { siteShown } = await gql("ipfs", '{siteShown(account:"' + app + '")}');
    check(
      record.chainId === chainId && record.account === app && record.cid && siteShown === record.cid,
      "Install this local release before opening it in Home",
    );
    return { account, app, url: "https://home." + chain.host + ":" + chain.port + "/#settings/apps/install/" + app };
  } finally {
    await fs.rm(dir, { force: true, recursive: true });
  }
}
