# The store deploys an app folder. Build it on request from the same WasmPow
# package used for native installations and tests.
add_custom_target(LuckyBlock
    COMMAND node "${CMAKE_CURRENT_LIST_DIR}/tools/app-folder.mjs"
            "${SERVICE_DIR}/WasmPow.psi"
            "${CMAKE_CURRENT_BINARY_DIR}/share/psibase/apps/LuckyBlock.app"
    COMMENT "Assembling LuckyBlock.app for the Psibase AppStore"
    VERBATIM
)
add_dependencies(LuckyBlock WasmPow_ext)
