// What ChartStyles' three source files share: chart_styles.cpp (preparing the chart's styles),
// map_icons.cpp (the icons drawn on the map) and wind_colors.cpp (the wind's color shading).
#pragma once

#include <QString>

namespace chartstyles {

// MapLibre's file URL for a path.
QString fileUrl(const QString &path);
// A clear 1x1 PNG, the wind shading's source before there's any wind (wind_colors.cpp).
QString windColorsNoneUrl();

}  // namespace chartstyles
