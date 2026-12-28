# A project with no language, so that no compiler is looked for: what
# cmake/WasmDeps.cmake leaves in the cache of a build directory from one
# cmake run to the next. It makes nothing but its own build directory.
# run.cmake configures it.
#
#   cmake -S made-up-project -B <build directory> -DTREE=<source tree>
#         [-DPSIBASE_WASM_DEPS_JOBS=<value>]
cmake_minimum_required(VERSION 3.16.3)
project(made-up NONE)

include(${TREE}/cmake/WasmDeps.cmake)
message("folder=[${PSIBASE_WASM_DEPS_DIR}]")
message("jobs=[${PSIBASE_WASM_DEPS_JOBS}]")
