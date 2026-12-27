//! Jeder Fehlergrund reist zweisprachig (#504).
//!
//! Z-5 verlangt von jedem Fehler vier Teile: was passiert ist, **warum**, was
//! jetzt zu tun ist, und eine stabile Kennung. Drei davon stehen im
//! Fehlerkatalog und sind dort seit #114 in beiden Sprachen — `fehlertexte.rs`
//! hält das fest. Das *Warum* ist der vierte und der einzige, der zur Laufzeit
//! entsteht: es steht nicht im Katalog, sondern an der Stelle, an der der
//! Fehler auftritt. Genau deshalb ist es der Übersetzung entgangen.
//!
//! Was das kostet, sieht man an der Fehlerkarte der Oberfläche: fehlt die
//! englische Fassung, zeigt die Karte **gar keine** Ursache, statt mitten im
//! Text die Sprache zu wechseln. Der Nutzer liest dann eine Fehlermeldung ohne
//! Grund — und der Unterschied zwischen „warum" und „nichts" ist für ihn der
//! zwischen weiterkommen und feststecken.
//!
//! # Warum dieser Wächter den Quelltext liest
//!
//! Ein Grund entsteht an der Fehlerstelle, nicht in einer Tabelle. Es gibt
//! keine Liste, über die sich laufen ließe, und keine eine Stelle, durch die
//! alle Gründe müssen: 234 Stellen in drei Kisten erzeugen je einen. Prüfbar
//! ist deshalb nur der Quelltext selbst.
//!
//! # Warum er dem Text folgt und nicht dem Methodennamen
//!
//! Die Zählung in #504 („28 `with_reason(`") ist um etwa das Vierfache zu
//! niedrig — es waren 136 —, und das ist bauartbedingt. Elf Hilfsfunktionen
//! der Form
//!
//! ```ignore
//! fn fehlschlag(fehler: &rusqlite::Error, grund: &str) -> AppError
//! ```
//!
//! reichen einen durchgereichten Text weiter. Wer `with_reason(` zählt, sieht
//! elf Stellen — und übersieht die 117 Aufrufer dahinter, die je einen eigenen
//! deutschen Satz hineingeben. Dieser Wächter erkennt solche **Sammelstellen**
//! daran, dass der Grund aus einem *Parameter* der umgebenden Funktion kommt,
//! und rechnet dann deren Aufrufer als Fehlergründe.
//!
//! Das geht über mehr als eine Stufe, weil der Quelltext es tut:
//! `name_conflict_or` in `services/collection.rs` reicht seinen eigenen
//! Parameter an `database_failure` weiter. Der Wächter verfolgt den Text
//! deshalb bis dorthin, wo er als Text hingeschrieben steht.
//!
//! Damit hält er auch die Tür zu, die ein Rückbau öffnen würde: eine neue
//! einsprachige Sammelstelle meldet sich mit allen ihren Aufrufern, nicht mit
//! einer Zeile.
//!
//! # Keine Ausnahmeliste
//!
//! Es gibt keine. Ein Grund, der einem Menschen gezeigt wird, hat eine
//! englische Fassung — oder er ist keiner.
// `indexing_slicing` wie in den übrigen Prüfungen: die Stellen, die hier
// zugreifen, prüfen die Länge unmittelbar davor — und ein Zugriff daneben soll
// diesen Wächter laut abbrechen lassen, nicht stillschweigend ein `None`
// liefern und dabei einen Fehlergrund übersehen.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::Path;

/// Jede Kiste, die einen `AppError` bauen kann.
///
/// Die Oberfläche steht nicht dabei: dort halten die Swift-Tests dieselbe
/// Zusage, mit eigenen Mitteln.
const KISTEN: &[&str] = &["eisenbahn-core", "eisenbahn-api", "eisenbahn-bridge"];

/// Zeichen, die im Deutschen vorkommen und im Englischen nicht.
///
/// `„` ist das entscheidende: beide Sprachen setzen Nutzereingaben in
/// Anführungszeichen, aber das deutsche öffnende ist ein anderes Zeichen als
/// das englische. Ein durchgereichter deutscher Satz verrät sich daran auch
/// dann, wenn er zufällig ohne Umlaut auskommt.
const DEUTSCHE_ZEICHEN: &[char] = &['ä', 'ö', 'ü', 'Ä', 'Ö', 'Ü', 'ß', '„'];

/// Wörter, die es im Deutschen gibt und im Englischen nicht (#151).
///
/// Die Zeichenprüfung darüber reicht nicht: „Der Datensatz ist im Papierkorb."
/// kommt ohne Umlaut und ohne deutsches Anführungszeichen aus und stand
/// deshalb als „englische Fassung" unbeanstandet da. Der Nutzer bekäme dann
/// mitten in einer englischen Meldung einen deutschen Satz — genau das, was
/// #504 abstellen sollte.
///
/// Ausdrücklich **ohne die Doppelgänger**: „was", „hat", „man", „war", „die",
/// „in", „an", „am", „so", „bald", „fast", „gift" heißen in beiden Sprachen
/// etwas. Ein Wächter, der bei „the file was not found" anschlägt, ist nach
/// dem dritten Mal abgeschaltet.
const DEUTSCHE_WOERTER: &[&str] = &[
    "aber", "auf", "aus", "bereits", "bitte", "dem", "den", "der", "des", "diese", "diesem",
    "dieser", "dieses", "durch", "ein", "eine", "einem", "einen", "einer", "gibt", "ist", "kein",
    "keine", "keinen", "konnte", "konnten", "liegt", "nicht", "nichts", "noch", "oder", "schon",
    "sich", "sind", "steht", "und", "vom", "von", "werden", "wird", "wurde", "wurden", "zum",
    "zur", "zwischen",
];

/// Wie viel kürzer die englische Fassung höchstens sein darf.
///
/// Eine Übersetzung ist kürzer als das deutsche Original — das Englische
/// braucht für dieselbe Aussage regelmäßig weniger Zeichen. Sie ist aber nicht
/// **beliebig** kürzer: ein Platzhalter wie `"x"` oder `"TODO"` neben einem
/// ganzen Satz ist keine Übersetzung, sondern eine Lücke mit Anführungszeichen.
///
/// Die Hälfte ist großzügig gegen den heutigen Bestand gewählt: der knappste
/// Fall darin liegt bei 61 %, der zweitknappste bei 69 %. Gemessen, nicht
/// geschätzt — die Schranke einmal auf 1,5 gestellt und die Ausgabe gelesen.
const MINDESTANTEIL: f64 = 0.5;

/// Die Wörter eines Textes, kleingeschrieben und ohne Satzzeichen.
///
/// Über die Wortgrenze und nicht über `contains`: „and" steckt in „standard",
/// „ein" in „being", und ein Wächter, der daran anschlägt, sagt nichts über
/// die Sprache.
fn woerter(text: &str) -> Vec<String> {
    text.split(|zeichen: char| !zeichen.is_alphanumeric())
        .filter(|wort| !wort.is_empty())
        .map(str::to_lowercase)
        .collect()
}

// --- Quellen ----------------------------------------------------------------

fn quellen() -> Vec<(String, String)> {
    let wurzel = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut raus = Vec::new();

    for kiste in KISTEN {
        let mut stapel = vec![wurzel.join("crates").join(kiste).join("src")];
        while let Some(ordner) = stapel.pop() {
            let Ok(eintraege) = std::fs::read_dir(&ordner) else {
                continue;
            };
            for eintrag in eintraege.flatten() {
                let pfad = eintrag.path();
                if pfad.is_dir() {
                    stapel.push(pfad);
                } else if pfad.extension().is_some_and(|endung| endung == "rs") {
                    if let Ok(inhalt) = std::fs::read_to_string(&pfad) {
                        let kurz = pfad
                            .strip_prefix(wurzel)
                            .unwrap_or(&pfad)
                            .display()
                            .to_string()
                            .replace('\\', "/");
                        raus.push((kurz, inhalt));
                    }
                }
            }
        }
    }

    assert!(!raus.is_empty(), "keine Quelldatei gefunden — Pfad falsch?");
    raus.sort();
    raus
}

fn zeile(inhalt: &str, stelle: usize) -> usize {
    inhalt[..stelle].matches('\n').count() + 1
}

// --- Zerlegen ---------------------------------------------------------------

/// Das Ende eines Zeichenliterals wie `'.'` oder `'\n'`.
///
/// Gibt `None` für eine Lebensdauer (`'a`) zurück — die hat kein schließendes
/// Hochkomma und darf die Klammerzählung nicht durcheinanderbringen.
fn zeichenliteral_ende(inhalt: &str, hochkomma: usize) -> Option<usize> {
    let rest = inhalt.get(hochkomma + 1..)?;
    let mut zeichen = rest.chars();
    let erstes = zeichen.next()?;
    if erstes == '\\' {
        rest.char_indices()
            .take(4)
            .find(|(_, c)| *c == '\'')
            .map(|(versatz, _)| hochkomma + 1 + versatz + 1)
    } else if zeichen.next() == Some('\'') {
        Some(hochkomma + 1 + erstes.len_utf8() + 1)
    } else {
        None
    }
}

/// Zerlegt die Argumente eines Aufrufs, beginnend bei seiner öffnenden Klammer.
///
/// Zeichenketten, verschachtelte Klammern, Zeichenliterale und Zeilenkommentare
/// werden übersprungen. Ohne das zählte das Komma in `format!("{a}, {b}")` als
/// Argumentgrenze — und ein Grund mit Aufzählung wäre plötzlich zwei.
///
/// Ein nachgestelltes Komma, wie `rustfmt` es bei mehrzeiligen Aufrufen setzt,
/// erzeugt kein leeres Argument.
fn argumente(inhalt: &str, klammer_auf: usize) -> Vec<String> {
    let mut tiefe = 0usize;
    let mut in_text = false;
    let mut flucht = false;
    let mut start = klammer_auf + 1;
    let mut raus: Vec<String> = Vec::new();
    let mut ueberspringen_bis = 0usize;

    for (versatz, zeichen) in inhalt[klammer_auf..].char_indices() {
        let i = klammer_auf + versatz;
        if i < ueberspringen_bis {
            continue;
        }
        if in_text {
            if flucht {
                flucht = false;
            } else if zeichen == '\\' {
                flucht = true;
            } else if zeichen == '"' {
                in_text = false;
            }
            continue;
        }
        match zeichen {
            '"' => in_text = true,
            '\'' => {
                if let Some(ende) = zeichenliteral_ende(inhalt, i) {
                    ueberspringen_bis = ende;
                }
            }
            '/' if inhalt[i..].starts_with("//") => {
                ueberspringen_bis = inhalt[i..].find('\n').map_or(inhalt.len(), |o| i + o);
            }
            '(' | '[' | '{' => tiefe += 1,
            ')' | ']' | '}' => {
                tiefe = tiefe.saturating_sub(1);
                if tiefe == 0 {
                    raus.push(inhalt[start..i].trim().to_owned());
                    break;
                }
            }
            ',' if tiefe == 1 => {
                raus.push(inhalt[start..i].trim().to_owned());
                start = i + 1;
            }
            _ => {}
        }
    }

    raus.retain(|arg| !arg.is_empty());
    raus
}

/// Die öffnende Klammer der Parameterliste, hinter einer etwaigen
/// Typparameterliste.
fn parameterklammer(inhalt: &str, nach_dem_namen: usize) -> Option<usize> {
    let bytes = inhalt.as_bytes();
    let mut i = nach_dem_namen;
    while bytes.get(i).is_some_and(|b| b.is_ascii_whitespace()) {
        i += 1;
    }
    if bytes.get(i) == Some(&b'<') {
        let mut tiefe = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'-' && bytes.get(i + 1) == Some(&b'>') {
                i += 2;
                continue;
            }
            match bytes[i] {
                b'<' => tiefe += 1,
                b'>' => {
                    tiefe = tiefe.saturating_sub(1);
                    if tiefe == 0 {
                        i += 1;
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        while bytes.get(i).is_some_and(|b| b.is_ascii_whitespace()) {
            i += 1;
        }
    }
    (bytes.get(i) == Some(&b'(')).then_some(i)
}

/// Eine Funktionsdefinition, so weit dieser Wächter sie braucht.
#[derive(Debug, Clone)]
struct Funktion {
    name: String,
    parameter: Vec<String>,
    /// Über die Datei hinaus sichtbar — dann können Aufrufer überall stehen.
    oeffentlich: bool,
    beginn: usize,
}

fn funktionen(inhalt: &str) -> Vec<Funktion> {
    let mut raus = Vec::new();
    let mut suche = 0usize;

    while let Some(rel) = inhalt[suche..].find("fn ") {
        let pos = suche + rel;
        suche = pos + 3;

        // Wortgrenze davor: in `transfn ` steckt kein Schlüsselwort.
        if inhalt[..pos]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            continue;
        }

        let nach_fn = pos + 3;
        let name: String = inhalt[nach_fn..]
            .trim_start()
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() {
            continue;
        }
        let hinter_dem_namen =
            inhalt[nach_fn..].len() - inhalt[nach_fn..].trim_start().len() + nach_fn + name.len();
        let Some(klammer) = parameterklammer(inhalt, hinter_dem_namen) else {
            continue;
        };

        let parameter = argumente(inhalt, klammer)
            .iter()
            .map(|arg| {
                arg.split(':')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .trim_start_matches("mut ")
                    .trim()
                    .to_owned()
            })
            .collect();

        let zeilenanfang = inhalt[..pos].rfind('\n').map_or(0, |o| o + 1);
        let oeffentlich = inhalt[zeilenanfang..pos].contains("pub");

        raus.push(Funktion {
            name,
            parameter,
            oeffentlich,
            beginn: pos,
        });
    }

    raus
}

fn umgebende(alle: &[Funktion], stelle: usize) -> Option<&Funktion> {
    let hinter = alle.partition_point(|f| f.beginn < stelle);
    hinter.checked_sub(1).and_then(|i| alle.get(i))
}

/// Ein Argument, das nichts tut als einen Parameter weiterzureichen.
fn durchgereichter_parameter(argument: &str, parameter: &[String]) -> Option<usize> {
    let nackt = argument
        .trim()
        .trim_end_matches("()")
        .trim_end_matches(".to_owned")
        .trim_end_matches(".to_string")
        .trim_end_matches(".clone")
        .trim_end_matches(".into")
        .trim();
    if nackt.is_empty() || !nackt.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    parameter.iter().position(|p| p == nackt)
}

// --- Was gefunden wird ------------------------------------------------------

/// Eine Stelle, an der ein Grund an einen Fehler kommt.
#[derive(Debug, Clone)]
struct Grundstelle {
    pfad: String,
    zeile: usize,
    deutsch: String,
    /// `None` heißt: dieser Grund hat keine englische Fassung.
    englisch: Option<String>,
    /// Über welche Sammelstelle, falls der Grund nicht unmittelbar dort steht.
    ueber: Option<String>,
    /// Was an dieser Stelle sonst noch zu sagen ist.
    hinweis: Option<&'static str>,
}

impl Grundstelle {
    fn ort(&self) -> String {
        let mut raus = format!("{}:{}", self.pfad, self.zeile);
        if let Some(sammelstelle) = &self.ueber {
            raus.push_str(&format!(" (über {sammelstelle})"));
        }
        if let Some(hinweis) = self.hinweis {
            raus.push_str(&format!(" — {hinweis}"));
        }
        raus
    }
}

/// Eine Seite durchgereicht, die andere fest hingeschrieben.
///
/// `fn fehlschlag(fehler: &…, grund: &str)` mit einem festen englischen Satz im
/// Rumpf sieht zweisprachig aus und ist es nicht: jeder Aufrufer gibt einen
/// eigenen deutschen Satz hinein und bekommt denselben englischen zurück.
const HALBER_DURCHGRIFF: &str = "eine Sprache kommt aus einem Parameter, die andere steht fest — \
     die Aufrufer haben damit keine eigene englische Fassung";

/// Eine Funktion, die einen durchgereichten Grund an einen Fehler hängt.
#[derive(Debug, Clone)]
struct Sammelstelle {
    pfad: String,
    funktion: Funktion,
    /// Der Parameter mit dem deutschen Text.
    deutsch: usize,
    /// Der Parameter mit dem englischen — `None` bei einer einsprachigen.
    englisch: Option<usize>,
}

/// Ein Aufruf einer Sammelstelle.
struct Aufruf<'a> {
    pfad: &'a str,
    zeile: usize,
    argumente: Vec<String>,
    /// Die Funktion, in der der Aufruf steht — für die Frage, ob auch hier nur
    /// ein Parameter weitergereicht wird.
    umgebung: Option<Funktion>,
}

/// Alle Aufrufe einer Sammelstelle.
///
/// Private Funktionen werden nur in ihrer eigenen Datei gesucht: `failure`
/// heißt in vier Diensten so, und dateiübergreifend zu suchen würde jedem
/// dieser vier die Aufrufer der anderen drei anhängen.
fn aufrufe<'a>(
    sammelstelle: &Sammelstelle,
    quellen: &'a [(String, String)],
    funktionen_je_datei: &std::collections::HashMap<String, Vec<Funktion>>,
) -> Vec<Aufruf<'a>> {
    let name = &sammelstelle.funktion.name;
    let mut raus = Vec::new();

    for (pfad, inhalt) in quellen {
        if !sammelstelle.funktion.oeffentlich && pfad != &sammelstelle.pfad {
            continue;
        }
        let leer: Vec<Funktion> = Vec::new();
        let fns = funktionen_je_datei.get(pfad).unwrap_or(&leer);
        let mut suche = 0usize;
        while let Some(rel) = inhalt[suche..].find(name.as_str()) {
            let pos = suche + rel;
            suche = pos + name.len();

            let davor = inhalt[..pos].chars().next_back();
            if davor.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                continue;
            }
            if !inhalt[suche..].starts_with('(') {
                continue;
            }
            // Die Definition selbst ist kein Aufruf.
            if inhalt[..pos].trim_end().ends_with("fn") {
                continue;
            }
            // Und ein Kommentar, der die Funktion erwähnt, erst recht nicht.
            let zeilenanfang = inhalt[..pos].rfind('\n').map_or(0, |o| o + 1);
            if inhalt[zeilenanfang..pos].contains("//") {
                continue;
            }
            raus.push(Aufruf {
                pfad: pfad.as_str(),
                zeile: zeile(inhalt, pos),
                argumente: argumente(inhalt, suche),
                umgebung: umgebende(fns, pos).cloned(),
            });
        }
    }

    raus
}

/// Jeder Grund im Quelltext, mit oder ohne englische Fassung.
fn alle_gruende(quellen: &[(String, String)]) -> Vec<Grundstelle> {
    let mut gefunden: Vec<Grundstelle> = Vec::new();
    let mut offen: Vec<Sammelstelle> = Vec::new();
    let mut bekannt: std::collections::HashSet<(String, usize)> = std::collections::HashSet::new();
    let funktionen_je_datei: std::collections::HashMap<String, Vec<Funktion>> = quellen
        .iter()
        .map(|(pfad, inhalt)| (pfad.clone(), funktionen(inhalt)))
        .collect();

    for (pfad, inhalt) in quellen {
        let fns = &funktionen_je_datei[pfad];
        let mut suche = 0usize;

        while let Some(rel) = inhalt[suche..].find(".with_reason") {
            let pos = suche + rel;
            suche = pos + ".with_reason".len();

            let rest = &inhalt[suche..];
            let (zweisprachig, klammer) = if rest.starts_with("_en(") {
                (true, suche + "_en".len())
            } else if rest.starts_with('(') {
                (false, suche)
            } else {
                continue;
            };

            let args = argumente(inhalt, klammer);
            assert_eq!(
                args.len(),
                usize::from(zweisprachig) + 1,
                "{}:{}: with_reason mit {} Argumenten — der Wächter versteht die Stelle nicht",
                pfad,
                zeile(inhalt, pos),
                args.len()
            );

            let umgebung = umgebende(fns, pos);
            let parameter = umgebung.map(|f| f.parameter.as_slice()).unwrap_or(&[]);
            let deutsch = durchgereichter_parameter(&args[0], parameter);
            let englisch = args
                .get(1)
                .and_then(|arg| durchgereichter_parameter(arg, parameter));

            let halb = zweisprachig && deutsch.is_some() != englisch.is_some();
            match (umgebung, deutsch, zweisprachig == englisch.is_some()) {
                (Some(funktion), Some(de), true) => offen.push(Sammelstelle {
                    pfad: pfad.clone(),
                    funktion: funktion.clone(),
                    deutsch: de,
                    englisch,
                }),
                _ => gefunden.push(Grundstelle {
                    pfad: pfad.clone(),
                    zeile: zeile(inhalt, pos),
                    deutsch: args[0].clone(),
                    englisch: if halb { None } else { args.get(1).cloned() },
                    ueber: None,
                    hinweis: halb.then_some(HALBER_DURCHGRIFF),
                }),
            }
        }
    }

    // Von jeder Sammelstelle zu ihren Aufrufern — und, wo ein Aufrufer selbst
    // nur weiterreicht, von dort aus weiter. `name_conflict_or` ist so ein
    // Zwischenstück: es steht zwischen `database_failure` und den beiden
    // Stellen, an denen der Satz wirklich geschrieben steht.
    while let Some(sammelstelle) = offen.pop() {
        if !bekannt.insert((sammelstelle.pfad.clone(), sammelstelle.funktion.beginn)) {
            continue;
        }
        let name = sammelstelle.funktion.name.clone();
        let erwartet = sammelstelle.funktion.parameter.len();

        for aufruf in aufrufe(&sammelstelle, quellen, &funktionen_je_datei) {
            assert_eq!(
                aufruf.argumente.len(),
                erwartet,
                "{}:{}: Aufruf von {name} mit {} statt {erwartet} Argumenten — \
                 der Wächter hat die Signatur falsch gelesen und darf nicht raten",
                aufruf.pfad,
                aufruf.zeile,
                aufruf.argumente.len()
            );

            let deutsch = aufruf.argumente[sammelstelle.deutsch].clone();
            let englisch = sammelstelle.englisch.map(|i| aufruf.argumente[i].clone());
            let parameter = aufruf
                .umgebung
                .as_ref()
                .map(|f| f.parameter.as_slice())
                .unwrap_or(&[]);
            let weiter_deutsch = durchgereichter_parameter(&deutsch, parameter);
            let weiter_englisch = englisch
                .as_deref()
                .and_then(|arg| durchgereichter_parameter(arg, parameter));

            let halb = sammelstelle.englisch.is_some()
                && weiter_deutsch.is_some() != weiter_englisch.is_some();
            match (
                aufruf.umgebung.as_ref(),
                weiter_deutsch,
                sammelstelle.englisch.is_some() == weiter_englisch.is_some(),
            ) {
                (Some(funktion), Some(de), true) => offen.push(Sammelstelle {
                    pfad: aufruf.pfad.to_owned(),
                    funktion: funktion.clone(),
                    deutsch: de,
                    englisch: weiter_englisch,
                }),
                _ => gefunden.push(Grundstelle {
                    pfad: aufruf.pfad.to_owned(),
                    zeile: aufruf.zeile,
                    deutsch,
                    englisch: if halb { None } else { englisch },
                    ueber: Some(format!("{name} in {}", sammelstelle.pfad)),
                    hinweis: halb.then_some(HALBER_DURCHGRIFF),
                }),
            }
        }
    }

    gefunden.sort_by(|a, b| (&a.pfad, a.zeile).cmp(&(&b.pfad, b.zeile)));
    gefunden
}

// --- Die Zusagen ------------------------------------------------------------

#[test]
fn kein_grund_ohne_englische_fassung() {
    let quellen = quellen();
    let ohne: Vec<String> = alle_gruende(&quellen)
        .iter()
        .filter(|grund| grund.englisch.is_none())
        .map(Grundstelle::ort)
        .collect();

    assert!(
        ohne.is_empty(),
        "{} Fehlergründe ohne englische Fassung. Auf Englisch zeigt die \
         Fehlerkarte dort gar keine Ursache — der Nutzer \
         erfährt nicht, warum etwas schiefging (Z-5).\n{}",
        ohne.len(),
        ohne.join("\n")
    );
}

#[test]
fn die_englische_fassung_ist_nicht_die_deutsche() {
    // Vorbild ist `fehlertexte.rs`: ein durchgereichter deutscher Text sähe wie
    // eine Übersetzung aus und wäre keine. Das ist die Zusage, die der Compiler
    // nicht halten kann — zwei Parameter zu verlangen zwingt niemanden, in den
    // zweiten auch Englisch zu schreiben.
    let quellen = quellen();
    let mut beanstandet: Vec<String> = Vec::new();

    for grund in alle_gruende(&quellen) {
        let Some(englisch) = &grund.englisch else {
            continue;
        };
        if englisch == &grund.deutsch {
            beanstandet.push(format!("{} — beide Sprachen gleich", grund.ort()));
        } else if let Some(zeichen) = englisch.chars().find(|c| DEUTSCHE_ZEICHEN.contains(c)) {
            beanstandet.push(format!(
                "{} — die englische Fassung enthält „{zeichen}“",
                grund.ort()
            ));
        } else if let Some(wort) = woerter(englisch)
            .into_iter()
            .find(|wort| DEUTSCHE_WOERTER.contains(&wort.as_str()))
        {
            // Ein deutscher Satz, der zufällig ohne Umlaut auskommt. Bis #151
            // ging er als Übersetzung durch.
            beanstandet.push(format!(
                "{} — die englische Fassung enthält das deutsche Wort „{wort}“: „{englisch}“",
                grund.ort()
            ));
        } else {
            let deutsch = grund.deutsch.chars().count() as f64;
            let englisch_laenge = englisch.chars().count() as f64;
            if englisch_laenge < deutsch * MINDESTANTEIL {
                // Keine Übersetzung, sondern ein Platzhalter. `"x"` neben einem
                // ganzen Satz erfüllte bis #151 jede Zusage dieses Wächters.
                beanstandet.push(format!(
                    "{} — die englische Fassung ist {:.0} % so lang wie die deutsche \
                     (mindestens {:.0} % erwartet): „{englisch}“ für „{}“",
                    grund.ort(),
                    englisch_laenge / deutsch * 100.0,
                    MINDESTANTEIL * 100.0,
                    grund.deutsch
                ));
            }
        }
    }

    assert!(
        beanstandet.is_empty(),
        "{} Gründe mit einer englischen Fassung, die keine ist:\n{}",
        beanstandet.len(),
        beanstandet.join("\n")
    );
}

#[test]
fn der_waechter_sieht_ueberhaupt_etwas() {
    // Ein Wächter, der nichts findet, ist grün und nutzlos. Ein Tippfehler im
    // gesuchten Muster oder ein verschobener Pfad soll hier auffallen und nicht
    // in einem stillen Freibrief für alle anderen Prüfungen enden.
    let quellen = quellen();
    let gruende = alle_gruende(&quellen);

    assert!(
        gruende.len() >= 200,
        "nur {} Fehlergründe gefunden — der Wächter liest den Quelltext nicht mehr richtig",
        gruende.len()
    );
}
