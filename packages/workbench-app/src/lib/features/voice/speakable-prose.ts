/**
 * Plain prose for read aloud: emoji dropped, bare URLs said as their host,
 * and symbols, abbreviations, units and ISO dates said as words, because the
 * speech engine reads characters it does not know literally or not at all.
 */

const EMOJI =
  /(?:\p{Extended_Pictographic}|\p{Regional_Indicator}|[\u{1F3FB}-\u{1F3FF}]|\uFE0F|\u200D|\u20E3)/gu;

const BARE_URL = /\b(?:https?:\/\/|www\.)[^\s<>()]+[^\s<>().,;:!?'"]/gi;

const SYMBOL_WORDS: readonly [RegExp, string][] = [
  [/\s*(?:->|=>|→|⇒)\s*/g, " to "],
  [/\s*(?:>=|≥)\s*/g, " at least "],
  [/\s*(?:<=|≤)\s*/g, " at most "],
  [/\s*(?:!==|!=|≠)\s*/g, " not equal to "],
  [/\s*&&\s*/g, " and "],
  [/\s*\|\|\s*/g, " or "],
  [/\s*={2,3}\s*/g, " equals "],
  // "[V] = verified" defines a term; "x = 5", "a+b=c" state a value.
  [/\s+=\s+(?=(?:true|false|null|none|\d|\w\b))/gi, " equals "],
  [/\s+=\s+(?=\p{L})/gu, " means "],
  [/(?<=\w)=(?=\w)/g, " equals "],
  // A colon is a pause, and "10:30" a time; these two lose words otherwise.
  [/\b([A-Za-z][\w.-]*):(\d{2,5})\b/g, "$1 port $2"],
  [/(?<![\d:])(\d+):(\d)(?![\d:])/g, "$1 to $2"],
  // A middle dot separates items: "a · b · c".
  [/\s*·\s*/g, ", "],
  [/(?<![\w~])[~≈](?=\s?\d)/g, "about "],
  [/±\s?(?=\d)/g, "plus or minus "],
  [/(?<=\d)\s*\+\s*(?=\d)/g, " plus "],
  [/(?<=\d)\s*×\s*(?=\d)/g, " times "],
  [/§\s?(?=\d)/g, "section "],
  [/(?<![\w&])#(?=\d)/g, "number "],
];

/** Abbreviations said in full; the dots would also end a sentence. */
const ABBREVIATIONS: readonly [RegExp, string][] = [
  [/\be\.g\.(?=[\s,)]|$)/gi, "for example"],
  [/\bi\.e\.(?=[\s,)]|$)/gi, "that is"],
  [/\betc\.(?=[\s,)])/gi, "and so on"],
  [/\bvs\.?(?=\s)/gi, "versus"],
  [/\bchars\b/g, "characters"],
];

/** Units said in full after a number: "300 km/h" → "300 kilometres per hour". */
const UNITS: Record<string, string> = {
  "km/h": "kilometres per hour",
  mph: "miles per hour",
  ms: "milliseconds",
  KB: "kilobytes",
  MB: "megabytes",
  GB: "gigabytes",
  TB: "terabytes",
  KiB: "kibibytes",
  MiB: "mebibytes",
  GiB: "gibibytes",
  "%": "percent",
  "°C": "degrees Celsius",
  "°F": "degrees Fahrenheit",
};
const NUMBER_WITH_UNIT =
  /(\d+(?:[.,]\d+)?)\s?(km\/h|mph|ms|KB|MB|GB|TB|KiB|MiB|GiB|%|°C|°F)(?![\w/])/g;

/**
 * "10 K", "15.9K chars" → thousand. Written together ("4K") only before a
 * counted noun, so "4K video" keeps its K.
 */
const THOUSANDS =
  /(\d+(?:\.\d+)?)(?:\s[Kk](?![\w/])|[Kk](?=\s+(?:characters|chars|tokens|lines|items|rows|files|words|requests|users)\b))/g;

const MONTHS = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];
const ISO_DATE = /\b(\d{4})-(\d{2})-(\d{2})\b/g;

/**
 * Acronyms said as a word that the pronunciation step spells out instead.
 * Others are left in capitals: it knows many (SQL, GUI, ASCII) and spells
 * the rest.
 */
const ACRONYM_WORDS: Record<string, string> = {
  JSON: "Jason",
  YAML: "yam l",
  TOML: "Tom l",
  WASM: "was m",
  CORS: "cors",
  NaN: "nan",
};
const ACRONYM = new RegExp(
  `\\b(${Object.keys(ACRONYM_WORDS).join("|")})(s?)\\b`,
  "g",
);

/** Says the acronyms in `ACRONYM_WORDS` as words. */
export function sayAcronyms(text: string): string {
  return text.replace(
    ACRONYM,
    (_, acronym: string, plural: string) =>
      `${ACRONYM_WORDS[acronym]}${plural}`,
  );
}

/** `dryRun`, `quick_script` in prose: the pronunciation step merges them. */
const PROSE_IDENTIFIER =
  /\b(?:[a-z]{2,}(?:[A-Z][a-z]+)+|[a-z][a-z0-9]*(?:_[a-z0-9]+)+)\b/g;

/** Cleans plain prose: emoji dropped, symbols and bare URLs said as words. */
export function cleanProse(text: string): string {
  let next = text.replace(EMOJI, "");
  next = next.replace(PROSE_IDENTIFIER, (word) =>
    word
      .replace(/_/g, " ")
      .replace(/([a-z])([A-Z])/g, "$1 $2")
      .toLowerCase(),
  );
  next = next.replace(BARE_URL, (url) => {
    const host = urlHost(/^www\./i.test(url) ? `http://${url}` : url);
    return host ? `a link to ${host}` : "a link";
  });
  next = next.replace(ISO_DATE, (date, year: string, m: string, d: string) => {
    const month = MONTHS[Number(m) - 1];
    const day = Number(d);
    return month && day >= 1 && day <= 31 ? `${month} ${day}, ${year}` : date;
  });
  for (const [pattern, words] of [...SYMBOL_WORDS, ...ABBREVIATIONS])
    next = next.replace(pattern, words);
  next = next.replace(THOUSANDS, "$1 thousand");
  next = next.replace(
    NUMBER_WITH_UNIT,
    (_, amount: string, unit: string) => `${amount} ${UNITS[unit]}`,
  );
  return next;
}

export function urlHost(url: string): string | undefined {
  try {
    const host = new URL(url).hostname.replace(/^www\./, "");
    return host || undefined;
  } catch {
    return undefined;
  }
}
