# CMake toolchain file: cross-compile in WSL Debian 13 for the Raspberry Pi (Debian 13,
# arm64), using Debian's multiarch arm64 packages as the target libraries (ADR-0002).
# Hard rule 7: nothing is compiled on the Pi.
#
#   cmake -DCMAKE_TOOLCHAIN_FILE=tools/cmake/aarch64-debian.cmake ...
set(CMAKE_SYSTEM_NAME Linux)
set(CMAKE_SYSTEM_PROCESSOR aarch64)

set(CMAKE_C_COMPILER aarch64-linux-gnu-gcc)
set(CMAKE_CXX_COMPILER aarch64-linux-gnu-g++)
set(CMAKE_LIBRARY_ARCHITECTURE aarch64-linux-gnu)

# Libraries and CMake packages: arm64 only. Programs (moc, qmlcachegen, ...): the host's.
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
# Append, don't set: a set() here would hide -DCMAKE_PREFIX_PATH from the command line
# (e.g. where MapLibre was installed).
list(APPEND CMAKE_PREFIX_PATH /usr/lib/aarch64-linux-gnu/cmake)
set(ENV{PKG_CONFIG_LIBDIR} /usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig)

# Qt runs its code generators on the build machine: tell it where the host Qt lives.
set(QT_HOST_PATH /usr)
set(QT_HOST_PATH_CMAKE_DIR /usr/lib/x86_64-linux-gnu/cmake)
