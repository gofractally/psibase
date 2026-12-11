cmake_policy(VERSION 3.16.3...3.31.6)

function(json_append_string VAR VALUE)
    set(initial ${${VAR}})
    string(REGEX REPLACE "([\\\"])" "\\\\\\1" result ${VALUE})
    string(REGEX REPLACE "\n" "\\\\n" result ${result})
    set(${VAR} "${initial}\"${result}\"" PARENT_SCOPE)
endfunction()

function(json_append_comma VAR)
    if(NOT (${${VAR}} MATCHES "[[{]$"))
        set(${VAR} "${${VAR}}," PARENT_SCOPE)
    endif()
endfunction()

macro(json_append_key VAR KEY VALUE)
    json_append_comma(${VAR})
    json_append_string(${VAR} ${KEY})
    string(APPEND ${VAR} ":")
    json_append_string(${VAR} ${VALUE})
endmacro()

function(json_append_list VAR KEY)
    set(result ${${VAR}})
    json_append_comma(result)
    json_append_string(result ${KEY})
    string(APPEND result ":")
    string(APPEND result "[")
    foreach(item IN LISTS ARGN)
        json_append_comma(result)
        json_append_string(result ${item})
    endforeach()
    string(APPEND result "]")
    set(${VAR} ${result} PARENT_SCOPE)
endfunction()

function(split_name_version PACKAGE NAME_VAR VERSION_VAR)
    if(PACKAGE MATCHES "^([^(]*)\\\((.*)\\\)$")
        set(${NAME_VAR} ${CMAKE_MATCH_1} PARENT_SCOPE)
        set(${VERSION_VAR} ${CMAKE_MATCH_2} PARENT_SCOPE)
    elseif(PACKAGE MATCHES "^(.*)-([0-9]+\\.[0-9]+\\.[0-9]+([-+].*)?)$")
        set(${NAME_VAR} ${CMAKE_MATCH_1} PARENT_SCOPE)
        set(${VERSION_VAR} =${CMAKE_MATCH_2} PARENT_SCOPE)
    else()
        set(${NAME_VAR} ${PACKAGE} PARENT_SCOPE)
        set(${VERSION_VAR} "*" PARENT_SCOPE)
    endif()
endfunction()

function(json_append_deps VAR KEY)
    set(result ${${VAR}})
    json_append_comma(result)
    json_append_string(result ${KEY})
    string(APPEND result ":")
    string(APPEND result "[")
    foreach(item IN LISTS ARGN)
        split_name_version(${item} name version)
        json_append_comma(result)
        string(APPEND ${VAR} "{")
        json_append_string(result "name")
        string(APPEND ${VAR} ":")
        json_append_string(result ${name})
        string(APPEND ${VAR} ",")
        json_append_string(result "version")
        string(APPEND ${VAR} ":")
        json_append_string(result ${version})
        string(APPEND ${VAR} "}")
    endforeach()
    string(APPEND result "]")
    set(${VAR} ${result} PARENT_SCOPE)
endfunction()

function(split_export EXPORT NAME_VAR SERVICE_VAR)
    if("${EXPORT}" MATCHES "^([-a-z0-9]+)$")
        set(${NAME_VAR} ${CMAKE_MATCH_1} PARENT_SCOPE)
        set(${SERVICE_VAR} ${CMAKE_MATCH_1} PARENT_SCOPE)
    elseif("${EXPORT}" MATCHES "^([-a-z0-9]+)=([-a-z0-9]+)$")
        set(${NAME_VAR} ${CMAKE_MATCH_1} PARENT_SCOPE)
        set(${SERVICE_VAR} ${CMAKE_MATCH_2} PARENT_SCOPE)
    else()
        message(FATAL_ERROR "Invalid export: ${EXPORT}")
    endif()
endfunction()

function(json_append_exports VAR KEY)
    set(result ${${VAR}})
    json_append_comma(result)
    json_append_string(result ${KEY})
    string(APPEND result ":")
    string(APPEND result "[")
    foreach(item IN LISTS ARGN)
        split_export(${item} name service)
        json_append_comma(result)
        string(APPEND ${VAR} "{")
        json_append_string(result "name")
        string(APPEND ${VAR} ":")
        json_append_string(result ${name})
        string(APPEND ${VAR} ",")
        json_append_string(result "service")
        string(APPEND ${VAR} ":")
        json_append_string(result ${service})
        string(APPEND ${VAR} "}")
    endforeach()
    string(APPEND result "]")
    set(${VAR} ${result} PARENT_SCOPE)
endfunction()

function(write_meta)
    cmake_parse_arguments(PARSE_ARGV 0 "" "" "NAME;VERSION;SCOPE;DESCRIPTION;OUTPUT" "DEPENDS;ACCOUNTS;SERVICES;EXPORTS")
    set(result)
    string(APPEND result "{")
    json_append_key(result "name" ${_NAME})
    json_append_key(result "version" ${_VERSION})
    json_append_key(result "scope" ${_SCOPE})
    json_append_key(result "description" ${_DESCRIPTION})
    json_append_deps(result "depends" ${_DEPENDS})
    json_append_list(result "accounts" ${_ACCOUNTS})
    json_append_list(result "services" ${_SERVICES})
    json_append_exports(result "exports" ${_EXPORTS})
    string(APPEND result "}")
    file(GENERATE OUTPUT ${_OUTPUT} CONTENT ${result})
endfunction()

function(write_service_info)
    cmake_parse_arguments(PARSE_ARGV 0 "" "" "SERVER;OUTPUT;SCHEMA;DEPENDS" "FLAGS")
    add_custom_command(
        OUTPUT ${_OUTPUT}
        DEPENDS ${CMAKE_CURRENT_FUNCTION_LIST_DIR}/generate_service_info.cmake ${_SCHEMA} ${_DEPENDS}
        COMMAND ${CMAKE_COMMAND} -DPSIBASE_OUTPUT=${_OUTPUT} -DPSIBASE_SERVER=${_SERVER} "-DPSIBASE_FLAGS=${_FLAGS}" -DPSIBASE_SCHEMA=${_SCHEMA} -P ${CMAKE_CURRENT_FUNCTION_LIST_DIR}/generate_service_info.cmake
        VERBATIM
    )
endfunction()

function(check_account_names)
    foreach(account ${ARGN})
        if (NOT "${account}" MATCHES "^[-0-9a-z][-0-9a-z]?[-0-9a-z]?[-0-9a-z]?[-0-9a-z]?[-0-9a-z]?[-0-9a-z]?[-0-9a-z]?[-0-9a-z]?[-0-9a-z]?([+][0-9]+)?$")
            message(FATAL_ERROR "Invalid account name ${account}")
        endif()
        if ("${account}" MATCHES "^-.*|.*-$|.*--.*")
            message(FATAL_ERROR "Invalid account name ${account}")
        endif()
    endforeach()
endfunction()

# NAME <name>               - The name of the package
# VERSION <version>         - The package version
# LOCAL                     - The package is installed to a single node. Default is NETWORK
# NETWORK                   - The package is installed to the whole network
# DESCRIPTION <text>        - The package description
# OUTPUT <filename>         - The package file. Defaults to ${NAME}.psi
# ACCOUNTS <name>...        - Additional non-service accounts to create
# DEPENDS <targets>...      - Targets that this target depends on
# PACKAGE_DEPENDS <name>... - Other psibase packages that the package depends on
# SERVICE <name>            - The account name of a service
#   TARGET <target>         - The wasm file that will be deployed
#   WASM <filename>         - The wasm file that will be deployed
#   FLAGS <flags>...        - Flags to set on the service account (requires chain admin powers to install)
#   SERVER <name>           - The service that handles HTTP requests
#   DATA <path> <dest>      - Uploads a file or directory to the target location
#   DATA GLOB <path>... <dir> - Uploads multiple files to a directory
#   SITE <path> <dest>      - As DATA, but the file is part of the account's site KEPT IN FILES (the folder
#   SITE GLOB <path>... <dir>   `site` of the account's files in `ipfs`; packages/user/Ipfs/SITES.md) and not in
#                             `sites`, which is deprecated. The package then needs the package Ipfs
#                             (PACKAGE_DEPENDS), and the account's server, if it has one, serves the folder
#                             (`psibase::serveSite(request, "site")`). The files are carried as they are, under
#                             `site/<account>/`: what cargo-psibase does for `site-store = "files"`, less its
#                             compression (a file it would carry as `<name>.br` is carried plain here; an
#                             install stores the bytes a package carries, so such a site is stored and sent
#                             uncompressed).
#   INIT                    - The service has an init action that should be run with no arguments
#   POSTINSTALL <filename>  - Additional actions that should be run at the end of installation
#   EXPORT <name>           - Define a name that can be used to refer to the service
function(psibase_package)
    set(keywords NAME VERSION LOCAL NETWORK DESCRIPTION OUTPUT PACKAGE_DEPENDS DEPENDS ACCOUNTS SERVICE DATA SITE TARGET WASM FLAGS SERVER INIT POSTINSTALL SCHEMA EXPORT)
    foreach(keyword IN LISTS keywords)
        set(_${keyword})
    endforeach()
    set(_SERVICES)
    set(_SCOPE network)
    foreach(arg IN LISTS ARGN)
        set(my_keyword)
        foreach(keyword IN LISTS keywords)
            if (arg STREQUAL keyword)
                set(my_keyword ${keyword})
            endif()
        endforeach()
        if(my_keyword)
            if(current_keyword STREQUAL "DATA")
                list(APPEND _DATA_${_SERVICE} DATA)
            elseif(current_keyword STREQUAL "SITE")
                list(APPEND _SITE_${_SERVICE} DATA)
            endif()
            if (my_keyword STREQUAL "INIT")
                set(_INIT_${_SERVICE} TRUE)
                set(current_keyword)
            elseif(my_keyword STREQUAL "LOCAL")
                set(_SCOPE local)
            elseif(my_keyword STREQUAL "NETWORK")
                set(_SCOPE network)
            else()
                set(current_keyword ${my_keyword})
            endif()
        else()
            if(current_keyword STREQUAL "NAME")
                set(_NAME ${arg})
            elseif(current_keyword STREQUAL "VERSION")
                set(_VERSION ${arg})
            elseif(current_keyword STREQUAL "DESCRIPTION")
                set(_DESCRIPTION ${arg})
            elseif(current_keyword STREQUAL "OUTPUT")
                set(_OUTPUT ${arg})
            elseif(current_keyword STREQUAL "DEPENDS")
                list(APPEND _DEPENDS ${arg})
            elseif(current_keyword STREQUAL "PACKAGE_DEPENDS")
                list(APPEND _PACKAGE_DEPENDS ${arg})
            elseif(current_keyword STREQUAL "ACCOUNTS")
                list(APPEND _ACCOUNTS ${arg})
            elseif(current_keyword STREQUAL "SERVICE")
                set(_SERVICE ${arg})
                list(APPEND _SERVICES ${_SERVICE})
                set(_DATA_${_SERVICE})
                set(_SITE_${_SERVICE})
                set(_WASM_${_SERVICE})
                set(_FLAGS_${_SERVICE})
                set(_SERVER_${_SERVICE})
                set(_INIT_${_SERVICE})
            elseif(current_keyword STREQUAL "DATA")
                list(APPEND _DATA_${_SERVICE} ${arg})
            elseif(current_keyword STREQUAL "SITE")
                list(APPEND _SITE_${_SERVICE} ${arg})
            elseif(current_keyword STREQUAL "TARGET")
                set(_TARGET_${_SERVICE} ${arg})
            elseif(current_keyword STREQUAL "WASM")
                set(_WASM_${_SERVICE} ${arg})
            elseif(current_keyword STREQUAL "FLAGS")
                list(APPEND _FLAGS_${_SERVICE} ${arg})
            elseif(current_keyword STREQUAL "SERVER")
                set(_SERVER_${_SERVICE} ${arg})
            elseif(current_keyword STREQUAL "SCHEMA")
                set(_SCHEMA_${_SERVICE} ${arg})
            elseif(current_keyword STREQUAL "EXPORT")
                list(APPEND _EXPORT_${_SERVICE} ${arg})
            elseif(current_keyword STREQUAL "POSTINSTALL")
                set(_POSTINSTALL ${arg})
            else()
                message(FATAL_ERROR "Invalid arguments to psibase_package")
            endif()
        endif()
    endforeach()
    if(NOT _NAME)
        message(FATAL_ERROR "missing NAME")
    endif()
    if(NOT _VERSION)
        message(FATAL_ERROR "missing VERSION for ${_NAME}")
    endif()
    if(NOT _DESCRIPTION)
        set(_DESCRIPTION "${_NAME}")
    endif()
    if(NOT _OUTPUT)
        set(_OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/${_NAME}.psi)
    endif()
    set(outdir ${CMAKE_CURRENT_BINARY_DIR}/CMakeFiles/${_NAME}.psi.tmp)
    set(exports)
    set(copy-contents)
    set(contents meta.json)
    set(zip-deps ${outdir}/meta.json)
    set(init-services)
    set(wasm-services)
    set(has-site)
    foreach(service IN LISTS _SERVICES)
        check_account_names(${service})
        if(_WASM_${service} OR _TARGET_${service})
            list(APPEND wasm-services ${service})
            set(schema-target)
            if(NOT _SCHEMA_${service})
                if(_TARGET_${service})
                    set(_SCHEMA_${service} ${CMAKE_CURRENT_BINARY_DIR}/${service}-schema.json)
                    psibase_schema(${_TARGET_${service}} OUTPUT ${_SCHEMA_${service}})
                    set(schema-target ${_TARGET_${service}}-schema)
                else()
                    message(FATAL_ERROR "Missing schema for ${service}")
                endif()
            endif()
            if (_SERVER_${service})
                check_account_names(${_SERVER_${service}})
            endif()
            string(REPLACE "+" "/" service-basename ${service})
            write_service_info(
                OUTPUT ${outdir}/service/${service-basename}.json
                FLAGS ${_FLAGS_${service}}
                SERVER ${_SERVER_${service}}
                SCHEMA ${_SCHEMA_${service}}
                DEPENDS ${schema-target}
            )
            list(APPEND zip-deps ${outdir}/service/${service-basename}.json)
            if(_INIT_${service})
                list(APPEND init-services ${service})
            endif()
            if (_TARGET_${service})
                set(wasm $<TARGET_FILE:${_TARGET_${service}}>)
                list(APPEND zip-deps ${_TARGET_${service}})
            else()
                set(wasm ${_WASM_${service}})
                list(APPEND zip-deps ${wasm})
            endif()
            list(APPEND copy-contents
                COMMAND ${CMAKE_COMMAND} -E rm -f ${outdir}/service/${service-basename}.wasm
                COMMAND ln ${wasm} ${outdir}/service/${service-basename}.wasm)
            list(APPEND contents service/${service-basename}.wasm service/${service-basename}.json)
        endif()
        # `data/<account>/`: the account's site in `sites`. `site/<account>/`: its site kept in Files.
        foreach(store IN ITEMS data site)
        string(TOUPPER ${store} STORE)
        if(_${STORE}_${service})
            set(commands)
            set(dirs)
            set(last)
            set(current_group)
            set(is_glob)
            if (APPLE)
                set(hardlink-opt)
            else()
                set(hardlink-opt -l)
            endif()
            foreach(item IN ITEMS ${_${STORE}_${service}} DATA)
                if(item STREQUAL "DATA")
                    if (last MATCHES "^/")
                        set(dest ${outdir}/${store}/${service}${last})
                    else()
                        set(dest ${outdir}/${store}/${service}/${last})
                    endif()
                    list(LENGTH last n)
                    if(n GREATER 0)
                        string(JOIN " " current_group ${current_group})
                        if(is_glob)
                            list(APPEND commands COMMAND bash -c "cp -r ${hardlink-opt} ${current_group} ${dest}")
                            list(APPEND dirs ${dest})
                        else()
                            string(REGEX REPLACE "/$" "" dest ${dest})
                            list(APPEND commands COMMAND cp -r ${hardlink-opt} ${current_group} ${dest})
                            list(APPEND zip-deps ${current_group})
                            string(REGEX REPLACE "/[^/]+$" "" parent ${dest})
                            list(APPEND dirs ${parent})
                        endif()
                    endif()
                    set(last)
                    set(current_group)
                    set(is_glob)
                elseif(item STREQUAL "GLOB")
                    set(is_glob 1)
                else()
                    list(APPEND current_group ${last})
                    set(last ${item})
                endif()
            endforeach()
            list(APPEND copy-contents
                COMMAND ${CMAKE_COMMAND} -E make_directory ${dirs}
                ${commands})
            list(APPEND contents ${store}/${service})
            if(store STREQUAL "site")
                set(has-site TRUE)
            endif()
        endif()
        endforeach()
        if (_EXPORT_${service})
            list(APPEND exports "${_EXPORT_${service}}=${service}")
        elseif (NOT ( "${service}" MATCHES "[+]" ) )
            list(APPEND exports ${service})
        endif()
    endforeach()

    # A site kept in Files is put there by the installer through the `ipfs` service: the package Ipfs comes first.
    if(has-site AND NOT "${_PACKAGE_DEPENDS}" MATCHES "(^|;)Ipfs([(-]|;|$)")
        message(FATAL_ERROR "${_NAME} keeps a site in Files (SITE) and must depend on the package Ipfs: add it to PACKAGE_DEPENDS")
    endif()

    if(init-services)
        if(_POSTINSTALL)
            message(FATAL_ERROR "Merging INIT with POSTINSTALL not implemented")
        endif()
        set(postinstall "[")
        foreach(service IN LISTS init-services)
            json_append_comma(postinstall)
            string(APPEND postinstall "{")
            json_append_key(postinstall sender ${service})
            json_append_key(postinstall service ${service})
            json_append_key(postinstall method init)
            # init takes no arguments
            string(APPEND postinstall ",\"data\":{}")
            string(APPEND postinstall "}")
        endforeach()
        string(APPEND postinstall "]")
        file(GENERATE OUTPUT ${outdir}/script/postinstall.json CONTENT ${postinstall})
        list(APPEND contents script/postinstall.json)
        list(APPEND zip-deps ${outdir}/script/postinstall.json)
    elseif(_POSTINSTALL)
        list(APPEND copy-contents
            COMMAND ${CMAKE_COMMAND} -E make_directory ${outdir}/script
            COMMAND ${CMAKE_COMMAND} -E rm -f ${outdir}/script/postinstall.json
            COMMAND ln ${_POSTINSTALL} ${outdir}/script/postinstall.json)
        list(APPEND contents script/postinstall.json)
        list(APPEND zip-deps ${_POSTINSTALL})
    endif()

    write_meta(
        OUTPUT ${outdir}/meta.json
        NAME ${_NAME}
        VERSION ${_VERSION}
        SCOPE ${_SCOPE}
        DESCRIPTION ${_DESCRIPTION}
        ACCOUNTS ${_ACCOUNTS} ${_SERVICES}
        SERVICES ${wasm-services}
        DEPENDS ${_PACKAGE_DEPENDS}
        EXPORTS ${exports}
    )
    string(REGEX REPLACE "/[^/]+/?$" "" output-dir ${_OUTPUT})
    add_custom_command(
        OUTPUT ${_OUTPUT}
        DEPENDS ${zip-deps} ${_DEPENDS}
        WORKING_DIRECTORY ${outdir}
        COMMAND ${CMAKE_COMMAND} -E make_directory ${output-dir}
        COMMAND ${CMAKE_COMMAND} -E remove -f ${_OUTPUT}
        COMMAND ${CMAKE_COMMAND} -E remove_directory ${outdir}/data
        COMMAND ${CMAKE_COMMAND} -E remove_directory ${outdir}/site
        ${copy-contents}
        COMMAND cd ${outdir} && ${CMAKE_COMMAND} -E tar cf ${_OUTPUT} --format=zip ${contents}
    )
    # The package target is normally named after the package. If a service target
    # has the same name in a different case ("Example" packaging "example"), the
    # two share one CMakeFiles/<target>.dir on a case-insensitive filesystem and
    # the Makefile generators overwrite each other's rules there.
    set(package_target ${_NAME})
    string(TOLOWER "${_NAME}" lower_name)
    foreach(service IN LISTS _SERVICES)
        if(_TARGET_${service})
            string(TOLOWER "${_TARGET_${service}}" lower_target)
            if(lower_target STREQUAL lower_name AND NOT _TARGET_${service} STREQUAL _NAME)
                set(package_target ${_NAME}-package)
            endif()
        endif()
    endforeach()
    add_custom_target(${package_target} ALL DEPENDS ${_OUTPUT})
endfunction()

# Description:              - Use this function when you want to add additional details to a package that is 
#                             built/managed by cargo-psibase, as opposed to packages built entirely using CMake.
# OUTPUT <filename>         - [Required] The package file. Must be identical to 'package.metadata.psibase.package-name' in project's Cargo.toml
# PATH <filepath>           - [Required] The path to the package (e.g. `packages/user/Branding`).
# TARGET_DIR <filepath>     - [Optional] Cargo target directory for build artifacts (e.g. `${CMAKE_CURRENT_SOURCE_DIR}/packages/user/target`).
#                             If provided, passed to cargo-psibase via --target-dir for workspace sharing.
#                             If not provided, the package will use its own target directory (backward compatible).
# DEPENDS <targets>...      - Targets that this target depends on
function(cargo_psibase_package)
    cmake_parse_arguments(ARG "" "PATH;OUTPUT;TARGET_DIR;DEPENDS" "" ${ARGN})

    if(NOT ARG_PATH OR NOT ARG_OUTPUT)
        message(FATAL_ERROR "Both PATH and OUTPUT must be specified for cargo_psibase_package")
    endif()

    # Set variables
    get_filename_component(PACKAGE_NAME ${ARG_OUTPUT} NAME)
    get_filename_component(TARGET_NAME ${ARG_OUTPUT} NAME_WE)
    
    # Determine package output location and build command based on whether TARGET_DIR is provided
    if(ARG_TARGET_DIR)
        set(PACKAGE_OUTPUT ${ARG_TARGET_DIR}/wasm32-wasip1/release/packages/${PACKAGE_NAME})
        set(BUILD_CMD ${CMAKE_CURRENT_BINARY_DIR}/rust/release/cargo-psibase package
            --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/${ARG_PATH}/Cargo.toml
            --target-dir ${ARG_TARGET_DIR})
    else()
        set(PACKAGE_OUTPUT ${CMAKE_CURRENT_SOURCE_DIR}/${ARG_PATH}/target/wasm32-wasip1/release/packages/${PACKAGE_NAME})
        set(BUILD_CMD ${CMAKE_CURRENT_BINARY_DIR}/rust/release/cargo-psibase package
            --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/${ARG_PATH}/Cargo.toml)
    endif()

    # Build the package if needed
    ExternalProject_Add(${TARGET_NAME}_ext
        SOURCE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/${ARG_PATH}
        BUILD_BYPRODUCTS ${PACKAGE_OUTPUT}
        CONFIGURE_COMMAND ""
        BUILD_COMMAND ${BUILD_CMD}
        INSTALL_COMMAND ""
        BUILD_ALWAYS 1
        DEPENDS ${ARG_DEPENDS} cargo-psibase psitest
    )

    add_custom_command(
        OUTPUT ${ARG_OUTPUT}
        COMMAND ${CMAKE_COMMAND} -E copy_if_different ${PACKAGE_OUTPUT} ${ARG_OUTPUT}
        DEPENDS ${PACKAGE_OUTPUT}
        DEPENDS ${TARGET_NAME}_ext
        VERBATIM
    )
    add_custom_target(${TARGET_NAME} ALL DEPENDS ${ARG_OUTPUT} cargo-psibase)
endfunction()

function(psibase_schema target)
    cmake_parse_arguments(PARSE_ARGV 1 "" "" "OUTPUT;OUTPUT_DIRECTORY" "")
    if (_KEYWORDS_MISSING_VALUES)
        list(JOIN _KEYWORDS_MISSING_VALUES " " kw)
        message(FATAL_ERROR "psibase_schema missing arguments for ${kw}")
    endif()
    if (_UNPARSED_ARGUMENTS)
        list(JOIN _UNPARSED_ARGUMENTS " " args)
        message(FATAL_ERROR "Invalid arguments to psibase_schema: ${args}")
    endif()

    add_executable(${target}-schema-gen $<TARGET_PROPERTY:${target},SOURCES>)
    target_compile_definitions(${target}-schema-gen PRIVATE $<TARGET_PROPERTY:${target},COMPILE_DEFINITIONS> PSIBASE_GENERATE_SCHEMA)
    target_compile_options(${target}-schema-gen PRIVATE $<TARGET_PROPERTY:${target},COMPILE_OPTIONS>)
    target_include_directories(${target}-schema-gen PRIVATE $<TARGET_PROPERTY:${target},INCLUDE_DIRECTORIES>)
    if (TARGET psitestlib)
        target_link_libraries(${target}-schema-gen PRIVATE "$<FILTER:$<TARGET_PROPERTY:${target},LINK_LIBRARIES>,EXCLUDE,.*(psibase-service).*>" psitestlib)
    else()
        target_link_libraries(${target}-schema-gen PRIVATE "$<FILTER:$<TARGET_PROPERTY:${target},LINK_LIBRARIES>,EXCLUDE,.*(Psibase::service).*>" Psibase::test)
    endif()

    if (NOT _OUTPUT)
        set(_OUTPUT "${target}-schema.json")
    endif()
    if (NOT _OUTPUT_DIRECTORY)
        set(_OUTPUT_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}")
    endif()
    if (CMAKE_VERSION VERSION_LESS 3.20)
        if (_OUTPUT MATCHES "^[^/]")
            set(_OUTFILE "${_OUTPUT_DIRECTORY}/${_OUTPUT}")
        endif()
    else()
        cmake_path(APPEND _OUTFILE "${_OUTPUT_DIRECTORY}" "${_OUTPUT}")
    endif()

    add_custom_command(
        OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/${target}-schema.json.stamp
        BYPRODUCTS ${_OUTFILE}
        DEPENDS ${target}
        COMMAND ${PSITEST_EXECUTABLE} $<TARGET_FILE:${target}-schema-gen> --schema > ${_OUTFILE}
        COMMAND touch ${CMAKE_CURRENT_BINARY_DIR}/${target}-schema.json.stamp
    )
    add_custom_target(${target}-schema ALL DEPENDS ${CMAKE_CURRENT_BINARY_DIR}/${target}-schema.json.stamp)
endfunction()
