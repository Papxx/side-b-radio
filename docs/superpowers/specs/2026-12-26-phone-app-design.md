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

Handy öffnen, Kachel wählen. Alles, was geht, steht unten in der App.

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
- Außerhalb pausiert (Spotify, Medientaste): vorbei, nichts startet sie von allein.
- Beim Schließen des Spiels wird pausiert, was die App gestartet hat.

## Aufbau

| Datei | Aufgabe |
| --- | --- |
| `phone.rs` | Was die App zeigt und was gedrückt wurde; reicht beides zwischen Spiel und `link.rs` weiter |
| `phone_screen.rs` | Der Bildschirm als Liste von Zeichenbefehlen, ohne ViceHook testbar |
| `vicehook.rs` | Sucht die Funktionen von `ViceHook.dll` zur Laufzeit; Skript mit Kachel, Tasten, Zeichnen |
| `foot.rs` | Regeln für Musik zu Fuß |
| `art.rs` | Liest das Cover jetzt auch fürs Handy, unabhängig von `album_art` |

Fehlt ViceHook oder eine Funktion, steht das einmal im Log und sonst ändert sich nichts. Die Mod lädt ViceHook nie selbst.

## Offen bis zum Test im Spiel

- Die Kachel zeigt zunächst das graue Platzhalter-Symbol des Spiels.
- Ob das Spiel bei gehaltenen Tasten wirklich still bleibt, auch mit einem PlayStation-Controller.
- Ob Titel und Cover auf dem kleinen Handy gut lesbar sind.
