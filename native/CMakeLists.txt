enable_testing()

set(IS_NATIVE YES)
set(ROOT_SOURCE_DIR ${CMAKE_SOURCE_DIR})
set(ROOT_BINARY_DIR ${CMAKE_BINARY_DIR})

set(CMAKE_CXX_STANDARD 23)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS ON)

option(FORCE_COLORED_OUTPUT "Always produce colored output" TRUE)
if(${FORCE_COLORED_OUTPUT})
    if("${CMAKE_CXX_COMPILER_ID}" STREQUAL "GNU")
       add_compile_options(-fdiagnostics-color=always)
    elseif("${CMAKE_CXX_COMPILER_ID}" STREQUAL "Clang")
       add_compile_options(-fcolor-diagnostics)
    endif()
endif()

function(native_test N)
    add_test(
        NAME n-${N}
        WORKING_DIRECTORY ${ROOT_BINARY_DIR}
        COMMAND ./${N}
    )
endfunction()

function(add_wasm_test N)
endfunction()

function(native_and_wasm_test N)
    add_test(
        NAME n-${N}
        WORKING_DIRECTORY ${ROOT_BINARY_DIR}
        COMMAND ./${N}
    )
endfunction()

function(target_mapped_include_directories target type)
    target_include_directories(${target} ${type} ${ARGN})
endfunction()

set(Boost_USE_STATIC_LIBS ON)
find_package(Boost 1.72 CONFIG REQUIRED COMPONENTS program_options)
add_library(boost INTERFACE)
target_include_directories(boost INTERFACE ${Boost_INCLUDE_DIR})
target_link_libraries(boost INTERFACE ${Boost_LIBRARIES})

# psibase links PSIO (libraries/CMakeLists.txt) but does not install PSIO's
# native package. PSIO's project is added once, by the first
# psibase_acquire_dependency(psio), so this is set before every directory
# that could acquire it.
set(PSIBASE_PSIO_EXCLUDE_FROM_ALL ON)

# What external/ adds on the native side (the wasm engine, Catch2, rapidjson)
# is linked only by the node program written in C++ and its tests: without
# PSIBASE_BUILD_CPP_NODE (the top CMakeLists.txt) it is not configured, and
# libraries/ and programs/ leave their native C++ targets out too. PSIO is
# still acquired by libraries/: the wasm project and the Rust side read its
# source tree.
if(PSIBASE_BUILD_CPP_NODE)
    add_subdirectory(../external external)
endif()
add_subdirectory(../libraries libraries)

add_subdirectory(../packages packages)
add_subdirectory(../programs programs)
