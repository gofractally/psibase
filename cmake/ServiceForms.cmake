# One form per service (gofractally/psibase#3523).
#
# Thirteen system services are written twice: in C++ (src/<Name>.cpp of
# the service's folder under packages/system) and in Rust (service-rs
# beside it). A build packs ONE form of each and compiles no other. This
# file is the one place that says which: the main project includes it
# before any service is declared, and the wasm project includes it too.
#
#   psibase_service_form(<Name> DEFAULT <rust|cpp> CRATE <crate>
#                        PACKAGE <package>
#                        [REFUSED <why>... | CPP_NOT_BUILT <why>...]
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
#   CPP_NOT_BUILT  the C++ form is NOT IN THE BUILD, and these words say
#             why (read as those of REFUSED). Its source is kept in the
#             tree and no target of any build compiles it: no module,
#             not with the tests either, and no schema. It cannot be
#             chosen, and a target declared for it stops the configure
#             (psibase_service_form_cpp_place, below). Only for a
#             service packed in its Rust form, and not with REFUSED (one
#             reason is said once) or CPP_NODE_TESTS.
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
# A value that is neither, a form that is refused, a C++ form that is not
# built, and an option that names no service of the list each stop the
# configure, with a line that names the service, the value and the reason.
# Nothing falls back to a default. A build folder keeps its values, as it
# keeps every option; while one of them is not the default, every
# configure prints one line that names each such service.
#
# WHAT A BUILD DOES WITH THE OTHER FORM. The form that is not packed is
# not part of the default build: no object, no module, no schema of it.
# The C++ module of such a form is built with the tests (the wasm
# project's target wasm-tests; psibase_cpp_form in wasm/CMakeLists.txt):
# tests give a chain that module by its name, and the form is then still
# compiled by some build. No schema is generated for it, since nothing
# would read one. A C++ form that the list says is not built
# (CPP_NOT_BUILT) is compiled by no build at all. The Rust module of a
# form that is not packed is not declared at all
# (psibase_service_form_module, below).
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
# of Producers every build packs (the C++ form is not built, below).
#
# tools/build-time/check-service-forms.py holds a configured build to
# this file (the ctest entry one-form-per-service), and
# tools/build-time/test/test_service_forms.py the option to what is
# written here.

set(PSIBASE_SERVICE_FORMS)
set(PSIBASE_SERVICE_FORMS_CPP_NODE_TESTS)
set(PSIBASE_SERVICE_FORMS_CPP_NOT_BUILT)

function(psibase_service_form name)
    cmake_parse_arguments(PARSE_ARGV 1 ARG "CPP_NODE_TESTS" "DEFAULT;CRATE;PACKAGE"
        "REFUSED;CPP_NOT_BUILT")
    list(JOIN ARG_REFUSED " " refused)
    list(JOIN ARG_CPP_NOT_BUILT " " not_built)
    string(STRIP "${refused}" refused)
    string(STRIP "${not_built}" not_built)
    # (a keyword with no words after it, or with empty ones, says nothing)
    set(no_words ${ARG_KEYWORDS_MISSING_VALUES})
    foreach(keyword REFUSED CPP_NOT_BUILT)
        if(DEFINED ARG_${keyword} AND "${ARG_${keyword}}" MATCHES "^[; ]*$")
            list(APPEND no_words ${keyword})
        endif()
    endforeach()
    if(ARG_UNPARSED_ARGUMENTS OR no_words OR NOT ARG_DEFAULT MATCHES "^(rust|cpp)$"
       OR NOT ARG_CRATE OR NOT ARG_PACKAGE)
        message(FATAL_ERROR
            "psibase_service_form(${name}): DEFAULT <rust|cpp> CRATE <crate> PACKAGE <package> "
            "[REFUSED <why>... | CPP_NOT_BUILT <why>...] [CPP_NODE_TESTS]")
    endif()
    if(not_built AND (refused OR ARG_CPP_NODE_TESTS OR NOT ARG_DEFAULT STREQUAL "rust"))
        message(FATAL_ERROR
            "psibase_service_form(${name}): CPP_NOT_BUILT is for a service packed in its Rust "
            "form (DEFAULT rust), and stands with neither REFUSED nor CPP_NODE_TESTS")
    endif()
    set(PSIBASE_SERVICE_FORMS ${PSIBASE_SERVICE_FORMS} ${name} PARENT_SCOPE)
    set(PSIBASE_FORM_DEFAULT_${name} ${ARG_DEFAULT} PARENT_SCOPE)
    set(PSIBASE_FORM_CRATE_${name} ${ARG_CRATE} PARENT_SCOPE)
    set(PSIBASE_FORM_PACKAGE_${name} ${ARG_PACKAGE} PARENT_SCOPE)
    set(PSIBASE_FORM_REFUSED_${name} "${refused}" PARENT_SCOPE)
    set(PSIBASE_FORM_NOT_BUILT_${name} "${not_built}" PARENT_SCOPE)
    if(ARG_CPP_NODE_TESTS)
        set(PSIBASE_SERVICE_FORMS_CPP_NODE_TESTS
            ${PSIBASE_SERVICE_FORMS_CPP_NODE_TESTS} ${name} PARENT_SCOPE)
    endif()
    if(not_built)
        set(PSIBASE_SERVICE_FORMS_CPP_NOT_BUILT
            ${PSIBASE_SERVICE_FORMS_CPP_NOT_BUILT} ${name} PARENT_SCOPE)
    endif()
endfunction()

# THE LIST. A Rust form can be chosen where its crate is whole (the
# actions and the rows of the C++ form) and packing it is naming its
# module. A C++ form can be chosen where it has every action of the Rust
# form, decides as the Rust form decides, and the node takes its module.
# The C++ forms of AuthSig and Producers are not built: their sources read
# the first member of a claim as an account, and a claim names its code by
# the code's hash.

psibase_service_form(Accounts DEFAULT rust CRATE accounts-service PACKAGE AccountsService
    REFUSED "the C++ form has no action decider, which Transact and the auth services call to"
            "learn who decides for an account, and its freeze swaps the auth service of the"
            "account for auth-none where the Rust form sets a bit of the row of the account,"
            "and it has none of the actions of an auth service, by which the Rust form says no"
            "for an account that is held, and its newAccount takes accounts itself as the auth"
            "service of an account, which the Rust form refuses, and its setAuthServ takes an"
            "auth service that has no row, which the Rust form refuses, and it has no action"
            "setSubName or getSub and writes the name of the primary into the row of a"
            "sub-account, where the Rust form keeps the own name of the sub-account, and it"
            "makes a sub-account whose primary has no row, which the Rust form refuses, and"
            "it adds to authSequence without a check where the Rust form refuses to wrap the"
            "number, and it has no action codeChanged, by which the Rust form of SetCode"
            "tells it of every change of the code of an account, and it has no action"
            "setActAs, by which a primary account lets a sub-account act as it, and a move"
            "of the number of a primary account takes that leave from none of its"
            "sub-accounts, where the Rust form takes it from each that has it, and it keeps"
            "no owner of an account: it has no action newOwned, claimOwner, ownerOf or"
            "ownerAuth, and its table 2 is the table it keeps a hold in, where the Rust"
            "form has the owners, and it has no action changeOwner, acceptOwner,"
            "cancelRequest or settle, by which the owner of an account hands the account to"
            "another key after a wait, and neither read of such a request (recoveryOf,"
            "requestsOf), and it has no action ownerFreeze, by which the owner of an account"
            "freezes it so that nothing is sent as it with any key")

psibase_service_form(AuthAny DEFAULT cpp CRATE auth-any-service PACKAGE AuthAny)

psibase_service_form(AuthDelegate DEFAULT rust CRATE auth-delg-service
    PACKAGE AuthDelegateService
    REFUSED "the C++ form asks the auth service of the owner of an account where the Rust form"
            "asks the accounts service who decides for the owner (decider), so an owner that"
            "is held would still act as the accounts it owns")

psibase_service_form(AuthNone DEFAULT cpp CRATE auth-none-service PACKAGE AuthNone)

psibase_service_form(AuthSig DEFAULT rust CRATE auth-sig-service PACKAGE AuthSigService
    CPP_NOT_BUILT "its source reads the first member of a claim as an account, where a claim"
                  "names its code by the hash of the code, and it stores a key with the"
                  "account of its checker, where the Rust form stores and holds that code"
                  "and the query service RAuthSig reads the Rust form's rows, and it does not"
                  "keep setActAs of accounts for the owner key, which the Rust form does")

psibase_service_form(CpuLimit DEFAULT cpp CRATE cpu-limit-service PACKAGE CpuLimit)

psibase_service_form(Db DEFAULT cpp CRATE db-service PACKAGE Db)

psibase_service_form(Producers DEFAULT rust CRATE producers-service PACKAGE Producers
    CPP_NOT_BUILT "its source reads the first member of a claim as an account, where a claim"
                  "names its code by the hash of the code, and it has no action propose,"
                  "vote, withdraw, takeKey, setCard or nameRelease and no document of UI"
                  "events, which the package carries")

psibase_service_form(SetCode DEFAULT rust CRATE setcode-service PACKAGE SetCode
    REFUSED "the C++ form has no action holdCode, releaseCode, setEntry, authEntry,"
            "setCodeByHash or removeAllCode, and it does not tell the accounts service of a"
            "change of the code of an account (codeChanged), which moves the authSequence of"
            "the account, and it takes the code of a sub-account by the sub-account's own send"
            "or consent, where the Rust form takes it from its primary account alone")

psibase_service_form(Transact DEFAULT rust CRATE transact-service PACKAGE TransactService
    REFUSED "the C++ form asks the auth service of a sender where the Rust form asks the"
            "accounts service who decides for the sender (decider), so an account that is held"
            "would still send, and its runAs takes the base account of a held sub-account"
            "without asking, and it does not read the row of a sub-account that sends before"
            "and after it asks, where the Rust form refuses the action of a sub-account whose"
            "row changed while its decider was asked, and it runs every action as the account"
            "that sent it, where the Rust form runs the action of a sub-account that acts as"
            "its primary account as the primary and refuses it where the primary is held or"
            "has no row and where it is an action of accounts or of a service whose code"
            "holds the privilege (which can itself act as another account) and"
            "where the auth service of the primary says that the own word of the primary is"
            "not enough for the action (isAuthSys), and it has no action asOwner, by which"
            "the owner of an account acts as the account with no auth service asked, and no"
            "action callFrame, by which a service learns that the action running in it is"
            "the own action of a transaction or the action of the entry of an owner")

psibase_service_form(VerifyBls DEFAULT rust CRATE verify-bls-service PACKAGE VerifyBls)

psibase_service_form(VerifyK1 DEFAULT rust CRATE verify-k1-service PACKAGE VerifyK1
    CPP_NODE_TESTS)

psibase_service_form(VerifyR1 DEFAULT rust CRATE verify-r1-service PACKAGE VerifyR1
    CPP_NODE_TESTS
    REFUSED "the C++ form holds a float type (in what it links of Botan), and has not"
            "been run under a node since code a claim names may hold one"
            "(gofractally/psibase#3410)")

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
            if(PSIBASE_FORM_NOT_BUILT_${name})
                _psibase_service_form_stop(
                    "PSIBASE_FORM_${name} is '${form}': the C++ form of ${name} is not in the "
                    "build, its source is kept and no target compiles it: "
                    "${PSIBASE_FORM_NOT_BUILT_${name}} (cmake/ServiceForms.cmake)")
            endif()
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

# psibase_service_form_cpp_place(<Name> <variable>)
#
# For the wasm project, where a target of the C++ form of a service is
# declared (psibase_cpp_form, wasm/CMakeLists.txt): sets the variable to
# the place of that target in this build,
#
#   packed      the build packs this form, or the service has no other:
#               the module and its schema are part of the default build
#   node-tests  the Rust form is packed, and the tests of the node
#               program written in C++ read this module
#               (PSIBASE_BUILD_CPP_NODE, CPP_NODE_TESTS): the module
#               stays in the default build, without a schema
#   tests       the Rust form is packed: the module is built with the
#               tests, without a schema
#
# and STOPS the configure where the list says that the C++ form of the
# service is not built: a target that comes back is declared together
# with the change of the list, not against it.
function(psibase_service_form_cpp_place name variable)
    if(NOT name IN_LIST PSIBASE_SERVICE_FORMS OR PSIBASE_FORM_${name} STREQUAL "cpp")
        set(${variable} packed PARENT_SCOPE)
    elseif(name IN_LIST PSIBASE_SERVICE_FORMS_CPP_NOT_BUILT)
        _psibase_service_form_stop(
            "${name}: a target of its C++ form is declared, and the list says that form is "
            "not in the build (CPP_NOT_BUILT, cmake/ServiceForms.cmake): "
            "${PSIBASE_FORM_NOT_BUILT_${name}}")
    elseif(PSIBASE_BUILD_CPP_NODE AND name IN_LIST PSIBASE_SERVICE_FORMS_CPP_NODE_TESTS)
        set(${variable} node-tests PARENT_SCOPE)
    else()
        set(${variable} tests PARENT_SCOPE)
    endif()
endfunction()

# psibase_service_form_module(<Name> WASM <variable> SCHEMA <variable>
#                             TARGET <variable> [UI_EVENTS <variable>])
#
# For the main project, where a package names the module of a service of
# the list: sets the variables to the module and the schema of the form
# this build packs, and to the target that builds them besides `wasm`
# (nothing for the C++ form, which the wasm project builds: its package
# names `wasm` in DEPENDS). The package gives the two files as WASM and
# SCHEMA and adds the third to DEPENDS.
#
# The Rust form is declared here and only here, by cargo_psibase_service
# (the top CMakeLists.txt; the target <Name>Rust, the crate of the list,
# the manifest packages/system/<Name>/service-rs/Cargo.toml): where the
# build packs the C++ form, nothing of the Rust form is in the build.
# UI_EVENTS is for a service whose Rust form declares UI events
# (cargo_psibase_service says what the document is); a C++ form has none.
function(psibase_service_form_module name)
    cmake_parse_arguments(PARSE_ARGV 1 ARG "" "WASM;SCHEMA;TARGET;UI_EVENTS" "")
    if(ARG_UNPARSED_ARGUMENTS OR NOT ARG_WASM OR NOT ARG_SCHEMA OR NOT ARG_TARGET
       OR NOT name IN_LIST PSIBASE_SERVICE_FORMS)
        message(FATAL_ERROR
            "psibase_service_form_module(<a service of cmake/ServiceForms.cmake> WASM <variable> "
            "SCHEMA <variable> TARGET <variable> [UI_EVENTS <variable>]), and not: ${name} ${ARGN}")
    endif()
    if(PSIBASE_FORM_${name} STREQUAL "cpp")
        if(ARG_UI_EVENTS)
            message(FATAL_ERROR
                "${name}: its package carries a document of UI events, and a C++ form has none")
        endif()
        set(${ARG_WASM} ${CMAKE_CURRENT_BINARY_DIR}/${name}.wasm PARENT_SCOPE)
        set(${ARG_SCHEMA} ${CMAKE_CURRENT_BINARY_DIR}/${name}-schema.json PARENT_SCOPE)
        set(${ARG_TARGET} "" PARENT_SCOPE)
        return()
    endif()
    set(documents)
    if(ARG_UI_EVENTS)
        set(documents UI_EVENTS form_ui_events)
    endif()
    cargo_psibase_service(${name}Rust
        MANIFEST packages/system/${name}/service-rs/Cargo.toml
        CRATE ${PSIBASE_FORM_CRATE_${name}}
        WASM form_wasm
        SCHEMA form_schema
        ${documents}
    )
    set(${ARG_WASM} ${form_wasm} PARENT_SCOPE)
    set(${ARG_SCHEMA} ${form_schema} PARENT_SCOPE)
    set(${ARG_TARGET} ${name}Rust PARENT_SCOPE)
    if(ARG_UI_EVENTS)
        set(${ARG_UI_EVENTS} ${form_ui_events} PARENT_SCOPE)
    endif()
endfunction()
