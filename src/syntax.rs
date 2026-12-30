//! Tree-sitter columns are bytes, Sora columns are UTF-16 code units.
use anyhow::{anyhow, Result};
use tree_sitter::{Language, Node, Parser, Tree};

fn parse(ext: &str, text: &str) -> Result<Tree> {
    let grammar: Language = match ext {
        "py" => tree_sitter_python::LANGUAGE.into(),
        "js" | "mjs" | "jsx" => tree_sitter_javascript::LANGUAGE.into(),
        "json" => tree_sitter_json::LANGUAGE.into(),
        "html" | "htm" => tree_sitter_html::LANGUAGE.into(),
        "css" => tree_sitter_css::LANGUAGE.into(),
        // Rhai only borrows Rust token colors. Its diagnostics use Rhai below.
        "rs" | "rhai" => tree_sitter_rust::LANGUAGE.into(),
        _ => anyhow::bail!("Нет анализатора для .{ext}"),
    };
    let mut parser = Parser::new();
    parser.set_language(&grammar)?;
    parser
        .parse_utf16_le(&text.encode_utf16().collect::<Vec<_>>(), None)
        .ok_or_else(|| anyhow!("Ошибка разбора"))
}

pub fn check(file: &str, text: &str) -> Result<String> {
    let ext = file.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let mut issues = Vec::new();
    let mut add = |line: usize, col: usize, message: String| issues.push((line, col, message));
    match ext.as_str() {
        "rhai" => {
            let mut engine = rhai::Engine::new();
            engine.disable_symbol("import");
            engine.set_optimization_level(rhai::OptimizationLevel::None);
            if let Err(e) = engine.compile(text) {
                add(
                    e.position().line().unwrap_or(1),
                    e.position().position().unwrap_or(1),
                    e.to_string(),
                );
            }
        }
        "json" => {
            if let Err(e) = serde_json::from_str::<serde_json::Value>(text) {
                let line = e.line().max(1);
                let col = text
                    .lines()
                    .nth(line - 1)
                    .unwrap_or("")
                    .char_indices()
                    .take_while(|(i, _)| *i < e.column().saturating_sub(1))
                    .map(|(_, c)| c.len_utf16())
                    .sum::<usize>()
                    + 1;
                add(line, col, e.to_string());
            }
        }
        _ => {
            let tree = parse(&ext, text)?;
            let mut cursor = tree.walk();
            'walk: loop {
                let n = cursor.node();
                if n.is_missing() || n.is_error() {
                    let pos = n.start_position();
                    add(
                        pos.row + 1,
                        pos.column / 2 + 1,
                        if n.is_missing() {
                            format!("Ожидается {}", n.kind())
                        } else {
                            "Не удалось разобрать фрагмент".into()
                        },
                    );
                } else if n.has_error() && cursor.goto_first_child() {
                    continue;
                }
                while !cursor.goto_next_sibling() {
                    if !cursor.goto_parent() {
                        break 'walk;
                    }
                }
            }
        }
    }
    Ok(serde_json::to_string(&issues)?)
}

// Style IDs shared with SourceLanguage.kt. Visit each node once without recursion.
fn style(n: Node<'_>) -> i32 {
    match n.kind() {
        "comment" | "line_comment" | "block_comment" => 1,
        "string"
        | "string_literal"
        | "raw_string_literal"
        | "char_literal"
        | "template_string"
        | "quoted_attribute_value"
        | "string_value"
        | "integer"
        | "float"
        | "number"
        | "integer_literal"
        | "float_literal"
        | "integer_value"
        | "float_value"
        | "color_value"
        | "true"
        | "false"
        | "null"
        | "none" => 2,
        "tag_name" | "type_identifier" | "primitive_type" | "class_name" => 3,
        "attribute_name" | "property_name" | "property_identifier" | "field_identifier" => 4,
        "function_name" => 5,
        "identifier"
            if n.parent().is_some_and(|p| {
                matches!(
                    p.kind(),
                    "call"
                        | "call_expression"
                        | "function_declaration"
                        | "function_definition"
                        | "function_item"
                        | "method_definition"
                )
            }) =>
        {
            5
        }
        _ if n.child_count() == 0 && !n.is_named() && !n.is_missing() => {
            if n.kind().starts_with(|c: char| c.is_alphabetic()) {
                6
            } else {
                7
            }
        }
        _ => 0,
    }
}
fn spans(ext: &str, text: &str) -> Result<Vec<i32>> {
    let tree = parse(ext, text)?;
    let mut cursor = tree.walk();
    let mut out = Vec::new();
    'walk: loop {
        let n = cursor.node();
        let kind = style(n);
        if kind == 0 && cursor.goto_first_child() {
            continue;
        }
        if kind != 0 && n.end_byte() > n.start_byte() {
            for (p, s) in [(n.start_position(), kind), (n.end_position(), 0)] {
                let pos = [p.row as i32, (p.column / 2) as i32];
                if out.len() >= 3 && out[out.len() - 3..out.len() - 1] == pos {
                    *out.last_mut().unwrap() = s;
                } else {
                    out.extend([pos[0], pos[1], s]);
                }
            }
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                break 'walk;
            }
        }
    }
    Ok(out)
}

#[no_mangle]
pub extern "system" fn Java_dev_rastcraft_base_SourceLanguage_tokens(
    mut env: jni::JNIEnv,
    _: jni::objects::JObject,
    ext: jni::objects::JString,
    text: jni::objects::JString,
) -> jni::sys::jintArray {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<_> {
        let ext: String = env.get_string(&ext)?.into();
        let text: String = env.get_string(&text)?.into();
        let data = spans(&ext, &text)?;
        let array = env.new_int_array(data.len().try_into()?)?;
        env.set_int_array_region(&array, 0, &data)?;
        Ok(array.into_raw())
    }))
    .ok()
    .and_then(Result::ok)
    .unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn positions() -> Result<()> {
        let tokens = spans("js", "'🌙'; // привет\r\nconst x = 1;")?;
        assert!(tokens.chunks_exact(3).any(|p| p == [0, 6, 1]), "{tokens:?}");
        assert!(tokens.chunks_exact(3).any(|p| p == [1, 0, 6]));
        for (ext, src) in [
            ("html", "<b>hi</b>"),
            ("py", "print(42)"),
            ("rs", "fn main() {}"),
            ("css", "a { color: red; }"),
            ("json", "{\"x\":1}"),
        ] {
            assert!(!spans(ext, src)?.is_empty());
            assert_eq!(check(ext, src)?, "[]");
        }
        Ok(())
    }
    #[test]
    fn syntax_errors() -> Result<()> {
        for (ext, src) in [
            ("py", "def (:"),
            ("rs", "fn f( {"),
            ("js", "let = ;"),
            ("json", "{\"x\":}"),
            ("rhai", "let a = ;"),
        ] {
            assert_ne!(check(ext, src)?, "[]", "{ext}");
        }
        assert_eq!(check("main.rhai", "throw 42;")?, "[]");
        Ok(())
    }
}
