# Where psibase_plain_page_queries (web-apps.cmake) may write: the rule for
# its OUT, apart from the function so that it can be run without a build
# (tools/plain-page-queries-selftest/out-rule.cmake).
#
#   psibase_plain_page_queries_out_refusal(<result> <out> <source dir> <build dir>)
#
# Sets <result> to the empty string when <out> (an absolute path) is
# accepted, and to the reason when it is refused. OUT is accepted when it is
#
# - under the build directory, or
# - a directory named `dist` that git ignores (`git -C <source dir>
#   check-ignore`): the tree's place for a build output that a package takes
#   (a package's `data` names a directory of the source tree).
#
# Without git, or when <source dir> is not a checkout, a directory named
# `dist` is accepted and a line says that it was not checked.
function(psibase_plain_page_queries_out_refusal result out source_dir build_dir)
    set(rule "OUT must be under the build directory or a git-ignored dist directory")
    set(${result} "" PARENT_SCOPE)
    cmake_path(IS_PREFIX build_dir "${out}" NORMALIZE in-the-build)
    if(in-the-build)
        return()
    endif()
    cmake_path(GET out FILENAME last)
    if(NOT last STREQUAL "dist")
        set(${result} "${rule}: ${out} is neither" PARENT_SCOPE)
        return()
    endif()
    find_package(Git QUIET)
    set(checkout 1)
    if(Git_FOUND)
        execute_process(COMMAND "${GIT_EXECUTABLE}" -C "${source_dir}" rev-parse --is-inside-work-tree
            RESULT_VARIABLE checkout OUTPUT_QUIET ERROR_QUIET)
    endif()
    if(NOT checkout EQUAL 0)
        message(STATUS "psibase_plain_page_queries: ${out} is accepted as a dist directory; that git ignores it was not checked (no git, or ${source_dir} is not a checkout)")
        return()
    endif()
    execute_process(COMMAND "${GIT_EXECUTABLE}" -C "${source_dir}" check-ignore -q "${out}"
        RESULT_VARIABLE ignored OUTPUT_QUIET ERROR_QUIET)
    if(NOT ignored EQUAL 0)
        set(${result} "${rule}: git does not ignore ${out}" PARENT_SCOPE)
    endif()
endfunction()
