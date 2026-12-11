function(add suffix)
    add_system_service_full_malloc("${suffix}" HttpServer src/HttpServer.cpp)
    # The GraphQL-to-pql compiler and the reader of pql answers (psio's
    # client), for http's virtual /graphql. A service has 8 KiB of stack
    # unless it says otherwise; a compiler that descends a query (64 levels
    # in the parser, 32 selection sets) and psio's introspection need more:
    # the introspection of a small schema ran out of the 8 KiB.
    add_system_service_full_malloc("${suffix}" GraphqlProxy src/GraphqlProxy.cpp)
    target_link_libraries(GraphqlProxy${suffix} PUBLIC -Wl,-z,stack-size=524288)
    add_system_service("${suffix}" RHttpServer src/RHttpServer.cpp)
endfunction(add)

conditional_add()
