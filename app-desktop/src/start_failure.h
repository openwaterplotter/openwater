// What the desktop app shows when the Rust core can't start (start_failure.cpp).
#pragma once

class QString;

// Shows a window saying the app couldn't start, with `reason` to copy into a report, until it's
// closed. Returns the app's exit code (1).
int showStartFailure(const QString &reason);
