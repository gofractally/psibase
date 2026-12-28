# Which directory cmake/WasmDeps.cmake keeps the wasm libraries in, and how
# many jobs it gives the build of one, for the values and the environment it
# is started with. It makes nothing. run.cmake starts it.
#
#   cmake -DTREE=<source tree> [-DPSIBASE_WASM_DEPS_DIR=<value>]
#         [-DPSIBASE_WASM_DEPS_JOBS=<value>] -P folder.cmake
cmake_minimum_required(VERSION 3.16.3)

include(${TREE}/cmake/WasmDeps.cmake)
message("folder=[${PSIBASE_WASM_DEPS_DIR}]")
message("jobs=[${PSIBASE_WASM_DEPS_JOBS}]")
