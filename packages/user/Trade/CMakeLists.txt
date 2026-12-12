function(add suffix)
    add_user_service("${suffix}" Trade src/Trade.cpp)
    add_user_service("${suffix}" RTrade src/RTrade.cpp)
    add_user_service("${suffix}" TradeIndex src/TradeIndex.cpp)
endfunction(add)

conditional_add()

add_subdirectory(test)

set(CMAKE_EXPORT_COMPILE_COMMANDS on)
