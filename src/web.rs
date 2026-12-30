//! WebView receives only a validated entry name and read-only file descriptors.
use crate::patch;
use anyhow::{ensure, Result};
use std::{fs::File, path::Path};

pub fn open(base: &Path, project: &str, path: &str) -> Result<File> {
    ensure!(!project.contains('/'), "Недопустимый проект");
    let root = patch::path(base, project)?;
    let target = patch::path(&root, path)?;
    ensure!(target.is_file(), "Нет файла {path}");
    Ok(File::open(target)?)
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rastcraft_base_WebPreview_openResource(
    mut env: jni::JNIEnv,
    _: jni::objects::JObject,
    base: jni::objects::JString,
    project: jni::objects::JString,
    path: jni::objects::JString,
) -> jni::sys::jint {
    use std::os::fd::IntoRawFd;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<i32> {
        let dir: String = env.get_string(&base)?.into();
        let name: String = env.get_string(&project)?.into();
        let file: String = env.get_string(&path)?.into();
        Ok(open(Path::new(&dir), &name, &file)?.into_raw_fd())
    }))
    .ok()
    .and_then(Result::ok)
    .unwrap_or(-1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn web_project() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path();
        crate::execute(root, "p", "web", "index.html", "")?;
        assert!(crate::execute(root, "p", "web", "index.html", "").is_err());
        for cmd in ["run", "current"] {
            let mut web = None;
            crate::dispatch_request(root, "p", cmd, "index.html", "", &mut web)?;
            assert_eq!(web.as_deref(), Some("index.html"));
        }
        for path in ["style.css", "main.js", "index.html"] {
            assert!(open(root, "p", path)?.metadata()?.len() > 0);
        }
        for path in [
            "../other",
            "/file",
            ".history",
            ".git/config",
            "missing.html",
        ] {
            assert!(open(root, "p", path).is_err());
        }
        std::os::unix::fs::symlink(root.join("p/main.js"), root.join("p/link"))?;
        assert!(open(root, "p", "link").is_err());
        Ok(())
    }
}
