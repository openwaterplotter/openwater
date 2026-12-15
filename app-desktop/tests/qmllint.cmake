# Runs qmllint over the app's QML and fails on any warning (what it checks:
# app-desktop/.qmllint.ini). qmllint's own --max-warnings crashes in Qt 6.8.3, so the warnings are
# counted here.
#   cmake -D QMLLINT=<qmllint> -D RSP=<build>/.rcc/qmllint/chartplotter.rsp -P qmllint.cmake
execute_process(COMMAND "${QMLLINT}" "@${RSP}"
    OUTPUT_VARIABLE out ERROR_VARIABLE err RESULT_VARIABLE rc)
string(REGEX MATCHALL "Warning: [^\n]*" warnings "${out}${err}")
list(LENGTH warnings count)
if(NOT rc EQUAL 0 OR count GREATER 0)
    message(FATAL_ERROR "qmllint: exit ${rc}, ${count} warnings\n${out}${err}")
endif()
