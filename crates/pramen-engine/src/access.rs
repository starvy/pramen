//! Who acts, and how far they may go.
//!
//! An interface finds out who sends a request and puts a [`Session`] into the engine before it does
//! anything else. The use cases check it, so MCP, HTTP and the command line cannot differ.

use std::fmt::Write as _;

use pramen_core::{Actor, ActorKind, Viewer};
use pramen_store::Token;
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use crate::{Engine, EngineError, Result};

/// Makes a leaked token easy to recognise, for people and for secret scanners.
const PREFIX: &str = "pramen_";

/// How far somebody may go. Later ones include the earlier ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Looks only.
    Read,
    /// Every change waits as a suggestion.
    Suggest,
    /// Changes directly, except for what a person wrote.
    Write,
}

impl Scope {
    pub const ALL: [Self; 3] = [Self::Read, Self::Suggest, Self::Write];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Suggest => "suggest",
            Self::Write => "write",
        }
    }
}

/// In whose name the engine works.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub actor: Actor,
    pub viewer: Viewer,
    pub scope: Scope,
}

impl Session {
    /// The owner, or a program that has all their rights.
    pub fn owner(actor: Actor) -> Self {
        Self {
            actor,
            viewer: Viewer::Owner,
            scope: Scope::Write,
        }
    }
}

/// Stored in place of a scope for a browser in which the owner signed in.
const BROWSER: &str = "owner";

impl Engine {
    /// Lets a program in and returns its secret, which is not stored and cannot be shown again.
    pub fn add_token(
        &mut self,
        name: &str,
        scope: Scope,
        days: Option<u16>,
    ) -> Result<(Token, String)> {
        self.person("letting a program in")?;
        let name = name.trim();
        if name.is_empty() {
            return Err(EngineError::NoName);
        }
        self.new_token(name, scope.as_str(), days)
    }

    /// Signs the owner in for a browser. The caller has checked that it is the owner.
    pub fn add_browser(&mut self, days: u16) -> Result<String> {
        Ok(self.new_token("browser", BROWSER, Some(days))?.1)
    }

    fn new_token(&mut self, name: &str, scope: &str, days: Option<u16>) -> Result<(Token, String)> {
        let secret = secret()?;
        let token = self.store.add_token(name, scope, &hash(&secret), days)?;
        Ok((token, secret))
    }

    pub fn tokens(&self) -> Result<Vec<Token>> {
        self.owner()?;
        Ok(self.store.tokens()?)
    }

    pub fn revoke_token(&mut self, number: u32) -> Result<()> {
        self.person("revoking a token")?;
        Ok(self.store.remove_token(number)?)
    }

    /// Whom a secret belongs to. A program is always an agent, whatever it calls itself.
    pub fn session(&self, secret: &str) -> Result<Session> {
        // Looked up by hash, so the time it takes says nothing about the secret.
        let token = self.store.token(&hash(secret))?;
        let token = token.ok_or(EngineError::UnknownToken)?;
        if token.scope == BROWSER {
            return Ok(Session::owner(Actor {
                kind: ActorKind::Human,
                name: ActorKind::Human.as_str().to_owned(),
            }));
        }
        let scope = Scope::ALL.into_iter().find(|s| s.as_str() == token.scope);
        Ok(Session {
            actor: Actor {
                kind: ActorKind::Agent,
                name: token.name,
            },
            viewer: Viewer::Owner,
            scope: scope.ok_or(EngineError::UnknownToken)?,
        })
    }

    /// Everything from now on is done in the name of `session`.
    pub fn act_as(&mut self, session: Session) {
        self.session = session;
    }
}

/// A new secret of 256 random bits.
pub fn secret() -> Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|e| EngineError::NoRandomness(e.to_string()))?;
    Ok(PREFIX.to_owned() + &hex(&bytes))
}

/// The secret has more randomness than can be guessed, so a fast hash is enough.
fn hash(secret: &str) -> String {
    hex(&Sha256::digest(secret))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}
