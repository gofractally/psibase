// THE ONE PLACE a production walk pushes actions that need the PRODUCERS' authority (make an account owned by
// root, fund it, install a package root owns). The owner's rule: such a transaction is signed by the PRODUCER'S
// ACCOUNT's authority, through the node admin's own page and a touch of the admin's passkey; never by the
// block-signing key, never by a development secret, never by a key file of the walk's.
//
// Part 1 (packages/local/XAdmin/ui/e2e/production-walk.mjs) drives the admin's browser. When it exports
// `asProducer(actions)`, this hands the actions to it. UNTIL THEN THERE IS NO IMPLEMENTATION, and a step that needs
// one fails here with that reason: nothing stands in.
export const asProducer = (handOff, admin) => async (actions) => {
    if (typeof admin?.asProducer === "function") return admin.asProducer(actions);
    throw new Error(
        `no way to act as the producer's account ${handOff.chain?.producer ?? ""} in production mode: the node admin's page signs no transaction with that account's authority yet, and nothing else may (not the block-signing key, not a development secret, not a key file). Wanted: ${actions.map((a) => `${a.service}.${a.method}`).join(", ")}`,
    );
};
