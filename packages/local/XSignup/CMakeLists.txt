# The service's own pages (ui/src) are part of its code: they are served by
# the service itself, with its headers, on every node that has the service.
# They are plain files and need no build of their own: their text is written
# into a header here, when the build is configured.
set(XSIGNUP_UI ${CMAKE_CURRENT_SOURCE_DIR}/ui/src)
set(XSIGNUP_PAGES "// Generated from packages/local/XSignup/ui/src by CMake.\n#pragma once\n#include <string_view>\nnamespace SignupPages\n{\n")
foreach(page index.html ready.html how.js ready.js common.js signup.css)
    file(READ ${XSIGNUP_UI}/${page} content)
    if(content MATCHES "\\)__page__\"")
        message(FATAL_ERROR "${page} holds the delimiter its text is written between")
    endif()
    string(MAKE_C_IDENTIFIER ${page} id)
    string(APPEND XSIGNUP_PAGES "   inline constexpr std::string_view ${id} = R\"__page__(${content})__page__\";\n")
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${XSIGNUP_UI}/${page})
endforeach()
string(APPEND XSIGNUP_PAGES "}  // namespace SignupPages\n")
file(WRITE ${CMAKE_CURRENT_BINARY_DIR}/SignupPages.hpp.new "${XSIGNUP_PAGES}")
# Written only when it differs, so that nothing is compiled again for nothing.
configure_file(${CMAKE_CURRENT_BINARY_DIR}/SignupPages.hpp.new
               ${CMAKE_CURRENT_BINARY_DIR}/generated/SignupPages.hpp COPYONLY)

function(add suffix)
    add_local_service("${suffix}" XSignup src/XSignup.cpp)
    target_link_libraries(XSignup${suffix} PUBLIC Spki${suffix})
    target_include_directories(XSignup${suffix} PRIVATE ${CMAKE_CURRENT_BINARY_DIR}/generated)
endfunction(add)

conditional_add()

add_subdirectory(test)

install(DIRECTORY include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")

set(CMAKE_EXPORT_COMPILE_COMMANDS on)
