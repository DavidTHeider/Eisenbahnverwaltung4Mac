//! The error model (Z-5) and the rules that keep logs clean (Z-6).
//!
//! Two audiences, two texts, one code:
//!
//! * The **user** gets German prose: what happened, why, what to do, plus a
//!   code to quote when asking for help.
//! * The **log** gets a stable English label and the same code — and nothing
//!   the user typed, because Z-6 forbids field contents in the system log.
//!
//! Both come from a single catalog entry, so the two can never drift apart and
//! no error can exist without a remedy.

use std::fmt;

use serde::Serialize;

/// One entry in the error catalog.
///
/// Constructed only through [`error_catalog!`], which also registers it, so an
/// error cannot be defined without appearing in the generated documentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorSpec {
    /// Stable identifier of the shape `EBV-<BEREICH>-<NNNN>`. Never reused.
    pub code: &'static str,
    /// snake_case label for the system log. English, free of user data.
    pub technical: &'static str,
    /// What happened, in German, as a complete sentence.
    pub summary: &'static str,
    /// What the user should do about it, in German.
    pub remedy: &'static str,
    /// Dasselbe auf Englisch (#114).
    ///
    /// Zwei Texte statt einer Übersetzung zur Laufzeit: der Kern weiß nichts
    /// von der eingestellten Sprache und soll es auch nicht. Beide reisen über
    /// die Grenze, und die Oberfläche wählt.
    pub summary_en: &'static str,
    pub remedy_en: &'static str,
}

/// Defines catalog entries and the registry in one place.
///
/// A single source of truth is the point: `catalog()` cannot fall behind the
/// constants, and the generated documentation cannot fall behind either.
macro_rules! error_catalog {
    ($(
        $(#[$meta:meta])*
        $name:ident = $code:literal, $technical:literal,
            $summary:literal,
            $remedy:literal,
            $summary_en:literal,
            $remedy_en:literal;
    )+) => {
        /// Every defined error, in catalog order.
        pub mod catalog {
            use super::ErrorSpec;
            $(
                $(#[$meta])*
                pub const $name: ErrorSpec = ErrorSpec {
                    code: $code,
                    technical: $technical,
                    summary: $summary,
                    remedy: $remedy,
                    summary_en: $summary_en,
                    remedy_en: $remedy_en,
                };
            )+
        }

        /// All catalog entries, sorted by code.
        pub fn catalog() -> &'static [ErrorSpec] {
            &[$(catalog::$name),+]
        }
    };
}

/// Alle Katalogeinträge — für Tests, die den Katalog als Ganzes prüfen.
pub fn catalog_entries() -> &'static [ErrorSpec] {
    catalog()
}

error_catalog! {
    /// Die Schnittstelle hat den Aufruf abgewiesen (#375).
    API_UNAUTHORISED = "EBV-API-0001", "api_unauthorised",
        "Die Schnittstelle hat diesen Aufruf abgewiesen.",
        "Bitte prüfen Sie, ob die Schnittstelle eingeschaltet ist und ob das Kennwort stimmt. Beides steht in den Einstellungen unter „Netz“.",
        "The interface refused this call.",
        "Please check that the interface is switched on and that the password is correct. Both are in the settings under “Network”.";
    /// Dieser Befehl geht grundsätzlich nicht über die Schnittstelle (#375).
    API_NOT_OVER_THE_WIRE = "EBV-API-0002", "api_not_over_the_wire",
        "Dieser Vorgang lässt sich nicht über die Schnittstelle auslösen.",
        "Bitte lösen Sie diesen Vorgang in der Eisenbahnverwaltung selbst aus. Was sich nicht rückgängig machen lässt — eine Sicherung zurückspielen, endgültig löschen, Profile verwalten —, bleibt dem Fenster vorbehalten.",
        "This operation cannot be triggered over the interface.",
        "Please carry out this operation in Eisenbahnverwaltung itself. What cannot be undone — restoring a backup, deleting for good, managing profiles — stays with the window.";
    /// Die Schnittstelle darf nur lesen (#375).
    API_READ_ONLY = "EBV-API-0003", "api_read_only",
        "Die Schnittstelle darf derzeit nur lesen.",
        "Wenn eine andere Anwendung schreiben soll, stellen Sie das in den Einstellungen unter „Netz“ um.",
        "The interface may currently only read.",
        "If another application should write, change that in the settings under “Network”.";
    /// Diesen Befehl gibt es nicht (#375).
    API_UNKNOWN_COMMAND = "EBV-API-0004", "api_unknown_command",
        "Diesen Aufruf kennt die Schnittstelle nicht.",
        "Bitte sehen Sie in der Liste der verfügbaren Aufrufe nach — die Anwendung nennt sie unter „Netz“.",
        "The interface does not know this call.",
        "Please check the list of available calls — the application shows it under “Network”.";
/// Der Port der Schnittstelle ist belegt (#375).
    API_PORT_BUSY = "EBV-API-0005", "api_port_busy",
        "Die Schnittstelle konnte nicht starten: der Anschluss ist belegt.",
        "Ein anderes Programm hört bereits an diesem Anschluss. Wählen Sie in den Einstellungen unter „Netz“ einen anderen — oder beenden Sie das andere Programm.",
        "The interface could not start: the port is in use.",
        "Another program is already listening on this port. Choose a different one in the settings under “Network” — or quit the other program.";

    /// The window never came up. Nothing the user can fix from inside the app.
    APP_START_FAILED = "EBV-APP-0001", "app_start_failed",
        "Die Eisenbahnverwaltung konnte nicht gestartet werden.",
        "Bitte starten Sie Ihren Rechner neu und öffnen Sie die Anwendung erneut. Bleibt der Fehler, hilft eine Neuinstallation.",
        "Eisenbahnverwaltung could not be started.",
        "Please restart your computer and open the application again. If it still fails, reinstall it — your collection is not affected.";

    /// Catch-all for failures with no better description. Deliberately vague in

    /// the cause but still concrete in the remedy.
    APP_UNEXPECTED = "EBV-APP-0002", "app_unexpected",
        "Die Aktion konnte nicht ausgeführt werden.",
        "Bitte versuchen Sie es erneut. Bleibt es dabei, exportieren Sie über das Menü „Hilfe“ die Diagnose und schicken Sie sie mit.",
        "The action could not be carried out.",
        "Please try again. If it keeps happening, export the diagnostics from the help menu and send them along.";

    /// The window could not open the system's print dialog (#202).
    PRINT_UNAVAILABLE = "EBV-APP-0003", "print_unavailable",
        "Das Druckfenster ließ sich nicht öffnen.",
        "Bitte versuchen Sie es erneut. Bleibt es dabei, exportieren Sie den angezeigten Datensatz und drucken Sie ihn aus einem anderen Programm.",
        "The print dialog could not be opened.",
        "Please try again. If it keeps happening, export the record you are looking at and print it from another application.";

    /// A second process on the same data folder. Two of them would write over
    /// each other, and restoring a backup under a second open connection
    /// destroys what was just restored (#501).
    APP_ALREADY_RUNNING = "EBV-APP-0004", "app_already_running",
        "Die Eisenbahnverwaltung läuft bereits.",
        "Bitte wechseln Sie zum geöffneten Fenster. Ist keines zu sehen, warten Sie einen Moment und öffnen Sie die Anwendung noch einmal.",
        "Eisenbahnverwaltung is already running.",
        "Please switch to the open window. If there is none, wait a moment and open the application again.";

    /// The archive has no collection inside, so there is nothing to put back.
    BACKUP_WITHOUT_DATABASE = "EBV-BACK-0001", "backup_without_database",
        "Diese Datei enthält keine Sammlung.",
        "Bitte wählen Sie eine Sicherungsdatei aus, die von der Eisenbahnverwaltung erstellt wurde.",
        "This file does not contain a collection.",
        "Please choose a backup file created by Eisenbahnverwaltung. Its name starts with sicherung- and ends in .zip.";

    /// The file is not a readable archive at all.
    BACKUP_UNREADABLE = "EBV-BACK-0002", "backup_unreadable",
        "Die Sicherungsdatei ist beschädigt oder unvollständig.",
        "Bitte versuchen Sie eine andere Sicherung. Falls Sie die Datei kopiert haben, wiederholen Sie den Kopiervorgang.",
        "The backup file is damaged or incomplete.",
        "Please try a different backup. If you copied the file, copy it again — it may have been cut short.";

    /// The archive would expand to more than the machine should give it.
    BACKUP_TOO_LARGE = "EBV-BACK-0003", "backup_too_large",
        "Die Sicherung ist unerwartet groß und wurde nicht eingespielt.",
        "Bitte prüfen Sie, ob die Datei wirklich aus der Eisenbahnverwaltung stammt, und wählen Sie andernfalls eine andere Sicherung.",
        "The backup is unexpectedly large and was not restored.",
        "Please check that the file really comes from Eisenbahnverwaltung before trying again.";

    /// The chosen file is not the old application's database.
    LEGACY_IMPORT_UNKNOWN = "EBV-BACK-0004", "legacy_import_unknown",
        "Diese Datei sieht nicht nach einer Sammlung der bisherigen Eisenbahnverwaltung aus.",
        "Bitte wählen Sie die Datei „eisenbahnverwaltung.db“ aus dem Datenordner der bisherigen Version.",
        "This file does not look like a collection from the previous Eisenbahnverwaltung.",
        "Please choose the file eisenbahnverwaltung.db from the data folder of the old application.";

    /// The copy of a backup could not be written where the user asked for it.
    BACKUP_COPY_FAILED = "EBV-BACK-0005", "backup_copy_failed",
        "Die Kopie ließ sich nicht ablegen.",
        "Bitte prüfen Sie, ob der Ort noch da ist und beschreibbar — bei einem Stick, ob er steckt. Ihre Sicherung im eigenen Ordner ist unverändert geblieben.",
        "The copy could not be written.",
        "Please check that the location still exists and can be written to — with a memory stick, that it is plugged in. Your backup in the application's own folder is untouched.";

    /// A catalogue was asked for on a field that cannot carry one (#151).
    ///
    /// Either the field holds prose, or its value identifies one single record.
    /// Auch das Wiederöffnen nach einem Fehlschlag ging schief (#340).
    BACKUP_RESTART_NEEDED = "EBV-BACK-0006", "backup_restart_needed",
        "Das Zurückspielen ist fehlgeschlagen, und die Sammlung ließ sich nicht wieder öffnen.",
        "Bitte beenden Sie die Eisenbahnverwaltung und starten Sie sie neu. Ihre Daten sind nicht verloren — es liegt eine Sicherung von unmittelbar vor diesem Versuch im Sicherungsordner.",
        "Restoring failed, and the collection could not be reopened.",
        "Please quit Eisenbahnverwaltung and start it again. Your data is not lost — a backup from just before this attempt is in the backup folder.";

    /// Eine verschlüsselte Sicherung ließ sich nicht öffnen (#374).
    BACKUP_PASSWORD_WRONG = "EBV-BACK-0007", "backup_password_wrong",
        "Diese Sicherung ließ sich mit dem angegebenen Kennwort nicht öffnen.",
        "Bitte prüfen Sie das Kennwort — es unterscheidet Groß- und Kleinschreibung. Kommt die Meldung auch bei richtiger Eingabe, ist die Datei beschädigt; nehmen Sie dann eine andere Sicherung.",
        "This backup could not be opened with the password you entered.",
        "Please check the password — it is case-sensitive. If the message persists with the correct password, the file is damaged; use a different backup.";

    /// Ein Kennwort, das keines ist (#374).
    BACKUP_PASSWORD_EMPTY = "EBV-BACK-0008", "backup_password_empty",
        "Ohne Kennwort lässt sich keine verschlüsselte Sicherung anlegen.",
        "Bitte geben Sie ein Kennwort ein — am besten einen ganzen Satz, den Sie sich merken können. Oder legen Sie eine gewöhnliche Sicherung ohne Kennwort an.",
        "An encrypted backup cannot be created without a password.",
        "Please enter a password — a whole sentence you can remember works best. Or create an ordinary backup without one.";

    /// Eine Sicherung aus einer Fassung vor 1.6.0, deren Schloss es hier nicht
    /// mehr gibt (#593). Zurückgespielt ließe sie sich mit nichts mehr öffnen.
    BACKUP_KEYS_MISSING = "EBV-BACK-0009", "backup_keys_missing",
        "Diese Sicherung ist mit einem Schloss versehen, zu dem hier der Schlüssel fehlt. Es wurde nichts verändert.",
        "Sicherungen bis Fassung 1.5.2 enthalten den Schlüssel nicht. Spielen Sie sie auf dem Rechner zurück, auf dem sie entstanden ist, solange die Sammlung dort noch dasselbe Kennwort hat — oder nehmen Sie eine andere Sicherung.",
        "This backup carries a lock whose key is missing here. Nothing was changed.",
        "Backups up to version 1.5.2 do not contain the key. Restore it on the computer it was made on, as long as the collection there still has the same password — or use a different backup.";

    /// A bare collection with a write-ahead log beside it: copied while the
    /// application was running, or after a crash (#593).
    BACKUP_NOT_FINISHED = "EBV-BACK-0010", "backup_not_finished",
        "Neben dieser Datei liegen Einträge, die noch nicht in ihr stehen. Es wurde nichts verändert.",
        "Bitte öffnen Sie auf dem Mac, von dem die Datei stammt, die Eisenbahnverwaltung, legen Sie dort eine Sicherung an und nehmen Sie diese. So geht kein Eintrag verloren.",
        "Beside this file there are entries that are not in it yet. Nothing was changed.",
        "Please open Eisenbahnverwaltung on the Mac the file comes from, create a backup there and use that one. That way no entry is lost.";

    /// The reason names which of the two it is; this is the shared code.
    CATALOG_FIELD_NOT_ALLOWED = "EBV-CAT-0001", "catalog_field_not_allowed",
        "Für dieses Feld lässt sich kein Katalog anlegen.",
        "Legen Sie einen Katalog dort an, wo dieselben Werte wiederkehren — Hersteller, Zustand, Lagerort. Für Nummern, Beträge und Beschreibungen ist ein freies Feld richtig.",
        "This field cannot have a catalogue.",
        "Catalogues suit fields with recurring values — manufacturer, condition, storage location. Numbers, amounts and descriptions belong in a free field.";

    /// An entry the catalogue already holds, after folding (#152).
    CATALOG_ENTRY_DUPLICATE = "EBV-CAT-0002", "catalog_entry_duplicate",
        "Dieser Wert steht bereits in der Liste.",
        "Zwei Schreibweisen desselben Werts wären genau das, was ein Katalog verhindern soll. Wenn Sie die Schreibweise ändern wollen, benennen Sie den vorhandenen Eintrag um.",
        "This value is already in the list.",
        "Two spellings of one value are what a catalogue is there to prevent. To change the spelling, rename the entry you already have.";

    /// Deleting an entry that records still carry, without saying what instead.
    CATALOG_ENTRY_IN_USE = "EBV-CAT-0003", "catalog_entry_in_use",
        "Dieser Eintrag wird noch verwendet.",
        "Bitte wählen Sie einen Ersatzwert — die betroffenen Datensätze bekommen ihn dann. Oder deaktivieren Sie den Eintrag: er verschwindet aus der Auswahl und bleibt in den Datensätzen stehen.",
        "This entry is still in use.",
        "Please choose a replacement — the records will get it. Or deactivate the entry instead: it disappears from the list and stays in the records.";

    /// An empty catalogue entry.
    CATALOG_ENTRY_EMPTY = "EBV-CAT-0004", "catalog_entry_empty",
        "Ein leerer Eintrag lässt sich nicht speichern.",
        "Bitte geben Sie den Text ein, der später zur Auswahl stehen soll.",
        "An empty entry cannot be saved.",
        "Please enter the text that should appear in the list later.";

    /// An entry id that is not there any more — usually a stale screen.
    CATALOG_ENTRY_NOT_FOUND = "EBV-CAT-0005", "catalog_entry_not_found",
        "Der Katalogeintrag wurde nicht gefunden.",
        "Er wurde vermutlich zwischenzeitlich entfernt. Bitte schließen Sie die Katalogpflege und öffnen Sie sie erneut.",
        "The catalogue entry was not found.",
        "It was probably removed in the meantime. Please close the catalogue screen and open it again.";

    /// Removing a shipped entry.
    CATALOG_ENTRY_SHIPPED = "EBV-CAT-0006", "catalog_entry_shipped",
        "Dieser Eintrag gehört zur Grundausstattung und lässt sich nicht löschen.",
        "Sie können ihn deaktivieren: dann steht er nicht mehr zur Auswahl, und Datensätze, die ihn tragen, bleiben unverändert.",
        "This entry is part of the built-in list and cannot be deleted.",
        "You can deactivate it instead: it stops being offered, and records that carry it stay as they are.";

    /// Hiding an entry that belongs to one collection anyway.
    CATALOG_HIDE_NOT_GLOBAL = "EBV-CAT-0007", "catalog_hide_not_global",
        "Nur ein sammlungsübergreifender Eintrag lässt sich in einer Sammlung ausblenden.",
        "Dieser Eintrag gehört ohnehin nur zu dieser Sammlung. Löschen Sie ihn hier, oder deaktivieren Sie ihn.",
        "Only an entry that applies everywhere can be hidden in one collection.",
        "This entry belongs to this collection only. Delete it here, or deactivate it.";

    /// Ein Ersatzwert, den der Katalog nicht führt (#228).
    CATALOG_REPLACEMENT_UNKNOWN = "EBV-CAT-0008", "catalog_replacement_unknown",
        "Dieser Ersatzwert steht nicht im Katalog.",
        "Bitte wählen Sie einen Wert, den der Katalog führt. Sonst stünde in Ihren Datensätzen ein Wert, den das Feld gar nicht anbietet — und genau das soll ein Katalog verhindern.",
        "That replacement is not in the catalogue.",
        "Please choose a value the catalogue holds. Otherwise your records would carry a value the field does not offer — which is what a catalogue is there to prevent.";

    /// A collection id that no longer exists — usually a stale window.
    COLLECTION_NOT_FOUND = "EBV-COLL-0001", "collection_not_found",
        "Die Sammlung wurde nicht gefunden.",
        "Sie wurde vermutlich zwischenzeitlich gelöscht. Bitte wählen Sie eine andere Sammlung aus der Liste.",
        "The collection was not found.",
        "It was probably deleted in the meantime. Please choose a different collection.";

    /// Empty or whitespace-only name.
    COLLECTION_NAME_EMPTY = "EBV-COLL-0002", "collection_name_empty",
        "Die Sammlung braucht einen Namen.",
        "Bitte geben Sie einen Namen ein, unter dem Sie diese Sammlung wiederfinden.",
        "The collection needs a name.",
        "Please enter a name you will recognise this collection by.";

    /// Names are unique so the user can tell two collections apart.
    COLLECTION_NAME_TAKEN = "EBV-COLL-0003", "collection_name_taken",
        "Es gibt bereits eine Sammlung mit diesem Namen.",
        "Bitte wählen Sie einen anderen Namen, damit Sie die beiden auseinanderhalten können.",
        "A collection with this name already exists.",
        "Please choose a different name so you can tell the two apart.";

    /// Deleting a collection that still holds records needs a conscious choice.
    COLLECTION_NOT_EMPTY = "EBV-COLL-0004", "collection_not_empty",
        "Die Sammlung enthält noch Datensätze und wurde nicht gelöscht.",
        "Bitte verschieben Sie die Datensätze in eine andere Sammlung, oder bestätigen Sie das Löschen samt Inhalt ausdrücklich.",
        "The collection still contains records and was not deleted.",
        "Please move the records to another collection, or confirm explicitly that the contents should go with it.";

    /// There has to be somewhere for records to live.
    COLLECTION_LAST_ONE = "EBV-COLL-0005", "collection_last_one",
        "Die letzte Sammlung kann nicht gelöscht werden.",
        "Bitte legen Sie zuerst eine weitere Sammlung an, wenn Sie diese nicht mehr brauchen.",
        "The last collection cannot be deleted.",
        "Please create another collection first if you no longer need this one.";

    /// The database file exists but cannot be opened.
    DATABASE_UNREACHABLE = "EBV-DB-0001", "database_unreachable",
        "Auf Ihre Sammlung kann gerade nicht zugegriffen werden.",
        "Bitte schließen Sie andere Programme, die auf die Sammlung zugreifen, und versuchen Sie es erneut.",
        "Your collection cannot be reached right now.",
        "Please close other programs that access the collection and try again.";

    /// A schema migration failed. The safety backup taken beforehand is intact.
    DATABASE_MIGRATION_FAILED = "EBV-DB-0002", "database_migration_failed",
        "Ihre Sammlung konnte nicht auf die neue Version gebracht werden.",
        "Vor der Umstellung wurde eine Sicherung angelegt — spielen Sie sie über „Sicherungen …“ zurück, wenn die Sammlung jetzt unvollständig wirkt. Was zu tun ist, steht in „Wenn etwas klemmt“ in der Dokumentation, nach Fehlerkennung geordnet.",
        "Your collection could not be upgraded to the new version.",
        "A backup was made before the upgrade — restore it from “Backups …” if the collection now looks incomplete. What to do is listed by error code in the troubleshooting page of the documentation.";

    /// The file is not a valid database, or the content contradicts itself.
    DATABASE_CORRUPT = "EBV-DB-0003", "database_corrupt",
        "Die Datei Ihrer Sammlung ist beschädigt.",
        "Bitte stellen Sie über „Sicherung wiederherstellen“ die letzte funktionierende Sicherung wieder her.",
        "The file holding your collection is damaged.",
        "Please restore the last working backup via Restore backup.";

    /// A file of that name exists in the data folder, but it is not ours.
    ///
    /// Nichts wird überschrieben (docs/Architektur.md) — und der Nutzer bekommt einen
    /// Satz, mit dem er etwas anfangen kann. Vorher fiel dieser Fall unter
    /// „Migration gescheitert", und der Rat lautete, die vorherige Version zu
    /// benutzen; die half hier nicht (#110).
    DATABASE_NOT_OURS = "EBV-DB-0004", "database_not_ours",
        "Im Datenordner liegt bereits eine andere Datei mit diesem Namen.",
        "Bitte verschieben Sie „eisenbahnverwaltung.db“ aus dem Datenordner an einen anderen Ort — löschen Sie sie nicht, womöglich steht Ihre Sammlung darin. Starten Sie die Anwendung danach erneut und wählen Sie „Alte Sammlung übernehmen …“ im Menü; damit lesen Sie die Datei ein, ohne sie anzutasten. Wo der Ordner liegt, steht im README unter „Wo Ihre Daten liegen“.",
        "A different file of that name is already in the data folder.",
        "Please move eisenbahnverwaltung.db out of the data folder — do not delete it, your collection may be inside. Start the application again and choose “Take over an old collection …” from the menu; that reads the file without touching it. Where the folder is, is described in the documentation.";

    /// Die Sammlung ist verschlossen und ließ sich nicht öffnen (#400).
    DATABASE_LOCKED = "EBV-DB-0005", "database_locked",
        "Ihre Sammlung ist verschlossen und ließ sich mit dieser Eingabe nicht öffnen.",
        "Bitte prüfen Sie das Kennwort — es unterscheidet Groß- und Kleinschreibung. Wenn Sie es nicht mehr wissen, nehmen Sie einen Ihrer ausgedruckten Wiederherstellungscodes.",
        "Your collection is locked and could not be opened with this input.",
        "Please check the password — it is case-sensitive. If you no longer know it, use one of your printed recovery codes.";

    // `EBV-DB-0006` belonged to builds without collection encryption. Codes are
    // never reused, so the number stays vacant.

    /// Die Sammlung ist heil — nur neuer als diese Fassung (#478).
    ///
    /// **Nicht** `DATABASE_CORRUPT`. Dort ist die Datei kaputt und die letzte
    /// gute Sicherung die Rettung; hier ist sie in Ordnung, und dieselbe
    /// Empfehlung hieße, eine aktuelle Sammlung durch eine ältere zu ersetzen —
    /// Datenverlust als Erste-Hilfe-Rat. Für das Dateiformat des Gleisplans war
    /// dieser Unterschied schon gezogen (`EBV-PLAN-0004`); für die Sammlung,
    /// den teureren Fall, fehlte er.
    ///
    /// Zurückmigrieren ist bewusst kein Weg: `down_sql` ist ein
    /// Entwicklungswerkzeug (`db/migrations.rs`), kein Nutzerweg.
    DATABASE_FROM_THE_FUTURE = "EBV-DB-0007", "database_from_the_future",
        "Diese Sammlung stammt aus einer neueren Fassung der Eisenbahnverwaltung.",
        "Bitte installieren Sie die neuere Fassung der Eisenbahnverwaltung; damit öffnet sich Ihre Sammlung wieder wie gewohnt. Angetastet wurde sie nicht. Wollen Sie bei dieser Fassung bleiben, spielen Sie über „Sicherungen …“ die Sicherung zurück, die vor der Aktualisierung angelegt wurde — sie trägt in der Liste den Vermerk „vor einer Aktualisierung“ und ist der Stand von damals.",
        "This collection comes from a newer version of Eisenbahnverwaltung.",
        "Please install the newer version of Eisenbahnverwaltung; your collection will then open as before. It has not been touched. If you want to stay with this version, restore the backup taken before the upgrade from “Backups …” — it is listed as taken before an upgrade and holds the state from back then.";

    /// Der Datenträger ist voll (#479).
    ///
    /// **Nicht** `DATABASE_UNREACHABLE`. Dessen Empfehlung lautet „schließen Sie
    /// andere Programme" und ist für den Sperrfall richtig; bei einer vollen
    /// Platte beschäftigt sie den Nutzer, ohne ihn weiterzubringen — nach Z-5
    /// schlimmer als gar keine Empfehlung. Der Dateipfad zog diese Grenze längst
    /// (`EBV-IO-0002` nennt den Platz); der Datenbankpfad nicht.
    ///
    /// Bewusst **keine** Vorabprüfung des freien Platzes: sie wäre auf jedem
    /// System anders und zwischen Prüfung und Schreiben ohnehin überholt.
    DATABASE_DISK_FULL = "EBV-DB-0008", "database_disk_full",
        "Auf dem Datenträger ist kein Platz mehr für Ihre Sammlung.",
        "Bitte schaffen Sie Platz auf dem Datenträger — leeren Sie den Papierkorb, oder verschieben Sie große Dateien woandershin — und versuchen Sie es dann erneut. Ihr bisheriger Stand ist unverändert; nur der letzte Schritt wurde nicht gespeichert. Wo Ihre Sammlung liegt, steht in der Anleitung unter „Wo Ihre Daten liegen“.",
        "There is no space left on the disk for your collection.",
        "Please free up space on the disk — empty the wastebasket, or move large files elsewhere — and try again. Your existing data is unchanged; only the last step was not saved. The documentation shows where your collection is stored.";

    /// The picked file is neither CSV nor XLSX.
    IMPORT_FORMAT_UNKNOWN = "EBV-IMP-0001", "import_format_unknown",
        "Diese Datei kann nicht eingelesen werden.",
        "Bitte wählen Sie eine CSV- oder Excel-Datei (.csv oder .xlsx) aus.",
        "This file cannot be read.",
        "Please choose a CSV or Excel file (.csv or .xlsx).";

    /// The file exists but its contents make no sense as a table.
    IMPORT_FILE_UNREADABLE = "EBV-IMP-0002", "import_file_unreadable",
        "Die Datei ließ sich nicht als Tabelle lesen.",
        "Bitte prüfen Sie, ob die Datei vollständig ist und sich in Excel öffnen lässt. Speichern Sie sie gegebenenfalls neu.",
        "The file could not be read as a table.",
        "Please check that the file is complete and that it opens in Excel.";

    /// The mapping points at a field that does not exist.
    IMPORT_FIELD_UNKNOWN = "EBV-IMP-0003", "import_field_unknown",
        "Die Zuordnung verweist auf ein unbekanntes Feld.",
        "Bitte wählen Sie für jede Spalte eines der angebotenen Felder aus.",
        "The mapping refers to a field that does not exist.",
        "Please pick one of the offered fields for every column.";

    /// Nothing maps to the name, so no record could be identified.
    IMPORT_NAME_UNMAPPED = "EBV-IMP-0004", "import_name_unmapped",
        "Ohne eine Spalte für die Bezeichnung lässt sich nichts einlesen.",
        "Bitte ordnen Sie eine Spalte dem Feld „Bezeichnung“ zu. Ohne sie hätten die Datensätze keinen Namen.",
        "Without a column for the name, nothing can be imported.",
        "Please map a column to the name field. Without it the records would have no name.";

    /// A file the app expected to read is missing or unreadable.
    FILE_NOT_READABLE = "EBV-IO-0001", "file_not_readable",
        "Die Datei konnte nicht gelesen werden.",
        "Bitte prüfen Sie, ob die Datei noch am gewählten Ort liegt und ob Sie darauf zugreifen dürfen.",
        "The file could not be read.",
        "Please check that the file is still where you chose it and that you are allowed to open it.";

    /// Writing failed: permissions, a full disk, or a locked file.
    FILE_NOT_WRITABLE = "EBV-IO-0002", "file_not_writable",
        "Die Datei konnte nicht gespeichert werden.",
        "Bitte prüfen Sie, ob auf Ihrer Festplatte noch Platz frei ist und ob Sie in den gewählten Ordner schreiben dürfen.",
        "The file could not be saved.",
        "Please check that there is still space on your disk and that you are allowed to write to that folder.";

    /// A path pointed outside the managed data directory — traversal, a symlink
    /// escape, or a zip entry with `..` in it (Z-9).
    PATH_OUTSIDE_DATA_DIRECTORY = "EBV-IO-0003", "path_outside_data_directory",
        "Die Datei liegt außerhalb des Datenordners und wurde nicht übernommen.",
        "Bitte wählen Sie eine Datei aus Ihrem eigenen Ordner aus. Stammt sie aus einer Sicherung, verwenden Sie „Sicherung wiederherstellen“.",
        "The file lies outside the data folder and was not taken over.",
        "Please choose a file from your own folder. If it comes from elsewhere, copy it there first.";

    /// Eine Datei, die zu groß ist, um sie in den Speicher zu lesen (#227).
    IMPORT_FILE_TOO_LARGE = "EBV-IO-0004", "import_file_too_large",
        "Diese Datei ist zu groß zum Einlesen.",
        "Teilen Sie die Tabelle in mehrere Dateien auf, oder entfernen Sie Spalten, die Sie nicht brauchen. Die Grenze liegt bei 256 MB.",
        "This file is too large to import.",
        "Split the table into several files, or remove columns you do not need. The limit is 256 MB.";

    /// Eine Datei, die gar kein Text ist (#227, #593).
    IMPORT_NOT_TEXT = "EBV-IO-0005", "import_not_text",
        "Diese Datei enthält keine lesbare Tabelle.",
        "Bitte wählen Sie eine CSV- oder Excel-Datei. Stammt die Tabelle aus Numbers oder einem anderen Programm, speichern Sie sie dort zuerst über „Exportieren“ als CSV oder Excel.",
        "This file does not contain a readable table.",
        "Please choose a CSV or Excel file. If the table comes from Numbers or another application, first use “Export” there to save it as CSV or Excel.";

    /// Zwei Spalten, die auf dasselbe Feld zeigen (#227).
    IMPORT_FIELD_TWICE = "EBV-IO-0006", "import_field_twice",
        "Zwei Spalten sollen in dasselbe Feld.",
        "Bitte ordnen Sie jedem Feld höchstens eine Spalte zu. Sonst entscheidet die Reihenfolge der Spalten darüber, welcher Wert übrig bleibt.",
        "Two columns are mapped to the same field.",
        "Please map at most one column to each field. Otherwise the order of the columns decides which value survives.";

    /// A record id that no longer exists — usually a stale window or a record
    /// deleted in another view.
    ITEM_NOT_FOUND = "EBV-ITEM-0001", "item_not_found",
        "Der Datensatz wurde nicht gefunden.",
        "Er wurde vermutlich zwischenzeitlich gelöscht. Bitte wählen Sie einen anderen Datensatz aus der Trefferliste.",
        "The record was not found.",
        "It was probably deleted in the meantime. Please choose a different record.";

    /// Every record needs something to find it by.
    ITEM_NAME_EMPTY = "EBV-ITEM-0002", "item_name_empty",
        "Der Datensatz braucht eine Bezeichnung.",
        "Bitte tragen Sie ein, um welches Modell es sich handelt — zum Beispiel „BR 01 Dampflok“.",
        "The record needs a name.",
        "Please enter which model this is — for example BR 01 1102.";

    /// Only the three known working areas exist.
    ITEM_AREA_UNKNOWN = "EBV-ITEM-0003", "item_area_unknown",
        "Der gewählte Bereich ist nicht bekannt.",
        "Bitte wählen Sie „Sammlung“, „Suchliste“ oder „Verkäufe“.",
        "The chosen area is not known.",
        "Please choose collection, wanted list or sales.";

    /// A number field received something that is not a number.
    ITEM_NUMBER_INVALID = "EBV-ITEM-0004", "item_number_invalid",
        "Der eingegebene Wert ist keine gültige Zahl.",
        "Bitte geben Sie eine Zahl ein, zum Beispiel 249,90 für einen Preis oder 1938 für ein Baujahr.",
        "The value entered is not a valid number.",
        "Please enter a number, for example 249.90 for a price or 1998 for a year.";

    /// Restoring something that is not in the trash.
    ITEM_NOT_IN_TRASH = "EBV-ITEM-0005", "item_not_in_trash",
        "Dieser Datensatz liegt nicht im Papierkorb.",
        "Er ist bereits in Ihrer Sammlung vorhanden und muss nicht wiederhergestellt werden.",
        "This record is not in the trash.",
        "It is already in your collection and does not need restoring.";

    /// Eine Zahl, die es so nicht geben kann (#259).
    ITEM_VALUE_OUT_OF_RANGE = "EBV-ITEM-0006", "item_value_out_of_range",
        "Einer der Werte kann so nicht stimmen.",
        "Preise, Maße und Gewichte können nicht negativ sein, und ein Baujahr liegt zwischen 1800 und heute. Bitte prüfen Sie das im Fehlertext genannte Feld.",
        "One of the values cannot be right.",
        "Prices, dimensions and weights cannot be negative, and a year of construction lies between 1800 and today. Please check the field named in the message.";

    /// Eine Anlage, die es nicht mehr gibt — meist eine veraltete Anlagenliste.
    ///
    /// Bis 1.4.6 borgte sich `services::layout` die Codes der Züge. Wer eine
    /// gelöschte Anlage öffnete, las „Der Zug wurde nicht gefunden" und die
    /// Empfehlung, einen anderen Zug aus der **Zugliste** zu wählen — er hatte
    /// keinen Zug angefasst (#434). Ein geborgter Code schickt den Nutzer an
    /// die falsche Stelle und den Leser des Fehlerkatalogs gleich mit.
    LAYOUT_NOT_FOUND = "EBV-LAYOUT-0001", "layout_not_found",
        "Diese Anlage gibt es nicht mehr.",
        "Sie wurde vermutlich zwischenzeitlich entfernt. Bitte wählen Sie eine andere aus der Liste der Anlagen.",
        "This layout no longer exists.",
        "It was probably removed in the meantime. Please choose a different one from the list of layouts.";

    /// Eine Anlage ohne Namen steht in der Liste als leere Zeile.
    LAYOUT_NAME_EMPTY = "EBV-LAYOUT-0002", "layout_name_empty",
        "Die Anlage braucht einen Namen.",
        "Bitte geben Sie einen Namen ein, unter dem Sie diese Anlage wiederfinden — zum Beispiel „Kellerbahn“.",
        "The layout needs a name.",
        "Please enter a name you will recognise this layout by.";

    /// Eine Anlage ordnet nur Stücke aus ihrer eigenen Sammlung.
    ///
    /// Sonst zeigt sie Stücke, die die offene Sammlung nicht enthält — und
    /// bricht, sobald jemand die andere löscht.
    LAYOUT_ITEM_FOREIGN_COLLECTION = "EBV-LAYOUT-0003", "layout_item_foreign_collection",
        "Der Datensatz gehört zu einer anderen Sammlung.",
        "Eine Anlage kann nur Stücke aus ihrer eigenen Sammlung führen. Bitte verschieben Sie den Datensatz zuerst in diese Sammlung.",
        "The record belongs to a different collection.",
        "A layout can only hold pieces from its own collection. Please move the record first.";

    /// Null Stück sind keine Zuordnung.
    ///
    /// Vorher hob `menge.max(1)` jede Zahl unter eins stillschweigend auf eins.
    /// Wer über die Schnittstelle 0 schickte, bekam 1 gebucht und erfuhr es
    /// nicht (#435).
    LAYOUT_QUANTITY_INVALID = "EBV-LAYOUT-0004", "layout_quantity_invalid",
        "Die Anzahl muss mindestens eins sein.",
        "Bitte geben Sie an, wie viele Stücke dieser Art zu der Anlage gehören. Wollen Sie die Zuordnung loswerden, lösen Sie sie stattdessen.",
        "The quantity must be at least one.",
        "Please state how many pieces of this kind belong to the layout. To get rid of the assignment, detach it instead.";

    /// Berichtigen, was nicht dasteht.
    ///
    /// Ohne diesen Fehler legte ein Berichtigen mit der falschen Rolle
    /// stillschweigend eine **neue** Zeile an — und der Nutzer sähe zwei, wo er
    /// eine ändern wollte.
    LAYOUT_ENTRY_NOT_FOUND = "EBV-LAYOUT-0005", "layout_entry_not_found",
        "Diese Zuordnung gibt es in der Anlage nicht.",
        "Die Anzeige ist vermutlich nicht mehr aktuell. Bitte öffnen Sie die Anlage erneut und versuchen Sie es noch einmal.",
        "This assignment does not exist in the layout.",
        "The display is probably out of date. Please open the layout again and try once more.";

    /// A spare part nobody can identify in the list is no help at all.
    MAINTENANCE_SPARE_PART_NAME_EMPTY = "EBV-MAINT-0001", "spare_part_name_empty",
        "Das Ersatzteil braucht eine Bezeichnung.",
        "Bitte tragen Sie ein, um welches Teil es sich handelt — zum Beispiel „Haftreifen“ oder „Kupplung“.",
        "The spare part needs a name.",
        "Please enter which part this is — for example traction tyres.";

    /// The part is gone, or it belongs to a different record. Both mean the
    /// screen the user is looking at is no longer current.
    MAINTENANCE_SPARE_PART_NOT_FOUND = "EBV-MAINT-0002", "spare_part_not_found",
        "Das Ersatzteil wurde nicht gefunden.",
        "Es gehört nicht zu diesem Datensatz oder wurde zwischenzeitlich entfernt. Bitte wählen Sie ein Ersatzteil aus der Liste aus.",
        "The spare part was not found.",
        "It does not belong to this record, or it was removed in the meantime.";

    /// Zero or fewer pieces is not a quantity, it is a deletion.
    MAINTENANCE_QUANTITY_INVALID = "EBV-MAINT-0003", "spare_part_quantity_invalid",
        "Die Menge muss mindestens 1 betragen.",
        "Bitte geben Sie an, wie viele Stück Sie besitzen. Haben Sie keines mehr, entfernen Sie den Eintrag ganz.",
        "The quantity must be at least 1.",
        "Please state how many you own. If you have none left, remove the entry instead.";

    /// Every entry says what kind of work it was.
    MAINTENANCE_EVENT_TYPE_EMPTY = "EBV-MAINT-0004", "maintenance_event_type_empty",
        "Die Art des Eintrags fehlt.",
        "Bitte wählen Sie „Wartung“, „Umbau“, „Reparatur“ oder „Reinigung“ — oder schreiben Sie Ihre eigene Bezeichnung hinein.",
        "The kind of entry is missing.",
        "Please choose maintenance, conversion, repair or cleaning — or enter your own.";

    /// Without a title the history is a list of dates.
    MAINTENANCE_TITLE_EMPTY = "EBV-MAINT-0005", "maintenance_title_empty",
        "Der Eintrag braucht eine Überschrift.",
        "Bitte tragen Sie kurz ein, was Sie gemacht haben — zum Beispiel „Getriebe gefettet“.",
        "The entry needs a heading.",
        "Please note briefly what you did — for example greased the gearbox.";

    /// Same reasoning as `EBV-MAINT-0002`, for the service history.
    MAINTENANCE_EVENT_NOT_FOUND = "EBV-MAINT-0006", "maintenance_event_not_found",
        "Der Wartungseintrag wurde nicht gefunden.",
        "Er gehört nicht zu diesem Datensatz oder wurde zwischenzeitlich entfernt. Bitte wählen Sie einen Eintrag aus der Liste aus.",
        "The maintenance entry was not found.",
        "It does not belong to this record, or it was removed in the meantime.";

    /// A negative amount would quietly reduce the total spent on a model.
    MAINTENANCE_COST_INVALID = "EBV-MAINT-0007", "maintenance_cost_invalid",
        "Die Kosten dürfen nicht negativ sein.",
        "Bitte geben Sie den Betrag ohne Minuszeichen ein, zum Beispiel 12,50 für zwölf Euro fünfzig.",
        "The cost must not be negative.",
        "Please enter the amount without a minus sign, for example 12.50.";

    /// Negative operating hours would make the interval unreadable (#273).
    MAINTENANCE_HOURS_INVALID = "EBV-MAINT-0008", "maintenance_hours_invalid",
        "Die Betriebsstunden dürfen nicht negativ sein.",
        "Bitte tragen Sie die Stunden ohne Minuszeichen ein — den Stand, den das Modell bei dieser Wartung hatte.",
        "The operating hours must not be negative.",
        "Please enter the hours without a minus sign — the reading the model had at this service.";

    /// A file the user picked is not an image or a document type we can show.
    MEDIA_TYPE_UNSUPPORTED = "EBV-MEDIA-0001", "media_type_unsupported",
        "Diese Datei kann nicht übernommen werden.",
        "Bitte wählen Sie ein Bild (JPEG, PNG, GIF, WebP, HEIC) oder ein Dokument (PDF, Text, Word, Excel) aus.",
        "This file cannot be attached.",
        "Please choose an image (JPEG, PNG, GIF, WebP, HEIC) or a PDF document.";

    /// The picked file is larger than the limit.
    MEDIA_TOO_LARGE = "EBV-MEDIA-0002", "media_too_large",
        "Die Datei ist zu groß und wurde nicht übernommen.",
        "Bitte verkleinern Sie das Bild oder wählen Sie eine kleinere Datei. Erlaubt sind bis zu 50 MB.",
        "The file is too large and was not attached.",
        "Please shrink the image or choose a smaller file.";

    /// The stored file is gone — the user moved or deleted the data folder.
    MEDIA_FILE_MISSING = "EBV-MEDIA-0003", "media_file_missing",
        "Die hinterlegte Datei ist nicht mehr auffindbar.",
        "Bitte hängen Sie die Datei erneut an. Falls Sie eine Sicherung haben, stellen Sie diese wieder her.",
        "The stored file can no longer be found.",
        "Please attach the file again. If you have a backup, you can restore it from there.";

    /// A media entry id that no longer exists.
    MEDIA_NOT_FOUND = "EBV-MEDIA-0004", "media_not_found",
        "Der Anhang wurde nicht gefunden.",
        "Er wurde vermutlich zwischenzeitlich entfernt. Bitte laden Sie den Datensatz neu.",
        "The attachment was not found.",
        "It was probably removed in the meantime. Please reload the record.";

    /// Der eingegebene Einmalcode stimmt nicht (#362).
    MFA_CODE_WRONG = "EBV-MFA-0001", "mfa_code_wrong",
        "Dieser Code stimmt nicht.",
        "Bitte sehen Sie in Ihrer Authenticator-App nach dem aktuellen Code. Er wechselt alle dreißig Sekunden.",
        "This code is not correct.",
        "Please check your authenticator app for the current code. It changes every thirty seconds.";

    /// Zu viele Fehlversuche hintereinander (#362).
    MFA_TOO_MANY_TRIES = "EBV-MFA-0002", "mfa_too_many_tries",
        "Es gab zu viele Fehlversuche hintereinander.",
        "Bitte warten Sie einen Augenblick und versuchen Sie es dann erneut, oder verwenden Sie einen Ihrer Wiederherstellungscodes.",
        "There were too many failed attempts in a row.",
        "Please wait a moment and try again, or use one of your recovery codes.";

    /// Es gibt schon einen zweiten Faktor für dieses Profil (#362).
    MFA_ALREADY_ON = "EBV-MFA-0003", "mfa_already_on",
        "Für dieses Profil gibt es bereits einen zweiten Faktor.",
        "Bitte schalten Sie den alten zuerst aus — dafür brauchen Sie einen Code aus Ihrer bisherigen Authenticator-App.",
        "This profile already has a second factor.",
        "Please switch off the existing one first — for that you need a code from your current authenticator app.";

    /// Ein Gleisstück, das es im Plan nicht (mehr) gibt (#443).
    PLAN_SEGMENT_NOT_FOUND = "EBV-PLAN-0001", "plan_segment_not_found",
        "Dieses Gleisstück gibt es im Plan nicht mehr.",
        "Die Zeichnung ist vermutlich nicht mehr aktuell. Bitte öffnen Sie die Anlage erneut und versuchen Sie es noch einmal.",
        "This track piece no longer exists in the plan.",
        "The drawing is probably out of date. Please open the layout again and try once more.";

    /// Ein Plan zeigt nur Stücke aus der Sammlung seiner Anlage.
    ///
    /// Dieselbe Grenze wie bei den Anlagen selbst: sonst zeigt die Zeichnung
    /// ein Stück, das die offene Sammlung nicht enthält.
    PLAN_ITEM_FOREIGN_COLLECTION = "EBV-PLAN-0002", "plan_item_foreign_collection",
        "Der Datensatz gehört zu einer anderen Sammlung.",
        "Ein Gleisplan kann nur Stücke aus der Sammlung seiner Anlage zeigen. Bitte verschieben Sie den Datensatz zuerst in diese Sammlung.",
        "The record belongs to a different collection.",
        "A track plan can only show pieces from the collection of its layout. Please move the record first.";

    /// Die Plandatei ist nicht zu lesen (#445).
    ///
    /// Der Fehlertext des JSON-Lesers nennt Zeile, Spalte und erwartete
    /// Zeichen. Für den Nutzer, den diese Anwendung meint, ist das kein Satz.
    PLAN_FILE_UNREADABLE = "EBV-PLAN-0003", "plan_file_unreadable",
        "Diese Datei ist kein lesbarer Gleisplan.",
        "Bitte wählen Sie eine Datei, die die Eisenbahnverwaltung geschrieben hat. Ihr Name endet auf .ebvgleis.",
        "This file is not a readable track plan.",
        "Please choose a file written by Eisenbahnverwaltung. Its name ends in .ebvgleis.";

    /// Die Datei stammt aus einer neueren Fassung.
    ///
    /// Sie halb zu lesen wäre der schlechtere Tausch: der Nutzer sähe einen
    /// Plan, der anders aussieht als der, den er weggeschrieben hat.
    PLAN_FILE_VERSION = "EBV-PLAN-0004", "plan_file_version",
        "Diese Datei stammt aus einer neueren Fassung der Eisenbahnverwaltung.",
        "Bitte aktualisieren Sie die Anwendung. Eine Datei halb einzulesen wäre schlimmer, als sie abzuweisen — der Plan sähe danach anders aus, als er gemeint war.",
        "This file comes from a newer version of Eisenbahnverwaltung.",
        "Please update the application. Reading the file halfway would be worse than refusing it — the plan would end up different from what was meant.";

    /// Die Datei ist zu groß (Z-9).
    PLAN_FILE_TOO_LARGE = "EBV-PLAN-0005", "plan_file_too_large",
        "Diese Datei ist zu groß für einen Gleisplan.",
        "Ein Gleisplan ist auch bei mehreren hundert Gleisstücken nur wenige hundert Kilobyte groß. Bitte prüfen Sie, ob Sie die richtige Datei gewählt haben.",
        "This file is too large for a track plan.",
        "Even with several hundred track pieces a plan is only a few hundred kilobytes. Please check that you picked the right file.";

    /// An ein Ende ansetzen, das dieses Stück nicht hat (#466).
    ///
    /// **Drei Auslöser, ein Code** — und bis zur Nachlese von #490 eine
    /// Empfehlung, die nur für einen davon stimmte. Sie riet stets, zu prüfen,
    /// ob wirklich der Abzweig einer Weiche gemeint sei; derselbe Code trifft
    /// aber auch das Ende hinter einem Prellbock und jede Nummer, die es gar
    /// nicht gibt. Wer einen Prellbock vor sich hat und nach einer Weiche
    /// sucht, sucht das Falsche.
    ///
    /// Getrennt werden die Fälle trotzdem nicht: Für den Nutzer ist es
    /// **eine** Sache — an dieser Stelle geht es nicht weiter —, und die
    /// Empfehlung ist in allen drei Fällen dieselbe: nimm ein Ende, das die
    /// Zeichnung als offen ausweist. Drei Codes wären drei Einträge im
    /// Verzeichnis für einen einzigen Handgriff.
    PLAN_END_NOT_FOUND = "EBV-PLAN-0006", "plan_end_not_found",
        "Dieses Gleisstück hat dort kein Ende.",
        "Jedes Stück hat einen Anfang, ein Ende vorn hat jedes außer einem Prellbock, und einen Abzweig hat nur eine Weiche. Bitte wählen Sie ein Ende, das die Zeichnung als offen zeigt — sie markiert die freien Enden mit gestrichelten Kreisen.",
        "This track piece has no end there.",
        "Every piece has a beginning, every piece except a buffer stop has a far end, and only a turnout has a diverging route. Please choose an end that the drawing shows as open — it marks the free ends with dashed circles.";

    /// Ein Bogen über den vollen Kreis (#466).
    ///
    /// Es gibt kein Gleisstück, das sich einmal ganz herumbiegt — und die
    /// Zeichenfläche kann es nicht darstellen: ein einzelner Bogen endet dann
    /// an seinem Anfang und wird unsichtbar.
    PLAN_ANGLE_OUT_OF_RANGE = "EBV-PLAN-0007", "plan_angle_out_of_range",
        "Ein Bogen kann sich nicht einmal ganz herumbiegen.",
        "Bitte geben Sie einen Winkel zwischen −359 und 359 Grad ein. Einen vollen Kreis legen Sie aus mehreren Bögen — zwölf zu 30 Grad zum Beispiel.",
        "A curve cannot bend all the way round.",
        "Please enter an angle between −359 and 359 degrees. A full circle is laid from several curves — twelve of 30 degrees, for instance.";

    /// Es gibt keinen Schritt mehr, den man zurücknehmen könnte (#497).
    PLAN_NOTHING_TO_UNDO = "EBV-PLAN-0008", "plan_nothing_to_undo",
        "An diesem Gleisplan gibt es nichts mehr zurückzunehmen.",
        "Sie sind am Anfang dessen angelangt, woran sich die Anwendung erinnert. Wie weit sie zurückreicht, steht in der Hilfe unter „Der Gleisplan“.",
        "There is nothing left to undo in this track plan.",
        "You have reached the beginning of what the application remembers. How far back that goes is described in the help under “The track plan”.";

    /// Es gibt keinen Schritt mehr, den man wiederholen könnte (#497).
    PLAN_NOTHING_TO_REDO = "EBV-PLAN-0009", "plan_nothing_to_redo",
        "An diesem Gleisplan gibt es nichts zu wiederholen.",
        "Wiederholen lässt sich nur, was Sie vorher zurückgenommen haben. Sobald Sie etwas Neues am Plan ändern, gilt der Weg nach vorn nicht mehr.",
        "There is nothing to redo in this track plan.",
        "Only what you have undone can be redone. As soon as you change the plan again, the way forward no longer applies.";

    /// Ein gemerkter Stand ist nicht mehr zu lesen (#497).
    ///
    /// Der Plan selbst ist davon unberührt — nur der Weg zurück ist es. Das
    /// gehört gesagt, damit niemand um seine Zeichnung fürchtet.
    PLAN_MEMORY_UNREADABLE = "EBV-PLAN-0010", "plan_memory_unreadable",
        "Der gemerkte Stand dieses Gleisplans ist nicht mehr lesbar.",
        "Ihre Zeichnung ist unversehrt — nur der Schritt zurück ist verloren. Bitte arbeiten Sie normal weiter; ab der nächsten Änderung merkt sich die Anwendung wieder alles.",
        "The remembered state of this track plan can no longer be read.",
        "Your drawing is intact — only the step back is lost. Please carry on as usual; from your next change onwards the application remembers everything again.";

    /// **Der Schutz, den die Maske nicht leisten kann** (#492).
    ///
    /// „Ansetzen an" bietet nur offene Enden an — aber die lokale Schnittstelle
    /// und MCP gehen am Formular vorbei. Ohne diese Prüfung läge dort ein Stück
    /// auf dem anderen, und die Zeichnung zeigte beide übereinander, ohne dass
    /// etwas darauf hinwiese.
    PLAN_END_OCCUPIED = "EBV-PLAN-0011", "plan_end_occupied",
        "An diesem Ende liegt schon ein Gleisstück.",
        "Bitte wählen Sie ein offenes Ende. Welche Enden noch frei sind, zeigt die Zeichnung als gestrichelte Kreise und die Auswahl „Ansetzen an“ als Liste.",
        "There is already a track piece at this end.",
        "Please choose an open end. The drawing marks the free ends with dashed circles, and the „attach to“ list shows them all.";

    /// Beide Enden gehören demselben Gleisstück (#495).
    ///
    /// Ein Schluss verbindet zwei Stücke. Was hier gemeint war, ist fast immer
    /// ein Vergriff in der Liste — und ihn stillschweigend zu rechnen ergäbe
    /// eine Schleife aus zwei Stücken, die niemand so gelegt hätte.
    PLAN_CLOSE_SAME_SEGMENT = "EBV-PLAN-0012", "plan_close_same_segment",
        "Ein Gleisstück lässt sich nicht mit sich selbst verbinden.",
        "Bitte wählen Sie zwei Enden, die zu verschiedenen Gleisstücken gehören. Welche Enden noch offen sind, zeigt die Zeichnung als gestrichelte Kreise.",
        "A track piece cannot be joined to itself.",
        "Please choose two ends that belong to different track pieces. The drawing marks the ends that are still open with dashed circles.";

    /// Zwischen diesen beiden Enden liegt kein Flexstück (#495).
    ///
    /// **Gesagt und nicht geraten.** Ein Bogen ist durch Anfangspunkt,
    /// Anfangsrichtung und Endpunkt schon festgelegt; seine Endrichtung folgt
    /// daraus und lässt sich nicht nachträglich passend machen. Trifft sie das
    /// andere Ende nicht, gibt es dort kein Stück — und eines zu legen, das
    /// sich um zehn Grad verbiegen müsste, hieße dem Nutzer eine Zeichnung zu
    /// geben, die seine Anlage nicht ist.
    PLAN_CLOSE_IMPOSSIBLE = "EBV-PLAN-0013", "plan_close_impossible",
        "Zwischen diese beiden Enden passt kein Flexgleis.",
        "Die beiden Enden liegen so zueinander, dass kein einzelnes Stück sie verbinden kann — meist zeigen sie voneinander weg. Bitte setzen Sie an eines der Enden noch ein Gleisstück an und versuchen Sie es dann erneut.",
        "No flexible track fits between these two ends.",
        "The two ends lie in a way that no single piece can join — usually they point away from each other. Please attach another track piece to one of the ends and try again.";

    /// Eine Beschriftung, die kein Schild mehr ist (#494).
    ///
    /// Sie steht später als Text in der Zeichnung. Ohne Schranke schriebe
    /// jemand einen Absatz über seinen Plan — und die Zeichnung wäre unter der
    /// Beschriftung nicht mehr zu sehen.
    PLAN_LABEL_TOO_LONG = "EBV-PLAN-0014", "plan_label_too_long",
        "Diese Beschriftung ist zu lang für ein Gleisstück.",
        "Bitte fassen Sie sich kürzer — höchstens 60 Zeichen. „Bahnhof Nord“ oder „Abstellgruppe“ ist gemeint, kein ganzer Satz.",
        "This label is too long for a track piece.",
        "Please keep it short — 60 characters at most. Something like “North station” or “Sidings” is meant, not a whole sentence.";

    /// Steuerzeichen in einer Beschriftung (#494).
    ///
    /// Ein Zeilenumbruch stünde in der Zeichnung als Kästchen und zerrisse in
    /// der Stückliste die Zeile. Abgewiesen und nicht stillschweigend entfernt:
    /// Eine Eingabe, die anders wieder herauskommt, als sie hineinging, ist
    /// eine Überraschung.
    PLAN_LABEL_INVALID = "EBV-PLAN-0015", "plan_label_invalid",
        "Diese Beschriftung enthält Zeichen, die nicht auf ein Schild gehören.",
        "Bitte schreiben Sie die Beschriftung in einer Zeile, ohne Zeilenumbruch und ohne Tabulator.",
        "This label contains characters that do not belong on a sign.",
        "Please write the label on a single line, without line breaks or tabs.";

    /// An diesem Stück hängen noch andere (#496).
    ///
    /// **Gesagt und nicht getan.** Ein Verschieben, das die Kette zerreißt,
    /// ohne es anzukündigen, ist schlimmer als kein Verschieben: der Nutzer
    /// sieht den Bruch erst, wenn er die nächste Stelle sucht.
    PLAN_CHAIN_ATTACHED = "EBV-PLAN-0016", "plan_chain_attached",
        "An diesem Gleisstück hängen noch weitere.",
        "Bitte entscheiden Sie, ob die angehängten Stücke mitgehen sollen. Wenn nicht, entfernen Sie sie zuerst — sonst bliebe die Zeichnung an dieser Stelle offen.",
        "There are further track pieces attached to this one.",
        "Please decide whether the attached pieces should come along. If not, remove them first — otherwise the drawing would be left open at this point.";

    /// Das Ziel würde selbst mitgehen (#496).
    PLAN_MOVE_INTO_CHAIN = "EBV-PLAN-0017", "plan_move_into_chain",
        "Dieses Ziel hängt selbst an dem Gleisstück, das verschoben werden soll.",
        "Ein Stück kann nicht an etwas angesetzt werden, das es hinter sich herzieht. Bitte wählen Sie ein offenes Ende, das nicht am verschobenen Stück hängt.",
        "This target is itself attached to the track piece that is to be moved.",
        "A piece cannot be attached to something it drags along with it. Please choose an open end that is not attached to the moved piece.";

    /// Das Stück liegt in einem geschlossenen Kreis (#496).
    ///
    /// Ein Kreis hat kein loses Ende. Nähme man ein Stück heraus und legte es
    /// woanders hin, bliebe es zugleich an seinem alten Nachbarn hängen — zwei
    /// Stücke lägen übereinander, und die Zeichnung sähe aus wie eines.
    PLAN_SEGMENT_IN_CIRCUIT = "EBV-PLAN-0018", "plan_segment_in_circuit",
        "Dieses Gleisstück liegt in einem geschlossenen Kreis.",
        "In einem Kreis hängt jedes Stück an beiden Seiten. Bitte entfernen Sie zuerst ein Stück des Kreises — danach lässt sich der Rest verschieben und umbauen.",
        "This track piece lies in a closed circuit.",
        "In a circuit every piece is attached on both sides. Please remove one piece of the circuit first — after that the rest can be moved and rebuilt.";

    /// Die neue Bauform hat dort kein Ende mehr (#496).
    PLAN_END_WOULD_VANISH = "EBV-PLAN-0019", "plan_end_would_vanish",
        "Die neue Bauform hat dort kein Ende, an dem etwas hängen könnte.",
        "Ein Prellbock schließt ab, und nur eine Weiche hat einen Abzweig. Bitte entfernen Sie zuerst, was an diesem Ende hängt, oder wählen Sie eine Bauform, die es behält.",
        "The new shape has no end there for anything to attach to.",
        "A buffer stop closes the track, and only a turnout has a diverging route. Please first remove what is attached at that end, or choose a shape that keeps it.";

    /// Der Anhang hat sich seit der Rückfrage geändert (#496, Nachlese).
    ///
    /// **Erst sehen, dann tun — und zwar dasselbe.** Bis dahin war die Zusage
    /// „die angehängten Stücke gehen mit" ein bloßes Ja, das an nichts hing:
    /// Der Kern rechnete den Anhang beim Ausführen neu und prüfte nur, ob das Ja
    /// dastand. Verlängerte ein anderer Schreiber die Kette zwischen Rückfrage
    /// und Bestätigung — die lokale Schnittstelle, ein zweites Fenster —, bewegte
    /// die alte Zusage auch die neu hinzugekommenen Stücke. Der Nutzer hatte
    /// „3 Stücke gehen mit" gelesen und sieben verschoben.
    ///
    /// Die Zusage nennt seitdem die Stücke, die in der Rückfrage standen. Stimmt
    /// sie nicht mehr, wird abgewiesen statt geraten.
    PLAN_CHAIN_CHANGED = "EBV-PLAN-0020", "plan_chain_changed",
        "An diesem Gleisstück hängt inzwischen etwas anderes.",
        "Zwischen der Rückfrage und Ihrer Bestätigung hat sich die Zeichnung geändert. Bitte sehen Sie noch einmal hin — die Anwendung zeigt Ihnen dann, welche Stücke jetzt mitgingen — und lösen Sie den Vorgang danach erneut aus.",
        "Something else is attached to this track piece now.",
        "The drawing changed between the prompt and your confirmation. Please take another look — the application will show you which pieces would come along now — and then start the operation again.";

    /// The marked pieces do not form one line a gradient could run along (#593).
    PLAN_NO_PATH = "EBV-PLAN-0021", "plan_no_path",
        "Die markierten Stücke bilden keine zusammenhängende Strecke.",
        "Bitte markieren Sie Stücke, die lückenlos aneinanderliegen, und lassen Sie Abzweige weg. Für eine ebene Fläche geben Sie am Anfang und am Ende dieselbe Höhe an.",
        "The selected pieces do not form one continuous line.",
        "Please select pieces that join up without gaps and leave out branches. For a level area, enter the same height at the start and at the end.";

    /// A size or height nobody could build (#593).
    PLAN_VALUE_OUT_OF_RANGE = "EBV-PLAN-0022", "plan_value_out_of_range",
        "Diese Größe passt auf keine Anlage.",
        "Bitte geben Sie ein Maß in Millimetern ein: Flächen von 10 bis 50 000 mm, Längen und Radien bis 50 000 mm, Höhen von −2 000 bis 5 000 mm.",
        "This size does not fit on any layout.",
        "Please enter a dimension in millimetres: areas from 10 to 50,000 mm, lengths and radii up to 50,000 mm, heights from −2,000 to 5,000 mm.";

    /// The piece is held on more than one side (#593).
    PLAN_TURN_FIXED = "EBV-PLAN-0023", "plan_turn_fixed",
        "Das Stück ist an mehreren Seiten verbunden und lässt sich so nicht wenden.",
        "Bitte lösen Sie es zuerst: ziehen Sie es an eine freie Stelle, wenden Sie es dort und setzen Sie es wieder an.",
        "The piece is joined on more than one side and cannot be turned like this.",
        "Please detach it first: drag it to a free spot, turn it there and join it again.";

    /// The article is not part of any track system (#593).
    PLAN_ARTICLE_UNKNOWN = "EBV-PLAN-0024", "plan_article_unknown",
        "Dieses Gleisstück kennt die Anwendung nicht.",
        "Bitte wählen Sie das Stück aus der Gleisliste, oder geben Sie seine Maße selbst ein.",
        "The application does not know this track piece.",
        "Please choose the piece from the track list, or enter its dimensions yourself.";

    /// Es gibt schon ein Profil dieses Namens (#361).
    PROFILE_NAME_TAKEN = "EBV-PROF-0001", "profile_name_taken",
        "Ein Profil mit diesem Namen gibt es bereits.",
        "Bitte wählen Sie einen anderen Namen — etwa mit einem Zusatz, der beide unterscheidet.",
        "A profile with this name already exists.",
        "Please choose a different name — for instance with an addition that tells the two apart.";

    /// Aus dem Namen ließ sich keine Kennung bilden (#361).
    PROFILE_NAME_EMPTY = "EBV-PROF-0002", "profile_name_empty",
        "Aus diesem Namen lässt sich kein Profil bilden.",
        "Bitte verwenden Sie mindestens einen Buchstaben oder eine Ziffer, zum Beispiel „Vater“.",
        "No profile can be formed from this name.",
        "Please use at least one letter or digit, for example “Father”.";

    /// Das gewählte Profil steht nicht in der Liste (#361).
    PROFILE_UNKNOWN = "EBV-PROF-0003", "profile_unknown",
        "Dieses Profil gibt es nicht mehr.",
        "Bitte wählen Sie eines aus der Liste oder legen Sie ein neues an.",
        "This profile no longer exists.",
        "Please choose one from the list or create a new one.";

    /// Das Profil ist noch nicht aufgeschlossen (#362).
    PROFILE_LOCKED = "EBV-PROF-0004", "profile_locked",
        "Dieses Profil ist noch verschlossen.",
        "Bitte geben Sie den Code aus Ihrer Authenticator-App ein, um es zu öffnen.",
        "This profile is still locked.",
        "Please enter the code from your authenticator app to open it.";

    /// Das gemerkte Profil stand beim Start nicht mehr in der Liste (#489).
    ///
    /// Der Start läuft dann im Ordner **ohne** Profil weiter — richtig so, denn
    /// eine Anwendung, die deswegen gar nicht aufginge, hilft niemandem. Nur
    /// sieht der Nutzer dann eine fremde Sammlung und hält sie für seine.
    ///
    /// Dass derselbe Name denselben Ordner wiederfindet, ist keine Vermutung:
    /// die Kennung entsteht aus dem Namen, und
    /// `ein_verschwundenes_profil_findet_unter_demselben_namen_seinen_ordner_wieder`
    /// hält es fest.
    PROFILE_GONE_AT_START = "EBV-PROF-0005", "profile_gone_at_start",
        "Ihr zuletzt geöffnetes Profil steht nicht mehr in der Liste.",
        "Sie sehen gerade die Sammlung ohne Profil — nicht die Ihres Profils. Seine Daten liegen weiterhin in seinem Ordner. Legen Sie es unter „Profile“ mit genau demselben Namen wieder an, dann finden Sie Ihre Sammlung dort wieder.",
        "The profile you last opened is no longer in the list.",
        "You are looking at the collection without a profile — not at your profile's. Its data is still in its folder. Create it again under “Profiles” with exactly the same name, and your collection will be there again.";

    /// Die gemerkte Kennung taugt nicht als Ordnername (#489).
    ///
    /// `profile.json` liegt im Datenordner und lässt sich mit jedem Editor
    /// öffnen. Was darin steht, ist Eingabe und keine Wahrheit: eine Kennung wie
    /// `../../fremd` zeigte aus der Profilablage hinaus und wird abgewiesen.
    PROFILE_SLUG_UNUSABLE = "EBV-PROF-0006", "profile_slug_unusable",
        "Die Kennung Ihres zuletzt geöffneten Profils lässt sich nicht als Ordnername verwenden.",
        "Die Datei „profile.json“ in Ihrem Datenordner wurde offenbar von Hand geändert. Sie sehen gerade die Sammlung ohne Profil. Bitte öffnen Sie unter „Profile“ das Profil, mit dem Sie arbeiten möchten — oder spielen Sie eine Sicherung zurück.",
        "The identifier of the profile you last opened cannot be used as a folder name.",
        "The file “profile.json” in your data folder appears to have been edited by hand. You are looking at the collection without a profile. Please open the profile you want to work with under “Profiles” — or restore a backup.";

    /// Removing a value the application itself relies on.
    VALUE_LIST_SYSTEM_ENTRY = "EBV-SET-0001", "value_list_system_entry",
        "Dieser Eintrag gehört zur Grundausstattung und lässt sich nicht entfernen.",
        "Sie können eigene Einträge jederzeit löschen. Wenn dieser Eintrag stört, blenden Sie ihn über die Sortierung nach hinten.",
        "This entry is part of the built-in list and cannot be removed.",
        "You can delete your own entries at any time. If this one is in your way, move it to the end of the list.";

    /// Empty value in a pick list.
    VALUE_LIST_ENTRY_EMPTY = "EBV-SET-0002", "value_list_entry_empty",
        "Ein leerer Eintrag lässt sich nicht speichern.",
        "Bitte geben Sie einen Text ein, der später in der Auswahlliste erscheinen soll.",
        "An empty entry cannot be saved.",
        "Please enter the text that should appear in the list later.";

    /// A train id that no longer exists — usually a stale train list.
    TRAIN_NOT_FOUND = "EBV-TRAIN-0001", "train_not_found",
        "Der Zug wurde nicht gefunden.",
        "Er wurde vermutlich zwischenzeitlich gelöscht. Bitte wählen Sie einen anderen Zug aus der Zugliste.",
        "The train was not found.",
        "It was probably deleted in the meantime. Please choose a different train.";

    /// Every train needs something to find it by.
    TRAIN_NAME_EMPTY = "EBV-TRAIN-0002", "train_name_empty",
        "Der Zug braucht einen Namen.",
        "Bitte geben Sie einen Namen ein, unter dem Sie diesen Zug wiederfinden — zum Beispiel „Rheingold 1962“.",
        "The train needs a name.",
        "Please enter a name you will recognise this train by.";

    /// Removing or reordering something the train does not contain.
    TRAIN_ITEM_NOT_ATTACHED = "EBV-TRAIN-0003", "train_item_not_attached",
        "Dieser Datensatz gehört nicht zu diesem Zug.",
        "Die Anzeige ist vermutlich nicht mehr aktuell. Bitte öffnen Sie den Zug erneut und versuchen Sie es noch einmal.",
        "This record does not belong to this train.",
        "The display is probably out of date. Please open the train again.";

    /// A train may only be assembled from its own collection: otherwise it falls
    /// apart the moment the other collection is deleted.
    TRAIN_ITEM_FOREIGN_COLLECTION = "EBV-TRAIN-0004", "train_item_foreign_collection",
        "Der Datensatz gehört zu einer anderen Sammlung.",
        "Ein Zug kann nur Fahrzeuge aus seiner eigenen Sammlung enthalten. Bitte verschieben Sie den Datensatz zuerst in diese Sammlung.",
        "The record belongs to a different collection.",
        "A train can only contain vehicles from its own collection. Please move the record first.";

    /// Assigning something that is on its way out of the collection.
    TRAIN_ITEM_DELETED = "EBV-TRAIN-0005", "train_item_deleted",
        "Der Datensatz liegt im Papierkorb.",
        "Bitte holen Sie ihn zuerst aus dem Papierkorb zurück, danach können Sie ihn einem Zug zuordnen.",
        "The record is in the trash.",
        "Please restore it from the trash first, then you can add it to a train.";
}

/// An error on its way to the user.
///
/// Carries the catalog entry plus, optionally, a concrete German reason. The
/// reason is the only part that may mention what the user typed — which is
/// exactly why it never reaches [`fmt::Display`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppError {
    spec: &'static ErrorSpec,
    /// German, user-facing, may contain user data. Never logged.
    ///
    /// Steht dieses Feld, steht auch [`AppError::reason_en`]: gesetzt werden
    /// die beiden nur zusammen, von [`AppError::with_reason_en`] (#504).
    reason: Option<String>,
    /// Dieselbe Ursache auf Englisch (#215).
    reason_en: Option<String>,
    /// English, technical, must not contain user data. Logged.
    detail: Option<String>,
}

impl AppError {
    pub fn new(spec: &'static ErrorSpec) -> Self {
        Self {
            spec,
            reason: None,
            reason_en: None,
            detail: None,
        }
    }

    /// Die Ursache, in beiden Sprachen (#215).
    ///
    /// Die Ursache ist der einzige der vier Teile aus Z-5, der zur Laufzeit
    /// entsteht und deshalb nicht im Fehlerkatalog steht. Ohne diese Fassung
    /// las ein englischsprachiger Nutzer eine Karte, deren erste und dritte
    /// Zeile englisch waren und deren zweite deutsch blieb — auffälliger als
    /// eine durchweg deutsche Karte, weil es aussieht, als sei die Übersetzung
    /// mitten im Satz abgebrochen.
    ///
    /// # Warum es kein einsprachiges Gegenstück mehr gibt
    ///
    /// Bis #504 stand daneben ein `with_reason`, das nur den deutschen Text
    /// nahm. Es war bequem und deshalb der Normalfall: 136 der damals 234
    /// Gründe gingen darüber, und auf Englisch zeigte die Fehlerkarte bei
    /// jedem von ihnen **gar keine** Ursache. Eine Tür, die niemand
    /// aufstoßen kann, ist verlässlicher als eine, vor der ein Schild steht;
    /// `tests/fehlergruende.rs` bewacht, was der Compiler nicht sieht.
    #[must_use]
    pub fn with_reason_en(
        mut self,
        reason: impl Into<String>,
        reason_en: impl Into<String>,
    ) -> Self {
        self.reason = Some(reason.into());
        self.reason_en = Some(reason_en.into());
        self
    }

    /// Adds technical context for the system log.
    ///
    /// Must not contain anything the user entered. Codes, counts, durations and
    /// identifiers are fine; names, notes and file names are not (Z-6).
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn code(&self) -> &'static str {
        self.spec.code
    }

    /// Ob ein Import an diesem Fehler abbrechen muss, statt die Zeile zu
    /// überspringen.
    ///
    /// Ein Import darf eine Zeile überspringen, die er nicht versteht — aber
    /// nicht eine, die er wegen einer vollen Platte nicht schreiben konnte
    /// (#344). Eine nicht schreibbare Datenbank sah sonst aus wie eine Datei
    /// voller fehlerhafter Zeilen, und der Nutzer suchte den Fehler dort, wo er
    /// nicht war.
    ///
    /// **Das Kriterium ist nicht „technisch", sondern „wiederholt sich".** Ein
    /// Fehler, der bei jeder weiteren Zeile genauso auftreten wird, macht das
    /// Weitermachen sinnlos; ein Fehler, der an dieser einen Zeile liegt, nicht.
    ///
    /// Die Liste ist **ausdrücklich** und nicht über den Bereich der Kennung
    /// abgeleitet. Ein erster Anlauf tat das — und lag katalogweit daneben:
    /// `EBV-BACK-0005` und `EBV-MEDIA-0003` entstehen aus Dateioperationen,
    /// `EBV-IO-0003` bis `EBV-IO-0006` dagegen aus der Prüfung der Eingabe
    /// (unzulässiger Pfad, zu große Datei, falsche Kodierung, doppelte
    /// Feldzuordnung). Der Bereich sagt, **wo** ein Fehler entsteht, nicht,
    /// **ob er sich wiederholt** (#344).
    ///
    /// Wer die Liste erweitert, prüft die eine Frage: tritt das bei jeder
    /// weiteren Zeile wieder auf?
    pub fn aborts_import(&self) -> bool {
        ABORTS_IMPORT.contains(&self.spec.code)
    }

    pub fn spec(&self) -> &'static ErrorSpec {
        self.spec
    }

    /// The shape that crosses the boundary to the user interface.
    pub fn to_user_error(&self) -> UserError {
        UserError {
            code: self.spec.code,
            message: self.spec.summary,
            reason: self.reason.clone(),
            reason_en: self.reason_en.clone(),
            remedy: self.spec.remedy,
            message_en: self.spec.summary_en,
            remedy_en: self.spec.remedy_en,
        }
    }
}

impl fmt::Display for AppError {
    /// Log representation. Deliberately excludes [`AppError::reason`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.spec.code, self.spec.technical)?;
        if let Some(detail) = &self.detail {
            write!(f, ": {detail}")?;
        }
        Ok(())
    }
}

impl std::error::Error for AppError {}

/// What the user interface receives: the four parts required by Z-5.
/// Der Bereich einer Fehlerkennung: aus `EBV-DB-0001` wird `DB`.
///
/// Öffentlich, damit die Prüfungen über den Katalog denselben Weg gehen wie der
/// Katalog selbst — zwei Zerlegungen derselben Zeichenkette laufen auseinander.
pub fn bereich(code: &str) -> &str {
    code.split('-').nth(1).unwrap_or_default()
}

/// Die Fehler, an denen ein Import abbricht statt die Zeile zu überspringen.
///
/// Alle fünf haben dieselbe Eigenschaft: sie treten bei jeder weiteren Zeile
/// genauso auf. Weiterzumachen hieße, dieselbe Meldung vierhundertmal in einen
/// Bericht zu schreiben, den niemand liest — und dem Nutzer am Ende zu sagen,
/// seine Datei sei kaputt.
///
/// `DATABASE_DISK_FULL` kam mit #479 dazu, und zwar zwingend: die volle Platte
/// war **der** Fall, wegen dem `DATABASE_UNREACHABLE` hier steht (#344). Sie in
/// einen eigenen Code auszulagern und die Liste nicht nachzuziehen, hätte #344
/// still zurückgenommen.
///
/// Siehe [`AppError::aborts_import`]. Der Test `jeder_abbruchgrund_wiederholt_sich`
/// hält fest, dass diese Liste zum Katalog passt.
pub const ABORTS_IMPORT: &[&str] = &[
    catalog::DATABASE_UNREACHABLE.code,
    catalog::DATABASE_MIGRATION_FAILED.code,
    catalog::DATABASE_CORRUPT.code,
    catalog::DATABASE_NOT_OURS.code,
    catalog::DATABASE_DISK_FULL.code,
];

/// Die Fehler, in denen es **keine** Sammlung gibt und der Weg zurück über eine
/// Sicherung führt (#477).
///
/// Die Liste ist mit Absicht klein und mit Absicht **nicht** „alles, was kein
/// `Ok` ist". Der Unterschied ist eine Sicherheitsfrage:
///
/// `DATABASE_LOCKED` und `PROFILE_LOCKED` sind ebenfalls kein `Ok` — aber dort
/// ist die Sammlung vollkommen in Ordnung und **absichtlich** zu. Wer sie in
/// den Rettungsweg ließe, machte das Schloss umgehbar: `collection_lock` legt
/// unmittelbar vor dem Verschließen eine unverschlüsselte Sicherung an, und
/// die ließe sich dann ohne Kennwort über den verschlüsselten Stand legen.
/// Das Schloss wäre eine Anzeige, kein Schloss — derselbe Fehler, den #362
/// beim zweiten Faktor vermieden hat.
///
/// Hier steht deshalb nur, was heißt: *diese Datei lässt sich nicht als
/// Sammlung dieser Anwendung öffnen.*
pub const KEINE_SAMMLUNG: &[&str] = &[
    catalog::DATABASE_MIGRATION_FAILED.code,
    catalog::DATABASE_CORRUPT.code,
    catalog::DATABASE_NOT_OURS.code,
    catalog::DATABASE_FROM_THE_FUTURE.code,
];

/// Ob dieser Fehler bedeutet, dass es keine Sammlung zu öffnen gibt.
///
/// Siehe [`KEINE_SAMMLUNG`] — insbesondere dafür, warum ein Schloss **nicht**
/// dazugehört.
#[must_use]
pub fn ist_rettungsfall(code: &str) -> bool {
    KEINE_SAMMLUNG.contains(&code)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UserError {
    pub code: &'static str,
    pub message: &'static str,
    /// Omitted entirely when absent, so the interface handles one case, not two.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Dieselbe Ursache auf Englisch (#215).
    ///
    /// Steht [`Self::reason`], steht seit #504 auch dieses Feld: der Kern kann
    /// eine Ursache nur zweisprachig setzen. Die Oberfläche behandelt das
    /// Fehlen trotzdem — eine Karte ohne Ursache ist vollständig nach Z-5, eine
    /// mit deutscher Ursache in englischem Rahmen nicht.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_en: Option<String>,
    pub remedy: &'static str,
    /// Dieselben Texte auf Englisch; die Oberfläche wählt nach ihrer Sprache.
    pub message_en: &'static str,
    pub remedy_en: &'static str,
}

/// Renders `docs/Fehlercodes.md` from the catalog.
///
/// Generated rather than hand-written so the documentation cannot describe an
/// error that no longer exists, or miss one that does.
pub fn render_catalog_markdown() -> String {
    let mut out = String::from(
        "# Fehlercodes\n\
         \n\
         <!-- Erzeugt aus dem Fehlerkatalog in `crates/eisenbahn-core/src/error.rs`.\n\
         \x20    Nicht von Hand bearbeiten — neu erzeugen mit `just errors`. -->\n\
         \n\
         Jeder Fehler, den die Eisenbahnverwaltung anzeigt, nennt eine Kennung wie\n\
         `EBV-DB-0001`. Suchen Sie sie hier, um zu erfahren, was dahintersteckt.\n\
         \n\
         Codes sind stabil: eine einmal vergebene Kennung wechselt nie ihre Bedeutung.\n\n",
    );

    let mut current_area = "";
    for spec in catalog() {
        let area = spec.code.split('-').nth(1).unwrap_or_default();
        if area != current_area {
            current_area = area;
            out.push_str(&format!("## Bereich `{area}`\n\n"));
        }
        out.push_str(&format!("### `{}`\n\n", spec.code));
        out.push_str(&format!("**{}**\n\n", spec.summary));
        out.push_str(&format!("{}\n\n", spec.remedy));
        // Beide Sprachen, seit #114. Eingeklappt, damit die Seite auf Deutsch
        // lesbar bleibt — wer sie auf Englisch braucht, klappt sie auf.
        out.push_str(&format!(
            "<details><summary>English</summary>\n\n**{}**\n\n{}\n\n</details>\n\n",
            spec.summary_en, spec.remedy_en
        ));
        out.push_str(&format!(
            "<sub>Im Systemlog: `{}`</sub>\n\n",
            spec.technical
        ));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_includes_code_and_technical_label() {
        let error = AppError::new(&catalog::FILE_NOT_READABLE);
        assert_eq!(error.to_string(), "EBV-IO-0001 file_not_readable");
    }

    #[test]
    fn display_includes_technical_detail_when_present() {
        let error =
            AppError::new(&catalog::FILE_NOT_READABLE).with_detail("kind=permission_denied");
        assert_eq!(
            error.to_string(),
            "EBV-IO-0001 file_not_readable: kind=permission_denied"
        );
    }

    #[test]
    fn reason_reaches_the_user_but_not_the_log() {
        let error = AppError::new(&catalog::FILE_NOT_READABLE)
            .with_reason_en("Bild „Lok 01.jpg“ fehlt.", "Image “Lok 01.jpg” is missing.");

        assert_eq!(
            error.to_user_error().reason.as_deref(),
            Some("Bild „Lok 01.jpg“ fehlt.")
        );
        assert!(!error.to_string().contains("Lok 01"));
    }

    #[test]
    fn no_entry_in_the_catalog_lets_a_reason_reach_the_log() {
        // The test above proves it for one entry. Z-6 promises it for every
        // error the application can raise, and `Display` is what every sink
        // uses — so the promise is checked against the whole catalog.
        let typed = "Güterwagen „Öchsle“, Vitrine 3, 249,90 €";
        // Seit #504 reist die Ursache zweisprachig. Beide Fassungen tragen, was
        // der Nutzer geschrieben hat — also darf auch keine von beiden ins Log.
        let typed_en = "Goods wagon “Öchsle”, cabinet 3, 249.90 €";

        for spec in catalog() {
            let logged = AppError::new(spec)
                .with_reason_en(typed, typed_en)
                .to_string();
            for eingabe in [typed, typed_en] {
                assert!(
                    !logged.contains(eingabe),
                    "{} gibt die Eingabe des Nutzers ins Log weiter: {logged}",
                    spec.code
                );
            }
        }
    }

    #[test]
    fn catalog_is_not_empty() {
        assert!(!catalog().is_empty());
    }
}
