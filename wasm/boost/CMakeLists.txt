set(BOOST_URL https://github.com/gofractally/psibase/releases/download/deps/boost_1_81_0.tar.bz2)
set(BOOST_SHA256 71feeed900fbccca04a3b4f2f84a7c217186f28a940ed8b7ed4725986baf99fa)
set(BOOST_BOOST ${CMAKE_CURRENT_BINARY_DIR}/boost)

# With a shared directory (PSIBASE_WASM_DEPS_DIR, cmake/WasmDeps.cmake) the
# archive is fetched and unpacked there once, under the directory's lock, in
# a directory named by the archive's hash. A mark says that it is whole;
# without the mark it was cut short and is made again.
if(PSIBASE_WASM_DEPS_DIR)
    string(SUBSTRING ${BOOST_SHA256} 0 16 boost_key)
    set(BOOST_DIR ${PSIBASE_WASM_DEPS_DIR}/boost_1_81_0-${boost_key})
    file(MAKE_DIRECTORY ${PSIBASE_WASM_DEPS_DIR})
    file(LOCK ${PSIBASE_WASM_DEPS_DIR} DIRECTORY)
    if(NOT EXISTS ${BOOST_DIR}/complete)
        file(REMOVE_RECURSE ${BOOST_DIR})
        file(MAKE_DIRECTORY ${BOOST_DIR})
    endif()
else()
    set(BOOST_DIR ${CMAKE_CURRENT_BINARY_DIR})
endif()
set(BOOST_ARCHIVE ${BOOST_DIR}/boost_1_81_0.tar.bz2)
set(BOOST_EXTRACTED ${BOOST_DIR}/boost_1_81_0)

if(NOT EXISTS ${BOOST_ARCHIVE})
    message("Downloading ${BOOST_URL}")
    file(DOWNLOAD ${BOOST_URL} ${BOOST_ARCHIVE}
        STATUS BOOST_DOWNLOAD_STATUS
        TIMEOUT 600
        SHOW_PROGRESS
        EXPECTED_HASH SHA256=${BOOST_SHA256}
        TLS_VERIFY ON)
    list(POP_BACK BOOST_DOWNLOAD_STATUS BOOST_DOWNLOAD_STATUS_MSG)
    if(NOT BOOST_DOWNLOAD_STATUS EQUAL 0)
        file(REMOVE ${BOOST_ARCHIVE})
        message(FATAL_ERROR "Download ${BOOST_URL} failed. ${BOOST_DOWNLOAD_STATUS_MSG}")
    endif()
endif()

if(NOT EXISTS ${BOOST_EXTRACTED})
    message("Extracting ${BOOST_ARCHIVE}")
    execute_process(
        WORKING_DIRECTORY ${BOOST_DIR}
        COMMAND tar xf ${BOOST_ARCHIVE}
        RESULT_VARIABLE boost_unpacked
    )
    if(PSIBASE_WASM_DEPS_DIR AND boost_unpacked EQUAL 0)
        file(WRITE ${BOOST_DIR}/complete "")
    endif()
endif()

if(PSIBASE_WASM_DEPS_DIR)
    file(LOCK ${PSIBASE_WASM_DEPS_DIR} DIRECTORY RELEASE)
endif()

# The headers, where the services include them from. Of sources that every
# build directory shares it is a link to them, else a copy.
if(NOT EXISTS ${BOOST_BOOST})
    if(PSIBASE_WASM_DEPS_DIR)
        message("Linking ${BOOST_BOOST}")
        # (a link whose directory is gone is not there for EXISTS, and is in the way)
        file(REMOVE ${BOOST_BOOST})
        file(CREATE_LINK ${BOOST_EXTRACTED}/boost ${BOOST_BOOST} SYMBOLIC)
    else()
        message("Copying ${BOOST_BOOST}")
        execute_process(
            WORKING_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}
            COMMAND cp -a ${BOOST_EXTRACTED}/boost ${BOOST_BOOST}
        )
    endif()
endif()

add_library(boost INTERFACE)
target_mapped_include_directories(boost INTERFACE ${CMAKE_CURRENT_BINARY_DIR})
# Boost's headers (e.g. flat_map's memmove, -Wnontrivial-memcall) are third-party.
target_include_directories(boost SYSTEM INTERFACE ${CMAKE_CURRENT_BINARY_DIR})

# Boost's sources are named from the top of the archive
# (boost_1_81_0/libs/iostreams/src/gzip.cpp), wherever it was unpacked:
# in the shared directory or in this build directory.
file_prefix_maps(boost_prefix_maps ${BOOST_EXTRACTED} boost_1_81_0/)
add_compile_options(${boost_prefix_maps})

add_library(BoostIostreams
    ${BOOST_EXTRACTED}/libs/iostreams/src/gzip.cpp
    ${BOOST_EXTRACTED}/libs/iostreams/src/zlib.cpp)
target_include_directories(BoostIostreams PRIVATE ${DEP_PREFIX}/include)
target_link_libraries(BoostIostreams PUBLIC boost wasm-base exception-stub -lz)

include(GNUInstallDirs)
# (from the sources: ${BOOST_BOOST} may be a link to them)
install(DIRECTORY ${BOOST_EXTRACTED}/boost TYPE INCLUDE COMPONENT libpsibase)
install(FILES ${BOOST_EXTRACTED}/LICENSE_1_0.txt DESTINATION ${CMAKE_INSTALL_DATADIR}/psibase/licenses RENAME LICENSE.boost COMPONENT libpsibase)
