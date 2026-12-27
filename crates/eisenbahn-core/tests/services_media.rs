//! Attachments: copied, not linked; and never reaching outside the data folder.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use eisenbahn_core::db::Database;
use eisenbahn_core::services::media::{MediaKind, MediaService, MAX_MEDIA_BYTES};
use eisenbahn_core::services::{Area, CollectionService, ItemFields, ItemService};

struct Fixture {
    db: Database,
    data_dir: PathBuf,
    source_dir: PathBuf,
    item_id: i64,
}

fn fixture(label: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!(
        "ebv-media-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let data_dir = root.join("data");
    let source_dir = root.join("quelle");
    std::fs::create_dir_all(&source_dir).unwrap();

    let db = Database::open(&data_dir.join("test.db")).unwrap();
    let collection_id = CollectionService::new(&db).ensure_default().unwrap().id;
    let item_id = ItemService::new(&db)
        .create(collection_id, Area::Sammlung, &ItemFields::named("BR 01"))
        .unwrap()
        .id;

    Fixture {
        db,
        data_dir,
        source_dir,
        item_id,
    }
}

impl Fixture {
    fn media(&self) -> MediaService<'_> {
        MediaService::new(&self.db, &self.data_dir)
    }

    /// Writes a file the user might pick, and returns its path.
    fn source_file(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.source_dir.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    fn items(&self) -> ItemService<'_> {
        ItemService::new(&self.db)
    }

    /// A further record in the same collection.
    fn item(&self, name: &str) -> i64 {
        self.items()
            .create(
                self.collection_id(),
                Area::Sammlung,
                &ItemFields::named(name),
            )
            .unwrap()
            .id
    }

    fn collection_id(&self) -> i64 {
        CollectionService::new(&self.db)
            .ensure_default()
            .unwrap()
            .id
    }

    /// A file that passes for a picture.
    fn picture(&self, name: &str) -> PathBuf {
        self.source_file(name, b"\x89PNG\r\n\x1a\n")
    }
}

// --- Copying, not linking ---------------------------------------------------

#[test]
fn an_attached_file_survives_deleting_the_original() {
    // The whole reason files are copied: a collection must not break when the
    // user tidies up their Downloads folder (docs/Architektur.md § 4).
    let f = fixture("copy");
    let source = f.source_file("Lok.jpg", b"\xff\xd8\xff\xe0Bilddaten");

    let entry = f.media().attach(f.item_id, &source).unwrap();
    std::fs::remove_file(&source).unwrap();

    let stored = f.media().resolve(&entry).unwrap();
    assert_eq!(std::fs::read(stored).unwrap(), b"\xff\xd8\xff\xe0Bilddaten");
}

#[test]
fn the_users_original_file_is_left_alone() {
    let f = fixture("nonmove");
    let source = f.source_file("Rechnung.pdf", b"%PDF-1.7");

    f.media().attach(f.item_id, &source).unwrap();

    assert!(
        source.exists(),
        "Die Datei des Nutzers wurde verschoben statt kopiert"
    );
}

#[test]
fn stored_paths_are_relative_so_a_backup_can_move_house() {
    let f = fixture("relative");
    let source = f.source_file("Lok.png", b"\x89PNG");

    let entry = f.media().attach(f.item_id, &source).unwrap();

    assert!(
        !Path::new(&entry.path).is_absolute(),
        "Absoluter Pfad gespeichert: {}",
        entry.path
    );
    assert!(!entry
        .path
        .contains(&f.data_dir.to_string_lossy().to_string()));
    assert!(entry.path.starts_with("media/"));
}

#[test]
fn the_original_file_name_is_kept_for_display() {
    // The stored name is generated, but the user has to recognise their file.
    let f = fixture("display-name");
    let source = f.source_file("Werksfoto 1938.jpg", b"x");

    let entry = f.media().attach(f.item_id, &source).unwrap();

    assert_eq!(entry.original_filename, "Werksfoto 1938.jpg");
    assert!(
        !entry.path.contains("Werksfoto"),
        "Der Nutzer-Dateiname landet im Pfad: {}",
        entry.path
    );
}

#[test]
fn two_files_with_the_same_name_do_not_collide() {
    let f = fixture("collision");
    let first = f.source_file("IMG_0001.jpg", b"erstes Bild");
    std::fs::create_dir_all(f.source_dir.join("zweite-kamera")).unwrap();
    let second = f.source_dir.join("zweite-kamera").join("IMG_0001.jpg");
    std::fs::write(&second, b"zweites Bild").unwrap();

    let a = f.media().attach(f.item_id, &first).unwrap();
    let b = f.media().attach(f.item_id, &second).unwrap();

    assert_ne!(a.path, b.path);
    assert_eq!(
        std::fs::read(f.media().resolve(&a).unwrap()).unwrap(),
        b"erstes Bild"
    );
    assert_eq!(
        std::fs::read(f.media().resolve(&b).unwrap()).unwrap(),
        b"zweites Bild"
    );
}

// --- What is accepted -------------------------------------------------------

#[test]
fn an_executable_is_refused_before_anything_is_copied() {
    let f = fixture("reject");
    let source = f.source_file("programm.exe", b"MZ");

    let error = f.media().attach(f.item_id, &source).unwrap_err();

    assert_eq!(error.to_user_error().code, "EBV-MEDIA-0001");
    assert!(f.media().images(f.item_id).unwrap().is_empty());
    assert!(f.media().documents(f.item_id).unwrap().is_empty());
}

#[test]
fn an_oversized_file_is_refused_with_both_numbers() {
    let f = fixture("toobig");
    let source = f.source_dir.join("riesig.jpg");
    let file = std::fs::File::create(&source).unwrap();
    file.set_len(MAX_MEDIA_BYTES + 1).unwrap();
    drop(file);

    let shown = f
        .media()
        .attach(f.item_id, &source)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-MEDIA-0002");
    let reason = shown.reason.unwrap_or_default();
    assert!(
        reason.contains("50"),
        "Die Grenze sollte genannt werden: {reason}"
    );
}

#[test]
fn a_missing_source_file_is_reported_not_crashed() {
    let f = fixture("nosource");
    let error = f
        .media()
        .attach(f.item_id, &f.source_dir.join("gibtesnicht.jpg"))
        .unwrap_err();

    assert!(error.to_user_error().code.starts_with("EBV-"));
}

#[test]
fn no_orphan_file_is_left_behind_when_the_row_fails() {
    // A file with no row would sit in the folder forever, invisible in the
    // interface and impossible to remove.
    let f = fixture("orphan");
    let source = f.source_file("Lok.jpg", b"x");

    // A record id that does not exist makes the insert fail on the foreign key.
    let error = f.media().attach(999_999, &source);
    assert!(error.is_err());

    let media_dir = f.data_dir.join("media");
    let leftovers: Vec<_> = walk(&media_dir);
    assert!(leftovers.is_empty(), "Verwaiste Dateien: {leftovers:?}");
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            found.extend(walk(&path));
        } else {
            found.push(path);
        }
    }
    found
}

// --- Images, documents, order ----------------------------------------------

#[test]
fn images_and_documents_are_kept_apart() {
    let f = fixture("split");
    f.media()
        .attach(f.item_id, &f.source_file("Lok.jpg", b"x"))
        .unwrap();
    f.media()
        .attach(f.item_id, &f.source_file("Beleg.pdf", b"%PDF"))
        .unwrap();

    assert_eq!(f.media().images(f.item_id).unwrap().len(), 1);
    assert_eq!(f.media().documents(f.item_id).unwrap().len(), 1);
    assert!(f.data_dir.join("media").exists());
    assert!(f.data_dir.join("documents").exists());
}

#[test]
fn the_first_image_becomes_the_catalogue_tile_automatically() {
    // A record with pictures whose catalogue tile is blank looks broken.
    let f = fixture("primary");
    let first = f
        .media()
        .attach(f.item_id, &f.source_file("eins.jpg", b"1"))
        .unwrap();
    f.media()
        .attach(f.item_id, &f.source_file("zwei.jpg", b"2"))
        .unwrap();

    let primary = f.media().primary_image(f.item_id).unwrap().unwrap();

    assert_eq!(primary.id, first.id);
}

#[test]
fn only_one_image_at_a_time_is_the_catalogue_tile() {
    let f = fixture("primary-single");
    f.media()
        .attach(f.item_id, &f.source_file("eins.jpg", b"1"))
        .unwrap();
    let second = f
        .media()
        .attach(f.item_id, &f.source_file("zwei.jpg", b"2"))
        .unwrap();

    f.media().set_primary_image(second.id).unwrap();

    let primaries: Vec<_> = f
        .media()
        .images(f.item_id)
        .unwrap()
        .into_iter()
        .filter(|entry| entry.is_primary)
        .collect();
    assert_eq!(primaries.len(), 1);
    assert_eq!(primaries[0].id, second.id);
}

#[test]
fn removing_the_catalogue_tile_promotes_the_next_image() {
    let f = fixture("primary-removed");
    let first = f
        .media()
        .attach(f.item_id, &f.source_file("eins.jpg", b"1"))
        .unwrap();
    let second = f
        .media()
        .attach(f.item_id, &f.source_file("zwei.jpg", b"2"))
        .unwrap();

    f.media().remove(MediaKind::Image, first.id).unwrap();

    let primary = f.media().primary_image(f.item_id).unwrap();
    assert_eq!(primary.map(|entry| entry.id), Some(second.id));
}

#[test]
fn the_user_order_survives_a_reload() {
    let f = fixture("order");
    let a = f
        .media()
        .attach(f.item_id, &f.source_file("a.jpg", b"a"))
        .unwrap();
    let b = f
        .media()
        .attach(f.item_id, &f.source_file("b.jpg", b"b"))
        .unwrap();
    let c = f
        .media()
        .attach(f.item_id, &f.source_file("c.jpg", b"c"))
        .unwrap();

    f.media()
        .reorder(MediaKind::Image, &[c.id, a.id, b.id])
        .unwrap();

    let order: Vec<i64> = f
        .media()
        .images(f.item_id)
        .unwrap()
        .into_iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(order, vec![c.id, a.id, b.id]);
}

#[test]
fn removing_an_attachment_takes_its_file_with_it() {
    let f = fixture("remove");
    let entry = f
        .media()
        .attach(f.item_id, &f.source_file("weg.jpg", b"x"))
        .unwrap();
    let stored = entry.absolute_path(&f.data_dir);
    assert!(stored.exists());

    f.media().remove(MediaKind::Image, entry.id).unwrap();

    assert!(!stored.exists(), "Die Datei blieb liegen");
    assert!(f.media().images(f.item_id).unwrap().is_empty());
}

#[test]
fn a_caption_can_be_set_and_cleared() {
    let f = fixture("title");
    let entry = f
        .media()
        .attach(f.item_id, &f.source_file("Lok.jpg", b"x"))
        .unwrap();

    f.media()
        .set_title(MediaKind::Image, entry.id, Some("  Werksfoto  "))
        .unwrap();
    assert_eq!(
        f.media()
            .get(MediaKind::Image, entry.id)
            .unwrap()
            .title
            .as_deref(),
        Some("Werksfoto")
    );

    f.media()
        .set_title(MediaKind::Image, entry.id, Some("   "))
        .unwrap();
    assert_eq!(
        f.media().get(MediaKind::Image, entry.id).unwrap().title,
        None
    );
}

// --- Duplicating (closes the gap from #7) -----------------------------------

#[test]
fn duplicating_a_record_gives_the_copy_its_own_files() {
    // Copying only the rows would give two records one set of files; removing
    // either would break the other.
    let f = fixture("duplicate");
    f.media()
        .attach(f.item_id, &f.source_file("Lok.jpg", b"Bild"))
        .unwrap();
    f.media()
        .attach(f.item_id, &f.source_file("Beleg.pdf", b"%PDF"))
        .unwrap();

    let (copy, _) = f.items().duplicate(f.item_id, &f.media()).unwrap();

    assert_eq!(f.media().images(copy.id).unwrap().len(), 1);
    assert_eq!(f.media().documents(copy.id).unwrap().len(), 1);
    let original_paths: Vec<String> = f
        .media()
        .images(f.item_id)
        .unwrap()
        .into_iter()
        .map(|entry| entry.path)
        .collect();
    let copy_paths: Vec<String> = f
        .media()
        .images(copy.id)
        .unwrap()
        .into_iter()
        .map(|entry| entry.path)
        .collect();

    assert_eq!(copy_paths.len(), 1);
    assert!(
        !original_paths.iter().any(|path| copy_paths.contains(path)),
        "Original und Kopie teilen sich eine Datei"
    );

    // Removing the original's picture must leave the copy's intact.
    let original_image = f.media().images(f.item_id).unwrap()[0].clone();
    f.media()
        .remove(MediaKind::Image, original_image.id)
        .unwrap();
    let copy_image = f.media().images(copy.id).unwrap()[0].clone();
    assert!(copy_image.absolute_path(&f.data_dir).exists());
}

#[test]
fn a_missing_original_does_not_abort_the_whole_duplication() {
    let f = fixture("duplicate-missing");
    let entry = f
        .media()
        .attach(f.item_id, &f.source_file("weg.jpg", b"x"))
        .unwrap();
    f.media()
        .attach(f.item_id, &f.source_file("da.jpg", b"y"))
        .unwrap();
    std::fs::remove_file(entry.absolute_path(&f.data_dir)).unwrap();

    let (copy, _) = f.items().duplicate(f.item_id, &f.media()).unwrap();

    assert_eq!(
        f.media().images(copy.id).unwrap().len(),
        1,
        "Das noch vorhandene Bild hätte mitkommen müssen"
    );
}

// --- Security (Z-9) ---------------------------------------------------------

#[test]
fn a_stored_path_that_escapes_the_data_folder_is_refused() {
    // Could arrive through a restored backup or a hand-edited database. This
    // is the one place a stored path becomes a real one.
    let f = fixture("escape");
    let entry = f
        .media()
        .attach(f.item_id, &f.source_file("Lok.jpg", b"x"))
        .unwrap();

    let outside = f.data_dir.parent().unwrap().join("geheim.txt");
    std::fs::write(&outside, b"vertraulich").unwrap();
    f.db.with_connection(|conn| {
        conn.execute(
            "UPDATE item_images SET path = ?1 WHERE id = ?2",
            rusqlite::params!["../geheim.txt", entry.id],
        )
    })
    .unwrap();

    let tampered = f.media().get(MediaKind::Image, entry.id).unwrap();
    let error = f.media().resolve(&tampered).unwrap_err();

    assert_eq!(error.to_user_error().code, "EBV-IO-0003");
}

#[test]
fn a_missing_file_is_reported_as_missing_not_as_a_crash() {
    let f = fixture("gone");
    let entry = f
        .media()
        .attach(f.item_id, &f.source_file("Lok.jpg", b"x"))
        .unwrap();
    std::fs::remove_file(entry.absolute_path(&f.data_dir)).unwrap();

    let shown = f.media().resolve(&entry).unwrap_err().to_user_error();

    assert_eq!(shown.code, "EBV-MEDIA-0003");
    assert!(shown.remedy.contains("erneut"));
}

#[test]
fn missing_files_are_listed_so_the_user_learns_before_they_need_them() {
    let f = fixture("missing-list");
    let gone = f
        .media()
        .attach(f.item_id, &f.source_file("weg.jpg", b"x"))
        .unwrap();
    f.media()
        .attach(f.item_id, &f.source_file("da.jpg", b"y"))
        .unwrap();
    std::fs::remove_file(gone.absolute_path(&f.data_dir)).unwrap();

    let missing = f.media().missing_files(f.item_id).unwrap();

    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].id, gone.id);
}

#[test]
fn attachments_disappear_when_their_record_is_purged() {
    let f = fixture("cascade");
    f.media()
        .attach(f.item_id, &f.source_file("Lok.jpg", b"x"))
        .unwrap();

    f.items().delete(f.item_id).unwrap();
    f.items().purge(f.item_id, &f.media()).unwrap();

    assert!(f.media().images(f.item_id).unwrap().is_empty());
}

// --- Hauptbilder einer ganzen Sammlung (Katalog) -----------------------------

#[test]
fn hauptbilder_kommen_in_einem_zug_statt_datensatz_fuer_datensatz() {
    // Der Katalog zeigt bis zu tausend Kacheln. Ein Abruf je Datensatz wären
    // tausend Wege über die Brücke — und ohne diese Abfrage zeigte er gar kein
    // Bild.
    let f = fixture("hauptbilder");
    let media = f.media();
    let sammlung = f.collection_id();

    let mit_bild = f.item("Mit Bild");
    let zweites = f.item("Auch mit Bild");
    let ohne = f.item("Ohne Bild");

    let erstes_bild = media.attach(mit_bild, &f.picture("a.png")).unwrap();
    media.attach(zweites, &f.picture("b.png")).unwrap();

    let karte = media.primary_images(sammlung).unwrap();

    assert_eq!(
        karte.len(),
        2,
        "Erwartet werden genau die Datensätze mit Bild"
    );
    assert_eq!(
        karte
            .iter()
            .find(|(item, _)| *item == mit_bild)
            .map(|(_, id)| *id),
        Some(erstes_bild.id)
    );
    assert!(
        !karte.iter().any(|(item, _)| *item == ohne),
        "Ein Datensatz ohne Bild darf nicht in der Karte stehen"
    );
}

#[test]
fn die_karte_folgt_dem_gesetzten_hauptbild() {
    let f = fixture("hauptbild-wechsel");
    let media = f.media();
    let sammlung = f.collection_id();
    let item = f.item("Zwei Bilder");

    media.attach(item, &f.picture("erst.png")).unwrap();
    let zweites = media.attach(item, &f.picture("dann.png")).unwrap();
    media.set_primary_image(zweites.id).unwrap();

    let karte = media.primary_images(sammlung).unwrap();

    assert_eq!(karte, vec![(item, zweites.id)]);
}

#[test]
fn eine_kopie_behaelt_beschriftung_und_hauptbild() {
    // `copy_all` reichte nur den ursprünglichen Dateinamen an `insert_row` —
    // und `insert_row` macht daraus einen Eintrag ohne Beschriftung und erklärt
    // das erste Bild zum Hauptbild. Beim Duplizieren und beim Kopieren in einen
    // anderen Bereich verlor die Kopie damit die Beschriftungen und zeigte im
    // Katalog ein anderes Bild als das Original (#216).
    let f = fixture("kopie-metadaten");
    let media = f.media();
    let quelle = f.item("Mit Beschriftung");
    let ziel = f.item("Kopie");

    let erst = media.attach(quelle, &f.picture("erst.png")).unwrap();
    let dann = media.attach(quelle, &f.picture("dann.png")).unwrap();
    media
        .set_title(MediaKind::Image, erst.id, Some("Führerstand"))
        .unwrap();
    // Nicht das erste: genau das ist der Unterschied, den die Kopie verlor.
    media.set_primary_image(dann.id).unwrap();

    media.copy_all(quelle, ziel).unwrap();

    let bilder = media.images(ziel).unwrap();
    assert_eq!(bilder.len(), 2);
    assert_eq!(
        bilder[0].title.as_deref(),
        Some("Führerstand"),
        "Die Beschriftung ging beim Kopieren verloren"
    );
    let hauptbild = bilder
        .iter()
        .find(|eintrag| eintrag.is_primary)
        .expect("Die Kopie hat kein Hauptbild");
    assert_eq!(
        hauptbild.original_filename, dann.original_filename,
        "Die Kopie zeigt ein anderes Hauptbild als das Original"
    );
}

#[test]
fn ein_pfad_aus_dem_datenordner_heraus_loescht_nichts_daneben() {
    // `resolve()` benennt die Gefahr selbst: „a restored backup or a
    // hand-edited file could carry `../../` — and this is the one place that
    // turns a stored path into a real one (Z-9)." Es war nicht die eine
    // Stelle. `remove()` hängte den gespeicherten Pfad ungeprüft an den
    // Datenordner und rief `remove_file` (#221).
    let f = fixture("pfad-ausbruch");
    let media = f.media();
    let item = f.item("Mit fremdem Pfad");
    let angehaengt = media.attach(item, &f.picture("echt.png")).unwrap();

    // Eine Datei außerhalb des Datenordners, wie sie im Heimatverzeichnis läge.
    let daneben = f.data_dir.parent().unwrap().join("ebv-fremde-datei.txt");
    std::fs::write(&daneben, b"Rechnungen").unwrap();

    // Und ein Eintrag, der dorthin zeigt — so, wie er aus einer
    // zurückgespielten fremden Sicherung käme.
    f.db.with_connection(|conn| {
        conn.execute(
            "UPDATE item_images SET path = ?1 WHERE id = ?2",
            rusqlite::params!["../ebv-fremde-datei.txt", angehaengt.id],
        )
    })
    .unwrap();

    let ergebnis = media.remove(MediaKind::Image, angehaengt.id);

    assert!(
        daneben.exists(),
        "Eine Datei außerhalb des Datenordners wurde gelöscht"
    );
    // Die Zeile darf trotzdem verschwinden — einen Eintrag, den man nicht
    // loswird, ist keine Lösung.
    assert!(ergebnis.is_ok(), "Der Eintrag ließ sich nicht entfernen");
    assert!(media.images(item).unwrap().is_empty());

    let _ = std::fs::remove_file(&daneben);
}

#[test]
fn ein_fremder_pfad_wird_auch_beim_kopieren_nicht_gelesen() {
    let f = fixture("pfad-ausbruch-kopie");
    let media = f.media();
    let quelle = f.item("Quelle");
    let ziel = f.item("Ziel");
    let angehaengt = media.attach(quelle, &f.picture("echt.png")).unwrap();

    let daneben = f.data_dir.parent().unwrap().join("ebv-fremde-kopie.txt");
    std::fs::write(&daneben, b"Rechnungen").unwrap();
    f.db.with_connection(|conn| {
        conn.execute(
            "UPDATE item_images SET path = ?1 WHERE id = ?2",
            rusqlite::params!["../ebv-fremde-kopie.txt", angehaengt.id],
        )
    })
    .unwrap();

    media.copy_all(quelle, ziel).unwrap();

    assert!(
        media.images(ziel).unwrap().is_empty(),
        "Ein Anhang außerhalb des Datenordners wurde mitkopiert"
    );

    let _ = std::fs::remove_file(&daneben);
}

#[test]
fn eine_kopie_sagt_es_wenn_dateien_fehlten() {
    // `copy_all` übersprang einen Anhang, dessen Datei fehlt, und machte
    // weiter. Die Begründung — „Skipping keeps the copy usable" — ist für das
    // Duplizieren richtig; nur erfuhr der Nutzer nichts davon. Die Statuszeile
    // meldete „Datensatz dupliziert", und die Kopie hatte stillschweigend
    // weniger Bilder als das Original (#232).
    let f = fixture("kopie-fehlende-datei");
    let media = f.media();
    let quelle = f.item("Mit Lücke");
    let ziel = f.item("Kopie");

    let heil = media.attach(quelle, &f.picture("heil.png")).unwrap();
    let weg = media.attach(quelle, &f.picture("weg.png")).unwrap();
    std::fs::remove_file(f.data_dir.join(&weg.path)).unwrap();

    let bericht = media.copy_all(quelle, ziel).unwrap();

    assert_eq!(bericht.copied, 1);
    assert_eq!(
        bericht.missing, 1,
        "Der übersprungene Anhang wird verschwiegen"
    );
    assert_eq!(media.images(ziel).unwrap().len(), 1);
    assert_eq!(
        media.images(ziel).unwrap()[0].original_filename,
        heil.original_filename
    );
}

#[test]
fn eine_vollstaendige_kopie_meldet_keine_luecke() {
    let f = fixture("kopie-ohne-luecke");
    let media = f.media();
    let quelle = f.item("Vollständig");
    let ziel = f.item("Kopie");
    media.attach(quelle, &f.picture("eins.png")).unwrap();

    let bericht = media.copy_all(quelle, ziel).unwrap();

    assert_eq!(bericht.copied, 1);
    assert_eq!(bericht.missing, 0);
}

// --- Symlinks aus dem Datenordner heraus (#346) ------------------------------

#[cfg(unix)]
#[test]
fn ein_symlink_aus_dem_datenordner_heraus_wird_beim_duplizieren_nicht_mitkopiert() {
    // Der Zwilling von #329, nur andersherum. `copy_all` prüfte den
    // gespeicherten Pfad **lexikalisch**: keine `..`, nicht absolut, also in
    // Ordnung. Danach las es mit `std::fs::copy`.
    //
    // Wird eine verwaltete Datei durch einen Symlink ersetzt, der aus dem
    // Datenordner hinausführt, ist der gespeicherte Pfad unauffällig — und die
    // Anwendung kopiert die fremde Datei in die Sammlung. Sie liegt dann dort
    // als Anhang eines Modells, und niemand weiß mehr, woher sie kam.
    let f = fixture("symlink-duplizieren");
    let original = f.item_id;
    let quelle = f.source_file("Lok.jpg", b"eigenes Bild");
    f.media().attach(original, &quelle).unwrap();

    // Etwas Fremdes außerhalb des Datenordners.
    let fremd = f.data_dir.parent().unwrap().join("fremd-geheim.txt");
    std::fs::write(&fremd, b"was hier nicht hingehoert").unwrap();

    // Und die verwaltete Datei dagegen austauschen.
    let verwaltet = f.media().images(original).unwrap();
    let pfad = f.data_dir.join(&verwaltet[0].path);
    std::fs::remove_file(&pfad).unwrap();
    std::os::unix::fs::symlink(&fremd, &pfad).unwrap();

    let kopie = f
        .items()
        .create(1, Area::Sammlung, &ItemFields::named("Kopie"))
        .unwrap()
        .id;
    let bericht = f.media().copy_all(original, kopie).unwrap();

    assert_eq!(bericht.copied, 0, "die fremde Datei wurde mitkopiert");
    assert!(
        bericht.missing >= 1,
        "der übersprungene Anhang steht nicht im Bericht"
    );

    // Und nichts davon liegt jetzt im Datenordner.
    let angekommen = f.media().images(kopie).unwrap();
    for eintrag in angekommen {
        let inhalt = std::fs::read(f.data_dir.join(&eintrag.path)).unwrap_or_default();
        assert_ne!(
            inhalt, b"was hier nicht hingehoert",
            "die fremde Datei ist in der Sammlung gelandet"
        );
    }

    let _ = std::fs::remove_file(&fremd);
}

#[cfg(unix)]
#[test]
fn ein_symlink_innerhalb_des_datenordners_bleibt_erlaubt() {
    // Die Gegenprobe. Eine Absicherung, die auch das Erlaubte abweist, ist
    // keine — sie ist ein Fehler mit gutem Gewissen.
    let f = fixture("symlink-innen");
    let original = f.item_id;
    let quelle = f.source_file("Lok.jpg", b"eigenes Bild");
    f.media().attach(original, &quelle).unwrap();

    let verwaltet = f.media().images(original).unwrap();
    let pfad = f.data_dir.join(&verwaltet[0].path);
    let daneben = f.data_dir.join("media").join("daneben.bin");
    std::fs::write(&daneben, b"eigenes Bild").unwrap();
    std::fs::remove_file(&pfad).unwrap();
    std::os::unix::fs::symlink(&daneben, &pfad).unwrap();

    let kopie = f
        .items()
        .create(1, Area::Sammlung, &ItemFields::named("Kopie"))
        .unwrap()
        .id;
    let bericht = f.media().copy_all(original, kopie).unwrap();

    assert_eq!(bericht.copied, 1, "ein Verweis innerhalb wurde abgewiesen");
}
