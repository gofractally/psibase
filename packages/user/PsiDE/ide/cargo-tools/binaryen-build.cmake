# Use upstream 133 sources and all service optimization passes. Precompile
# common headers for this maintainer build only.
cmake_language(DEFER CALL target_precompile_headers binaryen PRIVATE
  "${CMAKE_CURRENT_SOURCE_DIR}/src/wasm.h"
  "${CMAKE_CURRENT_SOURCE_DIR}/src/wasm-builder.h"
  "${CMAKE_CURRENT_SOURCE_DIR}/src/pass.h")

# No DWARF in the release pipeline. Keep the LLVM support for the Binaryen
# suffix tree used by Outlining even when the full DWARF library is disabled.
set_property(SOURCE
  src/passes/Outlining.cpp src/passes/MergeSimilarFunctions.cpp
  src/support/suffix_tree.cpp src/support/suffix_tree_node.cpp
  third_party/llvm-project/SmallVector.cpp third_party/llvm-project/ErrorHandling.cpp
  APPEND PROPERTY COMPILE_OPTIONS "-I${CMAKE_CURRENT_SOURCE_DIR}/third_party/llvm-project/include")
set_property(SOURCE
  third_party/llvm-project/SmallVector.cpp third_party/llvm-project/ErrorHandling.cpp
  PROPERTY SKIP_PRECOMPILE_HEADERS ON)
cmake_language(DEFER CALL target_sources binaryen PRIVATE
  third_party/llvm-project/SmallVector.cpp third_party/llvm-project/ErrorHandling.cpp
  "${CMAKE_CURRENT_BINARY_DIR}/wasi-no-flock.cpp")

# Upstream fuzz statistics reference a POSIX file lock. WASI has no flock.
# The optimizer gets a fresh private filesystem and never runs fuzzing.
file(WRITE "${CMAKE_CURRENT_BINARY_DIR}/wasi-no-flock.cpp"
  "#include <cerrno>\nextern \"C\" int flock(int, int) { errno = ENOSYS; return -1; }\n")
