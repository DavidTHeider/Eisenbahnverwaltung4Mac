//! Der Weg zurück, wenn das Kennwort weg ist (#400).
//!
//! # Warum es das geben muss
//!
//! Der Unterschied zur verschlüsselten Sicherung ist der ganze Grund, warum die
//! verschlüsselte **Datenbank** so lange gewartet hat: bei einer Sicherung
//! kostet ein vergessenes Kennwort *eine Datei*, und neun andere liegen
//! daneben. Bei der Sammlung kostet es *alles* — und jede Sicherung wäre mit
//! demselben Kennwort verschlossen.
//!
//! Z-4 verspricht, dass nichts verlorengeht. Ohne einen Weg zurück wäre die
//! Verschlüsselung die größte Falle, die diese Anwendung je hatte, und sie sähe
//! aus wie ein Sicherheitsgewinn.
//!
//! # Wie
//!
//! Die Sammlung wird nicht mit dem Kennwort verschlossen, sondern mit einem
//! **Rohschlüssel** aus dem Zufallsgeber des Betriebssystems. Der liegt in
//! dieser Ablage — elfmal, jedes Mal verschlossen:
//!
//! - einmal mit dem Kennwort des Nutzers,
//! - zehnmal mit je einem Wiederherstellungscode zum Ausdrucken.
//!
//! Wer eines von beidem hat, kommt an den Rohschlüssel und damit an die
//! Sammlung. Wer nichts davon hat, kommt an nichts: in der Datei steht kein
//! Schlüssel, sondern elf Geheimtexte.
//!
//! # Was das kostet
//!
//! Eine zweite Datei neben der Sammlung. Wer sie löscht, hat den Ausweg
//! verloren — die Sammlung bleibt mit dem Rohschlüssel verschlossen, den
//! niemand mehr kennt. Deshalb liegt sie im selben Ordner und wandert mit jeder
//! Sicherung mit.
//!
//! Und ein Zugeständnis: die Sicherheit der ganzen Sache hängt am schwächsten
//! der elf Schlüssel. Zehn Wiederherstellungscodes aus 155 Bit sind stärker als
//! jedes Kennwort, das ein Mensch sich ausdenkt — der schwächste bleibt also das
//! Kennwort, und das wäre er auch ohne diese Ablage.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{catalog, AppError};
use crate::services::tresor;

/// Der Dateiname neben der Sammlung.
pub const ABLAGE: &str = "eisenbahnverwaltung.schluessel";

/// Elf verschlossene Abschriften desselben Rohschlüssels.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Schluesselbund {
    /// Mit dem Kennwort des Nutzers verschlossen.
    mit_kennwort: Vec<u8>,
    /// Mit je einem Wiederherstellungscode verschlossen.
    ///
    /// Welcher Eintrag zu welchem Code gehört, steht nirgends — beim Öffnen
    /// werden alle zehn probiert. Zehn Versuche auf einem Rechner kosten
    /// nichts, und eine Zuordnung wäre eine Auskunft darüber, welcher Code
    /// schon benutzt wurde.
    mit_codes: Vec<Vec<u8>>,
}

impl Schluesselbund {
    /// Legt den Bund an: einmal Kennwort, zehnmal Code.
    pub fn neu(
        rohschluessel_hex: &str,
        kennwort: &str,
        codes: &[String],
    ) -> Result<Self, AppError> {
        let klartext = rohschluessel_hex.as_bytes();

        Ok(Self {
            mit_kennwort: tresor::verschliessen(klartext, kennwort)?,
            mit_codes: codes
                .iter()
                .map(|code| tresor::verschliessen(klartext, code))
                .collect::<Result<Vec<_>, _>>()?,
        })
    }

    /// Holt den Rohschlüssel mit dem Kennwort.
    pub fn mit_kennwort(&self, kennwort: &str) -> Result<String, AppError> {
        let roh = tresor::oeffnen(&self.mit_kennwort, kennwort).map_err(|_| abgewiesen())?;
        String::from_utf8(roh).map_err(|_| abgewiesen())
    }

    /// Holt den Rohschlüssel mit einem Wiederherstellungscode.
    ///
    /// Probiert alle zehn. Das ist kein Umweg, sondern die Absicht: welcher
    /// Eintrag zu welchem Code gehört, steht nirgends, und damit verrät die
    /// Datei auch nicht, welche Codes schon verbraucht sind.
    ///
    /// Der Code wird vorher aufgeräumt — wer ihn vom Papier abtippt, tippt
    /// Bindestriche und Großbuchstaben, wie es ihm gerade einfällt.
    pub fn mit_code(&self, code: &str) -> Result<String, AppError> {
        let geputzt: String = code
            .chars()
            .filter(|z| z.is_ascii_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect();

        for verschlossen in &self.mit_codes {
            // Auch der Bindestrich-Schreibweise eine Chance: gespeichert wurde
            // der Code so, wie er ausgedruckt wurde.
            for versuch in [
                code.to_owned(),
                geputzt.clone(),
                mit_bindestrichen(&geputzt),
            ] {
                if let Ok(roh) = tresor::oeffnen(verschlossen, &versuch) {
                    return String::from_utf8(roh).map_err(|_| abgewiesen());
                }
            }
        }
        Err(abgewiesen())
    }

    /// Schreibt den Bund neben die Sammlung — daneben und dann umbenannt.
    pub fn sichern(&self, sammlung: &std::path::Path) -> Result<(), AppError> {
        let neben = self.vorbereiten(sammlung)?;
        Self::einhaengen(&neben, sammlung)
    }

    /// Schreibt den Bund **daneben** — noch nicht an seinen Platz (#502).
    ///
    /// Getrennt vom Einhängen, weil die Reihenfolge über eine Aussperrung
    /// entscheidet. `umstellen_mit_ausweg` verschloss die Sammlung mit einem
    /// Zufallsschlüssel und legte den Bund **danach** ab; scheiterte das
    /// Ablegen, war die Sammlung mit einem Schlüssel zu, den niemand mehr
    /// hatte — und die Sicherung, die unmittelbar davor entstand, ließ sich
    /// nicht zurückspielen, weil eine verschlossene Sammlung dafür seit #477
    /// nicht in Frage kommt.
    ///
    /// Die Nebendatei trägt nicht den Namen der Ablage. Sie ist damit keine
    /// „Anleitung zum Aufschließen" neben einer noch offenen Sammlung — der
    /// Einwand, der die alte Reihenfolge begründete, bleibt gewahrt.
    pub fn vorbereiten(&self, sammlung: &std::path::Path) -> Result<PathBuf, AppError> {
        let ziel = pfad(sammlung);
        let json = serde_json::to_vec_pretty(self).map_err(|_| abgewiesen())?;

        let (weg, mut datei) = crate::paths::reserve_sidecar(&ziel)?;
        let geschrieben = {
            use std::io::Write as _;
            datei.write_all(&json).and_then(|()| datei.sync_all())
        };
        drop(datei);

        if geschrieben.is_err() {
            let _ = std::fs::remove_file(&weg);
            return Err(nicht_abzulegen("keyring_write"));
        }
        Ok(weg)
    }

    /// Hängt die vorbereitete Ablage an ihren Platz.
    ///
    /// Der einzige Schritt, der danach noch schiefgehen kann — und er dauert
    /// so lange wie ein `rename`.
    pub fn einhaengen(neben: &std::path::Path, sammlung: &std::path::Path) -> Result<(), AppError> {
        let ziel = pfad(sammlung);
        if std::fs::rename(neben, &ziel).is_err() {
            let _ = std::fs::remove_file(neben);
            return Err(nicht_abzulegen("keyring_rename"));
        }
        crate::paths::ensure_private_file(&ziel)
    }

    /// Liest den Bund neben der Sammlung.
    pub fn laden(sammlung: &std::path::Path) -> Result<Self, AppError> {
        let inhalt = std::fs::read(pfad(sammlung)).map_err(|_| abgewiesen())?;
        serde_json::from_slice(&inhalt).map_err(|_| abgewiesen())
    }

    /// Woran sich erkennen lässt, zu welcher Sammlung eine Ablage gehört.
    ///
    /// SQLCipher schreibt ein zufälliges Salz an den Anfang jeder Datei. Es
    /// bleibt, solange die Sammlung dasselbe Schloss hat, und ändert sich mit
    /// jedem neuen. Geheim ist es nicht. `None` bei einer offenen Sammlung.
    #[must_use]
    pub fn salz(sammlung: &std::path::Path) -> Option<String> {
        use std::io::Read as _;
        if !crate::db::Database::ist_verschluesselt(sammlung) {
            return None;
        }
        let mut kopf = [0_u8; 16];
        std::fs::File::open(sammlung)
            .and_then(|mut datei| datei.read_exact(&mut kopf))
            .ok()?;
        Some(kopf.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// Wo die Ablage eines früheren Schlosses aufgehoben ist.
    #[must_use]
    pub fn aufgehoben(sammlung: &std::path::Path, salz: &str) -> PathBuf {
        sammlung.with_file_name(format!("{ABLAGE}-{salz}"))
    }

    /// Hebt die Ablage auf, bevor das Schloss fällt oder ein anderes kommt.
    ///
    /// Sicherungen von früher sind mit ihr verschlossen und tragen sie bis 1.5.2
    /// nicht in sich. Sie zu löschen machte aus jeder von ihnen eine Datei, die
    /// niemand mehr öffnen kann (#593).
    pub fn aufheben(sammlung: &std::path::Path) -> Result<(), AppError> {
        let Some(salz) = Self::salz(sammlung) else {
            return Ok(());
        };
        let ziel = Self::aufgehoben(sammlung, &salz);
        if ziel.exists() || !Self::vorhanden(sammlung) {
            return Ok(());
        }
        let (neben, mut datei) = crate::paths::reserve_sidecar(&ziel)?;
        let kopiert = std::fs::File::open(pfad(sammlung))
            .and_then(|mut quelle| std::io::copy(&mut quelle, &mut datei))
            .and_then(|_| datei.sync_all())
            .and_then(|()| std::fs::rename(&neben, &ziel));
        if let Err(fehler) = kopiert {
            let _ = std::fs::remove_file(&neben);
            return Err(AppError::new(&catalog::FILE_NOT_WRITABLE)
                .with_reason_en(
                    "Der Schlüssel zu Ihren bisherigen Sicherungen ließ sich nicht aufheben. \
                     Es wurde nichts verändert.",
                    "The key to your existing backups could not be kept. Nothing was changed.",
                )
                .with_detail(format!("keyring_keep kind={:?}", fehler.kind())));
        }
        crate::paths::ensure_private_file(&ziel)
    }

    /// Ob es neben dieser Sammlung einen Bund gibt.
    #[must_use]
    pub fn vorhanden(sammlung: &std::path::Path) -> bool {
        pfad(sammlung).exists()
    }
}

/// Der Fehler, wenn der Bund nicht abzulegen ist.
fn nicht_abzulegen(detail: &'static str) -> AppError {
    AppError::new(&catalog::FILE_NOT_WRITABLE)
        .with_reason_en(
            "Die Wiederherstellungscodes ließen sich nicht ablegen. Ihre Sammlung wurde \
             deshalb nicht verschlossen.",
            "The recovery codes could not be stored. Your collection was therefore not locked.",
        )
        .with_detail(detail)
}

fn pfad(sammlung: &std::path::Path) -> std::path::PathBuf {
    sammlung.with_file_name(ABLAGE)
}

/// Wieder das Vierergruppenmuster, in dem die Codes ausgedruckt werden.
fn mit_bindestrichen(geputzt: &str) -> String {
    geputzt
        .as_bytes()
        .chunks(4)
        .map(|stueck| String::from_utf8_lossy(stueck).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// **Ein** Fehler für alles.
///
/// Falsches Kennwort, falscher Code, fehlende Datei, beschädigter Inhalt: von
/// außen sieht das gleich aus. Wer ablesen könnte, dass der Code stimmte und
/// nur die Datei fehlt, wüsste mehr, als ihm zusteht.
fn abgewiesen() -> AppError {
    AppError::new(&catalog::DATABASE_LOCKED).with_detail("keyring_rejected")
}
