use super::code::identifier_words;
use super::*;
use crate::markdown::MarkdownDoc;

fn reading(markdown: &str) -> Reading {
    Reading::of(MarkdownDoc::new(markdown, false).blocks())
}

/// Each case is Markdown and what is said, lines joined with "\n".
fn check(cases: &[(&str, &str)]) {
    for (markdown, spoken) in cases {
        assert_eq!(reading(markdown).text, *spoken, "{markdown}");
    }
}

fn say_code(code: &str) -> String {
    reading(&format!("`{code}`")).text
}

#[test]
fn structure_becomes_sentences() {
    check(&[
        (
            "This is **bold**, _italic_ and ~~gone~~ text",
            "This is bold, italic and gone text.",
        ),
        ("   ", ""),
        ("## Next steps\nDo it now.", "Next steps.\nDo it now."),
        ("# Plan:\n\nWhat?", "Plan.\nWhat?"),
        ("- one\n- two!\n  - nested", "one.\ntwo!\nnested."),
        (
            "1. [x] Write tests\n2. [ ] Ship it",
            "Done: Write tests.\nTo do: Ship it.",
        ),
        ("> First line\n>\n> Second", "Quote: First line.\nSecond."),
        ("One\n\n---\n\nTwo", "One.\nTwo."),
        (
            "He said \"done.\"\n\nList:\n\n- a,",
            "He said \"done.\"\nList.\na.",
        ),
    ]);
}

#[test]
fn links_and_images_are_named() {
    check(&[
        ("See [the docs](https://example.com/docs).", "See the docs."),
        (
            "Open https://github.com/nerve/repo now",
            "Open a link to github.com now.",
        ),
        (
            "Or <https://www.npmjs.com/package/x>",
            "Or a link to npmjs.com.",
        ),
        ("Try www.example.org.", "Try a link to example.org."),
        ("Mail <me@x.dev> now", "Mail me@x.dev now."),
        (
            "See [`fooBar` and **more**](https://example.com).",
            "See foo bar and more.",
        ),
        ("![A red button](a.png) Done", "A red button Done."),
        ("![](a.png)", ""),
    ]);
}

#[test]
fn emoji_html_and_footnotes_are_dropped() {
    check(&[(
        "Shipped 🚀🎉 it<sup>1</sup>[^n] 👍🏽\n\n[^n]: a note\n\n<div>raw</div>",
        "Shipped it1.",
    )]);
}

#[test]
fn inline_code_is_read_as_words() {
    check(&[
        (
            "Call `transcriptMenuModel` with `snake_case` and `getURL`.",
            "Call transcript menu model with snake case and get URL.",
        ),
        ("Use `my-flag` and `--slot`.", "Use my flag and slot."),
        (
            "Edit `packages/contracts/src/settings.ts`.",
            "Edit settings dot ts.",
        ),
        (r"Edit `C:\Users\me\settings.ts`.", "Edit settings dot ts."),
        (
            "Open `./voice-settings.svelte.ts`",
            "Open voice settings dot svelte dot ts.",
        ),
        ("See `README.md`.", "See readme dot md."),
        (
            "Scripts print `ok, no output` in a `Failed:` footer.",
            "Scripts print ok, no output in a Failed footer.",
        ),
        ("`return …` works.", "return works."),
        (
            "Open `/home/me/Projects/quick-script-eval/` now.",
            "Open quick script eval folder now.",
        ),
        ("The `src/` folder.", "The src folder."),
    ]);
    for (code, words) in [
        ("track_gauge_mm()", "track gauge mm."),
        ("track_gauge_mm(standard=True)", "track gauge mm."),
        ("settings.speech", "settings dot speech."),
        ("true", "true."),
        ("main", "main."),
        ("\"\"", "an empty string."),
        ("git status", "The command shown."),
        ("$ make build", "The command shown."),
        ("deploy --dry-run", "The command shown."),
    ] {
        assert_eq!(say_code(code), words, "{code}");
    }
    for (identifier, words) in [
        ("URLParser", "URL parser"),
        ("PascalCase", "pascal case"),
        ("kebab-case-name", "kebab case name"),
        ("userIDs", "user I Ds"),
        ("README", "readme"),
    ] {
        assert_eq!(identifier_words(identifier), words);
    }
}

#[test]
fn commands_and_other_code_are_pointed_at() {
    let long = format!("See `{}`", "x".repeat(41));
    check(&[
        ("Run `ls -la`.", "Run the command shown."),
        (
            "Run `pnpm install`, then `pnpm dev --slot 2`. Or `ls`",
            "Run the command shown, then another command shown. Or ls.",
        ),
        (
            "Run `git pull`. Then run `git push`.",
            "Run the command shown. Then run the command shown.",
        ),
        (
            "Set `a = 1` and `b = 2` first.",
            "Set the code shown first.",
        ),
        (
            "Compare `x > y` with `{ a: 1 }`.",
            "Compare the code shown with the code shown.",
        ),
        (&long, "See the code shown."),
        (
            "Repros: `(4) / 2` · `if (a) {}` · `f(){}`.",
            "Repros: the code shown.",
        ),
        (
            "Run `pnpm i`, `pnpm build` and `pnpm test`.",
            "Run the commands shown.",
        ),
        (
            "It shows 100 (`[+100 more]`) and a `x[0]` note.",
            "It shows 100 and the code shown note.",
        ),
        ("`x > 1` always works.", "The code shown always works."),
    ]);
}

#[test]
fn tags_acronyms_and_identifiers_in_prose() {
    check(&[
        (
            "**[V]** = verified\n\nBUG [V]: it fails. Fine [J].",
            "[V] means verified.\nBUG: it fails. Fine.",
        ),
        (
            "Parse JSON and YAML, not NaN; keep SQL. Use `JSON.parse`.",
            "Parse Jason and yam l, not nan; keep SQL. Use Jason dot parse.",
        ),
        (
            "Show a diff on dryRun with quick_script, not iPhone.",
            "Show a diff on dry run with quick script, not iPhone.",
        ),
    ]);
}

#[test]
fn symbols_and_units_become_words() {
    check(&[
        (
            "A -> B => C, x >= 1, y <= 2, a != b && c",
            "A to B to C, x at least 1, y at most 2, a not equal to b and c.",
        ),
        (
            "x = 5 and a == b; [V] = verified; n=3",
            "x equals 5 and a equals b; [V] means verified; n equals 3.",
        ),
        (
            "Note: open localhost:4317 at 10:30 in 16:9",
            "Note: open localhost port 4317 at 10:30 in 16 to 9.",
        ),
        (
            "About ~10 K, ±10%, 39 + 159, §7, PR #664, 2026-11-28",
            "About about 10 thousand, plus or minus 10 percent, 39 plus 159, section 7, PR number 664, November 28, 2026.",
        ),
        (
            "It is 15.9 K chars vs 4K video, e.g. 256 KiB.",
            "It is 15.9 thousand characters versus 4K video, for example 256 kibibytes.",
        ),
        (
            "300 km/h, 60 mph, 5ms, 2 GB, 50%, 20°C and 70 °F. Some ms and %.",
            "300 kilometres per hour, 60 miles per hour, 5 milliseconds, 2 gigabytes, 50 percent, 20 degrees Celsius and 70 degrees Fahrenheit. Some ms and %.",
        ),
    ]);
}

#[test]
fn code_blocks_are_announced() {
    for (lang, lines, spoken) in [
        ("bash", 1, "There's a command to run on screen."),
        ("console", 3, "There are commands to run on screen."),
        ("powershell", 2, "There are commands to run on screen."),
        ("diff", 4, "There's a code change on screen."),
        ("json", 4, "There's a Jason snippet on screen."),
        ("yml", 2, "There's a yam l snippet on screen."),
        ("ini", 2, "There's an INI snippet on screen."),
        ("env", 2, "There's an env snippet on screen."),
        ("mermaid", 2, "There's a diagram on screen."),
        ("d2", 2, "There's a diagram on screen."),
        ("ts", 10, "There's a short TypeScript example on screen."),
        ("ts", 11, "There's a TypeScript example on screen."),
        ("elixir", 2, "There's a code example on screen."),
        ("", 2, "There's a code example on screen."),
    ] {
        let code = "x\n".repeat(lines);
        assert_eq!(reading(&format!("```{lang}\n{code}```")).text, spoken);
    }
}

fn table(rows: &[&[&str]]) -> String {
    let line = |cells: &[&str]| format!("| {} |\n", cells.join(" | "));
    let mut markdown = line(rows[0]) + &line(&vec!["---"; rows[0].len()]);
    for row in &rows[1..] {
        markdown += &line(row);
    }
    reading(&markdown).text
}

#[test]
fn small_tables_are_walked_through() {
    assert_eq!(
        table(&[
            &["Type", "Power"],
            &["Steam", "Coal"],
            &["Electric", "Overhead wire"]
        ]),
        "The table lists power for each type. Steam: coal. Electric: overhead wire."
    );
    assert_eq!(
        table(&[
            &["Model", "Size", "License", "URL"],
            &["Kokoro", "103 MB", "Apache 2.0", ""],
            &["Piper", "", "MIT", "GitHub"],
        ]),
        "The table lists size, license and URL for each model. Kokoro: size 103 megabytes, license Apache 2.0. Piper: license MIT, URL GitHub."
    );
    assert_eq!(
        table(&[
            &["#", "Step", "Owner"],
            &["1", "Build", "CI"],
            &["2", "Ship", "New York team"],
        ]),
        "The table lists step and owner for each row. Row 1: step build, owner CI. Row 2: step ship, owner New York team."
    );
    assert_eq!(
        table(&[&["Name", ""], &["a", "b"]]),
        "The table lists column 2 for each name. a: b."
    );
}

#[test]
fn large_or_rich_tables_are_described() {
    let mut rows: Vec<&[&str]> = vec![&[
        "#",
        "Task",
        "Script (first attempt)",
        "Result [V]",
        "Worked?",
    ]];
    rows.extend([["1", "a", "b", "c", "d"].as_slice(); 7]);
    assert_eq!(
        table(&rows),
        "There's a table on screen with 7 rows, comparing task, script, result and worked."
    );
    assert_eq!(
        table(&[&["a", "b", "c", "d", "e"], &["1", "2", "3", "4", "5"]]),
        "There's a table on screen with 1 row, comparing a, b, c, d and more."
    );
    assert_eq!(
        table(&[&["Only"], &["one"]]),
        "There's a table on screen with 1 row, comparing only."
    );
    assert_eq!(
        table(&[&["", ""], &["x", "y"]]),
        "There's a table on screen with 1 row."
    );
    assert_eq!(
        table(&[
            &["a", "b"],
            &["word word word word word word word word word", "x"]
        ]),
        "There's a table on screen with 1 row, comparing a and b."
    );
}

/// (spoken, block, source) of every segment.
fn segments(markdown: &str) -> Vec<(String, usize, String)> {
    let reading = reading(markdown);
    reading
        .segments
        .iter()
        .map(|s| {
            (
                reading.text[s.range.clone()].to_string(),
                s.block,
                markdown[s.source.clone()].trim_end().to_string(),
            )
        })
        .collect()
}

#[test]
fn segments_map_speech_to_its_source() {
    let markdown = [
        "## Trains 🚂 été",
        "",
        "- Steam burned coal.",
        "- High-speed trains exceed 300 km/h.",
        "",
        "Run `ls -la` to list files. It is **quick**. Then stop.",
        "",
        "---",
        "",
        "```python",
        "print(1)",
        "```",
        "",
        "| Type | Power |",
        "|---|---|",
        "| Steam | Coal |",
    ]
    .join("\n");
    let got = segments(&markdown);
    let expected = [
        ("Trains été.", 0, "Trains 🚂 été"),
        ("Steam burned coal.", 1, "Steam burned coal."),
        (
            "High-speed trains exceed 300 kilometres per hour.",
            1,
            "High-speed trains exceed 300 km/h.",
        ),
        (
            "Run the command shown to list files.",
            2,
            "Run `ls -la` to list files.",
        ),
        ("It is quick.", 2, "It is **quick**."),
        ("Then stop.", 2, "Then stop."),
        (
            "There's a short Python example on screen.",
            4,
            "```python\nprint(1)\n```",
        ),
        (
            "The table lists power for each type. Steam: coal.",
            5,
            "| Type | Power |\n|---|---|\n| Steam | Coal |",
        ),
    ];
    let got: Vec<_> = got
        .iter()
        .map(|(spoken, block, source)| (spoken.as_str(), *block, source.as_str()))
        .collect();
    assert_eq!(got, expected);
    assert_eq!(reading(&markdown).headings, [0]);
}

#[test]
fn a_different_sentence_count_falls_back_to_position() {
    let got = segments("Use e.g. this one now. Then relax for a while.");
    assert_eq!(got.len(), 2);
    assert_eq!(got[1].0, "Then relax for a while.");
    assert_eq!(got[1].2, "Then relax for a while.");
}
