# Use the Anki component’s Zstandard compile command and SDK headers.
# Extract compile-time values without attempting to run Xtensa code.
file(READ "${BUILD_DIR}/compile_commands.json" commands)
string(REGEX MATCH "{[^{}]*\"file\"[ \t\r\n]*:[ \t\r\n]*\"[^\"]*/common/entropy_common\\.c\"[^{}]*}" entry "${commands}")
if(NOT entry)
    message(FATAL_ERROR "Cannot find the ESP-IDF Anki codec compilation command")
endif()
string(JSON command GET "${entry}" command)
string(JSON source GET "${entry}" file)
string(JSON directory GET "${entry}" directory)
separate_arguments(args NATIVE_COMMAND "${command}")
get_filename_component(managed "${PROBE}/../../managed_components" ABSOLUTE)
list(APPEND args "-DCFG_TUSB_MCU=OPT_MCU_ESP32S3" "-I${managed}/espressif__esp_tinyusb/include" "-I${managed}/espressif__tinyusb/src")
list(REMOVE_ITEM args "${source}")
list(FIND args "-o" index)
if(index LESS 0)
    message(FATAL_ERROR "No output argument in ESP-IDF compilation command")
endif()
list(REMOVE_AT args ${index})
list(REMOVE_AT args ${index})
execute_process(COMMAND ${args} "${PROBE}" -o "${OUTPUT}.o"
    -MD -MF "${OUTPUT}.d" -MT "${OUTPUT}"
    WORKING_DIRECTORY "${directory}" COMMAND_ERROR_IS_FATAL ANY)
execute_process(COMMAND "${NM}" -S --format=posix "${OUTPUT}.o"
    OUTPUT_VARIABLE symbols COMMAND_ERROR_IS_FATAL ANY)
string(REGEX MATCHALL "inkboy_abi_[A-Za-z0-9_]+ [A-Za-z] [0-9a-fA-F]+ [0-9a-fA-F]+" matches "${symbols}")
if(NOT matches)
    message(FATAL_ERROR "No target ABI constants extracted")
endif()
set(content "// Generated from the actual ESP-IDF compiler and headers.\n")
foreach(symbol IN LISTS matches)
    string(REGEX MATCH "inkboy_abi_([A-Za-z0-9_]+) [A-Za-z] [0-9a-fA-F]+ ([0-9a-fA-F]+)" _ "${symbol}")
    math(EXPR value "0x${CMAKE_MATCH_2} - 1")
    string(APPEND content "pub const ${CMAKE_MATCH_1}: usize = ${value};\n")
endforeach()
# Build an SDK-specific default configuration without running target code.
string(REGEX REPLACE "nm$" "objdump" dump "${NM}")
string(REGEX REPLACE "nm$" "objcopy" copy "${NM}")
execute_process(COMMAND "${dump}" -r -j .inkboy_wifi "${OUTPUT}.o"
    OUTPUT_VARIABLE relocations COMMAND_ERROR_IS_FATAL ANY)
string(REGEX MATCHALL "R_XTENSA_[^\n]+" entries "${relocations}")
if(NOT entries MATCHES "^R_XTENSA_32 +g_wifi_osi_funcs$" OR
   NOT relocations MATCHES "00000000 R_XTENSA_32 +g_wifi_osi_funcs")
    message(FATAL_ERROR "Review new SDK Wi-Fi initializer pointers before linking")
endif()
execute_process(COMMAND "${copy}" -O binary -j .inkboy_wifi "${OUTPUT}.o" "${OUTPUT}.wifi"
    COMMAND_ERROR_IS_FATAL ANY)
file(READ "${OUTPUT}.wifi" defaults HEX)
string(REGEX REPLACE "([0-9a-f][0-9a-f])" "0x\\1," bytes "${defaults}")
string(APPEND content "pub const WIFI_DEFAULTS: [u8; WIFI_INIT_SIZE] = [${bytes}];\n")
file(WRITE "${OUTPUT}.tmp" "${content}")
execute_process(COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${OUTPUT}.tmp" "${OUTPUT}"
    COMMAND_ERROR_IS_FATAL ANY)
