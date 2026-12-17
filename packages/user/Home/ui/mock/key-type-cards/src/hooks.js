// THE DUMMY HOOKS of the "choose your key type" mock (gofractally/psibase#2554). Nothing here is on a chain.
//   KeyHooks {
//     types()                 the key types, in the order they are offered: { id, tech, bytes, verifier, built, experimental }
//     inUse(person)           the id of the type the person's account shows to the network now
//     apply(person, typeId)   ONE transaction: person → auth-sig::setKey(<the chosen type's key>), signed with the key in use
//                             answers { ok: true, tx } or { ok: false, why } (why: a sentence a person can read)
//     // the mock's own switches
//     pretendAllBuilt(on)  fuelLow(on)
//     // reads for Details
//     state()  last()  log()  reset()
//   }
// THE SAME SECRET, ANOTHER KEY: each type's key is derived from the person's one root secret (the passkey's), so a
// type always gives the same key for the same person, and switching back gives the first key again.
(function (root) {
    "use strict";
    const TYPES = [
        { id: "k1", tech: "secp256k1 (ECDSA)", bytes: 64, verifier: "verify-sig", built: true },
        { id: "r1", tech: "P-256 / secp256r1 (ECDSA)", bytes: 64, verifier: "verify-sig", built: true },
        { id: "p384", tech: "P-384 / secp384r1 (ECDSA)", bytes: 96, verifier: "verify-p384", built: true },
        { id: "mldsa44", tech: "ML-DSA-44 (FIPS 204)", bytes: 2420, verifier: "verify-mldsa", built: false },
        { id: "mldsa65", tech: "ML-DSA-65 (FIPS 204)", bytes: 3309, verifier: "verify-mldsa", built: false },
        { id: "fndsa512", tech: "FN-DSA-512 (Falcon-512, draft FIPS 206)", bytes: 666, verifier: "verify-falcon", built: false, experimental: true },
    ];
    let allBuilt = false;
    let low = false;
    let state, log;
    /** A stand-in for the key's fingerprint: the same for the same person and type, every time. */
    const fingerprint = (person, type) => {
        let x = 2166136261;
        for (const c of `${person}/${type}`) x = Math.imul(x ^ c.charCodeAt(0), 16777619) >>> 0;
        return `${type}:${x.toString(16).padStart(8, "0").slice(0, 4)}…${((x * 2654435761) >>> 0).toString(16).padStart(8, "0").slice(-4)}`;
    };
    const row = (person, type) => ({ account: person, verifier: type.verifier, type: type.id, keyFingerprint: fingerprint(person, type.id) });
    const reset = () => {
        state = { "auth-sig": { "alice-2026": row("alice-2026", TYPES[0]) } };
        log = [];
    };
    reset();
    const built = (t) => t.built || allBuilt;
    /** The people of the mocks. Each has the first type until they change it. (An account that is no person has no key of its own.) */
    const PEOPLE = ["alice-2026", "bob-2026", "carol-2026"];
    const rowOf = (person) => (PEOPLE.includes(person) ? (state["auth-sig"][person] ??= row(person, TYPES[0])) : undefined);
    root.KeyHooks = {
        types: () => TYPES.map((t) => ({ ...t, built: built(t) })),
        inUse: (person) => rowOf(person)?.type,
        apply: (person, typeId) => {
            const type = TYPES.find((t) => t.id === typeId);
            const now = rowOf(person);
            if (!now) return { ok: false, why: "Keys belong to a person. Return to your own account to change yours." };
            if (!type) return { ok: false, why: "That kind of key is not known here." };
            if (!built(type)) return { ok: false, why: "That kind of key is not available yet." };
            if (type.id === now.type) return { ok: false, why: "Your account already uses that kind of key." };
            if (low) return { ok: false, why: "You don’t have enough fuel to change your key. Get resources, then try again. Nothing was changed." };
            const before = { ...now };
            const after = row(person, type);
            state["auth-sig"][person] = after;
            const tx = {
                no: log.length + 1,
                title: "Change the account's key",
                signer: person,
                payer: person,
                key: `the key in use until now (${before.keyFingerprint}), after ONE use of the passkey`,
                actions: [`${person} → auth-sig::setKey(${after.keyFingerprint})`],
                notes: [
                    `The new key is derived from the SAME root secret (the passkey's) for the type ${type.tech}; no secret is made, shown or typed.`,
                    `Signed with the ${before.type} key; from the next transaction on the account is checked by ${after.verifier} against the new key.`,
                    `Signature size per transaction: ${TYPES.find((t) => t.id === before.type).bytes} → ${type.bytes} bytes.`,
                ],
                changes: [{ table: "auth-sig", key: person, before, after }],
            };
            log.push(tx);
            return { ok: true, tx };
        },
        pretendAllBuilt: (on) => (allBuilt = !!on),
        fuelLow: (on) => (low = !!on),
        state: () => JSON.parse(JSON.stringify(state)),
        last: () => log[log.length - 1],
        log: () => log.slice(),
        reset,
    };
})(typeof window !== "undefined" ? window : globalThis);
