// Where the desktop app writes the files other code reads from disk: MapLibre's styles, icons,
// the world map and the wind's colors, and on Linux the alarm sounds aplay plays (run_files.cpp).
#pragma once

#include <QString>

// The key of one copy of the app: its settings file, under any spelling (case, slashes). One copy
// runs per settings file (single_instance.h).
QString appKey(const QString &settingsFile);

// Chooses the folder, from the settings file. Called once at start, before any runFile().
void useRunFiles(const QString &settingsFile);

// The full path for a file of this copy's, `name` a plain file name (letters, digits, '.', '-',
// '_'; no folders). Empty for any other name, so nothing outside the folder is written.
QString runFile(const QString &name);
