function(add suffix)
    add_user_service("${suffix}" Packages-TestService TestService.cpp)
endfunction(add)

conditional_add()

add_user_test(Packages Packages-test.cpp)
