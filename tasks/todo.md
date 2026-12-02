# Texgrove – Etappen

Plan: mit Davis abgestimmt und freigegeben am 09.11.2026 (liegt lokal).
Ein Release am Ende (Texgrove 1.0.0 mit Meshgrove 0.9.0); die Etappen sind intern.

## M0 Einrichten
- [x] BumpMesh-Klon gelöscht
- [x] Repo nach Bingroves Muster (Workspace, Lizenzen, check.sh, README de/en, CHANGELOG)
- [x] Host-Arbeit läuft in eigener Session/eigenem Worktree (Plugin-API 0.2 Teil 1)
- [x] Erster Commit; GitHub-Repo DonDavis-vibe/Texgrove, **privat** bis Davis es anders sagt (09.11.)

## M1 Geometrie-Kern
- [x] `mesh`, `vec`, `shapes`
- [x] `weld` (Zellen-Hash, Toleranz aus Modellgröße)
- [x] `topology` (Kanten, Gegenseite, Rand/Finne, Einigkeit; Dreiecke je Punkt)
- [x] `normals` (Flächen, Punkte nach Winkel/Fläche, scharfe Kanten)
- [x] `diagnostics` (offen, Finnen, Schalen, flach, Volumen)
- [x] `bvh` (Strahl, verdeckt, Umkreis, nächster Punkt; gegen Durchprobieren getestet)
- [x] Schreiber STL + 3MF (deterministisch), Leser STL
- [x] CLI `diag`, `convert`
- [x] Rauchtest mit echten Modellen (Adapter 19 k, Lithophanie 3 M Dreiecke in 4 s);
      Meshgroves Thumbnailer rendert STL und 3MF pixelgleich
- [ ] Davis: `adaptek.3mf` in Anycubic Slicer Next laden

Aufgefallen: `bambi/adaptek.stl` hat 192 Kanten mit mehr als zwei Dreiecken – echte Modelle sind
nicht immer sauber; Unterteilen/Verschieben/Reduzieren (M2) müssen damit umgehen.

## M2 Textur-Pipeline
- [x] `heightmap` (bilinear, wiederholt/gespiegelt, Weichzeichnen, Graustufenbild rein/raus)
- [x] `pattern` (Rändel, Rillen, Rippen, Streifen, Punkte, Waben, Voronoi, Rauschen, Ziegel, Geflecht;
      jedes kennt sein feinstes Detail → Standard-Kantenlänge)
- [x] `project` (Triplanar, Box, Zylinder mit ganzer Kachelzahl + Deckel, Kugel, Planar XY/XZ/YZ;
      mm-Maße, Versatz, Drehung, von außen nie gespiegelt)
- [x] `subdivide` (Kanten halbieren bis ≤ L, `parent` je Dreieck, Teilauswahl ohne Spalt,
      Schätzung zählt exakt „in Gedanken“, Kantenlänge fürs Budget)
- [x] `displace` (ein Normal je Punkt, Tiefe/Mittelwert/Invertieren, Gewichte)
- [x] `pipeline::texture` mit Kantenschutz (scharfe Kanten bleiben stehen)
- [x] CLI `apply`, `pattern` (PGM)
- [x] Erste Ergebnisse: Adapter mit Rändel/Waben/Geflecht, Würfel mit Ziegeln/Voronoi
      (`out/first-textures.png`); 8,3 M Dreiecke in 5 s, 590 MB
- [x] `decimate` (QEM: Ränder halten ihre Linie, Flächen wachsen nicht zusammen, kein Umklappen,
      Finnen bleiben; Budget + Toleranz; Fortschritt/Abbruch; Schubladen-Warteschlange statt Heap)
- [x] In `pipeline::texture_with` (Stufen Verfeinern → Verschieben → Reduzieren, abbrechbar) und
      CLI (`--triangles`, `--tolerance`)
- [x] Gemessen: Adapter 8,3 M → 1 M in 24 s (1,2 GB), Volumen ±0,004 %; Ziegel-Würfel 786 k → 8,7 k
      in 1,5 s (`out/reduced.png`)
- [ ] Tempo beim Reduzieren großer Netze (≈ 5 µs je Kante, Speicherzugriffe quer durchs Netz):
      in M10 messen, ggf. räumlich geordnet arbeiten; und nicht 8× mehr verfeinern als am Ende bleibt
- [x] `mask`: Winkel oben/unten, Flächen aus-/einschließen, Pinsel-Tupfer (Radius, Härte,
      radieren, nur zugewandte Seite), weicher Auslauf; was stehen bleibt, bleibt bis zum Rand plan
- [x] `select`: „innen/außen“ automatisch (Wand blickt über einen Hohlraum auf eine Wand; je glatte
      Fläche als Ganzes entschieden), Klick wählt glatte Fläche bis zur scharfen Kante, Offenheit
- [x] Ebenen (`texture_layers`: verdecken/addieren, je Ebene eigene Maske), `Finish` getrennt
- [x] `quality` (Entwurf/Normal/Fein aus Musterdetail und Düse), `Heightmap::detail`
- [x] CLI: `--where all|outside|inside`, `--bottom-angle` (Standard 5°), `--top-angle`,
      `--falloff`, `--quality`, `--nozzle`
- [x] Davis' Slicer-Test (Anycubic Slicer Next, 09.11.): Ziegel-Würfel lädt und slict sauber
- [x] Am Adapter geprüft: nur außen Rändel / nur innen Rippen (`out/where.png`)
- [ ] Flip-Nachlauf, Überlappungswarnung
- [ ] Outline wrap, Stempel (M8), Naht-Blend für Box/Zylinder
- [ ] Eigenschaftstests (proptest), `bench`

**Davis, 09.11.: Man muss einstellen können, wo die Textur hinkommt** – Teile mit Innen- und
Außenseite dürfen nicht zwangsläufig überall texturiert werden, sonst leidet die Funktion
(Passungen, Bohrungen). Im Plugin deshalb gut sichtbar, nicht versteckt: „Überall / Nur außen /
Nur innen“ als Schnellwahl, dazu Fläche anklicken (füllen) und Pinsel; Unterseite standardmäßig
glatt. Rillen außen zählen bei der Automatik als „innen“ – das korrigiert man per Klick.

Aufgefallen: Kantenlänge wirkt in Stufen (halbiert oder nicht) – ein Dreiecksbudget lässt sich
über die Kantenlänge nur grob treffen; das Budget fürs Ergebnis macht das Reduzieren.

## M3 Plugin-API 0.2 Teil 1 (Host, eigene Session)
- [x] Fertig auf Branch `claude/happy-mahavira-d8760c` im MeshGrove-Repo (12 Commits, 09.11.,
      nicht gepusht, nicht in main); Tests von mir nachgeprüft (285 grün)
- [ ] Oberfläche des Branches in einer echten Sitzung prüfen (Mehrfach-Rechtsklick, Dialoge, Review)
- [ ] Teiletausch-3MF im Anycubic Slicer laden (Davis)
- [ ] Merge nach main und 0.9.0 mit der main-Session abstimmen (Davis entscheidet)

## M4 Plugin-Grundstock ohne Malen
- [x] Crate `texgrove-plugin` (eigener Workspace, `.cargo/config.toml` patcht die API lokal auf
      den Worktree; `scripts/build.sh` mit simd128) – 1,2 MB wasm
- [x] Manifest (API 0.2, `receive: ids` für stl/3mf/obj/ply/step/stp/glb/gltf, 3584 MB), de/en
- [x] Panel: Modelle (Rechtsklick, Dateidialog nach `/data/picked`, Suche), Galerie mit
      Vorschaubildern aus den Mustern, Auftragen/Kachel/Tiefe/Richtung/Drehung/Invertieren,
      **Wohin: Überall / Nur außen / Nur innen** + Unterseite/Oberseite frei, Qualität, Format
- [x] Vorschau-Job (grob, ≤ 600 k Dreiecke, ohne Reduzieren) mit Cache in `/data/preview`
- [x] Export-Jobs nacheinander, ein Bündel je Bibliothek (`next_to`, Tag „Texturiert“, Notiz mit
      allen Einstellungen); Dateien von außerhalb → Ordner „Texgrove“ im Import
- [x] `meshgrove-plugin-run`: Vorschau Würfel 0,4 s; Export Würfel 2,3 s, Adapter (nur außen,
      4,1 M → 1 M) 27 s im wasm
- [x] Rundlauf in isolierter Meshgrove-Sitzung (Debug-Build des API-0.2-Branches, eigene XDG-Ordner,
      „Bibliothek lesen“ = nein): Rechtsklick → „Textur auftragen …“ → Panel mit Vorschau →
      Ziegel → „Textur auftragen“ → `wuerfel – Ziegel.3mf` neben dem Original, Tag „Texturiert“,
      Notiz mit allen Einstellungen, Undo-Eintrag; Meshgroves Prüfung: geschlossen, 1 Teil
      (`out/panel.png`, `out/panel-ergebnis.png`)
- [x] Mehrteilige 3MF: Teile per Häkchen, Vorschau setzt jedes Teil an seinen Platz, Export
      texturiert die gewählten Teile in eigenen Koordinaten (Dreiecksbudget nach Fläche geteilt) →
      `derive_3mf`; geprüft an Davis' Bambu-Projekt mit 7 Teilen: nur das gewählte Objekt geändert,
      Einstellungen/Platten byte-gleich, Plattenbilder geleert (`out/helmhalter_teil_getauscht.3mf`)
- [ ] Davis: `out/helmhalter_teil_getauscht.3mf` im Anycubic Slicer laden
- [ ] Fortschritt der Vorschau beim Schieben von Reglern beobachten (Jobs abbrechen/neu)
## M5 Textur-Bestand (CC0, Hero Patterns, eigene)
- [x] Kern: PNG/JPEG → Höhenkarte (`picture`, Helligkeit, Transparenz = schwarz, ≤ 1024 px),
      `Heightmap::normalized`
- [x] Plugin: „Eigenes Bild …“ (Dateidialog nach `/data/picked`), als Graustufen-PNG in
      `/data/textures` gemerkt, in der Galerie, „Entfernen“; „Glätten“ in % der Kachel
- [x] Eigene Textur im Export-Job geprüft (Kiesel-Foto auf Würfel)
- [ ] Dateidialog selbst nicht im Test geklickt (öffnet über das Portal auf dem echten Desktop)
- [x] Downloads mit Davis' Zustimmung (09.11.): 16 Poly-Haven-Höhenbilder (CC0, 28 MB) und
      `hero-patterns-2.1.0.tgz` (npm, nur als Text gelesen, nicht ausgeführt) – nur im Scratchpad
- [x] `scripts/build-textures.py` (Kontrast 0,5–99,5 %, 512 px, Hero-SVGs weiß auf schwarz per
      Inkscape) → 12 Natur + 32 Hero Patterns = 2,2 MB PNG in `assets/textures`, `CREDITS.md`,
      `catalog.rs` (per `include_bytes!` eingebettet; wasm 3,8 MB)
- [x] Galerie mit Gruppen (Muster / Natur & Material / Hero Patterns / Eigene), Quellenangabe unter
      der Textur und in der Notiz der Datei (CC BY verlangt Namensnennung), README-Credits
- [x] Weggelassen: Jeans, Fischgrät, Strick (zu wenig Relief bzw. nur Falten)
- [x] Favoriten (Stern)
## M6 Plugin-API 0.2 Teil 2 (Malen, Overlay, Performance) – Host-Session
- [x] Auftrag an die Host-Session (09.11.); zwei Commits (BVH, Farben je Dreieck), Rest in Arbeit:
      `MeshView.paint`/`overlay`, `MeshPick`/`MeshStroke`, Malmodus im Viewer, PreparedMesh
- [x] Teil 2 fertig (Commits bis f59b80f); Tests von mir nachgeprüft (114 + 228 + … grün)
- [x] Im echten Fenster gefunden: Malmodus fror ein (egui-Sperre doppelt genommen) → von der
      Host-Session behoben (b5f72e8), danach hier geklickt (`target/host/run.sh` zeigt das ganze Log,
      `RUST_LOG=warn,plugin=info,meshgrove=info` zeigt Plugin-Zeilen)
- [x] In der Testsitzung geklickt: Fläche markieren (nur hier / keine Textur), Umschalt+Klick nimmt
      zurück, Pinselstrich (Start/Move/End, Pinselkreis), Overlay orange, Auf Fläche legen
      (`out/panel-malen.png`)
- [ ] Ein Klick in den ersten Sekunden (Debug-Build, Suchbaum noch nicht fertig) ging einmal
      verloren: im Release-Build prüfen

## M7 Masken und Ebenen
- [x] Kern: `mask::Op` (Fläche füllen per Punkt + Normale, Pinsel-Tupfer, Leeren) – gilt für jede
      Netzauflösung; Radieren einer Fläche nimmt auch automatische Marken (innen/außen) zurück;
      `Mask::only_picked` (Ebene startet leer); `Textured.left_out`
- [x] Plugin: Werkzeuge unter der Vorschau (Drehen / Fläche markieren / Pinsel; keine Textur / nur
      hier Textur; Radius, Härte; Rückgängig, Wiederholen, Alle löschen), Overlay „orange = keine
      Textur“ aus dem Vorschau-Job, Striche je Modell und Ebene, bei Projekten in Teil-Koordinaten
- [x] Stempel: „Auftragen: Stempel“, Klick setzt ihn (schnappt auf die echte Oberfläche)
- [x] Ebenen (bis 4): Liste, ＋ Ebene (startet leer, Werkzeug „Fläche markieren – nur hier“),
      entfernen, verdecken/addieren; Qualität und Format gelten für alle
- [x] Über Jobs geprüft: Fläche + Pinsel ausgespart, Stempel, zwei Ebenen (`out/zwei-ebenen.png`);
      Ebenen-Bedienung in der Testsitzung geklickt (`out/panel-ebenen.png`)
- [x] Malen/Klicken im 3D-Fenster selbst: geklickt (siehe M6)
- [x] „Auf Fläche legen“: Klick dreht ein Ein-Netz-Modell so, dass die Fläche auf dem Bett liegt;
      „Wie in der Datei hinstellen“ nimmt es zurück (Projekte richtet man im Slicer aus)
- [x] Pinsel ist von sich aus präzise: Tupfer sind Geometrie und wirken auf dem verfeinerten Netz
- [x] Favoriten (★), Hinweis bei nicht geschlossenen Modellen

## M8 Erweiterte Projektionen
- [x] Box mit weichen Kanten, Zylinder/Umriss mit weichem Deckelübergang, Umriss, Stempel,
      Flip-Schutz, Tiefenwarnung; im Panel geklickt (Umriss am Kasten)
- [x] Hinweis im Panel, wenn ein Modell nicht sauber geschlossen ist

## M9 KI-Werkzeuge
- [x] Kern: `raster` (Bild ohne Grafikkarte: z-Puffer, Licht von links oben, Markiertes orange)
- [x] Plugin-Werkzeuge: `textures` (Liste + nummerierter Kontaktbogen), `inspect` (Größe,
      geschlossen, Teile, Innen-Anteil, Hinweise zu Kachel/Tiefe), `preview` (Bild vorher/nachher,
      Anteil ohne Textur, Warnungen), `apply` (Bündel mit Hintergrundjob `apply`, dessen Ergebnis das
      endgültige Bündel trägt); Recht `ai_tools` im Manifest
- [x] Mit `meshgrove-plugin-run` geprüft: `tools`, `inspect`, `preview` (0,3 s); CLI `--picture`
      zeigt dasselbe Bild (`out/ki-vorschau.png`)
- [x] Host H (Jobs aus Werkzeugen) ist im Host-Branch; `apply` Ende zu Ende geprüft (09.11.):
      plugin-run `call apply`; über `meshgrove-mcp` in der isolierten Sitzung: ohne „Bibliothek
      lesen“ klare Absage, mit dem Recht `search_models` → `texgrove_inspect` → `texgrove_apply`
      („started, arrives: review“), der MCP-Prozess wartet beim Schließen auf den Job (6 s), der
      Vorschlag „rohr – Waben“ steht in Meshgroves Prüfung und landet nach „Alle annehmen“ neben
      dem Original (`out/ki-review.png`). Offen: Statusleiste/Toast beim Chat im Fenster.

## M10 Fertigstellen
- [x] Suche im Panel geklickt (10.11., mit „Bibliothek lesen“ = was die KI sehen darf): Treffer
      anklicken fügt das Modell hinzu; „Nichts gefunden“ steht jetzt direkt unter dem Feld, und
      der Suchtext wird nicht mehr über einen Neustart gemerkt
- [x] Zeiten im Plugin (wasm, `meshgrove-plugin-run job export`, 09.11.): 100-mm-Würfel Waben
      10 mm Normal 10 s (2,6 M → 476 k), Fein 19 s (5,2 M → 933 k); Adapter Rändel nur außen 18 s
      (4,1 M → 1 M); Adapter Leder Entwurf 10 s; Spitzenverbrauch unter 0,9 GB – alle Ziele gehalten
- [x] README de/en, `install-into-meshgrove.sh`, `release-notes.sh`
- [x] CI/Release-Workflows geschrieben (`.github/workflows`): CI läuft bis Meshgrove 0.9.0 nur von
      Hand oder bei Pull Requests (vorher baut das Plugin dort nicht), Release bei einem Tag `v*`,
      kein Artefakt-Upload
- [ ] Mit Meshgrove 0.9.0: API auf `tag = "v0.9.0"` pinnen, CI bei Push auf main einschalten,
      Version 1.0.0 in beiden `Cargo.toml` und im CHANGELOG
- [x] Grafiken: Davis hat Icon 5 (`icon_zylinder_s8101`) und Banner 7 (`banner_reihe_s8401`)
      gewählt (10.11.) → `assets/icon/texgrove-{16…1024}.png` mit runden Ecken und
      `texgrove-square-1024.png`, `assets/banner.png` + `banner-2000.webp`, Banner oben in beiden
      READMEs; Entwürfe und Prompts in `assets/entwuerfe/`
- [ ] **Test unter Linux ganz normal lokal** (Davis, 09.11.)
  - [x] Auf Davis' Ja (10.11.): Release-Build des Host-Branches (1a160de) mit `packaging/install.sh`
        nach `~/.local/bin` installiert, `texgrove.wasm` (c27f5aa) nach
        `~/.local/share/meshgrove/plugins/`. Vorher gesichert: Programme vom 03.11., Einstellungen,
        Kopien der Datenbanken → `target/host/real-backup-2026-11-10/` mit `ZURUECK.md`. Das
        Datenbankformat ist dasselbe (Version 6). Derselbe Build startet in der isolierten Sitzung
        mit Texgrove fehlerfrei
  - [ ] Davis: in Meshgrove unter Einstellungen → Plugins Texgrove installieren, Rechte geben,
        mit eigenen Modellen durchklicken
- [ ] **Test in der Windows-VM** (Davis, 09.11.: „vor allem auch“)
  - [x] Host-Branch (ac194ea) baut dort: `meshgrove`, `meshgrove-step`, `meshgrove-mcp`,
        `meshgrove-plugin-run` (10.11., 19 + 6 min)
  - [x] Ohne Fenster (`target/host/vm/tex-headless.ps1`, Bibliothek `C:\dev\TexLib\Werkstatt –
        Prüfung` mit `Würfel – groß.stl`, `Adapter.STL`, `Helmhalter (Projekt).3mf`): `inspect`,
        `preview`, `apply` als 3MF und STL, Adapter 1 M Dreiecke in 21 s, ein Teil der 3MF getauscht.
        Würfel-3MF und Rohr-STL sind **byte-gleich** mit Linux; die getauschte 3MF hat denselben
        Inhalt (nur das Betriebssystem-Byte im ZIP unterscheidet sich)
  - [x] Über `meshgrove-mcp.exe --local` (von hier per SSH gesteuert): `texgrove_inspect`,
        `texgrove_preview` (Bild), `texgrove_apply` → Job, Prozess wartet 6 s, Vorschlag
        „bin_2x1_6u – Waben“ steht in der Prüfung
  - [x] Im Fenster geklickt (10.11., `target/host/vm/vmcase.sh`, Ergebnisse in
        `tasks/windows-pruefplan.md`): Rechtsklick, Mehrfachauswahl, Vorschau, Auftragen neben das
        Original, freie Namen auch bei anderer Groß-/Kleinschreibung, Rückgängig, Prüfung annehmen,
        3MF-Teile, Stapel, Markieren und Pinsel, Abbruch mitten im Export, Pfad über 300 Zeichen.
        Sieben Befunde in Texgrove und drei im Host behoben und nachgeprüft
  - [ ] Davis von Hand: im Windows-Dateidialog eine Datei bzw. ein eigenes Bild wählen
- [x] Info an CNC Kitchen: Entwurf (de/en, mit Links) liegt lokal in `out/cnc-kitchen-info.md`;
      Davis schickt ihn nach dem Release
- [x] Release vorbereitet (10.11.): Version 1.0.0, CHANGELOG „1.0.0“, README de/en ohne
      „noch nicht veröffentlicht“, mit Panel-Bild (`assets/screenshot-panel*.png`, Szene:
      `target/host/readme-shot.sh`), Banner mit Schriftzug
- [x] Release (10.11.2026, auf Davis' Wort): Meshgrove `main` = cd98dbf gepusht, CI grün auf
      Linux/Windows/macOS, Tag `v0.9.0`; Texgrove auf `tag = "v0.9.0"` festgelegt (9e9dd78), CI
      grün, Tag `v1.0.0`, Release „Texgrove 1.0.0“ mit `texgrove.wasm` + Prüfsumme; die
      veröffentlichte Datei liefert dieselben Bytes wie der lokale Build
- [x] Nachzügler (10.11.): Stempel auf runder Seite war ein Vielfaches langsamer (Strahl entlang
      einer Achse lief durch den halben Strahlenbaum) → behoben, Version 1.0.1, Tag `v1.0.1`,
      Release gebaut. Meshgrove bekam 0.9.1 (Galerie zeigt die neue Datei sofort); 0.9.0 wurde
      nie veröffentlicht
- [x] 1.1.0 (10.11. abends, auf Davis' Wunsch): Panel mit vier Reitern (Textur, Wohin, Modell,
      Datei), Knopf „Textur auftragen“ darüber; im Reiter Datei „Neues Modell dazusetzen“ auf
      eine Druckliste (Name frei, sonst „Texgrove“), das KI-Werkzeug kennt `print_list`. In der
      isolierten Sitzung durchgeklickt, Tag `v1.1.0`, Release gebaut und geprüft. Unter Windows
      nicht geprüft (VM aus)
- [x] Repo ist öffentlich, Meshgrove 0.9.1 veröffentlicht, Website ausgespielt (10.11.)
- [x] Website: neues Panel-Bild (1.1.0 mit Reitern) ausgespielt (10.11., Release 20261110-183255)
- [ ] (erledigt, siehe oben) Davis: Texgrove-Repo öffentlich machen (vor dem Veröffentlichen des Meshgrove-Entwurfs:
      dessen Notizen zeigen Texgroves Banner und Release-Seite), Meshgrove-Entwurf veröffentlichen
- [ ] Website: Abschnitt für Texgrove (Texte de/en, Bilder mit den shot-tools), Version 0.9.0
- [ ] Davis: Nachricht an CNC Kitchen (`out/cnc-kitchen-info.md`)
## UI-Überarbeitung (mit dem Nutzer abgestimmt am 28.11.2026 auf dem Review Desk)

Gewählt: vier Schritte (Modell → Textur → Wo → Erzeugen) wie in Bingrove, die Werkzeugleiste
immer auf der Vorschau, Ebenen als Zeilen ab zwei Ebenen, „Textur auftragen“ in einer Leiste
unten, die immer sichtbar ist. Bingroves acht Ordnungsregeln gelten. Mockups: Runden
`texgrove-concepts` und `texgrove-mix` in `.review/`. Alles lokal (Zweig
`feature/panel-overhaul`), PR erst, wenn alles fertig ist und der Nutzer es sagt.

### Etappe 0: Meshgrove (Zweig `feature/plugin-form-layout` im Worktree `MeshGrove-forms`)
- [ ] Malwerkzeug „Fläche“: die glatte Fläche unter dem Zeiger leuchtet vor dem Klick auf
      (gleiche Regel wie `select::surface`, Kantenwinkel vom Plugin). Optionales Feld, ältere
      Meshgroves ignorieren es.
- [ ] Ein Scroll-Bereich lässt Platz für das, was in seiner Spalte danach kommt (Leiste unten).
- [ ] Tests, Doku (`docs/plugins.md`), installiert, auf dem Desk.

### Etappe 1: Texgrove-Panel
- [x] Panel-Tests wie in Bingrove (nativ, Host-Info gestubbt); `check.sh` führt sie aus.
- [x] Vier Schritte mit Schrittleiste und Zurück/Weiter; Werkzeugleiste über der Vorschau
      (Drehen, Fläche markieren, Pinsel, Auf Fläche legen, Rückgängig, Wiederholen).
- [x] Leiste unten: „Textur auftragen“ vorn (Plugins können nicht rechtsbündig), dahinter die
      Zusammenfassung; beim Arbeiten Abbrechen und Fortschritt.
- [x] Hinweise als ein Knopf „⚠ 2 Hinweise“ über der Vorschau, ganz in Schritt 4.
- [x] Ordnungsregeln: Paare in einer Zeile, Ausblenden statt Ausgrauen, „Mehr“ für Seltenes.

Achtung: der Zweig braucht die Plugin-API mit `surface_degrees` (Meshgrove 0.15.0, noch nicht
veröffentlicht). Lokal baut er mit `crates/texgrove-plugin/local-api.toml` gegen
`../MeshGrove-forms`; die geänderte `Cargo.lock` wird nicht eingecheckt. Vor dem PR: Tag von
Meshgrove eintragen.
- [ ] Tests, installiert, auf dem Desk.

### Nach der Desk-Runde zu Etappe 1 (28.11.)
- [x] Werkzeuge und Hinweiszeile in der 3D-Ansicht (Meshgrove: `tools`, `caption` am MeshView);
      Meshgroves eigene Knöpfe nach rechts, als Zeichen.
- [x] Kantenwinkel für „Fläche markieren“ als Schieber; jede Markierung behält ihren Winkel.
- [x] Die Kamera springt nach einem Klick nicht mehr zurück (Meshgrove: neue Vorschau im selben
      MeshView übernimmt die Ansicht).
- [x] Keine Leiste unten: Zusammenfassung über Zurück/Weiter, „Textur auftragen“ rechts
      (Meshgrove: `spacer` in Zeilen).

### Etappe 2: Ebenen, Suche, Markierungen, Hover
- [x] Ebenen als Zeilen (Bild, Name, Zusammenfassung, Entfernen) ab zwei Ebenen; „Deckt ab /
      Kommt dazu“ ab Ebene 2; „Wo“ je Ebene.
- [x] Texturkacheln mit Namen darunter (Meshgrove: `caption` am Bild), quadratische Bildchen,
      Suche über alle Gruppen.
- [x] Markierungen folgen „Flächen“: überall/außen/innen = markiert ohne Textur, „Markiert“ =
      nur dort. Alte Projekte werden so gelesen. (Vorgezogen nach der Desk-Runde zu Etappe 1.)
- [x] Neuere Plugin-API, Werkzeug „Fläche“ mit Hover.
- [ ] Zufallsspaziergang (Schritte, Ebenen, Markierungen, Rückgängig/Wiederholen), der eigene
      gespeicherte Stand des Nutzers; installiert, auf dem Desk.
