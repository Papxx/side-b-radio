# Idee 3: Klangregler

**Ziel:** Bass und Höhen der Spotify-Station einstellen.

**Bedienung:** `bass_db = 4` und `treble_db = -2` in `vi_radio.toml`, je -12 bis +12, Standard 0 = aus.

**Regeln**
- Bei 0/0 wird der Ton nicht angefasst: Bit für Bit wie im Original.
- Zwei Standardfilter (Low-Shelf 100 Hz, High-Shelf 8 kHz, Formeln aus dem „Audio EQ Cookbook“) im Tonblock der Station,
  vor dem Mischen im Spiel. Andere Sender und Spotify auf dem PC bleiben unberührt.
- Änderungen laufen weich (höchstens 0,5 dB pro Tonblock).
- Schutz vor Übersteuern: `volume_db` geht im Original bis +10 dB, weil lautere Titel danach verzerren. Diese Grenze gilt
  jetzt für Lautstärke plus stärkste Anhebung zusammen; was darüber liegt, wird von der Gesamtlautstärke abgezogen.
- Läuft im Audio-Thread des Spiels: keine Dateien, keine Sperren, die warten, kein Log, kein Speicher anfordern.

**Vorarbeit im Original:** PR #15 (sebastianv66) enthält einen größeren Entwurf mit Bass, Höhen, Stereobreite und
Begrenzer. Er ist offen, und der Autor des Originals will nichts davon standardmäßig an haben. Hier entsteht eine eigene,
kleinere Umsetzung nur mit Bass und Höhen.
