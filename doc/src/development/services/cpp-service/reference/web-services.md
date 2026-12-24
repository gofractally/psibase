# C++ Web Services

## Registration

Services which wish to serve HTTP requests need to register using the [SystemService::HttpServer] service's [SystemService::HttpServer::registerServer] action. This is usually done by setting the `SERVER` option of `psibase_package` in `CMakeLists.txt` to add this action to the package installation process.

A service doesn't have to serve HTTP requests itself; it may delegate this to another service during registration.

## HTTP Interfaces

Services which serve HTTP implements this interface:

- [psibase::ServerInterface] (required)
  - [psibase::HttpRequest]
  - [psibase::HttpReply]

{{#cpp-doc ::psibase::ServerInterface}}
{{#cpp-doc ::psibase::HttpRequest}}
{{#cpp-doc ::psibase::HttpReply}}

## Helpers

These help implement basic functionality:

- [psibase::serveSimpleUI]
- [psibase::serveActionTemplates]
- [psibase::servePackAction]
- [psibase::serveGraphQL]
- [psibase::servePql]
- [psibase::IndexView]
  - [psibase::IndexArgs]
  - [psibase::WithBlockContext]
- [psibase::EventQuery]

Here's a common pattern for using these functions:

```c++
std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest request)
{
   if (auto result = psibase::serveActionTemplates<ExampleService>(request))
      return result;

   if (auto result = psibase::servePackAction<ExampleService>(request))
      return result;

   if (request.method == "GET" && request.target == "/")
   {
      static const char helloWorld[] = "Hello World";
      return psibase::HttpReply{
            .contentType = "text/plain",
            .body        = {helloWorld, helloWorld + strlen(helloWorld)},
      };
   }

   return std::nullopt;
}
```

A service that answers GraphQL answers pql (the same queries compiled against the schema the service publishes, answered in binary) with one more call and the same reflected query object. `servePql` is in its own header, `<psibase/servePql.hpp>`:

```c++
std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest request)
{
   if (auto result = psibase::servePql(request, Query{}))
      return result;
   if (auto result = psibase::serveGraphQL(request, Query{}))
      return result;
   return std::nullopt;
}
```

{{#cpp-doc ::psibase::serveSimpleUI}}
{{#cpp-doc ::psibase::serveActionTemplates}}
{{#cpp-doc ::psibase::servePackAction}}
{{#cpp-doc ::psibase::serveGraphQL}}
{{#cpp-doc ::psibase::servePql}}
{{#cpp-doc ::psibase::IndexView}}
{{#cpp-doc ::psibase::IndexArgs}}
{{#cpp-doc ::psibase::WithBlockContext}}
{{#cpp-doc ::psibase::EventQuery}}
