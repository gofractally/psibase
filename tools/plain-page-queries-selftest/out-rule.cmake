# The rule for the OUT of psibase_plain_page_queries
# (cmake/PlainPageQueriesOut.cmake), on paths of this tree. No build is needed:
#
#   cmake -DSOURCE_DIR=<the source tree> -DBUILD_DIR=<a build directory> -P out-rule.cmake
#
# It prints each case with the rule's answer and fails when one is not the
# answer expected.
include(${CMAKE_CURRENT_LIST_DIR}/../../cmake/PlainPageQueriesOut.cmake)
foreach(needed SOURCE_DIR BUILD_DIR)
    if(NOT ${needed})
        message(FATAL_ERROR "-D${needed}=<dir> is not given")
    endif()
endforeach()
set(here ${SOURCE_DIR}/tools/plain-page-queries-selftest)
set(wrong 0)
foreach(case
        "accepted|${BUILD_DIR}/plain-page-queries-selftest"
        "accepted|${here}/dist"
        "refused|${here}/generated"
        "refused|${here}/queries"
        "refused|${here}/dist/inner"
        # (A directory named dist that git does not ignore: it is not in the tree.)
        "refused|${SOURCE_DIR}/../not-in-the-tree/dist")
    string(REGEX REPLACE "^([a-z]+)\\|(.*)$" "\\1" expected "${case}")
    string(REGEX REPLACE "^([a-z]+)\\|(.*)$" "\\2" out "${case}")
    psibase_plain_page_queries_out_refusal(refusal "${out}" "${SOURCE_DIR}" "${BUILD_DIR}")
    if(refusal STREQUAL "")
        set(answer accepted)
    else()
        set(answer refused)
    endif()
    message("${answer}: ${out}")
    if(refusal)
        message("    ${refusal}")
    endif()
    if(NOT answer STREQUAL expected)
        message("FAIL: ${out} is ${answer}, and ${expected} was expected")
        set(wrong 1)
    endif()
endforeach()
if(wrong)
    message(FATAL_ERROR "the rule for OUT does not answer as expected")
endif()
