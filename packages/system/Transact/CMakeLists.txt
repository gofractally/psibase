function(add suffix)
    add_system_service("${suffix}" Transact src/Transact.cpp)
    # Stack: 16 KiB, twice the default for services (8 KiB).
    #
    # The stack is first in the module's memory (--stack-first, for every
    # service: libraries/psibase/CMakeLists.txt), so running out of it is a
    # trap ("out of bounds memory access") and never a silent overwrite of
    # the service's data.
    #
    # What the service needs was measured on a node, by lowering the initial
    # stack pointer of the built module until its deepest path trapped: a
    # transaction pushed over HTTP (run through execTrx, behind the
    # dispatcher) whose sender's authority is delegated to the producers.
    #   - before Producer and Consensus each gained a member
    #     (gofractally/psibase#2399):            8176 bytes of the 8192
    #   - with the two members:                  8320 bytes, a trap at 8 KiB
    #   - and with the status row's copies taken out of the transaction's
    #     frame (saveEventMerkleRoot in src/Transact.cpp), as it is now:
    #                                            6400 bytes
    # So the service fits the default again, with 1792 bytes to spare, and
    # this line could go. It stays because the 16 bytes that were to spare
    # before went unnoticed until a type grew: the module starts with 3 pages
    # either way. test/Transact-test.cpp has the transaction as a test.
    # (Given as a library so that it comes after the default on the link
    # line, where the last one counts.)
    target_link_libraries(Transact${suffix} PUBLIC -Wl,-z,stack-size=16384)
    add_system_service_full_malloc("${suffix}" RTransact src/RTransact.cpp)
endfunction(add)

conditional_add()

add_subdirectory(test)
