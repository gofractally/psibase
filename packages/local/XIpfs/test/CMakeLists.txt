add_local_test(XIpfs XIpfs-test.cpp)

# The ids x-ipfs's uploader computes are the IPFS tools' (the vectors of
# packages/user/Ipfs/vectors, files of three levels included). No node.
find_package(Python3 COMPONENTS Interpreter)
if(Python3_FOUND)
    add_test(
        NAME XIpfs-ids
        COMMAND ${Python3_EXECUTABLE} ${CMAKE_CURRENT_SOURCE_DIR}/../../../user/Ipfs/vectors/xipfs-check.py
    )
    set_tests_properties(XIpfs-ids PROPERTIES TIMEOUT 600)
endif()
