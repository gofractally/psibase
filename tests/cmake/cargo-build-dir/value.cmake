# What cmake/CargoBuildDir.cmake makes of a value of PSIBASE_CARGO_BUILD_DIR.
# It makes nothing. run.cmake starts it.
#
#   cmake -DTREE=<source tree> [-DPSIBASE_CARGO_BUILD_DIR=<value>] -P value.cmake
cmake_minimum_required(VERSION 3.16.3)

include(${TREE}/cmake/CargoBuildDir.cmake)
message("directory=[${PSIBASE_CARGO_BUILD_DIR}]")
