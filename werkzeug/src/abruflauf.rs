//! Rund um den geplanten Abruf: **Plausibilitaetsbremse**, **Laufprotokoll** und die
//! Frage, ob der woechentliche Lauf faellig ist. Reine Rechenarbeit ohne Netz und ohne
//! Dateizugriff, damit sich alles einzeln testen laesst.
//!
//! Warum es die Bremse gibt: Seit der Abruf ohne Aufsicht laeuft, ginge ein Parserfehler
//! sonst direkt live. Die Hash-Pruefung merkt nur, *dass* sich etwas geaendert hat, nicht,
//! ob die Aenderung plausibel ist.

use crate::modell::Textdatei;
use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// --------------------------------------------------------------------- Bremse

/// Hoechstens so viel Prozent darf gegenueber der Vorfassung verschwinden.
///
/// Gemessen an den vier ersten echten Aenderungen im Bestand (Dezember 2026): BSIG
/// verlor 1 von 277 Fundstellen (0,4 %), das BDSG 2 von 289 (0,7 %), DORA-FAQ und NIST
/// keine; der Text wuchs jedes Mal. Fuenf Prozent liegen also siebenfach ueber dem,
/// was eine gewoehnliche Novelle streicht. Ein Fehlalarm kostet eine Durchsicht, ein
/// durchgelassener Parserfehler steht oeffentlich als Gesetzestext da - deshalb eng.
pub const VERLUST_PROZENT: usize = 5;

/// Unter dieser Zahl entfallener Fundstellen greift die Fundstellen-Schwelle nicht: bei
/// kleinen Auszuegen (AO: 26 Fundstellen) waere sonst schon ein gestrichener Absatz
/// zu viel. Den Textverlust prueft die zweite Schwelle trotzdem.
pub const VERLUST_MINDESTENS: usize = 3;

/// Vergleicht eine Sprachfassung mit ihrer Vorfassung. `Some(grund)` heisst: nicht uebernehmen.
///
/// Gezaehlt werden die **entfallenen** Kennungen und nicht die Differenz der Summen:
/// Vergibt der Parser ploetzlich andere Kennungen, bleibt die Summe gleich, aber jeder
/// Deep-Link zeigt ins Leere.
pub fn bremse(alt: &Textdatei, neu: &Textdatei) -> Option<String> {
    let entfallen = alt.keys().filter(|id| !neu.contains_key(*id)).count();
    if entfallen >= VERLUST_MINDESTENS && entfallen * 100 > alt.len() * VERLUST_PROZENT {
        return Some(format!(
            "{entfallen} von {} Fundstellen entfallen (jetzt {}; Grenze {VERLUST_PROZENT} %)",
            alt.len(),
            neu.len()
        ));
    }
    let (vorher, nachher) = (zeichen(alt), zeichen(neu));
    if nachher * 100 < vorher * (100 - VERLUST_PROZENT) {
        return Some(format!(
            "Text schrumpft von {vorher} auf {nachher} Zeichen (Grenze {VERLUST_PROZENT} %)"
        ));
    }
    None
}

/// Textmenge ohne Leerraum - geaenderte Umbrueche sind kein Verlust.
fn zeichen(t: &Textdatei) -> usize {
    t.values()
        .flat_map(|f| &f.b)
        .map(|b| b.nur_text().chars().filter(|c| !c.is_whitespace()).count())
        .sum()
}

/// Alle Pfade, die eine redaktionelle Datei zu diesem Regelwerk nennt: jedes Objekt mit
/// `rw` und `pfad`, gleich wie tief es liegt (Zuordnungen, Beziehungen, Matrizen, Rollen).
pub fn bezugspfade(v: &serde_json::Value, rw: &str, aus: &mut BTreeSet<String>) {
    match v {
        serde_json::Value::Object(o) => {
            if o.get("rw").and_then(|x| x.as_str()) == Some(rw)
                && let Some(p) = o.get("pfad").and_then(|x| x.as_str()) {
                    aus.insert(p.to_string());
                }
            o.values().for_each(|x| bezugspfade(x, rw, aus));
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| bezugspfade(x, rw, aus)),
        _ => {}
    }
}

// ------------------------------------------------------------------ Protokoll

/// So viele Laeufe bleiben stehen - bei einem je Woche gut ein halbes Jahr.
const LAEUFE_MAX: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// Quelle erreicht, Text wie im Bestand.
    #[serde(rename = "unveraendert")]
    Unveraendert,
    /// Neue Fassung uebernommen (auch die Erstaufnahme).
    #[serde(rename = "geaendert")]
    Geaendert,
    /// Vorhandene Fassung mit `--erzwingen` neu geschrieben.
    #[serde(rename = "neu erzeugt")]
    NeuErzeugt,
    /// Quelle hat Neues, aber die Bremse hat die Uebernahme angehalten.
    #[serde(rename = "zu pruefen")]
    ZuPruefen,
    /// Quelle nicht erreichbar oder nicht lesbar.
    #[serde(rename = "Fehler")]
    Fehler,
}

impl Status {
    /// Entspricht der Bestand nach diesem Lauf nachweislich der Quelle?
    fn bestaetigt(self) -> bool {
        matches!(self, Status::Unveraendert | Status::Geaendert | Status::NeuErzeugt)
    }
}

/// Was der Abruf eines Regelwerks ergeben hat - zugleich die Zeile im Protokoll.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ausgang {
    pub regelwerk: String,
    pub status: Status,
    /// Kennung der uebernommenen Fassung.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fassung: Option<String>,
    #[serde(default, skip_serializing_if = "ist_null")]
    pub neu: usize,
    #[serde(default, skip_serializing_if = "ist_null")]
    pub geaendert: usize,
    #[serde(default, skip_serializing_if = "ist_null")]
    pub entfallen: usize,
    /// Nur bei "zu pruefen" und "Fehler".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grund: Option<String>,
}

fn ist_null(n: &usize) -> bool {
    *n == 0
}

impl Ausgang {
    pub fn neu(regelwerk: &str, status: Status) -> Ausgang {
        Ausgang {
            regelwerk: regelwerk.to_string(),
            status,
            fassung: None,
            neu: 0,
            geaendert: 0,
            entfallen: 0,
            grund: None,
        }
    }

    pub fn mit_grund(regelwerk: &str, status: Status, grund: String) -> Ausgang {
        Ausgang { grund: Some(grund), ..Ausgang::neu(regelwerk, status) }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Lauf {
    pub start: String,
    pub ende: String,
    pub ausloeser: String,
    /// `alle` oder die Id des einen Regelwerks (`--rw`).
    pub umfang: String,
    /// Schlechtester Status: `ok`, `zu pruefen` oder `Fehler`.
    pub ergebnis: String,
    /// Quellen, die erreicht und ausgewertet wurden (alle ausser `Fehler`).
    pub geprueft: usize,
    pub geaendert: usize,
    pub zu_pruefen: usize,
    pub fehler: usize,
    /// Gesetzt, wenn die Schlusspruefung den ganzen Lauf verworfen hat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verworfen: Option<String>,
    pub regelwerke: Vec<Ausgang>,
}

impl Lauf {
    pub fn neu(
        start: String,
        ende: String,
        ausloeser: &str,
        umfang: &str,
        regelwerke: Vec<Ausgang>,
    ) -> Lauf {
        let mut l = Lauf {
            start,
            ende,
            ausloeser: ausloeser.to_string(),
            umfang: umfang.to_string(),
            ergebnis: String::new(),
            geprueft: 0,
            geaendert: 0,
            zu_pruefen: 0,
            fehler: 0,
            verworfen: None,
            regelwerke,
        };
        l.zaehlen();
        l
    }

    fn zaehlen(&mut self) {
        let n = |s: Status| self.regelwerke.iter().filter(|a| a.status == s).count();
        let (geaendert, zu_pruefen, fehler) =
            (n(Status::Geaendert), n(Status::ZuPruefen), n(Status::Fehler));
        self.geprueft = self.regelwerke.len() - fehler;
        self.geaendert = geaendert;
        self.zu_pruefen = zu_pruefen;
        self.fehler = fehler;
        self.ergebnis = if fehler > 0 {
            "Fehler"
        } else if zu_pruefen > 0 || self.verworfen.is_some() {
            "zu pruefen"
        } else {
            "ok"
        }
        .to_string();
    }

    fn liste(&self, s: Status) -> String {
        let l: Vec<&str> = self
            .regelwerke
            .iter()
            .filter(|a| a.status == s)
            .map(|a| a.regelwerk.as_str())
            .collect();
        if l.is_empty() { String::new() } else { format!(" ({})", l.join(", ")) }
    }

    /// Eine Zeile - dient zugleich als Commit-Nachricht.
    pub fn kurz(&self) -> String {
        format!(
            "{}: {} geprueft, {} geaendert{}, {} zu pruefen{}, {} Fehler{}{}",
            self.start.get(..10).unwrap_or(&self.start),
            self.geprueft,
            self.geaendert,
            self.liste(Status::Geaendert),
            self.zu_pruefen,
            self.liste(Status::ZuPruefen),
            self.fehler,
            self.liste(Status::Fehler),
            if self.verworfen.is_some() { " - VERWORFEN" } else { "" }
        )
    }

    /// Markdown fuer die Zusammenfassung des Auftrags auf GitHub.
    pub fn bericht(&self) -> String {
        let mut s = format!(
            "### Abruf: {}\n\n{}\n\nBeginn {}, Ende {}, Ausloeser {}, Umfang {}.\n",
            self.ergebnis,
            self.kurz(),
            self.start,
            self.ende,
            self.ausloeser,
            self.umfang
        );
        if let Some(v) = &self.verworfen {
            s.push_str(&format!("\n**Lauf verworfen:** {v}\n"));
        }
        for a in &self.regelwerke {
            match (a.status, &a.grund) {
                (Status::Unveraendert, _) => {}
                (Status::Geaendert, _) => s.push_str(&format!(
                    "\n- `{}`: neue Fassung {} ({} neu, {} geaendert, {} entfallen)",
                    a.regelwerk,
                    a.fassung.as_deref().unwrap_or("?"),
                    a.neu,
                    a.geaendert,
                    a.entfallen
                )),
                (Status::NeuErzeugt, _) => {
                    s.push_str(&format!("\n- `{}`: Fassung neu erzeugt", a.regelwerk))
                }
                (st, g) => s.push_str(&format!(
                    "\n- `{}`: **{}** - {}",
                    a.regelwerk,
                    if st == Status::Fehler { "Fehler" } else { "zu pruefen" },
                    g.as_deref().unwrap_or("ohne Angabe")
                )),
            }
        }
        s.push('\n');
        s
    }
}

/// Letzter bekannter Stand eines Regelwerks, unabhaengig davon, wie viele Laeufe noch
/// in der Liste stehen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stand {
    pub status: Status,
    /// Wann der Bestand zuletzt nachweislich der Quelle entsprach. Bleibt bei "Fehler"
    /// und "zu pruefen" stehen - daran laesst sich das Alter ablesen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bestaetigt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grund: Option<String>,
}

/// `daten/abruf-laeufe.json`.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Laufbuch {
    #[serde(default)]
    pub regelwerke: BTreeMap<String, Stand>,
    /// Neuester Lauf zuerst.
    #[serde(default)]
    pub laeufe: Vec<Lauf>,
}

impl Laufbuch {
    pub fn eintragen(&mut self, lauf: Lauf) {
        for a in &lauf.regelwerke {
            let vorher = self.regelwerke.get(&a.regelwerk).and_then(|s| s.bestaetigt.clone());
            self.regelwerke.insert(
                a.regelwerk.clone(),
                Stand {
                    status: a.status,
                    bestaetigt: if a.status.bestaetigt() { Some(lauf.start.clone()) } else { vorher },
                    grund: a.grund.clone(),
                },
            );
        }
        // Ein vollstaendiger Lauf kennt alle Regelwerke; was fehlt, hat keinen Konnektor mehr.
        if lauf.umfang == "alle" {
            self.regelwerke.retain(|id, _| lauf.regelwerke.iter().any(|a| &a.regelwerk == id));
        }
        self.laeufe.insert(0, lauf);
        self.laeufe.truncate(LAEUFE_MAX);
    }

    /// Die Schlusspruefung ist durchgefallen und der Bestand wurde zurueckgesetzt: Was der
    /// letzte Lauf uebernommen hatte, gilt damit als "zu pruefen". Sonst behauptete das
    /// Protokoll eine Fassung, die es im Bestand nicht gibt.
    pub fn verwerfen(&mut self, grund: &str) -> bool {
        let Some(lauf) = self.laeufe.first_mut() else { return false };
        lauf.verworfen = Some(grund.to_string());
        let mut betroffen = Vec::new();
        for a in &mut lauf.regelwerke {
            if matches!(a.status, Status::Geaendert | Status::NeuErzeugt) {
                *a = Ausgang::mit_grund(&a.regelwerk, Status::ZuPruefen, grund.to_string());
                betroffen.push(a.regelwerk.clone());
            }
        }
        lauf.zaehlen();
        for rw in betroffen {
            let bestaetigt = self.laeufe[1..]
                .iter()
                .find(|l| l.regelwerke.iter().any(|a| a.regelwerk == rw && a.status.bestaetigt()))
                .map(|l| l.start.clone());
            self.regelwerke.insert(
                rw,
                Stand { status: Status::ZuPruefen, bestaetigt, grund: Some(grund.to_string()) },
            );
        }
        true
    }

    /// Ist der woechentliche Lauf faellig? Ja, solange in der laufenden Kalenderwoche
    /// (Montag bis Sonntag, Berliner Zeit) kein vollstaendiger Lauf **ohne Fehler** steht.
    ///
    /// Kein Zeitfenster: GitHub startet geplante Laeufe Stunden zu spaet oder gar nicht,
    /// das Screening stand deshalb im Dezember 2026 25 Tage still. Der Auftrag feuert
    /// mehrmals je Woche; der erste Start arbeitet, die weiteren nur, wenn eine Quelle
    /// ausgefallen war. "zu pruefen" wird nicht wiederholt - das loest nur ein Mensch.
    pub fn faellig(&self, jetzt: DateTime<Utc>) -> bool {
        let woche = |t: DateTime<Utc>| t.with_timezone(&chrono_tz::Europe::Berlin).iso_week();
        !self.laeufe.iter().any(|l| {
            l.umfang == "alle"
                && l.fehler == 0
                && DateTime::parse_from_rfc3339(&l.start)
                    .is_ok_and(|t| woche(t.with_timezone(&Utc)) == woche(jetzt))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modell::{Block, Fundstelle};
    use chrono::TimeZone;

    /// `n` Fundstellen ab Nummer `ab`, jede mit `laenge` Zeichen Text.
    fn text(ab: usize, n: usize, laenge: usize) -> Textdatei {
        (ab..ab + n)
            .map(|i| {
                let b = vec![Block::P { t: "x".repeat(laenge) }];
                (format!("par_{i:04}"), Fundstelle { h: format!("{i}-{laenge}"), b })
            })
            .collect()
    }

    fn lauf(start: &str, umfang: &str, r: Vec<Ausgang>) -> Lauf {
        Lauf::neu(start.into(), start.into(), "Test", umfang, r)
    }

    fn utc(j: i32, m: u32, t: u32, h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(j, m, t, h, 0, 0).unwrap()
    }

    #[test]
    fn gewoehnliche_novelle_laeuft_durch() {
        // BSIG vom 28.12.2026: eine von 277 Fundstellen entfaellt, 17 kommen hinzu.
        assert!(bremse(&text(0, 277, 100), &text(1, 293, 100)).is_none());
        // Gleichstand und Zuwachs ohnehin.
        assert!(bremse(&text(0, 50, 100), &text(0, 50, 100)).is_none());
        assert!(bremse(&text(0, 50, 100), &text(0, 80, 100)).is_none());
    }

    #[test]
    fn grenze_bei_den_fundstellen() {
        assert!(bremse(&text(0, 100, 100), &text(5, 95, 110)).is_none(), "genau 5 % sind erlaubt");
        let g = bremse(&text(0, 100, 100), &text(6, 94, 200)).unwrap();
        assert!(g.contains("6 von 100"), "{g}");
    }

    #[test]
    fn andere_kennungen_bei_gleicher_zahl_fallen_auf() {
        let g = bremse(&text(0, 100, 100), &text(1000, 100, 100)).unwrap();
        assert!(g.contains("100 von 100"), "{g}");
    }

    #[test]
    fn kleine_auszuege_loesen_nicht_bei_jedem_absatz_aus() {
        // 2 von 26 sind 7,7 %, aber nur zwei Stueck; der uebrige Text ist gewachsen.
        assert!(bremse(&text(0, 26, 100), &text(2, 24, 110)).is_none());
        assert!(bremse(&text(0, 26, 100), &text(3, 23, 200)).is_some());
    }

    #[test]
    fn textverlust_bei_gleicher_gliederung() {
        // Alle Kennungen da, aber der Parser verliert die Listen.
        assert!(bremse(&text(0, 100, 100), &text(0, 100, 95)).is_none());
        let g = bremse(&text(0, 100, 100), &text(0, 100, 94)).unwrap();
        assert!(g.contains("10000 auf 9400"), "{g}");
    }

    #[test]
    fn leerraum_zaehlt_nicht_als_text() {
        let mut luftig = text(0, 10, 100);
        for f in luftig.values_mut() {
            f.b = vec![Block::P { t: "x ".repeat(100) }];
        }
        assert!(bremse(&luftig, &text(0, 10, 100)).is_none());
    }

    #[test]
    fn bezugspfade_aus_jeder_tiefe() {
        let v = serde_json::json!({
            "a": [{ "rw": "vag", "pfad": "par/23" }, { "rw": "dora", "pfad": "art/1" }],
            "b": { "von": { "rw": "vag", "pfad": "par/32" }, "nach": { "rw": "vag" } }
        });
        let mut aus = BTreeSet::new();
        bezugspfade(&v, "vag", &mut aus);
        assert_eq!(aus.into_iter().collect::<Vec<_>>(), ["par/23", "par/32"]);
    }

    #[test]
    fn protokoll_haelt_das_alter_bei_ausfall_fest() {
        let mut b = Laufbuch::default();
        b.eintragen(lauf("2027-01-04T02:00:00Z", "alle", vec![
            Ausgang::neu("vag", Status::Unveraendert),
            Ausgang::neu("dora", Status::Unveraendert),
        ]));
        b.eintragen(lauf("2027-01-11T02:00:00Z", "alle", vec![
            Ausgang::mit_grund("vag", Status::Fehler, "503".into()),
            Ausgang::neu("dora", Status::Geaendert),
        ]));
        let l = &b.laeufe[0];
        assert_eq!((l.geprueft, l.geaendert, l.zu_pruefen, l.fehler), (1, 1, 0, 1));
        assert_eq!(l.ergebnis, "Fehler");
        assert_eq!(b.regelwerke["vag"].bestaetigt.as_deref(), Some("2027-01-04T02:00:00Z"));
        assert_eq!(b.regelwerke["vag"].grund.as_deref(), Some("503"));
        assert_eq!(b.regelwerke["dora"].bestaetigt.as_deref(), Some("2027-01-11T02:00:00Z"));
        assert_eq!(
            l.kurz(),
            "2027-01-11: 1 geprueft, 1 geaendert (dora), 0 zu pruefen, 1 Fehler (vag)"
        );

        // Ein Einzelabruf laesst die uebrigen Regelwerke stehen, ein voller raeumt auf.
        b.eintragen(lauf("2027-01-12T02:00:00Z", "vag", vec![Ausgang::neu("vag", Status::Unveraendert)]));
        assert_eq!(b.regelwerke.len(), 2);
        b.eintragen(lauf("2027-01-18T02:00:00Z", "alle", vec![Ausgang::neu("vag", Status::Unveraendert)]));
        assert_eq!(b.regelwerke.len(), 1);
    }

    #[test]
    fn protokoll_bleibt_begrenzt_und_neueste_zuerst() {
        let mut b = Laufbuch::default();
        for i in 0..LAEUFE_MAX + 5 {
            b.eintragen(lauf(&format!("lauf-{i}"), "alle", vec![]));
        }
        assert_eq!(b.laeufe.len(), LAEUFE_MAX);
        assert_eq!(b.laeufe[0].start, format!("lauf-{}", LAEUFE_MAX + 4));
    }

    #[test]
    fn verworfener_lauf_behauptet_keine_uebernahme() {
        let mut b = Laufbuch::default();
        b.eintragen(lauf("2027-01-04T02:00:00Z", "alle", vec![
            Ausgang::neu("vag", Status::Unveraendert),
            Ausgang::neu("dora", Status::Unveraendert),
        ]));
        b.eintragen(lauf("2027-01-11T02:00:00Z", "alle", vec![
            Ausgang::neu("vag", Status::Geaendert),
            Ausgang::neu("dora", Status::Unveraendert),
        ]));
        assert!(b.verwerfen("Bestandspruefung fehlgeschlagen"));
        let l = &b.laeufe[0];
        assert_eq!((l.geaendert, l.zu_pruefen, l.ergebnis.as_str()), (0, 1, "zu pruefen"));
        assert_eq!(b.regelwerke["vag"].status, Status::ZuPruefen);
        assert_eq!(b.regelwerke["vag"].bestaetigt.as_deref(), Some("2027-01-04T02:00:00Z"));
        assert_eq!(b.regelwerke["dora"].bestaetigt.as_deref(), Some("2027-01-11T02:00:00Z"));
        assert!(!Laufbuch::default().verwerfen("nichts da"));
    }

    #[test]
    fn faellig_einmal_je_berliner_kalenderwoche() {
        let mut b = Laufbuch::default();
        assert!(b.faellig(utc(2027, 1, 4, 2)), "ohne Protokoll faellig");
        // Montag, 04.01.2027, stark verspaetet um 22 Uhr UTC gelaufen.
        b.eintragen(lauf("2027-01-04T22:00:00Z", "alle", vec![Ausgang::neu("vag", Status::Unveraendert)]));
        assert!(!b.faellig(utc(2027, 1, 6, 2)), "Mittwoch: erledigt");
        assert!(!b.faellig(utc(2027, 1, 8, 2)), "Freitag: erledigt");
        assert!(b.faellig(utc(2027, 1, 11, 2)), "naechster Montag");
        // Sonntag 23:30 UTC ist in Berlin schon Montag.
        assert!(b.faellig(Utc.with_ymd_and_hms(2027, 1, 10, 23, 30, 0).unwrap()));
    }

    #[test]
    fn ausfall_wird_nachgeholt_bremse_nicht() {
        let mut b = Laufbuch::default();
        b.eintragen(lauf("2027-01-04T02:00:00Z", "alle", vec![
            Ausgang::mit_grund("vag", Status::Fehler, "503".into()),
        ]));
        assert!(b.faellig(utc(2027, 1, 6, 2)), "nach einem Ausfall zweiter Versuch");
        b.eintragen(lauf("2027-01-06T02:00:00Z", "vag", vec![Ausgang::neu("vag", Status::Unveraendert)]));
        assert!(b.faellig(utc(2027, 1, 8, 2)), "ein Einzelabruf ersetzt den vollen Lauf nicht");
        b.eintragen(lauf("2027-01-08T02:00:00Z", "alle", vec![
            Ausgang::mit_grund("vag", Status::ZuPruefen, "Bremse".into()),
        ]));
        assert!(!b.faellig(utc(2027, 1, 9, 2)));
    }

    #[test]
    fn jahreswechsel_trennt_keine_woche() {
        let mut b = Laufbuch::default();
        // Montag 28.12.2026 und Samstag 02.01.2027 liegen in derselben Kalenderwoche 53.
        b.eintragen(lauf("2026-12-28T02:00:00Z", "alle", vec![]));
        assert!(!b.faellig(utc(2027, 1, 2, 2)));
        assert!(b.faellig(utc(2027, 1, 4, 2)));
    }
}
