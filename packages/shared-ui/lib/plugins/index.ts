import { usePluginFunctionMutation } from "@shared/hooks/plugin-function/use-plugin-function-mutation";
import { usePluginFunctionQuery } from "@shared/hooks/plugin-function/use-plugin-function-query";

import { AuthorizedGraphqlPlugin } from "./authorized-graphql-plugin";
import { callPluginFunction } from "./lib/call-plugin-function";
import { Plugin as Packages } from "./packages";
import { Plugin as Tokens } from "./tokens";

const packages = new Packages("packages");
const tokens = new Tokens("tokens");

const invite = new AuthorizedGraphqlPlugin("invite");
const evaluation = new AuthorizedGraphqlPlugin("evaluation");
const sites = new AuthorizedGraphqlPlugin("sites");
const registry = new AuthorizedGraphqlPlugin("registry");
const setcode = new AuthorizedGraphqlPlugin("setcode");
const transact = new AuthorizedGraphqlPlugin("transact");

export {
    packages,
    tokens,
    invite,
    evaluation,
    sites,
    registry,
    setcode,
    transact,
    callPluginFunction,
    usePluginFunctionMutation,
    usePluginFunctionQuery,
};
