# 8. Chart sources beyond NOAA (plan)

*NOAA's charts cover the MVP; this is the plan for charts for the rest of the world.
Availability and terms change, so re-check each source before building on it.*

## What's out there

| Source | Cost to the user | Format | Notes |
|--------|------------------|--------|-------|
| **NOAA** (US coastal) | Free | Unencrypted S-57 | MVP. Each device downloads the cells straight from NOAA. |
| **US Army Corps of Engineers IENC** (US inland rivers) | Free, public domain | Published as an Esri geodatabase; S-57 access to be confirmed | Inland ENC object catalogue. Updated twice a month. |
| **European Inland ENCs** (Germany/ELWIS, Austria/DoRIS, Netherlands, Danube countries: SK, HU, HR, RS, BG, RO, UA) | Free | Unencrypted S-57 (Inland ENC) | Inland object catalogue extensions; quality and currency vary by country. |
| **Canada** (Canadian Hydrographic Service, CHS) | Paid: about CAD 25 a cell, regional sets about CAD 600 (2026-10 price list) | S-57 ENCs and BSB raster, downloaded from the CHS Digital Data Portal | Bought only through registered distributors; 2-year licence, no redistribution. See "What it takes" below. NOAA's cells reach a little into Canadian waters near the border (e.g. Haro Strait), nothing further. |
| **New Zealand** (LINZ NZ ENC Service) | Free, with registration | **S-63 encrypted** | Needs S-63 support (below). Covers NZ, parts of Antarctica and the SW Pacific. |
| **Brazil** (DHN) | Raster free; ENCs sold | BSB/KAP raster (free); S-63 ENCs via IC-ENC / EMGEPRON | Commercial use of DHN data needs their agreement. |
| **Most other countries** (UKHO AVCS, PRIMAR, IC-ENC and their distributors) | Paid, time-limited licences (e.g. 3–12 months per cell) | **S-63 encrypted** | The official route to worldwide coverage. |
| **Community charts** (OpenStreetMap / OpenSeaMap) | Free | Vector tiles | Unofficial; already planned as FR-ACQ-009 (R2). |
| **Commercial vector charts** (C-Map, Navionics) | Paid | Proprietary | Only via a partnership. |
| **o-charts** (o-charts.org) | Paid, per region, for a set number of devices | OpenCPN's own encrypted formats (oeSENC vector, oeRNC raster), made from official charts licensed from hydrographic offices | Readable only through OpenCPN's o-charts plugin, so only with o-charts' agreement (Q19). Finding a paid source outside NOAA has moved up in priority, o-charts first. |

## What it takes to get each kind of chart

*The aim is global coverage eventually; the question is less "encrypted or not" than how many
hoops a sailor has to jump through, and which of them the app can take away.*

| Route | The sailor's steps | What the app can do | Example |
|-------|--------------------|---------------------|---------|
| **Free, open download** | None: the app fetches them | Everything: one tap (FR-ACQ-002), updates by themselves | NOAA |
| **Free, registration** | Create an account with the chart office; sometimes accept terms per download | Guide them to the sign-up; then download with their credentials, or import what they download | LINZ (but S-63, below) |
| **Bought, plain files** | Buy from a distributor (a code by email), create an account on the office's portal, enter the code, download a ZIP, put it on the device; again within the licence period for updates, and buy again when it ends | Can't buy or redistribute for them (licence). Can: explain where and what to buy in plain words, import the ZIP (FR-CHM-001, Advanced today), show the licence end date and remind before it | Canada (CHS) |
| **Bought, encrypted (S-63)** | Buy cell permits from a distributor for *this* installation (its hardware ID), download the cells, import permits and cells | Only as an IHO S-63 manufacturer (Q16): permit entry, licensed-until per cell, encrypted storage on the device | UKHO AVCS, PRIMAR, LINZ |
| **Commercial vector charts** | Buy in the vendor's app or store | Only through a partnership | Navionics, C-Map |

**Canada in detail** (CHS pages; re-check before building on it):
1. **Buy** from a registered CHS distributor (marine stores, online chart shops; the CHS site has a
   distributor locator). CHS doesn't sell to the public. Individual ENC cells about CAD 25;
   regional collections about CAD 600. The distributor sends a **transaction code**.
2. **Make a GCKey** (a Government of Canada login) and sign in to the **CHS Digital Data Portal**;
   enter the transaction code; the charts appear as "active products".
3. **Download** the S-57 cells (plain ISO 8211 files our reader already handles, ADR-0003).
4. **Licence:** 2 years from purchase. Updates and new editions in that time are free from the
   portal; after it, buy again. "End users have no rights to further distribution of their CHS
   products", so each user downloads their own.
5. A third party (o-charts, about USD 30 a year for the Great Lakes and St. Lawrence, 2022) resells
   CHS data, but only in OpenCPN's own encrypted format.

For ChartPlotter this means: Canadian charts come in through **import** (FR-CHM-001), compiled on
the device like NOAA's, and the chart manager should one day offer a guided "Charts for Canada"
path (what to buy, where, then "Import the ZIP you downloaded") and track each cell's licence end
date. Still to confirm with CHS (chs.sales@dfo-mpo.gc.ca): whether the portal's ENCs are always
plain S-57 for recreational buyers, and whether a licence allows the same boater to use them on
more than one device (a Pi and a phone).

## About S-63

Most hydrographic offices sell ENCs encrypted under the IHO's S-63 Data Protection Scheme. A
chart app can only decrypt them if its maker is an **S-63 OEM**: the IHO (Scheme Administrator)
issues a manufacturer ID and key, each installation gets a unique hardware ID, and the user buys
**cell permits** (from a distributor) tied to that installation. Developers use the test keys
published in S-64 until the product is ready; the IHO issues final credentials at launch.

Consequences for ChartPlotter:
- An **agreement with the IHO**, with obligations and possibly costs: a decision still to make (Q16).
- **Protecting decrypted data on the device** is the OEM's responsibility. Our pipeline converts
  charts into plain MBTiles that anyone could copy, so S-63 charts need **encrypted tile storage**
  (decrypting tiles as MapLibre reads them, e.g. through a custom file source). That's a design
  change to plan for before S-63 work starts, not after.
- **Permit management** in the chart manager: entering or importing permits, showing which cells
  are licensed and until when, and renewals.
- The chart manager's area search works the same way: catalogue + coverage + status, with
  "buy" or "licensed until" instead of "free download".

## Plan

*The focus now is a competitive plotter for the US on NOAA charts, with the rest of the world later. Charts are converted on the device. What must stay true is that a new source can be added without reworking the chart manager: every source below plugs in through the same four things (catalogue, download or import, conversion on the device, terms), so adding one is a new source, not a new design.*

The chart manager is built from the start around **sources**: each source supplies a catalogue
(coverage, editions, sizes), a way to download, and its terms. NOAA is the first; the rest plug in.

| Phase | What | Unlocks | Main work |
|-------|------|---------|-----------|
| **MVP** | NOAA | US coast | Chart manager (FR-ACQ-013), updates, on-device conversion |
| **Alongside the MVP** | Find a paid source outside NOAA | Paid charts beyond the US, sooner | Agreements, not code: o-charts (Q19), the S-63 route (Q16), CHS details. Whichever agrees first decides what's built next |
| **R2a** | Free unencrypted official ENCs: USACE IENC, European Inland ENCs | US rivers, European waterways | Inland ENC object catalogue; per-source catalogues (each office publishes coverage differently) |
| **R2a** | Bought, unencrypted official ENCs the user imports: Canada (CHS) | Canadian waters | Guided import (FR-CHM-001 out of Advanced for this path), licence end dates per cell, plain-words "what to buy" per region |
| **R2b** | Community charts and raster charts | Everywhere (unofficial); countries with free raster (e.g. Brazil) | FR-ACQ-009 (OSM/OpenSeaMap tiles); BSB/KAP raster import into raster MBTiles; user MBTiles (FR-CHM-003) |
| **R3** | S-63 encrypted official ENCs | New Zealand (free), and paid official charts worldwide | IHO OEM agreement (Q16), S-63 decryption and permits, encrypted tile storage |
| **Later** | Commercial partnerships; S-101 (S-100) ENCs | More choice; the next ENC generation | Partnerships are business decisions; S-101 needs a new reader (ADR-0003 allows for it) |

## Tides and currents beyond NOAA

*To reach sailors outside the US: other maps, tides and currents, even unofficial ones. From public pages; terms change, so re-check each source before building on it.*

| Source | Covers | Licence | Notes |
|--------|--------|---------|-------|
| **NOAA CO-OPS** | US and territories; tides and currents | Public domain | What the app uses today. |
| **XTide / OpenCPN harmonics** (`harmonics-dwf-…-free`, David Flater) | The free file is NOAA data for the US only | NOAA data is public domain | Adds nothing to what we have. Debian's notes (old, 2007-2010) say the *non-free* file adds Canada, the Netherlands, Germany and the UK and forbids commercial distribution: not usable for us (NFR-MNT-006). XTide itself is GPL: use data only, never code (hard rule 1's logic). |
| **[openwatersio/tide-database](https://github.com/openwatersio/tide-database)** (Brandon Keepers; code MIT) | **Tides worldwide** from TICON-4, plus NOAA, LINZ (NZ), Kartverket (Norway), DMI (Denmark, Greenland, Faroes), JMA and JHOD (Japan). **Currents: NOAA only** | NOAA public domain; LINZ, Kartverket, DMI CC BY 4.0; TICON-4 mostly CC BY 4.0 but some stations CC BY-NC 4.0 (flagged `commercial_use: false`: filter them out); JMA, JHOD government terms with credit | Harmonic constants as JSON, a FlatBuffers file (`.tcdb`) for native apps, and TCD. Every station carries an attribution string to show. TICON-4 is derived from GESLA-4 gauge series whose own licences are "mixed and not fully spelled out" (Flater's files page): check before shipping. Some datums are derived, not published. |
| **CHS** (Canada) | Tide predictions and some currents | Open government licence (to confirm) | The tide-database holds station positions only; predictions come from CHS's API at runtime, which needs the internet (rule 3). Ask CHS whether caching for offline use is allowed. |
| **Open global tide models** (EOT20 CC BY, GOT4.10) | Any point, no stations | Open | Fine offshore, poor in shallow water and estuaries. TPXO and FES have restrictive licences: avoid. A fallback to label "estimate". |
| **Ocean-scale currents** (Copernicus Marine, about 8 km) | Offshore | Free | Not useful in passes and channels, where currents matter most. |

**Currents outside the US have no open global source.** Show nothing rather than something misleading, and say in plain words that currents are available only where an official source exists (rule 6). Anything not from an official station is labelled "estimate".

**Next step (not started):** a spike that reads a few non-US stations (e.g. Vancouver, Auckland) from the tide-database through `core/tides`, to see how well it fits. **Open:** the TICON-4/GESLA-4 licence check; whether the app's name clashes with the `openwatersio` GitHub organisation (probably a coincidence).

## A chart for the east coast of Spain: the easiest way

An **unofficial** nautical chart from open data, labelled "not for navigation":
- OSM seamarks (OpenSeaMap's `seamark:*` tags: buoys, lights, harbors, marinas, anchorages) added to our Planetiler profile, so no new source or agreement, only ODbL attribution.
- Depth contours and spot soundings from the **EMODnet** bathymetry grid (about 115 m, European waters; the main DTM is reported as CC BY 4.0 with credit). Its catalogue advises contacting the data providers before use in commercial mapping software, and some Mediterranean composites (e.g. MediMap) forbid commercial use: use only the main DTM and check the portal's licence first.
- Official Spanish ENCs (Instituto Hidrográfico de la Marina): distribution not confirmed; believed to be paid and S-63 encrypted (Q16). A sailor's o-charts purchase can't be read by us (Q19).
- **Next step (not started):** a spike for the Valencia to Alicante coast (seamarks and coast to vector tiles, contours from EMODnet, loaded as an unofficial chart set through the chart manager), to see the work, the look next to the S-52 style, and the file size.

## How the commercial plotters get their data

*From vendor pages and trade press; mostly marketing copy.*

- **Licensed official data, country by country.** Navionics (Garmin), C-MAP (Navico) and **Orca** all license hydrographic office data under separate agreements, compile it into their own format, and add their own layers. Orca's supplier list by country is at getorca.com/cartography/chart-coverage-and-sources (CHS, SHOM, Croatia, Denmark, Finland, Belgium, the Cook Islands, with the Netherlands and UK credited in its notices). It is the closest model for us: a small company, global coverage built one agreement at a time, Canada first.
- **Crowdsourced layers** fill the gaps where official charts are old or missing: Navionics SonarChart and Community Edits, C-MAP Genesis.
- **Tides and currents** are sold as features (predictions and current strength), but none of the three says where the predictions come from. Likely official station data with estimates between stations; not confirmed.
- **Consequence for us:** official global coverage means agreements (S-63, Q16; o-charts, Q19; direct deals), as the plan above says.
- **o-charts** sells chart data only. OpenCPN's tide and current predictions come from the separate XTide harmonics files, not from o-charts.

## o-charts in detail (Q19)

*From READMEs, the OpenCPN manual and o-charts.org's footer; o-charts' own terms were not found, so re-check.*

- **Who:** o-charts.org, a company in Spain. Its site names ChartWorld as its S-63 reseller.
- **Two parts.** OpenCPN's o-charts plugin (GPL v2 or later) handles purchase, download and rendering. A separate program, `oexserverd`, with its library `libsgllnx64`, is **closed source**; the plugin's README says it may be redistributed. oeSENC is retired: everything, including oeRNC raster, now goes through the single o-charts plugin.
- **Bound to one system.** At purchase the user uploads a system identifier file, and the charts are encoded for that machine. Each time charts open, a pop-up shows the licence period and the user accepts the licensors' terms (the hydrographic offices set requirements too, so o-charts may not be able to agree alone).
- **Not found:** the interface between plugin and server, where decryption happens, how the keys work, any documentation for other software, o-charts' terms about third-party software, and whether the server runs on arm64 (the library name suggests x64).
- **We don't work it out ourselves.** The plugin is GPL and built on OpenCPN's plugin API (hard rule 1); the server is closed and bound to a device. Reverse engineering the protocol would breach the licensors' terms, so the only route is an agreement.

**What we'd need to know from o-charts:** whether other software may read its charts and on what terms, whether the server's interface is available outside OpenCPN, whether a customer may use the charts on more than one device, what the hydrographic offices require, and which platforms the server runs on (Linux arm64 and Android above all).

## Sources

- NOAA ENCs: https://charts.noaa.gov/ENCs/ENCs.shtml
- USACE IENC metadata (public domain): https://ienccloud.us/arcgis/rest/services/IENC/USACE_IENC_Master_Service/MapServer/9/metadata
- Danube Commission, ENC sources for the Danube: https://www.danubecommission.org/dc/en/danube-navigation/electronic-navigational-charts-enc-for-the-danube-river/
- CHS, purchase charts for navigation: https://charts.gc.ca/charts-cartes/purchase-achat/index-eng.html
- CHS, price list: https://www.chs-shc.gc.ca/charts-cartes/purchase-achat/pricelist-listedeprix-eng.html
- CHS, Digital Data Portal user guide (2020): https://charts.gc.ca/documents/charts-cartes/DDP-User-Guide-Client-eng.pdf
- LINZ, NZ ENC Service: https://www.linz.govt.nz/products-services/charts/nz-enc-service
- Brazil, DHN charts: https://www.marinha.mil.br/chm/node/89654
- IHO, ENC data protection (S-63): https://iho.int/en/enc-data-protection
- UKHO, ADMIRALTY Vector Chart Service: https://www.admiralty.co.uk/charts/digital-charts/admiralty-vector-chart-service
- XTide harmonics files (Flater): https://flaterco.com/xtide/files.html
- Open tide and current database: https://github.com/openwatersio/tide-database
- Orca, chart coverage and sources: https://getorca.com/cartography/chart-coverage-and-sources
- o-charts: https://o-charts.org ; plugin: https://github.com/bdbcat/o-charts_pi ; OpenCPN oeSENC manual: https://opencpn-manuals.github.io/main/oesenc/0.1/index.html
- EMODnet Digital Bathymetry (Europe, about 115 m, CC BY 4.0 for the main DTM): https://sextant.ifremer.fr/record/18ff0d48-b203-4a65-94a9-5fd8b0ec35f6
- OpenCPN chart sources overview: https://opencpn.org/wiki/dokuwiki/doku.php?id=opencpn%3Amanual_advanced%3Acharts%3Asources
