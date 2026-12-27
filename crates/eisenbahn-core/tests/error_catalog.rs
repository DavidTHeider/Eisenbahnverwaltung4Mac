//! Rules every user-facing error must satisfy (Z-5) and every log line must
//! respect (Z-6).
//!
//! These are enforced across the whole catalog rather than per call site, so a
//! new error cannot be added without meeting them.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    // Indexing reads clearer than `.get()` chains when a failed index is itself
    // a legitimate test failure.
    clippy::indexing_slicing
)]

use std::collections::HashSet;

use eisenbahn_core::error::{catalog, AppError, ErrorSpec};

/// Fragments that mean the text was written for a developer, not for
/// somebody who collects model trains.
const TECHNICAL_LEAKS: &[&str] = &[
    "Error",
    "error",
    "panic",
    "unwrap",
    "None",
    "Some(",
    "Err(",
    "Ok(",
    "SQL",
    "sqlite",
    "SQLite",
    "constraint",
    "null",
    "NULL",
    "exception",
    "Exception",
    "stack",
    "trace",
];

#[test]
fn every_code_follows_the_documented_shape() {
    for spec in catalog() {
        let parts: Vec<&str> = spec.code.split('-').collect();
        assert_eq!(
            parts.len(),
            3,
            "Fehlercode `{}` muss die Form EBV-BEREICH-NNNN haben",
            spec.code
        );
        assert_eq!(
            parts[0], "EBV",
            "Fehlercode `{}` fehlt das Präfix EBV",
            spec.code
        );
        assert!(
            !parts[1].is_empty() && parts[1].chars().all(|c| c.is_ascii_uppercase()),
            "Bereich in `{}` muss aus Großbuchstaben bestehen",
            spec.code
        );
        assert!(
            parts[2].len() == 4 && parts[2].chars().all(|c| c.is_ascii_digit()),
            "Nummer in `{}` muss vierstellig sein",
            spec.code
        );
    }
}

#[test]
fn codes_are_unique() {
    let mut seen: HashSet<&str> = HashSet::new();
    for spec in catalog() {
        assert!(
            seen.insert(spec.code),
            "Fehlercode `{}` ist doppelt vergeben. Codes sind stabil und dürfen \
             sich nie auf zwei Bedeutungen beziehen.",
            spec.code
        );
    }
}

#[test]
fn catalog_is_sorted_by_code() {
    // Keeps the generated documentation stable and makes duplicates obvious in
    // review rather than only at test time.
    let codes: Vec<&str> = catalog().iter().map(|s| s.code).collect();
    let mut sorted = codes.clone();
    sorted.sort_unstable();
    assert_eq!(
        codes, sorted,
        "Der Fehlerkatalog muss nach Code sortiert sein."
    );
}

#[test]
fn every_error_says_what_happened_and_what_to_do() {
    for spec in catalog() {
        assert!(
            !spec.summary.trim().is_empty(),
            "`{}` hat keine Meldung (Z-5: Was ist passiert)",
            spec.code
        );
        assert!(
            !spec.remedy.trim().is_empty(),
            "`{}` hat keine Handlungsempfehlung (Z-5: Was ist jetzt zu tun)",
            spec.code
        );
        assert!(
            spec.summary.ends_with('.'),
            "Meldung von `{}` muss ein vollständiger Satz sein: {:?}",
            spec.code,
            spec.summary
        );
        assert!(
            spec.remedy.ends_with('.') || spec.remedy.ends_with('?'),
            "Handlungsempfehlung von `{}` muss ein vollständiger Satz sein: {:?}",
            spec.code,
            spec.remedy
        );
        assert!(
            spec.remedy.len() >= 20,
            "Handlungsempfehlung von `{}` ist zu knapp, um zu helfen: {:?}",
            spec.code,
            spec.remedy
        );
    }
}

#[test]
fn user_facing_text_is_free_of_technical_jargon() {
    for spec in catalog() {
        for leak in TECHNICAL_LEAKS {
            for (field, text) in [("Meldung", spec.summary), ("Empfehlung", spec.remedy)] {
                assert!(
                    !text.contains(leak),
                    "{field} von `{}` enthält den technischen Begriff {leak:?}: {text:?}",
                    spec.code
                );
            }
        }
    }
}

#[test]
fn user_facing_text_addresses_the_reader_politely() {
    // The single user is not a developer. Instructions are phrased as requests,
    // not as imperatives barked at a console.
    for spec in catalog() {
        assert!(
            spec.remedy.contains("Sie")
                || spec.remedy.contains("Ihre")
                || spec.remedy.contains("Ihr"),
            "Handlungsempfehlung von `{}` sollte den Nutzer ansprechen: {:?}",
            spec.code,
            spec.remedy
        );
    }
}

#[test]
fn technical_label_exists_for_the_log_and_is_machine_friendly() {
    for spec in catalog() {
        assert!(
            !spec.technical.trim().is_empty(),
            "`{}` hat kein technisches Kürzel für das Log",
            spec.code
        );
        assert!(
            spec.technical
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit()),
            "Technisches Kürzel von `{}` muss snake_case in ASCII sein: {:?}",
            spec.code,
            spec.technical
        );
    }
}

#[test]
fn log_representation_never_carries_user_data() {
    // Z-6 is explicit: IDs, codes, durations and counts may be logged, field
    // contents may not. The reason string is the one place user data enters an
    // error, so it must stay out of Display.
    let secret = "Reichsbahn-Baureihe-01-Sammlungsname";
    let error = AppError::new(&catalog::DATABASE_UNREACHABLE).with_reason_en(
        format!("Die Sammlung „{secret}“ ließ sich nicht öffnen."),
        format!("The collection “{secret}” could not be opened."),
    );

    let logged = error.to_string();
    assert!(
        !logged.contains(secret),
        "Die Log-Darstellung enthält Nutzerdaten (Z-6): {logged}"
    );
    assert!(
        logged.contains(catalog::DATABASE_UNREACHABLE.code),
        "Die Log-Darstellung muss den Fehlercode nennen, damit er auffindbar ist: {logged}"
    );
}

#[test]
fn user_error_carries_all_four_parts_across_the_boundary() {
    let error = AppError::new(&catalog::DATABASE_UNREACHABLE).with_reason_en(
        "Die Datei ist von einem anderen Programm belegt.".to_owned(),
        "The file is in use by another program.".to_owned(),
    );

    let json = serde_json::to_value(error.to_user_error()).unwrap();

    assert_eq!(json["code"], catalog::DATABASE_UNREACHABLE.code);
    assert_eq!(json["message"], catalog::DATABASE_UNREACHABLE.summary);
    assert_eq!(
        json["reason"],
        "Die Datei ist von einem anderen Programm belegt."
    );
    assert_eq!(json["remedy"], catalog::DATABASE_UNREACHABLE.remedy);
}

#[test]
fn reason_is_optional_and_omitted_rather_than_null() {
    let json = serde_json::to_value(AppError::new(&catalog::DATABASE_UNREACHABLE).to_user_error())
        .unwrap();

    assert!(
        json.get("reason").is_none(),
        "Ein fehlender Grund darf nicht als `null` über die Grenze gehen, \
         sonst muss die Oberfläche zwei Fälle unterscheiden."
    );
}

#[test]
fn documentation_matches_the_catalog() {
    let expected = eisenbahn_core::error::render_catalog_markdown();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/Fehlercodes.md");

    if std::env::var("UPDATE_ERROR_CATALOG").is_ok() {
        std::fs::write(path, &expected).expect("Fehlerkatalog schreibbar");
        return;
    }

    // Zeilenenden angeglichen, bevor verglichen wird. `.gitattributes` hält die
    // Datei zwar auf LF, aber ein Arbeitsplatz mit `core.autocrlf=true` und
    // einem älteren Auschecken hat sie trotzdem mit CRLF — und dann meldete
    // dieser Test „nicht mehr aktuell“, obwohl inhaltlich nichts abwich.
    let actual = std::fs::read_to_string(path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert_eq!(
        actual, expected,
        "docs/Fehlercodes.md ist nicht mehr aktuell. \
         Neu erzeugen mit: just errors"
    );
}

/// The catalog is public API; this pins the shape so a refactor cannot quietly
/// drop a field the documentation generator relies on.
#[test]
fn spec_exposes_the_fields_the_generator_needs() {
    let spec: &ErrorSpec = &catalog::DATABASE_UNREACHABLE;
    assert!(!spec.code.is_empty());
    assert!(!spec.technical.is_empty());
    assert!(!spec.summary.is_empty());
    assert!(!spec.remedy.is_empty());
}

/// Die Liste der Abbruchgründe passt zum Katalog (#344).
///
/// `AppError::aborts_import()` entscheidet, ob ein Import eine Zeile überspringt
/// oder abbricht. Ein erster Anlauf leitete das aus dem **Bereich** der Kennung
/// ab und lag katalogweit daneben: der Bereich sagt, wo ein Fehler entsteht,
/// nicht, ob er sich bei der nächsten Zeile wiederholt.
///
/// Geprüft wird deshalb dreierlei: jede genannte Kennung gibt es wirklich, keine
/// steht doppelt darin, und keine gehört zu einem Bereich, dessen Fehler an der
/// **Eingabe** liegen.
#[test]
fn jeder_abbruchgrund_wiederholt_sich() {
    use eisenbahn_core::error::{bereich, ABORTS_IMPORT};

    let bekannt: HashSet<&str> = eisenbahn_core::error::catalog_entries()
        .iter()
        .map(|spec| spec.code)
        .collect();
    for code in ABORTS_IMPORT {
        assert!(
            bekannt.contains(code),
            "`{code}` steht in ABORTS_IMPORT, aber nicht im Katalog"
        );
    }

    let einmalig: HashSet<&str> = ABORTS_IMPORT.iter().copied().collect();
    assert_eq!(
        einmalig.len(),
        ABORTS_IMPORT.len(),
        "In ABORTS_IMPORT steht eine Kennung doppelt"
    );

    // Bereiche, deren Fehler von dem kommen, was der Nutzer eingibt oder
    // auswählt. Ein Abbruchgrund von dort wäre ein Widerspruch in sich: er
    // wiederholt sich gerade nicht.
    const AUS_DER_EINGABE: &[&str] = &["ITEM", "IMP", "CAT", "COLL", "MAINT", "TRAIN", "SET"];
    for code in ABORTS_IMPORT {
        assert!(
            !AUS_DER_EINGABE.contains(&bereich(code)),
            "`{code}` liegt an der Eingabe und kann deshalb kein Abbruchgrund sein"
        );
    }
}

/// Jede Fehlerkennung hat die Gestalt, die der Katalog verspricht.
///
/// `bereich()` zerlegt sie; eine Kennung ohne mittleren Abschnitt liefe still
/// als leerer Bereich durch (#344).
#[test]
fn jede_fehlerkennung_hat_die_versprochene_gestalt() {
    for spec in eisenbahn_core::error::catalog_entries() {
        let teile: Vec<&str> = spec.code.split('-').collect();
        assert_eq!(
            teile.len(),
            3,
            "`{}` hat nicht die Gestalt EBV-BEREICH-NNNN",
            spec.code
        );
        assert_eq!(teile[0], "EBV", "`{}` beginnt nicht mit EBV", spec.code);
        assert!(
            !teile[1].is_empty() && teile[1].chars().all(|c| c.is_ascii_uppercase()),
            "`{}` hat keinen Bereich in Großbuchstaben",
            spec.code
        );
        assert!(
            teile[2].len() == 4 && teile[2].chars().all(|c| c.is_ascii_digit()),
            "`{}` endet nicht auf vier Ziffern",
            spec.code
        );
    }
}
