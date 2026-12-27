//! Mehrere Nutzer an einem Rechner (#361).
//!
//! Die eine Zusage, die diese Datei trägt: **ein Profil sieht das andere
//! nicht.** Alles Übrige — Anlegen, Umbenennen, Entfernen — ist Bequemlichkeit;
//! die Abschottung ist der Grund, warum es Profile überhaupt gibt.
//!
//! Die zweite, gleich wichtige: **wer kein Profil anlegt, merkt nichts davon.**
//! Der Zielnutzer ist ein nichttechnischer Anwender, und ein Auswahlbildschirm
//! vor der eigenen Modellbahnsammlung ist für ihn eine Hürde ohne Gegenwert.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use eisenbahn_core::paths;
use eisenbahn_core::services::profile::{Profile, ProfileService, Startbefund};

/// Was `startbefund()` an ein geöffnetes Profil herausgibt — sonst nichts.
///
/// Bis #489 stand dieselbe Funktion als `ProfileService::restore_last` im Kern.
/// Seit der Start die **Gründe** unterscheidet (`Startbefund`), hatte sie dort
/// keinen Aufrufer mehr — `lose_dienste.rs` hat das gemeldet. Hier ist sie
/// weiterhin nützlich: Diese Tests fragen an vielen Stellen nur „ist ein Profil
/// offen?", und die Antwort in ein `matches!` zu falten macht sie nicht klarer.
fn wiederhergestellt() -> Option<Profile> {
    match ProfileService::startbefund() {
        Startbefund::Geoeffnet(profil) => Some(profil),
        _ => None,
    }
}

/// Serialisiert die Tests dieser Datei.
///
/// `DATA_DIR_ENV` und das gewählte Profil sind Zustand des **Prozesses**, und
/// `cargo test` lässt die Tests einer Datei nebenläufig laufen. Ohne dieses
/// Schloss sähe ein Test den Wurzelordner eines anderen — und zwar mal so und
/// mal so.
///
/// Ein Kennzeichen auf der Kommandozeile (`--test-threads=1`) täte dasselbe und
/// wäre die schlechtere Lösung: es steht nicht in der Datei, die es braucht,
/// und `just verify` ruft `cargo test` ohne es.
static EINZELN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Ein eigener Datenwurzelordner je Test — die Profile liegen sonst im echten.
struct Aufbau {
    wurzel: PathBuf,
    _schloss: std::sync::MutexGuard<'static, ()>,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        paths::set_active_profile(None);
        // Auch der gemerkte Startbefund ist Zustand des **Prozesses** (#489):
        // ein Befund von vorhin machte den nächsten Test von seinem Vorgänger
        // abhängig.
        ProfileService::befund_merken(&Startbefund::OhneProfil);
        std::env::remove_var(paths::DATA_DIR_ENV);
        let _ = std::fs::remove_dir_all(&self.wurzel);
    }
}

/// Legt einen frischen Datenwurzelordner an und richtet die Umgebung darauf.
fn aufbau(label: &str) -> Aufbau {
    // Ein vergiftetes Schloss ist hier kein Grund aufzuhören: es heißt nur,
    // dass ein früherer Test gescheitert ist, und dieser soll trotzdem laufen.
    let schloss = EINZELN
        .lock()
        .unwrap_or_else(|vergiftet| vergiftet.into_inner());

    let wurzel = std::env::temp_dir().join(format!("ebv-profil-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&wurzel);
    std::fs::create_dir_all(&wurzel).unwrap();
    std::env::set_var(paths::DATA_DIR_ENV, &wurzel);
    paths::set_active_profile(None);
    Aufbau {
        wurzel,
        _schloss: schloss,
    }
}

// --- Ohne Profil bleibt alles, wie es war -----------------------------------

#[test]
fn ohne_profil_liegt_die_sammlung_da_wo_sie_immer_lag() {
    // Der wichtigste Test der Datei. Eine Fassung, die den Bestand beim ersten
    // Start verschiebt, verliert ihn für jeden, der die Anwendung danach in
    // einer älteren Fassung öffnet — und für jeden, der ein Backup zurückspielt.
    let _a = aufbau("ohne");

    let ohne_profil = paths::data_dir().unwrap();

    assert_eq!(
        ohne_profil,
        paths::root_dir().unwrap(),
        "Ohne Profil muss der Datenordner der Wurzelordner sein"
    );
    assert!(
        ProfileService::list().unwrap().is_empty(),
        "Ohne Zutun gibt es kein Profil"
    );
    assert!(
        !ProfileService::wird_gewaehlt().unwrap(),
        "Ohne Profil darf beim Start nichts gefragt werden"
    );
}

#[test]
fn ein_einziges_profil_wird_ohne_frage_geoeffnet() {
    // Gefragt wird erst, wenn es etwas zu wählen gibt. Ein Auswahlbildschirm
    // mit genau einem Knopf ist ein Klick ohne Entscheidung.
    let _a = aufbau("eines");
    ProfileService::create("Vater").unwrap();

    assert!(!ProfileService::wird_gewaehlt().unwrap());
}

#[test]
fn ab_zwei_profilen_wird_gefragt() {
    let _a = aufbau("zwei");
    ProfileService::create("Vater").unwrap();
    ProfileService::create("Sohn").unwrap();

    assert!(ProfileService::wird_gewaehlt().unwrap());
}

#[test]
fn wer_ohne_profil_gewaehlt_hat_wird_nicht_wieder_gefragt() {
    // Ein gewähltes Profil öffnet sich beim nächsten Start von selbst. Die
    // Sammlung ohne Profil ist eine Wahl wie jede andere.
    let _a = aufbau("ohne-gewaehlt");
    ProfileService::create("Vater").unwrap();
    let sohn = ProfileService::create("Sohn").unwrap();
    assert!(ProfileService::wird_gewaehlt().unwrap());

    ProfileService::forget().unwrap();
    assert!(!ProfileService::wird_gewaehlt().unwrap());

    ProfileService::remember(&sohn.slug).unwrap();
    ProfileService::remove(&sohn.slug).unwrap();
    ProfileService::create("Tochter").unwrap();
    assert!(
        ProfileService::wird_gewaehlt().unwrap(),
        "Ein entferntes Profil ist keine Entscheidung für die Sammlung ohne Profil"
    );

    ProfileService::forget().unwrap();
    for profil in ProfileService::list().unwrap() {
        ProfileService::remove(&profil.slug).unwrap();
    }
    ProfileService::create("Onkel").unwrap();
    ProfileService::create("Tante").unwrap();
    assert!(
        ProfileService::wird_gewaehlt().unwrap(),
        "Mit dem letzten Profil endet auch die Entscheidung gegen Profile"
    );
}

// --- Die Abschottung ---------------------------------------------------------

#[test]
fn ein_profil_sieht_die_daten_des_anderen_nicht() {
    let _a = aufbau("abschottung");
    let vater = ProfileService::create("Vater").unwrap();
    let sohn = ProfileService::create("Sohn").unwrap();

    paths::set_active_profile(Some(&vater.slug));
    let vaters_ordner = paths::data_dir().unwrap();
    paths::set_active_profile(Some(&sohn.slug));
    let sohns_ordner = paths::data_dir().unwrap();

    assert_ne!(vaters_ordner, sohns_ordner);
    assert!(
        !vaters_ordner.starts_with(&sohns_ordner) && !sohns_ordner.starts_with(&vaters_ordner),
        "Ein Profilordner liegt im anderen: {vaters_ordner:?} / {sohns_ordner:?}"
    );
}

#[test]
fn jedes_profil_hat_eigene_datenbank_medien_und_sicherungen() {
    // Alles, was Nutzerdaten trägt, muss mitwandern. Eine gemeinsame
    // Sicherungsablage hieße, dass der eine die Sammlung des anderen
    // zurückspielen kann.
    let _a = aufbau("ordner");
    let vater = ProfileService::create("Vater").unwrap();
    let sohn = ProfileService::create("Sohn").unwrap();

    let orte = |slug: &str| {
        paths::set_active_profile(Some(slug));
        (
            paths::database_file().unwrap(),
            paths::media_dir().unwrap(),
            paths::documents_dir().unwrap(),
            paths::backups_dir().unwrap(),
        )
    };
    let v = orte(&vater.slug);
    let s = orte(&sohn.slug);

    assert_ne!(v.0, s.0, "Datenbank");
    assert_ne!(v.1, s.1, "Bilder");
    assert_ne!(v.2, s.2, "Dokumente");
    assert_ne!(v.3, s.3, "Sicherungen");
}

#[test]
fn das_log_bleibt_gemeinsam() {
    // Bewusst: Logs tragen keine Nutzerdaten (Z-6), und ein Supportfall
    // betrifft die Anwendung, nicht ein Profil. Ein Logordner je Profil hieße,
    // dass die Diagnose die Hälfte nicht sieht.
    let _a = aufbau("log");
    let vater = ProfileService::create("Vater").unwrap();

    let ohne = paths::log_dir().unwrap();
    paths::set_active_profile(Some(&vater.slug));

    assert_eq!(paths::log_dir().unwrap(), ohne);
}

// --- Namen und Kennungen -----------------------------------------------------

#[test]
fn ein_name_mit_pfadtrennern_bricht_nicht_aus() {
    // Der Name kommt aus einem Textfeld. Er darf keinen Ordner bestimmen, der
    // außerhalb der Profilablage liegt.
    let _a = aufbau("ausbruch");

    for boeser in ["../fremd", "..", "/etc/passwd", "a/b", "a\\b", "."] {
        let Ok(profil) = ProfileService::create(boeser) else {
            continue; // Abgelehnt ist ebenfalls in Ordnung.
        };
        paths::set_active_profile(Some(&profil.slug));
        let ordner = paths::data_dir().unwrap();
        assert!(
            ordner.starts_with(paths::profiles_root().unwrap()),
            "„{boeser}“ führte nach {ordner:?}"
        );
    }
}

#[test]
fn ein_name_ohne_brauchbare_zeichen_wird_abgelehnt() {
    let _a = aufbau("leer");

    for leer in ["", "   ", "///", "..."] {
        assert!(
            ProfileService::create(leer).is_err(),
            "„{leer}“ hätte abgelehnt werden müssen"
        );
    }
}

#[test]
fn zwei_profile_mit_demselben_namen_gehen_nicht() {
    // Sonst zeigten beide auf denselben Ordner, und die Abschottung wäre keine.
    let _a = aufbau("doppelt");
    ProfileService::create("Vater").unwrap();

    let fehler = ProfileService::create("Vater").unwrap_err().to_user_error();

    assert!(fehler.code.starts_with("EBV-"), "{fehler:?}");
    assert!(!fehler.remedy.is_empty(), "Ein Fehler ohne Rat ist keiner");
}

#[test]
fn der_name_bleibt_lesbar_auch_wenn_die_kennung_es_nicht_ist() {
    // Der Nutzer sieht seinen Namen, nicht die Kennung. „Müllers Anlage" darf
    // nicht als „m-llers-anlage" in der Auswahl stehen.
    let _a = aufbau("lesbar");

    let profil = ProfileService::create("Müllers Anlage").unwrap();

    assert_eq!(profil.name, "Müllers Anlage");
    assert!(
        profil
            .slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-'),
        "Die Kennung taugt nicht als Ordnername: {}",
        profil.slug
    );
}

// --- Verwalten ---------------------------------------------------------------

#[test]
fn ein_profil_laesst_sich_umbenennen_ohne_umzuziehen() {
    // Der Ordner bleibt, wo er ist: ein Umzug bei jeder Umbenennung wäre eine
    // Gelegenheit, Daten zu verlieren, für einen rein kosmetischen Gewinn.
    let _a = aufbau("umbenennen");
    let profil = ProfileService::create("Vater").unwrap();
    paths::set_active_profile(Some(&profil.slug));
    let vorher = paths::data_dir().unwrap();

    ProfileService::rename(&profil.slug, "Papa").unwrap();

    assert_eq!(paths::data_dir().unwrap(), vorher);
    let liste = ProfileService::list().unwrap();
    assert_eq!(liste[0].name, "Papa");
    assert_eq!(liste[0].slug, profil.slug);
}

#[test]
fn ein_entferntes_profil_nimmt_die_daten_nicht_mit() {
    // Die Voreinstellung ist „behalten". Wer ein Profil aus der Liste nimmt,
    // will es meist aus der Liste nehmen — nicht die Sammlung löschen.
    let _a = aufbau("entfernen");
    let profil = ProfileService::create("Vater").unwrap();
    paths::set_active_profile(Some(&profil.slug));
    let ordner = paths::data_dir().unwrap();
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(ordner.join("eisenbahnverwaltung.db"), b"Sammlung").unwrap();
    paths::set_active_profile(None);

    ProfileService::remove(&profil.slug).unwrap();

    assert!(ProfileService::list().unwrap().is_empty());
    assert!(
        ordner.join("eisenbahnverwaltung.db").is_file(),
        "Die Sammlung wurde mitentfernt"
    );
}

#[test]
fn ein_profil_das_es_nicht_gibt_laesst_sich_nicht_oeffnen() {
    let _a = aufbau("unbekannt");
    ProfileService::create("Vater").unwrap();

    let fehler = ProfileService::open("gibtsnicht")
        .unwrap_err()
        .to_user_error();

    assert!(fehler.code.starts_with("EBV-"), "{fehler:?}");
}

#[test]
fn das_zuletzt_geoeffnete_profil_wird_gemerkt() {
    // Wer immer dasselbe Profil nimmt, soll nicht jedes Mal dieselbe Wahl
    // treffen müssen — die Auswahl kann es vorbelegen.
    let _a = aufbau("zuletzt");
    let vater = ProfileService::create("Vater").unwrap();
    ProfileService::create("Sohn").unwrap();

    ProfileService::open(&vater.slug).unwrap();

    assert_eq!(
        ProfileService::last_opened().unwrap().as_deref(),
        Some(vater.slug.as_str())
    );
}

#[test]
fn der_weg_zurueck_zum_ordner_ohne_profil_steht_offen() {
    // Wer ein Profil ausprobiert und feststellt, dass seine Sammlung woanders
    // liegt, darf darin nicht festsitzen.
    let _a = aufbau("verlassen");
    let profil = ProfileService::create("Vater").unwrap();
    ProfileService::open(&profil.slug).unwrap();
    assert_ne!(paths::data_dir().unwrap(), paths::root_dir().unwrap());

    ProfileService::leave().unwrap();

    assert_eq!(paths::data_dir().unwrap(), paths::root_dir().unwrap());
    assert_eq!(ProfileService::last_opened().unwrap(), None);
    assert_eq!(
        ProfileService::list().unwrap().len(),
        1,
        "Das Profil bleibt in der Liste, nur geöffnet ist es nicht mehr"
    );
}

#[test]
fn der_start_stellt_das_zuletzt_geoeffnete_profil_wieder_her() {
    let _a = aufbau("wiederherstellen");
    let vater = ProfileService::create("Vater").unwrap();
    ProfileService::create("Sohn").unwrap();
    ProfileService::open(&vater.slug).unwrap();
    let ordner = paths::data_dir().unwrap();

    // So sieht der nächste Start aus: der Prozess weiß von nichts.
    paths::set_active_profile(None);
    let wieder = wiederhergestellt().expect("Das Profil wurde nicht wiederhergestellt");

    assert_eq!(wieder.slug, vater.slug);
    assert_eq!(paths::data_dir().unwrap(), ordner);
}

#[test]
fn ein_start_ohne_gemerktes_profil_landet_im_ordner_ohne_profil() {
    let _a = aufbau("start-ohne");
    ProfileService::create("Vater").unwrap();

    assert!(wiederhergestellt().is_none());
    assert_eq!(paths::data_dir().unwrap(), paths::root_dir().unwrap());
}

#[test]
fn ein_gemerktes_profil_das_es_nicht_mehr_gibt_haelt_den_start_nicht_auf() {
    // Wer sein Profil entfernt, während die Anwendung zu ist, soll beim nächsten
    // Start eine Anwendung vorfinden — nicht eine Fehlermeldung.
    let _a = aufbau("start-verwaist");
    let profil = ProfileService::create("Vater").unwrap();
    ProfileService::open(&profil.slug).unwrap();
    ProfileService::remove(&profil.slug).unwrap();
    paths::set_active_profile(None);

    assert!(wiederhergestellt().is_none());
    assert_eq!(paths::data_dir().unwrap(), paths::root_dir().unwrap());
}

#[test]
fn eine_beschaedigte_profilliste_haelt_den_start_nicht_auf() {
    // Eine unlesbare Liste ist ärgerlich, aber kein Grund, den Nutzer vor einer
    // Anwendung stehen zu lassen, die nicht startet.
    let _a = aufbau("start-kaputt");
    std::fs::create_dir_all(paths::root_dir().unwrap()).unwrap();
    std::fs::write(
        paths::root_dir().unwrap().join("profile.json"),
        b"{kein json",
    )
    .unwrap();

    assert!(wiederhergestellt().is_none());
    assert_eq!(paths::data_dir().unwrap(), paths::root_dir().unwrap());
    // Wer die Liste ausdrücklich anfragt, bekommt sehr wohl einen Fehler —
    // sonst stünde die Auswahl leer da und niemand wüsste warum.
    assert!(ProfileService::list().is_err());
}

#[test]
fn das_waehlen_fuer_den_naechsten_start_fasst_den_laufenden_nicht_an() {
    // `profile_open` merkt die Wahl und startet die Anwendung neu. Würde es
    // dabei auch den **laufenden** Prozess umstellen, sähe alles, was gerade
    // noch läuft, plötzlich die Pfade des anderen Profils.
    //
    // Der Fall ist nicht erfunden: die automatische Sicherung läuft beim Start
    // in einem eigenen Faden und bildet ihre Pfade über `data_dir()`. Sie würde
    // die Sammlung des einen Profils in den Sicherungsordner des anderen
    // schreiben — quer durch die Abschottung, die Profile ausmacht.
    let _a = aufbau("merken");
    let vater = ProfileService::create("Vater").unwrap();
    let sohn = ProfileService::create("Sohn").unwrap();
    ProfileService::open(&vater.slug).unwrap();
    let vaters_ordner = paths::data_dir().unwrap();

    ProfileService::remember(&sohn.slug).unwrap();

    assert_eq!(
        paths::data_dir().unwrap(),
        vaters_ordner,
        "Der laufende Prozess wurde umgestellt"
    );
    assert_eq!(
        ProfileService::last_opened().unwrap().as_deref(),
        Some(sohn.slug.as_str()),
        "Die Wahl wurde nicht für den nächsten Start gemerkt"
    );
}

#[test]
fn das_verlassen_fuer_den_naechsten_start_fasst_den_laufenden_nicht_an() {
    let _a = aufbau("vergessen");
    let vater = ProfileService::create("Vater").unwrap();
    ProfileService::open(&vater.slug).unwrap();
    let vaters_ordner = paths::data_dir().unwrap();

    ProfileService::forget().unwrap();

    assert_eq!(paths::data_dir().unwrap(), vaters_ordner);
    assert_eq!(ProfileService::last_opened().unwrap(), None);
}

// --- Was aus der Datei kommt, ist Eingabe (#361) -------------------

#[test]
fn ein_von_hand_eingetragener_ausbruch_wird_beim_start_nicht_uebernommen() {
    // `profile.json` liegt im Datenordner des Nutzers und lässt sich mit jedem
    // Editor öffnen. Was darin steht, ist deshalb Eingabe und keine Wahrheit —
    // dieselbe Regel wie für die Altdatenbank (#329).
    let _a = aufbau("datei-ausbruch");
    let wurzel = paths::root_dir().unwrap();
    std::fs::create_dir_all(&wurzel).unwrap();
    std::fs::write(
        wurzel.join("profile.json"),
        br#"{"profile":[{"slug":"../../fremd","name":"Fremd"}],"zuletzt":"../../fremd"}"#,
    )
    .unwrap();

    let wieder = wiederhergestellt();

    assert!(wieder.is_none(), "Ein Ausbruchspfad wurde übernommen");
    assert_eq!(
        paths::data_dir().unwrap(),
        paths::root_dir().unwrap(),
        "Der Datenordner zeigt aus der Profilablage heraus"
    );
}

#[test]
fn zwei_kennungen_die_sich_nur_in_der_schreibweise_unterscheiden_gehen_nicht() {
    // Auf einem üblichen Windows-Dateisystem bezeichnen „vater" und „VATER"
    // denselben Ordner. Zwei Profile, ein Ordner — die Abschottung wäre keine.
    let _a = aufbau("schreibweise");
    let wurzel = paths::root_dir().unwrap();
    std::fs::create_dir_all(&wurzel).unwrap();
    std::fs::write(
        wurzel.join("profile.json"),
        br#"{"profile":[{"slug":"VATER","name":"Vater"}],"zuletzt":"VATER"}"#,
    )
    .unwrap();

    assert!(wiederhergestellt().is_none());
    assert!(ProfileService::folder("VATER").is_err());
}

#[test]
fn ein_unter_windows_verbotener_name_wird_abgelehnt() {
    // `con`, `nul` und `aux` sind dort Gerätenamen. Ein Ordner mit diesem Namen
    // lässt sich nicht anlegen — und der Fehler käme erst aus dem Dateisystem,
    // ohne zu sagen, woran es lag.
    let _a = aufbau("geraetenamen");

    for verboten in ["con", "NUL", "aux", "com1", "lpt9"] {
        assert!(
            ProfileService::create(verboten).is_err(),
            "„{verboten}“ hätte abgelehnt werden müssen"
        );
    }
}

#[test]
fn ein_sehr_langer_name_wird_gekuerzt_statt_am_dateisystem_zu_scheitern() {
    let _a = aufbau("lang");

    let profil = ProfileService::create(&"a".repeat(300)).unwrap();

    assert!(
        profil.slug.len() <= 64,
        "Die Kennung ist {} Zeichen lang",
        profil.slug.len()
    );
    assert_eq!(profil.name.len(), 300, "Der Name bleibt, wie er war");
}

// --- Die Abschottung, an echten Daten gemessen ------------------------------

#[test]
fn ein_datensatz_des_einen_profils_ist_im_anderen_nicht_zu_sehen() {
    // Die bisherigen Prüfungen verglichen **Pfade**. Sie blieben grün, wenn die
    // Anwendung für beide Profile dieselbe Datenbank benutzte (#361).
    // Diese hier schreibt und liest wirklich.
    use eisenbahn_core::db::Database;
    use eisenbahn_core::services::{
        Area, CollectionService, ItemFields, ItemService, SearchQuery, SearchService,
    };

    let _a = aufbau("echte-daten");
    let vater = ProfileService::create("Vater").unwrap();
    let sohn = ProfileService::create("Sohn").unwrap();

    // Im Profil des Vaters einen Datensatz anlegen.
    ProfileService::open(&vater.slug).unwrap();
    {
        let db = Database::open(&paths::database_file().unwrap()).unwrap();
        let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
        ItemService::new(&db)
            .create(sammlung, Area::Sammlung, &ItemFields::named("Vaters BR 01"))
            .unwrap();
        db.close();
    }

    // Im Profil des Sohnes darf er nicht auftauchen.
    ProfileService::open(&sohn.slug).unwrap();
    let db = Database::open(&paths::database_file().unwrap()).unwrap();
    let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
    let treffer = SearchService::new(&db)
        .find(&SearchQuery::in_collection(sammlung))
        .unwrap();
    db.close();

    assert!(
        treffer.is_empty(),
        "Der Sohn sieht die Sammlung des Vaters: {:?}",
        treffer.iter().map(|i| &i.fields.name).collect::<Vec<_>>()
    );
}

// --- Der zweite Faktor (#362) ------------------------------------------------

#[test]
fn ein_profil_ohne_mfa_bleibt_ohne_mfa() {
    // Freiwillig heißt: wer sie nicht einschaltet, merkt nichts davon.
    let _a = aufbau("mfa-aus");
    let profil = ProfileService::create("Vater").unwrap();

    assert!(!ProfileService::verlangt_mfa(&profil.slug).unwrap());
}

#[test]
fn das_einschalten_verlangt_einen_code_der_stimmt() {
    // Sonst schaltet jemand die MFA ein, tippt die Adresse falsch ab und sperrt
    // sich aus einer Sammlung aus, die er nie wieder sieht.
    use eisenbahn_core::services::mfa::Totp;
    let _a = aufbau("mfa-ein-falsch");
    let profil = ProfileService::create("Vater").unwrap();
    let vorschlag = ProfileService::mfa_vorbereiten(&profil.slug).unwrap();

    let falsch = ProfileService::mfa_einschalten(&profil.slug, &vorschlag.base32, "000000");

    assert!(
        falsch.is_err(),
        "Ein falscher Code hat die MFA eingeschaltet"
    );
    assert!(!ProfileService::verlangt_mfa(&profil.slug).unwrap());

    // Mit dem richtigen geht es.
    let totp = Totp::aus_base32(&vorschlag.base32).unwrap();
    let jetzt = eisenbahn_core::services::mfa::jetzt();
    let codes = ProfileService::mfa_einschalten(
        &profil.slug,
        &vorschlag.base32,
        &totp.code_zum_zeitpunkt(jetzt),
    )
    .unwrap();

    assert!(ProfileService::verlangt_mfa(&profil.slug).unwrap());
    assert_eq!(
        codes.len(),
        10,
        "Ohne Wiederherstellungscodes wird nicht eingeschaltet"
    );
}

#[test]
fn derselbe_code_gilt_kein_zweites_mal() {
    // Ein abgelesener Code wäre sonst dreißig Sekunden lang ein Nachschlüssel.
    use eisenbahn_core::services::mfa::Totp;
    let _a = aufbau("mfa-wiederverwendung");
    let profil = ProfileService::create("Vater").unwrap();
    let vorschlag = ProfileService::mfa_vorbereiten(&profil.slug).unwrap();
    let totp = Totp::aus_base32(&vorschlag.base32).unwrap();
    let jetzt = eisenbahn_core::services::mfa::jetzt();
    ProfileService::mfa_einschalten(
        &profil.slug,
        &vorschlag.base32,
        &totp.code_zum_zeitpunkt(jetzt),
    )
    .unwrap();

    // Das nächste Fenster — der Code, mit dem eingeschaltet wurde, ist
    // verbraucht, und das ist richtig so.
    let code = totp.code_zum_zeitpunkt(jetzt + 30);
    assert!(
        ProfileService::mfa_pruefen(&profil.slug, &code).is_ok(),
        "Der Code des nächsten Fensters wurde abgelehnt"
    );
    assert!(
        ProfileService::mfa_pruefen(&profil.slug, &code).is_err(),
        "Derselbe Code galt ein zweites Mal"
    );
}

#[test]
fn ein_wiederherstellungscode_oeffnet_das_profil_genau_einmal() {
    use eisenbahn_core::services::mfa::Totp;
    let _a = aufbau("mfa-wiederherstellung");
    let profil = ProfileService::create("Vater").unwrap();
    let vorschlag = ProfileService::mfa_vorbereiten(&profil.slug).unwrap();
    let totp = Totp::aus_base32(&vorschlag.base32).unwrap();
    let jetzt = eisenbahn_core::services::mfa::jetzt();
    let codes = ProfileService::mfa_einschalten(
        &profil.slug,
        &vorschlag.base32,
        &totp.code_zum_zeitpunkt(jetzt),
    )
    .unwrap();

    assert!(ProfileService::mfa_pruefen(&profil.slug, &codes[0]).is_ok());
    assert!(
        ProfileService::mfa_pruefen(&profil.slug, &codes[0]).is_err(),
        "Derselbe Wiederherstellungscode galt ein zweites Mal"
    );
    assert!(ProfileService::mfa_pruefen(&profil.slug, &codes[1]).is_ok());
}

#[test]
fn das_geheimnis_verlaesst_den_kern_nicht_ueber_die_profilliste() {
    // Die Liste steht im Wurzelordner, den jedes Profil lesen kann. Das
    // Geheimnis eines Profils gehört dort nicht hin — es liegt im Ordner des
    // Profils, den nur sein Besitzer sieht.
    use eisenbahn_core::services::mfa::Totp;
    let _a = aufbau("mfa-ablage");
    let profil = ProfileService::create("Vater").unwrap();
    let vorschlag = ProfileService::mfa_vorbereiten(&profil.slug).unwrap();
    let totp = Totp::aus_base32(&vorschlag.base32).unwrap();
    let jetzt = eisenbahn_core::services::mfa::jetzt();
    ProfileService::mfa_einschalten(
        &profil.slug,
        &vorschlag.base32,
        &totp.code_zum_zeitpunkt(jetzt),
    )
    .unwrap();

    let liste = std::fs::read_to_string(paths::root_dir().unwrap().join("profile.json")).unwrap();
    assert!(
        !liste.contains(&vorschlag.base32),
        "Das Geheimnis steht in der Profilliste"
    );
}

#[test]
fn zu_viele_fehlversuche_lassen_warten() {
    // Sechs Stellen sind eine Million Möglichkeiten. Ohne Bremse probiert ein
    // Skript sie in Minuten durch.
    use eisenbahn_core::services::mfa::Totp;
    let _a = aufbau("mfa-bremse");
    let profil = ProfileService::create("Vater").unwrap();
    let vorschlag = ProfileService::mfa_vorbereiten(&profil.slug).unwrap();
    let totp = Totp::aus_base32(&vorschlag.base32).unwrap();
    let jetzt = eisenbahn_core::services::mfa::jetzt();
    ProfileService::mfa_einschalten(
        &profil.slug,
        &vorschlag.base32,
        &totp.code_zum_zeitpunkt(jetzt),
    )
    .unwrap();

    for _ in 0..10 {
        let _ = ProfileService::mfa_pruefen(&profil.slug, "000000");
    }

    // Auch der richtige Code kommt jetzt nicht mehr durch.
    let fehler = ProfileService::mfa_pruefen(&profil.slug, &totp.code_zum_zeitpunkt(jetzt + 30))
        .unwrap_err()
        .to_user_error();
    assert_eq!(fehler.code, "EBV-MFA-0002");
}

#[test]
fn das_ausschalten_verlangt_ebenfalls_einen_code() {
    // Sonst wäre der zweite Faktor mit einem Klick weg — von jedem, der vor dem
    // offenen Rechner sitzt.
    use eisenbahn_core::services::mfa::Totp;
    let _a = aufbau("mfa-aus-schalten");
    let profil = ProfileService::create("Vater").unwrap();
    let vorschlag = ProfileService::mfa_vorbereiten(&profil.slug).unwrap();
    let totp = Totp::aus_base32(&vorschlag.base32).unwrap();
    let jetzt = eisenbahn_core::services::mfa::jetzt();
    ProfileService::mfa_einschalten(
        &profil.slug,
        &vorschlag.base32,
        &totp.code_zum_zeitpunkt(jetzt),
    )
    .unwrap();

    assert!(ProfileService::mfa_ausschalten(&profil.slug, "000000").is_err());
    assert!(ProfileService::verlangt_mfa(&profil.slug).unwrap());

    // Das nächste Fenster: der Einschaltcode ist verbraucht, und weiter als ein
    // Fenster voraus nimmt die Prüfung nichts an.
    ProfileService::mfa_ausschalten(&profil.slug, &totp.code_zum_zeitpunkt(jetzt + 30)).unwrap();
    assert!(!ProfileService::verlangt_mfa(&profil.slug).unwrap());
}

#[test]
fn eine_sicherung_traegt_das_geheimnis_nicht_mit() {
    // Eine Sicherung wird weitergegeben — auf einen Stick, in eine Mail, an
    // jemanden, der beim Aufräumen hilft. Läge das TOTP-Geheimnis darin, hätte
    // der Empfänger den zweiten Faktor, und er wäre keiner.
    use eisenbahn_core::db::Database;
    use eisenbahn_core::services::backup::{BackupKind, BackupService};
    use eisenbahn_core::services::mfa::Totp;
    use eisenbahn_core::services::CollectionService;

    let _a = aufbau("sicherung-ohne-geheimnis");
    let profil = ProfileService::create("Vater").unwrap();
    ProfileService::open(&profil.slug).unwrap();
    let vorschlag = ProfileService::mfa_vorbereiten(&profil.slug).unwrap();
    let totp = Totp::aus_base32(&vorschlag.base32).unwrap();
    let jetzt = eisenbahn_core::services::mfa::jetzt();
    ProfileService::mfa_einschalten(
        &profil.slug,
        &vorschlag.base32,
        &totp.code_zum_zeitpunkt(jetzt),
    )
    .unwrap();

    let db = Database::open(&paths::database_file().unwrap()).unwrap();
    CollectionService::new(&db).ensure_default().unwrap();
    let dienst = BackupService::new(paths::data_dir().unwrap());
    let sicherung = dienst.create(&db, BackupKind::Manual).unwrap();
    db.close();

    let datei = std::fs::File::open(dienst.backup_dir().join(&sicherung.filename)).unwrap();
    let mut archiv = zip::ZipArchive::new(datei).unwrap();
    let namen: Vec<String> = archiv
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    assert!(
        !namen.iter().any(|name| name.contains("mfa")),
        "Die Sicherung enthält die Angaben zum zweiten Faktor: {namen:?}"
    );

    // Und auch nicht als Inhalt irgendeiner Datei darin.
    let mut roh = Vec::new();
    for index in 0..archiv.len() {
        use std::io::Read as _;
        let mut eintrag = archiv.by_index(index).unwrap();
        let mut inhalt = Vec::new();
        let _ = eintrag.read_to_end(&mut inhalt);
        roh.extend(inhalt);
    }
    assert!(
        !String::from_utf8_lossy(&roh).contains(&vorschlag.base32),
        "Das Geheimnis steht im Inhalt der Sicherung"
    );
}

// --- Der zweite Faktor ist ein Schloss, keine Anzeige (#362) ------

#[test]
fn ein_geschuetztes_profil_wird_beim_start_nicht_wiederhergestellt() {
    // Der Start stellte das zuletzt
    // gewählte Profil wieder her und öffnete seine Datenbank — bevor irgendeine
    // Oberfläche nach einem Code fragen konnte. Der zweite Faktor war eine
    // Anzeige, kein Schloss.
    use eisenbahn_core::services::mfa::Totp;
    let _a = aufbau("start-geschuetzt");
    let profil = ProfileService::create("Vater").unwrap();
    ProfileService::open(&profil.slug).unwrap();
    let vorschlag = ProfileService::mfa_vorbereiten(&profil.slug).unwrap();
    let totp = Totp::aus_base32(&vorschlag.base32).unwrap();
    let jetzt = eisenbahn_core::services::mfa::jetzt();
    ProfileService::mfa_einschalten(
        &profil.slug,
        &vorschlag.base32,
        &totp.code_zum_zeitpunkt(jetzt),
    )
    .unwrap();

    // So sieht der nächste Start aus.
    paths::set_active_profile(None);
    let wieder = wiederhergestellt();

    assert!(
        wieder.is_none(),
        "Ein geschütztes Profil wurde ohne Code wiederhergestellt"
    );
    assert_eq!(
        paths::data_dir().unwrap(),
        paths::root_dir().unwrap(),
        "Die Pfade zeigen ins geschützte Profil"
    );
}

#[test]
fn ein_falscher_wiederherstellungscode_wird_nicht_stillschweigend_verbraucht() {
    // Die Sperre stand vor der Prüfung des Wiederherstellungscodes — und die
    // Meldung dazu empfahl ausdrücklich, einen zu verwenden. Wer sein Telefon
    // nicht hat, saß eine Minute vor einem Rat, der nicht funktioniert.
    use eisenbahn_core::services::mfa::Totp;
    let _a = aufbau("sperre-und-wiederherstellung");
    let profil = ProfileService::create("Vater").unwrap();
    let vorschlag = ProfileService::mfa_vorbereiten(&profil.slug).unwrap();
    let totp = Totp::aus_base32(&vorschlag.base32).unwrap();
    let jetzt = eisenbahn_core::services::mfa::jetzt();
    let codes = ProfileService::mfa_einschalten(
        &profil.slug,
        &vorschlag.base32,
        &totp.code_zum_zeitpunkt(jetzt),
    )
    .unwrap();

    // In die Sperre laufen.
    for _ in 0..6 {
        let _ = ProfileService::mfa_pruefen(&profil.slug, "000000");
    }
    assert_eq!(
        ProfileService::mfa_pruefen(&profil.slug, "000001")
            .unwrap_err()
            .to_user_error()
            .code,
        "EBV-MFA-0002"
    );

    // Der Wiederherstellungscode muss trotzdem gehen — genau das rät die
    // Meldung.
    assert!(
        ProfileService::mfa_pruefen(&profil.slug, &codes[0]).is_ok(),
        "Der Wiederherstellungscode wurde während der Sperre abgelehnt"
    );
}

#[test]
fn ein_bestehender_zweiter_faktor_laesst_sich_nicht_ueberschreiben() {
    // Sonst rief jemand `mfa_einschalten` mit einem **eigenen** Geheimnis und
    // einem dazu selbst erzeugten Code — und ersetzte Geheimnis,
    // Wiederherstellungscodes, Sperre und Wiederverwendungsstand des Nutzers
    // (#362).
    use eisenbahn_core::services::mfa::Totp;
    let _a = aufbau("mfa-ueberschreiben");
    let profil = ProfileService::create("Vater").unwrap();
    let vorschlag = ProfileService::mfa_vorbereiten(&profil.slug).unwrap();
    let totp = Totp::aus_base32(&vorschlag.base32).unwrap();
    let jetzt = eisenbahn_core::services::mfa::jetzt();
    ProfileService::mfa_einschalten(
        &profil.slug,
        &vorschlag.base32,
        &totp.code_zum_zeitpunkt(jetzt),
    )
    .unwrap();

    // Ein fremdes Geheimnis samt passendem Code.
    let fremd = ProfileService::mfa_vorbereiten(&profil.slug).unwrap();
    let fremd_totp = Totp::aus_base32(&fremd.base32).unwrap();

    let versuch = ProfileService::mfa_einschalten(
        &profil.slug,
        &fremd.base32,
        &fremd_totp.code_zum_zeitpunkt(jetzt + 30),
    );

    assert!(
        versuch.is_err(),
        "Ein bestehender zweiter Faktor wurde ohne den alten Code ersetzt"
    );
    // Und der alte gilt weiter.
    assert!(
        ProfileService::mfa_pruefen(&profil.slug, &totp.code_zum_zeitpunkt(jetzt + 30)).is_ok()
    );
}

// --- Zwei Anwendungen zugleich (#386) ----------------------------------------

#[test]
fn zwei_gleichzeitige_aenderungen_verlieren_einander_nicht() {
    // `lesen → ändern → schreiben` ohne Klammer: zwei laufende Anwendungen
    // lesen denselben alten Stand, und die zweite, die schreibt, verliert die
    // Änderung der ersten. Wer in Fenster A ein Profil anlegt und in Fenster B
    // eines umbenennt, hat danach eines von beidem.
    //
    // Geprüft mit Fäden statt mit Prozessen: die Sperre liegt im Dateisystem
    // und kennt den Unterschied nicht.
    let _a = aufbau("gleichzeitig");

    let namen: Vec<String> = (0..8).map(|nummer| format!("Profil {nummer}")).collect();
    let faeden: Vec<_> = namen
        .iter()
        .map(|name| {
            let name = name.clone();
            std::thread::spawn(move || ProfileService::create(&name))
        })
        .collect();

    let angelegt = faeden
        .into_iter()
        .filter_map(|faden| faden.join().ok())
        .filter(Result::is_ok)
        .count();

    let liste = ProfileService::list().unwrap();
    assert_eq!(
        liste.len(),
        angelegt,
        "von {angelegt} angelegten Profilen stehen nur {} in der Liste",
        liste.len()
    );
}

#[test]
fn eine_verwaiste_sperre_sperrt_niemanden_aus() {
    // Stürzt die Anwendung, während sie die Sperre hält, bliebe die Datei
    // liegen — und beim nächsten Start ginge gar nichts mehr. Das wäre der
    // schlechtere Tausch: eine verlorene Änderung gegen eine Anwendung, die
    // sich nicht mehr bedienen lässt.
    let _a = aufbau("verwaist");

    let sperre = eisenbahn_core::paths::root_dir()
        .unwrap()
        .join("profile.lock");
    std::fs::create_dir_all(sperre.parent().unwrap()).unwrap();
    std::fs::write(&sperre, b"von einem Absturz").unwrap();
    // Auf ein Alter setzen, das als verwaist gilt.
    let alt = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
    let datei = std::fs::File::options().write(true).open(&sperre).unwrap();
    datei.set_modified(alt).unwrap();
    drop(datei);

    // Dauert es länger als ein paar Sekunden, wartet die Sperre ab statt sie
    // als verwaist zu erkennen — und genau das soll nicht passieren.
    let begonnen = std::time::Instant::now();
    ProfileService::create("Nach dem Absturz").unwrap();

    assert!(
        begonnen.elapsed() < std::time::Duration::from_secs(2),
        "die verwaiste Sperre hat {:?} lang aufgehalten",
        begonnen.elapsed()
    );
}

// --- Was der Start vorgefunden hat, bleibt nicht im Log stecken (#489) -------
//
// `restore_last` sagt „kein Profil" und meint damit vier verschiedene Dinge:
// den Regelfall, eine unlesbare Liste, ein verschwundenes Profil und eine
// Kennung, die aus der Profilablage hinauszeigt. Drei davon muss der Nutzer
// erfahren — er sieht sonst eine leere Sammlung und hält sie für seine.
// Solange sie alle dieselbe Antwort geben, kann es ihm niemand sagen.

#[test]
fn der_regelfall_ohne_gemerktes_profil_heisst_so() {
    let _a = aufbau("befund-regelfall");
    ProfileService::create("Vater").unwrap();

    assert_eq!(ProfileService::startbefund(), Startbefund::OhneProfil);
}

#[test]
fn das_wiederhergestellte_profil_steht_im_befund() {
    let _a = aufbau("befund-offen");
    let vater = ProfileService::create("Vater").unwrap();
    ProfileService::open(&vater.slug).unwrap();
    paths::set_active_profile(None);

    assert_eq!(
        ProfileService::startbefund(),
        Startbefund::Geoeffnet(vater.clone())
    );
    assert_eq!(
        paths::active_profile().as_deref(),
        Some(vater.slug.as_str())
    );
}

#[test]
fn eine_beschaedigte_profilliste_ist_ein_eigener_befund() {
    // Der teuerste der drei: `profile_state` scheitert dann ebenfalls, der
    // Start läuft aber im Ordner ohne Profil weiter. Wer nicht erfährt, dass
    // seine Liste beschädigt ist, hält eine fremde, leere Sammlung für seine.
    let _a = aufbau("befund-kaputt");
    std::fs::create_dir_all(paths::root_dir().unwrap()).unwrap();
    std::fs::write(
        paths::root_dir().unwrap().join("profile.json"),
        b"{kein json",
    )
    .unwrap();

    assert_eq!(ProfileService::startbefund(), Startbefund::ListeUnlesbar);
}

#[test]
fn ein_verschwundenes_profil_ist_ein_eigener_befund() {
    // Von Hand aus der Liste gestrichen, während die Anwendung zu war.
    let _a = aufbau("befund-verschwunden");
    let wurzel = paths::root_dir().unwrap();
    std::fs::create_dir_all(&wurzel).unwrap();
    std::fs::write(
        wurzel.join("profile.json"),
        br#"{"profile":[],"zuletzt":"vater"}"#,
    )
    .unwrap();

    assert_eq!(ProfileService::startbefund(), Startbefund::Verschwunden);
    assert_eq!(paths::data_dir().unwrap(), paths::root_dir().unwrap());
}

#[test]
fn eine_kennung_die_aus_der_ablage_hinauszeigt_ist_ein_eigener_befund() {
    // Derselbe Ausbruchsversuch wie oben, nur aus der Sicht des Befunds: er
    // wird abgewiesen **und** benannt.
    let _a = aufbau("befund-ausbruch");
    let wurzel = paths::root_dir().unwrap();
    std::fs::create_dir_all(&wurzel).unwrap();
    std::fs::write(
        wurzel.join("profile.json"),
        br#"{"profile":[{"slug":"../../fremd","name":"Fremd"}],"zuletzt":"../../fremd"}"#,
    )
    .unwrap();

    assert_eq!(
        ProfileService::startbefund(),
        Startbefund::KennungUnbrauchbar
    );
    assert_eq!(paths::data_dir().unwrap(), paths::root_dir().unwrap());
}

// --- Das Dokument gegen den Code (#489) --------------------------------------

/// Was `docs/Wo-Ihre-Daten-liegen.md` über Profile sagt, stimmt auch.
///
/// Das Dokument erwähnte Profile mit **keinem Wort**. Es begann mit „legt alles
/// an einem Ort ab" und zählte Pfade auf, die für einen Profilnutzer falsch
/// sind: seine Sammlung liegt unter `<Datenordner>/Profile/<kennung>/`. Wer
/// danach sein Backup zusammenstellt, sichert die Sammlung eines anderen.
///
/// Geprüft wird hier, weil es sich prüfen lässt (docs/Architektur.md): der Zwischenordner
/// und die Kennung entstehen im Code, nicht im Dokument. Vorbild ist
/// `tests/orte.rs`, das dasselbe für den Datenordner tut.
#[test]
fn das_dokument_nennt_die_orte_eines_profils_richtig() {
    let _a = aufbau("dokument");
    let dokument =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/Wo-Ihre-Daten-liegen.md");
    let text = std::fs::read_to_string(&dokument).unwrap();

    for stelle in ["profile.json", "Profile/<kennung>/", "mfa.json"] {
        assert!(
            text.contains(stelle),
            "docs/Wo-Ihre-Daten-liegen.md sagt nichts über „{stelle}“ — \
             ein Profilnutzer findet seine Daten dort nicht wieder"
        );
    }

    // Der Zwischenordner heißt wirklich „Profile“ …
    let profil = ProfileService::create("Müllers Anlage").unwrap();
    let ordner = ProfileService::folder(&profil.slug).unwrap();
    assert!(
        ordner.starts_with(paths::root_dir().unwrap().join("Profile")),
        "Der Ordner liegt in {}, das Dokument sagt <Datenordner>/Profile/",
        ordner.display()
    );

    // … und aus „Müllers Anlage“ wird wirklich `muellers-anlage`. Das Beispiel
    // steht so im Dokument; ändert sich die Regel für Kennungen, wird es falsch.
    assert_eq!(profil.slug, "muellers-anlage");
    assert!(
        text.contains("muellers-anlage"),
        "Das Beispiel im Dokument nennt eine andere Kennung als der Code bildet"
    );
}

// ---------------------------------------------------------------------------
// Wessen Sammlung gerade offen ist (#489)
// ---------------------------------------------------------------------------

/// Der Regelfall: kein Profil, kein Name.
#[test]
fn ohne_profil_gibt_es_keinen_aktiven_namen() {
    let _a = aufbau("aktiv-ohne");
    assert_eq!(ProfileService::aktiver_name(), None);
}

#[test]
fn ein_geoeffnetes_profil_nennt_seinen_namen() {
    let _a = aufbau("aktiv-offen");
    let profil = ProfileService::create("Vater").unwrap();
    ProfileService::open(&profil.slug).unwrap();

    assert_eq!(ProfileService::aktiver_name(), Some("Vater".to_string()));
}

/// **Der Fall, der `startbefund()` als Quelle ausschließt.**
///
/// `startbefund()` beantwortet „was fand der Start vor?" und gibt für ein
/// geschütztes Profil `Verschlossen` zurück — auch dann noch, wenn der Nutzer
/// den Code längst eingegeben hat. Der zweite Faktor bleibt ja eingeschaltet.
///
/// Wer den Fenstertitel daraus ableitete, zeigte ausgerechnet dem Nutzer mit
/// dem geschützten Profil keinen Namen an. Die Frage lautet nicht „was fand
/// der Start vor?", sondern „welche Sammlung ist **jetzt** offen?".
#[test]
fn ein_aufgeschlossenes_profil_nennt_seinen_namen_trotz_zweitem_faktor() {
    use eisenbahn_core::services::mfa::Totp;

    let _a = aufbau("aktiv-aufgeschlossen");
    let profil = ProfileService::create("Mutter").unwrap();
    let vorschlag = ProfileService::mfa_vorbereiten(&profil.slug).unwrap();
    let totp = Totp::aus_base32(&vorschlag.base32).unwrap();
    let jetzt = eisenbahn_core::services::mfa::jetzt();
    ProfileService::mfa_einschalten(
        &profil.slug,
        &vorschlag.base32,
        &totp.code_zum_zeitpunkt(jetzt),
    )
    .unwrap();

    // So sieht das Aufschließen aus: `profile_unlock` prüft den Code und ruft
    // dann `open`.
    ProfileService::open(&profil.slug).unwrap();

    assert!(
        matches!(ProfileService::startbefund(), Startbefund::Verschlossen(_)),
        "Voraussetzung des Tests: der Startbefund sagt weiterhin „verschlossen\""
    );
    assert_eq!(ProfileService::aktiver_name(), Some("Mutter".to_string()));
}

// --- Der Befund kommt beim Nutzer an, nicht nur im Protokoll (#489) ----------
//
// Bis hierher war der `Startbefund` eine Unterscheidung, die nur das Protokoll
// sah: die App-Grenze schrieb drei verschiedene `tracing::warn!` und reichte
// nach oben in allen drei Fällen dasselbe „kein Profil offen" durch. Die
// Oberfläche baute daraus einen gemeinsamen Verdacht zurück und zeigte den
// allgemeinen Dialog „Welche Sammlung?" — ohne Ursache, ohne Kennung, ohne Rat.
//
// Wer sein Profil verloren hat, sieht die Sammlung ohne Profil und hält sie für
// seine. Genau die Verwechslung, gegen die #489 angetreten ist.

#[test]
fn ein_verschwundenes_profil_traegt_eine_fehlerkennung() {
    let stoerung = Startbefund::Verschwunden
        .stoerung()
        .expect("ein verschwundenes Profil ist ein Befund und keine Selbstverständlichkeit");

    assert_eq!(stoerung.code(), "EBV-PROF-0005");
    // Z-5: was, warum, was jetzt zu tun ist. Der Rat muss auf die Sammlung ohne
    // Profil hinweisen — sie ist es, die der Nutzer gerade vor sich hat.
    let fuer_den_nutzer = stoerung.to_user_error();
    assert!(
        fuer_den_nutzer.remedy.contains("Profile"),
        "Der Rat nennt nicht, wo der Nutzer nachsehen soll: {}",
        fuer_den_nutzer.remedy
    );
}

#[test]
fn eine_unbrauchbare_kennung_traegt_eine_eigene_fehlerkennung() {
    let stoerung = Startbefund::KennungUnbrauchbar
        .stoerung()
        .expect("eine von Hand verbogene Kennung ist ein Befund");

    assert_eq!(stoerung.code(), "EBV-PROF-0006");
}

/// Die drei stummen Fälle bleiben stumm.
///
/// `OhneProfil` und `Geoeffnet` sind der Regelfall — wer kein Profil angelegt
/// hat, darf von Profilen nichts merken (Z-13). `Verschlossen` ist kein
/// Störfall, sondern die Codeabfrage, und die steht ohnehin vor der Sammlung.
///
/// **`ListeUnlesbar` ist der vierte stumme Fall — und zwar nicht, weil er
/// harmlos wäre.** Er ist schon sichtbar: `profile_state` liest dieselbe Datei
/// und scheitert daran, die Oberfläche bekommt `EBV-IO-0001` mit deutschem
/// Klartext und öffnet den Profildialog. Ein zweiter Befund daneben wäre
/// dieselbe Auskunft in zwei Fassungen — schlechter als eine.
#[test]
fn die_stummen_befunde_bleiben_stumm() {
    let vater = Profile {
        slug: "vater".to_owned(),
        name: "Vater".to_owned(),
    };
    for befund in [
        Startbefund::OhneProfil,
        Startbefund::Geoeffnet(vater.clone()),
        Startbefund::Verschlossen(vater),
        Startbefund::ListeUnlesbar,
    ] {
        assert!(
            befund.stoerung().is_none(),
            "{befund:?} darf keine Meldung erzeugen"
        );
    }
}

/// Dass `ListeUnlesbar` wirklich schon sichtbar ist — geprüft, nicht geglaubt.
///
/// Die Begründung oben hängt daran. Wäre `profile_state` an dieser Stelle
/// erfolgreich, bliebe die beschädigte Liste stumm.
#[test]
fn eine_unlesbare_liste_meldet_sich_schon_ueber_den_profilstand() {
    let _a = aufbau("befund-unlesbar-sichtbar");
    std::fs::create_dir_all(paths::root_dir().unwrap()).unwrap();
    std::fs::write(
        paths::root_dir().unwrap().join("profile.json"),
        b"{kein json",
    )
    .unwrap();

    assert_eq!(ProfileService::startbefund(), Startbefund::ListeUnlesbar);
    // Genau der Aufruf, den `profile_state` als erstes macht.
    assert!(
        ProfileService::list().is_err(),
        "Wenn die Liste hier durchginge, bliebe die beschädigte Datei stumm"
    );
}

// --- Einmal erheben, danach aus dem Gedächtnis antworten (#489) --------------
//
// `startbefund()` hat einen Seiteneffekt: es stellt mit
// `paths::set_active_profile` den Datenordner des **Prozesses** um. Ein zweiter
// Aufruf aus der laufenden Anwendung schaltete ihn um, während die offene
// Datenbank noch zum vorigen Profil gehört — mit falschen Sicherungspfaden als
// Folge. Deshalb erhebt ihn der Start einmal und merkt ihn; jeder spätere
// Leser fragt das Gedächtnis.

#[test]
fn ohne_start_ist_das_gedaechtnis_der_regelfall() {
    let _a = aufbau("gedaechtnis-leer");
    ProfileService::befund_merken(&Startbefund::OhneProfil);

    assert_eq!(ProfileService::gemerkter_befund(), Startbefund::OhneProfil);
}

#[test]
fn der_gemerkte_befund_wird_ohne_zweiten_aufruf_beantwortet() {
    let _a = aufbau("gedaechtnis-verschwunden");
    let wurzel = paths::root_dir().unwrap();
    std::fs::create_dir_all(&wurzel).unwrap();
    std::fs::write(
        wurzel.join("profile.json"),
        br#"{"profile":[],"zuletzt":"vater"}"#,
    )
    .unwrap();

    // So macht es der Start: einmal erheben, sofort merken.
    let befund = ProfileService::startbefund();
    ProfileService::befund_merken(&befund);

    // Und jetzt geht die Liste wieder in Ordnung — der Nutzer hat sein Profil
    // neu angelegt. Der **Start** hat es trotzdem vermisst, und genau das soll
    // das Gedächtnis noch sagen können.
    ProfileService::create("Vater").unwrap();

    assert_eq!(
        ProfileService::gemerkter_befund(),
        Startbefund::Verschwunden
    );
}

/// Der Rat aus `EBV-PROF-0005` stimmt: derselbe Name findet dieselben Daten.
///
/// Er steht im Fehlerkatalog als Handlungsempfehlung, also wird er geprüft
/// (docs/Architektur.md). Die Kennung entsteht aus dem Namen; wer sein Profil unter
/// demselben Namen wieder anlegt, bekommt denselben Ordner — und damit seine
/// Sammlung zurück.
#[test]
fn ein_verschwundenes_profil_findet_unter_demselben_namen_seinen_ordner_wieder() {
    let _a = aufbau("befund-wiedergefunden");
    let vater = ProfileService::create("Vater").unwrap();
    let ordner = ProfileService::folder(&vater.slug).unwrap();
    std::fs::write(ordner.join("beweis.txt"), b"die Sammlung des Vaters").unwrap();

    // Von Hand aus der Liste gestrichen — der Ordner bleibt liegen.
    ProfileService::remove(&vater.slug).unwrap();
    assert!(ordner.join("beweis.txt").exists());

    let wieder = ProfileService::create("Vater").unwrap();

    assert_eq!(wieder.slug, vater.slug);
    assert_eq!(ProfileService::folder(&wieder.slug).unwrap(), ordner);
    assert!(
        ordner.join("beweis.txt").exists(),
        "Das Anlegen hat den vorhandenen Ordner überschrieben"
    );
}

/// Eine beschädigte Datei zum zweiten Faktor ist kein fehlender zweiter Faktor.
/// Beim Start galt sie als „nicht geschützt", und das Profil ging auf (#593).
#[test]
fn ein_unlesbarer_zweiter_faktor_haelt_das_profil_zu() {
    let _a = aufbau("mfa-beschaedigt");
    let profil = ProfileService::create("Vater").unwrap();
    ProfileService::remember(&profil.slug).unwrap();
    std::fs::write(
        ProfileService::folder(&profil.slug)
            .unwrap()
            .join("mfa.json"),
        "{ abgeschnitten",
    )
    .unwrap();

    assert!(matches!(
        ProfileService::startbefund(),
        eisenbahn_core::services::profile::Startbefund::Verschlossen(_)
    ));
    assert_eq!(paths::active_profile(), None);
}
