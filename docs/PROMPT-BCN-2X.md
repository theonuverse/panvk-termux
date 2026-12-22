# MASTERPROMPT: BC-Texturen auf Mali: Sparmodus mit höchstens 2x Speicher, exakter Modus so sparsam wie möglich

Antworte auf Deutsch, einfach und kurz. Ich bin kein Treiberentwickler. Es gibt **kein Zeitlimit**. Arbeite, bis das Ziel erreicht ist oder jede Lücke bewiesen ist.

Kennzeichnung der Angaben unten: **[G]** gemessen, **[R]** gerechnet, **[Code]** im Quelltext gelesen, **[?]** noch ungeprüft. Verlass dich auf [?] erst nach einem eigenen Test.

---

## 1. Ziele

**Erstes Ziel, der Sparmodus:** Eine BC-Textur soll sich verhalten wie auf einer GPU, die BC nativ kann. Das gilt auch für DirectX-Spiele. Dort steht `TRANSFER_SRC` auf jeder Textur, die Originalblöcke müssen also bitgenau zurücklesbar bleiben.

| Ziel | Fertig, wenn |
|---|---|
| RAM | Jedes Format höchstens **2,05x** der Originalblöcke, **mit** `TRANSFER_SRC`, ab 256x256 mit Mips. Kleinere Texturen misst du und nennst sie getrennt. |
| Zurücklesen | Kopien aus dem Bild liefern **exakt die Originalbits**, für jeden möglichen Block, auch für Zufallsblöcke. |
| Bildqualität | Mindestens so gut wie der Sparmodus heute (Tabelle in Abschnitt 2). Ist 2x nur mit schlechterem Bild möglich: Zahlen und Bilder zeigen, ich entscheide. |
| Tempo im Spiel | Mindestens 90 % der nativen Referenz aus Abschnitt 6. |
| Ruckler | Beim Nachladen nicht mehr Bilder über 50 ms als bei der nativen Referenz. |
| Exakter Modus | Bleibt Standard, bitgenau, BC-CTS mit 0 Fehlern. |

**Zweites Ziel, der exakte Modus:** so wenig RAM und GPU-Zeit wie möglich, ohne ein einziges Pixel zu ändern. Er muss keine 2x erreichen. Einzelheiten in Abschnitt 5.

---

## 2. Wo wir stehen (22.12.2026)

- Mesa-Branch `pave/bcn-native` in `build/mesa`, Commit `59b42b82ba0`, 83 Patches. Lokal committet, nicht gepusht, nicht installiert. Installiert ist Paket `1.pave4` (Patches 0001 bis 0080).
- Lies zuerst: `docs/STATUS.md` Punkt 31, `docs/PLAN-FEDORA-PANVK.md` Abschnitt D-0017, `docs/LESSONS.md` (letzter Abschnitt).

**RAM und Qualität im Sparmodus (`panvk_bcn_lowmem=true`, 12 bpp) [G]:**

| Format | Mit `TRANSFER_SRC` | Ohne | Qualität gegen exakt: Mittel / schlechteste Textur | Heutiger Weg |
|---|---|---|---|---|
| BC1 | 3x | 2x | 57,6 / 54,0 dB | ASTC 4x4 |
| BC3 | 2,5x | 1,5x | 45,5 / 36,4 dB | AFRC |
| BC4 | 3x | 2x | 69,9 / 61,7 dB | R8 |
| BC5 | 3x | 2x | 62,1 / 61,6 dB | RG8 |
| BC6H ohne Vorzeichen | 5x | 4x | 71,8 / 70,2 dB | RGB9E5 |
| BC6H mit Vorzeichen | 9x | 8x | exakt | RGBA16F |
| BC7 | 2,5x | 1,5x | 54,8 / 40,2 dB | AFRC |

BC2 geht denselben Weg wie BC3, ist aber nicht einzeln gemessen.

**Weitere Fakten:**
- **[G]** Die GPU meldet `textureCompressionASTC_HDR`, `ASTC_LDR` und `ETC2` als vorhanden. Damit gibt es auch EAC R11/RG11 mit und ohne Vorzeichen. Die Formattabelle in `pan_format.c` kennt alle diese Formate.
- **[Code]** DXVK (D3D9, D3D11) und vkd3d-proton setzen `TRANSFER_SRC` immer, 0 A.D. nur bei Bedarf.
- **[G]** AFRC mit 8 bpp bringt BC3 und BC7 auf 2x, aber nur mit 37,9 und 46,5 dB. BC5 in AFRC verliert rund 20 dB. Das ist der Notnagel, nicht der Plan.
- **[G]** EAC R11/RG11 wurde schon auf vier Fotos gemessen: 53 bis 76 dB für BC4 und 49 bis 81 dB für BC5, mit einzelnen Ausreißern bei Normal-Maps (Tabelle in D-0017). Ein eigener CPU-Encoder steht in `tools/bcn-test/bcn_lowmem_ref.h` (`lm_eac_encode`).
- **[G]** Unter 2,1 Millionen echten BC1-Blöcken passen 0,136 % in kein ASTC-Muster („Problemblöcke“).
- **Korrektur nötig:** In `docs/STATUS.md` steht, BC1 koste im Sparmodus rund 6 ms pro 2048². Das gilt nur für die künstlichen Testblöcke. Mit drei echten Texturen waren es **0,48 bis 0,53 ms [G, je ein Lauf]**. Texturen mit ausgestanzten Rändern (Blätter, Gitter) sind noch nicht gemessen. Miss sie und berichtige den Eintrag.
- **Schwäche der Qualitätszahlen:** BC5, BC6H und BC7 wurden aus Texturen erzeugt, die schon BC1 oder BC3 waren. Das ist zu leicht. Nimm zusätzlich echte Fotos, Verläufe, Normal-Maps, Schrift und weiches Alpha.

---

## 3. Der Kern des Plans für den Sparmodus

Das Budget bei 2x ist klein, aber es reicht für jedes Format außer einem:

- BC1 und BC4 haben 4 Bit pro Pixel. Erlaubt sind also 8 Bit insgesamt.
- BC2, BC3, BC5, BC6H und BC7 haben 8 Bit pro Pixel. Erlaubt sind also 16 Bit insgesamt.

Daraus folgen zwei Bauarten:

1. **Blöcke behalten + gleich große Kopie:** Originalblöcke (1x) plus ein von der GPU gelesenes Format mit derselben Größe (1x) = 2,0x.
2. **Umkehrbar:** Nur ein ASTC-Block, aus dem sich der Originalblock bitgenau zurückrechnen lässt. Bei BC1 und BC4 ist das ebenfalls 2,0x, meist mit besserem Bild.

| Format | Plan A | Plan B | Insgesamt |
|---|---|---|---|
| BC1 | Umkehrbares ASTC 4x4 | Blöcke + ETC2 RGB8 bzw. RGB8A1 | 2,0x |
| BC2, BC3 | Blöcke + ASTC 4x4 | Blöcke + ETC2 RGBA8, dann AFRC 8 bpp | 2,0x |
| BC4 | Umkehrbares ASTC (Luminanz) | Blöcke + EAC R11 | 2,0x |
| BC4 mit Vorzeichen | Blöcke + EAC R11 SNORM | keiner bekannt | 2,0x |
| BC5 | Blöcke + EAC RG11 oder Blöcke + ASTC mit zwei Ebenen, das Bessere gewinnt | das andere der beiden | 2,0x |
| BC5 mit Vorzeichen | Blöcke + EAC RG11 SNORM | keiner bekannt | 2,0x |
| BC6H ohne Vorzeichen | Blöcke + ASTC 4x4 HDR | keiner bekannt | 2,0x |
| BC6H mit Vorzeichen | **kein Weg bekannt** | siehe Abschnitt 7 | 9x |
| BC7 | Blöcke + ASTC 4x4 | Blöcke + AFRC 8 bpp | 2,0x |

**Ohne `TRANSFER_SRC`** darf die gelesene Kopie das ganze Budget nutzen. Wähle dort immer die beste Qualität, die noch in 2x passt, zum Beispiel AFRC mit 16 bpp für BC3 und BC7 (52,2 und 64,9 dB **[G]**) und R8/RG8 für BC4 und BC5. Nur BC6H braucht auch dort ASTC HDR.

Bau das als eine klare Regel: Format und `TRANSFER_SRC` hinein, bester Weg innerhalb des Budgets heraus. Die Stelle dafür ist `panvk_bcn_select_path()`.

### Bitrechnung für ASTC 4x4 (128 Bit) [R]

Der Kopf braucht 17 Bit bei einer Partition und 29 Bit bei zwei. Eine zweite Gewichtsebene kostet 2 Bit extra.

- **BC1, der Beweis, dass es immer geht:** Kopf 17 + Farben 6x8 = 48 + Gewichte 16x2 = 32. Es bleiben **31 Bit frei**. Der BC1-Block hat 64 Bit. Seine 32 Index-Bits stecken direkt in den Gewichten. Seine 32 Farb-Bits passen in die 31 freien Bits plus ein unterstes Farbbit. Damit gibt es für **jeden** BC1-Block mindestens eine umkehrbare Kodierung, auch für Problemblöcke. Nur deren Aussehen ist dann eine Näherung.
  - Vierfarbblöcke und Dreifarbblöcke ohne Schwarz behalten ihre heutige Kodierung. Die 565-Farben lassen sich aus den 8-Bit-Farben zurückrechnen, frei sind 31 und 37 Bit.
  - Plane einen eindeutigen Code ein, der sagt, welche Kodierung benutzt wurde. Auch die Reihenfolge der Endpunkte und Blöcke, deren beide Farben gleich sind, müssen eindeutig sein.
  - Für Problemblöcke mit Transparenz: Zwei Ebenen mit drei Gewichtsstufen (17 + 2 + 52 Bit) lassen 57 Bit für 8 Werte zu je 7 Bit. Alpha und die sichtbaren Farben stimmen dann, nur die Farbe unter den transparenten Pixeln nicht. Bisher gilt: Transparente Pixel sind ganz exakt. Zeig mir den Unterschied, bevor du das änderst.
- **BC3 mit gleichbleibendem Alpha im Block:** 17 + 64 + 32 = 113 Bit. Passt mit vollen 8-Bit-Farben, also fast verlustfrei.
- **BC3 mit wechselndem Alpha:** zwei Ebenen, 17 + 2 + 64 = 83 Bit. Für 8 Endpunktwerte bleiben 45 Bit, das sind 48 Stufen. Alpha hat dann 4 statt 8 Stufen. Probiere auch zwei Partitionen für harte Kanten.
- **BC4 im 8-Stufen-Modus:** 17 + 16 + 48 = 81 Bit, 47 frei. Fast so genau wie R8. Der 6-Stufen-Modus mit festem 0 und 255 ist der schwierige Fall: Teste dort 5-Bit-Gewichte und zwei Partitionen. Reicht das nicht, nimm Plan B.
- **BC5 mit zwei Ebenen:** 5 Gewichtsstufen brauchen 75 Bit. Es bleiben 34 Bit für 4 Endpunkte mit vollen 8 Bit.
- **BC6H:** 17 + 48 Bit für 3-Bit-Gewichte lassen 6 Endpunkte mit vollen 8 Bit zu. Mit 4-Bit-Gewichten sind es 192 Stufen. BC6H und ASTC HDR rechnen beide ungefähr logarithmisch, das passt gut zusammen.
- **BC7:** Modus 6 ohne Alpha passt mit 4-Bit-Gewichten und 192 Endpunktstufen, also fast verlustfrei. Modus 4 und 5 passen zu zwei Ebenen. Modus 1, 3 und 7 brauchen zwei Partitionen mit rund 40 Stufen. Modus 0 und 2 brauchen drei Partitionen und sind am schwersten. Probiere pro Block mehrere Kandidaten und nimm den mit dem kleinsten Fehler.

---

## 4. Reihenfolge

Erst der Sparmodus (Schritt 0 bis 5), dann der exakte Modus (Abschnitt 5), dann Schritt 6. Ausnahme: Die Messungen E0 aus Abschnitt 5 kommen früh, zusammen mit Schritt 1.

Kein Treibercode vor den Beweisen. Jeder Schritt hat eine Schranke. Erst wenn sie erfüllt ist, geht es weiter.

**Schritt 0: Bestand sichern.** `git status` prüfen (offen sein darf nur `.claude/`). Neuer Mesa-Branch `pave/bcn-2x` von `pave/bcn-native`. Arbeitslog `docs/BCN-2X.md` anlegen: Ziel, Tabelle je Format, letzter Schritt, nächster Schritt. Nach jedem Schritt aktualisieren, damit ein neuer Chat ohne Verlust weitermachen kann.

**Schritt 1: Die Annahme prüfen, an der BC1 und BC4 hängen [?].** Ignoriert die Mali die freien Bits eines ASTC-Blocks? Lade gültige Blöcke zweimal hoch, einmal mit Nullen und einmal mit Zufall in den freien Bits, für jede geplante Kodierung, linear und sRGB. Die gelesenen Pixel müssen bitgleich sein.
- *Schranke:* 0 Abweichungen bei mindestens einer Million Blöcken. Sonst gilt für BC1 und BC4 Plan B.

**Schritt 2: Alles zuerst auf der CPU beweisen.** Schreib die Encoder als eigenen Referenzcode in `tools/bcn-test`. Das läuft auf dem PC ohne Handy. Miss jede Variante auf echten Texturen und schweren Fällen.
- *Schranke für umkehrbar:* Hin und zurück ergibt dieselben 64 Bit: alle Farbpaare gezielt an den Rändern (gleiche Farben, beide Reihenfolgen, Schwarz, Weiß), alle 65.536 Schwarz-Masken und mindestens 100 Millionen Zufallsblöcke.
- *Schranke für Qualität:* Tabelle Plan A gegen Plan B gegen heute. Danach pro Format eine Entscheidung mit Begründung.

**Schritt 3: In den Treiber, je Format ein Patch, größter Gewinn zuerst.**
1. BC6H ohne Vorzeichen (5x auf 2x)
2. BC1 (3x auf 2x, das häufigste Format)
3. BC4 und BC5 (3x auf 2x)
4. BC2 und BC3 (2,5x auf 2x)
5. BC7 (2,5x auf 2x)

Für die umkehrbaren Formate müssen **alle** Leser der Originalblöcke umgestellt werden: Bild zu Puffer, Bild zu Bild (gleiches Format und Format mit gleicher Blockgröße), Teilbereiche, Arrays, 3D, Mips, Blit und Null-Initialisierung. Suche dafür in `src/panfrost/vulkan` nach `bcn_path`, `bcn_no_blocks` und `PANVK_BCN_PLANE`. Vorlage für den Umweg über Speicher ist `cmd_bcn_copy_through_memory()`.
- *Schranke je Patch:* `bcn_upload exact` und `exact noread` mit 0 Fehlern, Zurücklesen bitgenau, BC-CTS im exakten Modus mit 0 Fehlern. Im Sparmodus darf die CTS nur an Farbwerten scheitern, nie an zurückgelesenen Blöcken.

**Schritt 4: Tempo beim Hochladen.** Ziel: kein Format über 3 ms pro 2048² mit Mips, gemessen mit echten Blöcken. Ideen: einfache Blöcke in einem schnellen ersten Durchgang, schwierige in einer Liste für einen zweiten Durchgang (indirekter Dispatch). Tabellen statt Suche. Kandidaten vorab aussortieren.

**Schritt 5: DirectX beweisen.** Erweitere `tools/dxcube` um eine eigene Szene mit Texturen in BC1 bis BC7 über D3D11 (DXVK native liegt im Gast unter `~/dxvk-native`) und möglichst D3D12. Prüfe damit den echten Speicher (`PANVK_DEBUG=bcn`), das Bild und das bitgenaue Zurücklesen über `CopyResource`.

**Schritt 6: Spiel, Nachladen, Abschluss** nach Abschnitt 6 und 9.

---

## 5. Zweites Ziel: der exakte Modus, so sparsam wie möglich

Hier gibt es **keinen festen Zielwert**, auch nicht 2x. Ich will so wenig RAM und so wenig GPU-Zeit wie irgend möglich, und **jedes Pixel bleibt bitgleich** zum heutigen exakten Modus.

**Fertig, wenn** jede Stufe unten gemessen ist und du keinen Schritt mehr kennst, der noch mindestens 5 % RAM oder Zeit spart. Dabei gilt immer:
- 0 abweichende Pixel in `bcn_upload exact` und `exact noread`, BC-CTS mit 0 Fehlern.
- Nicht mehr Bilder über 50 ms als heute, auch beim Nachladen und bei schnellen Kameradrehungen.
- Aller Speicher zählt mit, auch der des Treibers. Freigegebener Speicher muss wirklich ans System zurückgehen.

### Stand heute (2048² mit Mips)

| Format | RAM mit / ohne `TRANSFER_SRC` [G] | ms mit / ohne [G] | Untergrenze ohne, nur Speicherverkehr [R] |
|---|---|---|---|
| BC1 | 9x / 8x | 0,76 / 0,62 | 0,50 ms |
| BC3 | 5x / 4x | 0,90 / 0,66 | 0,56 ms |
| BC4 | 5x / 4x | 0,72 / 0,57 | 0,28 ms |
| BC5 | 5x / 4x | 0,86 / 0,64 | 0,56 ms |
| BC6H | 9x / 8x | 1,60 / 1,37 | 1,01 ms |
| BC7 | 5x / 4x | 1,57 / 1,20 | 0,56 ms |

Zwei Folgerungen:
- **RAM:** Alle Formate, die die GPU kleiner speichert, runden. Eine einzelne Textur bleibt also exakt groß, solange sie ganz und ungepackt daliegt. Sparen lässt sich nur durch verlustfreies Packen und dadurch, dass nicht alles gleichzeitig entpackt ist.
- **Zeit:** BC1 bis BC5 laufen schon am Limit aus Lesen und Schreiben (D-0015). Viel schneller wird es fast nur, wenn **weniger entpackt** wird.

**Meine Erwartung, geschätzt und nicht gemessen:** in Spielen grob 2,5x bis 4x statt 4x bis 9x. Rechenbeispiel 0 A.D. (86 MiB Blöcke, heute 466 MiB): Ist die Hälfte der Texturen entpackt, sind es etwa 320 MiB (3,7x), bei einem Viertel etwa 200 MiB (2,4x). AFBC ist darin noch nicht eingerechnet.

### E0: Zuerst messen, dann bauen
1. Welcher Anteil der BC-Texturen wird pro Bild und pro 10 Sekunden wirklich benutzt? In 0 A.D. und in der DirectX-Szene.
2. Wie klein packt AFBC die exakt entpackten Texturen? Summe der belegten Daten aus den AFBC-Kopfdaten, für alle Formate und echte Texturen.
3. Wie binden DXVK, vkd3d und 0 A.D. ihre Texturen? Unser Treiber bietet `descriptorBuffer` und Update-after-Bind an **[Code]**. Benutzt ein Programm das oder bindless, sieht der Treiber nicht, welche Textur gelesen wird.
4. Kann `KBASE_IOCTL_MEM_COMMIT` den Speicher hinter einer festen Adresse verkleinern und wieder vergrößern, und wie schnell? Der Befehl steht in unserem uAPI-Header, wir nutzen ihn noch nicht **[?]**.

Diese vier Zahlen entscheiden die Reihenfolge der Stufen. Miss sie früh, am besten zusammen mit Schritt 1, denn E1 bis E3 brauchen dieselbe Grundlage.

### Die Grundlage für E1 bis E3
Das Bild meldet der App nur den Platz für die Originalblöcke (1x). Die entpackte Kopie gehört dem Treiber. Sie bekommt eine **feste GPU-Adresse**, und nur der Speicher dahinter wächst und schrumpft. So bleiben alle Deskriptoren gültig, die die App schon geschrieben hat.
- Schrumpfen erst, wenn die GPU mit dem Speicher sicher fertig ist.
- Speichermangel wird sauber gemeldet, `VK_EXT_memory_budget` bleibt ehrlich.
- Das hilft auch dem Sparmodus: Dort sind dann in DirectX-Spielen sogar weniger als 2x möglich.

### E1: Nur entpacken, was gebraucht wird
Entpackt wird vor der ersten Benutzung statt beim Hochladen. Texturen, die nie benutzt werden, kosten dann weder Zeit noch eine große Kopie. Damit die erste Benutzung nicht ruckelt, wird mit einem festen Zeitbudget pro Bild vorgearbeitet.

### E2: Verlustfrei packen mit AFBC und den Rest freigeben
AFBC kann auf dieser GPU laut `pan_afbc_format()` alle exakten Formate: RGBA8, R16, RG16 und RGBA16F **[Code]**. Allein spart es keinen RAM, weil der volle Platz reserviert bleibt.
- Ablauf: nach AFBC entpacken, Größe aus den Kopfdaten lesen, Daten nach vorn zusammenschieben, den Rest freigeben.
- AFBC lässt sich nur mit einem Fragment-Durchgang schreiben. Vergleiche: direkt im Fragment-Shader entpacken oder erst per Compute in einen wiederverwendeten Zwischenspeicher und dann kopieren.
- Packt eine Textur schlecht, bleibt sie ungepackt.
- Miss auch die FPS. AFBC senkt die Bandbreite beim Lesen und könnte das Spiel schneller machen.

### E3: Unbenutzte Texturen wieder einklappen
Wird eine Textur eine Weile nicht benutzt, gibt der Treiber die entpackte Kopie frei. Die Blöcke bleiben. Vor der nächsten Benutzung wird neu entpackt.
- Nur erlaubt, wenn der Treiber **sicher** weiß, was jeder Submit liest. Im Zweifel bleibt die Textur entpackt.
- Wartezeit und Budget pro Bild so wählen, dass nichts ruckelt.
- **Sicherheitstest:** Liegt die Kopie in einem Speicherbereich, der bei Zugriff wächst (`BASE_MEM_GROW_ON_GPF`), verrät seine Größe hinterher jeden unerlaubten Zugriff. Erwartet: 0 Zugriffe in allen Tests und im Spiel. Provoziere dafür keine GPU-Fehler ohne mein OK.

### E4: Kleine Gewinne ohne Haken
- BC6H und BC1 ohne Alpha: Das Alpha der entpackten Kopie wird nie gelesen. Dort passen die Originalblöcke hinein, aus 9x wird 8x. Prüfe Randfarben und Blits.
- BC1 ohne Alpha: RGB8 statt RGBA8 wäre 7x mit und 6x ohne `TRANSFER_SRC`. Die GPU kann RGB8 lesen **[Code]**. Miss Schreib- und Lesetempo.
- DXVK nutzt vermutlich immer BC1 **mit** Alpha **[?]**. Dann hilft das bei BC1 nur anderen Programmen.

### E5: Schneller entpacken
- **BC7 und BC6H:** Blöcke nach Modus sortieren und jeden Modus für sich entpacken. Blöcke mit nur einem Modus waren bei BC7 schon schneller als gemischte (0,66 bis 0,69 gegen 0,86 ms für eine Ebene) **[G]**.
- **BC4:** mehrere Pixel auf einmal schreiben, über ein breiteres Format auf demselben Speicher.
- **Schon gescheitert, nicht wiederholen:** Arbeit eines Blocks auf mehrere Lanes verteilen, gemeinsamer Speicher, ein Pixel pro Aufruf im Compute-Shader. Zahlen in D-0015 und D-0017.

### E6: Die große Idee, nur falls E1 bis E3 nicht reichen
Ist eine Textur gerade eingeklappt, liest der Shader direkt aus den Originalblöcken und entpackt selbst. Das ist kurz langsamer, aber nie falsch. Damit ginge das Einklappen auch bei bindless, und sogar einzelne Mips oder Kacheln könnten eingeklappt sein. Dann hinge der RAM vor allem von der Bildschirmauflösung ab, nicht von der Zahl der Texturen. Der Haken: Filterung im Shader muss bitgleich zur Hardware sein, und jeder Texturzugriff wird aufwendiger. Beweise beides an einem kleinen Test, bevor du es einbaust.

### Was sofort gelten darf
E4 und E5 ändern kein Pixel und dürfen direkt in den exakten Modus, wenn sie messbar besser sind. E1 bis E3 und E6 kommen zuerst hinter einen Schalter. Ob sie Standard werden, entscheide ich mit deinen Zahlen.

---

## 6. Die native Referenz

Echtes BC kann diese GPU nicht. Es gibt aber einen ehrlichen Ersatz: Formate, die sie in Hardware liest und die pro Block genauso groß sind.

| BC-Format | Natives Gegenstück mit gleicher Größe |
|---|---|
| BC1 | ETC2 RGB8 / RGB8A1 |
| BC4 | EAC R11 |
| BC5 | EAC RG11 |
| BC2, BC3, BC7 | ASTC 4x4 |
| BC6H | ASTC 4x4 HDR |

- **Testszene:** eigenes Programm, viele Texturen, viel Überdeckung, trilinear und anisotrop. Einmal mit BC durch unseren Treiber, einmal mit dem nativen Gegenstück. Das ist die 90-%-Messung.
- **Nachlade-Test:** dieselbe Szene lädt jedes Bild neue Texturen nach, einmal BC, einmal nativ. Vergleiche p99, 1 % low und Bilder über 50 ms.
- **Spiel:** 0 A.D. mit `tools/bcn-test/game-0ad.sh`, `FRAMETIME=1` und `frametimes.py`. Hebe seine 60-FPS-Grenze auf (`GAME_ARGS`). Zwei Läufe desselben Treibers unterschieden sich um bis zu 10 %. Miss deshalb jede Variante mindestens dreimal im Wechsel.
- Prüfe auch, warum der Sparmodus dort im Schnitt etwa 5 % langsamer war als exakt.
- Ein Schalter, der nur zum Messen dient, ist erlaubt. Er muss klar so heißen und darf nie von selbst aktiv werden.

---

## 7. Wenn etwas nicht klappt

- Gib nicht beim ersten Fehlschlag auf. Ein Format gilt erst als nicht erreichbar, wenn Plan A, Plan B und mindestens eine eigene Idee gebaut oder durchgerechnet sind.
- Eigene Ideen sind ausdrücklich erwünscht. Kein Weg ist zu ungewöhnlich, solange Abschnitt 8 gilt.
- **BC6H mit Vorzeichen** ist die einzige bekannte Lücke: RGB9E5, R11G11B10 und ASTC HDR haben kein Vorzeichen. Prüfe, ob es doch einen Weg gibt. Wenn nicht, schreib den Beweis auf und lass es exakt. Es ist selten.
- **Ausweichidee für alles:** Das Einklappen unbenutzter Texturen aus Abschnitt 5 (E1 und E3) wirkt auch im Sparmodus.
- Miss jeden Fehlschlag und dokumentiere ihn.

---

## 8. Feste Regeln

**Handy und Zugang**
- Frag mich zu Beginn **einmal gesammelt**: nach dem SSH-Passwort, ob das Handy angeschlossen und frei ist, und nach dem OK für mehrere Release-Builds zu je etwa 4 Minuten. Schritt 2 geht ohne Handy. Warte also nicht untätig.
- Schreib das Passwort niemals in eine Datei, ein Log, einen Commit oder ins Memory. Gast: `PW_SSH=<Passwort> scripts/phone/guest.sh '<Befehl>'`. adb: `/mnt/c/Users/<user>/AppData/Local/Android/Sdk/platform-tools/adb.exe`.
- Bricht die Verbindung ab, frag mich zuerst. Beim letzten Mal hatte ich das Handy nur abgesteckt.
- Schone das Handy: vor langen Läufen Akku und Temperatur prüfen, GPU-Lasttests mit mittlerer Priorität, danach den Speicher von `com.android.systemui` prüfen (normal: einige hundert MB). Stoppe nur Prozesse, die du selbst gestartet hast.

**Code**
- Der exakte Modus bleibt Standard und bitgenau. Verlustbehaftete Wege sind zuschaltbar. Den Standard ändere nur ich.
- Kein Schummeln: keine falschen Vulkan-Angaben, keine Sonderfälle für Tests oder Benchmarks, keine übersprungenen Fehler, kein Verstecken von Speicher an anderer Stelle. Zähle **allen** Speicher mit, auch treibereigenen.
- Kein fremder Code. Studieren ist erlaubt, kopieren und ausführen nicht, auch nicht aus anderen Mesa-Treibern oder fremden Textur-Encodern. DXVK und vkd3d sind nur als Laufzeit erlaubt.
- Mesas Regeln verbieten KI-Änderungen in `src/panfrost`. Ich habe entschieden, dass wir es trotzdem tun: Die Patches bleiben nur in diesem Repo, tragen `Generated-by: LLM` und gehen nie an Mesa.
- Nicht anfassen: `pave/2026-12-12`, `pave/bcn-native` und `spike/bc1-speed`.

**Commits**
- Als theonuverse mit `-s`, ohne Claude-Co-Autor. Jeder Commit baut einzeln und hat die Kopfzeilen, die `scripts/driver/export.sh` verlangt.
- Lokale Commits sind ok. Frag mich vor: Push, Umschreiben veröffentlichter Commits, Paketinstallation, Installation des Treibers, Tests, die absichtlich GPU-Fehler auslösen, und langen Builds (nenne vorher die Zeit).

**Bekannte Fallen**
- Release nur gegen Release messen, immer im Wechsel (alt, neu, alt, neu), mindestens dreimal, ohne laufenden Build daneben.
- Der Bench nutzt Zufallsblöcke. Nimm für Aussagen über Spiele `BENCH_DDS=<Datei>` mit echten Texturen. Einzelne Ausreißer kommen vor, einmal sogar 0,000 ms.
- Vor dem Kopieren des Treibers warten, bis ninja fertig gelinkt hat, und mit `cmp` prüfen, dass es wirklich der neue ist.
- Im Gast gehört `~/build/reltools` vorn in den `PATH`. Einzelne geänderte Dateien nach `~/src/mesa` kopieren baut in etwa 15 Sekunden, `phone-sync.sh` baut alles neu.
- Der Gast zeigt eine falsche Uptime. Neustarts nur über adb prüfen.

---

## 9. Arbeitsweise und Abgabe

- Zeig mir am Anfang einen kurzen Plan, dann leg los. Technische Fragen entscheidest du selbst. Frag nur bei Qualität gegen RAM, bei Risiken oder wo Abschnitt 8 es verlangt.
- Nach jedem Schritt: bauen, testen, messen, `docs/BCN-2X.md` aktualisieren, committen. Bei einer Verschlechterung beheben oder zurücknehmen.
- Behalte nur, was messbar besser ist.

**Am Ende will ich:**
1. Tabelle vorher und nachher je BC-Format, für den Sparmodus und den exakten Modus: RAM mit und ohne `TRANSFER_SRC`, Upload-Zeit, Qualität (Mittel, schlechteste Textur, größter Fehler).
2. Jedes Ziel aus Abschnitt 1: erreicht oder nicht, mit Beleg. Für den exakten Modus: was jede Stufe E1 bis E6 gebracht hat und wo die Grenze liegt.
3. FPS, 1 % low und p99 gegen die native Referenz, im DirectX-Test und in 0 A.D.
4. Vergleichsbilder für die schlechtesten Fälle, vergrößert, die du selbst angesehen hast.
5. CTS-Ergebnisse, offene Fehler und Ungetestetes, ehrlich benannt.
6. Aktuelle Doku (`STATUS.md`, D-0017, `LESSONS.md`), saubere lokale Commits und eine klare Empfehlung, was ich einschalten soll.
