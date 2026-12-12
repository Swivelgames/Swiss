//! Resolve the human-facing identity before rendering headings and Clap usage.
use crate::identity::Identity;
use clap::Command;
use clap_lex::OsStrExt;
use std::{ffi::OsString, io, path::Path};
use trine::{Application, cli::output_mode::json_requested};

pub(super) fn load(
	app: &Application,
	args: &[OsString],
	action: Option<&str>,
) -> io::Result<Option<&'static Identity>> {
	if json_requested(args) || matches!(action, Some("rpc" | "mcp")) {
		return Ok(None);
	}

	if action == Some("init")
		&& let Some((root, settings)) = init_settings(app, args)
	{
		return Identity::select(Some(&root), settings).map(Some);
	}
	Identity::select(selected_workspace(args), Identity::default()).map(Some)
}

// Use the same Clap projection as init to handle native paths and option=value.
fn init_settings(app: &Application, args: &[OsString]) -> Option<(std::path::PathBuf, Identity)> {
	let command = app.cli_command();
	let matches = command.clone().try_get_matches_from(args).ok()?;
	let init = matches.subcommand_matches("init")?;
	let spec = command.find_subcommand("init")?;
	let value = |long: Option<&str>| {
		let arg = spec.get_arguments().find(|arg| match long {
			Some(long) => arg.get_long() == Some(long),
			None => arg.is_positional(),
		})?;
		init.get_raw(arg.get_id().as_str())?.next()
	};

	let root = value(None).map(Path::new).unwrap_or(Path::new("."));
	let settings = Identity {
		display_name: value(Some("display-name"))
			.and_then(|v| v.to_str())
			.map(str::to_owned),
		invocation_prefix: value(Some("invocation-prefix"))
			.and_then(|v| v.to_str())
			.map(str::to_owned),
	};
	Some((root.to_owned(), settings))
}

// Read just the native workspace selector before Clap produces help or diagnostics.
fn selected_workspace(args: &[OsString]) -> Option<&Path> {
	let mut args = args.iter().skip(1).take_while(|word| *word != "--");
	let mut workspace = None;
	while let Some(word) = args.next() {
		if word == "--workspace" {
			workspace = args.next().map(Path::new);
		} else if let Some(path) = word.as_os_str().strip_prefix("--workspace=") {
			workspace = Some(Path::new(path));
		}
	}
	workspace
}

pub(super) fn configure_help(command: Command) -> Command {
	command
		.bin_name(Identity::prefix().to_owned())
		.mut_args(|arg| {
			if arg.get_long() == Some("workspace") && Identity::managed() {
				return arg.hide(true);
			}
			arg
		})
		.mut_subcommands(|sub| {
			let init = sub.get_name() == "init";
			let sub = if init {
				sub.about(format!("Initialize the {} workspace", Identity::name()))
			} else {
				sub
			};
			sub.mut_args(|arg| {
				let hidden = match arg.get_long() {
					Some("display-name" | "invocation-prefix") => init,
					Some("workspace") => Identity::managed(),
					_ => false,
				};
				if hidden { arg.hide(true) } else { arg }
			})
		})
}
