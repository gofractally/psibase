import { usePluginFunctionMutation } from "@shared/hooks/plugin-function/use-plugin-function-mutation";
import { usePluginFunctionQuery } from "@shared/hooks/plugin-function/use-plugin-function-query";

import { AuthorizedGraphqlPlugin } from "./authorized-graphql-plugin";
import { callPluginFunction } from "./lib/call-plugin-function";
import { Plugin as Tokens } from "./tokens";

const tokens = new Tokens("tokens");

const invite = new AuthorizedGraphqlPlugin("invite");
const evaluation = new AuthorizedGraphqlPlugin("evaluation");

export {
    tokens,
    invite,
    evaluation,
    callPluginFunction,
    usePluginFunctionMutation,
    usePluginFunctionQuery,
};
