use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub fn path(root: &Path, name: &str) -> Result<PathBuf> {
    let mut p = root.to_owned();
    for s in name.split('/') {
        ensure!(
            !s.is_empty() && !s.starts_with('.') && !s.contains(['\\', ':', '\0']),
            "Недопустимый путь {name}"
        );
        p.push(s);
        ensure!(!p.is_symlink(), "Ссылка {name}");
    }
    Ok(p)
}
pub fn write(p: &Path, text: &str) -> Result<()> {
    let dir = p.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut t = tempfile::NamedTempFile::new_in(dir)?;
    t.write_all(text.as_bytes())?;
    t.as_file().sync_all()?;
    t.persist(p)?;
    fs::File::open(dir)?.sync_all()?;
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    old: String,
    new: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    file: String,
    create: Option<String>,
    edits: Option<Vec<Edit>>,
    delete: Option<bool>,
    rename: Option<String>,
}
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Request {
    Group { files: Vec<Item> },
    Single(Item),
    Undo { file: String, undo: bool },
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Change {
    file: String,
    before: Option<String>,
    after: Option<String>,
}
type Plan = Vec<Change>;
fn read(p: &Path) -> Result<Option<String>> {
    if p.try_exists()? {
        Ok(Some(fs::read_to_string(p)?))
    } else {
        Ok(None)
    }
}
fn plan(root: &Path, input: &str) -> Result<Plan> {
    let items = match serde_json::from_str(input)? {
        Request::Group { files } => files,
        Request::Single(i) => vec![i],
        Request::Undo { file, undo } => {
            let p = reverse(root)?;
            ensure!(
                undo && p.len() == 1 && p[0].file == file,
                "Последняя группа не соответствует undo"
            );
            return Ok(p);
        }
    };
    ensure!(!items.is_empty(), "Пустой пакет");
    let mut result = Plan::new();
    for Item {
        file,
        create,
        edits,
        delete,
        rename,
    } in items
    {
        ensure!(!result.iter().any(|c| c.file == file), "Повтор {file}");
        let p = path(root, &file)?;
        let before = read(&p)?;
        if delete.is_some() || rename.is_some() {
            ensure!(
                create.is_none()
                    && edits.is_none()
                    && before.is_some()
                    && ((delete == Some(true) && rename.is_none())
                        || (delete.is_none() && rename.is_some())),
                "Конфликт операции {file}"
            );
            ensure!(file != "base.json", "Манифест обязателен");
            if let Some(to) = rename {
                ensure!(
                    !path(root, &to)?.try_exists()? && !result.iter().any(|c| c.file == to),
                    "Занято {to}"
                );
                result.push(Change {
                    file: to,
                    before: None,
                    after: before.clone(),
                });
            }
            result.push(Change {
                file,
                before,
                after: None,
            });
            continue;
        }
        let after = match (create, edits, &before) {
            (Some(s), None, None) => s,
            (None, Some(edits), Some(src)) if !edits.is_empty() => {
                let mut spans = Vec::new();
                for Edit { old, new } in edits {
                    ensure!(!old.is_empty(), "Пустой old");
                    let a = src
                        .find(&old)
                        .ok_or_else(|| anyhow::anyhow!("Нет совпадения в {file}"))?;
                    ensure!(
                        !src[a + old.chars().next().unwrap().len_utf8()..].contains(&old),
                        "Неоднозначно в {file}"
                    );
                    spans.push((a, a + old.len(), new));
                }
                spans.sort_by_key(|s| s.0);
                let mut s = src.clone();
                let mut end = s.len();
                for (a, b, new) in spans.into_iter().rev() {
                    ensure!(b <= end, "Пересечение в {file}");
                    s.replace_range(a..b, &new);
                    end = a;
                }
                s
            }
            _ => anyhow::bail!("Конфликт файла {file}"),
        };
        result.push(Change {
            file,
            before,
            after: Some(after),
        });
    }
    for c in &result {
        let p = path(root, &c.file)?;
        ensure!(
            !result
                .iter()
                .any(|other| other.file != c.file && p.starts_with(root.join(&other.file))),
            "Конфликт каталогов"
        );
        let mut dir = p.parent().unwrap();
        while !dir.try_exists()? {
            dir = dir.parent().unwrap();
        }
        tempfile::NamedTempFile::new_in(dir)?;
    }
    Ok(result)
}
fn history(root: &Path) -> Result<Vec<Plan>> {
    Ok(serde_json::from_str(
        &read(&root.join(".history"))?.unwrap_or("[]".into()),
    )?)
}
fn reverse(root: &Path) -> Result<Plan> {
    let mut p = history(root)?
        .pop()
        .ok_or_else(|| anyhow::anyhow!("Нет истории"))?;
    for c in &mut p {
        std::mem::swap(&mut c.before, &mut c.after);
    }
    Ok(p)
}
fn restore(root: &Path, p: &Plan, forward: bool) -> Result<()> {
    for c in p {
        let dest = path(root, &c.file)?;
        match if forward { &c.after } else { &c.before } {
            Some(s) => write(&dest, s)?,
            None if dest.try_exists()? => {
                fs::remove_file(&dest)?;
                fs::File::open(dest.parent().unwrap())?.sync_all()?;
            }
            None => (),
        }
    }
    Ok(())
}
pub fn recover(root: &Path) -> Result<()> {
    let j = root.join(".journal");
    if let Some(data) = read(&j)? {
        let (p, h): (Plan, String) = serde_json::from_str(&data)?;
        restore(root, &p, false)?;
        write(&root.join(".history"), &h)?;
        fs::remove_file(j)?;
        fs::File::open(root)?.sync_all()?;
    }
    Ok(())
}
pub fn command(root: &Path, cmd: &str, input: &str) -> Result<String> {
    let preview = root.join(".preview");
    if cmd == "preview" {
        if preview.try_exists()? {
            fs::remove_file(&preview)?;
        }
        let p = plan(root, input)?;
        let json = serde_json::to_string_pretty(&p)?;
        write(&preview, &serde_json::to_string(&(input, p))?)?;
        return Ok(json);
    }
    let mut h = history(root)?;
    let original = serde_json::to_string(&h)?;
    let p = if cmd == "undo" {
        let p = reverse(root)?;
        h.pop();
        p
    } else {
        let (source, p): (String, Plan) = serde_json::from_str(&fs::read_to_string(&preview)?)?;
        ensure!(
            source == input && plan(root, input)? == p,
            "Повторите проверку"
        );
        if matches!(
            serde_json::from_str::<Request>(input)?,
            Request::Undo { .. }
        ) {
            h.pop();
        } else {
            h.push(p.clone());
        }
        fs::remove_file(preview)?;
        p
    };
    for c in &p {
        ensure!(
            read(&path(root, &c.file)?)? == c.before,
            "Файл изменён {}",
            c.file
        );
    }
    let j = root.join(".journal");
    write(&j, &serde_json::to_string(&(&p, original))?)?;
    let result = restore(root, &p, true)
        .and_then(|_| write(&root.join(".history"), &serde_json::to_string(&h)?));
    if let Err(e) = result {
        recover(root)?;
        return Err(e);
    }
    fs::remove_file(j)?;
    fs::File::open(root)?.sync_all()?;
    Ok(format!("Изменено файлов — {}", p.len()))
}
