//! Leading selectors are accepted before an action name or shorthand path.
use clap_lex::OsStrExt;
use std::ffi::{OsStr, OsString};

pub(crate) fn action_index(args: &[OsString]) -> usize {
	let mut index = 1;
	while let Some(arg) = args.get(index) {
		if arg == "--workspace" {
			index += 2;
		} else if arg == "--json" || arg.as_os_str().starts_with("--workspace=") {
			index += 1;
		} else {
			break;
		}
	}
	index
}

/// These words select a command or a display request. Other first positionals
/// are shorthand check targets, including a file whose name is a single dash.
pub(crate) fn is_explicit_action(word: &OsStr) -> bool {
	matches!(
		word.to_str(),
		Some(
			"init"
				| "check" | "claim"
				| "list" | "unclaim"
				| "completion"
				| "rpc" | "mcp"
				| "help" | "-h"
				| "--help" | "-V"
				| "--version"
		)
	)
}
