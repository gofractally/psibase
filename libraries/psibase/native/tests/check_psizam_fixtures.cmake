# Reassembles the psizam test fixtures and compares them with the checked-in
# modules. Run by the PsizamFixtureTests test.
file(MAKE_DIRECTORY "${WORK_DIR}")
# The memory16 fixture writes its custom section as an annotation
# ((@custom ...)). A wabt that does not read annotations unless it is told to
# (1.0.39 does not) has the option --enable-annotations; one that reads them
# by default (1.0.42 does) no longer knows that option and refuses it. So
# the tool is asked which it is.
execute_process(COMMAND "${WAT2WASM}" --help OUTPUT_VARIABLE wat2wasm_help ERROR_VARIABLE wat2wasm_help)
set(annotations)
if(wat2wasm_help MATCHES "--enable-annotations")
    set(annotations --enable-annotations)
endif()
foreach(fixture policy service memory16-service debug-service index-service index-root-service
        index-call-service index-sequence-service
        callback-transact callback-says-ok callback-aborts-no callback-aborts-theirs
        callback-aborts-mine callback-told-aborts callback-told-returns callback-goeson
        callback-traps called-services-probe idle-service)
    set(built "${WORK_DIR}/psizam-${fixture}.wasm")
    # The debugging tests look for the service's function names.
    set(names)
    if(fixture STREQUAL "debug-service")
        set(names --debug-names)
    endif()
    execute_process(
        COMMAND "${WAT2WASM}" ${annotations} ${names} "${SOURCE_DIR}/psizam-${fixture}.wat"
                -o "${built}"
        RESULT_VARIABLE result)
    if(NOT result EQUAL 0)
        message(FATAL_ERROR "wat2wasm failed on psizam-${fixture}.wat")
    endif()
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -E compare_files "${built}" "${SOURCE_DIR}/psizam-${fixture}.wasm"
        RESULT_VARIABLE result)
    if(NOT result EQUAL 0)
        message(FATAL_ERROR
            "psizam-${fixture}.wasm does not match psizam-${fixture}.wat; reassemble it with "
            "wat2wasm ${annotations} ${names} psizam-${fixture}.wat -o psizam-${fixture}.wasm")
    endif()
endforeach()
