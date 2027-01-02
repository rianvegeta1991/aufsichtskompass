// Termine: Anwendungs- und Stichtage aus daten/termine.json. Früher zeigte der Zeitstrahl
// nur Abrufstände und "gilt seit" - dass Solvency II in vier Wochen neu gilt, stand nirgends.

import { el, leere, chip, datum, titel, exportknoepfe } from './ui.js';
import * as daten from './daten.js';

/** Ganze Tage bis zu einem Datum (0 = heute, negativ = vorbei), nach Ortszeit. */
export function tageBis(iso) {
  const [j, m, t] = iso.split('-').map(Number);
  const h = new Date();
  return Math.round((Date.UTC(j, m - 1, t) - Date.UTC(h.getFullYear(), h.getMonth(), h.getDate())) / 86400000);
}

export function resttext(iso) {
  const n = tageBis(iso);
  if (n === 0) return 'heute';
  if (n === 1) return 'morgen';
  if (n < 0) return `seit ${datum(iso)}`;
  if (n < 100) return `in ${n} Tagen`;
  const monate = Math.round(n / 30.44);
  return monate < 24 ? `in ${monate} Monaten` : `in ${Math.round(n / 365.25)} Jahren`;
}

export async function liste() {
  const d = await daten.termine();
  const alle = [...(d.termine || [])].sort((a, b) => a.datum.localeCompare(b.datum));
  return {
    hinweis: d.hinweis || '',
    kommend: alle.filter((t) => tageBis(t.datum) >= 0),
    vergangen: alle.filter((t) => tageBis(t.datum) < 0).reverse(),
  };
}

/** Eine Zeile; `knapp` lässt Folge und Beleg weg (Startseite, Themenseite). */
export function zeile(t, name, knapp = false) {
  const n = tageBis(t.datum);
  return el('li.termin', { dataset: { nah: n >= 0 && n <= 60 ? 'ja' : 'nein' } },
    el('div.termin-zeit', el('strong', datum(t.datum)), el('span', resttext(t.datum))),
    el('div.termin-text',
      el('a', { href: `#/rw/${t.rw}${t.pfad ? '/' + t.pfad : ''}` }, t.titel),
      knapp ? null : el('p', t.folge),
      knapp ? null : el('p.punktzahl', `${name(t.rw)} · Beleg: ${t.beleg} `,
        t.geprueft ? null : chip('ungeprüft', 'warn'))));
}

export async function zeigen(wurzel) {
  titel('Termine');
  const [d, k] = await Promise.all([liste(), daten.katalog()]);
  const name = (id) => (k.regelwerke.find((r) => r.id === id) || {}).kurzname || id;
  leere(wurzel).append(
    el('div.kopfzeile', el('div.wachs',
      el('h1', 'Termine'),
      el('p.unterzeile', d.hinweis))),
    el('h2', `Kommend (${d.kommend.length})`),
    d.kommend.length ? el('div.karte', el('ol.termine', d.kommend.map((t) => zeile(t, name))))
      : el('p.leer', 'Kein kommender Termin hinterlegt.'),
    el('h2', { style: 'margin-top:24px' }, `Bereits anwendbar (${d.vergangen.length})`),
    el('div.karte', el('ol.termine', d.vergangen.map((t) => zeile(t, name)))),
    el('div', { style: 'margin-top:14px' }, exportknoepfe('termine', ['Datum', 'Termin', 'Folge', 'Regelwerk', 'Beleg', 'geprüft'],
      () => [...d.kommend, ...d.vergangen].map((t) => [t.datum, t.titel, t.folge, name(t.rw), t.beleg, t.geprueft ? 'ja' : 'nein']))));
}
