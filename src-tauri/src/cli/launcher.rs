use std::{
    env, fs,
    io::{self, Write},
    path::Path,
};

pub(super) fn install() -> io::Result<String> {
    let dir = dirs::home_dir()
        .ok_or_else(|| io::Error::other("Home folder unavailable"))?
        .join(".local/bin");
    let exe = env::current_exe()?;
    #[cfg(target_os = "linux")]
    let exe = env::var_os("APPIMAGE")
        .map(std::path::PathBuf::from)
        .unwrap_or(exe);
    write(&dir, &exe)
}

fn write(dir: &Path, exe: &Path) -> io::Result<String> {
    let exe = exe
        .to_str()
        .filter(|s| !s.contains(['\n', '\r']))
        .ok_or_else(|| io::Error::other("Unsupported application path"))?;
    #[cfg(unix)]
    let (name, marker, body) = (
        "asm",
        "#!/bin/sh\n# Script Manager for Affinity CLI\n",
        format!("exec '{}' --cli \"$@\"\n", exe.replace('\'', "'\\''")),
    );
    #[cfg(windows)]
    let (name, marker, body) = (
        "asm.cmd",
        "@echo off\r\nrem Script Manager for Affinity CLI\r\n",
        format!(
            "setlocal DisableDelayedExpansion\r\n\"{}\" --cli %*\r\nexit /b %errorlevel%\r\n",
            exe.replace('%', "%%")
        ),
    );
    fs::create_dir_all(dir)?;
    let path = dir.join(name);
    let managed = match fs::symlink_metadata(&path) {
        Ok(meta)
            if meta.is_file()
                && meta.len() < 16384
                && fs::read_to_string(&path)?.starts_with(marker) =>
        {
            true
        }
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("Refusing to overwrite {}", path.display()),
            ));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(e),
    };
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    write!(tmp, "{marker}{body}")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))?;
    }
    if managed {
        tmp.persist(&path)?;
    } else {
        tmp.persist_noclobber(&path)?;
    }
    Ok(path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_replace_our_own_launcher() {
        let dir = tempfile::tempdir().unwrap();
        let install = || write(dir.path(), Path::new("User's Script Manager"));
        let path = install().unwrap();
        install().unwrap();
        fs::write(&path, "someone else's program").unwrap();
        assert!(install().is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "someone else's program");
    }
}
