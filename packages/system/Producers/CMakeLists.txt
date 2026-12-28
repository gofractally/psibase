function(add suffix)
    add_system_service("${suffix}" Producers src/Producers.cpp)
endfunction(add)

add_subdirectory(test)

conditional_add()
