#pragma once

#include <psibase/Rpc.hpp>

#include <functional>
#include <optional>

// THE HAND-OVER OF THE PRODUCER'S ACCOUNT to a person's keys: the routes
// under /handover/. See Handover.cpp.
namespace LocalService::Handover
{
   /// The routes under /handover/. `authorized` says whether the request
   /// passes x-admin's admin check; it is asked for every route but
   /// /handover/pending, which is open to anybody. Nothing: the admin
   /// check's own refusal is the answer.
   std::optional<psibase::HttpReply> serve(const psibase::HttpRequest&  req,
                                           const std::function<bool()>& authorized);
}  // namespace LocalService::Handover
