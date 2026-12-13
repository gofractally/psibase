# Every folder here is the store listing of an app that a PACKAGE installs,
# and the store lists an app only while its account has a site in the file
# store (`appstore.list`: "you have no site"; ../STORE.md). So a listing
# folder for a package whose pages are still kept in `sites` can never be
# used, and nothing said so (gofractally/psibase#2524: the terminal, Files
# and Profile).
#
# This holds each folder to its package, as the package is BUILT:
#
#   - some package installs the account of that name;
#   - that package carries the account's site for Files (`site/<account>/`,
#     with an index page);
#   - it carries nothing of that account for `sites` (`data/<account>/`),
#     and its postinstall sends `sites` nothing from that account: an
#     account with pages in both stores is answered from `sites` first.
#
#   cmake -DPACKAGES=<build>/share/psibase/packages [-DLISTINGS=<this dir>] -P check-sites-in-files.cmake

cmake_minimum_required(VERSION 3.19)

if(NOT DEFINED LISTINGS)
    set(LISTINGS ${CMAKE_CURRENT_LIST_DIR})
endif()
if(NOT DEFINED PACKAGES OR NOT IS_DIRECTORY "${PACKAGES}")
    message(FATAL_ERROR "PACKAGES is not a directory of built packages: '${PACKAGES}'")
endif()

file(GLOB listed RELATIVE ${LISTINGS} ${LISTINGS}/*)
set(accounts)
foreach(name IN LISTS listed)
    if(IS_DIRECTORY ${LISTINGS}/${name})
        list(APPEND accounts ${name})
    endif()
endforeach()
list(SORT accounts)
if(NOT accounts)
    message(FATAL_ERROR "No listing folders in ${LISTINGS}")
endif()

# What each package carries: its file names, once.
file(GLOB archives ${PACKAGES}/*.psi)
if(NOT archives)
    message(FATAL_ERROR "No packages in ${PACKAGES}")
endif()
foreach(archive IN LISTS archives)
    execute_process(COMMAND ${CMAKE_COMMAND} -E tar tf ${archive} OUTPUT_VARIABLE names RESULT_VARIABLE failed ERROR_VARIABLE said)
    if(failed)
        message(FATAL_ERROR "Cannot read ${archive}: ${said}")
    endif()
    string(REPLACE ";" "\\;" names "${names}")
    string(REPLACE "\n" ";" names "${names}")
    get_filename_component(package ${archive} NAME)
    set(names_${package} "${names}")
endforeach()

set(scratch ${CMAKE_CURRENT_BINARY_DIR}/appstore-listings-check)
if(DEFINED SCRATCH)
    set(scratch ${SCRATCH})
endif()

set(faults)
foreach(account IN LISTS accounts)
    foreach(required IN ITEMS profile.json)
        if(NOT EXISTS ${LISTINGS}/${account}/${required})
            list(APPEND faults "listings/${account}/ has no ${required}")
        endif()
    endforeach()

    # The package that installs the account: it carries its service, or its pages.
    set(owner)
    foreach(archive IN LISTS archives)
        get_filename_component(package ${archive} NAME)
        foreach(name IN LISTS names_${package})
            if(name MATCHES "^(service/${account}\\.(wasm|json)|site/${account}/.*|data/${account}/.*)$")
                list(APPEND owner ${archive})
                break()
            endif()
        endforeach()
    endforeach()
    if(NOT owner)
        list(APPEND faults "listings/${account}/: no package in ${PACKAGES} installs the account ${account}")
        continue()
    endif()

    set(has_index FALSE)
    set(in_sites)
    set(from_account_to_sites)
    foreach(archive IN LISTS owner)
        get_filename_component(package ${archive} NAME)
        foreach(name IN LISTS names_${package})
            if(name MATCHES "^site/${account}/index\\.html(\\.br)?$")
                set(has_index TRUE)
            elseif(name MATCHES "^data/${account}/.")
                list(APPEND in_sites "${package}: ${name}")
            endif()
        endforeach()
        if("script/postinstall.json" IN_LIST names_${package})
            file(REMOVE_RECURSE ${scratch}/${package})
            file(ARCHIVE_EXTRACT INPUT ${archive} DESTINATION ${scratch}/${package} PATTERNS script/postinstall.json)
            file(READ ${scratch}/${package}/script/postinstall.json script)
            file(REMOVE_RECURSE ${scratch}/${package})
            string(JSON count LENGTH "${script}")
            if(count GREATER 0)
                math(EXPR last "${count} - 1")
                foreach(at RANGE ${last})
                    string(JSON sender GET "${script}" ${at} sender)
                    string(JSON service GET "${script}" ${at} service)
                    string(JSON method GET "${script}" ${at} method)
                    if(sender STREQUAL "${account}" AND service STREQUAL "sites")
                        list(APPEND from_account_to_sites "${package}: postinstall sends sites.${method} from ${account}")
                    endif()
                endforeach()
            endif()
        endif()
    endforeach()

    list(JOIN owner ", " owners)
    if(NOT has_index)
        list(APPEND faults "listings/${account}/: the site of ${account} is not kept in Files: no site/${account}/index.html in ${owners}. The store cannot list it (site-store = \"files\" in the service's Cargo.toml, or SITE in psibase_package: packages/user/Ipfs/SITES.md)")
    endif()
    if(in_sites)
        list(LENGTH in_sites count)
        list(GET in_sites 0 first)
        list(APPEND faults "listings/${account}/: ${count} files of ${account} are still packaged for sites, which answers before Files (the first: ${first})")
    endif()
    foreach(fault IN LISTS from_account_to_sites)
        list(APPEND faults "listings/${account}/: ${fault}")
    endforeach()
endforeach()

if(faults)
    list(JOIN faults "\n  " text)
    message(FATAL_ERROR "The store cannot list every app that has a listing folder (gofractally/psibase#2524):\n  ${text}")
endif()
list(JOIN accounts " " text)
message(STATUS "Every listing folder names a package whose site is kept in Files: ${text}")
