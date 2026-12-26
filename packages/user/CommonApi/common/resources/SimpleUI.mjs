import htm from "/common/htm.module.js";
import { getJson } from "/common/common-lib.js";

await import("/common/react.production.min.js");
await import("/common/react-dom.production.min.js");
const html = htm.bind(React.createElement);

// What this page shows of a service under development: its name, and its
// actions, each with the template of its arguments. It takes no key, packs
// nothing, signs nothing and sends nothing: a transaction is sent from an
// app or from the command line.
const service = await getJson("/common/thisservice");
const actionTemplates = await getJson("/action_templates");

function Action({ method, data }) {
    return html`<section>
        <h3>${method}</h3>
        <pre style=${{ border: "1px solid" }}><code>${JSON.stringify(data, null, 4)}</code></pre>
    </section>`;
}

function App() {
    return html`<div>
        <h1>${service}</h1>
        <p>A transaction is sent from an app or from the command line.</p>
        <h2>Actions</h2>
        ${Object.entries(actionTemplates).map(
            ([method, data]) => html`<${Action} key=${method} method=${method} data=${data} />`
        )}
    </div>`;
}

const root = ReactDOM.createRoot(document.getElementById("root"));
root.render(html`<${App} />`);
