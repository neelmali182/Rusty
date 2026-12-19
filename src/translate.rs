use std::collections::HashSet;
use tree_sitter::{Node, Parser};
type Res<T> = Result<T, String>;
fn kids(n: Node) -> Vec<Node> {
    let mut c = n.walk();
    n.named_children(&mut c)
        .filter(|x| !matches!(x.kind(), "comment" | "line_comment" | "block_comment"))
        .collect()
}
fn err(n: Node, msg: &str) -> String {
    format!("Line {}: {msg} ({})", n.start_position().row + 1, n.kind())
}
fn field<'a>(n: Node<'a>, f: &str) -> Res<Node<'a>> {
    n.child_by_field_name(f)
        .ok_or_else(|| err(n, &format!("Expected {f}")))
}
fn one(n: Node) -> Res<Node> {
    match kids(n).as_slice() {
        [x] => Ok(*x),
        _ => Err(err(n, "Expected one expression")),
    }
}
fn check_depth(n: Node, d: u32) -> Res<()> {
    if d > 96 {
        return Err(err(n, "Nesting limit"));
    }
    if n.is_error() || n.is_missing() {
        return Err(err(n, "Syntax error"));
    }
    let mut c = n.walk();
    for k in n.children(&mut c) {
        check_depth(k, d + 1)?
    }
    Ok(())
}
struct Generator<'a> {
    src: &'a str,
    lang: &'a str,
    vars: HashSet<String>,
    main: bool,
}
impl Generator<'_> {
    fn text(&self, n: Node) -> &str {
        &self.src[n.byte_range()]
    }
    fn name(&self, n: Node) -> Res<String> {
        let s = self.text(n);
        if n.kind() != "identifier" || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(err(n, "Expected simple identifier"));
        }
        Ok(format!("v_{s}"))
    }
    fn string(&self, n: Node) -> Res<String> {
        let s = self.text(n);
        if !(s.starts_with('"') || s.starts_with('\''))
            || s.starts_with("\"\"\"")
            || s.starts_with("'''")
            || s.len() < 2
        {
            return Err(err(n, "Unsupported string"));
        }
        let mut out = String::new();
        let mut chars = s[1..s.len() - 1].chars();
        while let Some(ch) = chars.next() {
            out.push(if ch == '\\' {
                match chars.next() {
                    Some('n') => '\n',
                    Some('r') => '\r',
                    Some('t') => '\t',
                    Some(x @ ('\\' | '"' | '\'')) => x,
                    _ => return Err(err(n, "Unknown escape")),
                }
            } else {
                ch
            })
        }
        Ok(out)
    }
    fn args(&self, n: Node) -> Res<Vec<String>> {
        kids(n).into_iter().map(|x| self.expr(x)).collect()
    }
    fn interpolated(&self, n: Node) -> Res<String> {
        let mut fmt = String::new();
        let mut args = vec![];
        for k in kids(n) {
            match k.kind() {
                "string_start" | "string_end" => {}
                "string_fragment" | "string_content" => {
                    let s = self.text(k);
                    if s.contains('\\') || s.contains("{{") || s.contains("}}") {
                        return Err(err(k, "Escaped interpolation"));
                    }
                    fmt += &s.replace('{', "{{").replace('}', "}}").replace('\r', "");
                }
                "interpolation" | "template_substitution" => {
                    fmt += "{}";
                    if self.text(k).trim_end_matches('}').trim_end().ends_with('=') {
                        return Err(err(k, "Debug formatting"));
                    }
                    args.push(self.expr(one(k)?)?);
                }
                _ => return Err(err(k, "Unsupported interpolation")),
            }
        }
        args.insert(0, format!("{fmt:?}"));
        Ok(format!("format!({})", args.join(", ")))
    }
    fn expr(&self, n: Node) -> Res<String> {
        match n.kind() {
            "template_string" => self.interpolated(n),
            "string" if self.lang == "py" && self.text(n).starts_with(['f', 'F']) => {
                self.interpolated(n)
            }
            "arrow_function" if !self.text(n).starts_with("async") => {
                let params = if let Some(p) = n.child_by_field_name("parameter") {
                    vec![p]
                } else {
                    kids(field(n, "parameters")?)
                };
                let args = params
                    .into_iter()
                    .map(|a| self.name(a).map(|name| format!("{name}: i64")))
                    .collect::<Res<Vec<_>>>()?;
                Ok(format!(
                    "|{}| {}",
                    args.join(", "),
                    self.expr(field(n, "body")?)?
                ))
            }
            "identifier" => self.name(n),
            "number_literal" | "integer" | "number" | "float" => {
                let s = self.text(n);
                if s.bytes().all(|x| x.is_ascii_digit() || x == b'.')
                    && s.parse::<f64>().is_ok()
                    && !(self.lang == "c" && s.starts_with('0') && s.len() > 1 && !s.contains('.'))
                {
                    Ok(s.into())
                } else {
                    Err(err(n, "Expected decimal number"))
                }
            }
            "true" | "false" => Ok(n.kind().into()),
            "string" | "string_literal" => Ok(format!("{:?}", self.string(n)?)),
            "array" | "list" => Ok(format!("vec![{}]", self.args(n)?.join(", "))),
            "parenthesized_expression" => self.expr(one(n)?),
            "subscript" | "subscript_expression" => {
                let a = kids(n);
                if a.len() != 2 {
                    return Err(err(n, "Unsupported index"));
                }
                Ok(format!(
                    "{}[({}) as usize]",
                    self.expr(a[0])?,
                    self.expr(a[1])?
                ))
            }
            "binary_operator"
            | "boolean_operator"
            | "binary_expression"
            | "comparison_operator" => {
                let a = kids(n);
                if a.len() != 2 {
                    return Err(err(n, "Chained comparison"));
                }
                let op = self.src[a[0].end_byte()..a[1].start_byte()].trim();
                let op = match op {
                    "and" => "&&",
                    "or" => "||",
                    "===" => "==",
                    "!==" => "!=",
                    "/" if self.lang == "py" || self.lang == "js" => {
                        return Err(err(n, "Review numeric division"))
                    }
                    "+" | "-" | "*" | "/" | "%" | "<" | ">" | "<=" | ">=" | "==" | "!=" | "&&"
                    | "||" => op,
                    _ => return Err(err(n, "Unsupported operator")),
                };
                Ok(format!("({} {op} {})", self.expr(a[0])?, self.expr(a[1])?))
            }
            "unary_operator" | "unary_expression" | "not_operator" => {
                let a = one(n)?;
                let op = match self.src[n.start_byte()..a.start_byte()].trim() {
                    "!" | "not" => "!",
                    "-" => "-",
                    _ => return Err(err(n, "Unsupported unary operator")),
                };
                Ok(format!("({op}{})", self.expr(a)?))
            }
            "call" | "call_expression" => {
                let f = field(n, "function")?;
                let args = field(n, "arguments")?;
                let mut a = self.args(args)?;
                match (self.lang, self.text(f)) {
                    ("py", "print") | ("js", "console.log") => {
                        let fmt = vec!["{}"; a.len()].join(" ");
                        a.insert(0, format!("{fmt:?}"));
                        Ok(format!("println!({})", a.join(", ")))
                    }
                    ("c", "puts") if a.len() == 1 => Ok(format!("println!(\"{{}}\", {})", a[0])),
                    ("c", "printf") if !a.is_empty() => {
                        let format = kids(args)[0];
                        if format.kind() != "string_literal" {
                            return Err(err(n, "Expected literal printf format"));
                        }
                        let s = self.string(format)?;
                        let mut chars = s.chars();
                        let mut fmt = String::new();
                        let mut count = 0;
                        while let Some(ch) = chars.next() {
                            match ch {
                                '{' => fmt.push_str("{{"),
                                '}' => fmt.push_str("}}"),
                                '%' => match chars.next() {
                                    Some('%') => fmt.push('%'),
                                    Some('d' | 'i' | 's') => {
                                        count += 1;
                                        fmt.push_str("{}")
                                    }
                                    _ => return Err(err(n, "Unsupported printf format")),
                                },
                                _ => fmt.push(ch),
                            }
                        }
                        if count + 1 != a.len() {
                            return Err(err(n, "printf argument count"));
                        }
                        a[0] = format!("{fmt:?}");
                        Ok(format!("print!({})", a.join(", ")))
                    }
                    ("py", "len") if a.len() == 1 => Ok(format!("({}.len() as i64)", a[0])),
                    _ => Ok(format!("{}({})", self.name(f)?, a.join(", "))),
                }
            }
            _ => Err(err(n, "Unsupported expression")),
        }
    }
    fn block(&mut self, n: Node) -> Res<String> {
        let saved = self.vars.clone();
        let mut body = String::new();
        if matches!(n.kind(), "statement_block" | "compound_statement" | "block") {
            for x in kids(n) {
                body += &self.stmt(x)?
            }
        } else {
            body = self.stmt(n)?
        }
        self.vars = saved;
        Ok(format!("{{\n{body}}}"))
    }
    fn assign(&mut self, n: Node, l: Node, r: Node, declare: bool) -> Res<String> {
        let name = self.name(l)?;
        let op = self.src[l.end_byte()..r.start_byte()].trim();
        if !matches!(op, "=" | "+=" | "-=" | "*=" | "%=") {
            return Err(err(n, "Unsupported assignment"));
        }
        let value = self.expr(r)?;
        let new = self.vars.insert(name.clone());
        let prefix = if declare || (self.lang == "py" && new && op == "=") {
            "let mut "
        } else {
            ""
        };
        Ok(format!("{prefix}{name} {op} {value};\n"))
    }
    fn stmt(&mut self, n: Node) -> Res<String> {
        match n.kind() {
            "expression_statement" => self.stmt(one(n)?),
            "call" | "call_expression" => Ok(format!("{};\n", self.expr(n)?)),
            "string" if self.lang == "py" => Ok(String::new()),
            "assignment" | "augmented_assignment" | "assignment_expression" => {
                self.assign(n, field(n, "left")?, field(n, "right")?, false)
            }
            "update_expression" => {
                let a = self.name(one(n)?)?;
                let op = if self.text(n).contains("++") {
                    "+"
                } else {
                    "-"
                };
                Ok(format!("{a} {op}= 1;\n"))
            }
            "lexical_declaration" | "variable_declaration" | "declaration" => {
                if self.lang == "c"
                    && !matches!(self.text(field(n, "type")?), "int" | "double" | "float")
                {
                    return Err(err(n, "Unsupported C type"));
                }
                let mut out = String::new();
                for v in kids(n) {
                    if v.kind() == "primitive_type" {
                        continue;
                    }
                    if !matches!(v.kind(), "variable_declarator" | "init_declarator") {
                        return Err(err(v, "Expected initialized variable"));
                    }
                    out += &self.assign(
                        v,
                        field(
                            v,
                            if self.lang == "c" {
                                "declarator"
                            } else {
                                "name"
                            },
                        )?,
                        field(v, "value")?,
                        true,
                    )?;
                }
                Ok(out)
            }
            "return_statement" => {
                if kids(n).is_empty() {
                    return Ok("return;\n".into());
                }
                let value = self.expr(one(n)?)?;
                if self.main {
                    return if value == "0" {
                        Ok("return;\n".into())
                    } else {
                        Err(err(n, "Non-zero exit code"))
                    };
                }
                Ok(format!("return {value};\n"))
            }
            "break_statement" => Ok("break;\n".into()),
            "continue_statement" => Ok("continue;\n".into()),
            "pass_statement" | "empty_statement" => Ok(String::new()),
            "if_statement" => {
                let cond = field(n, "condition")?;
                let guard = self.lang == "py"
                    && matches!(
                        self.text(cond),
                        "__name__ == \"__main__\"" | "__name__ == '__main__'"
                    );
                let body = self.block(field(n, "consequence")?)?;
                let mut s = if guard {
                    format!("if true {body}")
                } else {
                    format!("if {} {body}", self.expr(cond)?)
                };
                for a in kids(n) {
                    match a.kind() {
                        "else_clause" => s += &format!(" else {}", self.block(one(a)?)?),
                        "elif_clause" => {
                            s += &format!(
                                " else if {} {}",
                                self.expr(field(a, "condition")?)?,
                                self.block(field(a, "consequence")?)?
                            )
                        }
                        _ => {}
                    }
                }
                Ok(s + "\n")
            }
            "while_statement" => {
                if n.child_by_field_name("alternative").is_some() {
                    return Err(err(n, "Loop else"));
                }
                Ok(format!(
                    "while {} {}\n",
                    self.expr(field(n, "condition")?)?,
                    self.block(field(n, "body")?)?
                ))
            }
            "for_statement" if self.lang == "py" => {
                if n.child_by_field_name("alternative").is_some() {
                    return Err(err(n, "Loop else"));
                }
                let var = self.name(field(n, "left")?)?;
                let right = field(n, "right")?;
                let iter =
                    if right.kind() == "call" && self.text(field(right, "function")?) == "range" {
                        match self.args(field(right, "arguments")?)?.as_slice() {
                            [stop] => format!("0..{stop}"),
                            [start, stop] => format!("{start}..{stop}"),
                            _ => return Err(err(n, "Expected range(stop) or range(start, stop)")),
                        }
                    } else {
                        format!("{}.iter().copied()", self.expr(right)?)
                    };
                Ok(format!(
                    "for {var} in {iter} {}\n",
                    self.block(field(n, "body")?)?
                ))
            }
            "for_statement" => {
                let init = self.stmt(field(n, "initializer")?)?;
                let cond = self.expr(field(n, "condition")?)?;
                let step = self.stmt(field(
                    n,
                    if self.lang == "c" {
                        "update"
                    } else {
                        "increment"
                    },
                )?)?;
                let body = self.block(field(n, "body")?)?;
                if body.contains("continue;") {
                    return Err(err(n, "Continue in counting loop"));
                }
                Ok(format!("{{\n{init}while {cond} {{\n{body}\n{step}}}\n}}\n"))
            }
            _ => Err(err(n, "Unsupported statement")),
        }
    }
    fn function(&mut self, n: Node) -> Res<String> {
        self.vars.clear();
        let c = self.lang == "c";
        let decl = if c { field(n, "declarator")? } else { n };
        let id = field(decl, if c { "declarator" } else { "name" })?;
        self.main = c && self.text(id) == "main";
        let name = if self.main {
            "main".into()
        } else {
            self.name(id)?
        };
        let mut params = vec![];
        for a in kids(field(decl, "parameters")?) {
            if c && self.text(a) == "void" {
                continue;
            }
            let p = if c {
                if self.text(field(a, "type")?) != "int" {
                    return Err(err(a, "Only int parameters supported"));
                }
                field(a, "declarator")?
            } else if a.kind() == "typed_parameter" && self.text(field(a, "type")?) == "int" {
                kids(a)[0]
            } else {
                a
            };
            let key = self.name(p)?;
            self.vars.insert(key.clone());
            params.push(format!("mut {key}: i64"));
        }
        if self.main && !params.is_empty() {
            return Err(err(n, "Command-line arguments"));
        }
        let body = self.block(field(n, "body")?)?;
        let ty = if self.main || !body.contains("return ") {
            ""
        } else {
            " -> i64"
        };
        let vis = if self.main { "" } else { "pub " };
        Ok(format!(
            "{vis}fn {name}({}){ty} {body}\n\n",
            params.join(", ")
        ))
    }
}
pub fn translate(src: &str, lang: &str) -> Res<(String, bool)> {
    let mut p = Parser::new();
    let grammar = match lang {
        "py" => tree_sitter_python::LANGUAGE,
        "js" => tree_sitter_javascript::LANGUAGE,
        "c" => tree_sitter_c::LANGUAGE,
        _ => return Err("Unsupported language".into()),
    };
    p.set_language(&grammar.into()).map_err(|e| e.to_string())?;
    let tree = p.parse(src, None).ok_or("Cannot parse")?;
    let root = tree.root_node();
    check_depth(root, 0)?;
    let mut g = Generator {
        src,
        lang,
        vars: HashSet::new(),
        main: false,
    };
    let mut functions = String::new();
    let mut body = String::new();
    let mut main = false;
    let entries = kids(root);
    for &n in &entries {
        if matches!(n.kind(), "function_definition" | "function_declaration") {
            if g.text(n).trim_start().starts_with("async ") {
                return Err(err(n, "Async function"));
            }
            functions += &g.function(n)?;
            main |= g.main;
        }
    }
    g.vars.clear();
    g.main = false;
    for n in entries {
        match n.kind() {
            "function_definition" | "function_declaration" | "hash_bang_line" => {}
            "preproc_include" if g.text(n).trim() == "#include <stdio.h>" => {}
            _ if lang == "c" => return Err(err(n, "Unsupported C top-level item")),
            _ => body += &g.stmt(n)?,
        }
    }
    if !body.is_empty() {
        functions += &format!("fn main() {{\n{body}}}\n");
        main = true
    }
    if functions.is_empty() {
        return Err("No translatable statements".into());
    }
    Ok((functions, main))
}
