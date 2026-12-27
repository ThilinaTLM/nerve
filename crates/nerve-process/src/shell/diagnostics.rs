use super::ShellLaunchContext;

/// In UTF-16 code units.
const MAX_FIELD_LENGTH: usize = 240;

/// Quoted, escaped and bounded, so that a hostile path cannot forge lines.
fn field(value: &str) -> String {
    let mut text = String::new();
    let mut length = 0;
    for character in value.chars() {
        let escaped = match character {
            '\u{7f}'..='\u{9f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {
                format!("\\u{:04x}", u32::from(character))
            }
            '"' => "\\\"".to_string(),
            '\\' => "\\\\".to_string(),
            '\u{8}' => "\\b".to_string(),
            '\u{c}' => "\\f".to_string(),
            '\n' => "\\n".to_string(),
            '\r' => "\\r".to_string(),
            '\t' => "\\t".to_string(),
            '\0'..='\u{1f}' => format!("\\u{:04x}", u32::from(character)),
            other => other.to_string(),
        };
        let escaped_length = escaped.encode_utf16().count();
        if length + escaped_length > MAX_FIELD_LENGTH {
            return format!("\"{text}…\"");
        }
        length += escaped_length;
        text.push_str(&escaped);
    }
    format!("\"{text}\"")
}

fn launch_lines(launch: &ShellLaunchContext) -> String {
    let mut lines = vec![
        format!("cwd: {}", field(&launch.cwd)),
        format!("executable: {}", field(&launch.executable)),
        format!("shell: {}", field(&launch.shell)),
    ];
    if let Some(manager) = launch.manager {
        lines.push(format!("manager: {}", field(manager.as_str())));
    }
    if let Some(config) = &launch.config_file {
        lines.push(format!("config: {}", field(config)));
    }
    lines.join("\n")
}

/// Appended to output after a non-zero exit of a command that ran through an
/// environment manager, except after a cancel or timeout.
pub fn format_project_shell_failure(launch: &ShellLaunchContext) -> String {
    format!(
        "\n[Nerve project-environment diagnostic]\n{}\nProject activation or the submitted command may have failed. This diagnostic does not establish which stage failed.\nFor commands that intentionally skip Nerve-managed project activation, set projectEnvironment: false; the inherited environment and shell startup files still apply.\n[/Nerve project-environment diagnostic]\n",
        launch_lines(launch)
    )
}

/// The error of a shell that could not be started. The operating system's message is
/// left out: it can contain the whole argument list.
pub fn format_spawn_failure(
    launch: &ShellLaunchContext,
    code: Option<&str>,
    category: Option<&str>,
    retryable: Option<bool>,
) -> String {
    let mut text = format!(
        "Shell process spawn failed (not a normal command exit).\n{}",
        launch_lines(launch)
    );
    if let Some(code) = code {
        text.push_str(&format!("\ncode: {}", field(code)));
    }
    if let Some(category) = category {
        text.push_str(&format!("\ncategory: {}", field(category)));
    }
    if let Some(retryable) = retryable {
        text.push_str(&format!("\nretryable: {retryable}"));
    }
    text.push_str("\nCheck that the executable and cwd exist and are accessible.");
    text
}
