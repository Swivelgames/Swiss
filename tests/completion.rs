mod support;

use std::{fs, path::Path};
use support::{cli, command};

fn candidates(root: &Path, words: &[&str], index: usize) -> Vec<String> {
	let output = command(root)
		.env("TRINE_COMPLETE", "zsh")
		.env_remove("TRINE_COMPLETE_METADATA")
		.env("_CLAP_COMPLETE_INDEX", index.to_string())
		.args(["--", "swiss"])
		.args(words)
		.output()
		.unwrap();
	assert!(output.status.success());
	assert!(output.stderr.is_empty());
	String::from_utf8(output.stdout)
		.unwrap()
		.lines()
		.map(str::to_owned)
		.collect()
}

#[test]
fn scripts_paths_and_commands_work_before_initialization() {
	let root = tempfile::tempdir().unwrap();
	let root = root.path();
	fs::create_dir(root.join("example dir")).unwrap();
	fs::write(root.join("example-file"), "").unwrap();

	for shell in ["bash", "zsh", "fish", "powershell"] {
		let output = command(root).args(["completion", shell]).output().unwrap();
		assert!(output.status.success());
		assert!(
			String::from_utf8(output.stdout)
				.unwrap()
				.contains("TRINE_COMPLETE")
		);
	}
	assert_eq!(candidates(root, &["unc"], 1), ["unclaim"]);
	for path in ["example-file", "-", "="] {
		assert_eq!(
			candidates(root, &[path, ""], 2),
			candidates(root, &["check", path, ""], 3)
		);
	}
	assert!(candidates(root, &["example-file", "--work"], 2).contains(&"--workspace".into()));
	for words in [
		&["exam"][..],
		&["check", "exam"],
		&["claim", "exam"],
		&["claim", "--reserve", "exam"],
	] {
		let paths = candidates(root, words, words.len());
		assert!(
			paths
				.iter()
				.any(|p| p.trim_end_matches(['/', '\\']) == "example dir")
		);
		assert!(paths.contains(&"example-file".into()));
	}
	for words in [
		&["init", "exam"][..],
		&["--workspace", "exam"],
		&["claim", "--workspace", "exam"],
	] {
		let paths = candidates(root, words, words.len());
		assert_eq!(paths.len(), 1);
		assert_eq!(paths[0].trim_end_matches(['/', '\\']), "example dir");
	}
	assert!(candidates(root, &["unclaim", "abc"], 2).is_empty());
	assert!(!root.join(".swiss").exists());
}

#[test]
fn claim_ids_follow_workspace_selection_and_disappear_after_release() {
	let root = tempfile::tempdir().unwrap();
	let root = root.path();
	let inner = root.join("nested");
	cli(root, &["init"], 0);
	cli(root, &["init", "nested"], 0);
	let outer = cli(root, &["claim", "--reserve", "file"], 0);
	let other = cli(&inner, &["claim", "--reserve", "file"], 0);
	let id = outer["claim_id"].as_str().unwrap();
	let prefix = &id[..8];
	let nested = other["claim_id"].as_str().unwrap();
	let descendant = inner.join("child");
	fs::create_dir(&descendant).unwrap();
	assert_eq!(candidates(&descendant, &["unclaim", nested], 2), [nested]);

	for (words, index) in [
		(vec!["--workspace", "..", "unclaim", prefix], 4),
		(vec!["--workspace=..", "claim", "--claim-id", prefix], 4),
		(vec!["unclaim", prefix, "--workspace", ".."], 2),
		(vec!["claim", "--workspace=..", "--claim-id", prefix], 4),
	] {
		assert_eq!(candidates(&inner, &words, index), [id]);
	}
	assert!(candidates(root, &["unclaim", prefix, "--workspace=absent"], 2).is_empty());
	assert_eq!(
		candidates(
			&inner,
			&["--workspace=..", "unclaim", nested, "--workspace=."],
			3
		),
		[nested]
	);
	cli(root, &["unclaim", id], 0);
	assert!(candidates(root, &["unclaim", prefix], 2).is_empty());
}

#[test]
fn shells_receive_claim_descriptions_separately_from_ids() {
	let fixture = tempfile::tempdir().unwrap();
	let root = fixture.path();
	cli(root, &["init"], 0);
	let result = cli(
		root,
		&[
			"claim",
			"--owner",
			"alice",
			"--reserve",
			"api",
			"--reserve",
			"web",
		],
		0,
	);
	let id = result["claim_id"].as_str().unwrap();
	let description = "alice · api (+1 more)";
	let child = root.join("child");
	fs::create_dir(&child).unwrap();

	for (shell, expected) in [
		("bash", id.to_owned()),
		("fish", format!("{id}\t{description}")),
		("powershell", format!("{id}\t{description}")),
		("zsh", format!("Active claims\n{id}\n{description}\n")),
	] {
		for (cwd, args) in [
			(root, &["unclaim", id][..]),
			(child.as_path(), &["--workspace=..", "unclaim", id]),
		] {
			let output = command(cwd)
				.env("TRINE_COMPLETE", shell)
				.env("TRINE_COMPLETE_METADATA", "1")
				.env("_CLAP_COMPLETE_INDEX", args.len().to_string())
				.args(["--", "swiss"])
				.args(args)
				.output()
				.unwrap();
			assert!(output.status.success(), "{shell} from {cwd:?}: {output:?}");
			assert_eq!(
				String::from_utf8(output.stdout).unwrap(),
				expected,
				"{shell} from {cwd:?}"
			);
		}
	}
}

#[test]
fn bash_routes_shorthand_using_decoded_words_and_cursor() {
	let fixture = tempfile::tempdir().unwrap();
	let root = fixture.path();
	let query = |line: &str, words: &[&str], cursor: usize, point: usize| {
		let output = command(root)
			.env("TRINE_COMPLETE", "bash")
			.env("TRINE_COMPLETE_LINE", line)
			.env("TRINE_COMPLETE_POINT", point.to_string())
			.env("_CLAP_COMPLETE_INDEX", cursor.to_string())
			.env_remove("TRINE_COMPLETE_QUOTE")
			.env_remove("TRINE_COMPLETE_WORD")
			.args(["--", "swiss"])
			.args(words)
			.output()
			.unwrap();
		assert!(output.status.success());
		assert!(output.stderr.is_empty());
		String::from_utf8(output.stdout).unwrap()
	};

	for (prefix, expected) in [("unc", ""), ("--work", "--workspace")] {
		let shorthand = format!("swiss --workspace=. 'my file' {prefix}");
		let explicit = format!("swiss --workspace=. check 'my file' {prefix}");
		let result = query(
			&shorthand,
			&["--workspace", "=", ".", "my file", prefix],
			5,
			shorthand.len(),
		);
		assert_eq!(result, expected);
		assert_eq!(
			result,
			query(
				&explicit,
				&["--workspace", "=", ".", "check", "my file", prefix],
				6,
				explicit.len()
			)
		);
	}

	// The word under the cursor remains open, even with later words on the line.
	fs::write(root.join("unclaimed-file"), "").unwrap();
	let line = "swiss --workspace=. unc --json";
	let result = query(
		line,
		&["--workspace", "=", ".", "unc", "--json"],
		4,
		line.find(" --json").unwrap(),
	);
	let suggestions: Vec<_> = result.split('\u{b}').collect();
	assert!(suggestions.contains(&"unclaim"));
	assert!(suggestions.contains(&"unclaimed-file"));
}
