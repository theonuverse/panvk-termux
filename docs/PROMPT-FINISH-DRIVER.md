# SUPERPROMPT: Den Treiber fertig machen (Fedora-Plan, Phase 5 und 6)

Antworte auf Deutsch, einfach und kurz. Ich bin kein Treiberentwickler. Es gibt **kein Zeitlimit**. Arbeite Schritt für Schritt, bis der Treiber fertig ist oder jede Lücke bewiesen ist.

**[G]** heißt gemessen, **[Code]** im Quelltext gelesen, **[?]** ungeprüft. Verlass dich auf [?] erst nach einem eigenen Test.

---

## 1. Ziel

Unser Vulkan-Treiber für die Mali-G1-Ultra soll fertig werden: mehr können, richtig rechnen, und das bewiesen. Danach kommen Tempo und Spiele, nicht vorher.

| Ziel | Fertig, wenn |
|---|---|
| **A. Schrittweises Rendern** (incremental rendering, D-0027b) | Ein eigenes Testprogramm überfüllt den Speicher für die Geometrie absichtlich. Jedes Pixel stimmt mit dem Bild ohne Überlauf überein, in allen Fällen aus Schritt 1. Kein verlorenes Gerät. |
| **B. Tessellation** (D-0022) | `dEQP-VK.tessellation.*`: 0 Fehler. DXVK meldet Feature-Level 11_0. Eigener Test gegen eine CPU-Referenz: 0 Fehler. |
| **C. Schreiben aus Vertex-Shadern** (D-0024) | Ohne Schalter an, die CTS-Gruppen dazu ohne Fehler, jeder Schreibzugriff passiert genau einmal. Mit A und B zusammen: Feature-Level 11_1. |
| **D. Tiefengrenzen** (`depthBounds`, D-0023) | Die CTS-Gruppe dazu ohne Fehler. Wer es nicht nutzt, zahlt nichts. |
| **E. Vulkan und OpenGL für X11-Programme** (D-0030) | `vkcube --wsi xcb` und `glxgears` laufen unter KWins Xwayland auf der GPU. |
| **F. Phase 6: Konformität** (§6.9) | Die **ganze** CTS-Liste: mindestens 99,5 % der ausgeführten Fälle bestanden, 0 Abstürze, 0 verlorene Geräte. Jeder übrige Fehler ist erklärt. |
| **G. Paket** | Neues Paket, installiert und getestet, wenn ich Ja sage. |

**Gehört nicht dazu:** Sparse-Ressourcen (D-0026), `shaderFloat64` (D-0025, nur falls am Ende leicht), Raytracing, Mesh-Shader, Tempo (Phase 7), Spiele (Phase 8), Änderungen an den BC-Texturen.

---

## 2. Stand (23.12.2026)

- Mesa liegt in `build/mesa`, Branch `pave/bcn-2x`, 106 Patches auf `e925789d72d`. Exportiert nach `driver/patches`. Auf dem Handy ist Paket `1.pave5` installiert, es enthält alle 106.
- **CTS [G]:** Jeder 16. Fall aller Gruppen, 200.809 Fälle: 53.150 bestanden, 0 Fehler, 147.659 nicht unterstützt. Ausgelassen: `spirv_assembly.*constant_data*` (GPU-Watchdog). Die ganze Liste (3.212.943 Fälle) lief noch nie.
- **D-0019 bis D-0021** (Polygon-Modi, Cull-Distanzen, 16 Viewports) sind fertig und getestet [G].
- **Schrittweises Rendern läuft** auf kbase seit den Patches 0038 bis 0041 [G]: `glmark2` terrain mit 2 und 3 Heap-Stücken je 15 von 15 Läufen. Bewiesen ist damit nur, dass nichts abstürzt. **Ob die Bilder stimmen, hat niemand geprüft.**
- Offene Fehler: Tabelle „Open bugs“ in `docs/STATUS.md`.

**Lies zuerst:** `docs/STATUS.md`, dann im Plan (`docs/PLAN-FEDORA-PANVK.md`) §0, §6.1 bis §6.3, §6.7, §6.8, §6.9, §6.10 und §16.1, dann `docs/LESSONS.md` und `docs/CTS.md` ganz.

---

## 3. Reihenfolge

Jeder Schritt hat eine Schranke. Erst wenn sie erfüllt ist, geht es weiter. Neue Fähigkeiten werden erst angeschaltet, wenn ihr Test bestanden ist, nie vorher.

### Schritt 0: Start
- `git status` im Repo und in `build/mesa` prüfen (offen sein darf nur `.claude/`). Neuer Mesa-Branch `pave/finish` von `pave/bcn-2x`.
- Arbeitslog `docs/FINISH-DRIVER.md` anlegen: Ziel, Tabelle A bis G, letzter Schritt, nächster Schritt. Nach jedem Schritt aktualisieren, damit ein neuer Chat ohne Verlust weitermachen kann.
- Ausgangswerte festhalten: `tools/gs-test/run.sh check` und `raster`, die 6.389 BC-Fälle, glmark2 und vkmark mit dem installierten Paket. Damit fällt jede Verschlechterung auf.

### Schritt 1: Schrittweises Rendern beweisen und fertig machen (D-0027b)
**So arbeitet es [Code]:** Ist der Tiler-Heap voll, ruft die Firmware einen Handler auf der Fragment-Queue auf (`csf/panvk_vX_exception_handler.c`, je einer für „mit/ohne Tiefe“ mal Zahl der Farbziele). Er zeichnet alles bisherige, gibt die Heap-Stücke frei und zählt `tiler_oom_ctx.counter` hoch. Dafür baut jeder Render-Pass drei zusätzliche Beschreibungen: erster, mittlerer und letzter Teil (`csf/panvk_vX_cmd_draw.c`, Schleife über `PANVK_IR_PASS_COUNT`). Die Teile speichern in die **Anhänge selbst** (`fb.spill` in `panvk_vX_cmd_draw.c`) und laden von dort wieder. Der Handler ist nur zwischen `setup_tiler_oom_ctx()` und dem Ende von `wait_finish_tiling()` angemeldet. Für v14 gibt es eigene Zweige, die auf unserem Kernel-Treiber noch nie auf richtige Bilder geprüft wurden.

1. **Testprogramm `tools/ir-test`** nach dem Vorbild von `tools/gs-test`: ein Render-Pass mit viel mehr Geometrie, als der Heap fasst. Gezeichnet mit normalem Heap und mit `PANVK_TILER_MAX_CHUNKS=2` und `3`. Alle Pixel vergleichen, untereinander und mit einer CPU-Referenz. **Ein Lauf zählt nur, wenn der Heap wirklich überlief** (Zähler oder `PANVK_HEAP_STATS=1`: Spitze gleich Grenze). Prüfe auch, dass der Test Fehler findet: einmal absichtlich kaputt machen.
2. **Fälle**, alle mit Überlauf:
   - Farbformate jeder Sorte, 1 bis 8 Farbziele, mit und ohne Tiefe und Stencil, gemeinsame und getrennte Tiefen-/Stencil-Bilder, nur eins von beiden gebunden
   - alle Lade- und Speicherarten, auch `DONT_CARE` und `NONE`: Was nicht gespeichert werden soll, muss zwischen den Teilen trotzdem erhalten bleiben. Was laut Vulkan unberührt bleibt, darf sich nicht ändern
   - Render-Fläche kleiner als das Bild und nicht an Kacheln ausgerichtet
   - 2x, 4x, 8x und 16x MSAA mit Auflösung, und Rendern mit mehreren Samples in ein einfaches Bild
   - mehrere Ebenen (auch mehr als 8), Multiview, 3D-Bilder
   - AFBC, AFRC, linear, Kachelformat
   - Überblendung und Reihenfolge über die Teile hinweg, Tiefentest mit später Geometrie
   - Occlusion-Queries (Summe über die Teile, nichts doppelt), Schreiben und Zählen im Fragment-Shader (genau einmal je Fragment), `discard`, Tiefe aus dem Shader
   - Input-Attachments und Tile-Image-Lesen
   - Geometrie-Shader, Transform-Feedback, mehrere Viewports
   - Secondary-Command-Buffer, `SIMULTANEOUS_USE`, unterbrochenes und fortgesetztes Rendern, mehrere Bilder unterwegs, zwei Queues
3. **CTS mit kleinem Heap:** die 1/16-Stichprobe mit `PANVK_TILER_MAX_CHUNKS=2`. Sie darf nichts verlieren, was mit normalem Heap besteht. **Dabei können Geräte verloren gehen, frag mich vorher.**
4. **Der echte Fall ohne Schalter:** mehr Geometrie, als der normale Heap fasst (64 Stücke zu 2 MiB). Miss Zeit und Speicher.
5. **Ältere Kernel** (uAPI unter 1.35, bei uns `PANVK_KBASE_SPLIT=1`): Dort ist ein Überlauf tödlich. Entscheide mit einem kleinen Versuch, ob es einen einfachen Weg gibt. Sonst sauber dokumentieren.
- *Schranke:* Ziel A, dazu `dEQP-VK.memory.pipeline_barrier.graphics.*` ohne Fehler und glmark2 nicht langsamer.

### Schritt 2: Tessellation (D-0022), der größte Gewinn für Spiele
- **Bausteine:** `src/poly` ist Mesas gemeinsame Bibliothek, wir benutzen sie schon für Geometrie-Shader. Für Tessellation ist da: `nir/poly_nir_lower_tess.c` (`poly_nir_lower_tcs`, `poly_nir_lower_tes`), `cl/tessellation.cl`, `cl/tessellator.h`, `tessellator.h` (`struct poly_tess_params`) [Code].
- **Vorbild zum Lesen, nicht zum Abschreiben:** `src/asahi/vulkan/hk_cmd_draw.c`, `hk_upload_tess_params()` und `hk_launch_tess()`.
- **Bei uns andocken:** `launch_gs()` in `csf/panvk_vX_cmd_draw.c`, der Heap `cmd_init_poly_heap()`, die Kernel in `src/panfrost/libpan/geometry.cl`, die Shader-Varianten in `panvk_vX_shader.c`.
- **In kleinen Schritten, jeder mit eigenem Test:**
  1. Vertex- und Control-Shader als Compute, Ausgaben gegen die CPU prüfen.
  2. Zählen, Prefix-Summe und Tessellator als Kernel. Dreiecke, Vierecke, Linien, alle drei Abstandsarten, Punktmodus.
  3. Evaluation-Shader als Hardware-Vertex-Shader, indizierter Draw.
  4. Indirekte Draws, Indizes mit Neustart, mehrere Instanzen.
  5. Zusammen mit Geometrie-Shader, Transform-Feedback, Queries, Polygon-Modi, Clip- und Cull-Distanzen, Viewports.
  6. Pipeline-Bibliotheken (DXVK benutzt sie immer) und dynamischer Zustand (`patchControlPoints`, Domain-Ursprung).
  7. Erst jetzt `tessellationShader = true`, mit ehrlichen Grenzen.
- Eigenes Testprogramm gegen eine CPU-Referenz, mit **vielen** Patches (Zehntausende). Die CTS zeichnet zu klein, um Fehler wie Wettläufe zu finden.
- Tessellation erzeugt viel Geometrie: Teste sie auch mit kleinem Heap (Schritt 1).
- *Schranke:* Ziel B, Geometrie- und Transform-Feedback-Tests unverändert ohne Fehler.

### Schritt 3: Schreiben aus Vertex-Shadern (D-0024)
- `vertexPipelineStoresAndAtomics` gibt es ab v13 schon hinter `pan_enable_vertex_pipeline_stores_atomics`, nur für ANGLE an [Code]. Upstreams Kommentar sagt, dass die Hardware dort nicht mehr auf Verdacht liest.
- Prüfe zuerst mit einem eigenen Zähler-Test, ob ein Vertex-Shader auf v14 wirklich **genau einmal** je Vertex schreibt. Läuft er für Position und Varyings getrennt [?], muss er bei Schreibzugriffen als ein Stück laufen.
- *Schranke:* Ziel C. Der Standard ist an, ohne Schalter.

### Schritt 4: Tiefengrenzen (D-0023)
- Fragment-Shader liest die **gespeicherte** Tiefe des Pixels aus der Kachel und verwirft außerhalb der Grenzen. Achte auf MSAA, auf die frühe Tiefenprüfung und auf dynamische Grenzen.
- *Schranke:* Ziel D.

### Schritt 5: X11 ohne DRI3 (D-0030)
- `src/vulkan/wsi/wsi_common_x11.c`: Der Weg über den Prozessor (MIT-SHM) hängt an `wsi->sw` für das ganze Gerät, an etwa zehn Stellen. Er muss je **Verbindung** gelten, wenn der X-Server kein DRI3 hat. Probiere zuerst `MESA_VK_WSI_DEBUG=sw`, um zu sehen, was der Weg mit unserem Treiber macht.
- *Schranke:* Ziel E, `dEQP-VK.wsi.xcb.*` (Stichprobe) ohne neue Fehler.

### Schritt 6: Phase 6, die ganze CTS
1. **Bekannte Fehler zuerst**, jeder mit seiner Ursache, nicht mit einer Ausnahme:
   - `pipeline.fast_linked_library.empty_fs.primitive_discard`
   - `memory.dma_heap_memory.shader_access` und `shader_access_offset` (alte Daten gelesen: Cache-Pflege prüfen)
   - `spirv_assembly.*constant_data*` am GPU-Watchdog. **Jeder Lauf verliert ein Gerät, frag mich vorher.**
   - die 17 Fälle `query_pool.occlusion_query.copy_reset_results_*size_64*with_availability*` (zuletzt am 15.12. gelaufen, vielleicht schon behoben)
   - `vkCmdWaitEvents` nur mit `HOST`
2. **Stichprobe neu:** Nach B, C und D laufen tausende Fälle, die vorher „nicht unterstützt“ waren.
3. **Die ganze Liste** in Teilen, die sich fortsetzen lassen. Vier Läufe gleichzeitig. **[G]** Die Stichprobe brauchte knapp 7 Minuten, die ganze Liste also rund 1 Stunde 50. Frag mich vorher, das Handy muss frei sein, geladen und kühl. Zwischen den Teilen Temperatur und SystemUI-Speicher prüfen.
4. Jeder Fehler wird ein eigener Patch (Ursache, nicht Symptom) oder eine Zeile mit Begründung in `docs/CTS.md`.
- *Schranke:* Ziel F.

### Schritt 7: Paket und Abschluss
- Alle Patches exportieren, `release` in `driver/mesa.lock` erhöhen, Paket bauen, installieren, testen (Plasma, glmark2, vkmark, DirectX-Würfel, `dxbc11 first`, CTS-Stichprobe auf dem **installierten** Treiber). Installieren nur mit meinem Ja.
- `docs/STATUS.md`, der Plan (§14, §16.3), `docs/CTS.md`, `docs/LESSONS.md`, `docs/RELEASE-NOTES-DRAFT.md` und `README.md` auf den neuen Stand. Kein altes Zeug stehen lassen.

---

## 4. Modell und Aufwand

| Schritt | Empfehlung |
|---|---|
| 1 und 2 | Opus 5.6, xhigh, je ein eigener Chat |
| 3, 4, 6 | Opus 5.6, high |
| 5 | Sonnet 5.6, high |
| 0, 7 | Sonnet 5.6, medium |

Mit einem kleineren Modell: die Unterpunkte einzeln nehmen, einer je Chat, jeder mit seinem Test.

---

## 5. Feste Regeln

**Handy und Zugang**
- Frag mich zu Beginn **einmal gesammelt**: das SSH-Passwort, ob das Handy angeschlossen und frei ist, das OK für wiederholte Entwicklungs-Builds, für die CTS mit kleinem Heap (Schritt 1.3) und für die `constant_data`-Fälle (Schritt 6.1). Code lesen und schreiben geht ohne Handy. Warte also nicht untätig.
- Schreib das Passwort niemals in eine Datei, ein Log, einen Commit oder ins Memory. Gast: `PW_SSH=<Passwort> scripts/phone/guest.sh '<Befehl>'`. Adresse des Handys und Pfad zu adb: `scripts/phone/phone.local` (nur lokal, git ignoriert sie).
- **Keine privaten Daten ins Repo:** keine IMEI, Seriennummer, Adressen oder Konten, keine rohen `getprop`-, `dumpsys`- oder Bugreport-Ausgaben. Vor jedem Push danach suchen.
- Bricht die Verbindung ab, frag mich zuerst.
- Schone das Handy: vor langen Läufen Akku und Temperatur prüfen, Lasttests mit mittlerer Priorität, danach den Speicher von `com.android.systemui` prüfen (normal: einige hundert MB). Stoppe nur Prozesse, die du selbst gestartet hast. Starte das Handy nie neu, ohne zu fragen.

**Code**
- **Kein Schummeln:** keine falschen Vulkan-Angaben, keine Sonderfälle für Tests, Benchmarks oder Programme, keine übersprungenen Fehler, keine Fähigkeit melden, die nicht stimmt. Lieber ehrlich „nicht unterstützt“.
- **Kein fremder Code.** Studieren ist erlaubt, kopieren nicht, auch nicht aus anderen Mesa-Treibern. Mesas gemeinsame Bibliotheken (`src/poly`, `src/vulkan/runtime`, NIR) darf der Treiber benutzen.
- Die Patches bleiben nur in diesem Repo, tragen `Generated-by: LLM` und gehen nie an Mesa. Format: Plan §6.3.
- Der Panthor-Weg muss weiter bauen (`~/build/mesa-panthor` im Gast).
- BC-Texturen: Der exakte Modus bleibt Standard und bitgenau.
- Nicht anfassen: die Branches `pave/2026-12-12`, `pave/bcn-native`, `pave/bcn-2x` und `spike/bc1-speed`. Den Branch `backup/before-crosvm-cleanup` nie pushen.

**Commits**
- Als theonuverse mit `-s`, **ohne Claude als Co-Autor**, ohne „Generated with“. Jeder Mesa-Commit baut einzeln.
- Lokale Commits sind ok. Frag mich vor: Push, Umschreiben veröffentlichter Commits, Installation von Paketen und Treiber, Tests, die GPU-Fehler auslösen können, Paket-Builds auf dem Handy, Antworten in Issue #1.

**Wenn etwas klemmt**
- Nach **drei verschiedenen, begründeten** Versuchen am selben Fehler: aufhören, Belege nach `docs/LESSONS.md`, Schritt in `docs/STATUS.md` als blockiert markieren, mir sagen, mit dem nächsten Schritt weitermachen. Nie den Test abschwächen.

---

## 6. Bekannte Fallen (schon einmal bezahlt)

- `src/poly` rechnet mit 32 Lanes je Subgroup, Mali hat **16**. `panlib_1d(n)` zählt **Workgroups**, nicht Threads.
- Alles, was eine Shader-Variante auswählt, gehört in `panvk_hash_state()`. Sonst entscheidet der Cache auf der Platte, und der Fehler sieht zufällig aus.
- `info.outputs_written` ist leer, bis die Ein- und Ausgaben umgeschrieben sind. `info.writes_memory` gilt auch für Transform-Feedback.
- Großer Speicher kommt aus dem poly-Heap der Queue, nicht aus dem Command-Buffer. kbase gibt benutzten Speicher **nicht** genullt zurück.
- Ein Heap mit einem Stück kommt nie voran. Kleinste sinnvolle Grenze: 2.
- Zufällige Fehler, etwa einer von fünf Läufen: zuerst prüfen, welche Pipeline-Stufe welcher Subqueue gehört. Fehlende Barrieren sahen genau so aus.
- Pipelines aus Bibliotheken nehmen andere Wege als fertige. DXVK zeichnet damit die ersten Bilder: `~/dxcube/dxbc11 first`.
- Vergleichst du zwei Treiber, siehst du keinen Fehler, den beide haben. Prüfe gegen bekannten Inhalt oder die CPU.
- Leeres `CTS_ICD=` heißt Entwicklungs-Treiber. Der installierte: `CTS_ICD=/usr/share/vulkan/icd.d/pave_panvk.aarch64.json`.
- Tempo nur Release gegen Release messen (`~/build/mesa-rel`, `~/build/reltools` vorn im `PATH`), im Wechsel, mindestens dreimal, ohne Build daneben.
- Vor dem Messen mit `cmp` prüfen, dass wirklich der neue Treiber gebaut wurde.
- Einzelne geänderte Dateien nach `~/src/mesa` kopieren baut in Sekunden, `phone-sync.sh` baut alles neu.
- Unter proot gehen `strace <Programm>` und `gdb --args <Programm>`, das Anhängen an laufende Programme nicht. `/proc/uptime` im Gast ist falsch, Neustarts nur über adb prüfen.
- KWin bleibt auf OpenGL ES 2.0 (drirc, Patch 0066). Meldet Zink nach der Tessellation OpenGL 4.x, prüfe KWin und Plasma neu.

---

## 7. Arbeitsweise und Abgabe

- Zeig mir am Anfang einen kurzen Plan, dann leg los. Technische Fragen entscheidest du selbst.
- Nach jedem Schritt: bauen, testen, `docs/FINISH-DRIVER.md` aktualisieren, committen. Wird etwas schlechter, beheben oder zurücknehmen.

**Am Ende will ich:**
1. Die Tabelle A bis G: erreicht oder nicht, mit Beleg.
2. CTS vorher und nachher, jeder übrige Fehler mit Grund.
3. Was neu geht, in einfachen Worten: welche OpenGL- und DirectX-Stufe Programme jetzt sehen.
4. Tempo vorher und nachher (glmark2, vkmark, DirectX-Würfel), damit nichts langsamer geworden ist.
5. Was ungetestet ist, ehrlich benannt.
6. Aktuelle Dokumente, saubere lokale Commits, und eine klare Empfehlung für den nächsten Schritt (Tempo oder Spiele).
