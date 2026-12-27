# Was die Anwendung kann

Das vollständige Verzeichnis, mit dem Befehl, an dem jede Fähigkeit hängt. Die Befehle
braucht nur, wer die [Schnittstelle](Schnittstelle.md) benutzt oder am Quelltext
arbeitet. Ein Test (`crates/eisenbahn-bridge/tests/dokumentation.rs`) meldet, wenn ein
Befehl hier fehlt, wenn ihn das Fenster nicht ruft oder wenn die Zahlen nicht stimmen.

Was die Anwendung bewusst **nicht** tut, steht im
[README](../README.md#was-sie-nicht-tut).

---

## Der Datensatz

Ein Modell hat **62 Felder**, verteilt auf sechs Registerkarten: Stammdaten
(13), Vorbild (8), Technik (23), Ausführung (4), Beschreibung (3) und Preise
(11). Vier davon sind die Kennzahlen eines Gleisstücks — Bauform, Gleislänge,
Radius, Bogenwinkel —, mit denen es sich im Gleisplan verlegen lässt. Unter jedem
Feld kann stehen, was hineingehört. Drei weitere Reiter zeigen nicht Felder des Datensatzes, sondern was daran hängt: „Werkstatt“, „Züge“ und „Anlagen“.

| Was Sie tun können                                                   | Woran es hängt                              |
| -------------------------------------------------------------------- | ------------------------------------------- |
| Datensatz anlegen, ändern, ansehen                                   | `item_create`, `item_update`, `item_detail` |
| In den Papierkorb legen, zurückholen, endgültig entfernen            | `item_delete`, `item_restore`, `item_purge` |
| Den Papierkorb ansehen — mit Restlaufzeit der 30-Tage-Frist          | `item_trash`                                |
| Einen Datensatz verdoppeln                                           | `item_duplicate`                            |
| Zwischen Sammlung, Suchliste und Verkäufen verschieben oder kopieren | `item_change_area`                          |
| In eine andere Sammlung verschieben                                  | `item_change_collection`                    |
| Doppelt vergebene Digitaladressen finden                             | `item_address_conflicts`                    |
| Datensätze finden, die dasselbe Modell zu sein scheinen              | `item_duplicates`                           |

## Suchen, filtern, sortieren

| Was Sie tun können                                                   | Woran es hängt      |
| -------------------------------------------------------------------- | ------------------- |
| Schnellsuche über zwölf Felder, unempfindlich gegen fehlende Umlaute; mehrere Wörter dürfen in verschiedenen Feldern stehen | `item_search`       |
| Nach jedem Feld filtern, mit den Werten, die wirklich vorkommen — auch nach „ohne Angabe“ | `search_values`     |
| Sehen, wie sich die Treffermenge über die Auswertungsfelder verteilt | `search_statistics` |

Suche, Bereich und Sortierung gelten für **alle** Ansichten gleichzeitig.

## Ansichten

Sechs Ansichten auf dieselbe Treffermenge: Hauptfenster, Liste, Preistabelle,
Katalog, Datenblatt und Zugliste — dazu Anlagen und Auswertungen, die Bereiche und
Balken zum Anklicken haben.

Jede Ansicht lässt sich **drucken** oder über das Druckfenster von macOS als PDF
sichern, und es gibt **Etiketten** für Schachteln und Regale, wahlweise mit QR-Code.
Beides entsteht im Fenster aus Daten, die längst da sind, und hat deshalb keinen
eigenen Befehl.

## Sammlungen

| Was Sie tun können                                         | Woran es hängt                                                                               |
| ---------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| Sammlungen anlegen, umbenennen, beschreiben, umsortieren   | `collection_create`, `collection_rename`, `collection_set_description`, `collection_reorder` |
| Alle Sammlungen sehen, eine öffnen                         | `collection_list`, `collection_contents`                                                     |
| Sehen, was in einer Sammlung steckt, bevor Sie sie löschen | `collection_summary`                                                                         |
| Eine Sammlung löschen — wahlweise mit ihrem Inhalt         | `collection_delete`                                                                          |

## Die verschlossene Sammlung

Ab Werk **aus**. Wer verschließt, wird beim Start nach einem Kennwort gefragt
und bekommt zehn Wiederherstellungscodes zum Ausdrucken.

| Was Sie tun können                                      | Woran es hängt                  |
| ------------------------------------------------------- | ------------------------------- |
| Sehen, ob die Sammlung verschlossen ist                 | `collection_lock_state`         |
| Verschließen — mit Kennwort und Wiederherstellungscodes | `collection_lock`               |
| Aufschließen, mit Kennwort oder einem der Codes         | `collection_unlock`             |
| Dauerhaft wieder öffnen                                 | `collection_unlock_permanently` |

Warum die Codes kein Beiwerk sind, steht in
[Sicherheit.md](Sicherheit.md).

## Bilder und Dokumente

Dateien werden in die Sammlung **kopiert**, nicht verknüpft.

| Was Sie tun können                                  | Woran es hängt                     |
| --------------------------------------------------- | ---------------------------------- |
| Bild oder Dokument anhängen, entfernen              | `media_attach`, `media_remove`     |
| Ein Bild zum Hauptbild machen                       | `media_set_primary`                |
| Beschriften und umsortieren                         | `media_set_title`, `media_reorder` |
| Die Datei im Ordner zeigen                          | `media_path`                       |
| Alle Hauptbilder auf einmal holen — für den Katalog | `media_primary_images`             |

## Feldkataloge

**37 der 62 Felder** können einen gepflegten Katalog haben: ausgewählt statt
getippt, je Feld einzeln ein- und ausschaltbar.

| Was Sie tun können                                                                                              | Woran es hängt                                                       |
| --------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| Elf Felder ab Werk gefüllt vorfinden — ohne dass ein Katalog eingeschaltet wird oder ein eigener Eintrag weicht | `workspace`                                                          |
| Sehen, welche Felder einen Katalog haben können und welche geführt werden                                       | `catalog_fields`, `catalog_overview`                                 |
| Einen Katalog für ein Feld ein- oder ausschalten                                                                | `catalog_set_active`                                                 |
| Einträge anlegen, umbenennen, umsortieren, entfernen                                                            | `catalog_add`, `catalog_rename`, `catalog_reorder`, `catalog_delete` |
| Alle Einträge eines Feldes sehen                                                                                | `catalog_all_entries`                                                |
| Sehen, wie oft ein Eintrag benutzt wird — bevor Sie ihn löschen                                                 | `catalog_usage`                                                      |
| Einen Eintrag verbergen, ohne ihn zu löschen                                                                    | `catalog_set_hidden`                                                 |
| Einstellen, ob ein Katalog überall oder nur hier gilt                                                           | `catalog_setting`, `catalog_set_setting`, `catalog_clear_setting`    |
| Werte übernehmen, die schon in Ihren Datensätzen stehen                                                         | `catalog_existing_values`, `catalog_adopt`                           |
| Werte finden, die der Katalog nicht kennt, und sie zuordnen                                                     | `catalog_foreign_values`, `catalog_map_value`                        |
| Kataloge in eine Datei schreiben und wieder einlesen                                                            | `catalog_export`, `catalog_import_preview`, `catalog_import`         |

## Züge

| Was Sie tun können                                | Woran es hängt                                                          |
| ------------------------------------------------- | ----------------------------------------------------------------------- |
| Züge anlegen, umbenennen, beschreiben, löschen    | `train_create`, `train_rename`, `train_set_description`, `train_delete` |
| Alle Züge sehen, einen öffnen                     | `train_list`, `train_overview`, `train_items`                           |
| Fahrzeuge zuordnen, lösen, umsortieren            | `train_attach`, `train_detach`, `train_reorder`                         |
| An einem Modell sehen, in welchen Zügen es steckt | `trains_of_item`                                                        |

## Anlagen

Eine Anlage ist eine benannte Gruppe von Stücken mit einer Rolle darin: verbaut,
vorgesehen oder fehlt noch — mit einem Gleisplan dazu.

| Was Sie tun können                                                     | Woran es hängt                                    |
| ---------------------------------------------------------------------- | ------------------------------------------------- |
| Anlagen anlegen, ändern, entfernen                                     | `layout_create`, `layout_update`, `layout_delete` |
| Alle Anlagen sehen, eine öffnen                                        | `layout_list`, `layout_contents`                  |
| Stücke zuordnen und lösen — mit Rolle, Anzahl und Notiz                | `layout_add`, `layout_remove`                     |
| Anzahl und Notiz einer Zuordnung berichtigen                           | `layout_set_entry`                                |
| Den Gleisbestand nach Bauart sehen: wie viele Bögen, wie viele Weichen | `layout_parts`                                    |
| An einem Modell sehen, in welchen Anlagen es steckt                    | `layouts_of_item`                                 |

## Der Gleisplan

Wie man damit arbeitet, steht in [Gleisplan](Gleisplan.md).

| Was Sie tun können | Woran es hängt |
|---|---|
| Den Plan einer Anlage zeichnen und ansehen | `plan_view` |
| Aus fünf Gleissystemen wählen, mit den Maßen der Hersteller | `track_library` |
| Gleise der eigenen Sammlung verlegen | `plan_collection_tracks` |
| Gleise ansetzen, frei ablegen, austauschen, ändern | `plan_place`, `plan_exchange`, `plan_append`, `plan_update_shape` |
| Verschieben, drehen, spiegeln, verdoppeln, entfernen | `plan_shift`, `plan_move`, `plan_turn`, `plan_mirror`, `plan_duplicate`, `plan_delete`, `plan_remove` |
| Mit einer fertigen Figur beginnen: Kreis, Oval, Ausweichgleis, Abstellgleis, zweigleisig | `plan_template` |
| Eine Lücke mit Gleisen des Systems oder einem Flexgleis schließen | `plan_bridge`, `plan_close_preview`, `plan_close` |
| Höhen eintragen, auch über eine ganze Strecke mit gleichmäßiger Steigung | `plan_set_heights`, `plan_path`, `plan_chain` |
| Grundplatte, Bahnsteig, Gebäude, Tunnel, Straße, Fläche und Text einzeichnen | `plan_save_object` |
| Gleise beschriften | `plan_set_label` |
| Prüfen lassen: offene Enden, kleine Lücken, Stufen, steile Strecken, Überschneidungen, was über die Platte ragt | `plan_check` |
| Sehen, welche Teile der Plan braucht, was da ist, was fehlt und was es etwa kostet | `plan_parts`, `plan_stock`, `plan_set_stock` |
| Fehlendes auf die Suchliste setzen | `plan_wish` |
| Den Bestand der Anlage aus dem Plan fortschreiben — erst sehen, dann tun | `plan_adopt_preview`, `plan_adopt` |
| Jeden Schritt zurücknehmen, auch nach einem Neustart | `plan_undo`, `plan_redo`, `plan_history` |
| Den Plan leeren | `plan_clear` |
| Als Datei, Zeichnung oder Teileliste sichern, einen Plan einlesen | `plan_export`, `plan_export_svg`, `plan_export_csv`, `plan_import_preview`, `plan_import` |
| Gleise und offene Enden auslesen, ohne zu zeichnen | `plan_segments`, `plan_summary` |

**Das Gedächtnis reicht 50 Schritte je Anlage zurück** und überlebt das Beenden der
Anwendung.

## Werkstatt

| Was Sie tun können                               | Woran es hängt                                                |
| ------------------------------------------------ | ------------------------------------------------------------- |
| Ersatzteile führen: anlegen, ändern, entfernen   | `spare_part_add`, `spare_part_update`, `spare_part_remove`    |
| Den Bestand eines Ersatzteils sehen              | `spare_part_stock`                                            |
| Wartungen festhalten: anlegen, ändern, entfernen | `maintenance_add`, `maintenance_update`, `maintenance_remove` |
| Wartungsarten und Intervalle abrufen             | `maintenance_kinds`, `maintenance_intervals`                  |

## Import und Export

| Was Sie tun können                                           | Woran es hängt                    |
| ------------------------------------------------------------ | --------------------------------- |
| Sehen, was ein Import täte — mit Spaltenzuordnung zum Ändern | `import_preview`                  |
| CSV oder Excel einlesen — auch aus älteren Excel-Fassungen; was nicht in sein Feld passt, landet in den Bemerkungen | `import_run`                      |
| In CSV oder Excel schreiben, mit wählbaren Feldern           | `export_run`, `export_fields`     |
| Eine Datenbank der Altanwendung ansehen und übernehmen       | `legacy_inspect`, `legacy_import` |

## Sicherungen

Automatisch vor jeder Umstellung, jederzeit von Hand — und mit einem Weg
zurück.

| Was Sie tun können                                | Woran es hängt   |
| ------------------------------------------------- | ---------------- |
| Eine Sicherung anlegen, wahlweise mit Kennwort    | `backup_create`  |
| Alle Sicherungen sehen                            | `backup_list`    |
| Vor dem Zurückspielen sehen, was in der Datei ist | `backup_inspect` |
| Zurückspielen                                     | `backup_restore` |
| Eine Kopie woanders ablegen, etwa auf einem Stick | `backup_copy_to` |
| Eine Sicherung von dort oder von einem anderen Mac holen | `backup_bring_in` |

## Mehrere Menschen an einem Rechner

Ab Werk **ein** Profil, ohne Anmeldung. Wer mehrere anlegt, bekommt eine
Auswahl beim Start.

| Was Sie tun können                                        | Woran es hängt                                                     |
| --------------------------------------------------------- | ------------------------------------------------------------------ |
| Sehen, welche Profile es gibt und welches offen ist       | `profile_state`                                                    |
| Sehen, welches Profil gilt, ohne einen Dialog zu öffnen   | Die Statuszeile                                                    |
| Profile anlegen, umbenennen, entfernen                    | `profile_create`, `profile_rename`, `profile_remove`               |
| Ein Profil öffnen und wieder verlassen                    | `profile_open`, `profile_leave`                                    |
| Den Ordner eines Profils im Finder zeigen | `profile_folder`                                                   |
| Einen zweiten Faktor einrichten, einschalten, abschalten  | `profile_mfa_prepare`, `profile_mfa_enable`, `profile_mfa_disable` |
| Mit Kennwort und zweitem Faktor aufschließen              | `profile_unlock`                                                   |

Ein Wechsel fragt vorher nach, wenn im Fenster etwas Ungespeichertes steht.

Was ein Profil **nicht** trennt: Sprache, Schriftgröße, die Einführung beim
ersten Start und die Suche nach einer neuen Fassung. Sie gehören zum Rechner
und gelten für alle Profile zusammen; der Profildialog sagt es. Wo die Daten
eines Profils liegen, steht in
[Wo-Ihre-Daten-liegen.md](Wo-Ihre-Daten-liegen.md).

Was der zweite Faktor leistet und was nicht, steht in
[Sicherheit.md](Sicherheit.md).

## Die lokale Schnittstelle

Ab Werk **aus**. Eingeschaltet horcht sie auf `127.0.0.1` und nur dort, mit
einem Schlüssel und einem wählbaren Umfang. Sie spricht auch das
MCP-Protokoll, damit ein Sprachmodell auf demselben Rechner die Sammlung lesen
kann. Ausführlich in [Schnittstelle.md](Schnittstelle.md).

| Was Sie tun können                                         | Woran es hängt              |
| ---------------------------------------------------------- | --------------------------- |
| Sehen, ob sie läuft, mit welchem Umfang und an welchem Tor | `api_state`                 |
| Ein- und ausschalten                                       | `api_enable`, `api_disable` |
| Einen neuen Schlüssel erzeugen                             | `api_new_key`               |
| Zwischen „nur lesen" und „lesen und schreiben" wählen      | `api_set_scope`             |
| Das Tor ändern                                             | `api_set_port`              |
| Sehen, welche Befehle sie durchlässt                       | `api_commands`              |

## Einstellungen und das Fenster selbst

| Was Sie tun können | Woran es hängt |
|---|---|
| Felder umbenennen | `settings_labels`, `settings_set_label` |
| Sehen, welche Fassung läuft und was in ihr steckt | `app_info` |
| Ein Diagnosepaket für einen Supportfall schreiben | `export_diagnostics` |
| Den Arbeitsstand beim Start laden | `workspace`, `app_ready` |
| Ordentlich beenden, auch mitten in einer Eingabe | `app_quit` |

Dazu, ohne eigenen Befehl:

- **Deutsch oder Englisch**, umschaltbar ohne Neustart. Ihre eigenen Einträge bleiben,
  wie Sie sie geschrieben haben.
- **Vier Schriftgrößen**, hell oder dunkel.
- **Befehlspalette** (<kbd>⌘K</kbd>): jeder Befehl der Anwendung, ohne Maus.
- **Hilfe** (<kbd>⌘?</kbd>) zu der Ansicht, in der Sie gerade sind.
- **Vollständig ohne Maus** und mit VoiceOver, siehe [Barrierefreiheit](Barrierefreiheit.md).
