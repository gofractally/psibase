add_user_test(Explorer Explorer-test.cpp)

add_user_test(Explorer-plugin-texts Explorer-plugin-texts-test.cpp)
foreach(suffix "" "-debug")
    if(TARGET Explorer-plugin-texts-test${suffix})
        target_compile_definitions(Explorer-plugin-texts-test${suffix} PRIVATE
            EXPLORER_PLUGIN_TEXTS="${CMAKE_CURRENT_SOURCE_DIR}/../client-plugin/tests/texts")
    endif()
endforeach()

set(CMAKE_EXPORT_COMPILE_COMMANDS on)
