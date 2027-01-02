//! `kompass` - Werkzeug hinter dem Aufsichtskompass.
//!
//! Die App selbst ist eine statische Seite; alles, was abgerufen, verglichen und
//! indexiert werden muss, macht dieses Programm und legt das Ergebnis als JSON
//! unter `daten/` ab. Damit braucht ein neues oder geaendertes Regelwerk keinen
//! Code-Patch, sondern nur einen Eintrag in `daten/quellen.json` und einen Lauf.
//!
//! Befehle:
//!   kompass abruf [--rw dora] [--erzwingen]   Quellen abrufen, Aenderungen uebernehmen
//!   kompass abruf-bericht [--kurz]            letzten Lauf aus dem Protokoll zeigen
//!   kompass index                             Suchindizes neu bauen
//!   kompass pruefen                           Datenbestand auf Konsistenz pruefen

mod abruflauf;
mod bafin;
mod cellar;
mod gii;
mod messung;
mod oscal;
mod modell;
mod netz;
mod screening;
mod suche;
mod verweise;
mod zusammenfassung;

use abruflauf::{Ausgang, Laufbuch, Status};
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Timelike, Utc};
use modell::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn main() {
    if let Err(e) = lauf() {
        eprintln!("FEHLER: {e:#}");
        std::process::exit(1);
    }
}

fn lauf() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let befehl = args.first().map(|s| s.as_str()).unwrap_or("hilfe");
    let wert = |name: &str| -> Option<String> {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let schalter = |name: &str| args.iter().any(|a| a == name);
    let daten = daten_ordner(wert("--daten"))?;

    match befehl {
        "abruf" => {
            let nur = wert("--rw");
            let schalter = schalter_lesen(schalter, nur.as_deref())?;
            if args.iter().any(|a| a == "--wenn-faellig") && !laufbuch_laden(&daten)?.faellig(Utc::now()) {
                println!(
                    "Nicht faellig: In dieser Kalenderwoche steht schon ein vollstaendiger Lauf ohne \
                     Fehler im Protokoll. Es wurde nichts abgerufen."
                );
                return Ok(());
            }
            abruf(
                &daten,
                nur.as_deref(),
                schalter,
                wert("--ausloeser").as_deref().unwrap_or("von Hand"),
            )
        }
        "abruf-bericht" => {
            let buch = laufbuch_laden(&daten)?;
            let lauf = buch.laeufe.first().context("noch kein Abruf protokolliert")?;
            if schalter("--kurz") {
                println!("{}", lauf.kurz());
            } else {
                println!("{}", lauf.bericht());
            }
            Ok(())
        }
        "abruf-verwerfen" => {
            let mut buch = laufbuch_laden(&daten)?;
            let grund = wert("--grund").context("--grund <text> fehlt")?;
            if !buch.verwerfen(&grund) {
                bail!("noch kein Abruf protokolliert");
            }
            schreib_json(&daten.join(LAUFBUCH), &buch, true)
        }
        "index" => {
            ableiten(&daten)?;
            Ok(())
        }
        "screening" => screening(
            &daten,
            wert("--nur-um").as_deref(),
            wert("--ausloeser").as_deref().unwrap_or("von Hand"),
        ),
        "lernstand" => lernstand(&daten, schalter("--bestaetigen")),
        "zusammenfassungen" => {
            let nur = wert("--rw");
            let schalter = schalter_lesen(schalter, nur.as_deref())?;
            zusammenfassungen(&daten, nur.as_deref(), schalter.trotz_bremse)
        }
        "verweise" => {
            let n = verweise_bauen(&daten)?;
            println!("{n} belegte Verweise gefunden.");
            Ok(())
        }
        "messen" => messung::befehl(&daten, wert("--rw").as_deref(), wert("--celex").as_deref(), wert("--quellen").as_deref()),
        "pruefen" => pruefen(&daten),
        _ => {
            println!(
                "kompass <befehl>\n\
                 \n\
                   abruf [--rw <id>] [--erzwingen]  Quellen abrufen, neue Fassungen uebernehmen\n\
                     --wenn-faellig                 nur, wenn diese Woche noch kein Lauf ohne Fehler steht\n\
                     --trotz-bremse                 auffaellige Fassung nach Durchsicht doch uebernehmen (mit --rw)\n\
                   abruf-bericht [--kurz]           letzten Abruf aus dem Protokoll zeigen\n\
                   abruf-verwerfen --grund <text>   letzten Abruf im Protokoll als verworfen fuehren\n\
                   index                            Suchindizes und Verweise neu bauen\n\
                   verweise                         nur die Verweise aus den Texten sammeln\n\
                   screening [--nur-um 06:30]       Feeds, Seitenueberwachung und neue Rechtsakte\n\
                   lernstand [--bestaetigen]        Lerninhalte gegen den Bestand pruefen\n\
                   zusammenfassungen [--rw <id>]    eigene Zusammenfassungen uebernehmen\n\
                   messen [--rw <id>]               EU-Texte gegen die Quelle messen (aendert nichts)\n\
                   pruefen                          Datenbestand auf Konsistenz pruefen\n\
                 \n\
                 Gemeinsame Schalter: --daten <pfad> (Standard: ../daten bzw. daten)"
            );
            Ok(())
        }
    }
}

fn daten_ordner(angabe: Option<String>) -> Result<PathBuf> {
    if let Some(p) = angabe {
        return Ok(PathBuf::from(p));
    }
    for k in ["daten", "../daten"] {
        let p = PathBuf::from(k);
        if p.is_dir() {
            return Ok(p);
        }
    }
    bail!("Datenordner nicht gefunden - mit --daten <pfad> angeben")
}

/// Die Leine fuer alle Abrufe - Hostliste aus `quellen.json`. Fehlt sie, bricht
/// der Lauf ab: ohne Liste wuerde das Werkzeug beliebige Adressen abrufen.
fn leine_laden(daten: &Path) -> Result<netz::Leine> {
    let quellen: serde_json::Value = lies_json(&daten.join("quellen.json"))?;
    netz::Leine::aus_quellen(&quellen)
}

// ----------------------------------------------------------------------- Abruf

/// Protokoll der Abruflaeufe - Aufbau in `abruflauf.rs`, Erklaerung in `BETRIEB.md`.
const LAUFBUCH: &str = "abruf-laeufe.json";

fn laufbuch_laden(daten: &Path) -> Result<Laufbuch> {
    let pfad = daten.join(LAUFBUCH);
    if pfad.exists() { lies_json(&pfad) } else { Ok(Laufbuch::default()) }
}

/// Schalter, die bis in die Uebernahme durchgereicht werden.
#[derive(Debug, Clone, Copy, Default)]
struct Schalter {
    /// Vorhandene Fassung mit dem aktuellen Parser neu schreiben.
    erzwingen: bool,
    /// Auffaellige Fassung nach Durchsicht trotzdem uebernehmen.
    trotz_bremse: bool,
}

/// `--trotz-bremse` gilt nur fuer ein benanntes Regelwerk: Wer es loest, hat genau eine
/// Fassung durchgesehen und soll nicht nebenbei alle anderen mit durchwinken.
fn schalter_lesen(schalter: impl Fn(&str) -> bool, nur: Option<&str>) -> Result<Schalter> {
    let s = Schalter {
        erzwingen: schalter("--erzwingen"),
        trotz_bremse: schalter("--trotz-bremse"),
    };
    if s.trotz_bremse && nur.is_none() {
        bail!("--trotz-bremse braucht --rw <id>: uebernommen wird nur, was durchgesehen ist");
    }
    Ok(s)
}

/// Ruft alle aktiven Konnektoren ab. Faellt einer aus, laufen die uebrigen weiter; der
/// Ausfall steht im Protokoll, und der Lauf endet am Schluss mit Fehler.
fn abruf(daten: &Path, nur: Option<&str>, schalter: Schalter, ausloeser: &str) -> Result<()> {
    let liste: Quellenliste = lies_json(&daten.join("quellen.json"))?;
    let leine = leine_laden(daten)?;
    // Vorab laden: ein unlesbares Protokoll soll auffallen, bevor etwas uebernommen ist.
    let mut buch = laufbuch_laden(daten)?;
    let start = jetzt();
    let mut ergebnis: Vec<Ausgang> = Vec::new();
    for k in &liste.konnektoren {
        if k.aktiv == Some(false) {
            continue;
        }
        if let Some(n) = nur
            && k.regelwerk != n {
                continue;
            }
        ergebnis.push(abgesichert(&k.regelwerk, || match k.typ.as_str() {
            "cellar" => abruf_cellar(daten, &leine, k, schalter),
            "gii" => abruf_gii(daten, &leine, k, schalter),
            "bafin" => abruf_bafin(daten, &leine, k, schalter),
            "oscal" => abruf_oscal(daten, &leine, k, schalter),
            sonst => bail!("Konnektortyp '{sonst}' ist aktiv, aber nicht umgesetzt"),
        }));
    }
    // Gruen ohne Arbeit gibt es nicht: ein Tippfehler in --rw soll auffallen.
    if ergebnis.is_empty() {
        bail!("kein passender aktiver Konnektor in quellen.json - nichts abgerufen");
    }

    let lauf = abruflauf::Lauf::neu(start, jetzt(), ausloeser, nur.unwrap_or("alle"), ergebnis);
    let (kurz, auffaellig) = (lauf.kurz(), lauf.fehler + lauf.zu_pruefen);
    buch.eintragen(lauf);
    schreib_json(&daten.join(LAUFBUCH), &buch, true)?;
    println!("Abruf {kurz}");
    if auffaellig > 0 {
        bail!("{auffaellig} Regelwerke brauchen Aufmerksamkeit - Einzelheiten oben und in {LAUFBUCH}");
    }
    Ok(())
}

/// Fuehrt einen Abruf so aus, dass weder ein Fehler noch ein Absturz im Parser die
/// uebrigen Regelwerke mitreisst.
fn abgesichert(rw: &str, arbeit: impl FnOnce() -> Result<Ausgang>) -> Ausgang {
    let grund = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(arbeit)) {
        Ok(Ok(a)) => {
            if let (Status::ZuPruefen, Some(g)) = (a.status, &a.grund) {
                eprintln!("[{rw}] ZU PRUEFEN, nicht uebernommen: {g}");
            }
            return a;
        }
        Ok(Err(e)) => format!("{e:#}"),
        Err(_) => "Absturz beim Auswerten der Quelle (Einzelheiten im Ablaufprotokoll)".to_string(),
    };
    eprintln!("[{rw}] FEHLER: {grund}");
    Ausgang::mit_grund(rw, Status::Fehler, grund)
}

/// Register eines Regelwerks laden und den ETag des letzten Laufs bestimmen.
fn register_laden(
    daten: &Path,
    rw: &str,
    erzwingen: bool,
) -> Result<(PathBuf, Fassungsregister, Option<Fassung>, Option<String>)> {
    let pfad = daten.join("rw").join(rw).join("fassungen.json");
    let register: Fassungsregister = if pfad.exists() {
        lies_json(&pfad)?
    } else {
        Fassungsregister { regelwerk: rw.to_string(), fassungen: Vec::new() }
    };
    let letzte = register.fassungen.last().cloned();
    let etag = if erzwingen { None } else { letzte.as_ref().and_then(|f| f.etag.clone()) };
    Ok((pfad, register, letzte, etag))
}

fn abruf_cellar(daten: &Path, leine: &netz::Leine, k: &Konnektor, schalter: Schalter) -> Result<Ausgang> {
    let rw = &k.regelwerk;
    let celex = k
        .celex
        .as_deref()
        .with_context(|| format!("[{rw}] Konnektor 'cellar' ohne celex"))?;
    let sprachen: Vec<String> = if k.sprachen.is_empty() {
        vec!["deu".into()]
    } else {
        k.sprachen.clone()
    };
    let leit = sprachen[0].clone();
    let (_, _, letzte, etag) = register_laden(daten, rw, schalter.erzwingen)?;
    let heute = Utc::now().with_timezone(&chrono_tz::Europe::Berlin).date_naive();
    let (konsolidiert, kuenftig) = cellar::geltende(&k.konsolidiert, heute);
    let quelle_celex = konsolidiert.unwrap_or(celex);
    // Der ETag gehoert zu einer bestimmten Quelle - bei einem Wechsel zaehlt er nicht.
    let etag = etag.filter(|_| letzte.is_some_and(|f| f.quelle.celex.as_deref() == Some(quelle_celex)));

    println!("[{rw}] CELEX {quelle_celex}, Sprachen {sprachen:?} - Abruf laeuft ...");
    let Some(haupt) = cellar::lade(leine, rw, celex, konsolidiert, &leit, etag.as_deref())? else {
        println!("[{rw}] unveraendert (ETag der Quelle stimmt) - nichts zu tun.");
        return Ok(Ausgang::neu(rw, Status::Unveraendert));
    };

    let mut anteil = haupt.anteil;
    let geparst = haupt.geparst;
    let mut knoten = geparst.knoten;
    let mut sprachtexte = vec![(kurz(&leit), texte_aus(&geparst.texte))];

    // Weitere Sprachfassungen: gleiche Kennungen, nur andere Texte und Titel.
    for s in sprachen.iter().skip(1) {
        match cellar::lade(leine, rw, celex, konsolidiert, s, None)? {
            Some(a) => {
                anteil = anteil.min(a.anteil);
                let g = a.geparst;
                let ks = kurz(s);
                titel_uebernehmen(&mut knoten, &titelkarte(&g.knoten), &ks);
                let t = texte_aus(&g.texte);
                println!("[{rw}] Sprachfassung {s}: {} Fundstellen.", t.len());
                sprachtexte.push((ks, t));
            }
            None => println!("[{rw}] Sprachfassung {s} nicht geliefert - uebersprungen."),
        }
    }

    uebernehmen(
        daten,
        Uebernahme {
            rw: rw.clone(),
            textanteil: Some(anteil),
            quelle: Quelle {
                name: "EUR-Lex / CELLAR (Amt für Veröffentlichungen der EU)".into(),
                url: format!("{}/{quelle_celex}", cellar::BASIS),
                celex: Some(quelle_celex.to_string()),
                hinweis: [
                    konsolidiert.map(|c| cellar::konsolidierungshinweis(c, kuenftig)),
                    k.hinweis.clone(),
                    Some("Rechtsverbindlich ist nur die amtlich veröffentlichte Fassung.".into()),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<String>>()
                .join(" "),
            },
            etag: haupt.etag,
            stand: haupt.stand,
            knoten,
            sprachtexte,
        },
        schalter,
    )
}

/// Veroeffentlichungen der BaFin (Phase 2c). Der Volltext ist hier zulaessig -
/// die Begruendung und der Quellenhinweis stehen in `bafin.rs`.
fn abruf_bafin(daten: &Path, leine: &netz::Leine, k: &Konnektor, schalter: Schalter) -> Result<Ausgang> {
    let rw = &k.regelwerk;
    let url = k
        .url
        .as_deref()
        .with_context(|| format!("[{rw}] Konnektor 'bafin' ohne url"))?;
    let bauart = k.bauart.as_deref().unwrap_or("rundschreiben");
    let (_, _, _, etag) = register_laden(daten, rw, schalter.erzwingen)?;

    println!("[{rw}] bafin.de ({bauart}) - Abruf laeuft ...");
    let Some(haupt) = bafin::hole(leine, url, etag.as_deref())? else {
        println!("[{rw}] unveraendert (ETag der Quelle stimmt) - nichts zu tun.");
        return Ok(Ausgang::neu(rw, Status::Unveraendert));
    };
    let geparst = bafin::parse(&haupt.html, bauart)?;
    println!(
        "[{rw}] {} Fundstellen geparst, Stand der Seite: {}.",
        geparst.texte.len(),
        geparst.stand.as_deref().unwrap_or("unbekannt")
    );

    uebernehmen(
        daten,
        Uebernahme {
            rw: rw.clone(),
            textanteil: None,
            quelle: Quelle {
                name: geparst
                    .titel
                    .clone()
                    .unwrap_or_else(|| format!("BaFin ({bauart})")),
                url: url.to_string(),
                celex: None,
                hinweis: bafin::HINWEIS.to_string(),
            },
            etag: haupt.etag,
            // Der Stand der Seite geht vor: die Kopfzeile `Last-Modified` aendert
            // sich schon bei einer technischen Neuausspielung.
            stand: geparst.stand.clone().or(haupt.stand),
            knoten: geparst.knoten,
            sprachtexte: vec![("de".to_string(), texte_aus(&geparst.texte))],
        },
        schalter,
    )
}

/// OSCAL-Kataloge (NIST SP 800-53). Gemeinfrei, Volltext zulaessig - siehe `oscal.rs`.
fn abruf_oscal(daten: &Path, leine: &netz::Leine, k: &Konnektor, schalter: Schalter) -> Result<Ausgang> {
    let rw = &k.regelwerk;
    let url = k
        .url
        .as_deref()
        .with_context(|| format!("[{rw}] Konnektor 'oscal' ohne url"))?;
    let (_, _, _, etag) = register_laden(daten, rw, schalter.erzwingen)?;

    println!("[{rw}] OSCAL-Katalog - Abruf laeuft ...");
    let Some(haupt) = oscal::hole(leine, url, etag.as_deref())? else {
        println!("[{rw}] unveraendert (ETag der Quelle stimmt) - nichts zu tun.");
        return Ok(Ausgang::neu(rw, Status::Unveraendert));
    };
    let geparst = oscal::parse(&haupt.json)?;
    println!(
        "[{rw}] {} Controls mit Text geparst, Katalogversion {}.",
        geparst.texte.len(),
        geparst.version.as_deref().unwrap_or("unbekannt")
    );

    uebernehmen(
        daten,
        Uebernahme {
            rw: rw.clone(),
            textanteil: None,
            quelle: Quelle {
                // Der Titel der Quelle nennt auch SP 800-53A, dessen Bewertungsteile hier fehlen.
                name: format!(
                    "OSCAL-Katalog, Version {}",
                    geparst.version.as_deref().unwrap_or("unbekannt")
                ),
                url: url.to_string(),
                celex: None,
                hinweis: oscal::HINWEIS.to_string(),
            },
            etag: haupt.etag,
            // Der Stand im Katalog geht vor der Kopfzeile: GitHub liefert dort das Abrufdatum.
            stand: geparst.stand.clone().or(haupt.stand),
            knoten: geparst.knoten,
            sprachtexte: vec![("en".to_string(), texte_aus(&geparst.texte))],
        },
        schalter,
    )
}

fn abruf_gii(daten: &Path, leine: &netz::Leine, k: &Konnektor, schalter: Schalter) -> Result<Ausgang> {
    let rw = &k.regelwerk;
    let kennung = k
        .kennung
        .as_deref()
        .with_context(|| format!("[{rw}] Konnektor 'gii' ohne kennung"))?;
    let (_, _, _, etag) = register_laden(daten, rw, schalter.erzwingen)?;

    let auswahl = if k.paragraphen.is_empty() {
        String::from("ganzes Gesetz")
    } else {
        format!("nur §§ {}", k.paragraphen.join(", "))
    };
    println!("[{rw}] gesetze-im-internet.de/{kennung} ({auswahl}) - Abruf laeuft ...");
    let Some(haupt) = gii::hole(leine, kennung, etag.as_deref())? else {
        println!("[{rw}] unveraendert (ETag der Quelle stimmt) - nichts zu tun.");
        return Ok(Ausgang::neu(rw, Status::Unveraendert));
    };

    let geparst = gii::parse(&haupt.xml, &k.paragraphen)?;
    if !k.paragraphen.is_empty() {
        let fehlend: Vec<&String> = k
            .paragraphen
            .iter()
            .filter(|p| !geparst.texte.keys().any(|id| id == &format!("par_{p}") || id.starts_with(&format!("par_{p}."))))
            .collect();
        if !fehlend.is_empty() {
            println!("[{rw}] Achtung: diese Paragrafen kamen nicht vor: {fehlend:?}");
        }
    }

    let hinweis = if k.paragraphen.is_empty() {
        "Amtliches Werk (§ 5 UrhG). Rechtsverbindlich ist nur die amtlich veröffentlichte Fassung.".to_string()
    } else {
        format!(
            "Auszug: nur die IT-relevanten Vorschriften (§§ {}). Amtliches Werk (§ 5 UrhG). \
             Rechtsverbindlich ist nur die amtlich veröffentlichte Fassung.",
            k.paragraphen.join(", ")
        )
    };

    uebernehmen(
        daten,
        Uebernahme {
            rw: rw.clone(),
            textanteil: None,
            quelle: Quelle {
                name: format!(
                    "gesetze-im-internet.de ({})",
                    geparst.jurabk.clone().unwrap_or_else(|| kennung.to_string())
                ),
                url: format!("{}/{kennung}/", gii::BASIS),
                celex: None,
                hinweis,
            },
            etag: haupt.etag,
            stand: haupt.stand,
            knoten: geparst.knoten,
            sprachtexte: vec![("de".to_string(), texte_aus(&geparst.texte))],
        },
        schalter,
    )
}

/// Ergebnis eines Abrufs, bevor es in den Bestand wandert.
struct Uebernahme {
    rw: String,
    quelle: Quelle,
    etag: Option<String>,
    /// `Last-Modified` der Quelle, bei konsolidierten Fassungen der Stichtag.
    stand: Option<String>,
    /// Gemessener Anteil des Quelltextes, soweit der Konnektor ihn misst.
    textanteil: Option<f64>,
    knoten: Vec<Knoten>,
    /// Erste Sprache ist die Leitsprache; ihr Text entscheidet ueber neue Fassungen.
    sprachtexte: Vec<(String, Textdatei)>,
}

/// Vergleicht mit dem Bestand und legt bei Bedarf eine neue Fassung an.
/// Hier laufen CELLAR und gesetze-im-internet.de zusammen - die Versionslogik
/// ist fuer beide dieselbe und soll es bleiben.
///
/// Faellt die neue Fassung durch die Bremse, wird **nichts** geschrieben, auch kein ETag:
/// So holt der naechste Lauf die Quelle erneut, und der Befund verschwindet nicht von selbst.
fn uebernehmen(daten: &Path, u: Uebernahme, schalter: Schalter) -> Result<Ausgang> {
    let erzwingen = schalter.erzwingen;
    let rw = &u.rw;
    let (reg_pfad, mut register, letzte, _) = register_laden(daten, rw, erzwingen)?;
    let (leitsprache, texte) = u
        .sprachtexte
        .first()
        .context("Uebernahme ohne Text")?;

    if texte.len() < 3 {
        bail!(
            "[{rw}] nur {} Fundstellen geparst - Quellstruktur pruefen, Daten bleiben unberuehrt",
            texte.len()
        );
    }
    let gesamt = gesamthash(texte);

    // `--erzwingen` heisst: die vorhandene Fassung mit dem aktuellen Parser neu erzeugen.
    // Das ist der Weg, eine Parserkorrektur auf den Bestand anzuwenden, ohne eine Fassung
    // zu erfinden, die es bei der Quelle nie gab.
    // Nur fuer dieselbe Quelle: Mit dem Wechsel auf eine andere konsolidierte Fassung wuerde
    // sonst die alte Fassung mit dem Text der neuen ueberschrieben.
    let neuschreiben = erzwingen && letzte.as_ref().is_some_and(|l| l.quelle.celex == u.quelle.celex);

    if let Some(l) = &letzte {
        if l.hash == gesamt && !neuschreiben {
            println!("[{rw}] Text unveraendert (Fassung {}, {} Fundstellen).", l.id, texte.len());
            // Nur ein neuer ETag wird nachgefuehrt, er spart kuenftige Volltextabrufe. Die
            // Abrufzeit bleibt die der Fassung: wann zuletzt geprueft wurde, steht im
            // Laufprotokoll. Sonst schriebe jeder Lauf bei Quellen ohne ETag (BaFin)
            // eine Datei neu, in der sich nur die Uhrzeit geaendert hat.
            if l.etag != u.etag || l.textanteil != u.textanteil {
                let n = register.fassungen.len() - 1;
                register.fassungen[n].etag = u.etag.clone();
                register.fassungen[n].textanteil = u.textanteil;
                schreib_json(&reg_pfad, &register, true)?;
            }
            return Ok(Ausgang::neu(rw, Status::Unveraendert));
        }
        if !schalter.trotz_bremse
            && let Some(grund) = auffaelligkeit(daten, l, &u)?
        {
            return Ok(Ausgang::mit_grund(rw, Status::ZuPruefen, grund));
        }
        if neuschreiben && l.hash != gesamt {
            println!(
                "[{rw}] Achtung: der Text der Fassung {} weicht vom gespeicherten Hash ab. \
                 Mit --erzwingen wird er an Ort und Stelle ersetzt, keine neue Fassung angelegt.",
                l.id
            );
        }
    }

    let stand = if neuschreiben {
        letzte.as_ref().unwrap().stand.clone()
    } else {
        u.stand.clone().unwrap_or_else(jetzt)
    };
    let mut fassung_id = if neuschreiben {
        letzte.as_ref().unwrap().id.clone()
    } else {
        datum_aus(&stand)
    };
    while !neuschreiben && register.fassungen.iter().any(|f| f.id == fassung_id) {
        fassung_id.push('b');
    }
    let ordner = daten.join("rw").join(rw).join(&fassung_id);
    std::fs::create_dir_all(&ordner)?;

    let struktur = Struktur {
        regelwerk: rw.clone(),
        fassung: fassung_id.clone(),
        abgerufen: jetzt(),
        quelle: u.quelle.clone(),
        sprachen: u.sprachtexte.iter().map(|(s, _)| s.clone()).collect(),
        knoten: u.knoten,
    };
    schreib_json(&ordner.join("struktur.json"), &struktur, true)?;
    for (s, t) in &u.sprachtexte {
        schreib_json(&ordner.join(format!("text-{s}.json")), t, true)?;
    }

    if neuschreiben {
        // Nur die Dateien wurden erneuert - kein regulatorisches Ereignis.
        let n = register.fassungen.len() - 1;
        register.fassungen[n].etag = u.etag.clone();
        register.fassungen[n].abgerufen = jetzt();
        register.fassungen[n].hash = gesamt;
        register.fassungen[n].fundstellen = texte.len();
        register.fassungen[n].textanteil = u.textanteil;
        // Auch der Quellenhinweis: die App liest ihn aus dem Register. Ohne diese Zeile
        // blieb ein nachtraeglich geaenderter Hinweis (z. B. "Ursprungsfassung, nicht
        // konsolidiert") unsichtbar, obwohl struktur.json ihn laengst trug.
        register.fassungen[n].quelle = u.quelle.clone();
        schreib_json(&reg_pfad, &register, true)?;
        println!("[{rw}] Fassung {fassung_id} neu erzeugt: {} Fundstellen.", texte.len());
        ableiten(daten)?;
        return Ok(Ausgang { fassung: Some(fassung_id), ..Ausgang::neu(rw, Status::NeuErzeugt) });
    }

    // Aenderungsereignis gegen die Vorfassung.
    let mut ereignis = Aenderung {
        zeitpunkt: jetzt(),
        regelwerk: rw.clone(),
        fassung: fassung_id.clone(),
        vorherige: letzte.as_ref().map(|f| f.id.clone()),
        art: if letzte.is_some() { "neue Fassung".into() } else { "Erstaufnahme".into() },
        neu: Vec::new(),
        geaendert: Vec::new(),
        entfallen: Vec::new(),
        quelle: u.quelle.url.clone(),
        hinweis: letzte
            .as_ref()
            .filter(|l| !konsolidierte_quelle(&l.quelle) && konsolidierte_quelle(&u.quelle))
            .map(|_| UMSTELLUNG.to_string()),
    };
    if let Some(l) = &letzte {
        let alt_pfad = daten
            .join("rw")
            .join(rw)
            .join(&l.id)
            .join(format!("text-{leitsprache}.json"));
        if alt_pfad.exists() {
            let alt: Textdatei = lies_json(&alt_pfad)?;
            let alte: BTreeSet<&String> = alt.keys().collect();
            let neue: BTreeSet<&String> = texte.keys().collect();
            ereignis.neu = neue.difference(&alte).map(|s| s.to_string()).collect();
            ereignis.entfallen = alte.difference(&neue).map(|s| s.to_string()).collect();
            ereignis.geaendert = texte
                .iter()
                .filter(|(id, f)| alt.get(*id).is_some_and(|a| a.h != f.h))
                .map(|(id, _)| id.clone())
                .collect();
        }
        let n = register.fassungen.len() - 1;
        register.fassungen[n].gueltig_bis = Some(stand.clone());
    }

    register.fassungen.push(Fassung {
        id: fassung_id.clone(),
        stand,
        abgerufen: jetzt(),
        quelle: u.quelle,
        etag: u.etag,
        hash: gesamt,
        gueltig_bis: None,
        fundstellen: texte.len(),
        textanteil: u.textanteil,
    });
    schreib_json(&reg_pfad, &register, true)?;

    let log_pfad = daten.join("aenderungen.json");
    let mut log: Aenderungslog = if log_pfad.exists() {
        lies_json(&log_pfad)?
    } else {
        Aenderungslog::default()
    };
    println!(
        "[{rw}] Fassung {fassung_id} uebernommen: {} Fundstellen, {} neu, {} geaendert, {} entfallen.",
        texte.len(),
        ereignis.neu.len(),
        ereignis.geaendert.len(),
        ereignis.entfallen.len()
    );
    let ausgang = Ausgang {
        fassung: Some(fassung_id),
        neu: ereignis.neu.len(),
        geaendert: ereignis.geaendert.len(),
        entfallen: ereignis.entfallen.len(),
        ..Ausgang::neu(rw, Status::Geaendert)
    };
    log.ereignisse.push(ereignis);
    schreib_json(&log_pfad, &log, true)?;

    ableiten(daten)?;
    Ok(ausgang)
}

/// Hinweis am Aenderungsereignis, wenn nur die Quelle gewechselt hat. Ohne ihn liest sich
/// der Wechsel auf die konsolidierte Fassung wie Hunderte neue Rechtsaenderungen.
const UMSTELLUNG: &str = "Umstellung von der Ursprungsfassung auf die konsolidierte Fassung. Die Änderungen sind über Jahre entstanden, nicht erst jetzt.";

/// Konsolidierte Fassungen tragen eine CELEX-Nummer mit fuehrender 0.
fn konsolidierte_quelle(q: &Quelle) -> bool {
    q.celex.as_deref().is_some_and(|c| c.starts_with('0'))
}

/// Plausibilitaetsbremse: Was spricht dagegen, diese Fassung unbesehen zu uebernehmen?
/// Geprueft wird jede Sprache gegen die Vorfassung (Schwellen in `abruflauf.rs`) und
/// ob eine entfallende Fundstelle noch redaktionell gebraucht wird.
fn auffaelligkeit(daten: &Path, alt: &Fassung, u: &Uebernahme) -> Result<Option<String>> {
    let ordner = daten.join("rw").join(&u.rw).join(&alt.id);
    let struktur: Struktur = lies_json(&ordner.join("struktur.json"))?;
    for sprache in &struktur.sprachen {
        let pfad = ordner.join(format!("text-{sprache}.json"));
        if !pfad.exists() {
            continue;
        }
        let Some((_, neu)) = u.sprachtexte.iter().find(|(s, _)| s == sprache) else {
            return Ok(Some(format!("Sprachfassung '{sprache}' fehlt, Vorfassung {} hatte sie", alt.id)));
        };
        if let Some(g) = abruflauf::bremse(&lies_json(&pfad)?, neu) {
            return Ok(Some(format!("{g}, Sprache {sprache}, verglichen mit Fassung {}", alt.id)));
        }
    }

    // Themen, Beziehungen und Matrizen nennen einzelne Pfade. Verschwindet einer davon,
    // schluege `pruefen` erst nach der Uebernahme an - und hielte damit die Aenderungen
    // aller anderen Regelwerke auf. Deshalb hier, je Regelwerk.
    let (mut vorher, mut nachher) = (BTreeSet::new(), BTreeSet::new());
    sammle_alle_pfade(&struktur.knoten, &mut vorher);
    sammle_alle_pfade(&u.knoten, &mut nachher);
    let mut verwaist = Vec::new();
    for datei in ["themenzuordnung.json", "beziehungen.json", "meldepflichten.json", "rollen.json"] {
        let pfad = daten.join(datei);
        if !pfad.exists() {
            continue;
        }
        let mut bezuege = BTreeSet::new();
        abruflauf::bezugspfade(&lies_json(&pfad)?, &u.rw, &mut bezuege);
        verwaist.extend(
            bezuege
                .iter()
                .filter(|p| vorher.contains(*p) && !nachher.contains(*p))
                .map(|p| format!("{p} ({datei})")),
        );
    }
    if verwaist.is_empty() {
        return Ok(None);
    }
    let mehr = verwaist.len().saturating_sub(8);
    verwaist.truncate(8);
    Ok(Some(format!(
        "entfallene Fundstellen werden redaktionell noch gebraucht: {}{}",
        verwaist.join(", "),
        if mehr > 0 { format!(" und {mehr} weitere") } else { String::new() }
    )))
}

/// Bloecke eines Parsers in Fundstellen mit Hash umwandeln.
fn texte_aus(roh: &BTreeMap<String, Vec<Block>>) -> Textdatei {
    let mut aus: Textdatei = BTreeMap::new();
    for (id, bloecke) in roh {
        aus.insert(id.clone(), fundstelle(bloecke.clone()));
    }
    aus
}

// ----------------------------------------------------- Eigene Zusammenfassungen

/// Uebernimmt die Zusammenfassungen aus `daten/zusammenfassungen/*.json` in den
/// Bestand - in derselben Form wie Originaltexte, damit Viewer, Suche und
/// Mappings ohne Sonderweg damit arbeiten.
///
/// Was schon wortgleich im Bestand steht, wird uebergangen - der geplante Lauf ruft
/// diesen Befehl jede Woche auf und soll nicht 24 Werke mit neuer Uhrzeit schreiben.
fn zusammenfassungen(daten: &Path, nur: Option<&str>, trotz_bremse: bool) -> Result<()> {
    let ordner = daten.join("zusammenfassungen");
    if !ordner.is_dir() {
        println!("Kein Ordner daten/zusammenfassungen - nichts zu tun.");
        return Ok(());
    }
    let mut dateien: Vec<PathBuf> = std::fs::read_dir(&ordner)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    dateien.sort();

    let (mut behandelt, mut unveraendert) = (0, 0);
    let mut fehler: Vec<String> = Vec::new();
    for pfad in dateien {
        let d = zusammenfassung::lies(&pfad)?;
        if let Some(n) = nur
            && d.regelwerk != n {
                continue;
            }
        behandelt += 1;
        let g = match zusammenfassung::bauen(&d) {
            Ok(g) => g,
            Err(e) => {
                fehler.push(format!("{e:#}"));
                continue;
            }
        };
        let (_, _, letzte, _) = register_laden(daten, &d.regelwerk, false)?;
        if let Some(l) = &letzte
            && zusammenfassung_steht(daten, &d.regelwerk, l, &g)? {
                unveraendert += 1;
                continue;
            }
        println!(
            "[{}] {} Eintraege, Bezugsfassung {} - wird uebernommen ...",
            d.regelwerk,
            d.eintraege.len(),
            d.bezugsfassung
        );
        // Derselbe Stand bedeutet: dieselbe Fassung, nur nachgearbeitet - dann wird
        // an Ort und Stelle geschrieben. Ein neuer Stand ist eine neue Fassung der
        // Zusammenfassung: dann bleibt die alte liegen und das Aenderungsereignis
        // nennt, welche Eintraege neu, geaendert oder entfallen sind. Sonst waere
        // der Fortschritt einer Zusammenfassung nicht nachvollziehbar - und die
        // Pruefhinweise im Lernbereich bekaemen nie einen Anlass.
        let gleicher_stand = letzte.as_ref().is_some_and(|l| l.id == g.stand);
        let ausgang = uebernehmen(
            daten,
            Uebernahme {
                rw: d.regelwerk.clone(),
                textanteil: None,
                quelle: g.quelle,
                etag: None,
                // Der "Stand" ist hier kein Abrufdatum, sondern der Stand der
                // Redaktion - die Fassungskennung folgt daraus.
                stand: Some(format!("{}T00:00:00Z", g.stand)),
                knoten: g.struktur.knoten,
                sprachtexte: vec![("de".to_string(), g.texte)],
            },
            Schalter { erzwingen: gleicher_stand, trotz_bremse },
        );
        match ausgang {
            Ok(a) if a.status == Status::ZuPruefen => fehler.push(format!(
                "[{}] zu pruefen, nicht uebernommen: {} (nach Durchsicht: --rw {} --trotz-bremse)",
                a.regelwerk,
                a.grund.unwrap_or_default(),
                a.regelwerk
            )),
            Ok(_) => {}
            Err(e) => fehler.push(format!("{e:#}")),
        }
    }
    if behandelt == 0 {
        println!("Keine passende Zusammenfassung gefunden.");
    }
    if unveraendert > 0 {
        println!("{unveraendert} Zusammenfassungen stehen schon so im Bestand.");
    }
    if !fehler.is_empty() {
        bail!("{}", fehler.join("\n"));
    }
    Ok(())
}

/// Steht diese Zusammenfassung schon genau so im Bestand - Stand, Text, Gliederung, Quelle?
fn zusammenfassung_steht(
    daten: &Path,
    rw: &str,
    letzte: &Fassung,
    g: &zusammenfassung::Gebaut,
) -> Result<bool> {
    if letzte.id != g.stand || letzte.hash != gesamthash(&g.texte) {
        return Ok(false);
    }
    let pfad = daten.join("rw").join(rw).join(&letzte.id).join("struktur.json");
    if !pfad.exists() {
        return Ok(false);
    }
    let alt: Struktur = lies_json(&pfad)?;
    let wert = |k: &[Knoten], q: &Quelle| -> Result<(serde_json::Value, serde_json::Value)> {
        Ok((serde_json::to_value(k)?, serde_json::to_value(q)?))
    };
    Ok(wert(&alt.knoten, &alt.quelle)? == wert(&g.struktur.knoten, &g.quelle)?
        && serde_json::to_value(&letzte.quelle)? == serde_json::to_value(&g.quelle)?)
}

// ------------------------------------------------------------------ Lernstand

/// Prueft die Lerninhalte gegen den Bestand und merkt sich den Stand der
/// Fundstellen, auf die sie sich stuetzen. Aendert sich dort der Text, wird die
/// betroffene Lektion, Frage oder Karte als "zu pruefen" gefuehrt - der Auftrag
/// verlangt genau das: Bei Aenderungen der Vorgaben werden betroffene Fragen
/// automatisch zur Ueberpruefung markiert.
fn lernstand(daten: &Path, bestaetigen: bool) -> Result<()> {
    let ordner = daten.join("lernen");
    if !ordner.is_dir() {
        println!("Kein Ordner daten/lernen - nichts zu pruefen.");
        return Ok(());
    }

    // Aktuelle Hashes je Fundstelle aufbauen.
    let mut hashes: BTreeMap<(String, String), String> = BTreeMap::new();
    let rw_ordner = daten.join("rw");
    if rw_ordner.is_dir() {
        for e in std::fs::read_dir(&rw_ordner)? {
            let p = e?.path();
            let reg_pfad = p.join("fassungen.json");
            if !p.is_dir() || !reg_pfad.exists() {
                continue;
            }
            let register: Fassungsregister = lies_json(&reg_pfad)?;
            let Some(aktuell) = register.fassungen.last() else { continue };
            let ord = p.join(&aktuell.id);
            let struktur: Struktur = lies_json(&ord.join("struktur.json"))?;
            let leit = struktur.sprachen.first().cloned().unwrap_or_else(|| "de".into());
            let text: Textdatei = lies_json(&ord.join(format!("text-{leit}.json")))?;
            let mut nach_pfad: BTreeMap<String, Vec<String>> = BTreeMap::new();
            sammle_hashkette(&struktur.knoten, &text, &mut nach_pfad);
            for (pfad, teile) in nach_pfad {
                hashes.insert((struktur.regelwerk.clone(), pfad), hash(&teile.join("|")));
            }
        }
    }

    // Alle Fundstellenbezuege der Lerninhalte einsammeln.
    let mut bezuege: Vec<(String, String, String, String)> = Vec::new(); // datei, id, rw, pfad
    for (datei, sammler) in [
        ("lektionen.json", bezuege_lektionen as fn(&serde_json::Value) -> Vec<(String, String, String)>),
        ("quizzes.json", bezuege_quizzes),
        ("karten.json", bezuege_karten),
        ("fallstudien.json", bezuege_fallstudien),
        ("cheatsheets.json", bezuege_cheatsheets),
    ] {
        let pfad = ordner.join(datei);
        if !pfad.exists() {
            continue;
        }
        let d: serde_json::Value = lies_json(&pfad)?;
        for (id, rw, p) in sammler(&d) {
            bezuege.push((datei.to_string(), id, rw, p));
        }
    }

    let stand_pfad = ordner.join("pruefstand.json");
    let alt: serde_json::Value = if stand_pfad.exists() {
        lies_json(&stand_pfad)?
    } else {
        serde_json::json!({ "eintraege": [] })
    };
    // schluessel -> (hash, status, seit)
    let mut bekannt: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    for e in alt["eintraege"].as_array().unwrap_or(&vec![]) {
        if let (Some(s), Some(h)) = (e["schluessel"].as_str(), e["hash"].as_str()) {
            let feld = |n: &str| e[n].as_str().unwrap_or("").to_string();
            bekannt.insert(s.to_string(), (h.to_string(), feld("status"), feld("seit")));
        }
    }

    let mut eintraege = Vec::new();
    let (mut neu, mut geaendert, mut fehlt) = (0, 0, 0);
    for (datei, id, rw, pfad) in &bezuege {
        let schluessel = format!("{datei}#{id}#{rw}#{pfad}");
        let jetziger = hashes.get(&(rw.clone(), pfad.clone()));
        let (status, wert) = match (jetziger, bekannt.get(&schluessel)) {
            (None, _) => {
                fehlt += 1;
                ("Fundstelle fehlt", String::new())
            }
            (Some(h), None) => {
                neu += 1;
                ("erfasst", h.clone())
            }
            // "zu pruefen" bleibt stehen, bis jemand bestaetigt. Der neue Hash ist schon
            // gemerkt - ohne diese Zeile waere die Markierung beim naechsten Lauf weg,
            // also nach einer Woche, ohne dass jemand die Lektion angesehen hat.
            (Some(h), Some((alt_hash, status, _)))
                if h == alt_hash && status == "zu pruefen" && !bestaetigen =>
            {
                geaendert += 1;
                ("zu pruefen", h.clone())
            }
            (Some(h), Some((alt_hash, _, _))) if h == alt_hash => ("aktuell", h.clone()),
            (Some(h), Some(_)) => {
                geaendert += 1;
                if bestaetigen {
                    ("bestaetigt", h.clone())
                } else {
                    ("zu pruefen", h.clone())
                }
            }
        };
        let seit = match bekannt.get(&schluessel) {
            Some((h, s, seit)) if *h == wert && s == status && !seit.is_empty() => seit.clone(),
            _ => jetzt(),
        };
        eintraege.push(serde_json::json!({
            "schluessel": schluessel,
            "datei": datei,
            "id": id,
            "rw": rw,
            "pfad": pfad,
            "hash": wert,
            "status": status,
            "seit": seit,
        }));
    }

    schreib_abgeleitet(
        &stand_pfad,
        &serde_json::json!({
            "gebaut": jetzt(),
            "hinweis": "Stand der Fundstellen, auf die sich die Lerninhalte stuetzen. \
                        Status 'zu pruefen' heisst: Der Text der Fundstelle hat sich geaendert, \
                        der Lerninhalt ist nachzuziehen. Nach der Durchsicht: \
                        `kompass lernstand --bestaetigen`.",
            "eintraege": eintraege,
        }),
        true,
    )?;

    println!(
        "{} Bezuege geprueft: {} neu erfasst, {} geaendert{}, {} ohne Fundstelle.",
        bezuege.len(),
        neu,
        geaendert,
        if bestaetigen { " (bestaetigt)" } else { " -> zu pruefen" },
        fehlt
    );
    if fehlt > 0 {
        println!("  Achtung: Bezuege ohne Fundstelle deuten auf einen Tippfehler im Pfad hin.");
    }
    Ok(())
}

/// Hash einer Fundstelle: hat der Knoten selbst Text, zaehlt dessen Hash;
/// sonst die Hashes seiner Kinder - so faellt auch eine Aenderung in einem
/// einzelnen Absatz eines Artikels auf.
fn sammle_hashkette(
    kn: &[Knoten],
    text: &Textdatei,
    aus: &mut BTreeMap<String, Vec<String>>,
) -> Vec<String> {
    let mut eigene = Vec::new();
    for k in kn {
        let mut teile = Vec::new();
        if let Some(f) = text.get(&k.id) {
            teile.push(f.h.clone());
        }
        teile.extend(sammle_hashkette(&k.kinder, text, aus));
        if let Some(p) = &k.pfad {
            aus.insert(p.clone(), teile.clone());
        }
        eigene.extend(teile);
    }
    eigene
}

fn bezuege_lektionen(d: &serde_json::Value) -> Vec<(String, String, String)> {
    let mut aus = Vec::new();
    for l in d["lektionen"].as_array().unwrap_or(&vec![]) {
        let id = l["id"].as_str().unwrap_or("?");
        for (i, a) in l["abschnitte"].as_array().unwrap_or(&vec![]).iter().enumerate() {
            for f in a["fundstellen"].as_array().unwrap_or(&vec![]) {
                if let (Some(rw), Some(p)) = (f["rw"].as_str(), f["pfad"].as_str()) {
                    aus.push((format!("{id}/abschnitt-{}", i + 1), rw.into(), p.into()));
                }
            }
        }
    }
    aus
}

fn bezuege_quizzes(d: &serde_json::Value) -> Vec<(String, String, String)> {
    let mut aus = Vec::new();
    for q in d["quizzes"].as_array().unwrap_or(&vec![]) {
        let id = q["id"].as_str().unwrap_or("?");
        for (i, f) in q["fragen"].as_array().unwrap_or(&vec![]).iter().enumerate() {
            let s = &f["fundstelle"];
            if let (Some(rw), Some(p)) = (s["rw"].as_str(), s["pfad"].as_str()) {
                aus.push((format!("{id}/frage-{}", i + 1), rw.into(), p.into()));
            }
        }
    }
    aus
}

fn bezuege_karten(d: &serde_json::Value) -> Vec<(String, String, String)> {
    let mut aus = Vec::new();
    for k in d["karten"].as_array().unwrap_or(&vec![]) {
        let id = k["id"].as_str().unwrap_or("?");
        let s = &k["fundstelle"];
        if let (Some(rw), Some(p)) = (s["rw"].as_str(), s["pfad"].as_str()) {
            aus.push((id.to_string(), rw.into(), p.into()));
        }
    }
    aus
}

fn bezuege_fallstudien(d: &serde_json::Value) -> Vec<(String, String, String)> {
    let mut aus = Vec::new();
    for f in d["fallstudien"].as_array().unwrap_or(&vec![]) {
        let id = f["id"].as_str().unwrap_or("?");
        for s in f["schritte"].as_array().unwrap_or(&vec![]) {
            let schritt = s["id"].as_str().unwrap_or("?");
            for o in s["optionen"].as_array().unwrap_or(&vec![]) {
                let q = &o["fundstelle"];
                if let (Some(rw), Some(p)) = (q["rw"].as_str(), q["pfad"].as_str()) {
                    aus.push((format!("{id}/{schritt}"), rw.into(), p.into()));
                }
            }
            for q in s["fundstellen"].as_array().unwrap_or(&vec![]) {
                if let (Some(rw), Some(p)) = (q["rw"].as_str(), q["pfad"].as_str()) {
                    aus.push((format!("{id}/{schritt}"), rw.into(), p.into()));
                }
            }
        }
    }
    aus
}

fn bezuege_cheatsheets(d: &serde_json::Value) -> Vec<(String, String, String)> {
    let mut aus = Vec::new();
    for c in d["cheatsheets"].as_array().unwrap_or(&vec![]) {
        let id = c["id"].as_str().unwrap_or("?");
        for b in c["bloecke"].as_array().unwrap_or(&vec![]) {
            for p in b["punkte"].as_array().unwrap_or(&vec![]) {
                if let (Some(rw), Some(pf)) = (p["rw"].as_str(), p["pfad"].as_str()) {
                    aus.push((id.to_string(), rw.into(), pf.into()));
                }
            }
        }
    }
    aus
}

// ------------------------------------------------------------------ Screening

/// Täglicher Lauf: Feeds, Seitenüberwachung und neue Level-2-Rechtsakte.
fn screening(daten: &Path, nur_um: Option<&str>, ausloeser: &str) -> Result<()> {
    if let Some(zeit) = nur_um
        && !faellig(zeit, daten)? {
            let jetzt = Utc::now().with_timezone(&chrono_tz::Europe::Berlin);
            println!(
                "Heute nicht faellig (ab {zeit} Europe/Berlin, einmal je Tag; jetzt {}). Nichts zu tun.",
                jetzt.format("%H:%M")
            );
            return Ok(());
        }

    let beginn = std::time::Instant::now();
    let start = jetzt();
    let quellen: serde_json::Value = lies_json(&daten.join("quellen.json"))?;
    let tax: screening::Taxonomie = lies_json(&daten.join("taxonomie.json"))?;
    let katalog: serde_json::Value = lies_json(&daten.join("regelwerke.json"))?;

    let stand_pfad = daten.join("screening-stand.json");
    let mut stand: screening::Stand = if stand_pfad.exists() {
        lies_json(&stand_pfad)?
    } else {
        screening::Stand::default()
    };

    let leine = netz::Leine::aus_quellen(&quellen)?;
    let klient = screening::klient(&leine)?;
    let mut protokoll: Vec<screening::Quellenstand> = Vec::new();
    let mut gefundene: Vec<screening::Meldung> = Vec::new();
    let mut geprueft = 0usize;

    // ---- Feeds ----
    let feeds: Vec<screening::Feedquelle> =
        serde_json::from_value(quellen["feeds"].clone()).unwrap_or_default();
    for f in feeds.iter().filter(|f| f.aktiv != Some(false)) {
        let gedaechtnis = stand.quellen.get(&f.id).cloned().unwrap_or_default();
        let mut eintrag = screening::Quellenstand {
            quelle: f.id.clone(),
            name: f.name.clone(),
            status: "ok".into(),
            gefunden: 0,
            uebernommen: 0,
            fehler: None,
        };
        match screening::hole(&leine, &klient, &f.url, Some(&gedaechtnis)) {
            Err(e) => {
                eintrag.status = "Fehler".into();
                eintrag.fehler = Some(format!("{e:#}"));
            }
            Ok(a) if a.unveraendert => eintrag.status = "unveraendert".into(),
            Ok(a) => {
                match screening::feed_lesen(&a.koerper) {
                    Err(e) => {
                        eintrag.status = "Fehler".into();
                        eintrag.fehler = Some(format!("{e:#}"));
                    }
                    Ok(eintraege) => {
                        eintrag.gefunden = eintraege.len();
                        geprueft += eintraege.len();
                        let schwelle = f.mindestpunkte.unwrap_or(tax.schwelle);
                        for r in eintraege {
                            let b = screening::bewerten(&r.titel, &r.text, &tax);
                            if b.punkte < schwelle {
                                continue;
                            }
                            let datum = screening::datum_iso(r.datum.as_ref())
                                .unwrap_or_else(|| start.clone());
                            gefundene.push(screening::Meldung {
                                id: screening::kennung(&r.url),
                                titel: r.titel.clone(),
                                url: r.url.clone(),
                                quelle: f.id.clone(),
                                quelle_name: f.name.clone(),
                                herausgeber: f.herausgeber.clone(),
                                datum,
                                gefunden: start.clone(),
                                kategorie: screening::kategorie(&r.titel, &r.text).to_string(),
                                punkte: b.punkte,
                                zusammenfassung: screening::zusammenfassen(
                                    &r.text,
                                    &b.begruendung,
                                    320,
                                ),
                                begruendung: b.begruendung,
                                themen: b.themen.into_iter().collect(),
                                regelwerke: b.regelwerke.into_iter().collect(),
                                vorschlag: None,
                            });
                            eintrag.uebernommen += 1;
                        }
                    }
                }
                stand.quellen.insert(
                    f.id.clone(),
                    screening::Quellgedaechtnis {
                        etag: a.etag,
                        stand: a.stand,
                        hash: None,
                        zuletzt: start.clone(),
                    },
                );
            }
        }
        println!(
            "  [{}] {} - {} gefunden, {} uebernommen{}",
            eintrag.status,
            f.name,
            eintrag.gefunden,
            eintrag.uebernommen,
            eintrag.fehler.as_deref().map(|e| format!(" ({e})")).unwrap_or_default()
        );
        protokoll.push(eintrag);
    }

    // ---- Seitenueberwachung (Quellen ohne Feed) ----
    let seiten: Vec<screening::Seitenquelle> =
        serde_json::from_value(quellen["seiten"].clone()).unwrap_or_default();
    for s in seiten.iter().filter(|s| s.aktiv != Some(false)) {
        let gedaechtnis = stand.quellen.get(&s.id).cloned().unwrap_or_default();
        let mut eintrag = screening::Quellenstand {
            quelle: s.id.clone(),
            name: s.name.clone(),
            status: "ok".into(),
            gefunden: 0,
            uebernommen: 0,
            fehler: None,
        };
        match screening::hole(&leine, &klient, &s.url, None) {
            Err(e) => {
                eintrag.status = "Fehler".into();
                eintrag.fehler = Some(format!("{e:#}"));
            }
            Ok(a) => {
                let dok = scraper::Html::parse_document(&a.koerper);
                match scraper::Selector::parse(&s.selektor) {
                    Err(_) => {
                        eintrag.status = "Fehler".into();
                        eintrag.fehler = Some(format!("Selektor '{}' ist ungueltig", s.selektor));
                    }
                    Ok(sel) => {
                        let text: String = dok
                            .select(&sel)
                            .map(|e| e.text().collect::<Vec<_>>().join(" "))
                            .collect::<Vec<_>>()
                            .join(" ");
                        let text = screening::text_saeubern(&text);
                        if text.len() < 40 {
                            eintrag.status = "Warnung".into();
                            eintrag.fehler = Some(
                                "Der ueberwachte Bereich ist leer - Seitenstruktur pruefen, Stand bleibt unveraendert".into(),
                            );
                        } else {
                            eintrag.gefunden = 1;
                            geprueft += 1;
                            let neu = hash(&text);
                            match &gedaechtnis.hash {
                                Some(alt) if alt == &neu => eintrag.status = "unveraendert".into(),
                                Some(_) => {
                                    eintrag.uebernommen = 1;
                                    gefundene.push(screening::Meldung {
                                        id: screening::kennung(&format!("{}#{}", s.url, neu)),
                                        titel: format!("{} hat sich geändert", s.name),
                                        url: s.url.clone(),
                                        quelle: s.id.clone(),
                                        quelle_name: s.name.clone(),
                                        herausgeber: s.herausgeber.clone(),
                                        datum: start.clone(),
                                        gefunden: start.clone(),
                                        kategorie: "Änderung".into(),
                                        punkte: 30,
                                        begruendung: vec![
                                            "überwachte Seite ohne Feed (Seitenüberwachung)".into(),
                                        ],
                                        zusammenfassung: screening::zusammenfassen(
                                            &text,
                                            &[],
                                            320,
                                        ),
                                        themen: Vec::new(),
                                        regelwerke: Vec::new(),
                                        vorschlag: None,
                                    });
                                }
                                None => eintrag.status = "erstmals erfasst".into(),
                            }
                            stand.quellen.insert(
                                s.id.clone(),
                                screening::Quellgedaechtnis {
                                    etag: None,
                                    stand: None,
                                    hash: Some(neu),
                                    zuletzt: start.clone(),
                                },
                            );
                        }
                    }
                }
            }
        }
        println!("  [{}] {} (Seitenüberwachung)", eintrag.status, s.name);
        protokoll.push(eintrag);
    }

    // ---- Neue Level-2-Rechtsakte ueber den SPARQL-Dienst ----
    let mut eintrag = screening::Quellenstand {
        quelle: "eurlex-folgeakte".into(),
        name: "EUR-Lex: Rechtsakte auf Grundlage der DORA".into(),
        status: "ok".into(),
        gefunden: 0,
        uebernommen: 0,
        fehler: None,
    };
    match folgeakte(&leine, &klient, "32022R2554") {
        Err(e) => {
            eintrag.status = "Fehler".into();
            eintrag.fehler = Some(format!("{e:#}"));
        }
        Ok(liste) => {
            let bekannt: BTreeSet<String> = katalog["regelwerke"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|r| r["quelle"]["celex"].as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            eintrag.gefunden = liste.len();
            geprueft += liste.len();
            for (celex, titel) in liste {
                if bekannt.contains(&celex) {
                    continue;
                }
                let url = format!("https://eur-lex.europa.eu/legal-content/DE/TXT/?uri=CELEX:{celex}");
                eintrag.uebernommen += 1;
                gefundene.push(screening::Meldung {
                    id: screening::kennung(&url),
                    titel: format!("Neuer Rechtsakt zur DORA: {titel}"),
                    url: url.clone(),
                    quelle: "eurlex-folgeakte".into(),
                    quelle_name: "EUR-Lex (SPARQL)".into(),
                    herausgeber: "Amt für Veröffentlichungen der EU".into(),
                    datum: start.clone(),
                    gefunden: start.clone(),
                    kategorie: "Neue Regulierung".into(),
                    punkte: 60,
                    begruendung: vec![format!("beruht auf DORA, CELEX {celex}, im Katalog unbekannt")],
                    zusammenfassung: titel.clone(),
                    themen: Vec::new(),
                    regelwerke: vec!["dora".into()],
                    vorschlag: Some(screening::Vorschlag { celex, titel, url }),
                });
            }
        }
    }
    println!(
        "  [{}] {} - {} geprueft, {} neu",
        eintrag.status, eintrag.name, eintrag.gefunden, eintrag.uebernommen
    );
    protokoll.push(eintrag);

    // ---- Zusammenfuehren und schreiben ----
    let neu = meldungen_ablegen(daten, gefundene)?;
    schreib_json(&stand_pfad, &stand, true)?;

    let lauf = screening::Lauf {
        start: start.clone(),
        dauer_s: (beginn.elapsed().as_millis() as f64 / 1000.0 * 10.0).round() / 10.0,
        ausloeser: ausloeser.to_string(),
        quellen: protokoll,
        neu,
        geprueft,
    };
    let laufpfad = daten.join("screening-laeufe.json");
    let mut laeufe: serde_json::Value = if laufpfad.exists() {
        lies_json(&laufpfad)?
    } else {
        serde_json::json!({ "laeufe": [] })
    };
    if let Some(a) = laeufe["laeufe"].as_array_mut() {
        a.insert(0, serde_json::to_value(&lauf)?);
        a.truncate(60);
    }
    schreib_json(&laufpfad, &laeufe, true)?;

    println!(
        "Screening fertig: {} Meldungen geprueft, {} neu, {:.1} s.",
        geprueft, neu, lauf.dauer_s
    );
    Ok(())
}

/// Ist der tägliche Lauf fällig? Ja, wenn es in Europe/Berlin mindestens `zeit` ist und
/// für den heutigen Berliner Tag noch kein Lauf protokolliert wurde.
///
/// Das früher gültige Fenster „06:30 ± 30 Minuten" hat den Dienst im Dezember 2026 für
/// 25 Tage lahmgelegt: GitHub startet geplante Läufe bei hoher Last Stunden zu spät, sie
/// trafen das Fenster nie mehr, und jeder Lauf endete grün mit „Nichts zu tun". Jetzt wird
/// **nachgeholt** – wer zu spät kommt, arbeitet trotzdem, aber nur einmal am Tag.
fn faellig(zeit: &str, daten: &Path) -> Result<bool> {
    let soll = minuten_des_tages(zeit)?;
    let jetzt = Utc::now().with_timezone(&chrono_tz::Europe::Berlin);
    let letzter = letzter_lauf(&daten.join("screening-laeufe.json"));
    Ok(lauf_faellig(soll, jetzt, letzter))
}

fn minuten_des_tages(zeit: &str) -> Result<i64> {
    let (h, m) = zeit
        .split_once(':')
        .context("--nur-um erwartet die Form HH:MM")?;
    Ok(h.trim().parse::<i64>()? * 60 + m.trim().parse::<i64>()?)
}

/// Beginn des zuletzt protokollierten Laufs (die Liste steht neueste zuerst).
fn letzter_lauf(pfad: &Path) -> Option<DateTime<Utc>> {
    let d: serde_json::Value = lies_json(pfad).ok()?;
    let start = d["laeufe"].as_array()?.first()?["start"].as_str()?;
    DateTime::parse_from_rfc3339(start).ok().map(|t| t.with_timezone(&Utc))
}

fn lauf_faellig(
    soll_minuten: i64,
    jetzt: DateTime<chrono_tz::Tz>,
    letzter: Option<DateTime<Utc>>,
) -> bool {
    let ist = jetzt.hour() as i64 * 60 + jetzt.minute() as i64;
    if ist < soll_minuten {
        return false;
    }
    match letzter {
        None => true,
        Some(l) => l.with_timezone(&jetzt.timezone()).date_naive() < jetzt.date_naive(),
    }
}

/// Rechtsakte, die auf einem Rechtsakt beruhen - über den SPARQL-Dienst des
/// Amts für Veröffentlichungen. Damit bleibt die Level-2-Liste vollständig,
/// ohne sie von Hand zu pflegen.
fn folgeakte(
    leine: &netz::Leine,
    klient: &reqwest::blocking::Client,
    celex: &str,
) -> Result<Vec<(String, String)>> {
    let abfrage = format!(
        "PREFIX cdm: <http://publications.europa.eu/ontology/cdm#>\n\
         SELECT DISTINCT ?celex ?t WHERE {{\n\
           ?act cdm:resource_legal_based_on_resource_legal ?b .\n\
           ?b cdm:resource_legal_id_celex ?bc . FILTER(str(?bc)=\"{celex}\")\n\
           ?act cdm:resource_legal_id_celex ?celex .\n\
           OPTIONAL {{ ?e cdm:expression_belongs_to_work ?act ;\n\
             cdm:expression_uses_language <http://publications.europa.eu/resource/authority/language/DEU> ;\n\
             cdm:expression_title ?t }}\n\
         }} ORDER BY ?celex"
    );
    // Die Abfrage selbst in die Adresse kodieren: `query()` von reqwest steht in
    // dieser Zusammenstellung nicht zur Verfuegung.
    let adresse = format!(
        "https://publications.europa.eu/webapi/rdf/sparql?query={}&format={}",
        url_kodieren(&abfrage),
        url_kodieren("application/sparql-results+json")
    );
    let antwort = leine.senden(klient, &adresse, &[])?;
    if !antwort.status().is_success() {
        anyhow::bail!("SPARQL antwortete mit {}", antwort.status());
    }
    let d: serde_json::Value = serde_json::from_str(&antwort.text()?)
        .context("SPARQL-Antwort ist kein JSON")?;
    let mut aus = Vec::new();
    for b in d["results"]["bindings"].as_array().unwrap_or(&vec![]) {
        let Some(c) = b["celex"]["value"].as_str() else { continue };
        // Entschliessungen und aehnliche Dokumente sind keine Rechtsakte.
        if !c.starts_with('3') {
            continue;
        }
        let t = b["t"]["value"].as_str().unwrap_or(c);
        aus.push((c.to_string(), screening::text_saeubern(t)));
    }
    Ok(aus)
}

/// Legt neue Meldungen in der Monatsdatei ab. Bereits bekannte bleiben, wie sie
/// sind - sonst wanderte das Funddatum bei jedem Lauf nach vorn.
fn meldungen_ablegen(daten: &Path, neue: Vec<screening::Meldung>) -> Result<usize> {
    let mut nach_monat: BTreeMap<String, Vec<screening::Meldung>> = BTreeMap::new();
    for m in neue {
        nach_monat.entry(screening::monat(&m.datum)).or_default().push(m);
    }
    let mut neu_gesamt = 0;
    let ordner = daten.join("news");
    std::fs::create_dir_all(&ordner)?;

    for (monat, liste) in nach_monat {
        let pfad = ordner.join(format!("{monat}.json"));
        let mut vorhanden: Vec<screening::Meldung> = if pfad.exists() {
            let d: serde_json::Value = lies_json(&pfad)?;
            serde_json::from_value(d["meldungen"].clone()).unwrap_or_default()
        } else {
            Vec::new()
        };
        let bekannt: BTreeSet<String> = vorhanden.iter().map(|m| m.id.clone()).collect();
        for m in liste {
            if bekannt.contains(&m.id) {
                continue;
            }
            // Dieselbe Meldung aus einem zweiten Feed: gleicher Titel, andere Adresse.
            if vorhanden.iter().any(|v| screening::aehnlich(&v.titel, &m.titel)) {
                continue;
            }
            vorhanden.push(m);
            neu_gesamt += 1;
        }
        vorhanden.sort_by(|a, b| b.datum.cmp(&a.datum));
        schreib_json(
            &pfad,
            &serde_json::json!({ "monat": monat, "meldungen": vorhanden }),
            false,
        )?;
    }

    // Verzeichnis der Monate fuer die App.
    let mut monate = Vec::new();
    for e in std::fs::read_dir(&ordner)? {
        let p = e?.path();
        let Some(name) = p.file_stem().and_then(|s| s.to_str()) else { continue };
        if name == "index" || p.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let d: serde_json::Value = lies_json(&p)?;
        let n = d["meldungen"].as_array().map(|a| a.len()).unwrap_or(0);
        monate.push(serde_json::json!({ "monat": name, "meldungen": n }));
    }
    monate.sort_by(|a, b| b["monat"].as_str().cmp(&a["monat"].as_str()));
    schreib_json(
        &ordner.join("index.json"),
        &serde_json::json!({ "gebaut": jetzt(), "monate": monate }),
        true,
    )?;
    Ok(neu_gesamt)
}

// ------------------------------------------------------------------ Ableitungen

/// Alles, was sich aus dem Bestand ergibt: Suchindizes und die belegten Verweise.
fn ableiten(daten: &Path) -> Result<()> {
    let n = alle_indizes(daten)?;
    let v = verweise_bauen(daten)?;
    println!("  {n} Indexdateien, {v} belegte Verweise.");
    Ok(())
}

/// Sammelt die Verweise aus allen aktuellen Fassungen.
fn verweise_bauen(daten: &Path) -> Result<usize> {
    let katalog: serde_json::Value = lies_json(&daten.join("regelwerke.json"))?;
    let mut strukturen: BTreeMap<String, Struktur> = BTreeMap::new();
    let mut texte: BTreeMap<String, Textdatei> = BTreeMap::new();

    let rw_ordner = daten.join("rw");
    if !rw_ordner.is_dir() {
        return Ok(0);
    }
    let mut ordner: Vec<PathBuf> = std::fs::read_dir(&rw_ordner)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    ordner.sort();
    for p in ordner {
        let reg_pfad = p.join("fassungen.json");
        if !reg_pfad.exists() {
            continue;
        }
        let register: Fassungsregister = lies_json(&reg_pfad)?;
        let Some(aktuell) = register.fassungen.last() else { continue };
        let ord = p.join(&aktuell.id);
        let struktur: Struktur = lies_json(&ord.join("struktur.json"))?;
        let leitsprache = struktur.sprachen.first().cloned().unwrap_or_else(|| "de".into());
        let t: Textdatei = lies_json(&ord.join(format!("text-{leitsprache}.json")))?;
        texte.insert(struktur.regelwerk.clone(), t);
        strukturen.insert(struktur.regelwerk.clone(), struktur);
    }

    let bestand = verweise::bestand(&katalog, &strukturen);
    let muster = verweise::Muster::neu();
    let mut alle = Vec::new();
    for (rw, struktur) in &strukturen {
        let Some(t) = texte.get(rw) else { continue };
        alle.extend(verweise::finde(rw, struktur, t, &bestand, &muster));
    }

    // Zaehlung je Regelwerkspaar - die Mapping-Matrix liest sie direkt.
    let mut paare: BTreeMap<String, usize> = BTreeMap::new();
    for v in &alle {
        *paare.entry(format!("{}|{}", v.von.rw, v.nach.rw)).or_insert(0) += 1;
    }

    schreib_abgeleitet(
        &daten.join("verweise.json"),
        &serde_json::json!({
            "gebaut": jetzt(),
            "hinweis": "Automatisch aus dem Wortlaut der Texte gewonnen; jede Beziehung traegt ihren Beleg. \
                        Fachliche Beziehungen stehen redaktionell in beziehungen.json.",
            "paare": paare,
            "verweise": alle,
        }),
        false,
    )?;
    Ok(alle.len())
}

// ---------------------------------------------------------------------- Index

/// Baut die Suchindizes aller Regelwerke, die eine aktuelle Fassung haben, und
/// schreibt dabei `bestand.json` - das Verzeichnis, an dem die App ablesen kann,
/// welche Regelwerke Volltext haben. Ohne diese Datei muesste sie fuer jedes
/// Regelwerk auf Verdacht eine Fassungsdatei anfragen (lauter 404er).
fn alle_indizes(daten: &Path) -> Result<usize> {
    let rw_ordner = daten.join("rw");
    let mut liste = Vec::new();
    let mut bestand = serde_json::Map::new();
    let mut gebaut = 0;
    if !rw_ordner.is_dir() {
        return Ok(0);
    }
    let mut ordner: Vec<PathBuf> = std::fs::read_dir(&rw_ordner)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    ordner.sort();
    for p in ordner {
        let reg_pfad = p.join("fassungen.json");
        if !reg_pfad.exists() {
            continue;
        }
        let register: Fassungsregister = lies_json(&reg_pfad)?;
        let Some(aktuell) = register.fassungen.last() else {
            continue;
        };
        let ord = p.join(&aktuell.id);
        let struktur: Struktur = lies_json(&ord.join("struktur.json"))?;
        bestand.insert(
            struktur.regelwerk.clone(),
            serde_json::json!({
                "fassung": aktuell,
                "sprachen": struktur.sprachen,
                "fassungen": register.fassungen.len(),
            }),
        );
        for sprache in &struktur.sprachen {
            let tp = ord.join(format!("text-{sprache}.json"));
            if !tp.exists() {
                continue;
            }
            let text: Textdatei = lies_json(&tp)?;
            let index = suche::baue(&struktur, &text, sprache);
            let name = format!("index-{sprache}.json");
            schreib_json(&ord.join(&name), &index, false)?;
            liste.push(serde_json::json!({
                "regelwerk": struktur.regelwerk,
                "sprache": sprache,
                "fassung": aktuell.id,
                "datei": format!("rw/{}/{}/{}", struktur.regelwerk, aktuell.id, name),
                "dokumente": index.dokumente.len(),
            }));
            gebaut += 1;
        }
    }
    schreib_abgeleitet(
        &daten.join("suchindex.json"),
        &serde_json::json!({ "gebaut": jetzt(), "indizes": liste }),
        true,
    )?;
    schreib_abgeleitet(
        &daten.join("bestand.json"),
        &serde_json::json!({ "gebaut": jetzt(), "bestand": bestand }),
        true,
    )?;
    Ok(gebaut)
}

// --------------------------------------------------------------------- Pruefen

fn pruefen(daten: &Path) -> Result<()> {
    let mut fehler = Vec::new();
    let regelwerke: serde_json::Value = lies_json(&daten.join("regelwerke.json"))?;
    let eintraege = regelwerke["regelwerke"]
        .as_array()
        .context("regelwerke.json: Feld 'regelwerke' fehlt oder ist keine Liste")?;
    println!("{} Regelwerke im Katalog.", eintraege.len());

    let mut ids = BTreeSet::new();
    for r in eintraege {
        let id = r["id"].as_str().unwrap_or("");
        if id.is_empty() {
            fehler.push("Katalogeintrag ohne id".to_string());
            continue;
        }
        if !ids.insert(id.to_string()) {
            fehler.push(format!("doppelte id: {id}"));
        }
        for feld in ["kurzname", "langtitel", "typ", "herausgeber", "verbindlichkeit", "status", "modus", "tiefe"] {
            if r[feld].is_null() {
                fehler.push(format!("{id}: Feld '{feld}' fehlt"));
            }
        }
        // Volltext-Regelwerke muessen eine Fassung haben.
        if r["modus"].as_str() == Some("original") {
            let reg = daten.join("rw").join(id).join("fassungen.json");
            if !reg.exists() {
                println!("  Hinweis: {id} ist auf Originaltext gestellt, hat aber noch keine Fassung.");
            }
        }
    }

    let quellen: Quellenliste = lies_json(&daten.join("quellen.json"))?;
    for k in &quellen.konnektoren {
        if !ids.contains(&k.regelwerk) {
            fehler.push(format!("quellen.json: Konnektor zeigt auf unbekanntes Regelwerk '{}'", k.regelwerk));
        }
        if k.nutzung.is_none() {
            fehler.push(format!("quellen.json: '{}' ohne dokumentierte Nutzungsbedingung", k.regelwerk));
        }
    }
    println!("{} Konnektoren.", quellen.konnektoren.len());

    // Jede Adresse, die ein Lauf anfassen wuerde, gegen die Leine halten (Phase 8).
    // Besser hier auffallen als mitten im naechsten Screening um 06:30.
    let roh: serde_json::Value = lies_json(&daten.join("quellen.json"))?;
    match netz::Leine::aus_quellen(&roh) {
        Err(f) => fehler.push(f.to_string()),
        Ok(leine) => {
            let mut adressen: Vec<String> = Vec::new();
            for k in &quellen.konnektoren {
                match (k.typ.as_str(), &k.celex, &k.kennung) {
                    ("cellar", Some(c), _) => {
                        adressen.push(format!("{}/{c}", cellar::BASIS));
                        for kons in &k.konsolidiert {
                            adressen.push(format!("{}/{kons}", cellar::BASIS));
                            if cellar::stichtag(kons).is_none() || kons.get(1..10) != c.get(1..10) {
                                fehler.push(format!(
                                    "quellen.json: '{kons}' ist keine konsolidierte Fassung von {c}"
                                ));
                            }
                        }
                    }
                    ("gii", _, Some(n)) => adressen.push(format!("{}/{n}/xml.zip", gii::BASIS)),
                    _ => {}
                }
            }
            for feld in ["feeds", "seiten"] {
                for q in roh[feld].as_array().into_iter().flatten() {
                    if let Some(u) = q["url"].as_str() {
                        adressen.push(u.to_string());
                    }
                }
            }
            if let Some(u) = roh["folgeakte"]["endpunkt"].as_str() {
                adressen.push(u.to_string());
            }
            for a in &adressen {
                if let Err(f) = leine.erlaubt(a) {
                    fehler.push(format!("Leine: {f}"));
                }
            }
            println!(
                "{} Adressen gegen {} erlaubte Hosts geprueft.",
                adressen.len(),
                leine.hosts().len()
            );
        }
    }

    // Strukturen gegen Texte pruefen.
    let rw_ordner = daten.join("rw");
    if rw_ordner.is_dir() {
        for e in std::fs::read_dir(&rw_ordner)? {
            let p = e?.path();
            if !p.is_dir() {
                continue;
            }
            let reg_pfad = p.join("fassungen.json");
            if !reg_pfad.exists() {
                continue;
            }
            let register: Fassungsregister = lies_json(&reg_pfad)?;
            for f in &register.fassungen {
                fehler.extend(messung::pruefe_fassung(&register.regelwerk, f));
                let ord = p.join(&f.id);
                let struktur: Struktur = lies_json(&ord.join("struktur.json"))?;
                let mut mit_text = Vec::new();
                sammle_textknoten(&struktur.knoten, &mut mit_text);
                for sprache in &struktur.sprachen {
                    let tp = ord.join(format!("text-{sprache}.json"));
                    if !tp.exists() {
                        fehler.push(format!("{}/{}: text-{sprache}.json fehlt", register.regelwerk, f.id));
                        continue;
                    }
                    let text: Textdatei = lies_json(&tp)?;
                    for id in &mit_text {
                        if !text.contains_key(id) {
                            fehler.push(format!(
                                "{}/{} ({sprache}): Knoten {id} ist als Text markiert, fehlt aber in der Textdatei",
                                register.regelwerk, f.id
                            ));
                        }
                    }
                }
                println!(
                    "  {} Fassung {}: {} Fundstellen, {} Sprachen.",
                    register.regelwerk,
                    f.id,
                    f.fundstellen,
                    struktur.sprachen.len()
                );
            }
        }
    }

    // Redaktionelle Zuordnungen gegen den Bestand pruefen: ein Pfad, den es nicht gibt,
    // faellt sonst erst in der App auf - und dort nur als leere Stelle.
    let mut pfade: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    if rw_ordner.is_dir() {
        for e in std::fs::read_dir(&rw_ordner)? {
            let p = e?.path();
            let reg_pfad = p.join("fassungen.json");
            if !p.is_dir() || !reg_pfad.exists() {
                continue;
            }
            let register: Fassungsregister = lies_json(&reg_pfad)?;
            let Some(aktuell) = register.fassungen.last() else { continue };
            let struktur: Struktur = lies_json(&p.join(&aktuell.id).join("struktur.json"))?;
            let mut menge = BTreeSet::new();
            sammle_alle_pfade(&struktur.knoten, &mut menge);
            pfade.insert(struktur.regelwerk.clone(), menge);
        }
    }

    let themen: serde_json::Value = lies_json(&daten.join("themen.json"))?;
    let themen_ids: BTreeSet<String> = themen["themen"]
        .as_array()
        .map(|a| a.iter().filter_map(|t| t["id"].as_str().map(String::from)).collect())
        .unwrap_or_default();

    let pruefe_stelle = |quelle: &str, rw: &str, pfad: Option<&str>, fehler: &mut Vec<String>| {
        if !ids.contains(rw) {
            fehler.push(format!("{quelle}: unbekanntes Regelwerk '{rw}'"));
            return;
        }
        let Some(p) = pfad else { return }; // Bezug auf das ganze Regelwerk ist zulaessig
        match pfade.get(rw) {
            Some(menge) if menge.contains(p) => {}
            Some(_) => fehler.push(format!("{quelle}: {rw} hat keine Fundstelle '{p}'")),
            None => fehler.push(format!("{quelle}: {rw} hat noch keinen Volltext, Pfad '{p}' nicht pruefbar")),
        }
    };

    let mut zaehler = (0, 0, 0, 0);
    if daten.join("themenzuordnung.json").exists() {
        let z: serde_json::Value = lies_json(&daten.join("themenzuordnung.json"))?;
        for e in z["zuordnungen"].as_array().unwrap_or(&vec![]) {
            zaehler.0 += 1;
            let rw = e["rw"].as_str().unwrap_or("");
            pruefe_stelle("themenzuordnung.json", rw, e["pfad"].as_str(), &mut fehler);
            for t in e["themen"].as_array().unwrap_or(&vec![]) {
                let t = t.as_str().unwrap_or("");
                if !themen_ids.contains(t) {
                    fehler.push(format!("themenzuordnung.json: unbekanntes Thema '{t}'"));
                }
            }
        }
    }
    if daten.join("beziehungen.json").exists() {
        let b: serde_json::Value = lies_json(&daten.join("beziehungen.json"))?;
        let typen: BTreeSet<String> = b["typen"]
            .as_object()
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default();
        for e in b["beziehungen"].as_array().unwrap_or(&vec![]) {
            zaehler.1 += 1;
            for seite in ["von", "nach"] {
                pruefe_stelle(
                    "beziehungen.json",
                    e[seite]["rw"].as_str().unwrap_or(""),
                    e[seite]["pfad"].as_str(),
                    &mut fehler,
                );
            }
            let typ = e["typ"].as_str().unwrap_or("");
            if !typen.contains(typ) {
                fehler.push(format!("beziehungen.json: unbekannter Typ '{typ}'"));
            }
            if e["begruendung"].as_str().unwrap_or("").len() < 40 {
                fehler.push(format!(
                    "beziehungen.json: '{}' ohne tragfaehige Begruendung",
                    e["id"].as_str().unwrap_or("?")
                ));
            }
        }
    }
    if daten.join("meldepflichten.json").exists() {
        let m: serde_json::Value = lies_json(&daten.join("meldepflichten.json"))?;
        for zeile in m["zeilen"].as_array().unwrap_or(&vec![]) {
            for (_, zelle) in zeile["zellen"].as_object().into_iter().flatten() {
                zaehler.2 += 1;
                pruefe_stelle(
                    "meldepflichten.json",
                    zelle["rw"].as_str().unwrap_or(""),
                    zelle["pfad"].as_str(),
                    &mut fehler,
                );
            }
        }
    }
    if daten.join("rollen.json").exists() {
        let r: serde_json::Value = lies_json(&daten.join("rollen.json"))?;
        let rollen: BTreeSet<String> = r["rollen"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x["id"].as_str().map(String::from)).collect())
            .unwrap_or_default();
        for a in r["anforderungen"].as_array().unwrap_or(&vec![]) {
            zaehler.3 += 1;
            pruefe_stelle("rollen.json", a["rw"].as_str().unwrap_or(""), a["pfad"].as_str(), &mut fehler);
            for (rolle, _) in a["raci"].as_object().into_iter().flatten() {
                if !rollen.contains(rolle) {
                    fehler.push(format!("rollen.json: unbekannte Rolle '{rolle}'"));
                }
            }
        }
    }
    println!(
        "{} Themenzuordnungen, {} fachliche Beziehungen, {} Matrixfelder, {} Rollenanforderungen geprueft.",
        zaehler.0, zaehler.1, zaehler.2, zaehler.3
    );

    if fehler.is_empty() {
        println!("Pruefung ohne Befund.");
        Ok(())
    } else {
        for f in &fehler {
            eprintln!("  ! {f}");
        }
        bail!("{} Befunde", fehler.len())
    }
}

fn sammle_alle_pfade(kn: &[Knoten], aus: &mut BTreeSet<String>) {
    for k in kn {
        if let Some(p) = &k.pfad {
            aus.insert(p.clone());
        }
        sammle_alle_pfade(&k.kinder, aus);
    }
}

fn sammle_textknoten(kn: &[Knoten], aus: &mut Vec<String>) {
    for k in kn {
        if k.text {
            aus.push(k.id.clone());
        }
        sammle_textknoten(&k.kinder, aus);
    }
}

// --------------------------------------------------------------------- Helfer

fn fundstelle(b: Vec<Block>) -> Fundstelle {
    let text = b.iter().map(|x| x.nur_text()).collect::<Vec<_>>().join("\n");
    Fundstelle { h: hash(&text), b }
}

pub fn hash_oeffentlich(s: &str) -> String {
    hash(s)
}

pub fn jetzt_oeffentlich() -> String {
    jetzt()
}

fn hash(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    hex::encode(h.finalize())[..32].to_string()
}

fn gesamthash(t: &Textdatei) -> String {
    let mut h = Sha256::new();
    for (id, f) in t {
        h.update(id.as_bytes());
        h.update(b"\x1f");
        h.update(f.h.as_bytes());
        h.update(b"\n");
    }
    hex::encode(h.finalize())
}

fn jetzt() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// "Tue, 15 Oct 2024 11:53:52 GMT" -> "2024-10-15"
fn datum_aus(stand: &str) -> String {
    if let Ok(d) = DateTime::parse_from_rfc2822(stand) {
        return d.format("%Y-%m-%d").to_string();
    }
    if let Ok(d) = DateTime::parse_from_rfc3339(stand) {
        return d.format("%Y-%m-%d").to_string();
    }
    Utc::now().format("%Y-%m-%d").to_string()
}

fn kurz(sprache: &str) -> String {
    match sprache {
        "deu" | "de" => "de".into(),
        "eng" | "en" => "en".into(),
        s => s[..2.min(s.len())].to_string(),
    }
}

/// Titel einer weiteren Sprachfassung einsammeln (der Parser legt sie unter "de" ab).
fn titelkarte(kn: &[Knoten]) -> BTreeMap<String, String> {
    let mut aus = BTreeMap::new();
    fn rein(kn: &[Knoten], aus: &mut BTreeMap<String, String>) {
        for k in kn {
            if let Some(t) = k.titel.get("de") {
                aus.insert(k.id.clone(), t.clone());
            }
            rein(&k.kinder, aus);
        }
    }
    rein(kn, &mut aus);
    aus
}

fn titel_uebernehmen(kn: &mut [Knoten], karte: &BTreeMap<String, String>, sprache: &str) {
    for k in kn {
        if let Some(t) = karte.get(&k.id) {
            k.titel.insert(sprache.to_string(), t.clone());
        }
        titel_uebernehmen(&mut k.kinder, karte, sprache);
    }
}

/// Prozentkodierung fuer Abfrageparameter (RFC 3986, unreservierte Zeichen bleiben).
fn url_kodieren(s: &str) -> String {
    let mut aus = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                aus.push(*b as char)
            }
            _ => aus.push_str(&format!("%{b:02X}")),
        }
    }
    aus
}

fn lies_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T> {
    let roh = std::fs::read_to_string(p).with_context(|| format!("{} lesen", p.display()))?;
    serde_json::from_str(&roh).with_context(|| format!("{} auswerten", p.display()))
}

fn schreib_json<T: serde::Serialize>(p: &Path, wert: &T, schoen: bool) -> Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut s = if schoen {
        serde_json::to_string_pretty(wert)?
    } else {
        serde_json::to_string(wert)?
    };
    s.push('\n');
    std::fs::write(p, s).with_context(|| format!("{} schreiben", p.display()))?;
    Ok(())
}

/// Schreibt eine abgeleitete Datei nur, wenn sich ausser `gebaut` und dem ETag etwas
/// geaendert hat. Sonst erzeugte jeder Lauf einen Commit ueber lauter Uhrzeiten - bei
/// `verweise.json` je zwei Megabyte.
fn schreib_abgeleitet(p: &Path, wert: &serde_json::Value, schoen: bool) -> Result<()> {
    fn ohne_fluechtiges(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(o) => {
                o.retain(|k, _| k != "gebaut" && k != "etag");
                o.values_mut().for_each(ohne_fluechtiges);
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(ohne_fluechtiges),
            _ => {}
        }
    }
    if let Ok(mut alt) = lies_json::<serde_json::Value>(p) {
        let mut neu = wert.clone();
        ohne_fluechtiges(&mut alt);
        ohne_fluechtiges(&mut neu);
        if alt == neu {
            return Ok(());
        }
    }
    schreib_json(p, wert, schoen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn berlin(j: i32, m: u32, t: u32, h: u32, min: u32) -> DateTime<chrono_tz::Tz> {
        chrono_tz::Europe::Berlin.with_ymd_and_hms(j, m, t, h, min, 0).unwrap()
    }

    fn utc(j: i32, m: u32, t: u32, h: u32, min: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(j, m, t, h, min, 0).unwrap()
    }

    const SOLL: i64 = 6 * 60 + 30;

    #[test]
    fn vor_der_zeit_ist_der_lauf_nicht_faellig() {
        assert!(!lauf_faellig(SOLL, berlin(2026, 12, 29, 6, 29), None));
        assert!(!lauf_faellig(SOLL, berlin(2026, 12, 29, 4, 0), Some(utc(2026, 12, 28, 5, 30))));
    }

    #[test]
    fn ein_verspaeteter_lauf_holt_nach() {
        // Der Fall vom Dezember 2026: GitHub startet den Cron um 13:58 Berliner Zeit statt um 06:30.
        assert!(lauf_faellig(SOLL, berlin(2026, 12, 29, 13, 58), Some(utc(2026, 12, 4, 5, 30))));
        assert!(lauf_faellig(SOLL, berlin(2026, 12, 29, 23, 59), Some(utc(2026, 12, 28, 5, 30))));
    }

    #[test]
    fn nur_ein_lauf_je_berliner_tag() {
        // 05:30 UTC ist 06:30 Berlin: heute schon gelaufen, der zweite Cron arbeitet nicht.
        assert!(!lauf_faellig(SOLL, berlin(2026, 12, 29, 6, 31), Some(utc(2026, 12, 29, 5, 30))));
        assert!(!lauf_faellig(SOLL, berlin(2026, 12, 29, 13, 58), Some(utc(2026, 12, 29, 5, 30))));
    }

    #[test]
    fn der_tag_zaehlt_in_berliner_zeit_nicht_in_utc() {
        // 23:30 UTC am 28.12. ist 00:30 am 29.12. in Berlin - also schon „heute".
        assert!(!lauf_faellig(SOLL, berlin(2026, 12, 29, 9, 0), Some(utc(2026, 12, 28, 23, 30))));
        // 22:30 UTC am 28.12. ist noch 23:30 am 28.12. in Berlin - „gestern".
        assert!(lauf_faellig(SOLL, berlin(2026, 12, 29, 9, 0), Some(utc(2026, 12, 28, 22, 30))));
    }

    #[test]
    fn ohne_protokoll_ist_der_lauf_faellig() {
        assert!(lauf_faellig(SOLL, berlin(2026, 7, 1, 7, 0), None));
        assert!(letzter_lauf(Path::new("gibt-es-nicht.json")).is_none());
    }

    #[test]
    fn zeitangabe_wird_gelesen() {
        assert_eq!(minuten_des_tages("06:30").unwrap(), 390);
        assert!(minuten_des_tages("halbsieben").is_err());
    }

    // ------------------------------------------- Uebernahme, Bremse, Absicherung

    /// Datenordner im Temp-Verzeichnis, der am Ende wieder verschwindet.
    struct Ordner(PathBuf);

    impl Drop for Ordner {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Ordner {
        fn neu(name: &str) -> Ordner {
            let p = std::env::temp_dir().join(format!("kompass-unit-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("regelwerke.json"), r#"{"regelwerke":[]}"#).unwrap();
            Ordner(p)
        }

        fn register(&self) -> Fassungsregister {
            lies_json(&self.0.join("rw/probe/fassungen.json")).unwrap()
        }

        /// Alle Dateien samt Inhalt - um "nichts angefasst" woertlich zu pruefen.
        fn inhalt(&self) -> BTreeMap<PathBuf, Vec<u8>> {
            fn rein(p: &Path, aus: &mut BTreeMap<PathBuf, Vec<u8>>) {
                for e in std::fs::read_dir(p).unwrap() {
                    let p = e.unwrap().path();
                    if p.is_dir() {
                        rein(&p, aus);
                    } else {
                        aus.insert(p.clone(), std::fs::read(&p).unwrap());
                    }
                }
            }
            let mut aus = BTreeMap::new();
            rein(&self.0, &mut aus);
            aus
        }
    }

    /// Ergebnis eines Abrufs mit den Fragen `von..bis`, wie ihn die DORA-FAQ liefert:
    /// kein ETag, der Stand ist der Zeitpunkt des Abrufs.
    fn lieferung(von: usize, bis: usize, stand: &str, sprachen: &[&str]) -> Uebernahme {
        let roh: BTreeMap<String, Vec<Block>> = (von..bis)
            .map(|i| (format!("frage_{i}"), vec![Block::P { t: format!("Antwort auf Frage {i}") }]))
            .collect();
        Uebernahme {
            rw: "probe".into(),
            quelle: Quelle {
                name: "Probe".into(),
                url: "https://beispiel.test/faq".into(),
                celex: None,
                hinweis: "Test".into(),
            },
            etag: None,
            stand: Some(stand.into()),
            textanteil: None,
            knoten: (von..bis)
                .map(|i| Knoten {
                    id: format!("frage_{i}"),
                    art: Art::Artikel,
                    nummer: Some(i.to_string()),
                    bez: None,
                    titel: BTreeMap::new(),
                    pfad: Some(format!("frage/{i}")),
                    text: true,
                    kinder: Vec::new(),
                })
                .collect(),
            sprachtexte: sprachen.iter().map(|s| (s.to_string(), texte_aus(&roh))).collect(),
        }
    }

    const NORMAL: Schalter = Schalter { erzwingen: false, trotz_bremse: false };

    #[test]
    fn unveraenderter_abruf_ohne_etag_schreibt_keine_datei() {
        // Der Fall der DORA-FAQ: Die Fassungskennung kann das Abrufdatum sein. Spaeteres
        // Datum, gleicher Text - es entsteht weder eine Fassung noch eine neue Uhrzeit.
        let o = Ordner::neu("faq");
        let a = uebernehmen(&o.0, lieferung(1, 46, "2026-10-02T05:35:10Z", &["de"]), NORMAL).unwrap();
        assert_eq!((a.status, a.fassung.as_deref()), (Status::Geaendert, Some("2026-10-02")));
        let vorher = o.inhalt();
        for stand in ["2026-10-09T05:35:10Z", "Fri, 16 Oct 2026 05:35:10 GMT"] {
            let a = uebernehmen(&o.0, lieferung(1, 46, stand, &["de"]), NORMAL).unwrap();
            assert_eq!(a.status, Status::Unveraendert);
        }
        ableiten(&o.0).unwrap();
        assert!(vorher == o.inhalt(), "kein Byte darf sich geaendert haben");
    }

    #[test]
    fn neuer_etag_wird_gemerkt_ohne_neue_fassung() {
        let o = Ordner::neu("etag");
        uebernehmen(&o.0, lieferung(1, 11, "2026-10-02T00:00:00Z", &["de"]), NORMAL).unwrap();
        let abgerufen = o.register().fassungen[0].abgerufen.clone();
        let mut u = lieferung(1, 11, "2026-10-09T00:00:00Z", &["de"]);
        u.etag = Some("\"neu\"".into());
        assert_eq!(uebernehmen(&o.0, u, NORMAL).unwrap().status, Status::Unveraendert);
        let r = o.register();
        assert_eq!(r.fassungen.len(), 1);
        assert_eq!(r.fassungen[0].etag.as_deref(), Some("\"neu\""));
        assert_eq!(r.fassungen[0].abgerufen, abgerufen);
    }

    #[test]
    fn bremse_laesst_den_bestand_unberuehrt_bis_jemand_entscheidet() {
        let o = Ordner::neu("bremse");
        uebernehmen(&o.0, lieferung(1, 41, "2026-10-02T00:00:00Z", &["de"]), NORMAL).unwrap();
        let vorher = o.inhalt();
        let halb = || lieferung(1, 21, "2026-10-09T00:00:00Z", &["de"]);

        let a = uebernehmen(&o.0, halb(), NORMAL).unwrap();
        assert_eq!(a.status, Status::ZuPruefen);
        assert!(a.grund.unwrap().contains("20 von 40"));
        // Auch --erzwingen ueberschreibt nicht: Parserfehler treffen dort genauso.
        let erzwungen = Schalter { erzwingen: true, trotz_bremse: false };
        assert_eq!(uebernehmen(&o.0, halb(), erzwungen).unwrap().status, Status::ZuPruefen);
        assert!(vorher == o.inhalt(), "nichts geschrieben, auch kein halber Ordner");

        let a = uebernehmen(&o.0, halb(), Schalter { trotz_bremse: true, ..NORMAL }).unwrap();
        assert_eq!((a.status, a.entfallen), (Status::Geaendert, 20));
        assert_eq!(o.register().fassungen.len(), 2);
    }

    #[test]
    fn bremse_prueft_jede_sprache() {
        let o = Ordner::neu("sprache");
        uebernehmen(&o.0, lieferung(1, 41, "2026-10-02T00:00:00Z", &["de", "en"]), NORMAL).unwrap();
        // Die zweite Sprache fehlt ganz ...
        let a = uebernehmen(&o.0, lieferung(1, 42, "2026-10-09T00:00:00Z", &["de"]), NORMAL).unwrap();
        assert!(a.grund.unwrap().contains("Sprachfassung 'en' fehlt"));
        // ... oder kommt nur zur Haelfte an.
        let mut u = lieferung(1, 42, "2026-10-09T00:00:00Z", &["de", "en"]);
        u.sprachtexte[1].1.retain(|id, _| id.len() < "frage_10".len());
        let a = uebernehmen(&o.0, u, NORMAL).unwrap();
        assert!(a.grund.unwrap().contains("Sprache en"));
    }

    #[test]
    fn bremse_schuetzt_redaktionell_genutzte_fundstellen() {
        // Eine einzelne entfallene Frage liegt unter jeder Schwelle - aber eine
        // Themenzuordnung zeigt darauf, und `pruefen` schluege danach an.
        let o = Ordner::neu("bezug");
        uebernehmen(&o.0, lieferung(1, 41, "2026-10-02T00:00:00Z", &["de"]), NORMAL).unwrap();
        let zuordnung = |pfad: &str| {
            let t = format!(r#"{{"zuordnungen":[{{"rw":"probe","pfad":"{pfad}"}}]}}"#);
            std::fs::write(o.0.join("themenzuordnung.json"), t).unwrap();
        };
        let neu = || lieferung(2, 42, "2026-10-09T00:00:00Z", &["de"]);
        zuordnung("frage/1");
        let a = uebernehmen(&o.0, neu(), NORMAL).unwrap();
        assert_eq!(a.status, Status::ZuPruefen);
        assert!(a.grund.unwrap().contains("frage/1 (themenzuordnung.json)"));
        zuordnung("frage/7");
        assert_eq!(uebernehmen(&o.0, neu(), NORMAL).unwrap().status, Status::Geaendert);
    }

    #[test]
    fn fehler_und_absturz_werden_zur_protokollzeile() {
        let a = abgesichert("vag", || bail!("503"));
        assert_eq!((a.status, a.grund.as_deref()), (Status::Fehler, Some("503")));
        let a = abgesichert("vag", || panic!("Parser stolpert"));
        assert_eq!(a.status, Status::Fehler);
        assert!(a.grund.unwrap().contains("Absturz"));
        let a = abgesichert("vag", || Ok(Ausgang::neu("vag", Status::Unveraendert)));
        assert_eq!(a.status, Status::Unveraendert);
    }

    #[test]
    fn durchwinken_nur_fuer_ein_benanntes_regelwerk() {
        assert!(schalter_lesen(|s| s == "--trotz-bremse", None).is_err());
        assert!(schalter_lesen(|s| s == "--trotz-bremse", Some("vag")).unwrap().trotz_bremse);
        assert!(!schalter_lesen(|_| false, None).unwrap().trotz_bremse);
    }

    /// Eine Uebernahme mit drei Absaetzen aus der Quelle `celex`.
    fn uebernahme(celex: &str, stand: &str, wort: &str) -> Uebernahme {
        let roh = (1..=3)
            .map(|n| (format!("001.00{n}"), vec![Block::P { t: format!("{wort} {n}") }]))
            .collect();
        Uebernahme {
            rw: "probe".into(),
            quelle: Quelle { name: "Probe".into(), url: "https://beispiel.test/".into(), celex: Some(celex.into()), hinweis: "-".into() },
            etag: None,
            stand: Some(stand.into()),
            textanteil: Some(1.0),
            knoten: Vec::new(),
            sprachtexte: vec![("de".into(), texte_aus(&roh))],
        }
    }

    #[test]
    fn erzwingen_ueberschreibt_keine_fassung_aus_anderer_quelle() {
        let daten = std::env::temp_dir().join(format!("kompass-erzwingen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&daten);
        std::fs::create_dir_all(&daten).unwrap();
        std::fs::write(daten.join("regelwerke.json"), r#"{"regelwerke":[]}"#).unwrap();
        uebernehmen(&daten, uebernahme("09999L0001-20250117", "2025-01-17T00:00:00Z", "alt"), NORMAL).unwrap();
        // Stichtag ueberschritten und jemand ruft mit --erzwingen ab: neue Fassung daneben.
        uebernehmen(&daten, uebernahme("09999L0001-20270130", "2027-01-30T00:00:00Z", "neu"), Schalter { erzwingen: true, ..NORMAL }).unwrap();
        let r: Fassungsregister = lies_json(&daten.join("rw/probe/fassungen.json")).unwrap();
        let ids: Vec<&str> = r.fassungen.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(ids, ["2025-01-17", "2027-01-30"]);
        let alt = std::fs::read_to_string(daten.join("rw/probe/2025-01-17/text-de.json")).unwrap();
        assert!(alt.contains("alt 1") && !alt.contains("neu 1"));
        let _ = std::fs::remove_dir_all(&daten);
    }

    #[test]
    fn nur_der_wechsel_auf_die_konsolidierte_fassung_traegt_den_hinweis() {
        let o = Ordner::neu("umstellung");
        for (celex, stand, wort) in [
            ("39999L0001", "2009-12-17T00:00:00Z", "eins"),
            ("09999L0001-20250117", "2025-01-17T00:00:00Z", "zwei"),
            ("09999L0001-20270130", "2027-01-30T00:00:00Z", "drei"),
        ] {
            uebernehmen(&o.0, uebernahme(celex, stand, wort), NORMAL).unwrap();
        }
        let log: Aenderungslog = lies_json(&o.0.join("aenderungen.json")).unwrap();
        let mit: Vec<bool> = log.ereignisse.iter().map(|e| e.hinweis.is_some()).collect();
        // Die Fassung zum 30.01.2027 ist eine echte Rechtsaenderung.
        assert_eq!(mit, [false, true, false]);
    }
}
