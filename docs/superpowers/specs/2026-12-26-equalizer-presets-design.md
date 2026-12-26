# Presets für den Klangregler (`eq_preset`)

**Wunsch:** Fertige Klang-Einstellungen, damit man Bass und Höhen nicht selbst ausprobieren muss.

**Bedienung:** `eq_preset = bass_boost` in `vi_radio.toml`, Standard `off`. Mit `live_settings = true` wirkt ein Wechsel beim
Spielen.

| Name | Bass | Höhen | Gedacht für |
| --- | --- | --- | --- |
| `off` | 0 | 0 | unveränderter Klang (Standard) |
| `bass_boost` | +6 | 0 | mehr Druck |
| `treble_boost` | 0 | +5 | klarer, heller |
| `loudness` | +5 | +4 | voller Klang bei leiser Musik |
| `warm` | +3 | -3 | weicher, weniger scharf |
| `voice` | -6 | +3 | Podcasts und Hörbücher |
| `night` | -6 | -3 | zurückhaltend, wenig Bass |

Die Werte sind nach Gehörregeln gewählt, nicht gemessen. Sie lassen sich an einer Stelle ändern (`PRESETS` in `eq.rs`).

**Regeln**
- Ein Preset setzt nur Bass und Höhen. Steht `bass_db` oder `treble_db` selbst in der Datei, gilt dieser Wert, auch 0.
- Ein unbekannter Name zählt als `off`; das Log nennt die möglichen Namen.
- Die Regel gegen Übersteuern (Lautstärke und Anhebung zusammen höchstens +10 dB) gilt unverändert.

**Ansätze:** (1) Presets aus den zwei vorhandenen Reglern: gewählt, weil nichts Neues in den Audio-Thread kommt.
(2) Mehr Bänder (Mitten) für Presets wie „Rock“ oder „Pop“: mehr Rechenarbeit und Risiko im Audio-Thread, erst bei Bedarf.
(3) Presets mit dem Controller durchschalten: nicht gewünscht worden, die freien Tasten sind noch nicht im Spiel geprüft.
