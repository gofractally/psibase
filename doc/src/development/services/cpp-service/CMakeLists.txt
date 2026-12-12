# An example is configured once and built at every build.
#
# It is not `DEPENDS wasm`: that makes every step of the example run again
# whenever wasm has been built, and wasm is built at every build, so each
# build configured the three examples again. Instead the example is built
# after wasm (add_dependencies), and its configure step runs again when the
# arguments it is configured with change (psidk-cmake-args, which the wasm
# project writes when it is configured, and only when its text changes).
# What changes in the libraries, their headers and the files that
# find_package(psibase) reads is found by the example's own build, which is
# why that runs always.
function(build_example name)
    ExternalProject_Add(
        ${name}
        SOURCE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/${name}
        CONFIGURE_COMMAND bash -c "cmake `${CMAKE_CURRENT_BINARY_DIR}/../psidk-cmake-args` ${CMAKE_CURRENT_SOURCE_DIR}/${name}"
        BUILD_COMMAND cmake --build .
        BUILD_ALWAYS 1
        INSTALL_COMMAND ""
    )
    add_dependencies(${name} wasm)
    ExternalProject_Add_StepDependencies(${name} configure
        ${CMAKE_CURRENT_BINARY_DIR}/../psidk-cmake-args)
endfunction()

build_example(basic)
build_example(calling)
build_example(minimal-ui)
