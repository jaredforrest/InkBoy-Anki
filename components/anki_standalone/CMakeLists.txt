set(native "${CMAKE_CURRENT_LIST_DIR}/../../standalone/native")
set(sqlite "${CMAKE_CURRENT_LIST_DIR}/../../standalone/vendor/sqlite")
set(zstd "${CMAKE_CURRENT_LIST_DIR}/../../standalone/vendor/zstd")
file(GLOB zstd_compression "${zstd}/compress/*.c")
file(GLOB zstd_sources "${zstd}/common/*.c" "${zstd}/decompress/*.c")
set(native_names esp_transport)
set(native_sources "")
foreach(name IN LISTS native_names)
    list(APPEND native_sources "${native}/${name}.c")
endforeach()
idf_component_register(SRCS ${native_sources} "${sqlite}/sqlite3.c" ${zstd_sources} ${zstd_compression}
                       INCLUDE_DIRS "${native}" "${sqlite}" "${zstd}"
                       REQUIRES espressif__cjson esp_http_client mbedtls heap)
# The outgoing Anki wire codec uses Zstandard level 1 (fast strategy) only.
# Keep all decompression formats and SQLite's required read-only capabilities.
set(codec_defines "${CMAKE_CURRENT_LIST_DIR}/../../standalone/codec-defines.txt")
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${codec_defines}")
file(STRINGS "${codec_defines}" codec_flags)
target_compile_definitions(${COMPONENT_LIB} PRIVATE ${codec_flags})
target_compile_options(${COMPONENT_LIB} PRIVATE -Wno-error=unused-function -Wno-error=unused-variable -Wno-error=deprecated-declarations)

# Outbound requests are small; prioritize size for the compressor, while
# collection decompression keeps the performance build.
set_source_files_properties(${zstd_compression} PROPERTIES COMPILE_OPTIONS "-Os")
set_source_files_properties("${sqlite}/sqlite3.c" PROPERTIES COMPILE_OPTIONS "-Wno-error=empty-body;-Wno-error=unused-value;-Os")

include("${CMAKE_CURRENT_LIST_DIR}/../../cmake/inkboy_rust.cmake")
inkboy_link_rust(${COMPONENT_LIB})
