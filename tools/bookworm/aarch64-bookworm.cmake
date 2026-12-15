# CMake toolchain file: cross-compile in the Debian 12 build distro (tools/bookworm/setup.sh) for
# Raspberry Pi OS Bookworm (arm64), with Bookworm's multiarch arm64 packages as the target's
# libraries and the Qt 6.8 that tools/bookworm/build-qt.sh built (in place of Debian's Qt 6.4).
# Hard rule 7: nothing is compiled on the Pi.
#
#   cmake -DCMAKE_TOOLCHAIN_FILE=tools/bookworm/aarch64-bookworm.cmake ...
set(CMAKE_SYSTEM_NAME Linux)
set(CMAKE_SYSTEM_PROCESSOR aarch64)

set(CMAKE_C_COMPILER aarch64-linux-gnu-gcc)
set(CMAKE_CXX_COMPILER aarch64-linux-gnu-g++)
set(CMAKE_LIBRARY_ARCHITECTURE aarch64-linux-gnu)

# Libraries and CMake packages: arm64 only. Programs (moc, qmlcachegen, ...): the build machine's.
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
# Append, don't set: a set() here would hide -DCMAKE_PREFIX_PATH from the command line.
list(APPEND CMAKE_PREFIX_PATH /opt/qt-arm64 /usr/lib/aarch64-linux-gnu/cmake)
set(ENV{PKG_CONFIG_LIBDIR} /usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig)

# Qt runs its code generators on the build machine: the Qt 6.8 built for it, the same version.
set(QT_HOST_PATH /opt/qt-host)
set(QT_HOST_PATH_CMAKE_DIR /opt/qt-host/lib/cmake)
