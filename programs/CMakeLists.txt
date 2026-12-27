# The programs written in C++: the node, its tester and the snapshot tools
# the tester runs. They are configured only with PSIBASE_BUILD_CPP_NODE (the
# top CMakeLists.txt). psinode/ is entered either way: it also registers the
# tests of the Python helpers that start no node, which do not need them.
if(DEFINED IS_NATIVE)
    if(PSIBASE_BUILD_CPP_NODE)
        add_subdirectory(psitest)
    endif()
    add_subdirectory(psinode)
endif()
if(DEFINED IS_WASM AND PSIBASE_BUILD_CPP_NODE)
    add_subdirectory(snapshot)
endif()
