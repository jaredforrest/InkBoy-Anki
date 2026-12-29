# Build the Rust static archive for the ESP32-S3 and expose it to IDF
# components. Keep the ESP-IDF build and its tested flash layout.
function(inkboy_link_rust component)
    if(NOT TARGET inkboy_rust_archive)
        get_filename_component(repo "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/.." ABSOLUTE)
        find_program(INKBOY_RUST_CARGO NAMES cargo REQUIRED)
        set(INKBOY_RUST_TOOLCHAIN "esp" CACHE STRING "Rustup toolchain (empty for a direct Espressif Cargo executable)")
        set(toolchain_args "")
        if(INKBOY_RUST_TOOLCHAIN)
            list(APPEND toolchain_args "+${INKBOY_RUST_TOOLCHAIN}")
        endif()
        set(rust_target "xtensa-esp32s3-none-elf")
        set(rust_features "menu,app")
        if(INKBOY_GDEM_PROBE)
            string(APPEND rust_features ",panel-probe")
        elseif(INKBOY_PHYSICAL_TEST)
            string(APPEND rust_features ",physical-test")
            if(INKBOY_PHYSICAL_BASELINE)
                string(APPEND rust_features ",physical-baseline")
            endif()
        endif()
        if(INKBOY_STANDALONE_PROBE)
            set(rust_features "standalone-probe")
        endif()
        if(INKBOY_DIAGNOSTICS)
            string(APPEND rust_features ",diagnostics")
        endif()
        if(INKBOY_GDEM_PLAYER)
            string(APPEND rust_features ",gdem")
        endif()
        set(target_dir "${CMAKE_BINARY_DIR}/inkboy-rust")
        set(archive "${target_dir}/${rust_target}/release/libinkboy_ffi.a")
        set(target_abi "${CMAKE_BINARY_DIR}/inkboy-target-abi.rs")
        idf_build_get_property(idf_root IDF_PATH)
        add_custom_command(OUTPUT "${target_abi}"
            COMMAND "${CMAKE_COMMAND}" "-DBUILD_DIR=${CMAKE_BINARY_DIR}"
                "-DPROBE=${repo}/cmake/target_abi.c" "-DOUTPUT=${target_abi}"
                "-DIDF_ROOT=${idf_root}" "-DNM=${CMAKE_NM}" -P "${repo}/cmake/read_target_abi.cmake"
            DEPENDS "${repo}/cmake/target_abi.c" "${repo}/cmake/read_target_abi.cmake"
                "${CMAKE_BINARY_DIR}/compile_commands.json"
            DEPFILE "${target_abi}.d"
            VERBATIM)
        file(GLOB_RECURSE rust_sources CONFIGURE_DEPENDS "${repo}/rust/core/src/*.rs" "${repo}/rust/ffi/src/*.rs")
        add_custom_command(OUTPUT "${archive}"
            COMMAND "${CMAKE_COMMAND}" -E env "INKBOY_TARGET_ABI=${target_abi}"
                "${INKBOY_RUST_CARGO}" ${toolchain_args} build --locked -Z build-std=core
                --release --package inkboy-ffi --features "${rust_features}" --target "${rust_target}" --target-dir "${target_dir}"
                --manifest-path "${repo}/Cargo.toml"
            DEPENDS ${rust_sources} "${target_abi}" "${repo}/Cargo.toml" "${repo}/Cargo.lock"
                "${repo}/rust/core/Cargo.toml" "${repo}/rust/ffi/Cargo.toml"
            WORKING_DIRECTORY "${repo}" VERBATIM)
        add_custom_target(inkboy_rust_build DEPENDS "${archive}")
        add_library(inkboy_rust_archive STATIC IMPORTED GLOBAL)
        set_target_properties(inkboy_rust_archive PROPERTIES IMPORTED_LOCATION "${archive}")
        add_dependencies(inkboy_rust_archive inkboy_rust_build)
    endif()
    # Rust also calls the C components during the incremental migration.
    # Express both directions so static linking rescans the mutually dependent archives.
    target_link_libraries(${component} PUBLIC inkboy_rust_archive)
    target_link_libraries(inkboy_rust_archive INTERFACE ${component})
endfunction()
