cmake_minimum_required(VERSION 3.22)

set(CMAKE_EXPORT_COMPILE_COMMANDS ON)
set(IDF_TARGET "esp32s3" CACHE STRING "Waveshare V2 target")
set(EXTRA_COMPONENT_DIRS "${CMAKE_CURRENT_LIST_DIR}/components/esp32-ws154/components")
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
if(INKBOY_GDEM_PLAYER)
    idf_build_set_property(COMPILE_DEFINITIONS "WS154_PANEL_GDEM0189T61=1" APPEND)
endif()
if(INKBOY_GDEM0189T61_FIRST_LIGHT)
    # Standalone first light has no game, network or study dependencies.
    set(COMPONENTS main)
endif()
project(inkboy)

# Keep the upstream display submodule pinned. Rust supplies these ABI-
# compatible modules in the production component.
if(NOT INKBOY_GDEM0189T61_FIRST_LIGHT)
    idf_component_get_property(inkboy_epd_component epd_fast COMPONENT_LIB)
    get_target_property(inkboy_epd_sources ${inkboy_epd_component} SOURCES)
    list(FILTER inkboy_epd_sources EXCLUDE REGEX "(^|/)(drive_counters|game_view|epd_present|gray_plan|gray_doses|fast_display|gray_plan_parallel|gray_recovery)\\.c$")
    set_property(TARGET ${inkboy_epd_component} PROPERTY SOURCES "${inkboy_epd_sources}")
    # IDF registers a static component. Retain its public ABI header as its
    # source while the Rust archive supplies the entire implementation.
    target_sources(${inkboy_epd_component} PRIVATE "${CMAKE_CURRENT_LIST_DIR}/main/gray_parallel_bridge.h")
    set_property(TARGET ${inkboy_epd_component} PROPERTY LINKER_LANGUAGE C)
    include("${CMAKE_CURRENT_LIST_DIR}/cmake/inkboy_rust.cmake")
    inkboy_link_rust(${inkboy_epd_component})
endif()

if(NOT INKBOY_GDEM0189T61_FIRST_LIGHT)
    idf_component_get_property(inkboy_power_component ws154_power COMPONENT_LIB)
    get_target_property(inkboy_power_sources ${inkboy_power_component} SOURCES)
    list(FILTER inkboy_power_sources EXCLUDE REGEX "(^|/)ws154_power\\.c$")
    set_property(TARGET ${inkboy_power_component} PROPERTY SOURCES "${inkboy_power_sources}")
    inkboy_link_rust(${inkboy_power_component})
endif()

if(NOT INKBOY_GDEM0189T61_FIRST_LIGHT)
    idf_component_get_property(inkboy_audio_component game_audio COMPONENT_LIB)
    get_target_property(inkboy_audio_sources ${inkboy_audio_component} SOURCES)
    list(FILTER inkboy_audio_sources EXCLUDE REGEX "(^|/)game_audio\\.c$")
    set_property(TARGET ${inkboy_audio_component} PROPERTY SOURCES "${inkboy_audio_sources}")
    target_sources(${inkboy_audio_component} PRIVATE "${CMAKE_CURRENT_LIST_DIR}/main/game_audio_sdk.c")
    target_include_directories(${inkboy_audio_component} PRIVATE "${CMAKE_CURRENT_LIST_DIR}/components/esp32-ws154/components/game_audio")
    inkboy_link_rust(${inkboy_audio_component})
endif()
