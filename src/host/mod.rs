//! Host commands and the bare-path shorthand around Trine's action catalog.
mod presentation;

use crate::{actions, completion, selectors};
use clap::{Arg, Command, error::ErrorKind};
use std::{error::Error, ffi::OsString};
use trine::{
	Cancellation,
	application::{Application, CliViewContext, json::JsonResponse},
	cli::{Parsed, output_mode::json_requested},
	error::FailureKind,
	mcp, rpc,
};

/// Select completion, stdio serving or a command-line action from native arguments.
pub fn run(mut args: Vec<OsString>) -> Result<u8, Box<dyn Error>> {
	let mut app = actions::application()?;
	let output = CliViewContext::default();

	if trine::cli::completion::requested() {
		let bytes = completion::reply(presentation::configure_help(command(&app)), args);
		output.stdout.write_all(&bytes)?;
		return Ok(0);
	}

	if args.len() == 1 {
		args.push("--help".into());
	}
	let index = select_action(&mut args);
	let action = args.get(index).and_then(|word| word.to_str());
	let settings = presentation::load(&app, &args, action)?;

	if output.stdout.is_terminal()
		&& settings
			.and_then(|identity| identity.display_name.as_ref())
			.is_none()
	{
		app.cli_heading(actions::heading(&output.stdout));
	}

	match action {
		Some("help" | "-h" | "--help" | "-V" | "--version" | "rpc" | "mcp" | "completion") => {
			run_host(&mut app, &args, &output)
		}
		_ => run_action(&app, args, output),
	}
}

fn run_host(
	app: &mut Application,
	args: &[OsString],
	output: &CliViewContext,
) -> Result<u8, Box<dyn Error>> {
	let mut command = presentation::configure_help(command(app));
	let matches = match command.clone().try_get_matches_from(args) {
		Ok(matches) => matches,
		Err(error)
			if matches!(
				error.kind(),
				ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
			) =>
		{
			output.stdout.write_all(error.to_string().as_bytes())?;
			return Ok(0);
		}
		Err(error) => return Err(error.into()),
	};

	if let Some(matches) = matches.subcommand_matches("completion") {
		if json_requested(args) {
			return Err("--json cannot be combined with completion".into());
		}
		let shell = matches.get_one::<String>("shell").expect("required shell");
		let script =
			trine::cli::completion::generate(&mut command, shell.parse().expect("validated shell"));
		output.stdout.write_all(&script)?;
		return Ok(0);
	}

	app.configure_server(&matches)?;
	let shutdown = Cancellation::new();
	match matches.subcommand_name() {
		Some("mcp") => mcp::run_stdio(app, shutdown)?,
		Some("rpc") => rpc::run_stdio(app, shutdown)?,
		_ => unreachable!("host dispatch handles display, completion, MCP and RPC"),
	}
	Ok(0)
}

fn command(app: &Application) -> Command {
	let shell =
		Arg::new("shell")
			.required(true)
			.value_parser(["bash", "zsh", "fish", "powershell"]);
	app.cli_command()
		.about(format!(
			"Coordinate filesystem claims. Use {} check <path> to check a path.",
			crate::identity::Identity::prefix()
		))
		.subcommand(Command::new("rpc").about("Serve JSON-RPC on stdio"))
		.subcommand(Command::new("mcp").about("Serve MCP tools on stdio"))
		.subcommand(
			Command::new("completion")
				.about("Print shell completion registration")
				.arg(shell),
		)
}

fn select_action(args: &mut Vec<OsString>) -> usize {
	let index = selectors::action_index(args);
	if args
		.get(index)
		.is_some_and(|word| !selectors::is_explicit_action(word))
	{
		args.insert(index, "check".into());
	}
	index
}

fn run_action(
	app: &Application,
	args: Vec<OsString>,
	output: CliViewContext,
) -> Result<u8, Box<dyn Error>> {
	let json = json_requested(&args);
	if args
		.iter()
		.take_while(|arg| *arg != "--")
		.any(|arg| arg == "--help" || arg == "-h")
		&& let Err(error) = presentation::configure_help(command(app)).try_get_matches_from(&args)
		&& error.kind() == ErrorKind::DisplayHelp
	{
		output.stdout.write_all(error.to_string().as_bytes())?;
		return Ok(0);
	}
	let mut args = args;
	args[0] = crate::identity::Identity::prefix().into();
	let parsed = match app.parse_cli(args) {
		Ok(parsed) => parsed,
		Err(error) if json => {
			JsonResponse::failure(FailureKind::InvalidInput, error.to_string())
				.write(&output.stdout)?;
			return Ok(1);
		}
		Err(error) => return Err(error.into()),
	};
	match parsed {
		Parsed::Display(text) => {
			output.stdout.write_all(text.as_bytes())?;
			Ok(0)
		}
		Parsed::Input(prepared) => {
			let report = prepared.run(output, Cancellation::new())?;
			Ok(report.exit_code())
		}
	}
}
