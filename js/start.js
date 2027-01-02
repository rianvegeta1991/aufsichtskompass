// Startseite: Arbeitsfragen zuerst, dann Termine und Neues. Kennzahlen und Ausbaustand
// stehen seit v1.17 unter "Quellen & Betrieb".

import { el, leere, haenge, datum, titel, externURL } from './ui.js';
import * as daten from './daten.js';
import * as nutzer from './nutzer.js';
import * as news from './news.js';
import * as termine from './termine.js';

export async function zeigen(wurzel) {
  titel(null);
  const [k, ein, t, stand, texte] = await Promise.all([daten.katalog(), daten.einstiege(), termine.liste(), news.laufstand(), news.abrufstand(true)]);
  const nachId = new Map(k.regelwerke.map((r) => [r.id, r]));
  const name = (id) => (nachId.get(id) || {}).kurzname || id;

  const neues = el('section.karte', { 'aria-label': 'Neu' }, el('h2', 'Neu'), el('p.unterzeile', 'wird geladen …'));
  const lz = nutzer.lesezeichen();

  haenge(leere(wurzel),
    el('div.kopfzeile', el('div.wachs',
      el('h1', 'Was steht an?'),
      el('p.unterzeile', 'IT-Compliance für Versicherer unter Solvency II: Vorgaben finden, Fristen kennen, Änderungen mitbekommen.'))),
    stand, texte,
    el('nav.einstiege', { 'aria-label': 'Häufige Aufgaben' },
      (ein.einstiege || []).map((e) => el('a.karte.einstieg', { href: e.ziel },
        el('strong', e.titel), el('span', e.kurz)))),
    el('div.gitter.zwei', { style: 'margin-top:18px;align-items:start' },
      el('section.karte', { 'aria-label': 'Nächste Termine' },
        el('div.kartenkopf', el('h2', 'Nächste Termine'), el('a', { href: '#/termine' }, 'Alle Termine →')),
        el('ol.termine', t.kommend.slice(0, 4).map((x) => termine.zeile(x, name, true)))),
      neues),
    lz.length ? el('section.karte', { style: 'margin-top:18px' },
      el('div.kartenkopf', el('h2', 'Deine Lesezeichen'), el('a', { href: '#/lesezeichen' }, 'Alle →')),
      el('ul.schlicht', lz.slice(0, 6).map((l) => el('li', el('a', { href: `#/rw/${l.rw}/${l.pfad}` }, l.bez))))) : null);

  neuesLaden(neues, nachId, name).catch((e) => {
    console.error(e);
    leere(neues).append(el('h2', 'Neu'), el('p.unterzeile', 'Die Neuigkeiten ließen sich nicht laden.'));
  });
}

/** Textänderungen und Meldungen seit dem letzten Besuch, vorgefiltert auf die eigene Relevanz. */
async function neuesLaden(raum, nachId, name) {
  const vorher = nutzer.besuchVorher();
  const ab = vorher || new Date(Date.now() - 7 * 86400000).toISOString();
  const [ae, alle] = await Promise.all([daten.aenderungen(), news.neueste(400)]);
  const wichtig = (id) => nachId.has(id) && nutzer.relevanz(nachId.get(id)) === 'relevant';

  const modus = (id) => (nachId.get(id) || {}).modus;
  const geaendert = (ae.ereignisse || [])
    .filter((e) => e.art !== 'Erstaufnahme' && e.zeitpunkt > ab && wichtig(e.regelwerk)).reverse();
  // Eine überarbeitete eigene Zusammenfassung ist keine Rechtsänderung, der Wechsel auf die
  // konsolidierte Fassung auch nicht (`hinweis` am Ereignis).
  const eigene = geaendert.filter((e) => modus(e.regelwerk) === 'zusammenfassung');
  const umgestellt = geaendert.filter((e) => e.hinweis);
  const texte = geaendert.filter((e) => modus(e.regelwerk) !== 'zusammenfassung' && !e.hinweis);
  // ESMA liefert dieselbe Meldung mehrfach; gezeigt wird jede Überschrift einmal.
  const gesehen = new Set();
  const frisch = alle.filter((m) => m.gefunden > ab && !gesehen.has(m.titel) && gesehen.add(m.titel));
  const passend = frisch.filter((m) => (m.regelwerke || []).some(wichtig)).sort((a, b) => b.punkte - a.punkte);
  const rest = frisch.length - passend.length;

  haenge(leere(raum),
    el('div.kartenkopf', el('h2', vorher ? `Neu seit ${datum(vorher)}` : 'Neu in den letzten 7 Tagen'),
      el('a', { href: '#/newsfeed' }, 'Alle Meldungen →')),
    el('h3', `Geänderte Texte (${texte.length})`),
    texte.length ? el('ul.schlicht', texte.slice(0, 5).map((e) => el('li',
      el('a', { href: '#/aenderungen' }, name(e.regelwerk)),
      el('span.punktzahl', ` ${umfang(e)}`))))
      : el('p.unterzeile', 'Kein als relevant eingestuftes Regelwerk hat sich geändert.'),
    umgestellt.length ? el('p.unterzeile', 'Auf die konsolidierte Fassung umgestellt: ', el('a', { href: '#/aenderungen' }, umgestellt.map((e) => name(e.regelwerk)).join(', ')), '.') : null,
    eigene.length ? el('p.unterzeile', el('a', { href: '#/aenderungen' }, `${eigene.length} eigene ${eigene.length === 1 ? 'Zusammenfassung' : 'Zusammenfassungen'}`), ' überarbeitet.') : null,
    el('h3', `Meldungen zu deinen Regelwerken (${passend.length})`),
    passend.length ? el('ul.schlicht', passend.slice(0, 5).map((m) => el('li',
      externURL(m.url) ? el('a', { href: externURL(m.url), target: '_blank', rel: 'noopener noreferrer' }, m.titel, ' ↗') : m.titel,
      el('span.punktzahl', ` ${m.quelle_name} · ${news.zeitangabe(m)}`))))
      : el('p.unterzeile', 'Nichts Neues.'),
    rest > 0 ? el('p.unterzeile', { style: 'margin-top:8px' },
      `${rest} weitere ${rest === 1 ? 'Meldung betrifft' : 'Meldungen betreffen'} keines der als relevant eingestuften Regelwerke.`) : null);
}

export function umfang(e) {
  const teile = [['neu', e.neu], ['geändert', e.geaendert], ['entfallen', e.entfallen]]
    .filter(([, l]) => l && l.length).map(([w, l]) => `${l.length} ${w}`);
  return teile.join(', ') || 'ohne Angabe zum Umfang';
}
