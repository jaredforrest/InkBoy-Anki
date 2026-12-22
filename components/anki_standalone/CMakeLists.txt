set(native "${CMAKE_CURRENT_LIST_DIR}/../../standalone/native")
set(sqlite "${CMAKE_CURRENT_LIST_DIR}/../../standalone/vendor/sqlite")
set(zstd "${CMAKE_CURRENT_LIST_DIR}/../../standalone/vendor/zstd")
file(GLOB zstd_sources "${zstd}/common/*.c" "${zstd}/compress/*.c" "${zstd}/decompress/*.c")
set(native_names collection deck_config deck_wire esp_transport font_atlas card_layout media_name fsrs protobuf review_journal review_record scheduler snapshot_vfs study_session study_time template_layout sync_client sync_wire)
set(native_sources "")
foreach(name IN LISTS native_names)
    list(APPEND native_sources "${native}/${name}.c")
endforeach()
idf_component_register(SRCS ${native_sources} "${sqlite}/sqlite3.c" ${zstd_sources}
                       INCLUDE_DIRS "${native}" "${sqlite}" "${zstd}"
                       REQUIRES espressif__cjson esp_http_client mbedtls heap)
target_compile_definitions(${COMPONENT_LIB} PRIVATE ZSTD_DISABLE_ASM=1 ZSTD_LEGACY_SUPPORT=0 SQLITE_OS_OTHER=1
    INKBOY_SQLITE_OS_OTHER SQLITE_THREADSAFE=0 SQLITE_OMIT_LOAD_EXTENSION SQLITE_TEMP_STORE=3
    SQLITE_OMIT_DEPRECATED SQLITE_OMIT_UTF16 SQLITE_OMIT_SHARED_CACHE)
target_compile_options(${COMPONENT_LIB} PRIVATE -Wno-error=unused-function -Wno-error=unused-variable -Wno-error=deprecated-declarations)

set_source_files_properties("${sqlite}/sqlite3.c" PROPERTIES COMPILE_OPTIONS "-Wno-error=empty-body;-Wno-error=unused-value;-Os")
