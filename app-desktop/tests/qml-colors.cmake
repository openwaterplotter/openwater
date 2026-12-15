# Fails on a color written straight into the QML (FR-CHT-005): colors go through Theme.c(),
# Theme.keep(), Theme.m() or Theme.mkeep(), or dusk and night leave them in their day colors. A
# line that must keep its color (the dimmer, a mask) says why in a comment containing
# "bare color".
#   cmake -D QML=<app-desktop/qml> -P qml-colors.cmake
file(GLOB files "${QML}/*.qml")
set(found "")
foreach(f IN LISTS files)
    file(READ "${f}" text)
    # A ";" would split the line into list items.
    string(REPLACE ";" "," text "${text}")
    string(REGEX MATCHALL "[^\n]*(color|Color|Style)[ \t]*[:=][ \t]*(\"(#[0-9a-fA-F]+|[a-z]+)\"|Qt\\.rgba)[^\n]*" lines "${text}")
    foreach(line IN LISTS lines)
        if(NOT line MATCHES "bare color" AND NOT line MATCHES "\"transparent\"")
            get_filename_component(name "${f}" NAME)
            string(STRIP "${line}" line)
            string(APPEND found "\n  ${name}: ${line}")
        endif()
    endforeach()
endforeach()
if(NOT found STREQUAL "")
    message(FATAL_ERROR "Colors not through Theme:${found}")
endif()
