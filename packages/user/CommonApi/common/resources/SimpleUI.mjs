import htm from "/common/htm.module.js";
import {
    fetchHead,
    getJson,
    packAction,
    sequencedTapos,
    signAndPushTransactionToBlock,
} from "/common/common-lib.js";

await import("/common/react.production.min.js");
await import("/common/react-dom.production.min.js");
const html = htm.bind(React.createElement);

const service = await getJson("/common/thisservice");
const actionTemplates = await getJson("/action_templates");

async function pushTransaction(transaction, keys, addMsg, clearMsg) {
    try {
        clearMsg();
        transaction.actions = await Promise.all(
            transaction.actions.map(async (action) => {
                console.log(action);
                addMsg(`packing ${action.method}...`);
                action = await packAction(null, action);
                addMsg("rawData: " + action.rawData);
                return action;
            })
        );
        addMsg("getting tapos");
        // The header is made HERE, when the transaction is pushed, from
        // the node's head block (gofractally/psibase#2512): a person
        // filled the form in and pressed, so it is SEQUENCED. Its
        // sequence, the head's time in seconds or one above the last this
        // page signed for the first action's sender, travels in
        // `expiration`; it is good for 120 blocks. This computer's clock
        // is not read. The head is read ONCE (doc/consensus/claims.md,
        // section 8): the header names its block, the budget for the
        // keys' proofs is counted in its pair, and the keys sign for its
        // block. (Every member of the tapos must be sent. The time or
        // sequence and the flags the text gives are kept: whoever writes
        // a header by hand means them. The block's index and the budget
        // are the head's: the signer writes them.)
        const head = await fetchHead();
        const { sequence, ...tapos } = sequencedTapos(
            head,
            transaction.actions[0].sender,
            keys.length
        );
        transaction.tapos = { ...tapos, ...transaction.tapos };
        addMsg(`sequence ${sequence} of ${transaction.actions[0].sender}`);
        const reply = await signAndPushTransactionToBlock("", transaction, keys, head);
        addMsg(`\nIn block ${reply.block?.number}\n`);
        addMsg(JSON.stringify(reply.trace, null, 4));
    } catch (e) {
        console.error(e);
        addMsg("");
        addMsg(e.message);
        // The node refused it: which top-level action, and who refused.
        if (e.refusal && e.refusal.actionIndex !== undefined) {
            addMsg(
                `refused at action ${e.refusal.actionIndex + 1} (${e.refusal.service}::${e.refusal.method}), cause: ${e.refusal.cause}`
            );
        }
        if (e.trace) {
            addMsg("");
            addMsg("trace: " + JSON.stringify(e.trace, null, 4));
        }
    }
}

function useMsg() {
    const [msg, setMsg] = React.useState("");
    const [nonSignallingState] = React.useState({ msg: "" });
    const clearMsg = () => {
        nonSignallingState.msg = "";
        setMsg(nonSignallingState.msg);
    };
    const addMsg = (msg) => {
        nonSignallingState.msg += msg + "\n";
        setMsg(nonSignallingState.msg);
    };
    return { msg, addMsg, clearMsg };
}

function ActionButtons({ setTrx }) {
    return Object.entries(actionTemplates).map(([method, data]) => {
        const onClick = (e) => {
            setTrx(
                JSON.stringify(
                    {
                        // (No header: it is made when the transaction is
                        // pushed, from the node's head block.)
                        actions: [
                            {
                                sender: service,
                                service,
                                method,
                                data,
                            },
                        ],
                    },
                    null,
                    4
                )
            );
        };
        return html`<button onClick=${onClick}>${method}</button>`;
    });
}

function App() {
    const [trx, setTrx] = React.useState("");
    const [keys, setKeys] = React.useState("");
    const { msg, addMsg, clearMsg } = useMsg();
    const pushTrx = (e) =>
        pushTransaction(
            JSON.parse(trx),
            keys
                .split("\n")
                .map((s) => s.trim())
                .filter((s) => s),
            addMsg,
            clearMsg
        );
    return html`<div>
        <h1>${service}</h1>
        <h2>Transaction</h2>
        <div><${ActionButtons} setTrx=${setTrx} /></div>
        <textarea
            rows="20"
            cols="80"
            value=${trx}
            onChange=${(e) => setTrx(e.target.value)}
        ></textarea>
        <h3>Private Keys</h3>
        <textarea
            rows="3"
            cols="80"
            value=${keys}
            onChange=${(e) => setKeys(e.target.value)}
        ></textarea>
        <div>
            <button onClick=${pushTrx}>Push Transaction</button>
        </div>
        <h2>Messages</h2>
        <pre style=${{ border: "1px solid" }}><code>${msg}</code></pre>
    </div>`;
}

const root = ReactDOM.createRoot(document.getElementById("root"));
root.render(html`<${App} />`);
