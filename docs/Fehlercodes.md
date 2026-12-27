# Fehlercodes

<!-- Erzeugt aus dem Fehlerkatalog in `crates/eisenbahn-core/src/error.rs`.
     Nicht von Hand bearbeiten — neu erzeugen mit `just errors`. -->

Jeder Fehler, den die Eisenbahnverwaltung anzeigt, nennt eine Kennung wie
`EBV-DB-0001`. Suchen Sie sie hier, um zu erfahren, was dahintersteckt.

Codes sind stabil: eine einmal vergebene Kennung wechselt nie ihre Bedeutung.

## Bereich `API`

### `EBV-API-0001`

**Die Schnittstelle hat diesen Aufruf abgewiesen.**

Bitte prüfen Sie, ob die Schnittstelle eingeschaltet ist und ob das Kennwort stimmt. Beides steht in den Einstellungen unter „Netz“.

<details><summary>English</summary>

**The interface refused this call.**

Please check that the interface is switched on and that the password is correct. Both are in the settings under “Network”.

</details>

<sub>Im Systemlog: `api_unauthorised`</sub>

### `EBV-API-0002`

**Dieser Vorgang lässt sich nicht über die Schnittstelle auslösen.**

Bitte lösen Sie diesen Vorgang in der Eisenbahnverwaltung selbst aus. Was sich nicht rückgängig machen lässt — eine Sicherung zurückspielen, endgültig löschen, Profile verwalten —, bleibt dem Fenster vorbehalten.

<details><summary>English</summary>

**This operation cannot be triggered over the interface.**

Please carry out this operation in Eisenbahnverwaltung itself. What cannot be undone — restoring a backup, deleting for good, managing profiles — stays with the window.

</details>

<sub>Im Systemlog: `api_not_over_the_wire`</sub>

### `EBV-API-0003`

**Die Schnittstelle darf derzeit nur lesen.**

Wenn eine andere Anwendung schreiben soll, stellen Sie das in den Einstellungen unter „Netz“ um.

<details><summary>English</summary>

**The interface may currently only read.**

If another application should write, change that in the settings under “Network”.

</details>

<sub>Im Systemlog: `api_read_only`</sub>

### `EBV-API-0004`

**Diesen Aufruf kennt die Schnittstelle nicht.**

Bitte sehen Sie in der Liste der verfügbaren Aufrufe nach — die Anwendung nennt sie unter „Netz“.

<details><summary>English</summary>

**The interface does not know this call.**

Please check the list of available calls — the application shows it under “Network”.

</details>

<sub>Im Systemlog: `api_unknown_command`</sub>

### `EBV-API-0005`

**Die Schnittstelle konnte nicht starten: der Anschluss ist belegt.**

Ein anderes Programm hört bereits an diesem Anschluss. Wählen Sie in den Einstellungen unter „Netz“ einen anderen — oder beenden Sie das andere Programm.

<details><summary>English</summary>

**The interface could not start: the port is in use.**

Another program is already listening on this port. Choose a different one in the settings under “Network” — or quit the other program.

</details>

<sub>Im Systemlog: `api_port_busy`</sub>

## Bereich `APP`

### `EBV-APP-0001`

**Die Eisenbahnverwaltung konnte nicht gestartet werden.**

Bitte starten Sie Ihren Rechner neu und öffnen Sie die Anwendung erneut. Bleibt der Fehler, hilft eine Neuinstallation.

<details><summary>English</summary>

**Eisenbahnverwaltung could not be started.**

Please restart your computer and open the application again. If it still fails, reinstall it — your collection is not affected.

</details>

<sub>Im Systemlog: `app_start_failed`</sub>

### `EBV-APP-0002`

**Die Aktion konnte nicht ausgeführt werden.**

Bitte versuchen Sie es erneut. Bleibt es dabei, exportieren Sie über das Menü „Hilfe“ die Diagnose und schicken Sie sie mit.

<details><summary>English</summary>

**The action could not be carried out.**

Please try again. If it keeps happening, export the diagnostics from the help menu and send them along.

</details>

<sub>Im Systemlog: `app_unexpected`</sub>

### `EBV-APP-0003`

**Das Druckfenster ließ sich nicht öffnen.**

Bitte versuchen Sie es erneut. Bleibt es dabei, exportieren Sie den angezeigten Datensatz und drucken Sie ihn aus einem anderen Programm.

<details><summary>English</summary>

**The print dialog could not be opened.**

Please try again. If it keeps happening, export the record you are looking at and print it from another application.

</details>

<sub>Im Systemlog: `print_unavailable`</sub>

### `EBV-APP-0004`

**Die Eisenbahnverwaltung läuft bereits.**

Bitte wechseln Sie zum geöffneten Fenster. Ist keines zu sehen, warten Sie einen Moment und öffnen Sie die Anwendung noch einmal.

<details><summary>English</summary>

**Eisenbahnverwaltung is already running.**

Please switch to the open window. If there is none, wait a moment and open the application again.

</details>

<sub>Im Systemlog: `app_already_running`</sub>

## Bereich `BACK`

### `EBV-BACK-0001`

**Diese Datei enthält keine Sammlung.**

Bitte wählen Sie eine Sicherungsdatei aus, die von der Eisenbahnverwaltung erstellt wurde.

<details><summary>English</summary>

**This file does not contain a collection.**

Please choose a backup file created by Eisenbahnverwaltung. Its name starts with sicherung- and ends in .zip.

</details>

<sub>Im Systemlog: `backup_without_database`</sub>

### `EBV-BACK-0002`

**Die Sicherungsdatei ist beschädigt oder unvollständig.**

Bitte versuchen Sie eine andere Sicherung. Falls Sie die Datei kopiert haben, wiederholen Sie den Kopiervorgang.

<details><summary>English</summary>

**The backup file is damaged or incomplete.**

Please try a different backup. If you copied the file, copy it again — it may have been cut short.

</details>

<sub>Im Systemlog: `backup_unreadable`</sub>

### `EBV-BACK-0003`

**Die Sicherung ist unerwartet groß und wurde nicht eingespielt.**

Bitte prüfen Sie, ob die Datei wirklich aus der Eisenbahnverwaltung stammt, und wählen Sie andernfalls eine andere Sicherung.

<details><summary>English</summary>

**The backup is unexpectedly large and was not restored.**

Please check that the file really comes from Eisenbahnverwaltung before trying again.

</details>

<sub>Im Systemlog: `backup_too_large`</sub>

### `EBV-BACK-0004`

**Diese Datei sieht nicht nach einer Sammlung der bisherigen Eisenbahnverwaltung aus.**

Bitte wählen Sie die Datei „eisenbahnverwaltung.db“ aus dem Datenordner der bisherigen Version.

<details><summary>English</summary>

**This file does not look like a collection from the previous Eisenbahnverwaltung.**

Please choose the file eisenbahnverwaltung.db from the data folder of the old application.

</details>

<sub>Im Systemlog: `legacy_import_unknown`</sub>

### `EBV-BACK-0005`

**Die Kopie ließ sich nicht ablegen.**

Bitte prüfen Sie, ob der Ort noch da ist und beschreibbar — bei einem Stick, ob er steckt. Ihre Sicherung im eigenen Ordner ist unverändert geblieben.

<details><summary>English</summary>

**The copy could not be written.**

Please check that the location still exists and can be written to — with a memory stick, that it is plugged in. Your backup in the application's own folder is untouched.

</details>

<sub>Im Systemlog: `backup_copy_failed`</sub>

### `EBV-BACK-0006`

**Das Zurückspielen ist fehlgeschlagen, und die Sammlung ließ sich nicht wieder öffnen.**

Bitte beenden Sie die Eisenbahnverwaltung und starten Sie sie neu. Ihre Daten sind nicht verloren — es liegt eine Sicherung von unmittelbar vor diesem Versuch im Sicherungsordner.

<details><summary>English</summary>

**Restoring failed, and the collection could not be reopened.**

Please quit Eisenbahnverwaltung and start it again. Your data is not lost — a backup from just before this attempt is in the backup folder.

</details>

<sub>Im Systemlog: `backup_restart_needed`</sub>

### `EBV-BACK-0007`

**Diese Sicherung ließ sich mit dem angegebenen Kennwort nicht öffnen.**

Bitte prüfen Sie das Kennwort — es unterscheidet Groß- und Kleinschreibung. Kommt die Meldung auch bei richtiger Eingabe, ist die Datei beschädigt; nehmen Sie dann eine andere Sicherung.

<details><summary>English</summary>

**This backup could not be opened with the password you entered.**

Please check the password — it is case-sensitive. If the message persists with the correct password, the file is damaged; use a different backup.

</details>

<sub>Im Systemlog: `backup_password_wrong`</sub>

### `EBV-BACK-0008`

**Ohne Kennwort lässt sich keine verschlüsselte Sicherung anlegen.**

Bitte geben Sie ein Kennwort ein — am besten einen ganzen Satz, den Sie sich merken können. Oder legen Sie eine gewöhnliche Sicherung ohne Kennwort an.

<details><summary>English</summary>

**An encrypted backup cannot be created without a password.**

Please enter a password — a whole sentence you can remember works best. Or create an ordinary backup without one.

</details>

<sub>Im Systemlog: `backup_password_empty`</sub>

### `EBV-BACK-0009`

**Diese Sicherung ist mit einem Schloss versehen, zu dem hier der Schlüssel fehlt. Es wurde nichts verändert.**

Sicherungen bis Fassung 1.5.2 enthalten den Schlüssel nicht. Spielen Sie sie auf dem Rechner zurück, auf dem sie entstanden ist, solange die Sammlung dort noch dasselbe Kennwort hat — oder nehmen Sie eine andere Sicherung.

<details><summary>English</summary>

**This backup carries a lock whose key is missing here. Nothing was changed.**

Backups up to version 1.5.2 do not contain the key. Restore it on the computer it was made on, as long as the collection there still has the same password — or use a different backup.

</details>

<sub>Im Systemlog: `backup_keys_missing`</sub>

### `EBV-BACK-0010`

**Neben dieser Datei liegen Einträge, die noch nicht in ihr stehen. Es wurde nichts verändert.**

Bitte öffnen Sie auf dem Mac, von dem die Datei stammt, die Eisenbahnverwaltung, legen Sie dort eine Sicherung an und nehmen Sie diese. So geht kein Eintrag verloren.

<details><summary>English</summary>

**Beside this file there are entries that are not in it yet. Nothing was changed.**

Please open Eisenbahnverwaltung on the Mac the file comes from, create a backup there and use that one. That way no entry is lost.

</details>

<sub>Im Systemlog: `backup_not_finished`</sub>

## Bereich `CAT`

### `EBV-CAT-0001`

**Für dieses Feld lässt sich kein Katalog anlegen.**

Legen Sie einen Katalog dort an, wo dieselben Werte wiederkehren — Hersteller, Zustand, Lagerort. Für Nummern, Beträge und Beschreibungen ist ein freies Feld richtig.

<details><summary>English</summary>

**This field cannot have a catalogue.**

Catalogues suit fields with recurring values — manufacturer, condition, storage location. Numbers, amounts and descriptions belong in a free field.

</details>

<sub>Im Systemlog: `catalog_field_not_allowed`</sub>

### `EBV-CAT-0002`

**Dieser Wert steht bereits in der Liste.**

Zwei Schreibweisen desselben Werts wären genau das, was ein Katalog verhindern soll. Wenn Sie die Schreibweise ändern wollen, benennen Sie den vorhandenen Eintrag um.

<details><summary>English</summary>

**This value is already in the list.**

Two spellings of one value are what a catalogue is there to prevent. To change the spelling, rename the entry you already have.

</details>

<sub>Im Systemlog: `catalog_entry_duplicate`</sub>

### `EBV-CAT-0003`

**Dieser Eintrag wird noch verwendet.**

Bitte wählen Sie einen Ersatzwert — die betroffenen Datensätze bekommen ihn dann. Oder deaktivieren Sie den Eintrag: er verschwindet aus der Auswahl und bleibt in den Datensätzen stehen.

<details><summary>English</summary>

**This entry is still in use.**

Please choose a replacement — the records will get it. Or deactivate the entry instead: it disappears from the list and stays in the records.

</details>

<sub>Im Systemlog: `catalog_entry_in_use`</sub>

### `EBV-CAT-0004`

**Ein leerer Eintrag lässt sich nicht speichern.**

Bitte geben Sie den Text ein, der später zur Auswahl stehen soll.

<details><summary>English</summary>

**An empty entry cannot be saved.**

Please enter the text that should appear in the list later.

</details>

<sub>Im Systemlog: `catalog_entry_empty`</sub>

### `EBV-CAT-0005`

**Der Katalogeintrag wurde nicht gefunden.**

Er wurde vermutlich zwischenzeitlich entfernt. Bitte schließen Sie die Katalogpflege und öffnen Sie sie erneut.

<details><summary>English</summary>

**The catalogue entry was not found.**

It was probably removed in the meantime. Please close the catalogue screen and open it again.

</details>

<sub>Im Systemlog: `catalog_entry_not_found`</sub>

### `EBV-CAT-0006`

**Dieser Eintrag gehört zur Grundausstattung und lässt sich nicht löschen.**

Sie können ihn deaktivieren: dann steht er nicht mehr zur Auswahl, und Datensätze, die ihn tragen, bleiben unverändert.

<details><summary>English</summary>

**This entry is part of the built-in list and cannot be deleted.**

You can deactivate it instead: it stops being offered, and records that carry it stay as they are.

</details>

<sub>Im Systemlog: `catalog_entry_shipped`</sub>

### `EBV-CAT-0007`

**Nur ein sammlungsübergreifender Eintrag lässt sich in einer Sammlung ausblenden.**

Dieser Eintrag gehört ohnehin nur zu dieser Sammlung. Löschen Sie ihn hier, oder deaktivieren Sie ihn.

<details><summary>English</summary>

**Only an entry that applies everywhere can be hidden in one collection.**

This entry belongs to this collection only. Delete it here, or deactivate it.

</details>

<sub>Im Systemlog: `catalog_hide_not_global`</sub>

### `EBV-CAT-0008`

**Dieser Ersatzwert steht nicht im Katalog.**

Bitte wählen Sie einen Wert, den der Katalog führt. Sonst stünde in Ihren Datensätzen ein Wert, den das Feld gar nicht anbietet — und genau das soll ein Katalog verhindern.

<details><summary>English</summary>

**That replacement is not in the catalogue.**

Please choose a value the catalogue holds. Otherwise your records would carry a value the field does not offer — which is what a catalogue is there to prevent.

</details>

<sub>Im Systemlog: `catalog_replacement_unknown`</sub>

## Bereich `COLL`

### `EBV-COLL-0001`

**Die Sammlung wurde nicht gefunden.**

Sie wurde vermutlich zwischenzeitlich gelöscht. Bitte wählen Sie eine andere Sammlung aus der Liste.

<details><summary>English</summary>

**The collection was not found.**

It was probably deleted in the meantime. Please choose a different collection.

</details>

<sub>Im Systemlog: `collection_not_found`</sub>

### `EBV-COLL-0002`

**Die Sammlung braucht einen Namen.**

Bitte geben Sie einen Namen ein, unter dem Sie diese Sammlung wiederfinden.

<details><summary>English</summary>

**The collection needs a name.**

Please enter a name you will recognise this collection by.

</details>

<sub>Im Systemlog: `collection_name_empty`</sub>

### `EBV-COLL-0003`

**Es gibt bereits eine Sammlung mit diesem Namen.**

Bitte wählen Sie einen anderen Namen, damit Sie die beiden auseinanderhalten können.

<details><summary>English</summary>

**A collection with this name already exists.**

Please choose a different name so you can tell the two apart.

</details>

<sub>Im Systemlog: `collection_name_taken`</sub>

### `EBV-COLL-0004`

**Die Sammlung enthält noch Datensätze und wurde nicht gelöscht.**

Bitte verschieben Sie die Datensätze in eine andere Sammlung, oder bestätigen Sie das Löschen samt Inhalt ausdrücklich.

<details><summary>English</summary>

**The collection still contains records and was not deleted.**

Please move the records to another collection, or confirm explicitly that the contents should go with it.

</details>

<sub>Im Systemlog: `collection_not_empty`</sub>

### `EBV-COLL-0005`

**Die letzte Sammlung kann nicht gelöscht werden.**

Bitte legen Sie zuerst eine weitere Sammlung an, wenn Sie diese nicht mehr brauchen.

<details><summary>English</summary>

**The last collection cannot be deleted.**

Please create another collection first if you no longer need this one.

</details>

<sub>Im Systemlog: `collection_last_one`</sub>

## Bereich `DB`

### `EBV-DB-0001`

**Auf Ihre Sammlung kann gerade nicht zugegriffen werden.**

Bitte schließen Sie andere Programme, die auf die Sammlung zugreifen, und versuchen Sie es erneut.

<details><summary>English</summary>

**Your collection cannot be reached right now.**

Please close other programs that access the collection and try again.

</details>

<sub>Im Systemlog: `database_unreachable`</sub>

### `EBV-DB-0002`

**Ihre Sammlung konnte nicht auf die neue Version gebracht werden.**

Vor der Umstellung wurde eine Sicherung angelegt — spielen Sie sie über „Sicherungen …“ zurück, wenn die Sammlung jetzt unvollständig wirkt. Was zu tun ist, steht in „Wenn etwas klemmt“ in der Dokumentation, nach Fehlerkennung geordnet.

<details><summary>English</summary>

**Your collection could not be upgraded to the new version.**

A backup was made before the upgrade — restore it from “Backups …” if the collection now looks incomplete. What to do is listed by error code in the troubleshooting page of the documentation.

</details>

<sub>Im Systemlog: `database_migration_failed`</sub>

### `EBV-DB-0003`

**Die Datei Ihrer Sammlung ist beschädigt.**

Bitte stellen Sie über „Sicherung wiederherstellen“ die letzte funktionierende Sicherung wieder her.

<details><summary>English</summary>

**The file holding your collection is damaged.**

Please restore the last working backup via Restore backup.

</details>

<sub>Im Systemlog: `database_corrupt`</sub>

### `EBV-DB-0004`

**Im Datenordner liegt bereits eine andere Datei mit diesem Namen.**

Bitte verschieben Sie „eisenbahnverwaltung.db“ aus dem Datenordner an einen anderen Ort — löschen Sie sie nicht, womöglich steht Ihre Sammlung darin. Starten Sie die Anwendung danach erneut und wählen Sie „Alte Sammlung übernehmen …“ im Menü; damit lesen Sie die Datei ein, ohne sie anzutasten. Wo der Ordner liegt, steht im README unter „Wo Ihre Daten liegen“.

<details><summary>English</summary>

**A different file of that name is already in the data folder.**

Please move eisenbahnverwaltung.db out of the data folder — do not delete it, your collection may be inside. Start the application again and choose “Take over an old collection …” from the menu; that reads the file without touching it. Where the folder is, is described in the documentation.

</details>

<sub>Im Systemlog: `database_not_ours`</sub>

### `EBV-DB-0005`

**Ihre Sammlung ist verschlossen und ließ sich mit dieser Eingabe nicht öffnen.**

Bitte prüfen Sie das Kennwort — es unterscheidet Groß- und Kleinschreibung. Wenn Sie es nicht mehr wissen, nehmen Sie einen Ihrer ausgedruckten Wiederherstellungscodes.

<details><summary>English</summary>

**Your collection is locked and could not be opened with this input.**

Please check the password — it is case-sensitive. If you no longer know it, use one of your printed recovery codes.

</details>

<sub>Im Systemlog: `database_locked`</sub>

### `EBV-DB-0007`

**Diese Sammlung stammt aus einer neueren Fassung der Eisenbahnverwaltung.**

Bitte installieren Sie die neuere Fassung der Eisenbahnverwaltung; damit öffnet sich Ihre Sammlung wieder wie gewohnt. Angetastet wurde sie nicht. Wollen Sie bei dieser Fassung bleiben, spielen Sie über „Sicherungen …“ die Sicherung zurück, die vor der Aktualisierung angelegt wurde — sie trägt in der Liste den Vermerk „vor einer Aktualisierung“ und ist der Stand von damals.

<details><summary>English</summary>

**This collection comes from a newer version of Eisenbahnverwaltung.**

Please install the newer version of Eisenbahnverwaltung; your collection will then open as before. It has not been touched. If you want to stay with this version, restore the backup taken before the upgrade from “Backups …” — it is listed as taken before an upgrade and holds the state from back then.

</details>

<sub>Im Systemlog: `database_from_the_future`</sub>

### `EBV-DB-0008`

**Auf dem Datenträger ist kein Platz mehr für Ihre Sammlung.**

Bitte schaffen Sie Platz auf dem Datenträger — leeren Sie den Papierkorb, oder verschieben Sie große Dateien woandershin — und versuchen Sie es dann erneut. Ihr bisheriger Stand ist unverändert; nur der letzte Schritt wurde nicht gespeichert. Wo Ihre Sammlung liegt, steht in der Anleitung unter „Wo Ihre Daten liegen“.

<details><summary>English</summary>

**There is no space left on the disk for your collection.**

Please free up space on the disk — empty the wastebasket, or move large files elsewhere — and try again. Your existing data is unchanged; only the last step was not saved. The documentation shows where your collection is stored.

</details>

<sub>Im Systemlog: `database_disk_full`</sub>

## Bereich `IMP`

### `EBV-IMP-0001`

**Diese Datei kann nicht eingelesen werden.**

Bitte wählen Sie eine CSV- oder Excel-Datei (.csv oder .xlsx) aus.

<details><summary>English</summary>

**This file cannot be read.**

Please choose a CSV or Excel file (.csv or .xlsx).

</details>

<sub>Im Systemlog: `import_format_unknown`</sub>

### `EBV-IMP-0002`

**Die Datei ließ sich nicht als Tabelle lesen.**

Bitte prüfen Sie, ob die Datei vollständig ist und sich in Excel öffnen lässt. Speichern Sie sie gegebenenfalls neu.

<details><summary>English</summary>

**The file could not be read as a table.**

Please check that the file is complete and that it opens in Excel.

</details>

<sub>Im Systemlog: `import_file_unreadable`</sub>

### `EBV-IMP-0003`

**Die Zuordnung verweist auf ein unbekanntes Feld.**

Bitte wählen Sie für jede Spalte eines der angebotenen Felder aus.

<details><summary>English</summary>

**The mapping refers to a field that does not exist.**

Please pick one of the offered fields for every column.

</details>

<sub>Im Systemlog: `import_field_unknown`</sub>

### `EBV-IMP-0004`

**Ohne eine Spalte für die Bezeichnung lässt sich nichts einlesen.**

Bitte ordnen Sie eine Spalte dem Feld „Bezeichnung“ zu. Ohne sie hätten die Datensätze keinen Namen.

<details><summary>English</summary>

**Without a column for the name, nothing can be imported.**

Please map a column to the name field. Without it the records would have no name.

</details>

<sub>Im Systemlog: `import_name_unmapped`</sub>

## Bereich `IO`

### `EBV-IO-0001`

**Die Datei konnte nicht gelesen werden.**

Bitte prüfen Sie, ob die Datei noch am gewählten Ort liegt und ob Sie darauf zugreifen dürfen.

<details><summary>English</summary>

**The file could not be read.**

Please check that the file is still where you chose it and that you are allowed to open it.

</details>

<sub>Im Systemlog: `file_not_readable`</sub>

### `EBV-IO-0002`

**Die Datei konnte nicht gespeichert werden.**

Bitte prüfen Sie, ob auf Ihrer Festplatte noch Platz frei ist und ob Sie in den gewählten Ordner schreiben dürfen.

<details><summary>English</summary>

**The file could not be saved.**

Please check that there is still space on your disk and that you are allowed to write to that folder.

</details>

<sub>Im Systemlog: `file_not_writable`</sub>

### `EBV-IO-0003`

**Die Datei liegt außerhalb des Datenordners und wurde nicht übernommen.**

Bitte wählen Sie eine Datei aus Ihrem eigenen Ordner aus. Stammt sie aus einer Sicherung, verwenden Sie „Sicherung wiederherstellen“.

<details><summary>English</summary>

**The file lies outside the data folder and was not taken over.**

Please choose a file from your own folder. If it comes from elsewhere, copy it there first.

</details>

<sub>Im Systemlog: `path_outside_data_directory`</sub>

### `EBV-IO-0004`

**Diese Datei ist zu groß zum Einlesen.**

Teilen Sie die Tabelle in mehrere Dateien auf, oder entfernen Sie Spalten, die Sie nicht brauchen. Die Grenze liegt bei 256 MB.

<details><summary>English</summary>

**This file is too large to import.**

Split the table into several files, or remove columns you do not need. The limit is 256 MB.

</details>

<sub>Im Systemlog: `import_file_too_large`</sub>

### `EBV-IO-0005`

**Diese Datei enthält keine lesbare Tabelle.**

Bitte wählen Sie eine CSV- oder Excel-Datei. Stammt die Tabelle aus Numbers oder einem anderen Programm, speichern Sie sie dort zuerst über „Exportieren“ als CSV oder Excel.

<details><summary>English</summary>

**This file does not contain a readable table.**

Please choose a CSV or Excel file. If the table comes from Numbers or another application, first use “Export” there to save it as CSV or Excel.

</details>

<sub>Im Systemlog: `import_not_text`</sub>

### `EBV-IO-0006`

**Zwei Spalten sollen in dasselbe Feld.**

Bitte ordnen Sie jedem Feld höchstens eine Spalte zu. Sonst entscheidet die Reihenfolge der Spalten darüber, welcher Wert übrig bleibt.

<details><summary>English</summary>

**Two columns are mapped to the same field.**

Please map at most one column to each field. Otherwise the order of the columns decides which value survives.

</details>

<sub>Im Systemlog: `import_field_twice`</sub>

## Bereich `ITEM`

### `EBV-ITEM-0001`

**Der Datensatz wurde nicht gefunden.**

Er wurde vermutlich zwischenzeitlich gelöscht. Bitte wählen Sie einen anderen Datensatz aus der Trefferliste.

<details><summary>English</summary>

**The record was not found.**

It was probably deleted in the meantime. Please choose a different record.

</details>

<sub>Im Systemlog: `item_not_found`</sub>

### `EBV-ITEM-0002`

**Der Datensatz braucht eine Bezeichnung.**

Bitte tragen Sie ein, um welches Modell es sich handelt — zum Beispiel „BR 01 Dampflok“.

<details><summary>English</summary>

**The record needs a name.**

Please enter which model this is — for example BR 01 1102.

</details>

<sub>Im Systemlog: `item_name_empty`</sub>

### `EBV-ITEM-0003`

**Der gewählte Bereich ist nicht bekannt.**

Bitte wählen Sie „Sammlung“, „Suchliste“ oder „Verkäufe“.

<details><summary>English</summary>

**The chosen area is not known.**

Please choose collection, wanted list or sales.

</details>

<sub>Im Systemlog: `item_area_unknown`</sub>

### `EBV-ITEM-0004`

**Der eingegebene Wert ist keine gültige Zahl.**

Bitte geben Sie eine Zahl ein, zum Beispiel 249,90 für einen Preis oder 1938 für ein Baujahr.

<details><summary>English</summary>

**The value entered is not a valid number.**

Please enter a number, for example 249.90 for a price or 1998 for a year.

</details>

<sub>Im Systemlog: `item_number_invalid`</sub>

### `EBV-ITEM-0005`

**Dieser Datensatz liegt nicht im Papierkorb.**

Er ist bereits in Ihrer Sammlung vorhanden und muss nicht wiederhergestellt werden.

<details><summary>English</summary>

**This record is not in the trash.**

It is already in your collection and does not need restoring.

</details>

<sub>Im Systemlog: `item_not_in_trash`</sub>

### `EBV-ITEM-0006`

**Einer der Werte kann so nicht stimmen.**

Preise, Maße und Gewichte können nicht negativ sein, und ein Baujahr liegt zwischen 1800 und heute. Bitte prüfen Sie das im Fehlertext genannte Feld.

<details><summary>English</summary>

**One of the values cannot be right.**

Prices, dimensions and weights cannot be negative, and a year of construction lies between 1800 and today. Please check the field named in the message.

</details>

<sub>Im Systemlog: `item_value_out_of_range`</sub>

## Bereich `LAYOUT`

### `EBV-LAYOUT-0001`

**Diese Anlage gibt es nicht mehr.**

Sie wurde vermutlich zwischenzeitlich entfernt. Bitte wählen Sie eine andere aus der Liste der Anlagen.

<details><summary>English</summary>

**This layout no longer exists.**

It was probably removed in the meantime. Please choose a different one from the list of layouts.

</details>

<sub>Im Systemlog: `layout_not_found`</sub>

### `EBV-LAYOUT-0002`

**Die Anlage braucht einen Namen.**

Bitte geben Sie einen Namen ein, unter dem Sie diese Anlage wiederfinden — zum Beispiel „Kellerbahn“.

<details><summary>English</summary>

**The layout needs a name.**

Please enter a name you will recognise this layout by.

</details>

<sub>Im Systemlog: `layout_name_empty`</sub>

### `EBV-LAYOUT-0003`

**Der Datensatz gehört zu einer anderen Sammlung.**

Eine Anlage kann nur Stücke aus ihrer eigenen Sammlung führen. Bitte verschieben Sie den Datensatz zuerst in diese Sammlung.

<details><summary>English</summary>

**The record belongs to a different collection.**

A layout can only hold pieces from its own collection. Please move the record first.

</details>

<sub>Im Systemlog: `layout_item_foreign_collection`</sub>

### `EBV-LAYOUT-0004`

**Die Anzahl muss mindestens eins sein.**

Bitte geben Sie an, wie viele Stücke dieser Art zu der Anlage gehören. Wollen Sie die Zuordnung loswerden, lösen Sie sie stattdessen.

<details><summary>English</summary>

**The quantity must be at least one.**

Please state how many pieces of this kind belong to the layout. To get rid of the assignment, detach it instead.

</details>

<sub>Im Systemlog: `layout_quantity_invalid`</sub>

### `EBV-LAYOUT-0005`

**Diese Zuordnung gibt es in der Anlage nicht.**

Die Anzeige ist vermutlich nicht mehr aktuell. Bitte öffnen Sie die Anlage erneut und versuchen Sie es noch einmal.

<details><summary>English</summary>

**This assignment does not exist in the layout.**

The display is probably out of date. Please open the layout again and try once more.

</details>

<sub>Im Systemlog: `layout_entry_not_found`</sub>

## Bereich `MAINT`

### `EBV-MAINT-0001`

**Das Ersatzteil braucht eine Bezeichnung.**

Bitte tragen Sie ein, um welches Teil es sich handelt — zum Beispiel „Haftreifen“ oder „Kupplung“.

<details><summary>English</summary>

**The spare part needs a name.**

Please enter which part this is — for example traction tyres.

</details>

<sub>Im Systemlog: `spare_part_name_empty`</sub>

### `EBV-MAINT-0002`

**Das Ersatzteil wurde nicht gefunden.**

Es gehört nicht zu diesem Datensatz oder wurde zwischenzeitlich entfernt. Bitte wählen Sie ein Ersatzteil aus der Liste aus.

<details><summary>English</summary>

**The spare part was not found.**

It does not belong to this record, or it was removed in the meantime.

</details>

<sub>Im Systemlog: `spare_part_not_found`</sub>

### `EBV-MAINT-0003`

**Die Menge muss mindestens 1 betragen.**

Bitte geben Sie an, wie viele Stück Sie besitzen. Haben Sie keines mehr, entfernen Sie den Eintrag ganz.

<details><summary>English</summary>

**The quantity must be at least 1.**

Please state how many you own. If you have none left, remove the entry instead.

</details>

<sub>Im Systemlog: `spare_part_quantity_invalid`</sub>

### `EBV-MAINT-0004`

**Die Art des Eintrags fehlt.**

Bitte wählen Sie „Wartung“, „Umbau“, „Reparatur“ oder „Reinigung“ — oder schreiben Sie Ihre eigene Bezeichnung hinein.

<details><summary>English</summary>

**The kind of entry is missing.**

Please choose maintenance, conversion, repair or cleaning — or enter your own.

</details>

<sub>Im Systemlog: `maintenance_event_type_empty`</sub>

### `EBV-MAINT-0005`

**Der Eintrag braucht eine Überschrift.**

Bitte tragen Sie kurz ein, was Sie gemacht haben — zum Beispiel „Getriebe gefettet“.

<details><summary>English</summary>

**The entry needs a heading.**

Please note briefly what you did — for example greased the gearbox.

</details>

<sub>Im Systemlog: `maintenance_title_empty`</sub>

### `EBV-MAINT-0006`

**Der Wartungseintrag wurde nicht gefunden.**

Er gehört nicht zu diesem Datensatz oder wurde zwischenzeitlich entfernt. Bitte wählen Sie einen Eintrag aus der Liste aus.

<details><summary>English</summary>

**The maintenance entry was not found.**

It does not belong to this record, or it was removed in the meantime.

</details>

<sub>Im Systemlog: `maintenance_event_not_found`</sub>

### `EBV-MAINT-0007`

**Die Kosten dürfen nicht negativ sein.**

Bitte geben Sie den Betrag ohne Minuszeichen ein, zum Beispiel 12,50 für zwölf Euro fünfzig.

<details><summary>English</summary>

**The cost must not be negative.**

Please enter the amount without a minus sign, for example 12.50.

</details>

<sub>Im Systemlog: `maintenance_cost_invalid`</sub>

### `EBV-MAINT-0008`

**Die Betriebsstunden dürfen nicht negativ sein.**

Bitte tragen Sie die Stunden ohne Minuszeichen ein — den Stand, den das Modell bei dieser Wartung hatte.

<details><summary>English</summary>

**The operating hours must not be negative.**

Please enter the hours without a minus sign — the reading the model had at this service.

</details>

<sub>Im Systemlog: `maintenance_hours_invalid`</sub>

## Bereich `MEDIA`

### `EBV-MEDIA-0001`

**Diese Datei kann nicht übernommen werden.**

Bitte wählen Sie ein Bild (JPEG, PNG, GIF, WebP, HEIC) oder ein Dokument (PDF, Text, Word, Excel) aus.

<details><summary>English</summary>

**This file cannot be attached.**

Please choose an image (JPEG, PNG, GIF, WebP, HEIC) or a PDF document.

</details>

<sub>Im Systemlog: `media_type_unsupported`</sub>

### `EBV-MEDIA-0002`

**Die Datei ist zu groß und wurde nicht übernommen.**

Bitte verkleinern Sie das Bild oder wählen Sie eine kleinere Datei. Erlaubt sind bis zu 50 MB.

<details><summary>English</summary>

**The file is too large and was not attached.**

Please shrink the image or choose a smaller file.

</details>

<sub>Im Systemlog: `media_too_large`</sub>

### `EBV-MEDIA-0003`

**Die hinterlegte Datei ist nicht mehr auffindbar.**

Bitte hängen Sie die Datei erneut an. Falls Sie eine Sicherung haben, stellen Sie diese wieder her.

<details><summary>English</summary>

**The stored file can no longer be found.**

Please attach the file again. If you have a backup, you can restore it from there.

</details>

<sub>Im Systemlog: `media_file_missing`</sub>

### `EBV-MEDIA-0004`

**Der Anhang wurde nicht gefunden.**

Er wurde vermutlich zwischenzeitlich entfernt. Bitte laden Sie den Datensatz neu.

<details><summary>English</summary>

**The attachment was not found.**

It was probably removed in the meantime. Please reload the record.

</details>

<sub>Im Systemlog: `media_not_found`</sub>

## Bereich `MFA`

### `EBV-MFA-0001`

**Dieser Code stimmt nicht.**

Bitte sehen Sie in Ihrer Authenticator-App nach dem aktuellen Code. Er wechselt alle dreißig Sekunden.

<details><summary>English</summary>

**This code is not correct.**

Please check your authenticator app for the current code. It changes every thirty seconds.

</details>

<sub>Im Systemlog: `mfa_code_wrong`</sub>

### `EBV-MFA-0002`

**Es gab zu viele Fehlversuche hintereinander.**

Bitte warten Sie einen Augenblick und versuchen Sie es dann erneut, oder verwenden Sie einen Ihrer Wiederherstellungscodes.

<details><summary>English</summary>

**There were too many failed attempts in a row.**

Please wait a moment and try again, or use one of your recovery codes.

</details>

<sub>Im Systemlog: `mfa_too_many_tries`</sub>

### `EBV-MFA-0003`

**Für dieses Profil gibt es bereits einen zweiten Faktor.**

Bitte schalten Sie den alten zuerst aus — dafür brauchen Sie einen Code aus Ihrer bisherigen Authenticator-App.

<details><summary>English</summary>

**This profile already has a second factor.**

Please switch off the existing one first — for that you need a code from your current authenticator app.

</details>

<sub>Im Systemlog: `mfa_already_on`</sub>

## Bereich `PLAN`

### `EBV-PLAN-0001`

**Dieses Gleisstück gibt es im Plan nicht mehr.**

Die Zeichnung ist vermutlich nicht mehr aktuell. Bitte öffnen Sie die Anlage erneut und versuchen Sie es noch einmal.

<details><summary>English</summary>

**This track piece no longer exists in the plan.**

The drawing is probably out of date. Please open the layout again and try once more.

</details>

<sub>Im Systemlog: `plan_segment_not_found`</sub>

### `EBV-PLAN-0002`

**Der Datensatz gehört zu einer anderen Sammlung.**

Ein Gleisplan kann nur Stücke aus der Sammlung seiner Anlage zeigen. Bitte verschieben Sie den Datensatz zuerst in diese Sammlung.

<details><summary>English</summary>

**The record belongs to a different collection.**

A track plan can only show pieces from the collection of its layout. Please move the record first.

</details>

<sub>Im Systemlog: `plan_item_foreign_collection`</sub>

### `EBV-PLAN-0003`

**Diese Datei ist kein lesbarer Gleisplan.**

Bitte wählen Sie eine Datei, die die Eisenbahnverwaltung geschrieben hat. Ihr Name endet auf .ebvgleis.

<details><summary>English</summary>

**This file is not a readable track plan.**

Please choose a file written by Eisenbahnverwaltung. Its name ends in .ebvgleis.

</details>

<sub>Im Systemlog: `plan_file_unreadable`</sub>

### `EBV-PLAN-0004`

**Diese Datei stammt aus einer neueren Fassung der Eisenbahnverwaltung.**

Bitte aktualisieren Sie die Anwendung. Eine Datei halb einzulesen wäre schlimmer, als sie abzuweisen — der Plan sähe danach anders aus, als er gemeint war.

<details><summary>English</summary>

**This file comes from a newer version of Eisenbahnverwaltung.**

Please update the application. Reading the file halfway would be worse than refusing it — the plan would end up different from what was meant.

</details>

<sub>Im Systemlog: `plan_file_version`</sub>

### `EBV-PLAN-0005`

**Diese Datei ist zu groß für einen Gleisplan.**

Ein Gleisplan ist auch bei mehreren hundert Gleisstücken nur wenige hundert Kilobyte groß. Bitte prüfen Sie, ob Sie die richtige Datei gewählt haben.

<details><summary>English</summary>

**This file is too large for a track plan.**

Even with several hundred track pieces a plan is only a few hundred kilobytes. Please check that you picked the right file.

</details>

<sub>Im Systemlog: `plan_file_too_large`</sub>

### `EBV-PLAN-0006`

**Dieses Gleisstück hat dort kein Ende.**

Jedes Stück hat einen Anfang, ein Ende vorn hat jedes außer einem Prellbock, und einen Abzweig hat nur eine Weiche. Bitte wählen Sie ein Ende, das die Zeichnung als offen zeigt — sie markiert die freien Enden mit gestrichelten Kreisen.

<details><summary>English</summary>

**This track piece has no end there.**

Every piece has a beginning, every piece except a buffer stop has a far end, and only a turnout has a diverging route. Please choose an end that the drawing shows as open — it marks the free ends with dashed circles.

</details>

<sub>Im Systemlog: `plan_end_not_found`</sub>

### `EBV-PLAN-0007`

**Ein Bogen kann sich nicht einmal ganz herumbiegen.**

Bitte geben Sie einen Winkel zwischen −359 und 359 Grad ein. Einen vollen Kreis legen Sie aus mehreren Bögen — zwölf zu 30 Grad zum Beispiel.

<details><summary>English</summary>

**A curve cannot bend all the way round.**

Please enter an angle between −359 and 359 degrees. A full circle is laid from several curves — twelve of 30 degrees, for instance.

</details>

<sub>Im Systemlog: `plan_angle_out_of_range`</sub>

### `EBV-PLAN-0008`

**An diesem Gleisplan gibt es nichts mehr zurückzunehmen.**

Sie sind am Anfang dessen angelangt, woran sich die Anwendung erinnert. Wie weit sie zurückreicht, steht in der Hilfe unter „Der Gleisplan“.

<details><summary>English</summary>

**There is nothing left to undo in this track plan.**

You have reached the beginning of what the application remembers. How far back that goes is described in the help under “The track plan”.

</details>

<sub>Im Systemlog: `plan_nothing_to_undo`</sub>

### `EBV-PLAN-0009`

**An diesem Gleisplan gibt es nichts zu wiederholen.**

Wiederholen lässt sich nur, was Sie vorher zurückgenommen haben. Sobald Sie etwas Neues am Plan ändern, gilt der Weg nach vorn nicht mehr.

<details><summary>English</summary>

**There is nothing to redo in this track plan.**

Only what you have undone can be redone. As soon as you change the plan again, the way forward no longer applies.

</details>

<sub>Im Systemlog: `plan_nothing_to_redo`</sub>

### `EBV-PLAN-0010`

**Der gemerkte Stand dieses Gleisplans ist nicht mehr lesbar.**

Ihre Zeichnung ist unversehrt — nur der Schritt zurück ist verloren. Bitte arbeiten Sie normal weiter; ab der nächsten Änderung merkt sich die Anwendung wieder alles.

<details><summary>English</summary>

**The remembered state of this track plan can no longer be read.**

Your drawing is intact — only the step back is lost. Please carry on as usual; from your next change onwards the application remembers everything again.

</details>

<sub>Im Systemlog: `plan_memory_unreadable`</sub>

### `EBV-PLAN-0011`

**An diesem Ende liegt schon ein Gleisstück.**

Bitte wählen Sie ein offenes Ende. Welche Enden noch frei sind, zeigt die Zeichnung als gestrichelte Kreise und die Auswahl „Ansetzen an“ als Liste.

<details><summary>English</summary>

**There is already a track piece at this end.**

Please choose an open end. The drawing marks the free ends with dashed circles, and the „attach to“ list shows them all.

</details>

<sub>Im Systemlog: `plan_end_occupied`</sub>

### `EBV-PLAN-0012`

**Ein Gleisstück lässt sich nicht mit sich selbst verbinden.**

Bitte wählen Sie zwei Enden, die zu verschiedenen Gleisstücken gehören. Welche Enden noch offen sind, zeigt die Zeichnung als gestrichelte Kreise.

<details><summary>English</summary>

**A track piece cannot be joined to itself.**

Please choose two ends that belong to different track pieces. The drawing marks the ends that are still open with dashed circles.

</details>

<sub>Im Systemlog: `plan_close_same_segment`</sub>

### `EBV-PLAN-0013`

**Zwischen diese beiden Enden passt kein Flexgleis.**

Die beiden Enden liegen so zueinander, dass kein einzelnes Stück sie verbinden kann — meist zeigen sie voneinander weg. Bitte setzen Sie an eines der Enden noch ein Gleisstück an und versuchen Sie es dann erneut.

<details><summary>English</summary>

**No flexible track fits between these two ends.**

The two ends lie in a way that no single piece can join — usually they point away from each other. Please attach another track piece to one of the ends and try again.

</details>

<sub>Im Systemlog: `plan_close_impossible`</sub>

### `EBV-PLAN-0014`

**Diese Beschriftung ist zu lang für ein Gleisstück.**

Bitte fassen Sie sich kürzer — höchstens 60 Zeichen. „Bahnhof Nord“ oder „Abstellgruppe“ ist gemeint, kein ganzer Satz.

<details><summary>English</summary>

**This label is too long for a track piece.**

Please keep it short — 60 characters at most. Something like “North station” or “Sidings” is meant, not a whole sentence.

</details>

<sub>Im Systemlog: `plan_label_too_long`</sub>

### `EBV-PLAN-0015`

**Diese Beschriftung enthält Zeichen, die nicht auf ein Schild gehören.**

Bitte schreiben Sie die Beschriftung in einer Zeile, ohne Zeilenumbruch und ohne Tabulator.

<details><summary>English</summary>

**This label contains characters that do not belong on a sign.**

Please write the label on a single line, without line breaks or tabs.

</details>

<sub>Im Systemlog: `plan_label_invalid`</sub>

### `EBV-PLAN-0016`

**An diesem Gleisstück hängen noch weitere.**

Bitte entscheiden Sie, ob die angehängten Stücke mitgehen sollen. Wenn nicht, entfernen Sie sie zuerst — sonst bliebe die Zeichnung an dieser Stelle offen.

<details><summary>English</summary>

**There are further track pieces attached to this one.**

Please decide whether the attached pieces should come along. If not, remove them first — otherwise the drawing would be left open at this point.

</details>

<sub>Im Systemlog: `plan_chain_attached`</sub>

### `EBV-PLAN-0017`

**Dieses Ziel hängt selbst an dem Gleisstück, das verschoben werden soll.**

Ein Stück kann nicht an etwas angesetzt werden, das es hinter sich herzieht. Bitte wählen Sie ein offenes Ende, das nicht am verschobenen Stück hängt.

<details><summary>English</summary>

**This target is itself attached to the track piece that is to be moved.**

A piece cannot be attached to something it drags along with it. Please choose an open end that is not attached to the moved piece.

</details>

<sub>Im Systemlog: `plan_move_into_chain`</sub>

### `EBV-PLAN-0018`

**Dieses Gleisstück liegt in einem geschlossenen Kreis.**

In einem Kreis hängt jedes Stück an beiden Seiten. Bitte entfernen Sie zuerst ein Stück des Kreises — danach lässt sich der Rest verschieben und umbauen.

<details><summary>English</summary>

**This track piece lies in a closed circuit.**

In a circuit every piece is attached on both sides. Please remove one piece of the circuit first — after that the rest can be moved and rebuilt.

</details>

<sub>Im Systemlog: `plan_segment_in_circuit`</sub>

### `EBV-PLAN-0019`

**Die neue Bauform hat dort kein Ende, an dem etwas hängen könnte.**

Ein Prellbock schließt ab, und nur eine Weiche hat einen Abzweig. Bitte entfernen Sie zuerst, was an diesem Ende hängt, oder wählen Sie eine Bauform, die es behält.

<details><summary>English</summary>

**The new shape has no end there for anything to attach to.**

A buffer stop closes the track, and only a turnout has a diverging route. Please first remove what is attached at that end, or choose a shape that keeps it.

</details>

<sub>Im Systemlog: `plan_end_would_vanish`</sub>

### `EBV-PLAN-0020`

**An diesem Gleisstück hängt inzwischen etwas anderes.**

Zwischen der Rückfrage und Ihrer Bestätigung hat sich die Zeichnung geändert. Bitte sehen Sie noch einmal hin — die Anwendung zeigt Ihnen dann, welche Stücke jetzt mitgingen — und lösen Sie den Vorgang danach erneut aus.

<details><summary>English</summary>

**Something else is attached to this track piece now.**

The drawing changed between the prompt and your confirmation. Please take another look — the application will show you which pieces would come along now — and then start the operation again.

</details>

<sub>Im Systemlog: `plan_chain_changed`</sub>

### `EBV-PLAN-0021`

**Die markierten Stücke bilden keine zusammenhängende Strecke.**

Bitte markieren Sie Stücke, die lückenlos aneinanderliegen, und lassen Sie Abzweige weg. Für eine ebene Fläche geben Sie am Anfang und am Ende dieselbe Höhe an.

<details><summary>English</summary>

**The selected pieces do not form one continuous line.**

Please select pieces that join up without gaps and leave out branches. For a level area, enter the same height at the start and at the end.

</details>

<sub>Im Systemlog: `plan_no_path`</sub>

### `EBV-PLAN-0022`

**Diese Größe passt auf keine Anlage.**

Bitte geben Sie ein Maß in Millimetern ein: Flächen von 10 bis 50 000 mm, Längen und Radien bis 50 000 mm, Höhen von −2 000 bis 5 000 mm.

<details><summary>English</summary>

**This size does not fit on any layout.**

Please enter a dimension in millimetres: areas from 10 to 50,000 mm, lengths and radii up to 50,000 mm, heights from −2,000 to 5,000 mm.

</details>

<sub>Im Systemlog: `plan_value_out_of_range`</sub>

### `EBV-PLAN-0023`

**Das Stück ist an mehreren Seiten verbunden und lässt sich so nicht wenden.**

Bitte lösen Sie es zuerst: ziehen Sie es an eine freie Stelle, wenden Sie es dort und setzen Sie es wieder an.

<details><summary>English</summary>

**The piece is joined on more than one side and cannot be turned like this.**

Please detach it first: drag it to a free spot, turn it there and join it again.

</details>

<sub>Im Systemlog: `plan_turn_fixed`</sub>

### `EBV-PLAN-0024`

**Dieses Gleisstück kennt die Anwendung nicht.**

Bitte wählen Sie das Stück aus der Gleisliste, oder geben Sie seine Maße selbst ein.

<details><summary>English</summary>

**The application does not know this track piece.**

Please choose the piece from the track list, or enter its dimensions yourself.

</details>

<sub>Im Systemlog: `plan_article_unknown`</sub>

## Bereich `PROF`

### `EBV-PROF-0001`

**Ein Profil mit diesem Namen gibt es bereits.**

Bitte wählen Sie einen anderen Namen — etwa mit einem Zusatz, der beide unterscheidet.

<details><summary>English</summary>

**A profile with this name already exists.**

Please choose a different name — for instance with an addition that tells the two apart.

</details>

<sub>Im Systemlog: `profile_name_taken`</sub>

### `EBV-PROF-0002`

**Aus diesem Namen lässt sich kein Profil bilden.**

Bitte verwenden Sie mindestens einen Buchstaben oder eine Ziffer, zum Beispiel „Vater“.

<details><summary>English</summary>

**No profile can be formed from this name.**

Please use at least one letter or digit, for example “Father”.

</details>

<sub>Im Systemlog: `profile_name_empty`</sub>

### `EBV-PROF-0003`

**Dieses Profil gibt es nicht mehr.**

Bitte wählen Sie eines aus der Liste oder legen Sie ein neues an.

<details><summary>English</summary>

**This profile no longer exists.**

Please choose one from the list or create a new one.

</details>

<sub>Im Systemlog: `profile_unknown`</sub>

### `EBV-PROF-0004`

**Dieses Profil ist noch verschlossen.**

Bitte geben Sie den Code aus Ihrer Authenticator-App ein, um es zu öffnen.

<details><summary>English</summary>

**This profile is still locked.**

Please enter the code from your authenticator app to open it.

</details>

<sub>Im Systemlog: `profile_locked`</sub>

### `EBV-PROF-0005`

**Ihr zuletzt geöffnetes Profil steht nicht mehr in der Liste.**

Sie sehen gerade die Sammlung ohne Profil — nicht die Ihres Profils. Seine Daten liegen weiterhin in seinem Ordner. Legen Sie es unter „Profile“ mit genau demselben Namen wieder an, dann finden Sie Ihre Sammlung dort wieder.

<details><summary>English</summary>

**The profile you last opened is no longer in the list.**

You are looking at the collection without a profile — not at your profile's. Its data is still in its folder. Create it again under “Profiles” with exactly the same name, and your collection will be there again.

</details>

<sub>Im Systemlog: `profile_gone_at_start`</sub>

### `EBV-PROF-0006`

**Die Kennung Ihres zuletzt geöffneten Profils lässt sich nicht als Ordnername verwenden.**

Die Datei „profile.json“ in Ihrem Datenordner wurde offenbar von Hand geändert. Sie sehen gerade die Sammlung ohne Profil. Bitte öffnen Sie unter „Profile“ das Profil, mit dem Sie arbeiten möchten — oder spielen Sie eine Sicherung zurück.

<details><summary>English</summary>

**The identifier of the profile you last opened cannot be used as a folder name.**

The file “profile.json” in your data folder appears to have been edited by hand. You are looking at the collection without a profile. Please open the profile you want to work with under “Profiles” — or restore a backup.

</details>

<sub>Im Systemlog: `profile_slug_unusable`</sub>

## Bereich `SET`

### `EBV-SET-0001`

**Dieser Eintrag gehört zur Grundausstattung und lässt sich nicht entfernen.**

Sie können eigene Einträge jederzeit löschen. Wenn dieser Eintrag stört, blenden Sie ihn über die Sortierung nach hinten.

<details><summary>English</summary>

**This entry is part of the built-in list and cannot be removed.**

You can delete your own entries at any time. If this one is in your way, move it to the end of the list.

</details>

<sub>Im Systemlog: `value_list_system_entry`</sub>

### `EBV-SET-0002`

**Ein leerer Eintrag lässt sich nicht speichern.**

Bitte geben Sie einen Text ein, der später in der Auswahlliste erscheinen soll.

<details><summary>English</summary>

**An empty entry cannot be saved.**

Please enter the text that should appear in the list later.

</details>

<sub>Im Systemlog: `value_list_entry_empty`</sub>

## Bereich `TRAIN`

### `EBV-TRAIN-0001`

**Der Zug wurde nicht gefunden.**

Er wurde vermutlich zwischenzeitlich gelöscht. Bitte wählen Sie einen anderen Zug aus der Zugliste.

<details><summary>English</summary>

**The train was not found.**

It was probably deleted in the meantime. Please choose a different train.

</details>

<sub>Im Systemlog: `train_not_found`</sub>

### `EBV-TRAIN-0002`

**Der Zug braucht einen Namen.**

Bitte geben Sie einen Namen ein, unter dem Sie diesen Zug wiederfinden — zum Beispiel „Rheingold 1962“.

<details><summary>English</summary>

**The train needs a name.**

Please enter a name you will recognise this train by.

</details>

<sub>Im Systemlog: `train_name_empty`</sub>

### `EBV-TRAIN-0003`

**Dieser Datensatz gehört nicht zu diesem Zug.**

Die Anzeige ist vermutlich nicht mehr aktuell. Bitte öffnen Sie den Zug erneut und versuchen Sie es noch einmal.

<details><summary>English</summary>

**This record does not belong to this train.**

The display is probably out of date. Please open the train again.

</details>

<sub>Im Systemlog: `train_item_not_attached`</sub>

### `EBV-TRAIN-0004`

**Der Datensatz gehört zu einer anderen Sammlung.**

Ein Zug kann nur Fahrzeuge aus seiner eigenen Sammlung enthalten. Bitte verschieben Sie den Datensatz zuerst in diese Sammlung.

<details><summary>English</summary>

**The record belongs to a different collection.**

A train can only contain vehicles from its own collection. Please move the record first.

</details>

<sub>Im Systemlog: `train_item_foreign_collection`</sub>

### `EBV-TRAIN-0005`

**Der Datensatz liegt im Papierkorb.**

Bitte holen Sie ihn zuerst aus dem Papierkorb zurück, danach können Sie ihn einem Zug zuordnen.

<details><summary>English</summary>

**The record is in the trash.**

Please restore it from the trash first, then you can add it to a train.

</details>

<sub>Im Systemlog: `train_item_deleted`</sub>

