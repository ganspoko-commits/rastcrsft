#[path = "../../src/patch.rs"]
mod patch;
use jni::{
    objects::{JObject, JString},
    sys::jstring,
    JNIEnv,
};
#[no_mangle]
pub extern "system" fn Java_dev_rastcraft_base_MainActivity_patchCommand(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    cmd: JString,
    data: JString,
) -> jstring {
    let result = (|| -> anyhow::Result<String> {
        let dir = std::path::PathBuf::from(String::from(env.get_string(&root)?));
        let op = String::from(env.get_string(&cmd)?);
        let input = String::from(env.get_string(&data)?);
        anyhow::ensure!(
            dir.is_dir()
                && !dir.is_symlink()
                && matches!(op.as_str(), "preview" | "apply" | "undo")
        );
        patch::recover(&dir)?;
        patch::command(&dir, &op, &input)
    })();
    let response = match result {
        Ok(s) => serde_json::json!({"ok":s}),
        Err(e) => serde_json::json!({"error":e.to_string()}),
    };
    env.new_string(response.to_string())
        .map(|x| x.into_raw())
        .unwrap_or_default()
}
#[test]
fn transaction() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let a = dir.join("a.gd");
    let b = dir.join("b.gd");
    let c = dir.join("c.gd");
    std::fs::write(&a, "A").unwrap();
    std::fs::write(&b, "B").unwrap();
    let p = r#"{"files":[{"file":"a.gd","rename":"c.gd"},{"file":"b.gd","delete":true}]}"#;
    patch::command(dir, "preview", p).unwrap();
    patch::command(dir, "apply", p).unwrap();
    assert!(!a.exists() && !b.exists() && c.exists());
    std::fs::write(&c, "conflict").unwrap();
    assert!(patch::command(dir, "undo", "").is_err());
    std::fs::write(&c, "A").unwrap();
    patch::command(dir, "undo", "").unwrap();
    assert!(a.exists() && b.exists() && !c.exists());
}
