# Packages that have left the tree.
#
# A build folder made before a package left still holds its .psi. The package
# index (index.json) no longer names it, so `psibase install` and a boot from
# the folder do not see it, but everything that LISTS the folder does: the
# schema and client-state documents, the import checks (tools/check-*.py),
# .github/scripts/publish.sh. So the file is removed when the build is
# configured, by its literal name. A package that leaves the tree is added to
# this list in the change that removes it.
#
#   include(cmake/RetiredPackages.cmake)   after SERVICE_DIR is set
#   cmake -DSERVICE_DIR=<folder> -P cmake/RetiredPackages.cmake   by hand
set(PSIBASE_RETIRED_PACKAGES
    Exchange
    Ex
    Psi
    Workshop
    Chat
    Mail
    Teams
    UnionVote
    Cli
    # The packages outside the smallest boot, which left together
    Activity
    AuthRecover
    BrotliCodec
    Contacts
    Escrow
    Evaluations
    Favor
    Forum
    Genesis
    Identity
    Invite
    InviteService
    KeyNotes
    Mailbox
    Mining
    PowerPlay
    SingleProd
    Subgroups
    WebCrypto
    WsAuth
    Www
    # The billing app's two packages, and the network settings app
    VirtualServer
    TestStorage
    Config
    # The old price adjuster, and the mining app's name before PowerPlay
    DiffAdjust
    LuckyBlock
    # The credentials service, for a transaction sent without an account
    Credentials
)

if(NOT DEFINED SERVICE_DIR OR SERVICE_DIR STREQUAL "")
    message(FATAL_ERROR "RetiredPackages: SERVICE_DIR is not set")
endif()
foreach(retired IN LISTS PSIBASE_RETIRED_PACKAGES)
    if(EXISTS "${SERVICE_DIR}/${retired}.psi")
        file(REMOVE "${SERVICE_DIR}/${retired}.psi")
        message(STATUS "Removed the retired package ${SERVICE_DIR}/${retired}.psi")
    endif()
endforeach()
