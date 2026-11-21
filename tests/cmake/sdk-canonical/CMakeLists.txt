cmake_minimum_required(VERSION 3.20)
project(psibase_canonical_sdk_leaf LANGUAGES CXX)
enable_testing()
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)
get_filename_component(psibase_root "${CMAKE_CURRENT_LIST_DIR}/../../.." ABSOLUTE)
set(PSIBASE_CANONICAL_PSIO_EXPECTED_HEAD ac57a5220bd128cf3ed5050cea14f51526599bb1 CACHE STRING
    "Exact reviewed canonical PSIO development revision")
set(PSIBASE_LEGACY_SDK_ROOT "" CACHE PATH "Unmodified legacy SDK for independent native parity")
if(NOT FETCHCONTENT_SOURCE_DIR_PSIO)
    message(FATAL_ERROR "Pass an explicit FETCHCONTENT_SOURCE_DIR_PSIO for this dormant development proof")
endif()
include("${psibase_root}/cmake/PsibaseDependencies.cmake")
psibase_acquire_dependency(psio)
find_package(Git REQUIRED)
execute_process(COMMAND "${CMAKE_COMMAND}" -E env GIT_OPTIONAL_LOCKS=0
    "${GIT_EXECUTABLE}" -C "${psio_SOURCE_DIR}" rev-parse HEAD
    RESULT_VARIABLE result OUTPUT_VARIABLE head OUTPUT_STRIP_TRAILING_WHITESPACE)
if(NOT result EQUAL 0 OR NOT head STREQUAL PSIBASE_CANONICAL_PSIO_EXPECTED_HEAD)
    message(FATAL_ERROR "Unexpected canonical PSIO revision: ${head}")
endif()
execute_process(COMMAND "${CMAKE_COMMAND}" -E env GIT_OPTIONAL_LOCKS=0
    "${GIT_EXECUTABLE}" -C "${psio_SOURCE_DIR}" status --porcelain
    RESULT_VARIABLE result OUTPUT_VARIABLE status OUTPUT_STRIP_TRAILING_WHITESPACE)
if(NOT result EQUAL 0 OR status)
    message(FATAL_ERROR "The qualified canonical PSIO source must be clean")
endif()
file(WRITE "${CMAKE_BINARY_DIR}/canonical-source.txt"
    "source=${psio_SOURCE_DIR}\nhead=${head}\noverride=${FETCHCONTENT_SOURCE_DIR_PSIO}\n")
add_executable(canonical-sdk-names names.cpp)
target_compile_definitions(canonical-sdk-names PRIVATE PSIBASE_CANONICAL_PSIO=1)
target_include_directories(canonical-sdk-names PRIVATE "${psibase_root}/libraries/psibase/common/include")
target_link_libraries(canonical-sdk-names PRIVATE psio::psio)
add_test(NAME canonical-sdk-names COMMAND canonical-sdk-names)
add_executable(canonical-sdk-actions actions.cpp)
target_compile_definitions(canonical-sdk-actions PRIVATE PSIBASE_CANONICAL_PSIO=1)
target_include_directories(canonical-sdk-actions PRIVATE "${psibase_root}/libraries/psibase/common/include")
target_link_libraries(canonical-sdk-actions PRIVATE psio::psio)
add_test(NAME canonical-sdk-actions COMMAND canonical-sdk-actions)
if(PSIBASE_LEGACY_SDK_ROOT)
    find_package(Boost REQUIRED)
    add_executable(legacy-sdk-names names.cpp "${PSIBASE_LEGACY_SDK_ROOT}/libraries/psio/src/from_json.cpp")
    target_compile_features(legacy-sdk-names PRIVATE cxx_std_23)
    target_include_directories(legacy-sdk-names PRIVATE
        "${PSIBASE_LEGACY_SDK_ROOT}/libraries/psibase/common/include"
        "${PSIBASE_LEGACY_SDK_ROOT}/libraries/psio/include"
        "${PSIBASE_LEGACY_SDK_ROOT}/external/rapidjson/include")
    target_link_libraries(legacy-sdk-names PRIVATE Boost::headers)
    find_package(Python3 REQUIRED COMPONENTS Interpreter)
    add_test(NAME canonical-sdk-name-parity COMMAND "${Python3_EXECUTABLE}"
        "${CMAKE_CURRENT_LIST_DIR}/compare.py" $<TARGET_FILE:legacy-sdk-names> $<TARGET_FILE:canonical-sdk-names>)
    add_executable(legacy-sdk-actions actions.cpp)
    target_compile_features(legacy-sdk-actions PRIVATE cxx_std_23)
    target_include_directories(legacy-sdk-actions PRIVATE
        "${PSIBASE_LEGACY_SDK_ROOT}/libraries/psibase/common/include"
        "${PSIBASE_LEGACY_SDK_ROOT}/libraries/psio/include"
        "${PSIBASE_LEGACY_SDK_ROOT}/external/rapidjson/include")
    target_link_libraries(legacy-sdk-actions PRIVATE Boost::headers)
    add_test(NAME canonical-sdk-action-parity COMMAND "${Python3_EXECUTABLE}"
        "${CMAKE_CURRENT_LIST_DIR}/compare.py" $<TARGET_FILE:legacy-sdk-actions> $<TARGET_FILE:canonical-sdk-actions>)
endif()
