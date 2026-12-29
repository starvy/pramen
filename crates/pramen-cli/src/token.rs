//! Access for programs that use the project over HTTP.

use std::fmt::Write as _;

use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use pramen_engine::{Engine, Scope};

#[derive(Subcommand)]
pub enum TokenCommand {
    /// Let a program in. Its secret is shown once.
    Add {
        /// The program, as it will appear in the history.
        name: String,
        #[arg(long, value_enum, default_value = "suggest")]
        scope: ScopeArg,
        /// How many days it is valid; without it, until it is revoked.
        #[arg(long)]
        days: Option<u16>,
    },
    /// Programs and browsers that are let in.
    List,
    /// Shut out a program or a browser.
    Revoke { number: u32 },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum ScopeArg {
    /// Look only.
    Read,
    /// Every change waits for a person.
    Suggest,
    /// Change directly, except for what a person wrote.
    Write,
}

pub fn run(engine: &mut Engine, command: TokenCommand) -> Result<String> {
    Ok(match command {
        TokenCommand::Add { name, scope, days } => {
            let scope = match scope {
                ScopeArg::Read => Scope::Read,
                ScopeArg::Suggest => Scope::Suggest,
                ScopeArg::Write => Scope::Write,
            };
            let (token, secret) = engine.add_token(&name, scope, days)?;
            format!(
                "{secret}\n\nThis is token {} for `{}`. It is not shown again; `pramen token revoke {}` ends it.\n",
                token.number, token.name, token.number
            )
        }
        TokenCommand::List => {
            let mut out = String::new();
            for token in engine.tokens()? {
                let expires = token
                    .expires
                    .map_or_else(String::new, |at| format!(", until {at}"));
                let _ = writeln!(
                    out,
                    "{} {} ({}), since {}{expires}",
                    token.number, token.name, token.scope, token.created
                );
            }
            if out.is_empty() {
                out.push_str("nobody is let in over HTTP\n");
            }
            out
        }
        TokenCommand::Revoke { number } => {
            engine.revoke_token(number)?;
            format!("revoked token {number}\n")
        }
    })
}
