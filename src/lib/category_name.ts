import words from "./category_words.json";

/**
 * Category names are typed by people, in Indonesian or in English, and the app reads putra/putri,
 * beregu and the age group out of them. `canon` turns the English words into the Indonesian ones,
 * so that there is one set of rules to read a name with. A name without English words comes out as
 * it is, in capitals. Only for reading: never store or show the result.
 *
 * The words are in `category_words.json`, which the main program uses too (`category_name.rs`).
 */

const compile = (pattern: string) => new RegExp(pattern, "g");
const WEIGHTS = words.weights.map(([pattern, sign]) => ({ re: compile(pattern), sign }));
const WORDS = words.words.map(([pattern, word]) => ({ re: compile(pattern), word }));
const AGES = words.ages.map((a) => ({ re: compile(a.pattern), below: a.below }));
const AGE_UP_TO = words.ageUpTo as [number, string][];

/** The age group of people who are at most this old. "Under 21" and older stay as they are written. */
function ageGroup(oldest: number): string | undefined {
  return oldest < 4 ? undefined : AGE_UP_TO.find(([age]) => oldest <= age)?.[1];
}

/** Replaces the ages; `found` gets each one as it was written. */
function readAges(name: string, found?: string[]): string {
  for (const { re, below } of AGES) {
    name = name.replace(re, (written: string, age: string, kg?: string) => {
      const group = kg || (below && Number(age) === 21) ? undefined : ageGroup(Number(age) - below);
      if (group) found?.push(written);
      return group ?? written;
    });
  }
  return name;
}

const readWeights = (name: string) => WEIGHTS.reduce((s, { re, sign }) => s.replace(re, (_, kg: string) => `${sign}${kg} KG`), name.toUpperCase());

const known = new Map<string, string>();

export function canon(name: string | null | undefined): string {
  const raw = name ?? "";
  let out = known.get(raw);
  if (out === undefined) {
    out = readAges(WORDS.reduce((s, { re, word }) => s.replace(re, word), readWeights(raw)));
    if (known.size > 5000) known.clear();
    known.set(raw, out);
  }
  return out;
}

/** The age as it is written in an English name ("UNDER 14", "AGES 12-13"), if there is one. */
export function writtenAge(name: string): string | undefined {
  const found: string[] = [];
  readAges(readWeights(name), found);
  return found[0];
}

const INDONESIAN = /\b(PUTRA|PUTRI|BEREGU|PERORANGAN|CAMPURAN|USIA DINI|PEMULA|KADET)\b/;

/** Whether these names are written in English: names the app makes from them should be too. */
export function areEnglish(names: string[]): boolean {
  const upper = names.map((n) => n.toUpperCase());
  return upper.some((n) => canon(n) !== n) && !upper.some((n) => INDONESIAN.test(n));
}
