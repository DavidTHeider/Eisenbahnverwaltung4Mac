//! Der Fehlerkatalog in beiden Sprachen (#114).
//!
//! Fehlermeldungen sind der Ort, an dem eine halbe Übersetzung am meisten
//! schadet: wer sie liest, steckt gerade fest. Eine englische Oberfläche mit
//! deutschen Fehlermeldungen ist dort besonders unbrauchbar.
//!
//! Übersetzt wird nicht zur Laufzeit im Kern — der weiß nichts von der
//! eingestellten Sprache und soll es auch nicht. Beide Texte reisen über die
//! Grenze, und die Oberfläche wählt.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use eisenbahn_core::error::catalog_entries;

#[test]
fn every_error_speaks_both_languages() {
    let ohne: Vec<&str> = catalog_entries()
        .iter()
        .filter(|spec| spec.summary_en.trim().is_empty() || spec.remedy_en.trim().is_empty())
        .map(|spec| spec.code)
        .collect();

    assert!(
        ohne.is_empty(),
        "Ohne englischen Text — dort liest jemand, der feststeckt, Deutsch: {ohne:?}"
    );
}

#[test]
fn the_english_text_is_not_the_german_one() {
    // Ein durchgereichter deutscher Text sähe wie eine Übersetzung aus und wäre
    // keine. Ausgenommen sind Texte, die in beiden Sprachen gleich lauten —
    // die gibt es, und sie einzeln zu begründen ist ehrlicher als eine Regel,
    // die alles durchwinkt.
    let gleich: Vec<&str> = catalog_entries()
        .iter()
        .filter(|spec| spec.summary == spec.summary_en || spec.remedy == spec.remedy_en)
        .map(|spec| spec.code)
        .collect();

    assert!(
        gleich.is_empty(),
        "Deutscher Text als Übersetzung: {gleich:?}"
    );
}

#[test]
fn both_languages_cross_the_boundary() {
    use eisenbahn_core::error::{catalog, AppError};

    let fehler = AppError::new(&catalog::DATABASE_UNREACHABLE).with_reason_en("Weil.", "Because.");
    let fuer_die_oberflaeche = fehler.to_user_error();

    assert!(!fuer_die_oberflaeche.message.is_empty());
    assert!(!fuer_die_oberflaeche.message_en.is_empty());
    assert!(!fuer_die_oberflaeche.remedy.is_empty());
    assert!(!fuer_die_oberflaeche.remedy_en.is_empty());
    // Der Grund entsteht an der Fehlerstelle statt im Katalog — auch er reist
    // seit #504 in beiden Sprachen. `tests/fehlergruende.rs` hält fest, dass
    // keine Stelle im Quelltext die englische Fassung schuldig bleibt.
    assert_eq!(fuer_die_oberflaeche.reason.as_deref(), Some("Weil."));
    assert_eq!(fuer_die_oberflaeche.reason_en.as_deref(), Some("Because."));
}
