function(add suffix)
    # The service that runs is the Rust one (service-rs), which the package
    # carries. Its C++ build, src/Producers.cpp, is out of the build: it
    # reads a claim's first member as an account, and a claim names its
    # code by the code's hash. Nothing of C++ is built in this folder but
    # the test of the package (test/).
endfunction(add)

add_subdirectory(test)

conditional_add()
