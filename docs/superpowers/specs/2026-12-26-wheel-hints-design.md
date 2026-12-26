# Neue Lautstärke-Tasten und Hinweise im Radio-Rad

**Anlass:** Erster Test im Spiel (26.12.2026). Im offenen Rad gehören LB/RB dem Senderwechsel und A schaltet das Radio aus
(zu sehen in `docs/images/screenshot-1.png`). Die Belegungen `lb_rb` und `y_a` fallen deshalb weg.

**Tasten** (Steuerkreuz links halten, das Rad ist offen):

| `controller_volume` | lauter | leiser |
| --- | --- | --- |
| `off` (Standard) | – | – |
| `hold` (auch `true`) | B gedrückt halten | X gedrückt halten |
| `up_down` | Steuerkreuz zusätzlich nach oben | zusätzlich nach unten |

- `hold`: Antippen wechselt wie bisher den Titel, aber erst beim Loslassen. Ab 0,4 s Halten 2 dB, dann alle 0,3 s weitere 2 dB.
- B und X macht das Spiel im Rad nachweislich nichts. Ob oben/unten frei ist, zeigt nur ein Test.
- Ohne `controller_volume` wechselt der Titel wie im Original sofort beim Drücken.

**Hinweise im Rad:** `wheel_hints = true`, Standard aus. Solange das Rad mit dem Controller offen ist, steht hinter dem
Künstler, was die Tasten tun. Nach einer Änderung steht dort 2 s lang die Lautstärke. Es gibt im Rad nur drei Textzeilen
(Sender, Titel, Künstler), die der Mod schon füllt; neue Zeilen oder Tastensymbole bräuchten unbekannte Teile des Spiels.
Der Weg ist derselbe wie bei einem neuen Titel (`songs::set_song`), also keine neuen Adressen.
