//! The source libraries: the LDraw parts library and the LDCad Shadow Library.
//!
//! The tool uses fixed revisions of two GitHub repositories, so each run gives the same
//! pack. A copy goes into `data/`, which is not in the repository.

use std::path::{Path, PathBuf};
use std::process::Command;

/// One source library.
pub struct Source {
    folder: &'static str,
    url: &'static str,
    revision: &'static str,
    /// The part of the repository that has the library.
    path: &'static str,
}

/// The LDraw parts library of 2022-06, as a copy on GitHub. ldraw.org has only the newest version
/// of the library, so a build from there would change with each LDraw update.
pub const LDRAW: Source = Source {
    folder: "ldraw-parts-library",
    url: "https://github.com/gkjohnson/ldraw-parts-library.git",
    revision: "1f24cac1821b9a86a5a84cd3a40291aad24679b3",
    path: "complete/ldraw",
};

/// The LDCad Shadow Library with the connection data. Its files have the names of LDraw
/// files, and LDraw sometimes moves the shape of a part into a different file. So the
/// revision must be near the LDraw release of [`LDRAW`]. This one is for the release
/// 2022-03. [`shadow_name`] has the difference.
pub const SHADOW: Source = Source {
    folder: "LDCadShadowLibrary",
    url: "https://github.com/RolandMelkert/LDCadShadowLibrary.git",
    revision: "dae74c25df154b0b7a262ee4fe72ca351abe6850",
    path: "",
};

/// The name of the shadow file for an LDraw file. LDraw had the part 3023 as 3023b for
/// some time, and the shadow file kept that name.
pub fn shadow_name(name: &str) -> &str {
    match name {
        "s/3023s01.dat" => "s/3023bs01.dat",
        _ => name,
    }
}

impl Source {
    /// The commit that the tool uses.
    pub fn revision(&self) -> &str {
        self.revision
    }

    /// The folder of the library below `data`. It downloads the library if the folder
    /// does not have the correct revision.
    pub fn get(&self, data: &Path) -> Result<PathBuf, String> {
        let folder = data.join(self.folder);
        let library = folder.join(self.path);
        if git(&folder, &["rev-parse", "HEAD"]).is_ok_and(|head| head == self.revision)
            && library.join("parts").is_dir()
        {
            return Ok(library);
        }
        eprintln!("Downloading {} ...", self.url);
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        git(&folder, &["init", "--quiet"])?;
        if !self.path.is_empty() {
            git(&folder, &["sparse-checkout", "set", self.path])?;
        }
        let filter = "--filter=blob:none";
        git(&folder, &["fetch", "--quiet", "--depth=1", filter, self.url, self.revision])?;
        // Git gets the files of a partial copy from the remote with the name "origin".
        let _ = git(&folder, &["remote", "add", "origin", self.url]);
        git(&folder, &["config", "remote.origin.promisor", "true"])?;
        git(&folder, &["checkout", "--quiet", "--detach", self.revision])?;
        Ok(library)
    }
}

fn git(folder: &Path, args: &[&str]) -> Result<String, String> {
    // Without this test, git would use the repository of the game around `data/`.
    if args[0] != "init" && !folder.join(".git").exists() {
        return Err(format!("{} is not a git repository", folder.display()));
    }
    let output = Command::new("git").arg("-C").arg(folder).args(args).output();
    let output = output.map_err(|error| format!("could not start git: {error}"))?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git {}: {}", args.join(" "), error.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}
