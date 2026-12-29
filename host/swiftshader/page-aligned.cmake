# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# Included by build.ps1 at the end of SwiftShader's project() (CMAKE_PROJECT_SwiftShader_INCLUDE).
#
# gfxstream maps device memory into the VM by pages, so every allocation must be page aligned; SwiftShader's default is
# 256 bytes (AOSP's host build sets the same define in src/Android.bp). Only SwiftShader's own libraries get the define,
# once the whole tree is configured: the third-party code (LLVM, SPIRV-Tools, marl) never reads it.
# The same libraries keep `__FILE__`; /d1trimfile cuts the checkout's folder off it, so that the released library names no
# folder of the building computer.

function(luz_page_aligned_memory)
    file(TO_NATIVE_PATH "${CMAKE_SOURCE_DIR}" source_folder)
    foreach(folder Device Pipeline Reactor System Vulkan WSI)
        get_property(targets DIRECTORY "${CMAKE_SOURCE_DIR}/src/${folder}" PROPERTY BUILDSYSTEM_TARGETS)
        foreach(target IN LISTS targets)
            get_target_property(type ${target} TYPE)
            if(NOT type STREQUAL "INTERFACE_LIBRARY" AND NOT type STREQUAL "UTILITY")
                target_compile_definitions(${target} PRIVATE SWIFTSHADER_DEVICE_MEMORY_ALLOCATION_ALIGNMENT=4096)
                target_compile_options(${target} PRIVATE "/d1trimfile:${source_folder}")
            endif()
        endforeach()
    endforeach()
endfunction()

cmake_language(DEFER DIRECTORY "${CMAKE_SOURCE_DIR}" CALL luz_page_aligned_memory)
