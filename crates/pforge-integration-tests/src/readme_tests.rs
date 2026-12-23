//! The READMEs say only what the code backs up.
//! See `contracts/readme-claims-v1.yaml`.
#![cfg(test)]

/// The CLI is a binary with no library, so its `Commands` enum is read as text.
const CLI_SOURCE: &str = include_str!("../../pforge-cli/src/main.rs");
const CLI_README: &str = include_str!("../../pforge-cli/README.md");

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

/// The code in a README: each line of a fenced block, each inline span.
fn code_snippets(text: &str) -> Vec<&str> {
    let mut fenced = false;
    let mut snippets = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if fenced {
            snippets.push(line.trim());
        } else {
            snippets.extend(line.split('`').skip(1).step_by(2));
        }
    }
    snippets
}

/// The words that follow `pforge` in code, leaving out flags.
fn named_subcommands(text: &str) -> Vec<&str> {
    code_snippets(text)
        .into_iter()
        .filter_map(|code| code.trim_start_matches("$ ").strip_prefix("pforge "))
        .filter_map(|args| args.split_whitespace().next())
        .filter(|word| !word.starts_with('-'))
        .collect()
}

fn unknown_subcommands(text: &str) -> Vec<&str> {
    let known = subcommands(CLI_SOURCE);
    let mut named = named_subcommands(text);
    named.retain(|word| !known.iter().any(|k| k == word));
    named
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
