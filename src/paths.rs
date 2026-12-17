//! Claims record resolved locations. A future path may have an ordinary missing tail.
pub mod names;

use crate::problem::{Code, Problem};
use std::{
	fs, io,
	path::{Component, Path, PathBuf},
};
use trine::NativePath;

/// Whether an ordinary missing path suffix is valid for this request.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Requirement {
	Existing,
	MayBeMissing,
}

/// The caller’s original spelling paired with the resolved path used for coverage.
pub struct Target {
	pub supplied: NativePath,
	pub resolved: NativePath,
}

/// Resolve existing components through the filesystem and optionally retain a missing tail.
pub fn resolve(input: NativePath, requirement: Requirement) -> Result<Target, Problem> {
	let path = input.as_path();
	if path.as_os_str().is_empty() {
		return Err(Problem::new(Code::InvalidInput, "Supply a non-empty path."));
	}

	let absolute = if path.is_absolute() {
		path.to_owned()
	} else {
		let cwd =
			std::env::current_dir().map_err(|e| Problem::at(Code::PathUnresolved, path, e))?;
		cwd.join(path)
	};
	if !absolute.is_absolute() {
		return Err(Problem::at(
			Code::PathUnresolved,
			path,
			"supply an absolute or working-directory-relative path",
		));
	}

	let mut resolved = PathBuf::new();
	for component in absolute.components() {
		match component {
			Component::Prefix(prefix) => {
				resolved.push(prefix.as_os_str());
				continue;
			}
			Component::CurDir => continue,
			Component::ParentDir => {
				// Let the OS check traversal (including permissions) through an
				// existing parent before collapsing ".." in the resolved location.
				let parent = resolved.join("..");
				match fs::metadata(&parent) {
					Ok(_) => {}
					Err(e)
						if requirement == Requirement::MayBeMissing
							&& e.kind() == io::ErrorKind::NotFound => {}
					Err(e) => return Err(Problem::at(Code::PathUnresolved, &parent, e)),
				}
				resolved.pop();
				continue;
			}
			other => resolved.push(other),
		}

		// lstat first so a dangling link cannot masquerade as an absent component.
		match fs::symlink_metadata(&resolved) {
			Ok(_) => {
				resolved = fs::canonicalize(&resolved)
					.map_err(|e| Problem::at(Code::PathUnresolved, &resolved, e))?
			}
			Err(e) if e.kind() == io::ErrorKind::NotFound => {
				if requirement == Requirement::Existing {
					return Err(Problem::missing_path(path, &resolved));
				}
			}
			Err(e) => return Err(Problem::at(Code::PathUnresolved, &resolved, e)),
		}
	}
	// Path::components drops a final slash or ".". Ask the OS about the
	// original spelling too, so "file/" cannot acquire a regular file.
	match fs::metadata(&absolute) {
		Ok(_) => {}
		Err(e)
			if requirement == Requirement::MayBeMissing && e.kind() == io::ErrorKind::NotFound => {}
		Err(e) => return Err(Problem::at(Code::PathUnresolved, path, e)),
	}

	Ok(Target {
		supplied: input,
		resolved: native(resolved),
	})
}

/// Wrap an operating-system path for lossless transport through the hosts.
pub fn native(path: PathBuf) -> NativePath {
	NativePath::new(path).expect("filesystem paths and validated input contain no NUL")
}

/// Prefer a path relative to the first matching display root.
pub(crate) fn display_label<'a>(
	path: &'a Path,
	roots: impl IntoIterator<Item = &'a Path>,
) -> &'a Path {
	let Some(relative) = roots
		.into_iter()
		.find_map(|root| path.strip_prefix(root).ok())
	else {
		return path;
	};
	if relative.as_os_str().is_empty() {
		Path::new(".")
	} else {
		relative
	}
}
