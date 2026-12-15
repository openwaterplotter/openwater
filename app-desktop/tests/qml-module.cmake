# Copies the built ChartPlotter QML module (the build folder's ChartPlotter/: its qmldir files and
# a copy of each file) to DST for the QML tests, without the qmldirs' "prefer :/qt/qml/..." line:
# that points at the resources built into the app, which qmltestrunner doesn't have. Run by
# ctest before the tests (CMakeLists.txt): cmake -D SRC=<build>/ChartPlotter -D DST=<dir> -P qml-module.cmake
file(REMOVE_RECURSE "${DST}")
file(COPY "${SRC}/" DESTINATION "${DST}")
file(GLOB_RECURSE qmldirs "${DST}/qmldir" "${DST}/*/qmldir")
foreach(f IN LISTS qmldirs)
    file(READ "${f}" text)
    string(REGEX REPLACE "prefer [^\n]*\n?" "" text "${text}")
    file(WRITE "${f}" "${text}")
endforeach()
