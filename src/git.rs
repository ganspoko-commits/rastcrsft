//! Project-local Git. No parent discovery, external helpers or network URLs.
use crate::{assets, patch, STOP};
use anyhow::{anyhow, bail, ensure, Context, Result};
use git2::{
    build::{CheckoutBuilder, CloneLocal, RepoBuilder},
    BranchType, DiffFormat, DiffOptions, ErrorCode, Repository, RepositoryInitOptions, Signature,
    Status, StatusOptions, Tree,
};
use std::{fs, path::Path, sync::atomic::Ordering};

const HELP:&str="git init | status | diff [--cached] | add PATH | add . | unstage | commit MESSAGE | log | branch [NAME] | switch NAME | merge NAME | clone NEW_PROJECT | fetch | pull | push";
fn open(root: &Path) -> Result<Repository> {
    let dir = root.join(".git");
    ensure!(
        dir.is_dir() && !dir.is_symlink(),
        "Сначала выполните git init"
    );
    let r = Repository::open(root)?;
    ensure!(
        r.path().canonicalize()? == dir.canonicalize()?
            && r.workdir().map(Path::canonicalize).transpose()? == Some(root.canonicalize()?),
        "Чужой каталог Git"
    );
    Ok(r)
}
fn allowed(path: &str) -> bool {
    path.split('/').all(|s| {
        let n = s.to_ascii_lowercase();
        !s.starts_with('.')
            && !matches!(
                n.as_str(),
                "local.properties"
                    | "id_rsa"
                    | "id_ed25519"
                    | "credentials.json"
                    | "keystore.properties"
            )
            && ![".jks", ".keystore", ".pem", ".key", ".p12", ".pfx"]
                .iter()
                .any(|e| n.ends_with(e))
    })
}
fn changes(repo: &Repository) -> Result<Vec<(String, Status)>> {
    let mut opts = StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false);
    let mut files = Vec::new();
    for e in repo.statuses(Some(&mut opts))?.iter() {
        let path = e.path().context("Требуется имя UTF-8")?;
        if allowed(path) {
            files.push((path.to_owned(), e.status()))
        }
    }
    Ok(files)
}
fn status(repo: &Repository) -> Result<String> {
    let mut lines = vec![repo
        .find_reference("HEAD")?
        .symbolic_target()
        .unwrap_or("HEAD")
        .trim_start_matches("refs/heads/")
        .to_owned()];
    for (name, s) in changes(repo)? {
        let x = if s.is_index_new() {
            'A'
        } else if s.is_index_modified() {
            'M'
        } else if s.is_index_deleted() {
            'D'
        } else {
            ' '
        };
        let y = if s.is_wt_new() {
            '?'
        } else if s.is_wt_modified() {
            'M'
        } else if s.is_wt_deleted() {
            'D'
        } else if s.is_conflicted() {
            'U'
        } else {
            ' '
        };
        lines.push(format!("{x}{y} {name}"));
    }
    if lines.len() == 1 {
        lines.push("Нет изменений".into())
    }
    Ok(lines.join("\n"))
}
fn diff(repo: &Repository, cached: bool) -> Result<String> {
    let mut opts = DiffOptions::new();
    if !cached {
        let paths = changes(repo)?;
        if paths.is_empty() {
            return Ok("Нет изменений".into());
        }
        opts.include_untracked(true)
            .show_untracked_content(true)
            .recurse_untracked_dirs(true)
            .disable_pathspec_match(true);
        for (path, _) in paths {
            opts.pathspec(path);
        }
    }
    let d = if cached {
        let head = repo.head().ok().map(|h| h.peel_to_tree()).transpose()?;
        repo.diff_tree_to_index(head.as_ref(), None, Some(&mut opts))?
    } else {
        repo.diff_index_to_workdir(None, Some(&mut opts))?
    };
    let mut out = String::new();
    let mut cut = false;
    let printed = d.print(DiffFormat::Patch, |_, _, line| {
        if STOP.load(Ordering::Relaxed) {
            return false;
        }
        if out.len() + line.content().len() > 512 * 1024 {
            cut = true;
            return false;
        }
        if matches!(line.origin(), '+' | '-' | ' ') {
            out.push(line.origin())
        }
        out.push_str(&String::from_utf8_lossy(line.content()));
        true
    });
    if cut {
        out.push_str("\n… Предпросмотр сокращён")
    } else {
        printed?
    }
    if out.is_empty() {
        out.push_str("Нет изменений")
    }
    Ok(out)
}
fn validate(tree: &Tree) -> Result<()> {
    let mut valid = true;
    tree.walk(git2::TreeWalkMode::PreOrder, |_, entry| {
        valid &= matches!(entry.filemode(), 0o040000 | 0o100644 | 0o100755)
            && entry
                .name()
                .is_some_and(|n| allowed(n) && !n.contains([':', '\\']));
        git2::TreeWalkResult::Ok
    })?;
    ensure!(
        valid,
        "Дерево содержит запрещённый путь, ссылку или подмодуль"
    );
    Ok(())
}
fn author(r: &Repository) -> Result<Signature<'static>> {
    Ok(r.signature()
        .or_else(|_| Signature::now("BASE", "base@localhost"))?)
}
fn update(r: &Repository, root: &Path, name: &str, merge: bool) -> Result<String> {
    ensure!(
        changes(r)?.is_empty(),
        "Сначала сохраните изменения коммитом"
    );
    let current = r.head()?.peel_to_commit()?;
    let branch = if merge && name.starts_with("origin/") {
        r.find_branch(name, BranchType::Remote)?
    } else {
        r.find_branch(name, BranchType::Local)?
    };
    let other = branch.get().peel_to_commit()?;
    let target = if merge {
        if current.id() == other.id() || r.graph_descendant_of(current.id(), other.id())? {
            return Ok("Уже объединено".into());
        }
        if r.graph_descendant_of(other.id(), current.id())? {
            other
        } else {
            let base = r.find_commit(r.merge_base(current.id(), other.id())?)?;
            let mut index = r.merge_trees(&base.tree()?, &current.tree()?, &other.tree()?, None)?;
            if index.has_conflicts() {
                let mut files = Vec::new();
                for c in index.conflicts()? {
                    let c = c?;
                    if let Some(e) = c.our.or(c.their).or(c.ancestor) {
                        files.push(String::from_utf8_lossy(&e.path).into_owned())
                    }
                }
                bail!("Конфликт. Рабочие файлы сохранены.\n{}", files.join("\n"))
            }
            let tree = r.find_tree(index.write_tree_to(r)?)?;
            let sig = author(r)?;
            let id = r.commit(
                None,
                &sig,
                &sig,
                &format!("Merge {name}"),
                &tree,
                &[&current, &other],
            )?;
            r.find_commit(id)?
        }
    } else {
        other
    };
    validate(&target.tree()?)?;
    let mut opts = CheckoutBuilder::new();
    opts.safe().overwrite_ignored(false);
    r.checkout_tree(target.as_object(), Some(&mut opts))?;
    let changed = if merge {
        r.head()
            .and_then(|mut h| h.set_target(target.id(), "BASE merge").map(|_| ()))
    } else {
        r.set_head(&format!("refs/heads/{name}"))
    };
    if let Err(e) = changed {
        r.checkout_tree(
            current.as_object(),
            Some(CheckoutBuilder::new().safe().overwrite_ignored(false)),
        )?;
        return Err(e.into());
    }
    assets::invalidate_project(root);
    status(r)
}

// Only exchange refs between sibling BASE projects. A reverse fetch avoids
// pushing directly to a non-bare worktree and never forces a branch update.
fn sync_local(r: &Repository, root: &Path, op: &str) -> Result<String> {
    let origin = r
        .find_remote("origin")
        .context("Сначала создайте локальный клон")?;
    let path = Path::new(origin.url().context("Нет адреса origin")?);
    ensure!(
        path.parent() == root.parent() && path != root && !path.is_symlink(),
        "Нужен локальный проект BASE"
    );
    let origin_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("Неверное имя проекта")?;
    ensure!(
        patch::path(
            root.parent().context("Нет рабочего пространства")?,
            origin_name
        )? == path,
        "Проверьте origin"
    );
    let sibling = open(path)?;
    let head = r.head()?;
    ensure!(head.is_branch(), "Нужна активная ветка");
    let name = head.shorthand().context("Имя ветки")?;
    let reference = format!("refs/heads/{name}");
    if op == "push" {
        ensure!(
            sibling.head()?.name() != Some(reference.as_str()),
            "Переключите ветку в исходном проекте или отправьте новую ветку"
        );
        // Check before transferring anything: never replace divergent history.
        match sibling.find_reference(&reference) {
            Ok(existing) => {
                let old = existing.peel_to_commit()?.id();
                let new = head.peel_to_commit()?.id();
                ensure!(
                    old == new || r.graph_descendant_of(new, old).unwrap_or(false),
                    "Ветка разошлась. Сначала выполните git pull"
                );
            }
            Err(e) if e.code() == ErrorCode::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        let mut remote = sibling.remote_anonymous(root.to_str().context("Путь проекта")?)?;
        remote.fetch(&[format!("{reference}:{reference}")], None, None)?;
        ensure!(
            sibling.refname_to_id(&reference)? == r.refname_to_id(&reference)?,
            "Ветка разошлась. Сначала выполните git pull"
        );
        return Ok(format!("Отправлена ветка {name}"));
    }
    let mut remote = r.remote_anonymous(path.to_str().context("Путь проекта")?)?;
    let tracking = format!("origin/{name}");
    remote.fetch(
        &[format!("{reference}:refs/remotes/{tracking}")],
        None,
        None,
    )?;
    ensure!(
        r.refname_to_id(&format!("refs/remotes/{tracking}"))?
            == sibling.refname_to_id(&reference)?,
        "История origin изменилась"
    );
    if op == "pull" {
        update(r, root, &tracking, true)
    } else {
        Ok(format!("Получена ветка {tracking}"))
    }
}

pub fn command(root: &Path, input: &str) -> Result<String> {
    let (op, arg) = input
        .trim()
        .split_once(char::is_whitespace)
        .map(|(op, s)| (op, s.trim()))
        .unwrap_or((input.trim(), ""));
    match op {
        "help" | "" => return Ok(HELP.into()),
        "init" => {
            ensure!(
                !root.join(".git").try_exists()? && !root.join(".git").is_symlink(),
                "Git уже подключён"
            );
            let r = Repository::init_opts(
                root,
                RepositoryInitOptions::new()
                    .initial_head("main")
                    .no_reinit(true),
            )?;
            patch::write(&r.path().join("info/exclude"),".*\n*.jks\n*.keystore\n*.pem\n*.key\n*.p12\n*.pfx\nlocal.properties\nkeystore.properties\ncredentials.json\nid_rsa\nid_ed25519\n")?;
            return status(&r);
        }
        "status" | "add" | "unstage" | "commit" | "log" | "branch" | "switch" | "merge"
        | "diff" | "clone" | "fetch" | "pull" | "push" => (),
        _ => bail!(HELP),
    }
    let r = open(root)?;
    match op {
        "status" => status(&r),
        "add" => {
            ensure!(!arg.is_empty(), "git add PATH или git add .");
            let mut idx = r.index()?;
            let mut found = false;
            for (file, s) in changes(&r)? {
                ensure!(!STOP.load(Ordering::Relaxed), "Остановлено");
                if arg != "." && file != arg {
                    continue;
                }
                let p = patch::path(root, &file)?;
                if s.is_wt_deleted() {
                    idx.remove_path(Path::new(&file))?
                } else if p.is_file() {
                    idx.add_path(Path::new(&file))?
                } else {
                    bail!("Недопустимый файл")
                }
                found = true;
            }
            ensure!(found, "Нет доступных изменений");
            idx.write()?;
            status(&r)
        }
        "unstage" => {
            let mut idx = r.index()?;
            match r.head() {
                Ok(h) => idx.read_tree(&h.peel_to_tree()?)?,
                Err(e) if e.code() == ErrorCode::UnbornBranch => idx.clear()?,
                Err(e) => return Err(e.into()),
            }
            idx.write()?;
            status(&r)
        }
        "commit" => {
            ensure!(!arg.is_empty(), "Укажите сообщение коммита");
            let mut idx = r.index()?;
            let tree = r.find_tree(idx.write_tree()?)?;
            validate(&tree)?;
            let parent = match r.head() {
                Ok(h) => Some(h.peel_to_commit()?),
                Err(e) if e.code() == ErrorCode::UnbornBranch => None,
                Err(e) => return Err(e.into()),
            };
            ensure!(
                parent
                    .as_ref()
                    .map_or(!tree.is_empty(), |p| p.tree_id() != tree.id()),
                "Нет подготовленных изменений. Используйте git add"
            );
            let sig = author(&r)?;
            let id = r.commit(
                Some("HEAD"),
                &sig,
                &sig,
                arg,
                &tree,
                &parent.iter().collect::<Vec<_>>(),
            )?;
            Ok(format!("{} {arg}", &id.to_string()[..10]))
        }
        "diff" => {
            ensure!(matches!(arg, "" | "--cached"), "git diff [--cached]");
            diff(&r, !arg.is_empty())
        }
        "log" => {
            let mut walk = r.revwalk()?;
            walk.push_head()?;
            let mut text = String::new();
            for id in walk {
                ensure!(!STOP.load(Ordering::Relaxed), "Остановлено");
                let c = r.find_commit(id?)?;
                text.push_str(&format!(
                    "{}  {}  {}\n",
                    &c.id().to_string()[..10],
                    c.author().name().unwrap_or("?"),
                    c.summary().unwrap_or("")
                ));
            }
            Ok(text)
        }
        "branch" => {
            if !arg.is_empty() {
                ensure!(
                    !arg.starts_with("origin/"),
                    "Префикс origin/ зарезервирован"
                );
                r.branch(arg, &r.head()?.peel_to_commit()?, false)?;
            }
            let mut names = vec![];
            for b in r.branches(Some(BranchType::Local))? {
                let (b, _) = b?;
                names.push(format!(
                    "{} {}",
                    if b.is_head() { "*" } else { " " },
                    b.name()?.unwrap_or("?")
                ))
            }
            Ok(names.join("\n"))
        }
        "switch" | "merge" => update(&r, root, arg, op == "merge"),
        "pull" | "push" | "fetch" => {
            ensure!(arg.is_empty(), "Поддерживается только локальный origin");
            sync_local(&r, root, op)
        }
        "clone" => {
            ensure!(!arg.contains('/'), "git clone ИМЯ_НОВОГО_ПРОЕКТА");
            let base = root.parent().context("Нет рабочего пространства")?;
            let dest = patch::path(base, arg)?;
            ensure!(!dest.try_exists()?, "Проект уже существует");
            validate(&r.head()?.peel_to_tree()?)?;
            let tmp = tempfile::tempdir_in(base)?;
            let copy = RepoBuilder::new()
                .clone_local(CloneLocal::NoLinks)
                .clone(root.to_str().context("UTF-8")?, tmp.path())?;
            drop(copy);
            fs::rename(tmp.path(), dest)?;
            Ok(format!("Откройте через project {arg}"))
        }
        _ => Err(anyhow!(HELP)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commits_and_clone() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path().join("Studio");
        crate::execute(d.path(), "Studio", "init", "main.rhai", "")?;
        let git =
            |cmd: &str| crate::execute(d.path(), "Studio", "terminal", "", &format!("git {cmd}"));
        fs::write(root.join(".history"), "private")?;
        fs::write(root.join("signing.jks"), "secret")?;
        fs::write(root.join("new file.txt"), "hello\n")?;
        assert!(git("status").is_err());
        assert!(git("init")?.contains("main.rhai"));
        assert!(git("init").is_err());
        assert!(git("commit empty").is_err());
        assert!(git("add signing.jks").is_err());
        assert!(git("add ../outside").is_err());
        assert!(git("diff")?.contains("+hello"));
        git("add new file.txt")?;
        let staged = git("diff --cached")?;
        assert!(staged.contains("+hello") && !staged.contains("base.json"));
        git("unstage")?;
        assert!(git("commit empty").is_err());
        git("add .")?;
        git("commit Первая версия")?;
        assert!(git("log")?.contains("Первая версия"));
        assert!(git("status")?.contains("Нет изменений"));
        fs::write(root.join("new file.txt"), "later\n")?;
        git("clone Копия")?;
        assert!(git("clone Копия").is_err());
        let copy = d.path().join("Копия");
        assert_eq!(fs::read_to_string(copy.join("new file.txt"))?, "hello\n");
        assert!(!copy.join("signing.jks").exists() && !copy.join(".history").exists());
        assert!(command(&copy, "log")?.contains("Первая версия"));
        fs::remove_file(root.join("new file.txt"))?;
        git("add .")?;
        git("commit deletion")?;
        Ok(())
    }

    #[test]
    fn local_exchange() -> Result<()> {
        let d = tempfile::tempdir()?;
        let source = d.path().join("Source");
        let copy = d.path().join("Copy");
        fs::create_dir(&source)?;
        let git = |s: &str| command(&source, s);
        git("init")?;
        fs::write(source.join("a"), "A")?;
        git("add .")?;
        git("commit initial")?;
        git("clone Copy")?;
        let other = |s: &str| command(&copy, s);
        fs::write(source.join("a"), "B")?;
        git("add .")?;
        git("commit change")?;
        other("fetch")?;
        assert_eq!(fs::read_to_string(copy.join("a"))?, "A");
        other("pull")?;
        assert_eq!(fs::read_to_string(copy.join("a"))?, "B");
        assert!(other("push").is_err());
        other("branch topic")?;
        other("switch topic")?;
        fs::write(copy.join("b"), "C")?;
        other("add .")?;
        other("commit feature")?;
        other("push")?;
        assert!(!source.join("b").exists());
        fs::write(source.join("a"), "D")?;
        git("add .")?;
        git("commit parallel")?;
        git("merge topic")?;
        git("switch topic")?;
        fs::write(source.join("c"), "new")?;
        git("add .")?;
        git("commit new")?;
        let expected = open(&source)?.refname_to_id("refs/heads/topic")?;
        git("switch main")?;
        assert!(other("push").is_err());
        assert_eq!(open(&source)?.refname_to_id("refs/heads/topic")?, expected);
        assert_eq!(fs::read_to_string(source.join("b"))?, "C");
        assert_eq!(fs::read_to_string(source.join("a"))?, "D");
        Ok(())
    }

    #[test]
    fn branch_and_conflicts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("main.js");
        let git = |cmd: &str| command(dir.path(), cmd);
        let commit = |s: &str| -> Result<()> {
            fs::write(&file, s)?;
            git("add .")?;
            git(&format!("commit {s}"))?;
            Ok(())
        };
        git("init")?;
        commit("start")?;
        git("branch dev")?;
        fs::write(&file, "dirty")?;
        assert!(git("switch dev").is_err());
        assert_eq!(fs::read_to_string(&file)?, "dirty");
        fs::write(&file, "start")?;
        git("switch dev")?;
        commit("one")?;
        git("switch main")?;
        assert_eq!(fs::read_to_string(&file)?, "start");
        git("merge dev")?;
        assert_eq!(fs::read_to_string(&file)?, "one");
        commit("two")?;
        git("switch dev")?;
        commit("three")?;
        let err = git("merge main").unwrap_err().to_string();
        assert!(err.contains("main.js"), "{err}");
        assert_eq!(fs::read_to_string(&file)?, "three");
        assert!(git("branch")?.contains("* dev"));
        Ok(())
    }
}
