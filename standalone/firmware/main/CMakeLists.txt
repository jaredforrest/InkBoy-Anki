if(NOT EXISTS "$ENV{INKBOY_ZSTD}/lib/zstd.h")
    message(FATAL_ERROR "Set INKBOY_ZSTD to the pinned zstd source checkout")
endif()
if(NOT EXISTS "$ENV{INKBOY_SQLITE}/sqlite3.c")
    message(FATAL_ERROR "Set INKBOY_SQLITE to the pinned SQLite amalgamation directory")
endif()
set(zstd "$ENV{INKBOY_ZSTD}/lib")
file(GLOB zstd_sources "${zstd}/common/*.c" "${zstd}/compress/*.c" "${zstd}/decompress/*.c")
set(repo "${CMAKE_CURRENT_LIST_DIR}/../../..")
set(board "${repo}/components/esp32-ws154/components")
idf_component_register(SRCS "$ENV{INKBOY_SQLITE}/sqlite3.c" ${zstd_sources}
                       PRIV_INCLUDE_DIRS "${repo}/main" "${board}/ws154_power/include" "${board}/ws154_pins/include"
                            "${board}/ssd1681_fast/include" "${board}/epd_fast/include" "${board}/game_audio/include"
                            "${repo}/components/esp32-gameboy/include" "${repo}/components/esp32-gameboy/src/gb_core"
                            "${repo}/components/esp32-gameboy/src/storage"
                            "${repo}/components/esp32-gameboy/src/controller"
    INCLUDE_DIRS "${zstd}" "$ENV{INKBOY_SQLITE}"
    PRIV_REQUIRES espressif__cjson esp_http_client mbedtls
        esp_driver_gpio esp_pm esp_wifi nvs_flash esp_timer esp_hw_support esp_driver_i2c esp_driver_i2s
        esp_driver_spi esp_driver_usb_serial_jtag fatfs)
target_compile_definitions(${COMPONENT_LIB} PRIVATE ZSTD_DISABLE_ASM=1 ZSTD_LEGACY_SUPPORT=0
    SQLITE_OS_OTHER=1 INKBOY_SQLITE_OS_OTHER SQLITE_THREADSAFE=0 SQLITE_OMIT_LOAD_EXTENSION
    SQLITE_TEMP_STORE=3)
target_compile_options(${COMPONENT_LIB} PRIVATE -Wno-error=unused-function -Wno-error=unused-variable)

set(INKBOY_STANDALONE_PROBE ON)
include("${CMAKE_CURRENT_LIST_DIR}/../../../cmake/inkboy_rust.cmake")
inkboy_link_rust(${COMPONENT_LIB})
