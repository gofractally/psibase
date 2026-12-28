# One form per service (gofractally/psibase#3523).
#
# Thirteen system services are written twice: in C++ (src/<Name>.cpp of
# the service's folder under packages/system) and in Rust (service-rs
# beside it). A build packs ONE form of each and compiles no other. This
# file is the one place that says which: the main project includes it
# before any service is declared, and the wasm project includes it too.
#
#   psibase_service_form(<Name> DEFAULT <rust|cpp> CRATE <crate>
#                        PACKAGE <package> [REFUSED <why>...]
#                        [CPP_NODE_TESTS])
#
#   <Name>    the service's folder. Its C++ form is the module
#             <Name>.wasm, with the schema <Name>-schema.json, at the
#             top of the build folder (the wasm project builds them).
#   DEFAULT   the form a build packs when nothing else is said.
#   CRATE     the crate of the Rust form. Its module is <crate>.wasm,
#             with the schema <crate>.schema.json, in the target folder
#             of cargo_psibase_service (the top CMakeLists.txt).
#   PACKAGE   the package that carries the service.
#   REFUSED   the form that is not the default cannot be chosen, and
#             these words say why (several quoted pieces are read as one
#             sentence; no `;` in them, which ends a word for CMake).
#             Without it the other form can be chosen.
#   CPP_NODE_TESTS  the tests of the node program written in C++
#             (libraries/net/test) read the C++ module by its name and
#             have no fixture: with PSIBASE_BUILD_CPP_NODE that module
#             stays in the default build whatever form is packed (its
#             schema does not), as MockTransact.wasm does.
#
# No two forms write one file name: a C++ module is named for the folder
# and a Rust module for the crate, and no crate has a folder's name.
#
# THE OPTION. One cache variable for each service:
#
#   -DPSIBASE_FORM_<Name>=rust     or     -DPSIBASE_FORM_<Name>=cpp
#
# A value that is neither, a form that is refused, and an option that
# names no service of the list each stop the configure, with a line that
# names the service, the value and the reason. Nothing falls back to a
# default. A build folder keeps its values, as it keeps every option;
# while one of them is not the default, every configure prints one line
# that names each such service.
#
# A FORM THAT IS NOT THE DEFAULT IS ANOTHER PROGRAM. The figures and the
# modules kept in the tree (gas, sizes, hashes, the modules stored beside
# the node's tests) are those of the defaults, and so are the tests that
# hold to them.
#
# The query service of the package Producers, r-producers
# (packages/system/Producers/query-service), is not an entry: it has a
# Rust form only and is built whatever these options say. Its crate
# depends on the crate of the Rust form of Producers, which is the form
# of Producers every build packs (the C++ form is refused, below).
#
# tools/build-time/check-service-forms.py holds a configured build to
# this file (the ctest entry one-form-per-service), and
# tools/build-time/test/test_service_forms.py the option to what is
# written here.

set(PSIBASE_SERVICE_FORMS)
set(PSIBASE_SERVICE_FORMS_CPP_NODE_TESTS)

function(psibase_service_form name)
    cmake_parse_arguments(PARSE_ARGV 1 ARG "CPP_NODE_TESTS" "DEFAULT;CRATE;PACKAGE" "REFUSED")
    if(ARG_UNPARSED_ARGUMENTS OR NOT ARG_DEFAULT MATCHES "^(rust|cpp)$"
       OR NOT ARG_CRATE OR NOT ARG_PACKAGE)
        message(FATAL_ERROR
            "psibase_service_form(${name}): DEFAULT <rust|cpp> CRATE <crate> PACKAGE <package> "
            "[REFUSED <why>...] [CPP_NODE_TESTS]")
    endif()
    list(JOIN ARG_REFUSED " " refused)
    set(PSIBASE_SERVICE_FORMS ${PSIBASE_SERVICE_FORMS} ${name} PARENT_SCOPE)
    set(PSIBASE_FORM_DEFAULT_${name} ${ARG_DEFAULT} PARENT_SCOPE)
    set(PSIBASE_FORM_CRATE_${name} ${ARG_CRATE} PARENT_SCOPE)
    set(PSIBASE_FORM_PACKAGE_${name} ${ARG_PACKAGE} PARENT_SCOPE)
    set(PSIBASE_FORM_REFUSED_${name} "${refused}" PARENT_SCOPE)
    if(ARG_CPP_NODE_TESTS)
        set(PSIBASE_SERVICE_FORMS_CPP_NODE_TESTS
            ${PSIBASE_SERVICE_FORMS_CPP_NODE_TESTS} ${name} PARENT_SCOPE)
    endif()
endfunction()

# THE LIST. A Rust form can be chosen where its crate is whole (the
# actions and the rows of the C++ form) and packing it is naming its
# module. A C++ form can be chosen where it has every action of the Rust
# form and the node takes its module.

psibase_service_form(Accounts DEFAULT cpp CRATE accounts-service PACKAGE AccountsService)

psibase_service_form(AuthAny DEFAULT cpp CRATE auth-any-service PACKAGE AuthAny)

psibase_service_form(AuthDelegate DEFAULT cpp CRATE auth-delg-service
    PACKAGE AuthDelegateService)

psibase_service_form(AuthNone DEFAULT cpp CRATE auth-none-service PACKAGE AuthNone)

psibase_service_form(AuthSig DEFAULT rust CRATE auth-sig-service PACKAGE AuthSigService
    REFUSED "the C++ form stores a key with the account of its checker and takes a claim by"
            "that account, where a claim names the id of the checker's code: the Rust form"
            "stores and holds that code, and the query service RAuthSig reads its rows")

psibase_service_form(CpuLimit DEFAULT cpp CRATE cpu-limit-service PACKAGE CpuLimit)

psibase_service_form(Db DEFAULT cpp CRATE db-service PACKAGE Db)

psibase_service_form(Producers DEFAULT rust CRATE producers-service PACKAGE Producers
    REFUSED "the C++ form has no action propose, vote, withdraw, takeKey, setCard or"
            "nameRelease, and no document of UI events, which the package carries")

psibase_service_form(SetCode DEFAULT rust CRATE setcode-service PACKAGE SetCode
    REFUSED "the C++ form has no action holdCode, releaseCode, setEntry or authEntry")

psibase_service_form(Transact DEFAULT cpp CRATE transact-service PACKAGE TransactService)

psibase_service_form(VerifyBls DEFAULT rust CRATE verify-bls-service PACKAGE VerifyBls)

psibase_service_form(VerifyK1 DEFAULT rust CRATE verify-k1-service PACKAGE VerifyK1
    CPP_NODE_TESTS)

psibase_service_form(VerifyR1 DEFAULT rust CRATE verify-r1-service PACKAGE VerifyR1
    CPP_NODE_TESTS
    REFUSED "the C++ form holds a float type (in what it links of Botan), and the node"
            "refuses a claim that names such code (gofractally/psibase#3410)")

# Stops the configure with ONE line. (CMake breaks the words of an error
# into lines of its own length, except where a line begins with a blank.)
function(_psibase_service_form_stop)
    # (argument by argument: a `;` in one of them, a value's own, stays)
    set(line "")
    math(EXPR last "${ARGC} - 1")
    foreach(at RANGE ${last})
        string(APPEND line "${ARGV${at}}")
    endforeach()
    message(FATAL_ERROR " ${line}")
endfunction()

# THE OPTION: read, and held to the list. Sets PSIBASE_CPP_FORM_SERVICES
# and PSIBASE_RUST_FORM_SERVICES (the services by the form the build
# packs) and PSIBASE_SERVICE_FORM_ARGS (every value as -D<option>=<value>:
# the main project configures the wasm project with them).
function(_psibase_read_service_forms)
    set(cpp)
    set(rust)
    set(arguments)
    set(not_default)
    foreach(name IN LISTS PSIBASE_SERVICE_FORMS)
        set(default ${PSIBASE_FORM_DEFAULT_${name}})
        set(PSIBASE_FORM_${name} ${default} CACHE STRING
            "The form of ${name} that the build packs: rust or cpp (cmake/ServiceForms.cmake)")
        set_property(CACHE PSIBASE_FORM_${name} PROPERTY STRINGS rust cpp)
        set(form "${PSIBASE_FORM_${name}}")
        if(NOT form MATCHES "^(rust|cpp)$")
            _psibase_service_form_stop(
                "PSIBASE_FORM_${name} is '${form}': the form of ${name} is rust or cpp "
                "(the default is ${default}; cmake/ServiceForms.cmake)")
        endif()
        if(NOT form STREQUAL default)
            if(PSIBASE_FORM_REFUSED_${name})
                _psibase_service_form_stop(
                    "PSIBASE_FORM_${name} is '${form}': that form of ${name} is refused: "
                    "${PSIBASE_FORM_REFUSED_${name}} (cmake/ServiceForms.cmake)")
            endif()
            list(APPEND not_default "${name}=${form}")
        endif()
        list(APPEND ${form} ${name})
        list(APPEND arguments -DPSIBASE_FORM_${name}=${form})
    endforeach()

    # An option that names no service of the list would be a choice that
    # nothing reads.
    get_cmake_property(cached CACHE_VARIABLES)
    foreach(variable IN LISTS cached)
        if(variable MATCHES "^PSIBASE_FORM_(.*)$")
            set(named ${CMAKE_MATCH_1})
            if(NOT named IN_LIST PSIBASE_SERVICE_FORMS)
                list(JOIN PSIBASE_SERVICE_FORMS " " listed)
                _psibase_service_form_stop(
                    "${variable} is '${${variable}}': ${named} is no service with two forms "
                    "(cmake/ServiceForms.cmake lists them: ${listed})")
            endif()
        endif()
    endforeach()

    # (said once: the wasm project is configured with the same values)
    if(not_default AND NOT DEFINED IS_WASM)
        list(JOIN not_default " " not_default)
        message(STATUS
            "service forms that are not the default: ${not_default} "
            "(the figures and the modules kept in the tree are those of the defaults)")
    endif()
    set(PSIBASE_CPP_FORM_SERVICES ${cpp} PARENT_SCOPE)
    set(PSIBASE_RUST_FORM_SERVICES ${rust} PARENT_SCOPE)
    set(PSIBASE_SERVICE_FORM_ARGS ${arguments} PARENT_SCOPE)
endfunction()
_psibase_read_service_forms()
