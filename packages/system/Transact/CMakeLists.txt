function(add suffix)
    add_system_service("${suffix}" Transact src/Transact.cpp)
    # Stack: 16 KiB, twice the default for services (8 KiB). With 8 KiB the
    # service ran out of stack while executing a transaction on a node (the
    # stack is first in memory, so that is a trap, "out of bounds memory
    # access"), once Producer and Consensus each gained a member
    # (gofractally/psibase#2399): its deepest path keeps several copies of the
    # status row, which holds up to four consensus records, in frames of 2.6
    # and 2.3 KiB, and was within about 200 bytes of the 8 KiB before that.
    # The module still starts with 3 pages. (Given as a library so that it
    # comes after the default on the link line, where the last one counts.)
    target_link_libraries(Transact${suffix} PUBLIC -Wl,-z,stack-size=16384)
    add_system_service_full_malloc("${suffix}" RTransact src/RTransact.cpp)
endfunction(add)

conditional_add()

add_subdirectory(test)
