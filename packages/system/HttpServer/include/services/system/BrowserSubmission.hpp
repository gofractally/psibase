#pragma once

namespace SystemService::http_detail
{
   template <typename Request, typename Sibling>
   bool maySubmit(const Request& req, bool proxied, bool unknownRoot, Sibling from)
   {
      if (proxied)
         return false;
      auto origin = req.getHeader("origin");
      if (!origin)
      {
         // Node's fetch sends a lone Sec-Fetch-Mode: cors even without a document.
         // All clients still need valid chain proofs.
         auto mode = req.getHeader("sec-fetch-mode");
         return (!mode || *mode == "cors") && !req.getHeader("sec-fetch-site") &&
                !req.getHeader("sec-fetch-dest") && !req.getHeader("referer");
      }
      // Only match sibling origins on a recognized network. The operator console can bootstrap the dock.
      return !unknownRoot && (*origin == from("supervisor") || *origin == from("x-admin"));
   }
}
