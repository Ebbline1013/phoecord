//! `phoecord dev …`: developer tools. Each subcommand lives in its own file.

mod inspect_pe;

use anyhow::Result;
use clap::Subcommand;
use phoecord_i18n::Localizer;

#[derive(Subcommand)]
pub enum DevCmd {
    /// Read-only inspection of a PE executable: imports, DLL search restrictions, sections.
    InspectPe(inspect_pe::InspectPeArgs),
}

pub fn run(cmd: DevCmd, l10n: &Localizer) -> Result<()> {
    match cmd {
        DevCmd::InspectPe(args) => inspect_pe::run(args, l10n),
    }
}
