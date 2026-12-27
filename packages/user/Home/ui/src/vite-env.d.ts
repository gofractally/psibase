/// <reference types="vite/client" />

// A live query prepared when the page is built (pql-prepared.vite.ts).
declare module "*.graphql" {
    const artifact: import("../../../../../external/psio/js/src/pql-prepared").PqlArtifact;
    export default artifact;
}
