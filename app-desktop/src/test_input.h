// The desktop app's scripted input for tests (test_input.cpp).
#pragma once

#include "app_options.h"

class CoreBridge;
class QCommandLineParser;
class QQuickWindow;

// Sets going what the command line asks for: --tap, --drag, --wheel, --bench --bench-mode drag
// and --screenshot (with --state-out).
void startTestInput(QQuickWindow *window, const CoreBridge *core, const QCommandLineParser &args, const AppOptions &o);
