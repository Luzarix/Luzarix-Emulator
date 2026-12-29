# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# Included by build.ps1 after every project() (CMAKE_PROJECT_INCLUDE): `__FILE__` and the PDB's name in the library name no
# folder of the building computer.

get_filename_component(compiler_folder "${CMAKE_CXX_COMPILER}" DIRECTORY)
add_compile_options("/clang:-ffile-prefix-map=${CMAKE_SOURCE_DIR}=gfxstream"
                    "/clang:-ffile-prefix-map=${CMAKE_BINARY_DIR}=build"
                    "/clang:-ffile-prefix-map=${compiler_folder}=llvm")
add_link_options("/PDBALTPATH:%_PDB%")
