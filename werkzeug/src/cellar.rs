//! Konnektor fuer EUR-Lex ueber **CELLAR**, das amtliche Content-Negotiation-Portal
//! des Amts fuer Veroeffentlichungen.
//!
//! Warum nicht die EUR-Lex-Weboberflaeche: `eur-lex.europa.eu/legal-content/...` liegt
//! hinter einer WAF, die automatisierte Abrufe mit HTTP 202 und leerem Koerper abweist
//! ("x-amzn-waf-action: challenge"). CELLAR liefert dieselben Fassungen sauber aus und
//! schickt `ETag` und `Last-Modified` mit - beides braucht die Change-Detection.
//!
//! Die ausgelieferte XHTML-Fassung ist ELI-strukturiert, deshalb haengt der Parser nicht
//! an der Optik, sondern an stabilen Kennungen:
//!
//! * `div.eli-subdivision#art_28` - Artikel 28
//! * `div.eli-title > p.oj-sti-art` - seine Ueberschrift
//! * `div#028.001` - dessen Absatz 1 (Kennung bleibt ueber Fassungen gleich)
//! * `p.oj-ti-section-1/2` - "KAPITEL II" bzw. "Abschnitt I" und der Titel dazu
//! * `div#rct_47` / `div#cit_3` - Erwaegungsgrund 47, Bezugsvermerk 3
//!
//! Listenpunkte stehen je Punkt in einer eigenen einzeiligen `table` (Marke | Text),
//! verschachtelte Punkte als Tabelle in der Textzelle.
//!
//! **Konsolidierte Fassungen** (CELEX `0....-JJJJMMTT`) tragen dieselben Kennungen an
//! Artikeln, Kapiteln und Anhaengen, aber anderes Markup im Inneren:
//!
//! * `p.title-article-norm`, `p.stitle-article-norm`, `p.title-division-1/2`, `p.title-annex-1/2`
//! * Absatz: `div.norm > span.no-parag` ("(1)") + `div.norm.inline-element`; weitere
//!   Unterabsaetze stehen als `p.norm` **hinter** diesem `div`
//! * Listenpunkt: `div.grid-list > div.grid-list-column-1/2`
//! * Aenderungsmarken `▼M6`, `►M10 ... ◄` und `—————` fuer gestrichenen Text
//!
//! Beide Formen laufen durch denselben `Fluss`. Seine Regel: **Unbekanntes wird betreten,
//! nicht uebersprungen.** Bis v1.15 wurden `div`-Huellen in Listenpunkten uebergangen -
//! genau dort stehen in Aenderungsakten die neu gefassten Absaetze und Artikel, und so ging
//! mehr als die Haelfte ihres Wortlauts verloren. Ob etwas fehlt, misst `messung.rs`.

use crate::modell::{Art, Block, Knoten, Punkt};
use anyhow::{Context, Result, bail};
use scraper::{ElementRef, Html, Node, Selector};
use std::collections::BTreeMap;

pub const BASIS: &str = "https://publications.europa.eu/resource/celex";
const KENNUNG: &str = "Aufsichtskompass/0.1 (private Lernanwendung)";

pub struct Abruf {
    /// Abgerufene Adresse - steht im Protokoll des Laufs und in Fehlermeldungen.
    #[allow(dead_code)]
    pub url: String,
    pub etag: Option<String>,
    pub stand: Option<String>,
    pub koerper: String,
}

/// Holt eine Sprachfassung. `etag` aus dem letzten Lauf mitgeben - antwortet die Quelle
/// mit 304, gibt es `Ok(None)` und der Volltext wird gar nicht uebertragen.
pub fn hole(
    leine: &crate::netz::Leine,
    celex: &str,
    sprache: &str,
    etag: Option<&str>,
) -> Result<Option<Abruf>> {
    let url = format!("{BASIS}/{celex}");
    let klient = leine.klient(KENNUNG, 180)?;
    let mut kopf = vec![("Accept", "application/xhtml+xml"), ("Accept-Language", sprache)];
    if let Some(e) = etag {
        kopf.push(("If-None-Match", e));
    }
    let antwort = leine
        .senden(&klient, &url, &kopf)
        .with_context(|| format!("Abruf {url} ({sprache})"))?;
    if antwort.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(None);
    }
    if !antwort.status().is_success() {
        bail!("{url} ({sprache}) antwortete mit {}", antwort.status());
    }
    let etag = kopfwert(antwort.headers(), "etag");
    let stand = kopfwert(antwort.headers(), "last-modified");
    let koerper = antwort.text()?;
    if koerper.len() < 5000 {
        bail!(
            "{url} ({sprache}) lieferte nur {} Zeichen - vermutlich abgewiesen",
            koerper.len()
        );
    }
    Ok(Some(Abruf { url, etag, stand, koerper }))
}

fn kopfwert(kopf: &reqwest::header::HeaderMap, name: &str) -> Option<String> {
    kopf.get(name)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
}

pub struct Geparst {
    pub knoten: Vec<Knoten>,
    pub texte: BTreeMap<String, Vec<Block>>,
}

/// Eine Sprachfassung, abgerufen, zerlegt und auf Vollstaendigkeit gemessen.
pub struct Ladung {
    pub etag: Option<String>,
    pub stand: Option<String>,
    pub geparst: Geparst,
    /// Uebernommener Anteil des Quelltextes (0 bis 1).
    pub anteil: f64,
}

/// Abruf, Parser und Vollstaendigkeitsmessung in einem Schritt. Fehlt zu viel Text, endet
/// der Abruf hier mit einem Fehler - der Bestand bleibt unberuehrt (siehe `messung.rs`).
/// `None`, wenn die Quelle "unveraendert" meldet.
pub fn lade(
    leine: &crate::netz::Leine,
    rw: &str,
    celex: &str,
    konsolidiert: Option<&str>,
    sprache: &str,
    etag: Option<&str>,
) -> Result<Option<Ladung>> {
    let kurz = if sprache == "eng" { "en" } else { "de" };
    let Some(a) = hole(leine, konsolidiert.unwrap_or(celex), sprache, etag)? else {
        return Ok(None);
    };
    let mut geparst = parse(&a.koerper)?;
    let mut anteil = crate::messung::bremse(rw, &a.koerper, kurz, &geparst)?;
    let mut stand = a.stand;
    if let Some(k) = konsolidiert {
        // Konsolidierte Texte fuehren weder Bezugsvermerke noch Erwaegungsgruende. Damit
        // `eg/47` erreichbar bleibt, kommen sie aus der Ursprungsfassung - so beschriftet.
        let ur = hole(leine, celex, sprache, None)?
            .with_context(|| format!("{celex} ({sprache}) nicht geliefert"))?;
        let ur_geparst = parse(&ur.koerper)?;
        anteil = anteil.min(crate::messung::bremse(rw, &ur.koerper, kurz, &ur_geparst)?);
        geparst = mit_praeambel(geparst, ur_geparst);
        // Stand ist der Stichtag der Konsolidierung, nicht die Dateizeit beim Amt.
        stand = stichtag(k).map(|d| format!("{d}T00:00:00Z"));
    }
    Ok(Some(Ladung { etag: a.etag, stand, geparst, anteil }))
}

/// Stellt die Praeambel der Ursprungsfassung vor einen konsolidierten Text.
fn mit_praeambel(mut neu: Geparst, ur: Geparst) -> Geparst {
    let hat_praeambel = neu.knoten.iter().any(|k| k.art == Art::Praeambel);
    if hat_praeambel {
        return neu;
    }
    let mut knoten: Vec<Knoten> =
        ur.knoten.into_iter().filter(|k| k.art == Art::Praeambel).collect();
    for k in &mut knoten {
        for (sprache, t) in k.titel.iter_mut() {
            t.push_str(if sprache == "en" { " (original version)" } else { " (Ursprungsfassung)" });
        }
    }
    knoten.append(&mut neu.knoten);
    neu.knoten = knoten;
    neu.texte.extend(
        ur.texte.into_iter().filter(|(id, _)| id.starts_with("rct_") || id.starts_with("cit_")),
    );
    neu
}

/// Stichtag einer konsolidierten Fassung: `02009L0138-20250117` -> 2025-01-17.
pub fn stichtag(celex: &str) -> Option<chrono::NaiveDate> {
    let (akt, datum) = celex.split_once('-')?;
    if !akt.starts_with('0') {
        return None;
    }
    chrono::NaiveDate::parse_from_str(datum, "%Y%m%d").ok()
}

/// Die am `heute` geltende konsolidierte Fassung und die naechste kuenftige. Eine Fassung,
/// deren Stichtag noch nicht erreicht ist, darf nie als geltendes Recht erscheinen.
pub fn geltende(liste: &[String], heute: chrono::NaiveDate) -> (Option<&str>, Option<&str>) {
    let mut mit_tag: Vec<(chrono::NaiveDate, &str)> =
        liste.iter().filter_map(|c| Some((stichtag(c)?, c.as_str()))).collect();
    mit_tag.sort();
    let grenze = mit_tag.partition_point(|(d, _)| *d <= heute);
    (
        grenze.checked_sub(1).map(|i| mit_tag[i].1),
        mit_tag.get(grenze).map(|(_, c)| *c),
    )
}

/// Pflichthinweis am Text einer konsolidierten Fassung.
pub fn konsolidierungshinweis(celex: &str, kuenftig: Option<&str>) -> String {
    let tag = |c: &str| stichtag(c).map(|d| d.format("%d.%m.%Y").to_string()).unwrap_or_default();
    let mut s = format!(
        "Konsolidierte Fassung mit Stand {} (CELEX {celex}). Konsolidierte Texte dienen der \
         Dokumentation und haben keine Rechtswirkung; verbindlich sind allein die im Amtsblatt \
         der EU veröffentlichten Rechtsakte. „—————“ steht für gestrichenen Text, die \
         Änderungsmarken der Quelle (▼M1) sind weggelassen. Bezugsvermerke und \
         Erwägungsgründe stammen aus der Ursprungsfassung.",
        tag(celex)
    );
    if let Some(k) = kuenftig {
        s.push_str(&format!(
            " Ab {} gilt eine geänderte Fassung (CELEX {k}), die hier noch nicht eingearbeitet ist.",
            tag(k)
        ));
    }
    s
}

/// Zerlegt eine Sprachfassung in Gliederungsbaum und Text je Fundstelle.
pub fn parse(html: &str) -> Result<Geparst> {
    let dok = Html::parse_document(html);
    let koerper = Selector::parse("body").unwrap();
    let body = dok
        .select(&koerper)
        .next()
        .context("XHTML ohne <body> - Quellstruktur hat sich geaendert")?;

    let mut lauf = Lauf::default();
    lauf.gehe(body);
    let mut knoten = lauf.fertig();
    if knoten.is_empty() {
        bail!("kein Strukturelement gefunden - Parser pruefen, Daten nicht ueberschreiben");
    }
    markiere_text(&mut knoten, &lauf.texte);
    Ok(Geparst { knoten, texte: lauf.texte })
}

fn markiere_text(kn: &mut [Knoten], texte: &BTreeMap<String, Vec<Block>>) {
    for k in kn {
        k.text = texte.contains_key(&k.id);
        markiere_text(&mut k.kinder, texte);
    }
}

// --------------------------------------------------------------------- Aufbau

#[derive(Default)]
struct Lauf {
    wurzel: Vec<Knoten>,
    bezug: Vec<Knoten>,
    erwaegung: Vec<Knoten>,
    /// Anhaenge stehen im Dokument nach dem verfuegenden Teil und kommen auch so in den Baum.
    anhaenge: Vec<Knoten>,
    /// Index des offenen Kapitels in `wurzel` und des offenen Abschnitts darin.
    kapitel: Option<usize>,
    abschnitt: Option<usize>,
    /// Index des offenen Unterabschnitts im Abschnitt.
    unter: Option<usize>,
    /// Der naechste Abschnittstitel gehoert zum zuletzt geoeffneten Gliederungsknoten.
    titel_offen: bool,
    texte: BTreeMap<String, Vec<Block>>,
}

impl Lauf {
    fn fertig(&mut self) -> Vec<Knoten> {
        let mut alles = Vec::new();
        if !self.bezug.is_empty() {
            alles.push(Knoten {
                id: "bezug".into(),
                art: Art::Praeambel,
                nummer: None,
                bez: None,
                titel: paar("Bezugsvermerke", "Citations"),
                pfad: Some("bezug".into()),
                text: false,
                kinder: std::mem::take(&mut self.bezug),
            });
        }
        if !self.erwaegung.is_empty() {
            alles.push(Knoten {
                id: "eg".into(),
                art: Art::Praeambel,
                nummer: None,
                bez: None,
                titel: paar("Erwägungsgründe", "Recitals"),
                pfad: Some("eg".into()),
                text: false,
                kinder: std::mem::take(&mut self.erwaegung),
            });
        }
        alles.append(&mut self.wurzel);
        alles.append(&mut self.anhaenge);
        alles
    }

    fn gehe(&mut self, el: ElementRef) {
        for kind in el.children() {
            let Some(k) = ElementRef::wrap(kind) else {
                continue;
            };
            let klasse = k.value().attr("class").unwrap_or("");
            let id = k.value().attr("id").unwrap_or("");
            match k.value().name() {
                "p" if klasse.contains("oj-ti-section-1") || klasse.contains("title-division-1") => {
                    self.abschnitts_kopf(&reintext(k));
                    continue;
                }
                "p" if klasse.contains("oj-ti-section-2") || klasse.contains("title-division-2") => {
                    self.abschnitts_titel(&reintext(k));
                    continue;
                }
                // Anhang: `div.eli-container#anx_III`. Nur oberste Anhaenge (ohne Punkt in
                // der Kennung); Unterteile liegen innerhalb und gehoeren zum Anhang.
                "div" if id.starts_with("anx_") && !id[4..].contains('.') => {
                    self.anhang(k, &id[4..]);
                    continue;
                }
                "div" if klasse.contains("eli-subdivision") => {
                    if let Some(n) = id.strip_prefix("art_") {
                        self.artikel(k, n);
                        continue;
                    }
                    if let Some(n) = id.strip_prefix("rct_") {
                        let kn = self.einzeiler(k, n, Art::Erwaegungsgrund, "eg");
                        self.erwaegung.push(kn);
                        continue;
                    }
                    if let Some(n) = id.strip_prefix("cit_") {
                        let kn = self.einzeiler(k, n, Art::Bezugsvermerk, "bezug");
                        self.bezug.push(kn);
                        continue;
                    }
                }
                _ => {}
            }
            self.gehe(k);
        }
    }

    /// "KAPITEL II" / "Abschnitt I" / "CHAPTER II" / "SECTION I"
    fn abschnitts_kopf(&mut self, roh: &str) {
        let Some((art, nummer)) = zerlege_kopf(roh) else {
            return;
        };
        if art == Art::Abschnitt && roh.trim().to_lowercase().starts_with("unter") {
            // "Unterabschnitt 1": gleiche Art, aber eine Ebene tiefer und mit der
            // Beschriftung der Quelle.
            let (Some(kap), Some(abs)) = (self.kapitel, self.abschnitt) else { return };
            let eltern = &mut self.wurzel[kap].kinder[abs];
            eltern.kinder.push(Knoten {
                id: format!("{}_unter_{nummer}", eltern.id),
                art,
                bez: Some(format!("Unterabschnitt {nummer}")),
                pfad: Some(format!("{}/unter/{nummer}", eltern.pfad.clone().unwrap_or_default())),
                nummer: Some(nummer),
                titel: BTreeMap::new(),
                text: false,
                kinder: Vec::new(),
            });
            self.unter = Some(eltern.kinder.len() - 1);
        } else if art == Art::Abschnitt {
            let Some(kap) = self.kapitel else { return };
            let pfad = format!(
                "{}/abschnitt/{}",
                self.wurzel[kap].pfad.clone().unwrap_or_default(),
                nummer
            );
            let kap_id = self.wurzel[kap].id.clone();
            self.wurzel[kap].kinder.push(Knoten {
                id: format!("{kap_id}_abschnitt_{nummer}"),
                art,
                nummer: Some(nummer),
                bez: None,
                titel: BTreeMap::new(),
                pfad: Some(pfad),
                text: false,
                kinder: Vec::new(),
            });
            self.abschnitt = Some(self.wurzel[kap].kinder.len() - 1);
            self.unter = None;
        } else {
            self.wurzel.push(Knoten {
                id: format!("kap_{nummer}"),
                art,
                nummer: Some(nummer.clone()),
                bez: None,
                titel: BTreeMap::new(),
                pfad: Some(format!("kap/{nummer}")),
                text: false,
                kinder: Vec::new(),
            });
            self.kapitel = Some(self.wurzel.len() - 1);
            self.abschnitt = None;
            self.unter = None;
        }
        self.titel_offen = true;
    }

    fn abschnitts_titel(&mut self, titel: &str) {
        if !std::mem::take(&mut self.titel_offen) {
            return;
        }
        if let Some(ziel) = self.offener_knoten() {
            ziel.titel.insert("de".into(), titel.to_string());
        }
    }

    /// Tiefster offener Gliederungsknoten - dort haengen Titel und Artikel.
    fn offener_knoten(&mut self) -> Option<&mut Knoten> {
        let mut k = &mut self.wurzel[self.kapitel?];
        for i in [self.abschnitt, self.unter].into_iter().flatten() {
            k = &mut k.kinder[i];
        }
        Some(k)
    }

    /// Erwaegungsgrund oder Bezugsvermerk: ein Block Text, Nummer steht in der Kennung.
    fn einzeiler(&mut self, el: ElementRef, nummer: &str, art: Art, pfad: &str) -> Knoten {
        let id = match art {
            Art::Erwaegungsgrund => format!("rct_{nummer}"),
            _ => format!("cit_{nummer}"),
        };
        let mut bloecke = bloecke_von(el);
        // Erwaegungsgruende beginnen mit "(47) " - die Nummer steht schon in der Kennung.
        if let Some(Block::P { t }) = bloecke.first_mut() {
            *t = marke_weg(t);
        }
        if !bloecke.is_empty() {
            self.texte.insert(id.clone(), bloecke);
        }
        Knoten {
            id,
            art,
            nummer: Some(nummer.to_string()),
            bez: None,
            titel: BTreeMap::new(),
            pfad: Some(format!("{pfad}/{nummer}")),
            text: false,
            kinder: Vec::new(),
        }
    }

    /// Ein Anhang als eine Fundstelle: Kopfzeile ("ANHANG III") und Titel stehen als
    /// `p.oj-doc-ti`, danach Absaetze und Tabellen - bei Anhaengen auch echte,
    /// mehrzeilige Tabellen (Meldeformulare, Vorlagen), die nicht verloren gehen duerfen.
    fn anhang(&mut self, el: ElementRef, kennung: &str) {
        let mut zeilen: Vec<String> = Vec::new();
        for kind in el.children().filter_map(ElementRef::wrap) {
            let klasse = kind.value().attr("class").unwrap_or("");
            if kind.value().name() == "p" && ist_anhangtitel(klasse) {
                let t = reintext(kind);
                if !t.is_empty() {
                    zeilen.push(t);
                }
            }
        }
        // Erste Zeile: "ANHANG III" bzw. "ANNEX III" - die Nummer steht dahinter.
        let kopf = zeilen.first().cloned().unwrap_or_default();
        let nummer = kopf
            .split_once(' ')
            .map(|(_, n)| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| kennung.to_string());
        let titel = zeilen.iter().skip(1).cloned().collect::<Vec<_>>().join(" ");

        let id = format!("anx_{kennung}");
        let bloecke = bloecke_von(el);
        if !bloecke.is_empty() {
            self.texte.insert(id.clone(), bloecke);
        }
        let mut t = BTreeMap::new();
        if !titel.is_empty() {
            t.insert("de".to_string(), titel);
        }
        self.anhaenge.push(Knoten {
            id,
            art: Art::Anhang,
            nummer: Some(nummer.clone()),
            bez: None,
            titel: t,
            pfad: Some(format!("anh/{nummer}")),
            text: false,
            kinder: Vec::new(),
        });
    }

    fn artikel(&mut self, el: ElementRef, nummer_roh: &str) {
        let nummer = nummer_roh.trim().to_string();
        let id = format!("art_{nummer}");
        let mut titel = BTreeMap::new();
        if let Some(t) = artikeltitel(el) {
            titel.insert("de".into(), t);
        }

        // Alles, was unmittelbar im Artikel steht, gehoert zu einer Fundstelle: Inhalt vor
        // dem ersten Absatz zum Artikel selbst, Inhalt danach zum zuletzt begonnenen Absatz
        // (konsolidierte Fassungen haengen Unterabsaetze als `p.norm` hinter den Absatz).
        let mut eigen = Fluss::default();
        let mut absaetze: Vec<(String, String, Fluss)> = Vec::new();
        for kind in el.children() {
            if let Some(k) = ElementRef::wrap(kind) {
                let klasse = k.value().attr("class").unwrap_or("");
                if ist_artikelkopf(klasse) || klasse.contains("eli-title") {
                    continue;
                }
                if let Some((kid, nr, fluss)) = absatz_von(k, &nummer)
                    && !absaetze.iter().any(|(i, n, _)| *i == kid || *n == nr) {
                        absaetze.push((kid, nr, fluss));
                        continue;
                    }
            }
            let ziel = match absaetze.last_mut() {
                Some((_, _, f)) => f,
                None => &mut eigen,
            };
            ziel.knoten(kind, true);
        }

        let bloecke = eigen.fertig();
        if !bloecke.is_empty() {
            self.texte.insert(id.clone(), bloecke);
        }
        let mut kinder = Vec::new();
        for (kid, nr, fluss) in absaetze {
            let bloecke = fluss.fertig();
            if !bloecke.is_empty() {
                self.texte.insert(kid.clone(), bloecke);
            }
            kinder.push(Knoten {
                id: kid,
                art: Art::Absatz,
                pfad: Some(format!("art/{nummer}/abs/{nr}")),
                nummer: Some(nr),
                bez: None,
                titel: BTreeMap::new(),
                text: false,
                kinder: Vec::new(),
            });
        }

        let knoten = Knoten {
            id,
            art: Art::Artikel,
            nummer: Some(nummer.clone()),
            bez: None,
            titel,
            pfad: Some(format!("art/{nummer}")),
            text: false,
            kinder,
        };
        match self.offener_knoten() {
            Some(k) => k.kinder.push(knoten),
            None => self.wurzel.push(knoten),
        }
    }
}

// ------------------------------------------------------------------ Textteile

/// Bloecke eines Containers (Erwaegungsgrund, Anhang ...) in Dokumentreihenfolge.
fn bloecke_von(el: ElementRef) -> Vec<Block> {
    let mut f = Fluss::default();
    for kind in el.children() {
        let titel = ElementRef::wrap(kind).is_some_and(|k| {
            let klasse = k.value().attr("class").unwrap_or("");
            ist_anhangtitel(klasse) || ist_artikelkopf(klasse)
        });
        if !titel {
            f.knoten(kind, true);
        }
    }
    f.fertig()
}

/// Titelzeilen eines Anhangs - sie stehen im Knoten, nicht im Text.
fn ist_anhangtitel(klasse: &str) -> bool {
    klasse.contains("oj-doc-ti") || klasse.contains("title-annex-")
}

/// "Artikel 6" und die Artikelueberschrift - ebenfalls Sache des Knotens.
fn ist_artikelkopf(klasse: &str) -> bool {
    ["oj-ti-art", "oj-sti-art", "title-article-norm"].iter().any(|k| klasse.contains(k))
}

/// Ueberschrift des Artikels selbst. Nicht per Selektor ueber den ganzen Artikel suchen:
/// Aenderungsakte zitieren ganze Artikel samt deren Ueberschriften.
fn artikeltitel(el: ElementRef) -> Option<String> {
    let ist_titel = |k: &ElementRef| {
        let klasse = k.value().attr("class").unwrap_or("");
        klasse.contains("oj-sti-art") || klasse.contains("stitle-article-norm")
    };
    let mut zeilen: Vec<String> = Vec::new();
    for k in el.children().filter_map(ElementRef::wrap) {
        if ist_titel(&k) {
            zeilen.push(reintext(k));
        } else if k.value().attr("class").unwrap_or("").contains("eli-title") {
            zeilen.extend(k.children().filter_map(ElementRef::wrap).filter(ist_titel).map(reintext));
        }
    }
    let t = zeilen.join(" ").trim().to_string();
    (!t.is_empty()).then_some(t)
}

/// Ist das Element ein nummerierter Absatz **dieses** Artikels? Liefert Kennung, Nummer
/// und den Inhalt ohne Absatzmarke.
fn absatz_von(k: ElementRef, artikel: &str) -> Option<(String, String, Fluss)> {
    if k.value().name() != "div" {
        return None;
    }
    let kid = k.value().attr("id").unwrap_or("");
    if ist_absatz_kennung(kid) {
        // Amtsblattform: <div id="028.001">. Passt die Nummer nicht zum Artikel, ist es ein
        // zitierter Absatz eines anderen Rechtsakts ("erhaelt folgende Fassung: ...").
        let (vorn, hinten) = kid.split_once('.')?;
        if vorn.trim_start_matches('0') != artikel {
            return None;
        }
        let mut f = Fluss::default();
        f.kinder(k, true);
        let mut nr = None;
        f.abschliessen();
        if let Some((Block::P { t }, _)) = f.aus.first_mut()
            && let Some(n) = marke_lesen(t) {
                *t = marke_weg(t);
                nr = Some(n);
            }
        // Rueckfall: laufende Nummer aus der Kennung (028.003 -> 3)
        let nr = nr.unwrap_or_else(|| hinten.trim_start_matches('0').to_string());
        return Some((kid.to_string(), nr, f));
    }
    // Konsolidierte Form: <div class="norm"><span class="no-parag">(1)</span><div ...>
    let marke = k
        .children()
        .filter_map(ElementRef::wrap)
        .find(|m| m.value().attr("class").unwrap_or("").contains("no-parag"))?;
    let nr = marke_lesen(&format!("{} ", reintext(marke)))?;
    let mut f = Fluss::default();
    for kind in k.children().filter(|n| n.id() != marke.id()) {
        f.knoten(kind, true);
    }
    // Dieselbe Kennung wie im Amtsblatt ("028.001"), damit eine Aenderung als geaenderte
    // Fundstelle erscheint und nicht als entfallene und neue.
    Some((format!("{artikel:0>3}.{nr:0>3}"), nr, f))
}

/// Sammelt Text in Dokumentreihenfolge. Aufeinanderfolgende Listenpunkte werden zu
/// **einer** Liste zusammengezogen; loser Text (ohne `p`) wird ein eigener Absatz.
///
/// Der Merker je Block sagt, ob der Absatz unmittelbar im Container steht - in einem
/// Listenpunkt gehoert nur solcher Text zum Punkt selbst.
#[derive(Default)]
struct Fluss {
    aus: Vec<(Block, bool)>,
    liste: Vec<Punkt>,
    lose: String,
}

impl Fluss {
    fn kinder(&mut self, el: ElementRef, direkt: bool) {
        for kind in el.children() {
            self.knoten(kind, direkt);
        }
    }

    fn knoten(&mut self, kind: ego_tree::NodeRef<Node>, direkt: bool) {
        if let Node::Text(t) = kind.value() {
            self.lose.push_str(t);
            return;
        }
        let Some(k) = ElementRef::wrap(kind) else { return };
        let klasse = k.value().attr("class").unwrap_or("");
        let name = k.value().name();
        if ist_inline(name) {
            sammle_element(k, &mut self.lose);
            return;
        }
        // Absatzmarke und Text eines konsolidierten Absatzes stehen nebeneinander.
        let weiter = klasse.contains("inline-element");
        match name {
            "br" | "hr" | "col" | "colgroup" | "script" | "style" => self.lose.push(' '),
            "p" => {
                if !weiter {
                    self.lose_ab(direkt);
                }
                sammle(k, &mut self.lose);
                self.lose_ab(direkt && !ist_artikelkopf(klasse));
            }
            "table" => {
                self.lose_ab(direkt);
                self.tabelle(k);
            }
            "div" if klasse.contains("grid-list") && !klasse.contains("grid-list-column") => {
                self.lose_ab(direkt);
                self.rasterpunkt(k);
            }
            "div" if klasse.contains("oj-enumeration-spacing") => {
                self.lose_ab(direkt);
                self.nummernzeile(k);
            }
            _ => {
                if !weiter {
                    self.lose_ab(direkt);
                }
                // Unbekannte Huelle: hineingehen. Der konsolidierte Absatzrumpf ist Teil
                // des Containers, jede andere Huelle eine Ebene darunter.
                self.kinder(k, direkt && weiter);
                self.lose_ab(direkt && weiter);
            }
        }
    }

    /// Angesammelten losen Text als Absatz ablegen.
    fn lose_ab(&mut self, direkt: bool) {
        let t = normalisiere(&marken_weg(&std::mem::take(&mut self.lose)));
        if !t.is_empty() {
            self.liste_ab();
            self.aus.push((Block::P { t }, direkt));
        }
    }

    fn liste_ab(&mut self) {
        if !self.liste.is_empty() {
            self.aus.push((Block::Liste { p: std::mem::take(&mut self.liste) }, false));
        }
    }

    fn abschliessen(&mut self) {
        self.lose_ab(true);
        self.liste_ab();
    }

    fn fertig(mut self) -> Vec<Block> {
        self.abschliessen();
        self.aus.into_iter().map(|(b, _)| b).collect()
    }

    fn punkt(&mut self, m: String, (t, u): (String, Vec<Punkt>)) {
        if !t.is_empty() || !u.is_empty() {
            self.liste.push(Punkt { m, t, u });
        }
    }

    /// `div.grid-list`: Marke in der ersten, Inhalt in der zweiten Spalte.
    fn rasterpunkt(&mut self, k: ElementRef) {
        let spalten: Vec<ElementRef> = k.children().filter_map(ElementRef::wrap).collect();
        match spalten.as_slice() {
            [marke, inhalt] => self.punkt(reintext(*marke), zelle(*inhalt)),
            _ => self.punkt(String::new(), zelle(k)),
        }
    }

    /// Zeile aus Marke und Text: `<div class="oj-enumeration-spacing"><p>1. </p><p>Text</p></div>`
    fn nummernzeile(&mut self, k: ElementRef) {
        let (ganz, unter) = zelle(k);
        let marke = k.children().find_map(ElementRef::wrap).map(reintext).unwrap_or_default();
        match ganz.strip_prefix(&marke) {
            Some(rest) if ist_marke(&marke) && !rest.trim().is_empty() => {
                self.punkt(marke, (rest.trim().to_string(), unter));
            }
            _ => {
                if !ganz.is_empty() {
                    self.liste_ab();
                    self.aus.push((Block::P { t: ganz }, false));
                }
                self.liste.extend(unter);
            }
        }
    }

    /// Einzeilige Tabellen mit ein oder zwei Zellen sind Listenpunkte, alles andere echte
    /// Tabellen: jede Zeile ein Punkt ohne Marke, die Zellen mit " | " getrennt.
    fn tabelle(&mut self, t: ElementRef) {
        let zeilen: Vec<Vec<ElementRef>> = eigene_zeilen(t)
            .into_iter()
            .map(|tr| {
                tr.children()
                    .filter_map(ElementRef::wrap)
                    .filter(|z| matches!(z.value().name(), "td" | "th"))
                    .collect()
            })
            .collect();
        if let [zeile] = zeilen.as_slice() {
            match zeile.as_slice() {
                [] => return,
                [inhalt] => return self.punkt(String::new(), zelle(*inhalt)),
                [marke, inhalt] => return self.punkt(reintext(*marke), zelle(*inhalt)),
                _ => {}
            }
        }
        for zeile in zeilen {
            let mut zellen: Vec<(String, Vec<Punkt>)> = zeile
                .into_iter()
                .map(zelle)
                .filter(|(t, u)| !t.is_empty() || !u.is_empty())
                .collect();
            // Aufzaehlungen der letzten Zelle bleiben Unterpunkte; in den anderen Zellen
            // muessten sie hinter dem falschen Text stehen, dort werden sie ausgeschrieben.
            let unter = zellen.last_mut().map(|z| std::mem::take(&mut z.1)).unwrap_or_default();
            let text = zellen
                .into_iter()
                .map(|(t, u)| {
                    if u.is_empty() { t } else { format!("{t} {}", Block::Liste { p: u }.nur_text()) }
                })
                .map(|t| t.trim().to_string())
                .collect::<Vec<_>>()
                .join(" | ");
            self.punkt(String::new(), (text, unter));
        }
    }
}

/// Inhalt einer Tabellenzelle oder Rasterspalte: der Text des Punktes und was darunter
/// haengt. Nur die Absaetze am Anfang gehoeren zum Punkt selbst; alles Weitere (zitierte
/// Artikel, Listen, Unterabsaetze nach einer Liste) folgt als Unterpunkt in der Reihenfolge
/// der Quelle - ohne Marke, wo die Quelle keine hat.
fn zelle(el: ElementRef) -> (String, Vec<Punkt>) {
    let mut f = Fluss::default();
    f.kinder(el, true);
    f.abschliessen();
    let mut text: Vec<String> = Vec::new();
    let mut unter: Vec<Punkt> = Vec::new();
    for (block, direkt) in f.aus {
        match block {
            Block::P { t } if unter.is_empty() && (direkt || text.is_empty()) => text.push(t),
            Block::P { t } => unter.push(Punkt { m: String::new(), t, u: Vec::new() }),
            Block::Liste { p } => unter.extend(p),
        }
    }
    (text.join(" "), unter)
}

/// Kurze Aufzaehlungsmarke wie "1.", "a)", "(2)", "iii)".
fn ist_marke(t: &str) -> bool {
    t.chars().count() <= 6
        && (t.ends_with('.') || t.ends_with(')'))
        && t.chars().any(|c| c.is_alphanumeric())
}

/// Die eigenen Zeilen einer Tabelle (ohne die von verschachtelten Tabellen).
fn eigene_zeilen(t: ElementRef) -> Vec<ElementRef> {
    let mut aus = Vec::new();
    for kind in t.children().filter_map(ElementRef::wrap) {
        match kind.value().name() {
            "tr" => aus.push(kind),
            "tbody" | "thead" | "tfoot" => aus.extend(
                kind.children()
                    .filter_map(ElementRef::wrap)
                    .filter(|k| k.value().name() == "tr"),
            ),
            _ => {}
        }
    }
    aus
}

fn ist_inline(name: &str) -> bool {
    matches!(name, "span" | "a" | "b" | "i" | "em" | "strong" | "sub" | "sup" | "u" | "img")
}

/// Reiner Text eines Elements: Fussnotenzeichen und eingebettete Listen bleiben aussen vor.
fn reintext(el: ElementRef) -> String {
    let mut roh = String::new();
    sammle(el, &mut roh);
    normalisiere(&marken_weg(&roh))
}

/// Formeln liefert die Quelle nur als Bild. Ein stilles Loch im Satz ("errechnet sich wie
/// folgt: Dabei gilt ...") waere schlimmer als der Hinweis, dass hier etwas steht.
pub const BILDMARKE: &str = "[Formel oder Abbildung – in der Quelle nur als Bild]";

fn sammle(el: ElementRef, aus: &mut String) {
    for kind in el.children() {
        if let Node::Text(t) = kind.value() {
            aus.push_str(t);
        } else if let Some(k) = ElementRef::wrap(kind) {
            sammle_element(k, aus);
        }
    }
}

fn sammle_element(k: ElementRef, aus: &mut String) {
    let klasse = k.value().attr("class").unwrap_or("");
    // Hochgestellte Fussnotenzeichen "(1)" wuerden sonst mit Absatzmarken
    // verwechselt; Tabellen sind eigene Bloecke.
    if klasse.contains("oj-note") || k.value().name() == "table" {
        return;
    }
    if k.value().name() == "img" {
        aus.push(' ');
        aus.push_str(BILDMARKE);
        aus.push(' ');
        return;
    }
    // Fussnotenzeichen konsolidierter Fassungen: "(<a id="src.E0001">1</a>)" - samt Klammer.
    if k.value().attr("id").is_some_and(|i| i.starts_with("src.E")) {
        aus.push(FUSSNOTE);
        return;
    }
    sammle(k, aus);
}

/// Platzhalter fuer ein entferntes Fussnotenzeichen, den `marken_weg` samt Klammer tilgt.
const FUSSNOTE: char = '\u{1}';

/// Entfernt die Redaktionszeichen konsolidierter Fassungen: `▼M6`, `►M10 ... ◄` und
/// Fussnotenzeichen. Sie stammen vom Amt fuer Veroeffentlichungen, nicht aus dem Rechtstext,
/// und wuerden Verweise ("Artikel ►M9 77") und die Suche zerreissen.
pub fn marken_weg(s: &str) -> String {
    if !s.contains(['▼', '►', '◄', FUSSNOTE]) {
        return s.to_string();
    }
    static MUSTER: std::sync::LazyLock<[regex::Regex; 3]> = std::sync::LazyLock::new(|| {
        [
            regex::Regex::new(r"[▼►]\s*[A-Z]+\d*").unwrap(),
            regex::Regex::new("\\s*\\(?\\s*\u{1}\\s*\\)?").unwrap(),
            regex::Regex::new(r"\s*◄\s*([,;.:)“]?)").unwrap(),
        ]
    });
    let s = MUSTER[0].replace_all(s, " ");
    let s = MUSTER[1].replace_all(&s, "");
    MUSTER[2]
        .replace_all(&s, |m: &regex::Captures| if m[1].is_empty() { " ".into() } else { m[1].to_string() })
        .to_string()
}

pub fn normalisiere(s: &str) -> String {
    let mut aus = String::with_capacity(s.len());
    let mut leer = false;
    for c in s.chars() {
        // Geschuetzte und schmale Leerzeichen der Quelle gleichziehen.
        if c.is_whitespace() || c == '\u{a0}' || c == '\u{2009}' || c == '\u{202f}' {
            leer = true;
            continue;
        }
        if leer && !aus.is_empty() {
            aus.push(' ');
        }
        leer = false;
        aus.push(c);
    }
    aus.trim().to_string()
}

fn ist_absatz_kennung(id: &str) -> bool {
    let Some((a, b)) = id.split_once('.') else {
        return false;
    };
    !a.is_empty()
        && !b.is_empty()
        && a.chars().all(|c| c.is_ascii_digit())
        && b.chars().all(|c| c.is_ascii_digit())
}

/// Liest die fuehrende Absatzmarke. Die deutschen Fassungen schreiben "(1)",
/// die englischen "1." - beide Formen kommen vor und gehoeren nicht in den Text.
fn marke_lesen(t: &str) -> Option<String> {
    if let Some(rest) = t.strip_prefix('(') {
        let (innen, _) = rest.split_once(')')?;
        return ist_absatznummer(innen).then(|| innen.to_string());
    }
    // "1. Financial entities shall ..." - nur wenn danach ein Leerzeichen folgt,
    // damit Zahlen wie "1.000" oder Datumsangaben unangetastet bleiben.
    let (innen, rest) = t.split_once('.')?;
    if innen.len() > 3 || !ist_absatznummer(innen) {
        return None;
    }
    if !rest.starts_with(' ') {
        return None;
    }
    Some(innen.to_string())
}

/// "1", "12", "2a" - eingefuegte Absaetze tragen einen Buchstaben.
fn ist_absatznummer(s: &str) -> bool {
    let ziffern = s.trim_end_matches(|c: char| c.is_ascii_lowercase());
    !ziffern.is_empty()
        && s.len() <= 4
        && s.len() - ziffern.len() <= 1
        && ziffern.chars().all(|c| c.is_ascii_digit())
}

fn marke_weg(t: &str) -> String {
    if marke_lesen(t).is_none() {
        return t.to_string();
    }
    let trenner = if t.starts_with('(') { ')' } else { '.' };
    match t.split_once(trenner) {
        Some((_, rest)) => rest.trim_start().to_string(),
        None => t.to_string(),
    }
}

/// "KAPITEL II" -> (Kapitel, "II"); "Abschnitt I" -> (Abschnitt, "I").
/// Englische Fassung: "CHAPTER II", "SECTION I", "TITLE".
fn zerlege_kopf(roh: &str) -> Option<(Art, String)> {
    let roh = normalisiere(roh);
    let (wort, nummer) = roh.split_once(' ').unwrap_or((roh.as_str(), ""));
    let art = match wort.to_lowercase().as_str() {
        "kapitel" | "chapter" => Art::Kapitel,
        "abschnitt" | "section" | "unterabschnitt" | "subsection" => Art::Abschnitt,
        "titel" | "title" => Art::Teil,
        "anhang" | "annex" => Art::Anhang,
        _ => return None,
    };
    let nummer = nummer.trim().trim_end_matches(['.', ':']).to_string();
    if nummer.is_empty() {
        None
    } else {
        Some((art, nummer))
    }
}

fn paar(de: &str, en: &str) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    m.insert("de".into(), de.into());
    m.insert("en".into(), en.into());
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absatzmarken_beider_sprachen() {
        assert_eq!(marke_lesen("(1) Finanzunternehmen managen ..."), Some("1".into()));
        assert_eq!(marke_lesen("1. Financial entities shall ..."), Some("1".into()));
        assert_eq!(marke_lesen("12. Where a financial entity ..."), Some("12".into()));
        assert_eq!(marke_weg("(4) Vor Abschluss"), "Vor Abschluss");
        assert_eq!(marke_weg("4. Before entering"), "Before entering");
        // Kein Marker: Zahlen im Text bleiben stehen.
        assert_eq!(marke_lesen("1.000 Euro sind faellig"), None);
        assert_eq!(marke_lesen("Artikel 6 Absatz 1 gilt"), None);
        assert_eq!(marke_weg("1.000 Euro"), "1.000 Euro");
    }

    /// Ausschnitt in der Form, in der CELLAR ausliefert: Bezugsvermerk,
    /// Erwaegungsgrund, Kapitel mit Abschnitt, Artikel mit nummerierten
    /// Absaetzen und eine Aufzaehlung in der Tabellenform der Quelle.
    const AUSSCHNITT: &str = r#"<html><body>
      <div class="eli-subdivision" id="cit_1"><p class="oj-normal">gestützt auf den Vertrag …</p></div>
      <div class="eli-subdivision" id="rct_47"><p class="oj-normal">(47) Die Finanzunternehmen sollten …</p></div>
      <p class="oj-ti-section-1">KAPITEL II</p>
      <p class="oj-ti-section-2">IKT-Risikomanagement</p>
      <p class="oj-ti-section-1">Abschnitt I</p>
      <p class="oj-ti-section-2">Allgemeine Bestimmungen</p>
      <div class="eli-subdivision" id="art_6">
        <div class="eli-title"><p class="oj-ti-art">Artikel 6</p><p class="oj-sti-art">IKT-Risikomanagementrahmen</p></div>
        <div id="006.001"><p class="oj-normal">(1) Die Finanzunternehmen verfügen über einen Rahmen.</p></div>
        <div id="006.002">
          <p class="oj-normal">(2) Der Rahmen umfasst</p>
          <table><tr><td><p class="oj-normal">a)</p></td><td><p class="oj-normal">Strategien,</p></td></tr></table>
          <table><tr><td><p class="oj-normal">b)</p></td><td><p class="oj-normal">Verfahren.</p></td></tr></table>
        </div>
      </div>
      <div class="eli-subdivision" id="art_7">
        <div class="eli-title"><p class="oj-ti-art">Artikel 7</p><p class="oj-sti-art">IKT-Systeme</p></div>
        <p class="oj-normal">Die Finanzunternehmen verwenden angemessene Systeme.</p>
      </div>
    </body></html>"#;

    #[test]
    fn gliederung_aus_dem_ausschnitt() {
        let g = parse(AUSSCHNITT).unwrap();
        // Bezugsvermerke und Erwaegungsgruende stehen vorn, dann das Kapitel.
        let pfade: Vec<&str> =
            g.knoten.iter().map(|k| k.pfad.as_deref().unwrap_or("")).collect();
        assert_eq!(pfade, ["bezug", "eg", "kap/II"]);
        assert_eq!(g.knoten[0].kinder[0].pfad.as_deref(), Some("bezug/1"));
        assert_eq!(g.knoten[1].kinder[0].pfad.as_deref(), Some("eg/47"));

        let kapitel = &g.knoten[2];
        assert_eq!(kapitel.titel.get("de").map(String::as_str), Some("IKT-Risikomanagement"));
        // Abschnitt und Artikel haengen im Kapitel.
        let abschnitt = kapitel.kinder.iter().find(|k| k.art == Art::Abschnitt).unwrap();
        assert_eq!(abschnitt.pfad.as_deref(), Some("kap/II/abschnitt/I"));
        assert_eq!(abschnitt.titel.get("de").map(String::as_str), Some("Allgemeine Bestimmungen"));
    }

    #[test]
    fn artikel_absaetze_und_aufzaehlung() {
        let g = parse(AUSSCHNITT).unwrap();
        // Artikel 6 mit zwei Absaetzen - die Absatzmarke wandert in die Nummer.
        let a6 = g.texte.get("006.001").expect("Absatz 1 hat Text");
        assert_eq!(a6[0].nur_text(), "Die Finanzunternehmen verfügen über einen Rahmen.");
        let a6_2 = g.texte.get("006.002").unwrap();
        assert!(matches!(a6_2[1], Block::Liste { .. }), "die Tabellenform wird Liste");
        if let Block::Liste { p } = &a6_2[1] {
            assert_eq!(p.len(), 2);
            assert_eq!(p[0].m, "a)");
            assert_eq!(p[1].t, "Verfahren.");
        }

        // Artikel 7 hat keine nummerierten Absaetze - der Text haengt am Artikel.
        assert!(g.texte.contains_key("art_7"));
        assert!(!g.texte.contains_key("art_6"), "Artikel 6 traegt seinen Text in den Absaetzen");
    }

    /// Anhang wie bei CELLAR: Kopfzeile und Titel als `p.oj-doc-ti`, danach Text,
    /// eine verschachtelte Aufzaehlung und eine echte mehrzeilige Tabelle.
    const MIT_ANHANG: &str = r#"<html><body>
      <div class="eli-subdivision" id="art_1">
        <div class="eli-title"><p class="oj-ti-art">Artikel 1</p><p class="oj-sti-art">Gegenstand</p></div>
        <p class="oj-normal">Diese Verordnung regelt Folgendes.</p>
      </div>
      <div id="L_x.012701.fmx"><div class="eli-container" id="anx_III">
        <p class="oj-doc-ti">ANHANG III</p>
        <p class="oj-doc-ti">Hochrisiko-Systeme gemäß Artikel 6 Absatz 2</p>
        <p class="oj-normal">Als Hochrisiko-Systeme gelten die folgenden Bereiche:</p>
        <table><tbody><tr><td><p>1.</p></td><td><p>Biometrie:</p>
          <table><tbody><tr><td><p>a)</p></td><td><p>Fernidentifizierung.</p></td></tr></tbody></table>
        </td></tr></tbody></table>
        <table><tbody>
          <tr><td><p>Feld</p></td><td><p>Beschreibung</p></td></tr>
          <tr><td><p>LEI</p></td><td><p>Kennung des Unternehmens</p></td></tr>
          <tr><td><p>Rang</p></td><td><p>Rang des Dienstleisters</p></td></tr>
        </tbody></table>
      </div></div>
      <div class="eli-container" id="anx_IV"><p class="oj-doc-ti">ANHANG IV</p>
        <p class="oj-doc-ti">Technische Dokumentation</p><p class="oj-normal">Inhalt.</p></div>
    </body></html>"#;

    #[test]
    fn anhang_wird_fundstelle_mit_nummer_titel_und_deep_link() {
        let g = parse(MIT_ANHANG).unwrap();
        let pfade: Vec<&str> = g.knoten.iter().map(|k| k.pfad.as_deref().unwrap_or("")).collect();
        assert_eq!(pfade, ["art/1", "anh/III", "anh/IV"], "Anhaenge kommen nach den Artikeln");
        let a3 = &g.knoten[1];
        assert_eq!(a3.art, Art::Anhang);
        assert_eq!(a3.nummer.as_deref(), Some("III"));
        assert_eq!(
            a3.titel.get("de").map(String::as_str),
            Some("Hochrisiko-Systeme gemäß Artikel 6 Absatz 2")
        );
        assert!(a3.text, "der Anhang traegt Text");
        // Die Titelzeilen stehen im Knoten, nicht zusaetzlich im Text.
        let b = &g.texte["anx_III"];
        assert!(b[0].nur_text().starts_with("Als Hochrisiko-Systeme gelten"));
        assert!(!b.iter().any(|x| x.nur_text().contains("ANHANG III")));
    }

    #[test]
    fn mehrzeilige_tabellen_im_anhang_verlieren_keine_zeile() {
        let g = parse(MIT_ANHANG).unwrap();
        let b = &g.texte["anx_III"];
        let alle: Vec<String> = b
            .iter()
            .flat_map(|x| match x {
                Block::Liste { p } => p.iter().map(|q| format!("{} {}", q.m, q.t)).collect::<Vec<_>>(),
                Block::P { t } => vec![t.clone()],
            })
            .collect();
        // Die verschachtelte Aufzaehlung bleibt als Liste erhalten ...
        assert!(alle.iter().any(|z| z.contains("Biometrie")), "{alle:?}");
        // ... und alle drei Zeilen der echten Tabelle sind da, mit ihren Zellen.
        assert!(alle.iter().any(|z| z.trim() == "Feld | Beschreibung"), "{alle:?}");
        assert!(alle.iter().any(|z| z.trim() == "LEI | Kennung des Unternehmens"), "{alle:?}");
        assert!(alle.iter().any(|z| z.trim() == "Rang | Rang des Dienstleisters"), "{alle:?}");
    }

    /// Anhang, dessen Nummerierung in `div.oj-enumeration-spacing` steht (AI Act, Anhang VI),
    /// dazu eine zusaetzliche `div`-Huelle um einen Unterabschnitt.
    const ANHANG_OHNE_TABELLEN: &str = r#"<html><body>
      <div class="eli-subdivision" id="art_1"><div class="eli-title"><p class="oj-sti-art">Gegenstand</p></div>
        <p class="oj-normal">Text.</p></div>
      <div class="eli-container" id="anx_VI">
        <p class="oj-doc-ti">ANHANG VI</p>
        <p class="oj-doc-ti">Konformitätsbewertung auf der Grundlage einer internen Kontrolle</p>
        <div class="oj-enumeration-spacing"><p style="display: inline;">1. </p>
          <p style="display: inline;"><span>Das Verfahren ist das Verfahren gemäß den Nummern 2 bis 4.</span></p></div>
        <div class="oj-enumeration-spacing"><p style="display: inline;">2. </p>
          <p style="display: inline;"><span>Der Anbieter überprüft das Qualitätsmanagementsystem.</span></p></div>
        <p class="oj-ti-grseq-1">Teil B</p>
        <div class="unterabschnitt"><p class="oj-normal">Verschachtelter Absatz.</p></div>
      </div>
    </body></html>"#;

    #[test]
    fn anhang_mit_nummerierungszeilen_und_huellen_behaelt_seinen_text() {
        let g = parse(ANHANG_OHNE_TABELLEN).unwrap();
        let a = g.knoten.iter().find(|k| k.art == Art::Anhang).expect("Anhang VI");
        assert_eq!(a.pfad.as_deref(), Some("anh/VI"));
        assert!(a.text, "der Anhang traegt Text");
        let b = &g.texte["anx_VI"];
        let Block::Liste { p } = &b[0] else { panic!("zuerst die Nummerierung als Liste: {b:?}") };
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].m, "1.");
        assert!(p[0].t.starts_with("Das Verfahren ist"));
        assert_eq!(p[1].m, "2.");
        // Zwischenueberschrift und verschachtelter Absatz bleiben erhalten.
        let rest: Vec<String> = b[1..].iter().map(|x| x.nur_text()).collect();
        assert_eq!(rest, ["Teil B", "Verschachtelter Absatz."]);
    }

    #[test]
    fn aufzaehlungsmarken_werden_von_text_unterschieden() {
        assert!(ist_marke("1."));
        assert!(ist_marke("a)"));
        assert!(ist_marke("(2)"));
        assert!(ist_marke("iii)"));
        assert!(!ist_marke("Die Verfahren"));
        assert!(!ist_marke("."));
        assert!(!ist_marke("Einleitung."), "zu lang fuer eine Marke");
    }

    #[test]
    fn ohne_struktur_wird_abgebrochen_statt_geleert() {
        // Aendert die Quelle ihren Aufbau, darf der Parser nicht "nichts" liefern -
        // sonst wuerde ein Lauf den Bestand mit einer leeren Fassung ueberschreiben.
        assert!(parse("<html><body><p>Zugriff verweigert</p></body></html>").is_err());
        assert!(parse("kein HTML").is_err());
    }

    #[test]
    fn kopfzeilen_beider_sprachen() {
        assert_eq!(zerlege_kopf("KAPITEL II"), Some((Art::Kapitel, "II".into())));
        assert_eq!(zerlege_kopf("CHAPTER III"), Some((Art::Kapitel, "III".into())));
        assert_eq!(zerlege_kopf("Abschnitt I"), Some((Art::Abschnitt, "I".into())));
        assert_eq!(zerlege_kopf("SECTION II"), Some((Art::Abschnitt, "II".into())));
        assert_eq!(zerlege_kopf("ANHANG"), None, "ohne Nummer kein Knoten");
        assert_eq!(zerlege_kopf("Irgendwas X"), None);
    }

    /// Aenderungsakt in der Bauweise von CELLAR: Der neue Wortlaut steht in `div`-Huellen
    /// **innerhalb** der Listenpunkte, mit eigenen Kennungen und Artikelueberschriften.
    const AENDERUNGSAKT: &str = r#"<html><body><div class="eli-container">
      <div class="eli-subdivision" id="art_1">
        <p class="oj-ti-art">Artikel 1</p>
        <p class="oj-normal">Die Probeverordnung wird wie folgt geändert:</p>
        <table><tbody><tr><td><p class="oj-normal">1.</p></td><td>
          <p class="oj-normal">Folgender Artikel wird eingefügt:</p>
          <div id="004A">
            <p class="oj-ti-art">„Artikel 4a</p>
            <div class="eli-title"><p class="oj-sti-art">Zitierte Überschrift</p></div>
            <div id="004A.001">
              <p class="oj-normal">(1)   Zulässig ist es, sofern</p>
              <table><tbody><tr><td><p>a)</p></td><td><p>die erste Bedingung erfüllt ist und</p></td></tr></tbody></table>
              <table><tbody><tr><td><p>b)</p></td><td><p>die zweite Bedingung erfüllt ist.</p></td></tr></tbody></table>
              <p class="oj-normal">Der Schlusssatz steht nach der Liste.“</p>
            </div>
          </div>
        </td></tr></tbody></table>
        <table><tbody><tr><td><p class="oj-normal">2.</p></td><td>Zellentext ganz ohne Absatz.</td></tr></tbody></table>
      </div>
      <div class="eli-subdivision" id="art_2">
        <p class="oj-ti-art">Artikel 2</p>
        <div class="eli-title"><p class="oj-sti-art">Weitere Änderung</p></div>
        <p class="oj-normal">Artikel 17 erhält folgende Fassung:</p>
        <div id="017.001"><p class="oj-normal">„(1) Zitierter Absatz.“</p></div>
      </div>
      <div class="eli-subdivision" id="art_3">
        <p class="oj-ti-art">Artikel 3</p>
        <div id="003.001"><p class="oj-normal">(1) Der Betrag errechnet sich wie folgt:</p>
          <p><figure><img src="data:image/jpg;base64,AA" alt="Formula"/></figure></p>
          <table class="oj-table"><tbody>
            <tr><td><p>Stufe</p></td><td><p>Faktor</p></td><td><p>Hinweis</p></td></tr>
            <tr><td><p>eins</p></td><td><p>0,5</p></td><td><p>umfasst</p>
              <table><tbody><tr><td><p>i)</p></td><td><p>Unterpunkt in der Zelle</p></td></tr></tbody></table></td></tr>
          </tbody></table></div>
        <p class="oj-normal">Nachsatz ohne Nummer.</p>
      </div>
    </div></body></html>"#;

    #[test]
    fn aenderungsbefehle_behalten_den_zitierten_wortlaut() {
        let g = parse(AENDERUNGSAKT).unwrap();
        let ganz: Vec<String> = g.texte["art_1"].iter().map(Block::nur_text).collect();
        let ganz = ganz.join(" ");
        // Alles da, und in der Reihenfolge der Quelle.
        let mut ab = 0;
        for stelle in [
            "Folgender Artikel wird eingefügt:",
            "„Artikel 4a",
            "Zitierte Überschrift",
            "(1) Zulässig ist es, sofern",
            "a) die erste Bedingung",
            "b) die zweite Bedingung",
            "Der Schlusssatz steht nach der Liste.“",
            "2. Zellentext ganz ohne Absatz.",
        ] {
            let i = ganz[ab..].find(stelle).unwrap_or_else(|| panic!("'{stelle}' fehlt ab {ab}: {ganz}"));
            ab += i + stelle.len();
        }
        let m = crate::messung::messen(AENDERUNGSAKT, "de", &g.knoten, &g.texte);
        assert_eq!(m.fehlt, 0, "{:?}", m.proben);
    }

    #[test]
    fn zitierte_artikel_und_absaetze_werden_keine_eigenen_fundstellen() {
        let g = parse(AENDERUNGSAKT).unwrap();
        assert!(g.knoten[0].titel.is_empty(), "fremde Ueberschrift uebernommen: {:?}", g.knoten[0].titel);
        assert!(g.knoten[0].kinder.is_empty());
        // Artikel 2 zitiert Absatz 1 des Artikels 17 - das ist nicht art/2/abs/1.
        assert!(g.knoten[1].kinder.is_empty());
        assert!(g.texte["art_2"][1].nur_text().contains("Zitierter Absatz"));
    }

    #[test]
    fn formelbild_tabelle_und_nachsatz_gehen_nicht_verloren() {
        let g = parse(AENDERUNGSAKT).unwrap();
        let b: Vec<String> = g.texte["003.001"].iter().map(Block::nur_text).collect();
        assert_eq!(b[0], "Der Betrag errechnet sich wie folgt:");
        assert_eq!(b[1], BILDMARKE, "ein Bild hinterlaesst kein stilles Loch");
        assert_eq!(b[2], "Stufe | Faktor | Hinweis eins | 0,5 | umfasst i) Unterpunkt in der Zelle");
        assert_eq!(b[3], "Nachsatz ohne Nummer.");
    }

    /// Konsolidierte Fassung: anderes Markup, dieselben Kennungen an Artikel und Kapitel.
    const KONSOLIDIERT: &str = r##"<html><body>
      <p class="reference">09999L0001 — DE — 17.01.2025 — 013.001</p>
      <p class="disclaimer">Dieser Text dient lediglich zu Informationszwecken.</p>
      <div class="eli-container">
      <div class="eli-main-title"><p class="title-doc-first">RICHTLINIE ZUR PROBE</p></div>
      <div class="eli-subdivision" id="enc_1"><div id="cpt_I">
        <p class="title-division-1">KAPITEL I</p><p class="title-division-2"><span class="boldface">ALLGEMEINES</span></p>
        <p class="title-division-1">Abschnitt 2</p><p class="title-division-2">Ausnahmen</p>
        <p class="title-division-1">Unterabschnitt 1</p><p class="title-division-2">Schwellen</p>
        <div class="eli-subdivision" id="art_4">
          <p class="title-article-norm">Artikel 4</p>
          <div class="eli-title"><p class="stitle-article-norm">Ausnahme aufgrund des Volumens</p></div>
          <div class="norm"><span class="no-parag">(1)  </span><div class="norm inline-element">
            <p class="norm inline-element">Ausgenommen ist, wer alle Bedingungen erfüllt:</p>
            <div class="grid-container grid-list"><div class="list grid-list-column-1"><span>a) </span></div>
              <div class="grid-list-column-2"><p class="norm">höchstens <span><a href="#x"><span class="boldface">►M10</span></a></span> 5 400 000  EUR<span class="boldface"> ◄ </span>;</p></div></div>
            <div class="grid-container grid-list"><div class="list grid-list-column-1"><span>b) </span></div>
              <div class="grid-list-column-2"><p class="norm">Einrichtung nach der Verordnung (<a href="#E0001" id="src.E0001"><span class="superscript">1</span></a>) fällt.</p></div></div>
          </div></div>
          <p class="modref"><a href="#x">▼M6</a></p>
          <p class="norm">Ein neuer Unterabsatz zu Absatz 1.</p>
          <div class="norm"><span class="no-parag">(1a)  </span><div class="norm inline-element">Eingefügter Absatz ohne p.</div></div>
          <p class="modref"><a href="#x">▼M5</a> —————</p>
        </div>
        <div class="eli-subdivision" id="art_77a">
          <p class="title-article-norm">Artikel 77a</p>
          <p class="norm">Artikel ohne Absätze.</p>
        </div>
      </div></div>
      <div id="anx_II"><p class="title-annex-1">ANHANG II</p><p class="title-annex-2">Zweige</p>
        <p class="title-gr-seq-level-1">A. Einteilung</p>
        <div style="margin-left: 30pt"><p class="norm">1.<span> </span>Unfall</p></div></div>
      <p class="footnote"><a href="#src.E0001">(1)</a> Fußnotentext.</p>
      </div></body></html>"##;

    #[test]
    fn konsolidierte_fassung_bekommt_dieselben_pfade_wie_das_amtsblatt() {
        let g = parse(KONSOLIDIERT).unwrap();
        let kap = &g.knoten[0];
        assert_eq!(kap.pfad.as_deref(), Some("kap/I"));
        assert_eq!(kap.titel["de"], "ALLGEMEINES");
        let abschnitt = &kap.kinder[0];
        assert_eq!(abschnitt.pfad.as_deref(), Some("kap/I/abschnitt/2"));
        let unter = &abschnitt.kinder[0];
        assert_eq!(unter.pfad.as_deref(), Some("kap/I/abschnitt/2/unter/1"));
        assert_eq!(unter.bez.as_deref(), Some("Unterabschnitt 1"));
        assert_eq!(unter.titel["de"], "Schwellen");
        let a4 = &unter.kinder[0];
        assert_eq!(a4.titel["de"], "Ausnahme aufgrund des Volumens");
        let abs: Vec<(&str, &str)> =
            a4.kinder.iter().map(|k| (k.id.as_str(), k.pfad.as_deref().unwrap())).collect();
        // Kennung in der Form des Amtsblatts: nur so wird eine Aenderung als solche erkannt.
        assert_eq!(abs, [("004.001", "art/4/abs/1"), ("004.01a", "art/4/abs/1a")]);
        assert_eq!(unter.kinder[1].pfad.as_deref(), Some("art/77a"));
        assert_eq!(g.knoten[1].pfad.as_deref(), Some("anh/II"));
        assert_eq!(g.knoten[1].titel["de"], "Zweige");
    }

    #[test]
    fn konsolidierter_text_ohne_marken_aber_vollstaendig() {
        let g = parse(KONSOLIDIERT).unwrap();
        let b: Vec<String> = g.texte["004.001"].iter().map(Block::nur_text).collect();
        assert_eq!(b[0], "Ausgenommen ist, wer alle Bedingungen erfüllt:");
        assert_eq!(b[1], "a) höchstens 5 400 000 EUR; b) Einrichtung nach der Verordnung fällt.");
        assert_eq!(b[2], "Ein neuer Unterabsatz zu Absatz 1.", "gehoert zu Absatz 1, nicht zum Artikel");
        let b: Vec<String> = g.texte["004.01a"].iter().map(Block::nur_text).collect();
        assert_eq!(b, ["Eingefügter Absatz ohne p.", "—————"]);
        let b: Vec<String> = g.texte["anx_II"].iter().map(Block::nur_text).collect();
        assert_eq!(b, ["A. Einteilung", "1. Unfall"]);

        let m = crate::messung::messen(KONSOLIDIERT, "de", &g.knoten, &g.texte);
        assert_eq!(m.fehlt, 0, "{:?}", m.proben);
        assert!(m.ausgenommen["Aenderungsmarken"] > 0);
        assert!(m.ausgenommen["Fussnoten"] > 0);
    }

    #[test]
    fn praeambel_der_ursprungsfassung_wird_als_solche_beschriftet() {
        let g = mit_praeambel(parse(KONSOLIDIERT).unwrap(), parse(AUSSCHNITT).unwrap());
        assert_eq!(g.knoten[1].pfad.as_deref(), Some("eg"));
        assert_eq!(g.knoten[1].titel["de"], "Erwägungsgründe (Ursprungsfassung)");
        assert!(g.texte.contains_key("rct_47"));
        assert!(!g.texte.contains_key("art_7"), "Artikel kommen nur aus der konsolidierten Fassung");
    }

    #[test]
    fn kuenftige_fassung_gilt_erst_ab_ihrem_stichtag() {
        let tag = |j, m, t| chrono::NaiveDate::from_ymd_opt(j, m, t).unwrap();
        let liste = ["09999L0001-20270130".to_string(), "09999L0001-20250117".to_string()];
        assert_eq!(
            geltende(&liste, tag(2027, 1, 29)),
            (Some("09999L0001-20250117"), Some("09999L0001-20270130"))
        );
        assert_eq!(geltende(&liste, tag(2027, 1, 30)), (Some("09999L0001-20270130"), None));
        assert_eq!(geltende(&liste, tag(2024, 1, 1)), (None, Some("09999L0001-20250117")));
        assert_eq!(geltende(&[], tag(2027, 1, 1)), (None, None));
        assert_eq!(stichtag("32009L0138"), None, "Ursprungsfassung hat keinen Stichtag");

        let h = konsolidierungshinweis("09999L0001-20250117", Some("09999L0001-20270130"));
        assert!(h.contains("keine Rechtswirkung"), "{h}");
        assert!(h.contains("Stand 17.01.2025") && h.contains("Ab 30.01.2027"), "{h}");
    }

    #[test]
    fn eingefuegte_absaetze_tragen_buchstaben() {
        assert_eq!(marke_lesen("(1a) Abweichend"), Some("1a".into()));
        assert_eq!(marke_lesen("(ii) zweitens"), None);
        assert_eq!(marke_lesen("(a) erstens"), None);
        assert_eq!(marke_lesen("(2024) Jahreszahl"), Some("2024".into()), "wie bisher");
    }
}
