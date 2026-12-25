//! The parser of untrusted project-relative paths. Pure string logic:
//! containment checks against the file system stay with the caller.
//! Backslashes are separators. Not for tool paths, which may be absolute.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectPathError {
    Empty,
    Absolute,
    Drive,
    Nul,
    DotSegment,
    ParentSegment,
    EmptySegment,
}

impl ProjectPathError {
    /// The reason string of the TypeScript parser.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Absolute => "absolute",
            Self::Drive => "drive",
            Self::Nul => "nul",
            Self::DotSegment => "dot_segment",
            Self::ParentSegment => "parent_segment",
            Self::EmptySegment => "empty_segment",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ProjectPathOptions {
    /// Accept empty input, and input that reduces to empty, as the root.
    pub allow_empty: bool,
    /// Drop `.` segments instead of rejecting them.
    pub allow_dot: bool,
    /// Ignore trailing slashes.
    pub trim_trailing_slash: bool,
}

/// The normalized path, with `/` separators.
pub fn parse_project_relative(
    input: &str,
    options: ProjectPathOptions,
) -> Result<String, ProjectPathError> {
    use ProjectPathError as E;
    if input.contains('\0') {
        return Err(E::Nul);
    }
    let replaced = input.replace('\\', "/");
    let path = if options.trim_trailing_slash {
        replaced.trim_end_matches('/')
    } else {
        &replaced
    };
    if path.starts_with('/') {
        return Err(E::Absolute);
    }
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(E::Drive);
    }
    let mut segments = Vec::new();
    if !path.is_empty() {
        for segment in path.split('/') {
            match segment {
                "." if options.allow_dot => continue,
                "." => return Err(E::DotSegment),
                ".." => return Err(E::ParentSegment),
                "" => return Err(E::EmptySegment),
                _ => segments.push(segment),
            }
        }
    }
    if segments.is_empty() && !options.allow_empty {
        return Err(E::Empty);
    }
    Ok(segments.join("/"))
}
