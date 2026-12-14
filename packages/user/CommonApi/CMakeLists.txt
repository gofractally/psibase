function(add suffix)
    add_system_service("${suffix}" CommonApi src/CommonApi.cpp)
endfunction(add)

downloadThirdParty(
    "https://unpkg.com/htm@3.1.0/dist/htm.module.js"
    "ab33dd3f38059b9be4d5f5350128eefb2356639c4e0bbe9d9e8b3ba75847e9e4"
)
downloadThirdParty(
    "https://unpkg.com/react@18.3.1/umd/react.production.min.js"
    "d949f1c3687aedadcedac85261865f29b17cd273997e7f6b2bfc53b2f9d4c4dd"
)
downloadThirdParty(
    "https://unpkg.com/react-dom@18.3.1/umd/react-dom.production.min.js"
    "35f4f974f4b2bcd44da73963347f8952e341f83909e4498227d4e26b98f66f0d"
)

conditional_add()
