//! What a package installs beside the program. All of it follows from the definition of the commands.

use std::{fs, path::Path};

use anyhow::{Context as _, Result};
use clap::Command;
use clap_complete::Shell;

/// Where Debian's shells look for completions of packages, below `share`.
const COMPLETIONS: [(Shell, &str); 3] = [
    (Shell::Bash, "bash-completion/completions/pramen"),
    (Shell::Zsh, "zsh/vendor-completions/_pramen"),
    (Shell::Fish, "fish/vendor_completions.d/pramen.fish"),
];

pub fn write(mut command: Command, share: &Path) -> Result<()> {
    let pages = share.join("man/man1");
    fs::create_dir_all(&pages)
        .and_then(|()| clap_mangen::generate_to(without_help(command.clone()), &pages))
        .with_context(|| pages.display().to_string())?;
    for (shell, path) in COMPLETIONS {
        let mut script = Vec::new();
        clap_complete::generate(shell, &mut command, "pramen", &mut script);
        save(&share.join(path), &script)?;
    }
    Ok(())
}

/// `pramen help` and its like need no page of their own.
fn without_help(command: Command) -> Command {
    command
        .disable_help_subcommand(true)
        .mut_subcommands(without_help)
}

fn save(path: &Path, content: &[u8]) -> Result<()> {
    let folder = path.parent().unwrap_or(path);
    fs::create_dir_all(folder)
        .and_then(|()| fs::write(path, content))
        .with_context(|| path.display().to_string())
}
