// The content-id code of the tree, and no second one: common-lib's cid.ts.
// Node (22.18 or later) reads the TypeScript file as it is. The proof's
// server answers this same address with that file's types stripped, so the
// page runs the same lines.
export * from "../../../CommonApi/common/packages/common-lib/src/cid.ts";
