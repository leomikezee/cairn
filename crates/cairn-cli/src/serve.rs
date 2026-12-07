//! `cairn serve` serves the web app. The crate `cairn-serve` has the server
//! and the web UI. This module reads the settings and starts the server.

use std::net::SocketAddr;

use crate::app::{CliError, CliResult, Ctx, read_clock};
use crate::config::TOKEN_VARIABLE;

/// Serves the web app for the vault of `ctx` until the person stops the
/// command. `listen` overrides the address in the config file.
pub fn run(ctx: &mut Ctx<'_>, listen: Option<SocketAddr>) -> CliResult<()> {
    let options = cairn_serve::Options {
        vault: ctx.storage.root().to_path_buf(),
        listen: listen.unwrap_or(ctx.config.serve.listen),
        // This function reads the environment and `main.rs` does not,
        // because only this command needs the token.
        token: ctx
            .config
            .token(std::env::var(TOKEN_VARIABLE).ok().as_deref()),
        theme: ctx.config.serve.theme,
        mode: ctx.config.serve.mode,
        // The server reads the clock at each request, as the full-screen
        // interface does at each tick.
        clock: read_clock,
    };
    let vault = options.vault.display().to_string();
    let out = &mut *ctx.out;
    let mut printed = Ok(());
    cairn_serve::run(options, |address| {
        printed = writeln!(out, "serving {vault} at http://{address}\nstop with Ctrl+C")
            .and_then(|()| out.flush());
    })
    .map_err(|error| CliError::Message(error.to_string()))?;
    printed?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::app::testing::cairn;

    #[test]
    fn an_address_for_other_computers_needs_a_token() {
        let vault = tempfile::tempdir().unwrap();
        let error = cairn(vault.path(), &["serve", "--listen", "0.0.0.0:4127"]).unwrap_err();
        assert!(error.to_string().contains("token"), "{error}");
    }
}
