if(INKBOY_GDEM_PROBE AND (NOT INKBOY_GDEM_PLAYER OR INKBOY_GDEM0189T61_FIRST_LIGHT))
    message(FATAL_ERROR "GDEM probe requires INKBOY_GDEM_PLAYER and cannot be combined with first light")
endif()

if(INKBOY_GDEM0189T61_FIRST_LIGHT)
    idf_component_register(SRCS "../rust/first-light/lib.rs" INCLUDE_DIRS "."
        REQUIRES ws154_pins ws154_power esp_driver_gpio esp_driver_spi esp_driver_usb_serial_jtag esp_timer)
    set_property(TARGET ${COMPONENT_LIB} PROPERTY LINKER_LANGUAGE C)
    include("${CMAKE_CURRENT_LIST_DIR}/../cmake/inkboy_rust.cmake")
    inkboy_link_rust(${COMPONENT_LIB})
    return()
endif()

set(inkboy_entry)
if(INKBOY_GDEM_PROBE)
    set(inkboy_entry "gdem_probe.c")
endif()

idf_component_register(SRCS ${inkboy_entry} "../rust/ffi/src/platform/startup.rs"
    INCLUDE_DIRS "." PRIV_REQUIRES esp_driver_usb_serial_jtag esp_pm espressif__esp_tinyusb REQUIRES anki_standalone espressif__cjson game_audio ble_gamepad nvs_flash fatfs esp32-gameboy epd_fast ssd1681_fast ws154_pins ws154_power esp_timer esp_driver_gpio esp_driver_i2c esp_hw_support esp_wifi esp_netif esp_event esp_http_client)

set_property(TARGET ${COMPONENT_LIB} PROPERTY LINKER_LANGUAGE C)
include("${CMAKE_CURRENT_LIST_DIR}/../cmake/inkboy_rust.cmake")
inkboy_link_rust(${COMPONENT_LIB})

if(INKBOY_DIAGNOSTICS)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE INKBOY_DIAGNOSTICS=1)
endif()

if(INKBOY_GDEM_PROBE)
    if(NOT INKBOY_GDEM_PROBE_ROM)
        set(INKBOY_GDEM_PROBE_ROM "${CMAKE_CURRENT_LIST_DIR}/../roms/big2small.gb")
    endif()
    target_add_binary_data(${COMPONENT_LIB} "${INKBOY_GDEM_PROBE_ROM}" BINARY RENAME_TO probe_rom)
endif()

if(INKBOY_GDEM_PLAYER)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE INKBOY_GDEM_PLAYER=1)
endif()

if(INKBOY_PHYSICAL_TEST)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE INKBOY_PHYSICAL_TEST=1)
    if(INKBOY_PHYSICAL_BASELINE)
        target_compile_definitions(${COMPONENT_LIB} PRIVATE INKBOY_PHYSICAL_BASELINE=1)
    endif()
    target_add_binary_data(${COMPONENT_LIB} "${CMAKE_CURRENT_SOURCE_DIR}/../roms/big2small.gb" BINARY)
endif()
