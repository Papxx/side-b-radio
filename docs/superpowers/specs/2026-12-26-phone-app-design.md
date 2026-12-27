# Idee 6: Spotify-App auf dem Handy im Spiel

**Ziel:** Musik überall. Das Handy im Spiel bekommt eine App mit Cover, Titel, Künstler, Pause, Weiter und Zurück. Sie
startet Spotify auch zu Fuß, ohne Auto und ohne Kopfhörer.

**Schalter:** `phone_app = true` in `vi_radio.toml`, standardmäßig aus. Mit `live_settings` wirkt er beim Spielen.

## Wege

| Weg | Für | Gegen |
| --- | --- | --- |
| **1. Kachel und Bildschirm über ViceHook (gewählt)** | Dokumentierte Funktionen (MIT), keine eigenen Adressen, eine Datei | Braucht ViceHook 0.26 oder neuer; VISE bringt es mit |
| 2. Luau-Skript für VISE | Weniger Rust | Zweite Datei und eine Brücke zur DLL |
| 3. Handy des Spiels selbst umbauen | Ohne ViceHook | Neue Adressen: verboten zu raten |

Playlists und Suche gehören nicht dazu: Sie bräuchten eine Spotify-Anmeldung und Internet.

## Bedienung

Handy öffnen, Kachel wählen. In der App steht jede Taste direkt bei dem, was sie tut.

| Taste | Wirkung |
| --- | --- |
| A / Kreuz | Pause und Weiterspielen |
| Steuerkreuz links / rechts | vorheriger / nächster Titel |
| Steuerkreuz hoch / runter | lauter / leiser, nur wenn die Station läuft |
| B / Kreis | zurück zum Startbildschirm des Handys |

Damit das Spiel nicht mitreagiert (das war der Fehler bei LB/RB im Radio-Rad), hält ViceHook genau diese Tasten vom Spiel
fern, solange die App offen ist (`holdGamePad`). Gelesen wird der Controller über ViceHook (`getPadState`).

## Musik zu Fuß (`foot.rs`)

- Der Ton kommt dann direkt aus Spotify, mit dessen eigener Lautstärke und ohne Equalizer.
- Läuft im Radio ein anderer Sender, wartet die Musik und geht danach weiter. Wer sie dabei selbst startet, hört beides.
- Schaltet man auf unsere Station, übernimmt sie den Titel und gibt ihn beim Verlassen spielend zurück.
- Pause in der App hält auch die Station an, bis man weiterspielt oder den Sender verlässt.
- Außerhalb länger als 10 Sekunden pausiert (Spotify, Medientaste): vorbei, nichts startet sie von allein.
- Beim Schließen des Spielfensters wird pausiert, was die App gestartet hat (`close.rs`). Beendet sich das Spiel selbst oder
  stürzt es ab, läuft keine Zeile von uns mehr: Dann spielt Spotify weiter.
- Wird `phone_app` beim Spielen ausgeschaltet, gelten diese Regeln nicht mehr; was gerade spielt, spielt weiter.

## Aufbau

| Datei | Aufgabe |
| --- | --- |
| `phone.rs` | Was die App zeigt und was gedrückt wurde; reicht beides zwischen Spiel und `link.rs` weiter |
| `phone_screen.rs` | Der Bildschirm als Liste von Zeichenbefehlen, ohne ViceHook testbar |
| `vicehook.rs` | Sucht die Funktionen von `ViceHook.dll` zur Laufzeit; Skript mit Kachel, Tasten, Zeichnen |
| `foot.rs` | Regeln für Musik zu Fuß |
| `art.rs` | Liest das Cover jetzt auch fürs Handy, unabhängig von `album_art` |

Fehlt ViceHook oder eine Funktion, steht das einmal im Log und sonst ändert sich nichts. Die Mod lädt ViceHook nie selbst.

## VISE

VISE bringt ein eigenes ViceHook mit, das sich in drei Punkten anders verhält:

- Es meldet das Öffnen unserer Kachel vermutlich nicht. Die App geht deshalb auch auf, wenn unsere Kachel ausgewählt ist und
  A frisch gedrückt wird.
- Es zeichnet die App als Fläche über das Spiel (`enable_overlay` muss an sein), nicht auf das Glas des Handys. Deshalb
  zeichnen wir dort ein eigenes Handy drumherum, in echten Proportionen und etwas höher als VISEs Rechteck, damit die
  Tastenhinweise des Spiels unten rechts frei bleiben (`place` in `vicehook.rs`). Die Schrift ist groß gewählt.
- Name und Symbol der Kachel gibt es nur über VISEs eigene Schnittstelle für Mods (`vise.rs`). Ohne sie zeigt die Kachel einen
  Code und das graue Bild.

## Offen bis zum Test im Spiel

- Am 27.12.2026 im Spiel gesehen: Die Kachel zeigt Name und Symbol, die App ging über VISEs Meldung auf und mit B wieder zu.
  Das Symbol war eckig und der Bildschirm ein flacher Kasten; beides ist seitdem neu gestaltet.
- Ob sie sich im selben Spielstart auch ein zweites Mal öffnen lässt.
- Ob das neue Aussehen im Spiel passt.
- Ob das Spiel bei gehaltenen Tasten wirklich still bleibt, auch mit einem PlayStation-Controller.
- Ob Titel und Cover auf dem kleinen Handy gut lesbar sind.
