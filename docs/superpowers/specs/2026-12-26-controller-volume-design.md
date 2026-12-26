# Idee 2: Lautstärke per Controller

> Die Tasten unten sind überholt: LB/RB und A gehören im Rad dem Spiel. Neu: `2026-12-26-wheel-hints-design.md`.

**Ziel:** Die Station im Spiel lauter und leiser stellen, ohne das Spiel zu verlassen.

**Bedienung:** Steuerkreuz links halten (Radio-Rad), dann drücken. Eine Stufe sind 2 dB.

| `controller_volume` | lauter | leiser | DualSense / DualShock 4 |
| --- | --- | --- | --- |
| `off` (Standard) | – | – | – |
| `lb_rb` | RB | LB | R1 / L1 |
| `y_a` | Y | A | Dreieck / Kreuz |

**Warum zwei Belegungen:** Ob das Spiel diese Tasten bei offenem Rad selbst benutzt, zeigt nur ein Test im Spiel. So
lässt sich beides ohne neuen Build ausprobieren. B und X bleiben für nächster/vorheriger Titel.

**Regeln**
- Wirkt nur, wenn das Spielfenster vorne ist und die Spotify-Station spielt.
- Ausgangspunkt ist `volume_db`; der Bereich bleibt -20 bis +10 dB.
- Gilt bis zum Spielende. `vi_radio.toml` wird nie von der Mod beschrieben; der Wert steht im Log und kann von dort als
  `volume_db` übernommen werden. Eine Änderung von `volume_db` in der Datei (Idee 1) setzt die Verstellung zurück.
- Der Controller wird wie bisher nur gelesen.

**Alternative:** Die Lautstärke von Spotify oder Windows verstellen. Verworfen: Spotifys Lautstärke ist genau das, was
die Mod selbst absenkt und wiederherstellt.
