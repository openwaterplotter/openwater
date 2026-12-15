// Where the desktop window opens and how it comes forward (window_place.cpp).
#pragma once

class QQuickWindow;

// Puts the window where it was last time, and keeps track of where it is (its size and place
// when not maximized, whether it's maximized or full screen) to save when the app quits.
void rememberPlacement(QQuickWindow *window);

// A second start asks for the window: out of the taskbar if minimized, on a screen that is
// there now (the monitor it was on may be gone), and in front.
void bringToFront(QQuickWindow *window);
