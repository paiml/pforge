//! The READMEs say only what the code backs up.
//! See `contracts/readme-claims-v1.yaml`.
#![cfg(test)]

use std::path::Path;

/// The CLI is a binary with no library, so its `Commands` enum is read as text.
const CLI_SOURCE: &str = include_str!("../../pforge-cli/src/main.rs");
const CLI_README: &str = include_str!("../../pforge-cli/README.md");
const ROOT_README: &str = include_str!("../../../README.md");
const INSTALL: &str = include_str!("../../../INSTALL.md");

const REPO_URLS: [&str; 3] = [
    "https://github.com/paiml/pforge/blob/main/",
    "https://github.com/paiml/pforge/tree/main/",
    "https://raw.githubusercontent.com/paiml/pforge/main/",
];

const TOP_FOLDERS: [&str; 4] = ["bridges/", "crates/", "docs/", "examples/"];

/// Variant names of `enum Commands`, in the spelling clap gives them.
fn subcommands(source: &str) -> Vec<String> {
    source
        .lines()
        .skip_while(|line| !line.starts_with("enum Commands {"))
        .skip(1)
        .take_while(|line| !line.starts_with('}'))
        .filter_map(variant_name)
        .collect()
}

fn variant_name(line: &str) -> Option<String> {
    let rest = line.strip_prefix("    ")?;
    if !rest.starts_with(|c: char| c.is_ascii_uppercase()) {
        return None;
    }
    let mut name = String::new();
    for c in rest.chars().take_while(char::is_ascii_alphanumeric) {
        if c.is_ascii_uppercase() && !name.is_empty() {
            name.push('-');
        }
        name.push(c.to_ascii_lowercase());
    }
    Some(name)
}

/// The lines of shell in a document: inline code, and the lines of a fence that
/// is marked as shell or not marked at all. Other fences are not read.
fn shell_snippets(text: &str) -> Vec<&str> {
    let mut fence = None;
    let mut snippets = Vec::new();
    for line in text.lines() {
        if let Some(mark) = line.trim_start().strip_prefix("```") {
            fence = if fence.is_some() {
                None
            } else {
                let label = mark
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                    .find(|word| !word.is_empty());
                Some(matches!(
                    label.unwrap_or_default().to_ascii_lowercase().as_str(),
                    "" | "bash" | "sh" | "shell" | "console" | "zsh" | "shell-session"
                ))
            };
        } else if fence == Some(true) {
            snippets.push(line);
        } else if fence.is_none() {
            snippets.extend(line.split('`').skip(1).step_by(2));
        }
    }
    snippets
}

/// Cuts a line of shell into its commands. Quoted text is never cut, and a `#`
/// opens a comment only outside quotes, at the start of a word.
fn commands(line: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let (mut start, mut end) = (0, line.len());
    let (mut quote, mut word_start) = (None, true);
    for (i, c) in line.char_indices() {
        if let Some(open) = quote {
            quote = (c != open).then_some(open);
        } else if matches!(c, '"' | '\'') && !line[..i].ends_with('\\') {
            quote = Some(c);
        } else if ";|&()`".contains(c) {
            found.push(&line[start..i]);
            start = i + 1;
        } else if c == '#' && word_start {
            end = i;
            break;
        }
        word_start = c.is_whitespace() || ";|&()`".contains(c);
    }
    found.push(&line[start..end]);
    found
}

/// The word after `pforge` in one command, unless it is a flag. A leading `$`,
/// `NAME=value`, `sudo`, `env`, `time`, `exec`, `{`, `!`, `if`, `then`, `do`
/// and `else` are passed over.
///
/// Not seen: a command inside quotes (`"$(pforge x)"`, `sh -c 'pforge x'`), a
/// line continued with a backslash, options of the leading words (`sudo -E`),
/// a quoted value with a space, other leading words (`nohup`, `while`,
/// `xargs`). An escaped quote inside quotes (`"a\"b"`) ends them too early.
fn subcommand_of(command: &str) -> Option<&str> {
    let mut words = command.split_whitespace().skip_while(|word| {
        let assigns = word.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        assigns
            || matches!(
                *word,
                "$" | "sudo" | "env" | "time" | "exec" | "{" | "!" | "if" | "then" | "do" | "else"
            )
    });
    let program = words.next()?.rsplit('/').next()?;
    words
        .next()
        .filter(|next| program == "pforge" && !next.starts_with('-'))
}

/// The subcommands a document tells its reader to run.
fn named_subcommands(text: &str) -> Vec<&str> {
    shell_snippets(text)
        .into_iter()
        .flat_map(commands)
        .filter_map(subcommand_of)
        .collect()
}

fn unknown_subcommands(text: &str) -> Vec<&str> {
    let known = subcommands(CLI_SOURCE);
    let mut named = named_subcommands(text);
    named.retain(|word| !known.iter().any(|k| k == word));
    named
}

/// Repository paths a README names, each relative to the repository root.
fn named_paths(text: &str, folder: &str) -> Vec<String> {
    let linked = text
        .split("](")
        .skip(1)
        .filter_map(|rest| rest.split(')').next())
        .filter(|target| !target.contains("://") && !target.starts_with('#'))
        .map(|target| Path::new(folder).join(target).display().to_string());
    let written = text
        .split(|c: char| c.is_whitespace() || "()[]<>`\"'".contains(c))
        .filter_map(repo_path);
    linked.chain(written).collect()
}

/// A word that is a repository URL, or that starts with a top-level folder.
fn repo_path(word: &str) -> Option<String> {
    let word = word.trim_end_matches(['.', ',', ':', ';']);
    let in_url = REPO_URLS.iter().find_map(|url| word.strip_prefix(url));
    let bare = TOP_FOLDERS
        .iter()
        .any(|folder| word.starts_with(folder))
        .then_some(word);
    in_url.or(bare).map(str::to_string)
}

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn missing_paths(text: &str, folder: &str) -> Vec<String> {
    let mut named = named_paths(text, folder);
    named.retain(|path| {
        !root()
            .join(path.split('#').next().unwrap_or_default())
            .exists()
    });
    named
}

/// The `native` tool entry a README asks the reader to add.
fn native_entry(text: &str) -> &str {
    let rest = text
        .split_once("  - type: native\n")
        .map_or("", |(_, rest)| rest);
    rest.split_once("```").map_or("", |(body, _)| body)
}

/// A file `pforge new my-server` writes, from its template.
fn scaffold(file: &str) -> String {
    let templates = root().join("crates/pforge-cli/templates/new-project");
    std::fs::read_to_string(templates.join(file))
        .expect(file)
        .replace("{{PROJECT_NAME}}", "my-server")
}

/// The body of the first fenced block in `lang`.
fn first_block<'a>(text: &'a str, lang: &str) -> &'a str {
    text.split_once(&format!("```{lang}\n"))
        .and_then(|(_, rest)| rest.split_once("```"))
        .map_or("", |(body, _)| body)
}

#[test]
fn cli_readme_names_only_real_subcommands() {
    assert!(!named_subcommands(CLI_README).is_empty(), "nothing checked");
    assert_eq!(unknown_subcommands(CLI_README), Vec::<&str>::new());
}

#[test]
fn unknown_subcommand_is_reported_inline_and_fenced() {
    let text = "`pforge test`\n```bash\n$ pforge quality\npforge --help\n```\n`pforge serve`";
    assert_eq!(unknown_subcommands(text), ["test", "quality"]);
}

#[test]
fn a_line_of_shell_names_the_subcommand_its_reader_would_run() {
    let cases: &[(&str, &[&str])] = &[
        ("`$(pforge quality)`", &["quality"]),
        ("`true;pforge quality`", &["quality"]),
        ("`./target/release/pforge quality`", &["quality"]),
        ("`echo \"# 1\" && pforge quality`", &["quality"]),
        ("```sh\necho `pforge quality`\n```", &["quality"]),
        ("```\ntrue | pforge quality\n```", &["quality"]),
        ("`cd my-server && pforge test`", &["test"]),
        ("`RUST_LOG=debug pforge quality`", &["quality"]),
        ("`sudo env time exec pforge quality`", &["quality"]),
        ("`pforge Quality`", &["Quality"]),
        ("```Bash\ntrue;pforge quality\n```", &["quality"]),
        ("```bash title=x\ntrue;pforge quality\n```", &["quality"]),
        ("```zsh\ntrue;pforge quality\n```", &["quality"]),
        ("```shell-session\n$ true;pforge quality\n```", &["quality"]),
        ("```sh,ignore\ntrue;pforge quality\n```", &["quality"]),
        ("```{.bash}\ntrue;pforge quality\n```", &["quality"]),
        ("`{ pforge quality; }`", &["quality"]),
        ("`! pforge quality`", &["quality"]),
        ("`if pforge quality`", &["quality"]),
        ("`true; then pforge quality`", &["quality"]),
        ("`true; do pforge quality`", &["quality"]),
        ("`true; else pforge quality`", &["quality"]),
        ("`echo \\\"; pforge quality`", &["quality"]),
        ("```rust\npforge quality\n```", &[]),
        ("`(cd x && pforge build)`", &[]),
        ("`pforge serve;`", &[]),
        ("```yaml\ndescription: A pforge server\n```", &[]),
        ("`ls target/release/pforge now`", &[]),
        ("`cargo install pforge-cli --locked`", &[]),
        ("```bash\ntrue # pforge quality\n```", &[]),
        ("pforge is prose", &[]),
    ];
    let wrong: Vec<&str> = cases
        .iter()
        .filter(|(line, expected)| unknown_subcommands(line) != *expected)
        .map(|(line, _)| *line)
        .collect();
    assert_eq!(wrong, Vec::<&str>::new());
}

#[test]
fn quick_start_shows_what_pforge_new_writes() {
    let parse = |t: &str| serde_yaml::from_str::<serde_yaml::Value>(t).expect("YAML");
    let shown = first_block(ROOT_README, "yaml");
    assert_eq!(parse(shown), parse(&scaffold("pforge.yaml.template")));
    assert_eq!(unknown_subcommands(ROOT_README), Vec::<&str>::new());
}

#[test]
fn corrected_text_names_only_real_paths() {
    let readmes = [("crates/pforge-cli", CLI_README), ("", ROOT_README)];
    for (folder, text) in readmes {
        assert_eq!(missing_paths(text, folder), Vec::<String>::new());
    }
}

#[test]
fn missing_path_is_reported_in_links_urls_and_code() {
    let text = "[a](no-a) https://github.com/paiml/pforge/tree/main/no-b `crates/no-c`";
    assert_eq!(missing_paths(text, ""), ["no-a", "no-b", "crates/no-c"]);
    let real = "[a](LICENSE) [b](https://example.com/x) `src/handlers/`";
    assert_eq!(missing_paths(real, ""), Vec::<String>::new());
}

#[test]
fn readmes_show_the_greet_tool_pforge_new_prepares() {
    let entry = native_entry(ROOT_README);
    assert!(entry.contains("name: greet\n"), "no greet entry");
    assert_eq!(entry, native_entry(CLI_README));
    let handler = scaffold("src/handlers/greet.rs.template");
    assert_eq!(first_block(CLI_README, "rust"), handler);
    let main = scaffold("src/main.rs.template");
    assert!(main.contains(r#".register("greet", handlers::greet::GreetHandler)"#));
}

#[test]
fn subcommand_names_follow_clap() {
    let source =
        "enum Commands {\n    New {\n        name: String,\n    },\n    DryRun,\n}\n    Later,\n";
    assert_eq!(subcommands(source), ["new", "dry-run"]);
}

#[test]
fn install_guide_names_only_real_commands_and_paths() {
    assert_eq!(unknown_subcommands(INSTALL), Vec::<&str>::new());
    assert_eq!(missing_paths(INSTALL, ""), Vec::<String>::new());
}
