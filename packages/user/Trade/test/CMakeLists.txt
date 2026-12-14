add_user_test(Trade src/Trade-test.cpp src/Wire-test.cpp src/Chain-test.cpp)

# Not a part of `trade`: the tests' stand-in that makes index requests
# (test/src/Probe.hpp)
if(BUILD_RELEASE_WASM)
    add_executable(TradeProbe src/Probe.cpp)
    target_include_directories(TradeProbe PUBLIC ../include)
    target_link_libraries(TradeProbe PUBLIC services_system services_user psibase-service-simple-malloc)
    set_target_properties(TradeProbe PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
endif()

set(CMAKE_EXPORT_COMPILE_COMMANDS on)
add_user_test(TradeDriver src/TradeDriver.cpp)
