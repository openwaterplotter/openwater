# World basemap

`world-land.geojson` (the world's land areas), `world-lakes.geojson` (412 lakes, drawn as water
over the land, which includes them; the biggest named) and `world-places.geojson` (243 main cities):
shown when zoomed out and where there are no charts yet, so the map is never empty before any
charts are downloaded (FR-ACQ-001). Built into the apps; needs no internet (hard rule 3).

**Not for navigation.** It is a small-scale outline, about a kilometre off in places. The
style draws it in muted colours and fades it out between zoom 8 and 9; past that, areas
without charts are plain grey ("no chart here").

## Source and licence

[Natural Earth](https://www.naturalearthdata.com/) 1:50m Physical, *Land*, version 4.1.0
(`ne_50m_land`), 1:50m Physical, *Lakes* (`ne_50m_lakes`, only `name` and `scalerank` kept), and 1:110m Cultural, *Populated places (simple)*, version 5.1.2
(`ne_110m_populated_places_simple`, only `name` and `scalerank` kept). Natural Earth is **public domain**: no permission or attribution needed
(NFR-MNT-006 allows it). We credit "Made with Natural Earth" anyway, in the About screen
there is one.

## Rebuilding

```
curl -LO https://naciscdn.org/naturalearth/50m/physical/ne_50m_land.zip
ogr2ogr -f GeoJSON world-land.geojson /vsizip/ne_50m_land.zip/ne_50m_land.shp \
    -select '' -lco COORDINATE_PRECISION=3 -lco RFC7946=YES
curl -LO https://naciscdn.org/naturalearth/50m/physical/ne_50m_lakes.zip
ogr2ogr -f GeoJSON world-lakes.geojson /vsizip/ne_50m_lakes.zip/ne_50m_lakes.shp     -select name,scalerank -lco COORDINATE_PRECISION=3 -lco RFC7946=YES
curl -LO https://naciscdn.org/naturalearth/110m/cultural/ne_110m_populated_places_simple.zip
ogr2ogr -f GeoJSON world-places.geojson \
    /vsizip/ne_110m_populated_places_simple.zip/ne_110m_populated_places_simple.shp \
    -select name,scalerank -lco COORDINATE_PRECISION=3 -lco RFC7946=YES
```

Three decimals (about 100 m) is plenty for this data and keeps the files at 1.4 MB and 35 KB.
