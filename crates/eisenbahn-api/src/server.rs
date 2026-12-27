//! Die lokale Schnittstelle für Drittanwendungen (#375).
//!
//! **Ab Werk aus.** Z-9 sagt: „Die Anwendung baut ohne ausdrückliche
//! Nutzeraktion keine Netzwerkverbindung auf." Ein Server, der lauscht, ist
//! etwas anderes als ein Client, der hinausgeht — aber er ist Netzwerk. Das
//! Einschalten **ist** die ausdrückliche Nutzeraktion, die Z-9 verlangt, einmal
//! gegeben statt bei jedem Start erfragt.
//!
//! **Nur der eigene Rechner.** Die Adresse steht als Konstante da und wird nicht
//! aus einer Einstellung gelesen. Was hier `0.0.0.0` würde, machte aus einer
//! lokalen Schnittstelle eine im Netz — und niemand merkte es, bis jemand von
//! außen anklopft.
//!
//! **Dieselbe Verteilung wie die Oberfläche.** Die Parität aus dem Auftrag ist
//! damit nicht behauptet, sondern gebaut: es gibt keine zweite Liste, die
//! hinterherhinken könnte.
//!
//! **Was nie hier durchgeht**, auch mit Schreibrecht: was sich nicht rückgängig
//! machen lässt. Eine Sicherung zurückspielen, den Papierkorb endgültig leeren,
//! ein Profil entfernen — das macht der Mensch, der davorsitzt, nicht ein
//! Programm, das nur ein Kennwort hat. Und alles, was einen **Dateipfad** vom
//! Aufrufer nimmt: der Dateidialog der Anwendung ist das Tor zur Platte, nicht
//! ein Feld in einem Aufruf von außen.

use crate::Kontext;
use eisenbahn_core::error::{catalog, AppError};
use serde::{Deserialize, Serialize};

/// Woran die Schnittstelle lauscht. **Nur** der eigene Rechner.
pub const ADRESSE: &str = "127.0.0.1";

/// Der voreingestellte Port.
///
/// Über 1024, damit kein besonderes Recht nötig ist, und weit weg von dem, was
/// Entwicklungswerkzeuge üblicherweise belegen.
pub const PORT: u16 = 4711;

/// Wie weit eine Drittanwendung darf.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Umfang {
    /// Lesen. Die Voreinstellung — wer anschließt, will meist nur das.
    #[default]
    NurLesen,
    /// Lesen und Ändern. Nicht: löschen, zurückspielen, Profile verwalten.
    LesenUndSchreiben,
}

/// Was die Schnittstelle über sich weiß.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Zugang {
    #[serde(default)]
    pub eingeschaltet: bool,
    /// Das Kennwort. Leer, solange nichts eingeschaltet ist.
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub umfang: Umfang,
    #[serde(default = "standardport")]
    pub port: u16,
}

fn standardport() -> u16 {
    PORT
}

/// Von Hand und nicht abgeleitet — wegen genau eines Feldes.
///
/// `#[derive(Default)]` gab dem Anschluss die Null, denn das ist die Voreinstellung
/// von `u16`. Das `#[serde(default = "standardport")]` daneben gilt nur beim
/// **Lesen** einer Datei und rettete den Fall nicht, in dem es noch keine gibt:
/// beim allerersten Einschalten wurde damit an die Null gebunden, und die Null
/// heißt „such dir einen aus". Der Nutzer bekam einen zufälligen Anschluss
/// angezeigt, wo 4711 stehen sollte, und beim nächsten Start einen anderen.
///
/// Zwei Stellen, die dieselbe Voreinstellung kennen, laufen auseinander. Jetzt
/// gibt es nur noch eine.
impl Default for Zugang {
    fn default() -> Self {
        Self {
            eingeschaltet: false,
            token: String::new(),
            umfang: Umfang::NurLesen,
            port: PORT,
        }
    }
}

/// Befehle, die **nie** über die Schnittstelle gehen.
///
/// Nicht, weil sie gefährlich klingen, sondern weil sie sich nicht rückgängig
/// machen lassen. Wer eine Sicherung zurückspielt, ersetzt die ganze Sammlung;
/// wer den Papierkorb leert, löscht endgültig. Das ist eine Entscheidung, und
/// eine Entscheidung trifft ein Mensch, der die Folgen sieht — nicht ein
/// Programm, das ein Kennwort kennt.
///
/// Die Profilbefehle stehen aus einem zweiten Grund hier: sie führen an der
/// Sammlung vorbei zur **Identität**. Eine Schnittstelle, die ein Profil
/// aufschließen oder seinen zweiten Faktor abschalten kann, ist kein Zugang zu
/// den Daten mehr, sondern einer zum Schloss.
///
/// Und die dritte Gruppe nimmt einen **Dateipfad** vom Aufrufer. Das ist der
/// unauffälligste und der weiteste Zugriff von allen: `catalog_export` schriebe
/// eine Datei, wohin der Aufrufer zeigt; `import_preview` gäbe den Inhalt jeder
/// Tabelle zurück, auf die er zeigt — ein Leseorakel für die ganze Platte,
/// getarnt als Vorschau. Innerhalb der Anwendung ist das harmlos, weil ein
/// Dateidialog davorsteht und ein Mensch die Datei aussucht. Über die
/// Schnittstelle steht nichts davor.
///
/// Verloren geht dabei nichts: wer von außen ausführen will, liest die Daten
/// über die Schnittstelle und schreibt seine Datei selbst; wer einlesen will,
/// schickt die Sätze durch die gewöhnlichen Befehle.
///
/// `pfadbefehle_stehen_alle_hier` hält diese Gruppe gegen den Rumpf der
/// Verteilung — eine Liste, die jemand beim nächsten Befehl mit Pfad vergisst,
/// wäre genau das Loch, das sie stopfen soll.
///
/// Und `was_loescht_oder_zusammenfuehrt_ist_gesperrt_oder_umkehrbar` hält die
/// **erste** Gruppe genauso: Jeder Arm der Verteilung, der einen wegnehmenden Dienst
/// ruft, muss hier stehen oder seinen Weg zurück benennen. Von Hand nachziehen
/// hat dreimal nicht gereicht — `plan_remove`, dann `plan_undo`/`plan_redo`,
/// und dann vier Befehle auf einmal, die seit jeher durchgingen.
pub const NIE: &[&str] = &[
    // Unumkehrbar.
    "backup_restore",
    "item_purge",
    "collection_delete",
    // Eine gelöschte Anlage nimmt ihre Zuordnungen mit — die Stücke bleiben,
    // die Zusammenstellung ist weg (#405).
    "layout_delete",
    // **Und ein gelöschter Zug genauso**.
    //
    // `train_items` hängt an `trains` und geht über die Kaskade mit weg. Das
    // ist Wort für Wort die Begründung eine Zeile höher, nur stand sie für
    // Züge nie da: Die Stücke bleiben in der Sammlung, die Zusammenstellung
    // ist fort, und es gibt dafür keinen Papierkorb.
    //
    // `train_detach` bleibt erlaubt. Dort wird eine **Zuordnung** gelöst, der
    // Datensatz bleibt, und `train_attach` legt sie wieder — derselbe
    // Unterschied wie zwischen `layout_delete` und `layout_remove`.
    "train_delete",
    // **Ein entferntes Bild ist die Datei auf der Platte**.
    //
    // `media_remove` löscht nicht nur die Zeile, sondern auch die Datei im
    // Medienordner. Einen Papierkorb gibt es dafür nicht, und der Weg zurück
    // — `media_attach` — steht weiter unten in dieser Liste, weil er einen
    // Dateipfad vom Aufrufer nimmt. Über die Leitung ist das Bild damit
    // endgültig weg: das Foto eines Modells, das der Nutzer einmal gemacht
    // hat. Z-4 schließt genau das aus.
    "media_remove",
    // **Der Katalogeintrag mit Ersatzwert**.
    //
    // `LesenUndSchreiben` sagt wörtlich „Nicht: löschen", und dieser Befehl
    // löscht. Schlimmer ist, was er davor tut: `catalog_delete(A,
    // replacement = B)` schreibt **alle** A-Werte in sämtlichen betroffenen
    // Datensätzen auf B um und entfernt dann den Eintrag A. Danach lässt sich
    // nicht mehr unterscheiden, welche B-Werte ursprünglich B waren — auch
    // nicht mit der Sammlung in der Hand. Die Wirkung ist unumkehrbar, und
    // sie trifft eine Menge von Datensätzen, die der Aufrufer nicht kennen
    // muss.
    //
    // Wer von außen aufräumen will, liest mit `catalog_usage`, welche Sätze
    // betroffen wären, und ändert sie einzeln mit `item_update`. Dann steht
    // in jedem Schritt, was er anfasst.
    "catalog_delete",
    // Und dieselbe Zusammenführung ohne das Löschen des Eintrags.
    //
    // `catalog_map_value(field, sammlung, from, to)` schreibt in **einem**
    // Aufruf jeden Datensatz der Sammlung, der `from` trägt, auf `to` um —
    // genau der Teil von `catalog_delete`, der den Schaden anrichtet. Nur den
    // einen zu sperren hieße, die Wirkung unter dem anderen Namen weiter
    // anzubieten; ein Verbot, das sich umbenennen lässt, ist keines.
    //
    // Der Unterschied zu `item_update`, das erlaubt bleibt und bleiben muss:
    // Dort nennt der Aufrufer **einen** Datensatz und den Wert, den er dort
    // haben will. Die Wirkung ist, was er hingeschrieben hat. Hier nennt er
    // ein Merkmal, und wie viele Sätze es trifft, erfährt er erst hinterher.
    //
    // `catalog_rename` steht bewusst **nicht** hier: Es benennt um und führt
    // nicht zusammen — auf einen vorhandenen Wert umzubenennen verweigert der
    // Kern ausdrücklich —, der Eintrag bleibt, und der Weg zurück ist dasselbe
    // Umbenennen in die Gegenrichtung.
    "catalog_map_value",
    // Und ein geleerter Gleisplan ist die ganze Zeichnung (#443). Einen
    // Papierkorb gibt es dafür so wenig wie für die Anlage selbst.
    "plan_clear",
    // `plan_remove` steht daneben, obwohl es nur **ein** Stück entfernt.
    //
    // Der Grund ist die Schleife: was `plan_clear` in einem Aufruf tut, tut
    // `plan_remove` in n Aufrufen, und ein Verbot, das sich durch Wiederholung
    // umgehen lässt, ist keines. Der Unterschied zu `layout_remove`, das
    // erlaubt bleibt: dort wird eine **Zuordnung** gelöst und der Datensatz
    // bleibt; hier verschwindet das Stück, denn es gibt nur im Plan.
    "plan_remove",
    // The same for several pieces at once (#593).
    "plan_delete",
    // **Und die beiden, die `plan_clear` zusammensetzen** (Nachlese zu #497).
    //
    // Bis dahin standen `plan_undo` und `plan_redo` ausdrücklich *nicht* hier,
    // mit einer Begründung, die für sich genommen stimmt: Zurücknehmen und
    // Wiederholen sind einander die Umkehrung. Über die Leitung stimmt sie
    // trotzdem nicht, denn dort lässt sich derselbe Zug zusammensetzen, den
    // `plan_clear` in einem Aufruf tut:
    //
    //   1. `plan_undo`, bis der Plan leer ist — der Weg zurück liegt jetzt
    //      vollständig im Wiederholen-Stapel,
    //   2. irgendeine erlaubte Planänderung — **die löscht diesen Stapel**,
    //   3. `plan_undo` auf genau diesen einen Schritt.
    //
    // Danach steht der leere Plan da, und der Weg zurück ist fort. Bei einer
    // Tiefe von zwanzig Schritten verwirft das die letzten zwanzig Änderungen
    // unwiederbringlich — mehr, als `plan_clear` je könnte, denn das ließe sich
    // zurücknehmen.
    //
    // `plan_redo` steht mit hier, und nicht nur der Vollständigkeit halber:
    // Jede Wiederholung legt den jetzigen Stand auf den Rückgängig-Stapel, und
    // der wird bei [`TIEFE`] gestutzt. Wer von außen oft genug wiederholt,
    // schiebt dem Nutzer die ältesten Schritte hinten heraus. Dazu kommt die
    // Asymmetrie: Wäre nur das Zurücknehmen gesperrt, könnte ein Fremdprogramm
    // die Zeichnung vorwärtsdrehen, ohne sie über dieselbe Leitung wieder
    // zurückdrehen zu können.
    //
    // Verloren geht dabei nichts, was ein Fremdprogramm bräuchte: `plan_history`
    // bleibt lesend, und wer eine Änderung zurücknehmen will, die er selbst
    // gemacht hat, kennt sie und kann sie mit den gewöhnlichen Befehlen
    // rückgängig machen. Das Gedächtnis ist das Sicherheitsnetz **des
    // Menschen**, der davorsitzt.
    "plan_undo",
    "plan_redo",
    //
    // `plan_set_label`, `plan_move` und `plan_update_shape` stehen bewusst
    // **nicht** hier (#494, #496). Die Grenze dieser Liste ist nicht
    // „folgenreich", sondern „unumkehrbar": Keiner der drei löscht ein Stück,
    // keiner löst einen Datensatz aus der Sammlung, keiner nimmt einen
    // Dateipfad. Was sie tun, steht danach immer noch in derselben Zeile — und
    // der Weg zurück steht im Gedächtnis (#497), genau wie beim Ansetzen und
    // beim Schließen. Die Schleife, an der `plan_remove` scheiterte, gibt es
    // hier nicht: n Aufrufe von `plan_move` verrücken n-mal etwas, sie räumen
    // nichts weg.
    //
    // Identität statt Sammlung.
    "profile_create",
    "profile_rename",
    "profile_remove",
    "profile_open",
    "profile_leave",
    "profile_unlock",
    "profile_mfa_prepare",
    "profile_mfa_enable",
    "profile_mfa_disable",
    // Nimmt einen Dateipfad vom Aufrufer.
    "backup_bring_in",
    "backup_copy_to",
    "backup_inspect",
    "catalog_export",
    "catalog_import",
    "catalog_import_preview",
    "export_run",
    "import_preview",
    "import_run",
    "legacy_import",
    "legacy_inspect",
    "media_attach",
    // Und die des Gleisplans (#445): auslesen schriebe eine Datei, wohin der
    // Aufrufer zeigt; einlesen läse eine, auf die er zeigt.
    "plan_export",
    "plan_export_svg",
    "plan_export_csv",
    "plan_import",
    "plan_import_preview",
];

/// Die Befehle, die **nur lesen**. Alles andere gilt als schreibend.
///
/// Herum, und zwar mit Absicht. Zuerst stand hier eine Liste von Endungen —
/// `_create`, `_update`, `_delete` —, an denen ein schreibender Befehl zu
/// erkennen sein sollte. Sie war falsch, und zwar leise: `import_run`,
/// `item_trash`, `item_change_area`, `item_duplicate` und `catalog_map_value`
/// tragen keine davon und wären mit einem Nur-Lese-Kennwort durchgegangen.
///
/// Eine unvollständige Liste von **verbotenen** Dingen erlaubt im Zweifel; eine
/// unvollständige Liste von **erlaubten** Dingen verbietet im Zweifel. Nur die
/// zweite Richtung ist als Voreinstellung zu verantworten: wer einen Befehl
/// hinzufügt und diese Liste vergisst, verliert einen Lesezugriff — und merkt
/// es. Wer sie andersherum vergessen hätte, verschenkte einen Schreibzugriff —
/// und merkte es nicht.
const LESEND: &[&str] = &[
    "app_info",
    "backup_list",
    "catalog_all_entries",
    "catalog_existing_values",
    "catalog_fields",
    "catalog_foreign_values",
    "catalog_overview",
    // Liest, wie der Katalog eines Feldes eingestellt ist — ein `SELECT`, sonst
    // nichts (#436). Geändert wird mit `catalog_set_setting`.
    "catalog_setting",
    "catalog_usage",
    "collection_contents",
    "collection_list",
    "collection_summary",
    // Anlagen (#405): lesen ja, ändern über die Rolle unten.
    "layout_list",
    "layout_contents",
    "layout_parts",
    "layouts_of_item",
    // Der Gleisplan (#443): ansehen ja, ändern über die Befehle darunter.
    "plan_segments",
    // The planner of 1.6.0 (#593): looking, measuring, counting.
    "track_library",
    "plan_view",
    "plan_path",
    "plan_check",
    "plan_parts",
    "plan_collection_tracks",
    "plan_bridge",
    "plan_summary",
    "plan_stock",
    "plan_adopt_preview",
    // Was ein Flexstück zwischen zwei offenen Enden täte (#495) — eine
    // Rechnung und ein `SELECT`, sonst nichts. Gelegt wird mit `plan_close`,
    // und das steht bewusst **nicht** hier.
    "plan_close_preview",
    // Wie weit sich der Plan zurückdrehen lässt (#497) — zwei `SELECT count(*)`
    // und sonst nichts. `plan_undo` und `plan_redo` stehen bewusst **nicht**
    // hier: sie ändern die Zeichnung und gelten damit als schreibend.
    "plan_history",
    // Was an einem Gleisstück hängt (#496) — ein `SELECT` und eine Rechnung.
    // Es ist die Zahl, die vor der Rückfrage steht; verschoben und umgebaut
    // wird mit `plan_move` und `plan_update_shape`, und die stehen nicht hier.
    "plan_chain",
    // `export_diagnostics` stand hier bis 1.5.1 — es gab damals einen
    // erfundenen Pfad zurück, ohne etwas anzulegen (#481). Seit es das Paket
    // wirklich schreibt, ist es kein lesender Befehl mehr: Ein Nur-Lese-Kennwort
    // darf keine Datei auf die Platte legen, auch keine, die nur Protokolle
    // enthält. `schreibt()` ist `!LESEND.contains(…)`, es genügt also, es hier
    // wegzulassen.
    "export_fields",
    "item_address_conflicts",
    "item_detail",
    "item_duplicates",
    "item_search",
    // **Zeigt** den Papierkorb — „Papierkorb“ ist hier das Substantiv (#436).
    // `ItemService::trash` ist ein einzelnes `SELECT`; gelöscht wird mit
    // `item_delete`, endgültig entfernt mit `item_purge`, und beide stehen nicht
    // in dieser Liste.
    "item_trash",
    "maintenance_intervals",
    "maintenance_kinds",
    "media_path",
    "media_primary_images",
    "profile_folder",
    "profile_state",
    "search_statistics",
    "search_values",
    "settings_labels",
    "spare_part_stock",
    "train_items",
    "train_list",
    "train_overview",
    "trains_of_item",
    // Legt beim ersten Aufruf die Standardsammlung und die Systemwerte an. Das
    // ist eine Schreiboperation, aber eine, die beim Start der Anwendung längst
    // gelaufen ist, bevor die Schnittstelle überhaupt antworten kann — sie hat
    // ja die Datenbank der Anwendung. Ohne diesen Befehl wüsste ein lesender
    // Aufrufer nicht einmal, welche Sammlungen es gibt.
    "workspace",
];

impl Zugang {
    /// Schaltet die Schnittstelle ein und vergibt ein frisches Kennwort.
    pub fn einschalten() -> Result<Self, AppError> {
        Ok(Self {
            eingeschaltet: true,
            token: frisches_kennwort()?,
            umfang: Umfang::NurLesen,
            port: PORT,
        })
    }

    /// Vergibt ein neues Kennwort und macht das alte damit ungültig.
    pub fn neues_kennwort(&mut self) -> Result<(), AppError> {
        self.token = frisches_kennwort()?;
        Ok(())
    }

    /// Ob dieser Aufruf durchgehen darf.
    ///
    /// Die Reihenfolge ist Absicht: **erst** das Kennwort, dann alles Weitere.
    /// Wer ohne Kennwort erführe, dass es einen Befehl nicht gibt, hätte eine
    /// Auskunft, die ihm nicht zusteht.
    pub fn darf(&self, kennwort: Option<&str>, befehl: &str) -> Result<(), AppError> {
        if !self.eingeschaltet {
            return Err(abgewiesen());
        }

        let gezeigt = kennwort.unwrap_or_default();
        if !gleich_ohne_zeitverrat(gezeigt.as_bytes(), self.token.as_bytes()) {
            return Err(abgewiesen());
        }

        if NIE.contains(&befehl) {
            return Err(
                AppError::new(&catalog::API_NOT_OVER_THE_WIRE).with_detail("api_command_never")
            );
        }

        if !crate::BEFEHLE.contains(&befehl) {
            return Err(
                AppError::new(&catalog::API_UNKNOWN_COMMAND).with_detail("api_command_unknown")
            );
        }

        if self.umfang == Umfang::NurLesen && schreibt(befehl) {
            return Err(AppError::new(&catalog::API_READ_ONLY).with_detail("api_read_only"));
        }

        Ok(())
    }
}

/// Was ein Fremdprogramm aufrufen kann, nach lesend und ändernd getrennt.
///
/// Die Oberfläche zeigt die Liste unter „Netz“, damit niemand raten muss.
#[must_use]
pub fn eingeordnete_befehle() -> (Vec<&'static str>, Vec<&'static str>) {
    let mut lesend = Vec::new();
    let mut schreibend = Vec::new();
    for befehl in crate::BEFEHLE {
        if NIE.contains(befehl) {
            continue;
        }
        if schreibt(befehl) {
            schreibend.push(*befehl);
        } else {
            lesend.push(*befehl);
        }
    }
    (lesend, schreibend)
}

/// Ob ein Befehl etwas verändert. Im Zweifel: ja.
pub fn schreibt(befehl: &str) -> bool {
    !LESEND.contains(&befehl)
}

/// Ein Kennwort aus dem Zufallsgeber des Betriebssystems.
///
/// Zweiunddreißig Zeichen aus einem Alphabet von zweiunddreißig — 160 Bit. Wie
/// beim zweiten Faktor wird **abgebrochen** statt schwächer geworden: ein
/// vorhersagbares Kennwort sieht aus wie Schutz und ist keiner.
fn frisches_kennwort() -> Result<String, AppError> {
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    let mut raus = String::with_capacity(32);

    while raus.len() < 32 {
        let mut vorrat = [0_u8; 48];
        eisenbahn_core::services::mfa::fuelle_zufaellig(&mut vorrat)?;
        for byte in vorrat {
            if raus.len() >= 32 {
                break;
            }
            // Verwerfen statt rechnen — wie bei den Wiederherstellungscodes.
            let grenze = 256 - (256 % ALPHABET.len());
            if usize::from(byte) >= grenze {
                continue;
            }
            if let Some(z) = ALPHABET.get(usize::from(byte) % ALPHABET.len()) {
                raus.push(char::from(*z));
            }
        }
    }
    Ok(raus)
}

/// **Eine** Ablehnung für alles, was mit dem Zugang zu tun hat.
///
/// Kein Kennwort, ein falsches, oder die Schnittstelle gar nicht eingeschaltet
/// — von außen sieht das gleich aus. Wer aus der Meldung ablesen könnte, dass
/// es die Schnittstelle gibt und nur das Kennwort fehlt, wüsste mehr als nötig.
fn abgewiesen() -> AppError {
    AppError::new(&catalog::API_UNAUTHORISED).with_detail("api_unauthorised")
}

/// Vergleicht zwei Byte-Folgen ohne frühen Ausstieg.
fn gleich_ohne_zeitverrat(links: &[u8], rechts: &[u8]) -> bool {
    if links.len() != rechts.len() || links.is_empty() {
        return false;
    }
    let mut unterschied = 0_u8;
    for (a, b) in links.iter().zip(rechts) {
        unterschied |= a ^ b;
    }
    unterschied == 0
}

// ===========================================================================
// Der laufende Dienst
// ===========================================================================

use std::io::Read;
use std::net::{SocketAddr, TcpListener};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Die Schranke für den Rumpf einer Anfrage.
///
/// Ein Aufruf besteht aus einem Befehlsnamen und ein paar Feldern; das Größte,
/// was hier je durchgeht, ist ein Datensatz mit langen Textfeldern. Eine Million
/// Zeichen ist reichlich dafür und wenig gegenüber dem, was ein Fremder ohne
/// Schranke behaupten könnte zu schicken — und die Schranke greift **vor** dem
/// Einlesen, sonst wäre sie keine.
const RUMPF_GRENZE: usize = 1_000_000;

/// Wie lange eine einzelne Anfrage brauchen darf, bis sie vollständig da ist.
///
/// Ein Faden bedient alles — das ist Absicht, weil die Datenbank ohnehin einen
/// Mutex nimmt und hundert Verbindungen sonst hundert Fäden bekämen. Der Preis
/// ist, dass ein Trödler alle anderen aufhält, und deshalb gibt es eine Frist.
///
/// Sie steht auf **zwei Sekunden für die ganze Anfrage** und nicht nur für den
/// einzelnen Lesevorgang. Der Unterschied ist der, an dem solche Fristen sonst
/// scheitern: wer alle anderthalb Sekunden ein Byte schickt, läuft in keine
/// Frist, die pro Lesevorgang gilt, und hält den Faden für immer.
///
/// Zwei Sekunden sind für ein Programm auf demselben Rechner sehr viel. Und sie
/// sind zugleich die Zeit, die das Abschalten schlimmstenfalls wartet — es
/// wartet auf denselben Faden.
const GEDULD: std::time::Duration = std::time::Duration::from_secs(2);

/// Woher der Dienst nimmt, womit er arbeitet.
///
/// Eine Funktion und **kein** festgehaltener Zustand. Der Unterschied ist der
/// ganze Punkt: die Anwendung tauscht die Datenbank aus, wenn der Nutzer das
/// Profil wechselt, und sie hat gar keine, solange ein Profil noch verschlossen
/// ist. Ein Dienst, der sich beim Einschalten einen Griff gemerkt hätte,
/// bediente danach die vorige Sammlung weiter — und ein verschlossenes Profil
/// wäre über die Schnittstelle offen, während es im Fenster nach einem Code
/// fragt.
///
/// Zurück kommt der ganze [`Kontext`] und nicht nur die Datenbank. Das war
/// zuerst anders, und es war falsch: der Dienst bekam den Wurzelordner
/// mitgegeben, während die Oberfläche mit dem **Profilordner** arbeitet. Über
/// die Schnittstelle hätte `backup_list` damit in den falschen Ordner gesehen —
/// leer, wo Sicherungen liegen. Zwei Wege zu derselben Frage laufen
/// auseinander; also gibt es nur noch einen.
pub type Umgebung = Arc<dyn Fn() -> Result<Kontext, AppError> + Send + Sync>;

/// Der laufende Server.
///
/// Der Griff daran hält den lauschenden Socket und den Faden, der ihn bedient.
/// Beim Ablegen — oder bei [`Dienst::abschalten`] — hört beides auf. Das ist
/// wichtiger, als es klingt: ein Server, der das Abschalten überlebt, sagt in
/// der Oberfläche „aus" und lauscht weiter.
#[derive(Debug)]
pub struct Dienst {
    adresse: SocketAddr,
    laeuft: Arc<AtomicBool>,
    faden: Option<std::thread::JoinHandle<()>>,
}

impl Dienst {
    /// Bindet den Socket und nimmt den Betrieb auf.
    ///
    /// Gebunden wird **hier**, im aufrufenden Faden, und nicht im Bedienfaden:
    /// ein belegter Port soll als Fehler zurückkommen und in der Oberfläche
    /// stehen, nicht in einem Protokoll, das niemand liest.
    pub fn starten(zugang: Zugang, umgebung: Umgebung) -> Result<Self, AppError> {
        let horcher = TcpListener::bind((ADRESSE, zugang.port)).map_err(|fehler| {
            AppError::new(&catalog::API_PORT_BUSY).with_detail(format!(
                "api_bind port={} {}",
                zugang.port,
                fehler.kind()
            ))
        })?;
        let adresse = horcher.local_addr().map_err(|_| {
            AppError::new(&catalog::API_PORT_BUSY).with_detail("api_bind_no_address")
        })?;

        let laeuft = Arc::new(AtomicBool::new(true));
        let ende = Arc::clone(&laeuft);

        let faden = std::thread::Builder::new()
            .name("eisenbahn-schnittstelle".to_owned())
            .spawn(move || bedienen(&horcher, &zugang, &umgebung, &ende))
            .map_err(|_| AppError::new(&catalog::API_PORT_BUSY).with_detail("api_thread"))?;

        tracing::info!(port = adresse.port(), "Schnittstelle eingeschaltet");
        Ok(Self {
            adresse,
            laeuft,
            faden: Some(faden),
        })
    }

    /// Die Adresse, an die wirklich gebunden wurde.
    pub fn adresse(&self) -> SocketAddr {
        self.adresse
    }

    /// Der Port, an dem wirklich gelauscht wird.
    ///
    /// Nicht derselbe wie der gewünschte, wenn dort eine Null stand — dann hat
    /// das Betriebssystem einen ausgesucht.
    pub fn port(&self) -> u16 {
        self.adresse.port()
    }

    /// Hört auf zu lauschen und wartet, bis der Faden wirklich weg ist.
    ///
    /// Das Warten ist der Punkt. Ohne es käme das Einschalten unmittelbar nach
    /// dem Abschalten an einen Port, den der alte Socket noch hält, und der
    /// Nutzer sähe „Port belegt" für seinen eigenen Server.
    pub fn abschalten(mut self) {
        self.stillegen();
    }

    fn stillegen(&mut self) {
        if !self.laeuft.swap(false, Ordering::SeqCst) {
            return;
        }
        // Einmal anklopfen, damit `accept` zurückkommt und die Fahne sieht.
        // Ohne das säße der Faden bis zur nächsten Anfrage fest — und die käme
        // vielleicht nie.
        let _ = std::net::TcpStream::connect(self.adresse);
        if let Some(faden) = self.faden.take() {
            let _ = faden.join();
        }
        tracing::info!(port = self.adresse.port(), "Schnittstelle abgeschaltet");
    }
}

impl Drop for Dienst {
    fn drop(&mut self) {
        self.stillegen();
    }
}

/// Der Bedienfaden: eine Anfrage nach der anderen.
///
/// Nacheinander und nicht nebenläufig. Die Verteilung nimmt ohnehin den
/// Mutex der Datenbank, ein zweiter Faden wartete also nur woanders — und ein
/// Fremder, der hundert Verbindungen aufmacht, bekäme hundert Fäden geschenkt.
fn bedienen(horcher: &TcpListener, zugang: &Zugang, umgebung: &Umgebung, laeuft: &AtomicBool) {
    for verbindung in horcher.incoming() {
        if !laeuft.load(Ordering::SeqCst) {
            return;
        }
        let Ok(mut draht) = verbindung else { continue };

        // Ein Fremder, der eine Verbindung aufmacht und dann schweigt, darf
        // den einen Bedienfaden nicht auf Dauer belegen.
        let _ = draht.set_read_timeout(Some(GEDULD));
        let _ = draht.set_write_timeout(Some(GEDULD));

        let antwort = beantworten(&mut draht, zugang, umgebung);
        let _ = std::io::Write::write_all(&mut draht, antwort.as_bytes());
        let _ = std::io::Write::flush(&mut draht);
        let _ = draht.shutdown(std::net::Shutdown::Both);
    }
}

/// Ein Rumpf, den es so nicht geben kann — die Marke für „strittige Länge".
///
/// Ein eigener Rückgabetyp wäre sauberer und drei Ebenen hoch zu reichen; für
/// einen einzigen Sonderfall ist diese Marke die kleinere Umständlichkeit. Sie
/// enthält ein Nullzeichen und ist damit kein JSON, das je ankäme.
const STRITTIG: &str = "\u{0}strittige laenge";

/// Liest eine Anfrage und formt die Antwort.
fn beantworten(draht: &mut std::net::TcpStream, zugang: &Zugang, umgebung: &Umgebung) -> String {
    let Some((kopf, rumpf)) = einlesen(draht) else {
        return schlicht(413, "payload too large, or too slow");
    };

    let mut zeilen = kopf.lines();
    let erste = zeilen.next().unwrap_or_default();
    let mut teile = erste.split_whitespace();
    let verfahren = teile.next().unwrap_or_default();
    let weg = teile.next().unwrap_or_default();

    let mut kennwort: Option<String> = None;
    let mut aus_browser = false;
    for zeile in zeilen {
        let Some((name, wert)) = zeile.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let wert = wert.trim();
        match name.as_str() {
            "authorization" => {
                kennwort = wert
                    .strip_prefix("Bearer ")
                    .or_else(|| wert.strip_prefix("bearer "))
                    .map(str::to_owned);
            }
            // Ein Fremdprogramm schickt kein `Origin` und keinen
            // `Sec-Fetch-Site`. Ein Browser schickt beides — und eine Seite,
            // die auf die Rückkopplung schießt, ist genau das, wogegen die
            // Schranke steht.
            "origin" | "sec-fetch-site" | "sec-fetch-mode" => aus_browser = true,
            _ => {}
        }
    }

    if aus_browser {
        return schlicht(403, "not reachable from a browser");
    }
    // Erst der Weg und das Verfahren, dann das Kennwort? Nein — anders herum
    // wäre es, doch dann verriete eine 404 einem Fremden ohne Kennwort, welche
    // Wege es gibt. Also: nichts sagen, solange das Kennwort nicht stimmt.
    // Ausgenommen bleibt nur, was unabhängig davon nie gilt.
    if !gleich_ohne_zeitverrat(
        kennwort.as_deref().unwrap_or_default().as_bytes(),
        zugang.token.as_bytes(),
    ) || !zugang.eingeschaltet
    {
        return schlicht(401, "unauthorised");
    }
    if weg != "/aufruf" && weg != "/mcp" {
        return schlicht(404, "no such path");
    }
    if verfahren != "POST" {
        return schlicht(405, "only POST");
    }

    if rumpf == STRITTIG {
        return schlicht(400, "the request has two lengths");
    }
    let Ok(gelesen) = serde_json::from_str::<serde_json::Value>(&rumpf) else {
        return schlicht(400, "the body is not JSON");
    };
    let befehl = gelesen
        .get("befehl")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let argumente = gelesen
        .get("argumente")
        .cloned()
        .unwrap_or(serde_json::Value::Null);

    // Der MCP-Weg (#376) liegt auf demselben Socket und hinter demselben
    // Schloss. Kein zweiter Dienst, kein zweites Kennwort — eines von zwei
    // Schlössern wird sonst irgendwann nicht mehr nachgezogen.
    if weg == "/mcp" {
        let host = match umgebung() {
            Ok(host) => host,
            Err(fehler) => return als_fehler(409, &fehler),
        };
        let antwort = crate::mcp::beantworten(
            zugang,
            kennwort.as_deref(),
            &gelesen,
            &|befehl, argumente| crate::dispatch(&host, befehl, argumente),
        );
        // Eine Mitteilung ohne Kennung erwartet keine Antwort. `202` und nichts
        // im Rumpf ist das, was ein Wirt dafür erwartet.
        if antwort.is_null() {
            return schlicht(202, "noted");
        }
        return mit_json(200, &antwort);
    }

    if let Err(fehler) = zugang.darf(kennwort.as_deref(), &befehl) {
        return als_fehler(403, &fehler);
    }

    // Jetzt erst nach Sammlung und Ordner fragen — und nicht beim Einschalten.
    // Ist das Profil verschlossen, kommt hier ein Fehler, und die Schnittstelle
    // ist so verschlossen wie das Fenster.
    let host = match umgebung() {
        Ok(host) => host,
        Err(fehler) => return als_fehler(409, &fehler),
    };
    match crate::dispatch(&host, &befehl, &argumente) {
        Ok(wert) => mit_json(200, &serde_json::json!({ "ok": true, "wert": wert })),
        Err(fehler) => als_fehler(400, &fehler),
    }
}

/// Liest Kopf und Rumpf, mit harter Schranke.
///
/// Gibt `None`, sobald mehr kommt als erlaubt — und zwar **während** des
/// Lesens, nicht danach. Eine Schranke, die erst prüft, wenn alles im Speicher
/// liegt, ist keine.
fn einlesen(draht: &mut std::net::TcpStream) -> Option<(String, String)> {
    let mut alles: Vec<u8> = Vec::with_capacity(2048);
    let mut haufen = [0_u8; 4096];
    let mut kopfende: Option<usize> = None;
    let frist = std::time::Instant::now() + GEDULD;

    while let Ok(gelesen) = draht.read(&mut haufen) {
        if gelesen == 0 {
            break;
        }
        // Die Frist gilt für die ganze Anfrage. Ohne diese Zeile wäre die
        // Zeitschranke am Socket wirkungslos gegen den, der langsam tropft.
        if std::time::Instant::now() > frist {
            return None;
        }
        alles.extend_from_slice(haufen.get(..gelesen)?);
        if alles.len() > RUMPF_GRENZE {
            return None;
        }
        if kopfende.is_none() {
            kopfende = alles
                .windows(4)
                .position(|fenster| fenster == b"\r\n\r\n")
                .map(|stelle| stelle + 4);
        }
        if let Some(anfang) = kopfende {
            let kopf = String::from_utf8_lossy(alles.get(..anfang)?).into_owned();
            let laenge = match laenge_aus(&kopf) {
                Some(laenge) => laenge,
                None => return Some((kopf, STRITTIG.to_owned())),
            };
            if laenge > RUMPF_GRENZE {
                return None;
            }
            if alles.len() >= anfang.saturating_add(laenge) {
                let rumpf = String::from_utf8_lossy(alles.get(anfang..)?).into_owned();
                return Some((kopf, rumpf));
            }
        }
    }

    let anfang = kopfende.unwrap_or(alles.len());
    let kopf = String::from_utf8_lossy(alles.get(..anfang)?).into_owned();
    let rumpf = String::from_utf8_lossy(alles.get(anfang..)?).into_owned();
    Some((kopf, rumpf))
}

/// Die angekündigte Rumpflänge — oder `None`, wenn sie strittig ist.
///
/// Zwei `Content-Length` mit verschiedenen Zahlen heißen: zwei Auffassungen
/// davon, wo die Anfrage endet. Hier steht kein Vermittler davor, der die
/// andere hätte, also ist der Schaden heute keiner. Aber eine Anfrage, über
/// deren Ende sich streiten lässt, wird nicht beantwortet — das ist die Regel,
/// an der jede Schmuggelei scheitert, bevor sie eine wird.
fn laenge_aus(kopf: &str) -> Option<usize> {
    let mut gefunden: Option<usize> = None;
    for zeile in kopf.lines() {
        let Some((name, wert)) = zeile.split_once(':') else {
            continue;
        };
        if !name.trim().eq_ignore_ascii_case("content-length") {
            continue;
        }
        let gelesen: usize = wert.trim().parse().ok()?;
        if gefunden.is_some_and(|erste| erste != gelesen) {
            return None;
        }
        gefunden = Some(gelesen);
    }
    Some(gefunden.unwrap_or(0))
}

/// Eine Antwort ohne Inhalt außer dem Grund.
///
/// Keine Kopfzeile erlaubt eine fremde Herkunft, und keine nennt eine Fassung
/// oder ein Erzeugnis: was ein Fremder ohne Kennwort erfährt, soll sich auf
/// „nein" beschränken.
fn schlicht(kode: u16, grund: &str) -> String {
    mit_json(kode, &serde_json::json!({ "ok": false, "grund": grund }))
}

/// Ein Fehler in genau der Gestalt, die auch die Oberfläche bekommt.
///
/// `to_user_error` und nichts Eigenes: die Parität aus dem Auftrag ist erst
/// dann eine, wenn ein Fremdprogramm im Fehlerfall dieselben vier Teile sieht
/// wie der Mensch vor dem Fenster — Kennung, Meldung, Ursache, Rat (Z-5).
fn als_fehler(kode: u16, fehler: &AppError) -> String {
    mit_json(
        kode,
        &serde_json::json!({ "ok": false, "fehler": fehler.to_user_error() }),
    )
}

fn mit_json(kode: u16, wert: &serde_json::Value) -> String {
    let rumpf = serde_json::to_string(wert).unwrap_or_else(|_| "{\"ok\":false}".to_owned());
    format!(
        "HTTP/1.1 {kode} \r\nContent-Type: application/json; charset=utf-8\r\n\
         Content-Length: {}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{rumpf}",
        rumpf.len()
    )
}

// ===========================================================================
// Ablage
// ===========================================================================

/// Der Name der Datei, in der die Einstellung liegt.
///
/// Im Wurzelordner und **nicht** im Profil: der Anschluss gehört dem Rechner,
/// nicht der Sammlung. Bedient wird immer die Sammlung, die gerade offen ist —
/// deshalb reicht eine Einstellung, und deshalb ist ein verschlossenes Profil
/// auch über die Schnittstelle verschlossen.
pub const ABLAGE: &str = "schnittstelle.json";

impl Zugang {
    /// Liest die Einstellung. Was fehlt oder unlesbar ist, gilt als **aus**.
    ///
    /// Kein Fehler nach oben, sondern die sichere Voreinstellung. Eine kaputte
    /// Datei darf die Anwendung nicht am Starten hindern — und sie darf erst
    /// recht nicht in „eingeschaltet" münden.
    pub fn laden(wurzel: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(wurzel.join(ABLAGE)) else {
            return Self::default();
        };
        let gelesen: Self = serde_json::from_str(&text).unwrap_or_default();

        // Eingeschaltet ohne Kennwort wäre offen ohne Kennwort. Das kann durch
        // eine von Hand bearbeitete Datei entstehen — und muss als „aus"
        // enden, nicht als „offen".
        if gelesen.eingeschaltet && gelesen.token.len() < 16 {
            tracing::warn!("Schnittstelle war ohne brauchbares Kennwort eingeschaltet — aus");
            return Self::default();
        }
        gelesen
    }

    /// Schreibt die Einstellung — über eine Nebendatei und Umbenennen.
    ///
    /// Wie überall sonst in dieser Anwendung: ein Absturz mitten im Schreiben
    /// hinterlässt die alte Datei, nicht eine halbe.
    pub fn sichern(&self, wurzel: &Path) -> Result<(), AppError> {
        let ziel = wurzel.join(ABLAGE);
        let (weg, mut datei) = eisenbahn_core::paths::reserve_sidecar(&ziel)?;

        let text = serde_json::to_string_pretty(self).map_err(|_| {
            AppError::new(&catalog::API_PORT_BUSY).with_detail("api_settings_serialise")
        })?;
        std::io::Write::write_all(&mut datei, text.as_bytes()).map_err(|fehler| {
            AppError::new(&catalog::API_PORT_BUSY)
                .with_detail(format!("api_settings_write {}", fehler.kind()))
        })?;
        datei.sync_all().map_err(|fehler| {
            AppError::new(&catalog::API_PORT_BUSY)
                .with_detail(format!("api_settings_sync {}", fehler.kind()))
        })?;
        drop(datei);

        std::fs::rename(&weg, &ziel).map_err(|fehler| {
            let _ = std::fs::remove_file(&weg);
            AppError::new(&catalog::API_PORT_BUSY)
                .with_detail(format!("api_settings_rename {}", fehler.kind()))
        })
    }

    /// Was die Oberfläche zeigen darf: alles außer dem Kennwort.
    ///
    /// Das Kennwort geht **nur** dann über diese Grenze, wenn der Nutzer es
    /// eben erzeugt hat und es sehen will. Ein Zustandsabruf, der es jedes Mal
    /// mitschickte, legte es in jedes Protokoll und jede Fehleranzeige.
    pub fn ohne_kennwort(&self) -> serde_json::Value {
        serde_json::json!({
            "eingeschaltet": self.eingeschaltet,
            "umfang": self.umfang,
            "port": self.port,
            "adresse": ADRESSE,
            "hatKennwort": !self.token.is_empty(),
        })
    }
}
