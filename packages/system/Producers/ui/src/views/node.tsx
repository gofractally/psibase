import { useState } from "react";

import { AccountName, Button, Card, Chip, Field, Go, Heading, Info, KeyText, Reading, Row, Soft, Table, Unread, View } from "@/components/parts";
import { candidateQuery } from "@/generated/candidate.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import type { Ctx, Note } from "@/lib/ctx";
import { KIND, type Says, bytesOf } from "@/lib/plugin";
import type { Candidate } from "@/lib/types";
import { accountOf, fingerprint, refusalWords, sameAccount, sameBytes, versionOf, when } from "@/lib/words";

const NODE_TEXT = "Your node holds the block key. Asked with the command psibase prove-key, it gives one text that carries the key and the proof that it holds it. Paste that text here; no key is typed by hand.";
const PASTE = "Paste the text your node gives for its key";

const keyLine = (read: { key_id: Uint8Array | string }) => `Read from your node's text: the key ${fingerprint(bytesOf(read.key_id))}.`;

const Offer = ({ c, producer }: { c: Ctx; producer: boolean }) => {
    const [endpoint, setEndpoint] = useState("");
    const [peer, setPeer] = useState("");
    const [text, setText] = useState("");
    const offer = () =>
        c.send(
            () =>
                c.plugin.call("offer", { endpoint: endpoint.trim(), peer: peer.trim(), text }).then(
                    (read): Note => ({
                        ok: true,
                        title: producer ? "Your node is registered" : "Your node is offered",
                        lines: [keyLine(read), producer ? "Everyone who has this page open sees it now." : "The producers see it now. They decide who joins."],
                        next: { label: "My node", to: { view: "node" } },
                    }),
                ),
            { view: "node" },
        );
    return (
        <View id="offer" title={producer ? "My node" : "Offer a node"}>
            {producer ? <Soft>You produce blocks, and your account has registered no address for its node here yet.</Soft> : null}
            <Field id="endpoint" label="The web address your node answers at" hint="node.example.org" value={endpoint} onChange={setEndpoint} />
            <Field id="peer" label="The address other nodes connect to" hint="node.example.org:8090" value={peer} onChange={setPeer} />
            <Field
                id="node-text"
                long
                label={
                    <>
                        Text from your node
                        <Info tip={NODE_TEXT} section="keys" />
                    </>
                }
                hint={PASTE}
                value={text}
                onChange={setText}
            />
            <div className="mt-3.5">
                <Button look="main" onPress={offer} disabled={c.busy || !endpoint.trim() || !text.trim()} id="offer-node">
                    {producer ? "Register this node" : "Offer this node"}
                </Button>
            </div>
        </View>
    );
};

const Mine = ({ c, offer }: { c: Ctx; offer: Candidate }) => {
    const card = offer.card;
    const [endpoint, setEndpoint] = useState(offer.endpoint);
    const [says, setSays] = useState<Says>({
        peer: card?.peer ?? "",
        operator: card?.operator ?? "",
        country: card?.country ?? "",
        site: card?.site ?? "",
        contact: card?.contact ?? "",
        software: versionOf(card?.software),
    });
    const say = (member: keyof Says) => (value: string) => setSays((now) => ({ ...now, [member]: value }));
    const save = () =>
        c.send(
            () =>
                c.plugin.call("keep", { endpoint: endpoint.trim(), key_verifier: offer.keyVerifier, key: offer.key, says }).then(
                    (): Note => ({ ok: true, title: "Saved", lines: ["Everyone who has this page open sees it now."], next: { label: "My node", to: { view: "node" } } }),
                ),
            { view: "node" },
        );
    return (
        <View
            id="my-node"
            title={
                <>
                    My node <Chip look={c.me.producer ? "yes" : "plain"}>{c.me.producer ? "producer in force" : "offered"}</Chip>
                </>
            }
        >
            <Heading>
                Where I host
                <Info tip="You change these yourself, at any time. No vote is needed." section="own" />
            </Heading>
            <Field id="endpoint" label="The web address my node answers at" value={endpoint} onChange={setEndpoint} />
            <Field id="peer" label="The address other nodes connect to" value={says.peer} onChange={say("peer")} />
            <Heading>About the operator</Heading>
            <Field id="operator" label="Run by" value={says.operator} onChange={say("operator")} />
            <Field id="country" label="Country (two capital letters)" hint="DE" value={says.country} onChange={say("country")} />
            <Field id="site" label="Site" value={says.site} onChange={say("site")} />
            <Field id="contact" label="Where the other producers reach you" value={says.contact} onChange={say("contact")} />
            <Field
                id="software"
                label={
                    <>
                        Node software my node runs
                        <Info tip="Stated by you. The others look at it before they vote on an upgrade that needs newer nodes." section="upgrade" />
                    </>
                }
                hint="0.30.1"
                value={says.software}
                onChange={say("software")}
            />
            <div className="mt-3.5">
                <Button look="main" onPress={save} disabled={c.busy || !endpoint.trim()} id="save-node">
                    Save
                </Button>
            </div>
            <Heading>My block key</Heading>
            <p className="text-sm">
                <KeyText id={offer.keyId} keyBytes={offer.key} /> <Go to={{ view: "node", part: "key" }} id="to-key">Change my block key</Go>
            </p>
            <Heading>Leaving</Heading>
            <p className="text-sm">
                <Go to={{ view: "node", part: "leave" }} id="to-leave">
                    {c.me.producer ? "Propose my removal" : "Take my offer back"}
                </Go>
            </p>
        </View>
    );
};

const Key = ({ c, offer }: { c: Ctx; offer: Candidate }) => {
    const [text, setText] = useState("");
    const me = accountOf(c.user);
    const seat = me ? c.network?.producers.find((one) => sameAccount(one.account, me)) : undefined;
    const waiting = !!seat && offer.key.length > 0 && offer.proven && !sameBytes(offer.keyId, seat.keyId);
    const here = { view: "node", part: "key" } as const;
    const read = () =>
        c.send(
            () =>
                c.plugin.call("offer", { endpoint: offer.endpoint, peer: "", text }).then(
                    (answered): Note => ({
                        ok: true,
                        title: "Key read",
                        lines: [keyLine(answered), seat ? "It is not in force yet. Put it in force under My block key." : "Your offer now carries this key."],
                        next: { label: "My block key", to: here },
                    }),
                ),
            here,
        );
    const take = () =>
        c.send(
            () =>
                c.plugin.call("take_key", {}).then(
                    (): Note => ({
                        ok: true,
                        title: "Your new key is in force",
                        lines: [`You sign blocks with ${fingerprint(offer.keyId)} once the block that took it is final.`, "Keep the old key on your node until then."],
                        next: { label: "My block key", to: here },
                    }),
                ),
            here,
        );
    return (
        <View
            id="my-key"
            title={
                <>
                    My block key
                    <Info tip="To change it, make the new key on your node, paste the node's text here, then put it in force. You do this alone, at most once a day." section="keys" />
                </>
            }
            under={{ label: "My node", to: { view: "node" } }}
        >
            <Table id="my-keys">
                {seat ? <Row cells={[<span className="text-muted-foreground">In force</span>, <KeyText id={seat.keyId} keyBytes={seat.key} />]} /> : null}
                {!seat || waiting ? (
                    <Row
                        id="registered-key"
                        cells={[
                            <span className="text-muted-foreground">{seat ? "New key" : "Offered"}</span>,
                            <>
                                <KeyText id={offer.keyId} keyBytes={offer.key} /> {offer.key.length === 0 ? null : offer.proven ? <Chip look="yes">proven</Chip> : <Chip look="warn">not proven</Chip>}
                            </>,
                        ]}
                    />
                ) : null}
            </Table>
            {waiting ? (
                <div className="mt-3.5 flex flex-wrap items-center gap-2.5">
                    <Button look="main" onPress={take} disabled={c.busy} id="take-key">
                        Put my new key in force
                    </Button>
                    {c.me.ownKeyNotBefore !== null ? (
                        <Chip look="warn" id="not-before">
                            not before {when(c.me.ownKeyNotBefore)}
                        </Chip>
                    ) : null}
                </div>
            ) : (
                <>
                    <Field
                        id="node-text"
                        long
                        label={
                            <>
                                Text from your node, for a new key
                                <Info tip={NODE_TEXT} section="keys" />
                            </>
                        }
                        hint={PASTE}
                        value={text}
                        onChange={setText}
                    />
                    <div className="mt-3.5">
                        <Button look="main" onPress={read} disabled={c.busy || !text.trim()} id="read-key">
                            Read this key
                        </Button>
                    </div>
                </>
            )}
        </View>
    );
};

const Leave = ({ c }: { c: Ctx }) => {
    const here = { view: "node", part: "leave" } as const;
    const remove = () =>
        c.send(
            () =>
                c.plugin.call("propose_account", { kind: KIND.REMOVE, account: c.user }).then(
                    (id): Note => ({
                        ok: true,
                        title: "Proposed",
                        lines: [
                            <>
                                Remove <AccountName account={c.user} /> from the producers
                            </>,
                        ],
                        next: id === null ? { label: "Decisions", to: { view: "decisions" } } : { label: "Open the decision", to: { view: "decision", id } },
                        decision: id ?? undefined,
                    }),
                ),
            here,
        );
    const leave = () =>
        c.send(() => c.plugin.call("leave", {}).then((): Note => ({ ok: true, title: "Your offer is taken back", lines: [], next: { label: "Overview", to: { view: "overview" } } })), here);
    return (
        <View id="leave" title="Leaving" under={{ label: "My node", to: { view: "node" } }}>
            {c.me.producer ? (
                <Card id="leave-producer">
                    <p className="mb-3 text-sm">The others vote; you keep producing until the change takes over.</p>
                    <Button look="no" onPress={remove} disabled={c.busy} id="propose-my-removal">
                        Propose my removal
                    </Button>
                </Card>
            ) : (
                <Card id="leave-offer">
                    <p className="mb-3 text-sm">Your offer is taken back at once. An open decision to admit you closes with it.</p>
                    <Button look="no" onPress={leave} disabled={c.busy} id="take-offer-back">
                        Take my offer back
                    </Button>
                </Card>
            )}
        </View>
    );
};

export const NodeView = ({ c, part }: { c: Ctx; part?: "key" | "leave" }) => {
    const me = accountOf(c.user);
    const mine = useLiveQuery(c.plugin, "candidate", candidateQuery, me ? { account: me } : undefined, c.user);
    if (!mine.data)
        return (
            <View id="node" title="My node">
                {mine.error ? <Unread what="Your node" problem={refusalWords(mine.error)} onRetry={mine.retry} /> : <Reading />}
            </View>
        );
    const offer = mine.data.candidate;
    if (!offer) return part === "leave" && c.me.producer ? <Leave c={c} /> : <Offer c={c} producer={c.me.producer} />;
    if (part === "key") return <Key c={c} offer={offer} />;
    if (part === "leave") return <Leave c={c} />;
    return <Mine key={`${c.user}:${offer.endpoint}`} c={c} offer={offer} />;
};
