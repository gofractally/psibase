# Which directory cmake/WasmDeps.cmake keeps the wasm libraries in, for the
# value and the environment it is started with. It makes nothing. run.cmake
# starts it.
#
#   cmake -DTREE=<source tree> [-DPSIBASE_WASM_DEPS_DIR=<value>] -P folder.cmake
cmake_minimum_required(VERSION 3.16.3)

include(${TREE}/cmake/WasmDeps.cmake)
message("folder=[${PSIBASE_WASM_DEPS_DIR}]")
