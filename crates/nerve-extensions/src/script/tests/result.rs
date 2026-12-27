//! The reference's `script-result.test.ts`.

use super::*;

/// The most likely rewrite, or the script itself when its last statement is not an expression.
fn rewritten(code: &str) -> String {
    result_expressions(code)
        .into_iter()
        .next()
        .unwrap_or_else(|| code.to_owned())
}

fn same(codes: &[&str]) {
    for code in codes {
        assert_eq!(rewritten(code), *code);
    }
}

fn cases(cases: &[(&str, &str)]) {
    for (code, expected) in cases {
        assert_eq!(rewritten(code), *expected, "{code}");
    }
}

#[test]
fn the_last_expression_statement_is_returned() {
    cases(&[
        (
            r#"jira.issues.get("X")"#,
            r#"return (jira.issues.get("X"))"#,
        ),
        (
            "const r = await a();\nr.map((x) => x.key); // keys\n",
            "const r = await a();\nreturn (r.map((x) => x.key)); // keys\n",
        ),
        (
            "await a()\nfoo\n  .bar()\n  .baz()",
            "await a()\nreturn (foo\n  .bar()\n  .baz())",
        ),
        (
            "for (const x of xs) { await f(x); }\nresults",
            "for (const x of xs) { await f(x); }\nreturn (results)",
        ),
        (
            "const s = `a;${b}\n`;\ntype.id",
            "const s = `a;${b}\n`;\nreturn (type.id)",
        ),
    ]);
}

#[test]
fn statements_that_are_not_expressions_stay_as_written() {
    same(&[
        "const r = await a();",
        "a();\nfor (const x of xs) f(x)",
        "a();\nif (x) b(); else c()",
        "a();\n{ b() }\n{ c() }",
        "a();\nreturn b",
        "a();\nasync function f() {}",
        "a();\nouter: b()",
        "a(",
    ]);
    // Offered as an object literal; it does not compile as one, so the script runs as written.
    cases(&[("a();\n{ b() }", "a();\nreturn ({ b() })")]);
}

#[test]
fn a_line_break_that_may_not_end_a_statement_is_not_a_boundary() {
    same(&[
        "while (more())\n  step()",
        "for (const x of xs)\n  await f(x)",
        "if (a)\n  b()\nelse\n  c()",
        "do\n  step()\nwhile (more())",
    ]);
    cases(&[
        ("a();\nfoo\n(bar)", "a();\nreturn (foo\n(bar))"),
        ("a();\nx =\n  y", "a();\nreturn (x =\n  y)"),
    ]);
}

#[test]
fn a_slash_after_a_closing_bracket_reads_as_a_division_first() {
    assert_eq!(result_expressions("(4) / 2"), ["return ((4) / 2)"]);
    assert_eq!(
        result_expressions("const t0 = 1;\n({ secs: (Date.now() - t0) / 1000 })"),
        ["const t0 = 1;\nreturn (({ secs: (Date.now() - t0) / 1000 }))"],
    );
    assert_eq!(
        result_expressions("const a = (4) / 2;\n\"after\""),
        ["const a = (4) / 2;\nreturn (\"after\")"],
    );
    assert_eq!(result_expressions("a();\nf(x) / 2; g() / 3").len(), 2);
    cases(&[("a();\n/re/.test(s)", "a();\nreturn (/re/.test(s))")]);
}

#[test]
fn a_parenthesized_expression_after_a_block_statement_is_its_own_statement() {
    for block in [
        "for (const k of [1]) { }",
        "if (true) { }",
        "if (a) { } else { }",
        "try { a() } catch { }",
        "function f() {}",
        "async function f() {}",
    ] {
        assert_eq!(
            rewritten(&format!("{block}\n(1 + 1)")),
            format!("{block}\nreturn ((1 + 1))"),
        );
    }
    // After an expression that ends in a brace it is a call.
    same(&["const f = function () {}\n(1 + 1)"]);
}

#[test]
fn a_closing_bracket_does_not_start_a_statement() {
    same(&[
        "a();\ntry { await x(); } catch (e) { console.log(e.message); }\n",
        "a();\nfor (const x of xs) { f(x); }",
    ]);
    cases(&[("a();\nb({ c: 1 });", "a();\nreturn (b({ c: 1 }));")]);
}
