# Idee 1: Einstellungen sofort übernehmen

**Ziel:** `vi_radio.toml` ändern, speichern, hören. Ohne Neustart des Spiels.

**Bedienung:** `live_settings = true` in `vi_radio.toml` (Standard: aus). Das Einschalten selbst braucht einen
Spielstart. Danach wirkt eine gespeicherte Änderung nach etwa einer Sekunde. Das Log nennt, was übernommen wurde.

**Sofort wirksam:** `volume_db`, `album_art`, `continuous_playback`, `controller_skip`, `world_radios`,
`pause_on_start` (nur der Teil „Spotify beim Verlassen weiterspielen lassen“) und die Schalter der Ideen 2 und 3.

**Erst beim nächsten Spielstart:** `normalize_local_files`, `local_files_lufs`, `auto_update`, `auto_update_rc`. Das
Log sagt es, wenn eine davon geändert wurde.

**Regeln**
- Nur der Link-Thread sieht nach der Datei, höchstens einmal pro Sekunde. Der Audio-Thread fasst nie eine Datei an.
- Fehlt die Datei gerade oder ist sie nicht lesbar (Editoren speichern oft so), bleiben die Einstellungen stehen.
- Lautstärkeänderungen laufen weich über einen Tonblock (5 ms), damit nichts knackt.
- Wird `live_settings` ausgeschaltet, wird diese Änderung noch übernommen und danach nicht mehr nachgesehen.

**Alternativen:** Benachrichtigung von Windows statt Nachsehen (schneller, aber mehr Code und ein weiterer Thread);
Neuladen per Controller-Taste (braucht noch eine freie Taste). Nachsehen ist am einfachsten.
