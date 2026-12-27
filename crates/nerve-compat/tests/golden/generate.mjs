// Writes the expected values of the golden tests from Node itself.
//   node crates/nerve-compat/tests/golden/generate.mjs
// Run it with the Node major version the server used (24). The output is deterministic.
import { writeFileSync } from "node:fs";
import { StringDecoder } from "node:string_decoder";
import { getSystemErrorMap } from "node:util";

if (!process.version.startsWith("v24.")) throw new Error("Use Node 24");
process.env.TZ = "UTC";

let state = 0x9e3779b9;
/** xorshift32: the same cases on every run. */
const random = () => {
  state ^= state << 13;
  state ^= state >>> 17;
  state ^= state << 5;
  return (state >>> 0) / 2 ** 32;
};
const int = (n) => Math.floor(random() * n);
const pick = (list) => list[int(list.length)];
const many = (count, make) => Array.from({ length: count }, make);

const ALPHABETS = [
  "abcdefgxyzABCXYZ",
  "0123456789",
  " _-.,:;!?'\"()[]{}<>@*&#%+=$^`|~/\\",
  "\t\n\r\v\f\b\0\x1f\x7f\x85\xa0\u1680\u2000\u200a\u200b\u2028\u2029\u202f\u205f\u3000\ufeff",
  "äåöøéèêñçßæœẞİıǅ",
  "e\u0301\u0308\u030a\u0327a\u0323",
  "αβγΔΣσςабвгдЖאבגابتกขค",
  "中文漢字かなカナｱｲ한글가",
  "ﬁ①Ⅳ½²㍿ＡＢ１２",
  "\ue000\ufffd\uffff",
  "😀👨‍👩‍👧🇳🇴𝐀𐐀𝟘",
];
const chars = ALPHABETS.map((alphabet) => Array.from(alphabet));
const randomString = (max = 12) => {
  const favourite = int(chars.length);
  return many(int(max + 1), () =>
    pick(chars[random() < 0.6 ? favourite : int(chars.length)]),
  ).join("");
};
const wellFormed = (s) => s.toWellFormed();

const out = (name, data) =>
  writeFileSync(
    new URL(`${name}.golden`, import.meta.url),
    `${JSON.stringify(data)}\n`,
  );
const sign = (n) => Math.sign(n);

// --- UTF-16 ---
out(
  "utf16",
  many(1500, () => {
    const s = randomString(16);
    const start = int(41) - 20;
    const end = random() < 0.2 ? null : int(41) - 20;
    return [
      s,
      s.length,
      [...s].length,
      start,
      end,
      wellFormed(s.slice(start, end ?? undefined)),
    ];
  }),
);

// --- order ---
{
  const near = () => {
    const a = randomString(8);
    const points = Array.from(a);
    const at = int(points.length + 1);
    const b = pick([
      () => randomString(8),
      () => a.toUpperCase(),
      () => a.toLowerCase(),
      () => a.normalize("NFD"),
      () =>
        [
          ...points.slice(0, at),
          pick(chars[int(chars.length)]),
          ...points.slice(at + 1),
        ].join(""),
      () => points.slice(0, at).join(""),
      () => `${a}${int(200)}`,
    ])();
    return [wellFormed(a), wellFormed(b)];
  };
  const numeric = () => {
    const part = () =>
      pick([
        "a",
        "b",
        "v",
        "-",
        ".",
        " ",
        "0",
        "00",
        String(int(30)),
        String(int(100000)),
        "١٢",
        "１",
      ]);
    return many(2, () => many(int(5) + 1, part).join(""));
  };
  const variants = [
    undefined,
    { numeric: true },
    { sensitivity: "base" },
    { numeric: true, sensitivity: "base" },
  ];
  const collators = variants.map(
    (options) => new Intl.Collator("en-US", options),
  );
  const pairs = [...many(4000, near), ...many(1500, numeric)].map(([a, b]) => [
    a,
    b,
    sign(a < b ? -1 : a > b ? 1 : 0),
    ...collators.map((c) => sign(c.compare(a, b))),
  ]);
  const words = [
    ...new Set([
      ...many(1500, () => wellFormed(randomString(6))),
      ..."aAbBzZ0_19- .",
    ]),
  ];
  out("order", {
    pairs,
    words,
    sorted: [...words].sort((a, b) => a.localeCompare(b)),
  });
}

// --- whitespace, case and NFC: every code point ---
{
  const whitespace = [];
  const lower = [];
  const upper = [];
  const nfc = [];
  for (let cp = 0; cp <= 0x10ffff; cp++) {
    if (cp >= 0xd800 && cp <= 0xdfff) continue;
    const c = String.fromCodePoint(cp);
    if (c.trim() === "") whitespace.push(cp);
    if (c.toLowerCase() !== c) lower.push([cp, c.toLowerCase()]);
    if (c.toUpperCase() !== c) upper.push([cp, c.toUpperCase()]);
    if (c.normalize("NFC") !== c) nfc.push([cp, c.normalize("NFC")]);
  }
  const strings = many(1500, () => {
    const s = wellFormed(
      `${randomString(4)}${randomString(8)}${pick(["", "Σ", "ΣΣ ", "Σ.", "AΣ"])}${randomString(3)}`,
    );
    return [
      s,
      s.trim(),
      s.trimStart(),
      s.trimEnd(),
      s.toLowerCase(),
      s.toUpperCase(),
      s.normalize("NFC"),
    ];
  });
  out("text", { whitespace, lower, upper, nfc, strings });
}

// --- UTF-8 decoding ---
{
  const byte = () =>
    pick([
      () => int(128),
      () => 128 + int(64),
      () => 192 + int(64),
      () =>
        pick([
          0xef, 0xbb, 0xbf, 0xe2, 0x82, 0xac, 0xed, 0xa0, 0xf0, 0x9f, 0x98,
          0x80, 0xf4, 0x90, 0xc0,
        ]),
    ])();
  const cases = many(2500, () => {
    const bytes = [];
    if (random() < 0.15) bytes.push(0xef, 0xbb, 0xbf);
    for (let n = int(6); n > 0; n--) {
      if (random() < 0.5) bytes.push(...Buffer.from(randomString(3)));
      else bytes.push(...many(int(4) + 1, byte));
    }
    const chunks = [];
    for (let at = 0; at < bytes.length;) {
      const size = int(5) + 1;
      chunks.push(bytes.slice(at, at + size));
      at += size;
    }
    const buffer = Buffer.from(bytes);
    const node = new StringDecoder("utf8");
    const web = new TextDecoder();
    return [
      chunks,
      buffer.toString("utf8"),
      chunks.map((chunk) => node.write(Buffer.from(chunk))).join("") +
        node.end(),
      chunks
        .map((chunk) => web.decode(Uint8Array.from(chunk), { stream: true }))
        .join("") + web.decode(),
    ];
  });
  out("utf8", cases);
}

// --- numbers ---
{
  const view = new DataView(new ArrayBuffer(8));
  const anyDouble = () => {
    view.setUint32(0, int(2 ** 32));
    view.setUint32(4, int(2 ** 32));
    return view.getFloat64(0);
  };
  const special = [
    0,
    -0,
    0.5,
    -0.5,
    1.5,
    -1.5,
    2.5,
    -2.5,
    0.49999999999999994,
    -0.49999999999999994,
    1.005,
    1.45,
    8.345,
    1e21,
    -1e21,
    1e-7,
    1e-6,
    123e-9,
    2 ** 53,
    2 ** 53 + 2,
    2 ** 52 + 0.5,
    -(2 ** 52) - 0.5,
    Number.MAX_VALUE,
    Number.MIN_VALUE,
    NaN,
    Infinity,
    -Infinity,
    1e300,
    100,
    1e20,
    123456789012345680000,
  ];
  const values = [
    ...special,
    ...many(1500, anyDouble),
    ...many(
      1500,
      () =>
        (int(2_000_000) - 1_000_000) / pick([1, 2, 4, 8, 10, 100, 1000, 1024]),
    ),
    ...many(500, () => (random() - 0.5) * 10 ** (int(50) - 25)),
  ];
  // JSON has no NaN, infinities or -0, so doubles travel as strings.
  const text = (n) => (Object.is(n, -0) ? "-0" : String(n));
  const format = values.map((n) => {
    const digits = int(4) === 0 ? int(21) : int(4);
    return [text(n), String(n), digits, n.toFixed(digits), text(Math.round(n))];
  });
  const piece = () =>
    pick([
      "",
      " ",
      "\n",
      "\ufeff",
      "\x85",
      "+",
      "-",
      "0",
      "1",
      "9",
      "00",
      ".",
      "e",
      "E",
      "x",
      "X",
      "o",
      "b",
      "f",
      "_",
      "n",
      "inf",
      "nan",
      "Infinity",
      "infinity",
      "0x",
      "0b",
      "0o",
      "12",
      "999999999999999999",
    ]);
  const inputs = [
    "",
    " ",
    ".",
    "1.",
    ".5",
    "-.5e-3",
    "0x1F",
    "-0x1F",
    "0b101",
    "0o777",
    "1_000",
    "1e999",
    "-1e999",
    "-0",
    "+Infinity",
    "0x20000000000001",
    "0x20000000000003",
    "0x3fffffffffffff",
    `0x${"f".repeat(300)}`,
    `0b1${"0".repeat(52)}11`,
    ...many(3000, () => many(int(5) + 1, piece).join("")),
    ...many(
      300,
      () =>
        `${pick(["0x", "0o", "0b"])}${many(int(30) + 1, () =>
          pick(
            pick([
              ["0", "1"],
              ["0", "1", "7"],
              ["0", "1", "9", "a", "F"],
            ]),
          ),
        ).join("")}`,
    ),
  ];
  const bytes = [
    0,
    1,
    1023,
    1024,
    1025,
    1075,
    1126,
    1048575,
    1048576,
    20971520,
    2 ** 40,
    ...many(1000, () => int(pick([2048, 2 ** 21, 2 ** 32]))),
  ].map((n) => [
    n,
    n < 1024
      ? `${n} B`
      : n < 1048576
        ? `${(n / 1024).toFixed(1)} KB`
        : `${(n / 1048576).toFixed(1)} MB`,
  ]);
  out("number", {
    format,
    parse: inputs.map((s) => [s, text(Number(s))]),
    bytes,
  });
}

// --- JSON ---
{
  const key = () =>
    pick([
      () => wellFormed(randomString(4)),
      () => String(int(20)),
      () =>
        pick([
          "0",
          "01",
          "-1",
          "1.0",
          "4294967294",
          "4294967295",
          "4294967296",
          "10",
          "9",
          "__proto__",
          "a",
          "A",
          "_a",
          "a-b",
          "a_b",
          "e\u0301",
          "é",
        ]),
    ])();
  const number = () =>
    pick([
      () => String(int(1000) - 500),
      () => `${int(100)}.${int(100000)}`,
      () => `${int(10) - 5}e${int(50) - 25}`,
      () =>
        pick([
          "0",
          "-0",
          "-0.0",
          "1.0",
          "1E2",
          "1e+21",
          "9007199254740993",
          "18446744073709551615",
          "18446744073709551616",
          "-9223372036854775808",
          "123456789012345678901234567890",
          "0.1",
          "1e-400",
          "5e-324",
          "2.2250738585072011e-308",
        ]),
    ])();
  const stringText = () => {
    const s = JSON.stringify(randomString(8));
    if (random() < 0.8) return s;
    const escape = () =>
      pick([
        "\\ud800",
        "\\udbff",
        "\\udc00",
        "\\uDFFF",
        "\\ud83d\\ude00",
        "\\ud83d",
        "\\\\ud800",
        "\\\\",
        "\\/",
        "\\u0041",
        "x",
      ]);
    return `"${many(int(5) + 1, escape).join("")}${s.slice(1)}`;
  };
  const json = (depth) => {
    const kind = depth > 3 ? int(4) : int(7);
    if (kind === 0) return pick(["null", "true", "false"]);
    if (kind === 1) return number();
    if (kind <= 3) return stringText();
    const gap = () => pick(["", "", " ", "\n", "\t", "\r\n "]);
    if (kind === 4)
      return `[${gap()}${many(int(5), () => json(depth + 1)).join(",")}${gap()}]`;
    return `{${gap()}${many(int(7), () => `${JSON.stringify(key())}:${gap()}${json(depth + 1)}`).join(",")}}`;
  };
  const tidy = (value) => {
    if (typeof value === "string") return wellFormed(value);
    if (Array.isArray(value)) return value.map(tidy);
    if (value && typeof value === "object")
      return Object.fromEntries(
        Object.entries(value).map(([k, v]) => [wellFormed(k), tidy(v)]),
      );
    return value;
  };
  const canonical = (compare) =>
    function encode(value) {
      if (value === null || typeof value !== "object")
        return JSON.stringify(value);
      if (Array.isArray(value)) return `[${value.map(encode).join(",")}]`;
      return `{${Object.keys(value)
        .sort(compare)
        .map((k) => `${JSON.stringify(k)}:${encode(value[k])}`)
        .join(",")}}`;
    };
  const byLocale = canonical((a, b) => a.localeCompare(b));
  const byUnits = canonical(undefined);
  const cases = many(2000, () => {
    const text = json(random() < 0.7 ? 0 : 3);
    const value = tidy(JSON.parse(text));
    return [
      text,
      JSON.stringify(value),
      JSON.stringify(value, null, 2),
      byLocale(value),
      byUnits(value),
    ];
  });
  out("json", cases);
}

// --- dates ---
{
  const iso = [
    0,
    -1,
    1,
    8.64e15,
    -8.64e15,
    253402300799999,
    253402300800000,
    -62167219200000,
    -62167219200001,
    ...many(1500, () =>
      Math.trunc((random() - 0.4) * pick([4e12, 3e14, 1.4e16])),
    ),
  ].map((ms) => [ms, new Date(ms).toISOString()]);
  const two = (n) => String(n).padStart(2, "0");
  const date = () => {
    const year = pick([
      () => String(1900 + int(300)),
      () => pick(["0000", "0099", "+002024", "-000001", "-000000", "+275760"]),
    ])();
    return (
      year +
      pick([
        "",
        `-${two(int(14))}`,
        `-${two(1 + int(12))}-${two(int(33))}`,
        `-${two(1 + int(12))}-${two(1 + int(28))}`,
      ])
    );
  };
  const isoText = () => {
    let s = date();
    if (random() < 0.8) {
      s += pick(["T", "T", "T", " ", "t"]) + `${two(int(26))}:${two(int(62))}`;
      if (random() < 0.8)
        s +=
          `:${two(int(62))}` +
          pick(["", ".5", ".05", `.${int(1000)}`, `.${int(1e9)}`, "."]);
      s += pick([
        "",
        "Z",
        "Z",
        "z",
        "+01:00",
        "-05:30",
        "+0200",
        "+24:00",
        "+01:60",
        "+1",
        " Z",
        "X",
      ]);
    }
    return s;
  };
  const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
  const MONTHS = [
    "Jan",
    "Feb",
    "Mar",
    "Apr",
    "May",
    "Jun",
    "Jul",
    "Aug",
    "Sep",
    "Oct",
    "Nov",
    "Dec",
  ];
  const httpText = () =>
    `${pick(["", `${pick(DAYS)}, `])}${two(1 + int(28))} ${pick(MONTHS)} ${1950 + int(150)} ${two(int(24))}:${two(int(60))}${pick(["", `:${two(int(60))}`])}${pick(["", " GMT", " GMT", " UTC", " +0100", " -0730"])}`;
  // The forms the Rust parser must read: the ECMAScript format with fields in range (a
  // space for "T" only after a full date of this millennium) and HTTP dates. V8 guesses
  // at everything else.
  const MM = "(0[1-9]|1[0-2])";
  const DD = "(0[1-9]|[12]\\d|3[01])";
  const YEAR = "(\\d{4}|\\+\\d{6}|-(?!000000)\\d{6})";
  const TIME =
    "(([01]\\d|2[0-3]):[0-5]\\d(:[0-5]\\d(\\.\\d+)?)?|24:00(:00(\\.0+)?)?)(Z|[+-]([01]\\d|2[0-3]):?[0-5]\\d)?";
  const standard = [
    new RegExp(`^${YEAR}(-${MM}(-${DD})?)?(T${TIME})?$`),
    new RegExp(`^[12]\\d{3}-${MM}-${DD} ${TIME}$`),
    /^(\w{3}, )?\d\d \w{3} \d{4} \d\d:\d\d(:\d\d)?( GMT| UTC| [+-]\d{4})?$/,
  ];
  const isStandard = (s) => standard.some((pattern) => pattern.test(s));
  // TZ is UTC while generating, so a local time parses as UTC.
  const parse = [
    ...many(3000, isoText),
    ...many(600, httpText),
    "",
    "abc",
    "2024",
    "2024-02-30",
    "2024-01-01T24:00:00Z",
    new Date(0).toUTCString(),
  ].map((s) => [
    s,
    Number.isNaN(Date.parse(s)) ? null : Date.parse(s),
    isStandard(s),
  ]);
  out("date", { iso, parse });
}

// --- base64 and URL ---
{
  const noise = () =>
    pick([
      "A",
      "B",
      "Q",
      "g",
      "w",
      "z",
      "0",
      "9",
      "+",
      "/",
      "-",
      "_",
      "=",
      " ",
      "\n",
      "!",
      ".",
      "é",
      "😀",
      "%",
    ]);
  const decode = [
    ...many(2000, () => many(int(20), noise).join("")),
    ...many(500, () =>
      Buffer.from(many(int(40), () => int(256))).toString(
        pick(["base64", "base64url"]),
      ),
    ),
  ].map((s) => [s, [...Buffer.from(s, "base64")]]);
  const encode = many(500, () => {
    const bytes = many(int(40), () => int(256));
    const buffer = Buffer.from(bytes);
    return [bytes, buffer.toString("base64"), buffer.toString("base64url")];
  });
  const component = () =>
    wellFormed(
      many(int(6), () =>
        pick([
          () => randomString(4),
          () =>
            pick([
              "%",
              "%2",
              "%20",
              "%C3%A9",
              "%C3",
              "%ff",
              "%2F",
              "%zz",
              "+",
              "&",
              "=",
              "#",
              "?",
            ]),
        ])(),
      ).join(""),
    );
  const attempt = (f) => {
    try {
      return f();
    } catch {
      return null;
    }
  };
  const uri = many(2000, () => {
    const s = component();
    return [
      s,
      encodeURIComponent(s),
      encodeURI(s),
      attempt(() => decodeURIComponent(s)),
    ];
  });
  const params = many(1500, () => {
    const pairs = many(int(4), () => [component(), component()]);
    const query = `${pick(["", "?"])}${many(int(5), component).join(pick(["&", "=", ""]))}`;
    return [
      pairs,
      new URLSearchParams(pairs).toString(),
      query,
      [...new URLSearchParams(query)],
    ];
  });
  out("encoding", { decode, encode, uri, params });
}

// --- file system errors (Linux numbers) ---
if (process.platform === "linux") {
  out(
    "fs_error",
    [...getSystemErrorMap()].map(([errno, [code, message]]) => [
      -errno,
      code,
      message,
    ]),
  );
}

// --- regular expressions ---
{
  const atom = () =>
    pick([
      "a",
      "b",
      "c",
      "0",
      " ",
      ".",
      "\\d",
      "\\w",
      "\\s",
      "\\b",
      "\\B",
      "\\D",
      "\\S",
      "[abc]",
      "[^a-c]",
      "é",
      "😀",
      "\\.",
      "^",
      "$",
      "\\n",
      "\\u00e9",
      "\\1",
      "\\k<n>",
      "(?<n>a)",
      "\\p{L}",
      "\\u{61}",
      "\\x41",
    ]);
  const term = (depth) => {
    let t =
      depth < 2 && random() < 0.3
        ? `${pick(["(", "(?:", "(?=", "(?!", "(?<=", "(?<!"])}${pattern(depth + 1)})`
        : atom();
    if (random() < 0.3)
      t += pick(["*", "+", "?", "{2}", "{1,3}", "*?", "+?", "??", "{2,}"]);
    return t;
  };
  const pattern = (depth) =>
    many(int(4) + 1, () => term(depth)).join("") +
    (random() < 0.2 ? `|${term(depth)}` : "");
  const subject = () =>
    many(int(10), () =>
      pick([
        "a",
        "b",
        "c",
        "A",
        "0",
        "1",
        " ",
        "\n",
        ".",
        "é",
        "É",
        "😀",
        "_",
        "\u2028",
        "\xa0",
        "ſ",
        "K",
      ]),
    ).join("");
  const cases = [];
  while (cases.length < 4000) {
    const source = pattern(0);
    const flags = pick(["", "", "i", "m", "s", "u", "iu", "g", "y", "v"]);
    const text = subject();
    const from = int(4);
    let re;
    try {
      re = new RegExp(source, flags);
    } catch {
      if (random() < 0.3) cases.push([source, flags, text, from, false]);
      continue;
    }
    re.lastIndex = from;
    const match = re.exec(text);
    cases.push([
      source,
      flags,
      text,
      from,
      match
        ? [
            match.index,
            ...Array.from(match, (g) =>
              g === undefined ? null : wellFormed(g),
            ),
          ]
        : null,
    ]);
  }
  out("regex", cases);
}
