# Minimal, self-written CMake wrapper for LibRaw (SPEC-F01 route B, T-F01-03).
# Does not use third-party LibRaw-cmake (license/maintenance unverified, Q7).
# Source list matches third_party/libraw/Makefile.am (lib_libraw_a_SOURCES, 79 files)
# and is parsed by crates/literaw-raw-sys/build/vendored.rs (route C) as single source of truth.
cmake_minimum_required(VERSION 3.20)
project(literaw_libraw LANGUAGES C CXX)

set(LIBRAW_SRC "" CACHE PATH "Path to the LibRaw checkout (default: third_party/libraw)")
option(LIBRAW_USE_OPENMP "Enable OpenMP (OFF: avoids vcomp140.dll and rayon contention, Q5)" OFF)
option(LIBRAW_USE_ZLIB "Enable zlib for DNG deflate (contracts/raw-sys-build.md §4)" ON)
option(LIBRAW_USE_JPEG "Enable libjpeg/libjpeg-turbo for DNG lossy (contracts/raw-sys-build.md §4)" ON)
option(LIBRAW_USE_JASPER "Enable JasPer JPEG2000 (must stay OFF per REQ-F01-12)" OFF)
option(BUILD_SHARED_LIBS "Build shared library (DLL on Windows, required for LGPL-2.1)" ON)

if(LIBRAW_USE_JASPER)
  message(FATAL_ERROR "LIBRAW_USE_JASPER=ON is disallowed by SPEC-F01 (REQ-F01-12)")
endif()

if(NOT LIBRAW_SRC)
  get_filename_component(_libraw_src "${CMAKE_CURRENT_LIST_DIR}/../../third_party/libraw" ABSOLUTE)
elseif(IS_ABSOLUTE "${LIBRAW_SRC}")
  set(_libraw_src "${LIBRAW_SRC}")
else()
  # Accept paths relative to repo root (CI uses -DLIBRAW_SRC=third_party/libraw)
  # or relative to this CMakeLists.txt directory.
  get_filename_component(_cand_repo "${CMAKE_CURRENT_LIST_DIR}/../../${LIBRAW_SRC}" ABSOLUTE)
  get_filename_component(_cand_here "${CMAKE_CURRENT_SOURCE_DIR}/${LIBRAW_SRC}" ABSOLUTE)
  if(EXISTS "${_cand_repo}/libraw/libraw.h")
    set(_libraw_src "${_cand_repo}")
  else()
    set(_libraw_src "${_cand_here}")
  endif()
endif()

if(NOT EXISTS "${_libraw_src}/libraw/libraw.h")
  message(FATAL_ERROR "Invalid LIBRAW_SRC (missing libraw/libraw.h): ${_libraw_src}")
endif()

# Exact 79 source files from LibRaw 0.22.3 Makefile.am (lib_libraw_a_SOURCES).
# Never compiles RawSpeed*, GoPro SDK, or GPL demosaic packs (Constitution 8.2, REQ-F01-08).
set(LIBRAW_SOURCES
  src/libraw_c_api.cpp
  src/libraw_datastream.cpp
  src/decoders/canon_600.cpp
  src/decoders/crx.cpp
  src/decoders/pana8.cpp
  src/decoders/decoders_dcraw.cpp
  src/decoders/sonycc.cpp
  src/decompressors/losslessjpeg.cpp
  src/decoders/decoders_libraw_dcrdefs.cpp
  src/decoders/olympus14.cpp
  src/decoders/decoders_libraw.cpp
  src/decoders/dng.cpp
  src/decoders/fp_dng.cpp
  src/decoders/fuji_compressed.cpp
  src/decoders/generic.cpp
  src/decoders/kodak_decoders.cpp
  src/decoders/load_mfbacks.cpp
  src/decoders/smal.cpp
  src/decoders/unpack_thumb.cpp
  src/decoders/unpack.cpp
  src/demosaic/aahd_demosaic.cpp
  src/demosaic/ahd_demosaic.cpp
  src/demosaic/dcb_demosaic.cpp
  src/demosaic/dht_demosaic.cpp
  src/demosaic/misc_demosaic.cpp
  src/demosaic/xtrans_demosaic.cpp
  src/integration/dngsdk_glue.cpp
  src/integration/rawspeed_glue.cpp
  src/metadata/adobepano.cpp
  src/metadata/canon.cpp
  src/metadata/ciff.cpp
  src/metadata/cr3_parser.cpp
  src/metadata/epson.cpp
  src/metadata/exif_gps.cpp
  src/metadata/fuji.cpp
  src/metadata/identify_tools.cpp
  src/metadata/identify.cpp
  src/metadata/kodak.cpp
  src/metadata/leica.cpp
  src/metadata/makernotes.cpp
  src/metadata/mediumformat.cpp
  src/metadata/minolta.cpp
  src/metadata/misc_parsers.cpp
  src/metadata/nikon.cpp
  src/metadata/normalize_model.cpp
  src/metadata/olympus.cpp
  src/metadata/hasselblad_model.cpp
  src/metadata/p1.cpp
  src/metadata/pentax.cpp
  src/metadata/samsung.cpp
  src/metadata/sony.cpp
  src/metadata/tiff.cpp
  src/postprocessing/aspect_ratio.cpp
  src/postprocessing/dcraw_process.cpp
  src/postprocessing/mem_image.cpp
  src/postprocessing/postprocessing_aux.cpp
  src/postprocessing/postprocessing_utils_dcrdefs.cpp
  src/postprocessing/postprocessing_utils.cpp
  src/preprocessing/ext_preprocess.cpp
  src/preprocessing/raw2image.cpp
  src/preprocessing/subtract_black.cpp
  src/tables/cameralist.cpp
  src/tables/colorconst.cpp
  src/tables/colordata.cpp
  src/tables/wblists.cpp
  src/utils/curves.cpp
  src/utils/decoder_info.cpp
  src/utils/init_close_utils.cpp
  src/utils/open.cpp
  src/utils/phaseone_processing.cpp
  src/utils/read_utils.cpp
  src/utils/thumb_utils.cpp
  src/utils/utils_dcraw.cpp
  src/utils/utils_libraw.cpp
  src/write/apply_profile.cpp
  src/write/file_write.cpp
  src/write/tiff_writer.cpp
  src/x3f/x3f_parse_process.cpp
  src/x3f/x3f_utils_patched.cpp
)

set(_srcs "")
foreach(_rel IN LISTS LIBRAW_SOURCES)
  list(APPEND _srcs "${_libraw_src}/${_rel}")
endforeach()

add_library(raw ${_srcs})
set_target_properties(raw PROPERTIES
  CXX_STANDARD 14
  CXX_STANDARD_REQUIRED ON
  POSITION_INDEPENDENT_CODE ON
)
target_include_directories(raw PRIVATE "${_libraw_src}")

if(WIN32)
  set_target_properties(raw PROPERTIES OUTPUT_NAME libraw)
  if(BUILD_SHARED_LIBS)
    # LIBRAW_NODLL is intentionally omitted so DllDef expands to __declspec(dllexport).
    target_compile_definitions(raw PRIVATE LIBRAW_BUILDLIB _CRT_SECURE_NO_WARNINGS)
  else()
    target_compile_definitions(raw PRIVATE LIBRAW_NODLL _CRT_SECURE_NO_WARNINGS)
  endif()
  target_link_libraries(raw PRIVATE ws2_32)
  if(MSVC)
    target_compile_options(raw PRIVATE /EHsc /W0)
  endif()
else()
  find_package(Threads REQUIRED)
  target_link_libraries(raw PRIVATE Threads::Threads m)
  target_compile_options(raw PRIVATE -w)
endif()

# Helper: locate runtime DLLs next to an imported CMake target or library list on Windows.
# Handles generator-tagged library lists ("optimized;foo.lib;debug;food.lib") safely.
function(_literaw_collect_runtime_dlls out_var target_name libs_list)
  set(_patterns ${ARGN})
  set(_found "${${out_var}}")
  set(_candidate_dirs "")

  if(TARGET "${target_name}")
    foreach(_prop IN ITEMS IMPORTED_LOCATION_RELEASE IMPORTED_LOCATION IMPORTED_IMPLIB_RELEASE IMPORTED_IMPLIB)
      get_target_property(_val "${target_name}" "${_prop}")
      if(_val AND NOT _val MATCHES "-NOTFOUND$")
        if(_val MATCHES "\\.dll$")
          list(APPEND _found "${_val}")
        else()
          get_filename_component(_lib_dir "${_val}" DIRECTORY)
          get_filename_component(_bin_dir "${_lib_dir}/../bin" ABSOLUTE)
          list(APPEND _candidate_dirs "${_bin_dir}")
        endif()
      endif()
    endforeach()
  endif()

  foreach(_entry IN LISTS libs_list)
    if(_entry STREQUAL "optimized" OR _entry STREQUAL "debug" OR _entry STREQUAL "general")
      continue()
    endif()
    if(EXISTS "${_entry}")
      if(_entry MATCHES "\\.dll$")
        list(APPEND _found "${_entry}")
      else()
        get_filename_component(_lib_dir "${_entry}" DIRECTORY)
        get_filename_component(_bin_dir "${_lib_dir}/../bin" ABSOLUTE)
        list(APPEND _candidate_dirs "${_bin_dir}")
      endif()
    endif()
  endforeach()

  list(REMOVE_DUPLICATES _candidate_dirs)
  foreach(_dir IN LISTS _candidate_dirs)
    foreach(_pat IN LISTS _patterns)
      file(GLOB _matches "${_dir}/${_pat}")
      list(APPEND _found ${_matches})
    endforeach()
  endforeach()

  set(${out_var} "${_found}" PARENT_SCOPE)
endfunction()

# Never define USE_RAWSPEED / USE_DNGSDK / USE_GPLPACK2 / USE_GPLPACK3 / USE_JASPER
# (Constitution 8.2, REQ-F01-08, REQ-F01-12).
set(_runtime_dlls "")
if(LIBRAW_USE_ZLIB)
  find_package(ZLIB REQUIRED)
  target_compile_definitions(raw PRIVATE USE_ZLIB)
  target_link_libraries(raw PRIVATE ZLIB::ZLIB)
  if(WIN32 AND BUILD_SHARED_LIBS)
    _literaw_collect_runtime_dlls(_runtime_dlls ZLIB::ZLIB "${ZLIB_LIBRARIES}" "libz.dll" "zlib1.dll" "zlib.dll")
  endif()
endif()

if(LIBRAW_USE_JPEG)
  find_package(JPEG REQUIRED)
  target_compile_definitions(raw PRIVATE USE_JPEG)
  target_link_libraries(raw PRIVATE JPEG::JPEG)
  if(WIN32 AND BUILD_SHARED_LIBS)
    _literaw_collect_runtime_dlls(_runtime_dlls JPEG::JPEG "${JPEG_LIBRARIES}" "jpeg*.dll" "turbojpeg*.dll")
  endif()
endif()

if(LIBRAW_USE_OPENMP)
  find_package(OpenMP REQUIRED)
  target_link_libraries(raw PRIVATE OpenMP::OpenMP_CXX)
endif()

install(TARGETS raw
  RUNTIME DESTINATION bin
  LIBRARY DESTINATION lib
  ARCHIVE DESTINATION lib
)
install(DIRECTORY "${_libraw_src}/libraw"
  DESTINATION include
  FILES_MATCHING PATTERN "*.h"
)
if(_runtime_dlls)
  list(REMOVE_DUPLICATES _runtime_dlls)
  install(FILES ${_runtime_dlls} DESTINATION bin)
endif()
