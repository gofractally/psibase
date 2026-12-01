function(add suffix)
    add_library(events-common${suffix} OBJECT src/types.cpp src/eventKeys.cpp src/SchemaCache.cpp)
    target_link_libraries(events-common${suffix} PUBLIC services_system${suffix} services_user${suffix} psibase-service-base${suffix})

    add_user_service("${suffix}" Events src/EventConfig.cpp)
    target_link_libraries(Events${suffix} PRIVATE events-common${suffix})
    add_user_service_full_malloc("${suffix}" EventIndex src/EventIndex.cpp)
    target_link_libraries(EventIndex${suffix} PRIVATE events-common${suffix})
    # The reader gives back what it allocates: a query comes to many rows,
    # and with the allocator that never frees, every row it came to (its
    # record, what it was decoded into, SQLite's own values) stayed until
    # the query ended or the service's memory was gone.
    add_user_service_full_malloc("${suffix}" REvents src/REvents.cpp)
    target_link_libraries(REvents${suffix} PRIVATE sqlite3 events-common${suffix})
endfunction(add)

conditional_add()

add_subdirectory(test)
