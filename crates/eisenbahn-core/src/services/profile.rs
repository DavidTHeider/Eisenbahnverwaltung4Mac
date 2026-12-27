//! Mehrere Nutzer an einem Rechner, jeder mit eigener Sammlung (#361).
//!
//! Ein Profil ist ein eigener Datenordner — eigene Datenbank, eigene Bilder,
//! eigene Dokumente, eigene Sicherungen. Mehr nicht: **keine Rollen, keine
//! Rechteverwaltung, kein Zugriff des einen auf das andere.** Ein Profil ist
//! ein getrennter Bestand, keine Berechtigungsstufe.
//!
//! **Die Einrichtung ist freiwillig.** Wer kein Profil anlegt, für den ändert
//! sich nichts: dieselbe Sammlung an derselben Stelle, kein zusätzlicher
//! Schritt beim Start. Das ist keine Höflichkeit, sondern Z-4 — der Zielnutzer
//! ist ein nichttechnischer Anwender, und ein Auswahlbildschirm vor der eigenen
//! Modellbahnsammlung ist für ihn eine Hürde ohne Gegenwert.
//!
//! Die Liste der Profile liegt als `profile.json` im **Wurzelordner**, nicht in
//! einem Profil. Sonst müsste man ein Profil öffnen, um zu erfahren, welche es
//! gibt.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{catalog, AppError};
use crate::paths;

use super::mfa;

/// Ein Profil, wie es in der Auswahl steht.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Die Kennung — zugleich der Ordnername. Nur `a-z`, `0-9` und `-`.
    pub slug: String,
    /// Was der Nutzer eingegeben hat, unverändert.
    ///
    /// Getrennt von der Kennung, weil „Müllers Anlage" ein guter Name und ein
    /// schlechter Ordnername ist. In der Auswahl steht der Name.
    pub name: String,
}

/// Was im Wurzelordner steht.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Verzeichnis {
    #[serde(default)]
    profile: Vec<Profile>,
    /// Womit die Auswahl vorbelegt wird.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    zuletzt: Option<String>,
    /// Zuletzt wurde bewusst die Sammlung ohne Profil geöffnet. Ein fehlendes
    /// `zuletzt` allein sagt das nicht: Es fehlt auch, solange niemand gewählt
    /// hat und nachdem das gemerkte Profil entfernt wurde.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ohne_profil: bool,
}

const DATEI: &str = "profile.json";

/// Wie lang eine Kennung höchstens werden darf.
///
/// Nicht die Grenze irgendeines Dateisystems, sondern deutlich darunter: eine
/// Kennung ist ein Ordnername, und ein Pfad besteht aus mehreren davon.
const MAX_KENNUNG: usize = 64;

/// Namen, die auf manchen Dateisystemen Geräte bezeichnen und keine Ordner sein
/// können.
///
/// Der Datenordner darf auf einem fremden Datenträger liegen, und ein Fehler, der
/// erst aus dem Dateisystem kommt, sagt dem Nutzer nicht, woran es lag (#361).
fn ist_geraetename(kennung: &str) -> bool {
    const GERAETE: &[&str] = &[
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    GERAETE.contains(&kennung)
}

#[derive(Debug)]
pub struct ProfileService;

impl ProfileService {
    /// Alle Profile, in der Reihenfolge, in der sie angelegt wurden.
    pub fn list() -> Result<Vec<Profile>, AppError> {
        Ok(lies()?.profile)
    }

    /// Ob beim Start gefragt werden muss.
    ///
    /// Erst ab zwei Profilen. Ein Auswahlbildschirm mit genau einem Knopf ist
    /// ein Klick ohne Entscheidung, und keins zu haben ist der Regelfall. Wer
    /// sich für die Sammlung ohne Profil entschieden hat, wird so wenig wieder
    /// gefragt wie jemand, der ein Profil gewählt hat.
    pub fn wird_gewaehlt() -> Result<bool, AppError> {
        let verzeichnis = lies()?;
        Ok(verzeichnis.profile.len() >= 2 && !verzeichnis.ohne_profil)
    }

    /// Welches Profil zuletzt geöffnet wurde.
    pub fn last_opened() -> Result<Option<String>, AppError> {
        Ok(lies()?.zuletzt)
    }

    /// Legt ein Profil an und gibt es zurück.
    ///
    /// Der Ordner entsteht dabei mit — und mit den Rechten, die Nutzerdaten
    /// zustehen (#104). Ein Profil, dessen Ordner allen offensteht, wäre die
    /// Abschottung, die es verspricht, gerade nicht.
    pub fn create(name: &str) -> Result<Profile, AppError> {
        // Lesen, ändern, schreiben unter einer Klammer (#386).
        mit_sperre(|| {
            let name = name.trim();
            let slug = kennung(name)?;

            let mut verzeichnis = lies()?;
            if verzeichnis.profile.iter().any(|p| p.slug == slug) {
                return Err(AppError::new(&catalog::PROFILE_NAME_TAKEN)
                    .with_reason_en(
                        format!("Ein Profil namens „{name}“ gibt es schon."),
                        format!("A profile named “{name}” already exists."),
                    )
                    .with_detail("profile_name_taken"));
            }

            let profil = Profile {
                slug,
                name: name.to_owned(),
            };
            paths::ensure_dir(&ordner_von(&profil.slug)?)?;
            verzeichnis.profile.push(profil.clone());
            schreib(&verzeichnis)?;

            tracing::info!("Profil angelegt");
            Ok(profil)
        })
    }

    /// Ändert den angezeigten Namen. Der Ordner bleibt, wo er ist.
    ///
    /// Ein Umzug bei jeder Umbenennung wäre eine Gelegenheit, Daten zu
    /// verlieren, für einen rein kosmetischen Gewinn.
    pub fn rename(slug: &str, name: &str) -> Result<(), AppError> {
        // Lesen, ändern, schreiben unter einer Klammer (#386).
        mit_sperre(|| {
            let name = name.trim();
            // Über dieselbe Prüfung wie beim Anlegen: ein Name, aus dem sich keine
            // Kennung bilden ließe, taugt auch als Anzeigename nicht.
            kennung(name)?;

            let mut verzeichnis = lies()?;
            let Some(eintrag) = verzeichnis.profile.iter_mut().find(|p| p.slug == slug) else {
                return Err(unbekannt(slug));
            };
            eintrag.name = name.to_owned();
            schreib(&verzeichnis)
        })
    }

    /// Nimmt ein Profil aus der Liste — **ohne** seine Daten anzufassen.
    ///
    /// Wer ein Profil entfernt, will es meist aus der Liste nehmen, nicht eine
    /// über Jahre gepflegte Sammlung löschen. Was mit dem Ordner geschieht,
    /// entscheidet der Nutzer danach selbst; die Oberfläche sagt ihm, wo er
    /// liegt.
    pub fn remove(slug: &str) -> Result<(), AppError> {
        // Lesen, ändern, schreiben unter einer Klammer (#386).
        mit_sperre(|| {
            let mut verzeichnis = lies()?;
            let vorher = verzeichnis.profile.len();
            verzeichnis.profile.retain(|p| p.slug != slug);
            if verzeichnis.profile.len() == vorher {
                return Err(unbekannt(slug));
            }
            if verzeichnis.zuletzt.as_deref() == Some(slug) {
                verzeichnis.zuletzt = None;
            }
            verzeichnis.ohne_profil &= !verzeichnis.profile.is_empty();
            schreib(&verzeichnis)?;

            tracing::info!("Profil aus der Liste genommen");
            Ok(())
        })
    }

    /// Merkt ein Profil für den **nächsten** Start — ohne den laufenden anzufassen.
    ///
    /// Das ist der Weg, den die Oberfläche geht: sie merkt die Wahl und startet
    /// die Anwendung neu. Den laufenden Prozess dabei umzustellen wäre ein
    /// Fehler, und kein theoretischer — die automatische Sicherung läuft beim
    /// Start in einem eigenen Faden und bildet ihre Pfade über `data_dir()`.
    /// Sie schriebe die Sammlung des einen Profils in den Sicherungsordner des
    /// anderen, quer durch die Abschottung, die Profile ausmacht.
    pub fn remember(slug: &str) -> Result<Profile, AppError> {
        // Lesen, ändern, schreiben unter einer Klammer (#386).
        mit_sperre(|| {
            let mut verzeichnis = lies()?;
            let Some(profil) = verzeichnis.profile.iter().find(|p| p.slug == slug).cloned() else {
                return Err(unbekannt(slug));
            };

            paths::ensure_dir(&ordner_von(&profil.slug)?)?;
            verzeichnis.zuletzt = Some(profil.slug.clone());
            verzeichnis.ohne_profil = false;
            schreib(&verzeichnis)?;

            tracing::info!("Profil für den nächsten Start gemerkt");
            Ok(profil)
        })
    }

    /// Wählt für den **nächsten** Start die Sammlung ohne Profil — ohne den
    /// laufenden anzufassen. Das Gegenstück zu [`Self::remember`].
    pub fn forget() -> Result<(), AppError> {
        // Lesen, ändern, schreiben unter einer Klammer (#386).
        mit_sperre(|| {
            let mut verzeichnis = lies()?;
            verzeichnis.zuletzt = None;
            // Ohne Profile gab es nichts zu entscheiden.
            verzeichnis.ohne_profil = !verzeichnis.profile.is_empty();
            schreib(&verzeichnis)?;

            tracing::info!("Profil für den nächsten Start vergessen");
            Ok(())
        })
    }

    /// Wählt das Profil für **diesen** Lauf und merkt es für den nächsten.
    ///
    /// **Vor** dem Öffnen der Datenbank zu rufen: danach zeigten die Pfade auf
    /// das eine Profil und die offene Verbindung auf das andere. Für den
    /// Wechsel aus der laufenden Anwendung ist [`Self::remember`] der richtige
    /// Weg.
    pub fn open(slug: &str) -> Result<Profile, AppError> {
        let profil = Self::remember(slug)?;
        paths::set_active_profile(Some(&profil.slug));
        tracing::info!("Profil geöffnet");
        Ok(profil)
    }

    /// Verlässt das Profil und meint wieder den Ordner ohne Profil.
    ///
    /// Der Weg zurück muss es geben: wer ein Profil ausprobiert und feststellt,
    /// dass seine Sammlung woanders liegt, darf nicht darin festsitzen.
    pub fn leave() -> Result<(), AppError> {
        // Erst vergessen, dann umstellen: scheitert das Schreiben, zeigte der
        // laufende Prozess sonst schon auf den Wurzelordner, während die offene
        // Datenbank noch im Profil liegt (#361).
        Self::forget()?;
        paths::set_active_profile(None);
        Ok(())
    }

    /// Was der Start vorgefunden hat — und warum (#489).
    ///
    /// Mit Namen für die Fälle, in denen kein Profil offen ist. Der Unterschied zwischen „hier gibt es
    /// keine Profile" und „Ihre Profilliste ist beschädigt" ist für den Nutzer
    /// der ganze Unterschied: im zweiten Fall sieht er eine leere Sammlung und
    /// hält sie für seine.
    ///
    /// Die abweichenden Fälle stehen zusätzlich im Protokoll — **ohne Kennung**
    /// (Z-6): eine Kennung entsteht aus dem Namen, den der Nutzer eingetippt hat.
    pub fn startbefund() -> Startbefund {
        let Ok(verzeichnis) = lies() else {
            tracing::warn!("Die Liste der Profile ließ sich nicht lesen");
            return Startbefund::ListeUnlesbar;
        };
        let Some(slug) = verzeichnis.zuletzt else {
            return Startbefund::OhneProfil;
        };
        let Some(profil) = verzeichnis.profile.into_iter().find(|p| p.slug == slug) else {
            tracing::warn!("Das gemerkte Profil steht nicht mehr in der Liste");
            return Startbefund::Verschwunden;
        };

        // **Geprüft, nicht geglaubt** (#361). `profile.json` liegt im
        // Datenordner des Nutzers und lässt sich mit jedem Editor öffnen; was
        // darin steht, ist Eingabe und keine Wahrheit. Ein Eintrag wie
        // `../../fremd` ließe `data_dir()` aus der Profilablage hinauszeigen —
        // dieselbe Regel wie für die Altdatenbank (#329).
        if ordner_von(&profil.slug).is_err() {
            tracing::warn!("Die Kennung des gemerkten Profils taugt nicht als Ordnername");
            return Startbefund::KennungUnbrauchbar;
        }

        // **Ein geschütztes Profil wird hier nicht geöffnet** (#362).
        // Beim Start gibt es noch keine Oberfläche, die nach einem Code fragen
        // könnte — und wer die Datenbank vorher öffnet, hat den zweiten Faktor
        // zur Anzeige gemacht. Die Zusage steht **hier** und nicht beim
        // Aufrufer: ein Schloss, das jeder Aufrufer selbst zuhalten muss, ist
        // keins.
        //
        // Lässt sich die Angabe dazu nicht lesen, gilt es als geschützt (#593):
        // Eine beschädigte Datei zu haben heißt, einmal eine angelegt zu haben.
        if Self::verlangt_mfa(&profil.slug).unwrap_or(true) {
            tracing::info!("Profil ist geschützt und bleibt verschlossen");
            return Startbefund::Verschlossen(profil);
        }
        paths::set_active_profile(Some(&profil.slug));
        Startbefund::Geoeffnet(profil)
    }

    /// Merkt, was der Start vorgefunden hat — **einmal**, vom Start selbst.
    ///
    /// Der Grund, warum es dieses Gedächtnis gibt, steht bei [`STARTBEFUND`]:
    /// [`Self::startbefund`] darf nach dem Start nicht noch einmal gerufen
    /// werden, und ein Leser, der die Frage später beantwortet haben will,
    /// braucht deshalb eine Antwort, die nicht neu erhoben wird.
    pub fn befund_merken(befund: &Startbefund) {
        let mut gemerkt = match STARTBEFUND.write() {
            Ok(schloss) => schloss,
            Err(vergiftet) => vergiftet.into_inner(),
        };
        *gemerkt = befund.clone();
    }

    /// Was der Start vorgefunden hat — aus dem Gedächtnis, ohne Seiteneffekt.
    ///
    /// [`Startbefund::OhneProfil`], solange niemand etwas gemerkt hat. Das ist
    /// die richtige Vorgabe: wer nichts wiederherzustellen versucht hat, hat
    /// auch nichts vermisst.
    pub fn gemerkter_befund() -> Startbefund {
        match STARTBEFUND.read() {
            Ok(schloss) => schloss.clone(),
            Err(vergiftet) => vergiftet.into_inner().clone(),
        }
    }

    /// Der Name des Profils, dessen Sammlung **jetzt** offen ist (#489).
    ///
    /// Nicht dasselbe wie [`Self::startbefund`], und der Unterschied ist der
    /// Grund, warum es diese Funktion gibt: `startbefund()` beantwortet „was
    /// fand der Start vor?" und gibt für ein geschütztes Profil `Verschlossen`
    /// zurück — auch dann noch, wenn der Nutzer den Code längst eingegeben hat.
    /// Der zweite Faktor bleibt ja eingeschaltet.
    ///
    /// Gefragt ist hier aber der Stand des laufenden Prozesses, und den hält
    /// [`paths::active_profile`]: gesetzt vom Start und von [`Self::open`].
    /// Wer stattdessen den Startbefund nähme, zeigte ausgerechnet dem Nutzer
    /// mit dem geschützten Profil nirgends dessen Namen an.
    ///
    /// Gibt `None` zurück, wenn kein Profil offen ist — der Regelfall — oder
    /// wenn die Liste nicht lesbar ist. Ein Name ist eine Beschriftung; ihn
    /// nicht zu wissen ist kein Fehler, den ein Aufrufer behandeln müsste.
    pub fn aktiver_name() -> Option<String> {
        let slug = paths::active_profile()?;
        lies()
            .ok()?
            .profile
            .into_iter()
            .find(|p| p.slug == slug)
            .map(|p| p.name)
    }

    /// Wo die Daten eines Profils liegen — für die Oberfläche, die es sagt.
    pub fn folder(slug: &str) -> Result<PathBuf, AppError> {
        ordner_von(slug)
    }

    // --- Der zweite Faktor (#362) -------------------------------------------

    /// Ob dieses Profil einen Code verlangt.
    pub fn verlangt_mfa(slug: &str) -> Result<bool, AppError> {
        Ok(mfa_ablage(slug)?.is_some())
    }

    /// Bereitet das Einschalten vor: ein Geheimnis und die Adresse dazu.
    ///
    /// **Speichert noch nichts.** Wer die Adresse falsch abtippt und dann
    /// eingeschaltet hätte, sperrte sich aus einer Sammlung aus, die er nie
    /// wieder sieht. Erst ein Code, der stimmt, schaltet ein.
    pub fn mfa_vorbereiten(slug: &str) -> Result<MfaVorschlag, AppError> {
        let profil = Self::list()?
            .into_iter()
            .find(|p| p.slug == slug)
            .ok_or_else(|| unbekannt(slug))?;
        let totp = mfa::Totp::neu()?;
        Ok(MfaVorschlag {
            base32: totp.base32(),
            adresse: totp.otpauth(&profil.name),
        })
    }

    /// Schaltet den zweiten Faktor ein — gegen einen Code, der stimmt.
    ///
    /// Gibt die Wiederherstellungscodes zurück. Sie werden **nur hier** im
    /// Klartext gesehen; gespeichert sind sie als Streuwerte.
    pub fn mfa_einschalten(slug: &str, base32: &str, code: &str) -> Result<Vec<String>, AppError> {
        // **Nicht über einen bestehenden hinweg** (#362). Sonst rief
        // jemand diesen Weg mit einem eigenen Geheimnis und einem dazu selbst
        // erzeugten Code — und ersetzte Geheimnis, Wiederherstellungscodes,
        // Sperre und Wiederverwendungsstand des Nutzers. Wer wechseln will,
        // schaltet erst aus, und dafür braucht er den alten Code.
        if Self::verlangt_mfa(slug)? {
            return Err(AppError::new(&catalog::MFA_ALREADY_ON).with_detail("mfa_already_on"));
        }

        let totp = mfa::Totp::aus_base32(base32).ok_or_else(mfa::code_falsch)?;
        let base32 = base32.to_owned();

        let jetzt = mfa::jetzt();
        let Some(fenster) = totp.stimmt(code, jetzt) else {
            return Err(mfa::code_falsch());
        };

        let codes = mfa::neue_wiederherstellungscodes()?;
        schreib_mfa(
            slug,
            &mfa::MfaAblage {
                geheimnis: base32,
                wiederherstellung: mfa::Wiederherstellung::aus_codes(&codes),
                letztes_fenster: fenster,
                fehlversuche: 0,
                gesperrt_bis: 0,
            },
        )?;

        tracing::info!("Zweiter Faktor eingeschaltet");
        Ok(codes)
    }

    /// Schaltet ihn wieder aus — ebenfalls gegen einen Code.
    ///
    /// Sonst wäre der zweite Faktor mit einem Klick weg, von jedem, der vor dem
    /// offenen Rechner sitzt.
    pub fn mfa_ausschalten(slug: &str, code: &str) -> Result<(), AppError> {
        Self::mfa_pruefen(slug, code)?;
        let pfad = mfa_pfad(slug)?;
        std::fs::remove_file(&pfad).map_err(|fehler| {
            AppError::new(&catalog::FILE_NOT_WRITABLE)
                .with_reason_en(
                    "Der zweite Faktor ließ sich nicht ausschalten.",
                    "The second factor could not be switched off.",
                )
                .with_detail(format!("mfa_remove kind={:?}", fehler.kind()))
        })?;
        tracing::info!("Zweiter Faktor ausgeschaltet");
        Ok(())
    }

    /// Prüft einen Code oder einen Wiederherstellungscode.
    ///
    /// Jeder Erfolg und jeder Fehlversuch wird festgehalten: derselbe Code darf
    /// kein zweites Mal gelten, und nach zu vielen Fehlversuchen wird gewartet.
    pub fn mfa_pruefen(slug: &str, eingabe: &str) -> Result<(), AppError> {
        let Some(mut ablage) = mfa_ablage(slug)? else {
            // Kein zweiter Faktor eingeschaltet — dann gibt es nichts zu prüfen.
            return Ok(());
        };

        let jetzt = mfa::jetzt();

        // **Erst der Wiederherstellungscode, dann die Sperre** (#362). Andersherum empfahl die Meldung zu EBV-MFA-0002 ausdrücklich
        // einen Wiederherstellungscode — und lehnte ihn dann ab. Wer sein
        // Telefon nicht hat, sitzt sonst eine Minute vor einem Rat, der nicht
        // funktioniert.
        //
        // Das schwächt die Bremse nicht: ein Wiederherstellungscode hat rund
        // vierzig Bit, und ein falscher zählt weiter hoch.
        if ablage.wiederherstellung.loese_ein(eingabe) {
            ablage.fehlversuche = 0;
            ablage.gesperrt_bis = 0;
            schreib_mfa(slug, &ablage)?;
            tracing::info!(
                offen = ablage.wiederherstellung.offen(),
                "Wiederherstellungscode eingelöst"
            );
            return Ok(());
        }

        if jetzt < ablage.gesperrt_bis {
            return Err(mfa::zu_viele_versuche());
        }

        let totp = mfa::totp_aus(&ablage).ok_or_else(mfa::code_falsch)?;
        match totp.stimmt(eingabe, jetzt) {
            // **Größer**, nicht größer-gleich: derselbe Code gilt kein zweites
            // Mal. Ein abgelesener wäre sonst dreißig Sekunden ein Nachschlüssel.
            Some(fenster) if fenster > ablage.letztes_fenster => {
                ablage.letztes_fenster = fenster;
                ablage.fehlversuche = 0;
                ablage.gesperrt_bis = 0;
                schreib_mfa(slug, &ablage)?;
                Ok(())
            }
            _ => {
                // Nach Ablauf einer Sperre wieder bei eins anfangen: sonst
                // löste schon der nächste Fehlversuch sofort die nächste
                // Sperre aus (#362).
                if ablage.gesperrt_bis != 0 && jetzt >= ablage.gesperrt_bis {
                    ablage.fehlversuche = 0;
                    ablage.gesperrt_bis = 0;
                }
                ablage.fehlversuche += 1;
                if ablage.fehlversuche >= mfa::FEHLVERSUCHE_BIS_SPERRE {
                    ablage.gesperrt_bis = jetzt + mfa::SPERRE_SEKUNDEN;
                }
                schreib_mfa(slug, &ablage)?;
                tracing::warn!(fehlversuche = ablage.fehlversuche, "Einmalcode abgelehnt");
                if ablage.gesperrt_bis > jetzt {
                    Err(mfa::zu_viele_versuche())
                } else {
                    Err(mfa::code_falsch())
                }
            }
        }
    }
}

/// Was der Start vorgefunden hat, für die ganze Laufzeit gemerkt (#489).
///
/// **Prozessweit und einmal gesetzt**, aus demselben Grund wie
/// [`paths::active_profile`]: Der Befund entsteht beim Start, bevor die
/// Datenbank offen ist, und ändert sich danach nicht mehr.
///
/// Warum überhaupt gemerkt und nicht bei Bedarf neu erhoben: Weil
/// [`ProfileService::startbefund`] einen Seiteneffekt hat. Es stellt mit
/// `paths::set_active_profile` den Datenordner des Prozesses um. Ein zweiter
/// Aufruf aus der laufenden Anwendung — etwa aus `profile_state` — schaltete
/// ihn um, während die offene Datenbank noch zum vorigen Profil gehört. Die
/// automatische Sicherung schriebe danach in den Ordner des einen Profils, was
/// aus der Sammlung des anderen stammt. Erheben darf ihn deshalb nur der Start;
/// alle anderen fragen [`ProfileService::gemerkter_befund`].
static STARTBEFUND: std::sync::RwLock<Startbefund> =
    std::sync::RwLock::new(Startbefund::OhneProfil);

/// Was der Start über die Profile vorgefunden hat (#489).
///
/// Vier der sechs Fälle enden ohne offenes Profil, und sie sehen für den Nutzer
/// gleich aus: die Sammlung im Wurzelordner. Zwei davon sind der Regelfall, drei
/// sind ein Befund — deshalb tragen sie hier Namen statt eines gemeinsamen
/// `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Startbefund {
    /// Kein Profil gemerkt. Der Regelfall, und keine Meldung wert.
    OhneProfil,
    /// Das gemerkte Profil ist offen; seine Pfade gelten.
    Geoeffnet(Profile),
    /// Geschützt (#362) — die Oberfläche fragt nach dem Code.
    Verschlossen(Profile),
    /// `profile.json` ließ sich nicht lesen oder ist beschädigt.
    ListeUnlesbar,
    /// Gemerkt, aber nicht mehr in der Liste.
    Verschwunden,
    /// Gemerkt, aber die Kennung taugt nicht als Ordnername — von Hand verbogen.
    KennungUnbrauchbar,
}

impl Startbefund {
    /// Was dem Nutzer davon zu sagen ist — oder nichts (#489).
    ///
    /// Die Antwort ist ein typisierter Fehler nach Z-5: Ursache, Rat und eine
    /// stabile Kennung. Vorher stand hier nur ein `tracing::warn!`, und das
    /// liest niemand, dessen Sammlung gerade verschwunden scheint.
    ///
    /// **Vier der sechs Fälle sind stumm**, und jeder aus einem eigenen Grund:
    ///
    /// * [`Self::OhneProfil`] und [`Self::Geoeffnet`] sind der Regelfall. Wer
    ///   kein Profil angelegt hat, darf von Profilen nichts merken (Z-13).
    /// * [`Self::Verschlossen`] ist kein Störfall, sondern die Codeabfrage. Sie
    ///   steht ohnehin vor der Sammlung und erklärt sich selbst (#362).
    /// * [`Self::ListeUnlesbar`] ist **schon** sichtbar: `profile_state` liest
    ///   dieselbe Datei und scheitert daran, die Oberfläche bekommt
    ///   `EBV-IO-0001` im Klartext und öffnet den Profildialog. Ein zweiter
    ///   Befund daneben wäre dieselbe Auskunft in zwei Fassungen — und zwei
    ///   Meldungen für eine Sache sind schlechter als eine.
    #[must_use]
    pub fn stoerung(&self) -> Option<AppError> {
        match self {
            Self::OhneProfil | Self::Geoeffnet(_) | Self::Verschlossen(_) | Self::ListeUnlesbar => {
                None
            }
            // **Ohne Kennung und ohne Namen** (Z-6): beides entsteht aus dem,
            // was der Nutzer eingetippt hat. Der Rat kommt ohne sie aus.
            Self::Verschwunden => Some(
                AppError::new(&catalog::PROFILE_GONE_AT_START).with_detail("profile_gone_at_start"),
            ),
            Self::KennungUnbrauchbar => Some(
                AppError::new(&catalog::PROFILE_SLUG_UNUSABLE)
                    .with_detail("profile_slug_unusable_at_start"),
            ),
        }
    }
}

/// Was die Oberfläche zum Einschalten braucht.
#[derive(Debug, Clone, Serialize)]
pub struct MfaVorschlag {
    /// Das Geheimnis, wie es in der Authenticator-App steht — zum Abtippen.
    pub base32: String,
    /// Dieselbe Angabe als `otpauth://`-Adresse für den QR-Code.
    pub adresse: String,
}

/// Wo der zweite Faktor eines Profils liegt.
///
/// **Im Ordner des Profils**, nicht in der Profilliste: die Liste steht im
/// Wurzelordner, den jedes Profil liest.
fn mfa_pfad(slug: &str) -> Result<PathBuf, AppError> {
    Ok(ordner_von(slug)?.join("mfa.json"))
}

fn mfa_ablage(slug: &str) -> Result<Option<mfa::MfaAblage>, AppError> {
    let pfad = mfa_pfad(slug)?;
    match std::fs::read_to_string(&pfad) {
        Ok(inhalt) => serde_json::from_str(&inhalt).map(Some).map_err(|_| {
            AppError::new(&catalog::FILE_NOT_READABLE)
                .with_reason_en(
                    "Die Angaben zum zweiten Faktor sind beschädigt.",
                    "The second factor's settings are damaged.",
                )
                .with_detail("mfa_parse")
        }),
        Err(fehler) if fehler.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(fehler) => Err(AppError::new(&catalog::FILE_NOT_READABLE)
            .with_detail(format!("mfa_read kind={:?}", fehler.kind()))),
    }
}

fn schreib_mfa(slug: &str, ablage: &mfa::MfaAblage) -> Result<(), AppError> {
    let ziel = mfa_pfad(slug)?;
    paths::ensure_dir(&ordner_von(slug)?)?;

    let json = serde_json::to_string_pretty(ablage)
        .map_err(|_| AppError::new(&catalog::FILE_NOT_WRITABLE).with_detail("mfa_serialise"))?;

    let (unfertig, mut offen) = paths::reserve_sidecar(&ziel)?;
    let geschrieben = {
        use std::io::Write as _;
        offen
            .write_all(json.as_bytes())
            .and_then(|()| offen.sync_all())
            .and_then(|()| {
                drop(offen);
                std::fs::rename(&unfertig, &ziel)
            })
    };

    if let Err(fehler) = geschrieben {
        let _ = std::fs::remove_file(&unfertig);
        return Err(AppError::new(&catalog::FILE_NOT_WRITABLE)
            .with_detail(format!("mfa_write kind={:?}", fehler.kind())));
    }

    paths::ensure_private_file(&ziel)
}

/// Aus einem Namen eine Kennung, die als Ordnername taugt.
///
/// Nur `a-z`, `0-9` und `-`. Das ist strenger als nötig und mit Absicht: der
/// Name kommt aus einem Textfeld, und ein Ordnername, der daraus entsteht, darf
/// unter **keinen** Umständen aus der Profilablage herausführen. Wer nur
/// Trennzeichen entfernt, hat `..` noch nicht behandelt; wer eine Liste
/// verbotener Zeichen führt, vergisst eines.
///
/// Umlaute werden übertragen statt gestrichen, damit aus „Müller" nicht
/// „m-ller" wird — der Nutzer sieht ohnehin seinen Namen, aber ein Ordner soll
/// wiedererkennbar sein, wenn er ihn im Finder sucht.
fn kennung(name: &str) -> Result<String, AppError> {
    let mut raus = String::new();
    for zeichen in name.trim().to_lowercase().chars() {
        match zeichen {
            'a'..='z' | '0'..='9' => raus.push(zeichen),
            'ä' => raus.push_str("ae"),
            'ö' => raus.push_str("oe"),
            'ü' => raus.push_str("ue"),
            'ß' => raus.push_str("ss"),
            _ if raus.ends_with('-') || raus.is_empty() => {}
            _ => raus.push('-'),
        }
    }
    // Gekürzt statt am Dateisystem zu scheitern: eine Kennung von dreihundert
    // Zeichen legt auf manchen Systemen keinen Ordner an, und der Fehler käme
    // dann aus dem Dateisystem, ohne zu sagen, woran es lag. Der **Name** bleibt
    // vollständig — er ist es, den der Nutzer liest (#361).
    let raus: String = raus.chars().take(MAX_KENNUNG).collect();
    let raus = raus.trim_end_matches('-').to_owned();

    if raus.is_empty() || ist_geraetename(&raus) {
        return Err(
            AppError::new(&catalog::PROFILE_NAME_EMPTY).with_detail("profile_name_unusable")
        );
    }
    Ok(raus)
}

fn ordner_von(slug: &str) -> Result<PathBuf, AppError> {
    // Zweite Prüfung, obwohl `kennung()` schon eine ist: dieser Weg wird auch
    // mit einer Kennung aus der Datei betreten, und die Datei kann von Hand
    // bearbeitet worden sein.
    //
    // **Kleinschreibung ist Pflicht**, nicht Geschmack (#361): auf
    // einem üblichen Windows-Dateisystem bezeichnen „vater" und „VATER"
    // denselben Ordner. Zwei Profile, ein Ordner — die Abschottung wäre keine.
    let gestalt_stimmt = !slug.is_empty()
        && slug.len() <= MAX_KENNUNG
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !ist_geraetename(slug);
    if !gestalt_stimmt {
        return Err(AppError::new(&catalog::PROFILE_UNKNOWN).with_detail("profile_slug_invalid"));
    }
    Ok(paths::profiles_root()?.join(slug))
}

fn unbekannt(slug: &str) -> AppError {
    AppError::new(&catalog::PROFILE_UNKNOWN)
        .with_detail(format!("profile_unknown len={}", slug.len()))
}

/// Die Klammer über `lesen → ändern → schreiben` (#386).
///
/// Das Schreiben selbst war schon sicher — reserviert, geschrieben, umbenannt
/// (#331). Was fehlte, war die Klammer darüber: zwei gleichzeitig laufende
/// Anwendungen lesen denselben alten Stand, und die zweite, die schreibt,
/// verliert die Änderung der ersten. Wer in Fenster A ein Profil anlegt und in
/// Fenster B eines umbenennt, hat danach eines von beidem.
///
/// **Eine Datei als Sperre und kein Betriebssystemschloss.** `File::create_new`
/// ist auf allen drei Zielsystemen unteilbar, und mehr braucht es hier nicht:
/// die Sperre wird für Millisekunden gehalten, nicht für die Dauer einer
/// Sitzung.
///
/// **Eine liegengebliebene Sperre darf niemanden aussperren.** Stürzt die
/// Anwendung, während sie sie hält, bliebe die Datei liegen — und beim
/// nächsten Start ginge gar nichts mehr. Deshalb gilt sie nach einer halben
/// Minute als verwaist. Das ist großzügig gegenüber dem, was der Vorgang
/// wirklich braucht, und knapp genug, dass niemand ratlos davorsitzt.
fn mit_sperre<T>(arbeit: impl FnOnce() -> Result<T, AppError>) -> Result<T, AppError> {
    const VERSUCHE: u32 = 50;
    const WARTEN: std::time::Duration = std::time::Duration::from_millis(20);
    const VERWAIST_NACH: std::time::Duration = std::time::Duration::from_secs(30);

    let pfad = paths::root_dir()?.join("profile.lock");
    paths::ensure_dir(&paths::root_dir()?)?;

    let mut genommen = false;
    for _ in 0..VERSUCHE {
        match std::fs::File::create_new(&pfad) {
            Ok(_) => {
                genommen = true;
                break;
            }
            Err(fehler) if fehler.kind() == std::io::ErrorKind::AlreadyExists => {
                let verwaist = std::fs::metadata(&pfad)
                    .and_then(|daten| daten.modified())
                    .ok()
                    .and_then(|zeitpunkt| zeitpunkt.elapsed().ok())
                    .is_some_and(|alter| alter > VERWAIST_NACH);
                if verwaist {
                    tracing::warn!("verwaiste Profilsperre entfernt");
                    let _ = std::fs::remove_file(&pfad);
                    continue;
                }
                std::thread::sleep(WARTEN);
            }
            // Lässt sich die Sperre nicht anlegen — kein Schreibrecht, kein
            // Platz —, wird trotzdem gearbeitet. Ohne Sperre zu arbeiten ist
            // der bisherige Zustand; gar nicht zu arbeiten wäre schlechter.
            Err(_) => break,
        }
    }

    let ergebnis = arbeit();
    if genommen {
        let _ = std::fs::remove_file(&pfad);
    }
    ergebnis
}

fn datei() -> Result<PathBuf, AppError> {
    Ok(paths::root_dir()?.join(DATEI))
}

/// Liest das Verzeichnis. Gibt es keins, gibt es keine Profile.
///
/// Eine unlesbare Datei ist **kein** leeres Verzeichnis: dann stünde die
/// Auswahl leer da, und der Nutzer landete im Ordner ohne Profil — also in
/// einer fremden, womöglich leeren Sammlung.
fn lies() -> Result<Verzeichnis, AppError> {
    let pfad = datei()?;
    let inhalt = match std::fs::read_to_string(&pfad) {
        Ok(inhalt) => inhalt,
        Err(fehler) if fehler.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Verzeichnis::default())
        }
        Err(fehler) => {
            return Err(AppError::new(&catalog::FILE_NOT_READABLE)
                .with_reason_en(
                    "Die Liste der Profile ließ sich nicht lesen.",
                    "The list of profiles could not be read.",
                )
                .with_detail(format!("profile_read kind={:?}", fehler.kind())))
        }
    };

    serde_json::from_str(&inhalt).map_err(|_| {
        AppError::new(&catalog::FILE_NOT_READABLE)
            .with_reason_en(
                "Die Liste der Profile ist beschädigt.",
                "The list of profiles is damaged.",
            )
            .with_detail("profile_parse")
    })
}

/// Schreibt das Verzeichnis — daneben und dann umbenannt.
///
/// Dieselbe Reihenfolge wie bei Export und Sicherung (#331, #338): eine halbe
/// Profilliste ist schlimmer als keine, denn sie führt beim nächsten Start in
/// den falschen Ordner.
fn schreib(verzeichnis: &Verzeichnis) -> Result<(), AppError> {
    let ziel = datei()?;
    paths::ensure_dir(&paths::root_dir()?)?;

    let json = serde_json::to_string_pretty(verzeichnis)
        .map_err(|_| AppError::new(&catalog::FILE_NOT_WRITABLE).with_detail("profile_serialise"))?;

    let (unfertig, mut offen) = paths::reserve_sidecar(&ziel)?;
    let geschrieben = {
        use std::io::Write as _;
        offen
            .write_all(json.as_bytes())
            .and_then(|()| offen.sync_all())
            .and_then(|()| {
                drop(offen);
                std::fs::rename(&unfertig, &ziel)
            })
    };

    if let Err(fehler) = geschrieben {
        let _ = std::fs::remove_file(&unfertig);
        return Err(AppError::new(&catalog::FILE_NOT_WRITABLE)
            .with_reason_en(
                "Die Liste der Profile ließ sich nicht speichern.",
                "The list of profiles could not be saved.",
            )
            .with_detail(format!("profile_write kind={:?}", fehler.kind())));
    }

    paths::ensure_private_file(&ziel)
}
