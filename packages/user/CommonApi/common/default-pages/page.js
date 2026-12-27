// Served on any account subdomain without a page, so the account and network are taken from the URL.
const [account, ...rootLabels] = location.hostname.split(".");
const rootHost = rootLabels.join(".");
const port = location.port ? `:${location.port}` : "";

const siblingUrl = (subdomain, path = "/") =>
    `${location.protocol}//${subdomain}.${rootHost}${port}${path}`;

// The account's site folder in the Files app (the `ipfs` service): a file
// put there is served at this address. Built from this page's own address
// and nothing else.
const filesUrl = siblingUrl("ipfs", `/@${account}/site/`);

const links = {
    // The network's front page: on the base system the dock, `home`, the
    // address the page library gives as the way back.
    home: siblingUrl("home"),
    docs: siblingUrl("docs", "/development/"),
};

const graphql = async (service, query) => {
    // Asked through this page's own host: a page may not ask another
    // app's host directly (gofractally/psibase#2328).
    const res = await fetch(`/proxy/${service}/graphql`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ query }),
    });
    if (!res.ok) throw new Error(`${service} query failed: ${res.status}`);
    const { data, errors } = await res.json();
    if (errors) throw new Error(errors[0].message);
    return data;
};

const forEachMatch = (selector, apply) =>
    document.querySelectorAll(selector).forEach(apply);

document.title = `${account} · ${document.title}`;
forEachMatch("[data-account]", (el) => (el.textContent = account));
forEachMatch("[data-link]", (el) => {
    if (links[el.dataset.link]) el.href = links[el.dataset.link];
});

graphql("branding", "{ networkName }")
    .then(({ networkName }) => {
        if (!networkName) return;
        forEachMatch("[data-network]", (el) => {
            el.textContent = networkName;
            el.hidden = false;
        });
    })
    .catch(console.warn);

// The way to publish is shown where this network has the Files app. (A
// link without an address is plain text.)
graphql(
    "packages",
    '{ installed(ge: {name: "Ipfs", owner: ""}, first: 1) { edges { node { name } } } }',
)
    .then(({ installed }) => {
        if (installed.edges[0]?.node.name !== "Ipfs") return;
        links.files = filesUrl;
        forEachMatch('[data-link="files"]', (el) => (el.href = filesUrl));
        forEachMatch("[data-files]", (el) => (el.hidden = false));
    })
    .catch(console.warn);
