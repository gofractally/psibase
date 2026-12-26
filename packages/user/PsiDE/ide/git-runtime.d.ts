// Compiler-supplied assets. The application snapshot excludes the SDK.
declare module "*/sdk/deps/common-lib.js" {
  export { clientPlugin } from "@psibase/common-lib";
  export const dock: {open(app: string, path: string): Promise<void>};
}
declare module "*/sdk/deps/react.js" {
  export {createElement, useEffect, useState, useRef} from "react";
}
declare module "*/sdk/deps/react-dom-client.js" {
  export {createRoot} from "react-dom/client";
}
declare module "*/live-query.mjs" {
  export const query: {
    request(variables: {github: boolean}): Uint8Array;
    read(answer: Uint8Array): {
      kind: string;
      data?: {user: string; repositories: string[]; github: string};
      errors: {message: string}[];
    };
  };
}
