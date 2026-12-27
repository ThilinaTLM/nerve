use super::*;

const CONTEXT: &str = r#"{"platform":"linux","git":{"repos":[{"dirty":true}]}}"#;

fn run(code: &str) -> Result<bool, String> {
    evaluate(code, CONTEXT, "suggestion.md")
}

#[test]
fn only_true_enables() {
    let read = "function enable(c) { return c.git.repos[0].dirty; }";
    assert_eq!(run(read), Ok(true));
    assert_eq!(run(r#"function enable() { return "true"; }"#), Ok(false));
    assert_eq!(run("function enable() { return 1; }"), Ok(false));
    assert_eq!(
        run(r#"const enable = () => context.platform === "linux";"#),
        Ok(true)
    );
}

#[test]
fn failures_report_the_thrown_message() {
    assert_eq!(
        run(r#"function enable() { throw new Error("no"); }"#),
        Err("no".into())
    );
    assert_eq!(
        run("function enable() { while (true) {} }"),
        Err("Script execution timed out after 50ms".into())
    );
    assert!(run("function enable() { context.platform = 'x'; return true; }").is_err());
    assert!(run("function enable() { context.git.repos.push(1); return true; }").is_err());
}

#[test]
fn no_string_becomes_code() {
    for code in [
        r#"return eval("true")"#,
        r#"return Function("return true")()"#,
        r#"return (() => {}).constructor("return true")()"#,
        r#"return (async () => {}).constructor("return true")"#,
        r#"return (function* () {}).constructor("yield 1")"#,
        r#"return (async function* () {}).constructor("yield 1")"#,
        r#"return context.constructor.constructor("return true")()"#,
    ] {
        let result = run(&format!("function enable() {{ {code}; }}"));
        assert_eq!(
            result,
            Err("Code generation from strings disallowed for this context".into()),
            "{code}"
        );
    }
}
