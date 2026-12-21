// SPDX-License-Identifier: AGPL-3.0-or-later
//! Command-line building for external processes (R-EXT-01…03, S-EXEC-03): MSVC /
//! `CommandLineToArgvW` quoting, a reference parser for round-trip tests, and editor
//! argument templates with `{file}`, `{line}`, `{col}`. Pure; never involves a shell.

/// Quotes one argument per the MSVC rules.
pub fn quote_arg(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return a.to_string();
    }
    let mut out = String::from('"');
    let mut bs = 0usize;
    for c in a.chars() {
        match c {
            '\\' => bs += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', 2 * bs + 1));
                out.push('"');
                bs = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', bs));
                out.push(c);
                bs = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', 2 * bs));
    out.push('"');
    out
}

/// Joins `exe` and `args` into a command line (`exe` quoted as program name).
pub fn command_line(exe: &str, args: &[String]) -> String {
    let mut s = format!("\"{exe}\"");
    for a in args {
        s.push(' ');
        s.push_str(&quote_arg(a));
    }
    s
}

/// Splits arguments like `CommandLineToArgvW` (post-2008 rules) — used for the custom template
/// and for round-trip tests.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        while cs.get(i).is_some_and(|c| *c == ' ' || *c == '\t') {
            i += 1;
        }
        if i >= cs.len() {
            break;
        }
        let mut cur = String::new();
        let mut q = false;
        while let Some(&c) = cs.get(i) {
            if !q && (c == ' ' || c == '\t') {
                break;
            }
            if c == '\\' {
                let mut n = 0;
                while cs.get(i) == Some(&'\\') {
                    n += 1;
                    i += 1;
                }
                if cs.get(i) == Some(&'"') {
                    cur.extend(std::iter::repeat_n('\\', n / 2));
                    if n % 2 == 1 {
                        cur.push('"');
                        i += 1;
                    }
                } else {
                    cur.extend(std::iter::repeat_n('\\', n));
                }
                continue;
            }
            if c == '"' {
                if q && cs.get(i + 1) == Some(&'"') {
                    cur.push('"');
                    i += 2;
                    continue;
                }
                q = !q;
                i += 1;
                continue;
            }
            cur.push(c);
            i += 1;
        }
        out.push(cur);
    }
    out
}

/// Known editors (R-EXT-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    /// `Code.exe --goto "<file>:<line>:<col>"` (also VSCodium and Cursor).
    VsCode,
    /// `subl.exe "<file>:<line>:<col>"`.
    Sublime,
    /// `EmEditor.exe /l <line> /cl <col> "<file>"`.
    EmEditor,
    /// `Typora.exe "<file>"` (no line).
    Typora,
    /// `notepad++.exe -n<line> -c<col> "<file>"`.
    NotepadPp,
    /// `notepad.exe "<file>"`.
    Notepad,
}

/// Arguments for a known editor.
pub fn editor_args(e: Editor, file: &str, line: u32, col: u32) -> Vec<String> {
    match e {
        Editor::VsCode => vec!["--goto".into(), format!("{file}:{line}:{col}")],
        Editor::Sublime => vec![format!("{file}:{line}:{col}")],
        Editor::EmEditor => vec![
            "/l".into(),
            line.to_string(),
            "/cl".into(),
            col.to_string(),
            file.to_string(),
        ],
        Editor::NotepadPp => vec![format!("-n{line}"), format!("-c{col}"), file.to_string()],
        Editor::Notepad | Editor::Typora => vec![file.to_string()],
    }
}

/// Expands a custom argument template (R-EXT-03): tokenized first, placeholders replaced per
/// token, so a file name can never inject extra arguments.
pub fn expand_template(tpl: &str, file: &str, line: u32, col: u32) -> Vec<String> {
    let t = if tpl.trim().is_empty() { "{file}" } else { tpl };
    split_args(t)
        .into_iter()
        .map(|a| {
            // `{file}` last: the file name is never scanned again, so a file named
            // `{line}.md` stays as it is.
            a.replace("{line}", &line.to_string())
                .replace("{col}", &col.to_string())
                .replace("{file}", file)
        })
        .collect()
}

/// Launchers S-EXEC-03 never starts as an "editor": shells, script hosts and the LOLBins
/// that run arbitrary code from their arguments (S7, prompt 022).
const FORBIDDEN_EXE: &[&str] = &[
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "wscript.exe",
    "cscript.exe",
    "mshta.exe",
    "rundll32.exe",
    "regsvr32.exe",
    "reg.exe",
    "msiexec.exe",
    "wsl.exe",
    "bash.exe",
    "hh.exe",
    "explorer.exe",
    "certutil.exe",
    "bitsadmin.exe",
    "schtasks.exe",
    "forfiles.exe",
    "msbuild.exe",
    "installutil.exe",
    "regasm.exe",
];

/// `true` for targets S-EXEC-03 forbids (shell interpreters, script hosts, LOLBins) or
/// non-`.exe`.
pub fn forbidden_target(exe: &str) -> bool {
    let l = exe.to_ascii_lowercase().replace('/', "\\");
    let name = l.rsplit('\\').next().unwrap_or(&l);
    !name.ends_with(".exe") || FORBIDDEN_EXE.contains(&name) || l.starts_with("\\\\")
}

/// S7 (prompt 022): fingerprint of an approved custom editor command (FNV-1a 64 over the
/// path, the argument template and the file's size and write time). A change re-asks.
pub fn editor_fingerprint(exe: &str, args: &str, size: u64, mtime: u64) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let bytes = exe
        .to_lowercase()
        .into_bytes()
        .into_iter()
        .chain([0])
        .chain(args.bytes())
        .chain([0])
        .chain(size.to_le_bytes())
        .chain(mtime.to_le_bytes());
    for b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s7_lolbins_forbidden_and_fingerprint() {
        for x in [
            "C:\\Windows\\System32\\rundll32.exe",
            "C:/Windows/System32/REGSVR32.EXE",
            "c:\\windows\\explorer.exe",
            "C:\\Windows\\Microsoft.NET\\Framework64\\v4.0.30319\\MSBuild.exe",
            "C:\\x\\certutil.exe",
            "C:\\x\\wsl.exe",
            "C:\\x\\regasm.exe",
            "C:\\x\\a.bat",
            "\\\\srv\\s\\code.exe",
        ] {
            assert!(forbidden_target(x), "{x}");
        }
        assert!(!forbidden_target(
            "C:\\Program Files\\Notepad++\\notepad++.exe"
        ));
        let a = editor_fingerprint("C:\\e.exe", "{file}", 10, 20);
        assert_eq!(a, editor_fingerprint("c:\\E.EXE", "{file}", 10, 20));
        assert_ne!(a, editor_fingerprint("C:\\e.exe", "{file} -x", 10, 20));
        assert_ne!(a, editor_fingerprint("C:\\e.exe", "{file}", 11, 20));
        assert_ne!(a, editor_fingerprint("C:\\f.exe", "{file}", 10, 20));
        assert_eq!(a.len(), 16);
    }

    #[test]
    fn s_exec_03_quote_round_trip() {
        let cases = [
            "plain",
            "with space",
            "q\"uote",
            "trail\\",
            "both \\\"x\\",
            "",
            "C:\\a b\\",
            "\\\\\"",
            "tab\there",
        ];
        for c in cases {
            let line = format!("x {}", quote_arg(c));
            let back = split_args(&line);
            assert_eq!(back.get(1).map(String::as_str), Some(c), "{line}");
        }
        let cl = command_line("C:\\e.exe", &["a b".into(), "c".into()]);
        assert_eq!(split_args(&cl), vec!["C:\\e.exe", "a b", "c"]);
    }

    #[test]
    fn r_ext_03_template_no_injection() {
        let a = expand_template("--goto {file}:{line} -x", "C:\\a \" -evil.md", 7, 1);
        assert_eq!(a, vec!["--goto", "C:\\a \" -evil.md:7", "-x"]);
        assert_eq!(expand_template("", "f.md", 1, 1), vec!["f.md"]);
        assert_eq!(
            expand_template("{file}:{line}:{col}", "C:\\n\\{line}{col}.md", 12, 3),
            vec!["C:\\n\\{line}{col}.md:12:3"]
        );
        assert_eq!(
            editor_args(Editor::NotepadPp, "f", 3, 2),
            vec!["-n3", "-c2", "f"]
        );
        assert_eq!(editor_args(Editor::Sublime, "f", 3, 2), vec!["f:3:2"]);
        assert_eq!(
            editor_args(Editor::EmEditor, "f", 3, 2),
            vec!["/l", "3", "/cl", "2", "f"]
        );
        assert!(forbidden_target("C:\\Windows\\System32\\cmd.exe"));
        assert!(forbidden_target("C:\\x.bat"));
        assert!(forbidden_target("\\\\srv\\share\\e.exe"));
        assert!(!forbidden_target("C:\\Tools\\ed.exe"));
    }
}
