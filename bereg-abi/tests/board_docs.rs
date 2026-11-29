//! Step 5.8b docs gates. The board page's rust blocks, the listed pin pages, and the links under docs/.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use syn::visit::Visit;

const BOARD: &str = include_str!("../../docs/architecture/board.md");
const LIB: &str = include_str!("../src/lib.rs");

/// Pages named in substep 5.8b. Paths are relative to `docs/`.
const LISTED: &[&str] = &[
    "architecture.md",
    "app-lifecycle.md",
    "app-design-example.md",
    "implementation-plan.md",
    "architecture/platform-api.md",
    "architecture/storage.md",
];

/// The board page's finished signature. Substeps append entries. `ABI_VERSION` stays 4.
const FINISHED_PIN_ENTRIES: usize = 11;

#[derive(Clone)]
struct Entry {
    name: String,
    abi: String,
    args: Vec<String>,
    ret: String,
}

fn signature(entry: &Entry) -> String {
    format!(
        "extern \"{}\" fn({}) -> {}",
        entry.abi,
        entry.args.join(", "),
        entry.ret
    )
}

fn value_args(args: &[String]) -> Vec<String> {
    args.iter()
        .filter(|arg| !arg.contains('*'))
        .cloned()
        .collect()
}

#[test]
fn docs_name_the_landed_calls() {
    let (code, _) = vtable(LIB);
    let blocks = rust_blocks(BOARD);
    assert!(!blocks.is_empty(), "the board page has no rust blocks");

    let mut doc = Vec::new();
    let mut wrappers = Vec::new();
    let mut calls = PinCalls::default();
    for (index, block) in blocks.iter().enumerate() {
        let (kind, file) = parse_block(block).unwrap_or_else(|err| {
            panic!("rust block {index} did not parse: {err}");
        });
        doc.extend(pin_fields(&file));
        wrappers.extend(wrapper_fns(&file));
        if kind == BlockKind::Body {
            calls.visit_file(&file);
        }
    }

    assert_eq!(
        doc.len(),
        FINISHED_PIN_ENTRIES,
        "the board page lists eleven pin entries"
    );
    assert!(
        code.len() <= doc.len(),
        "Vtable has a pin entry the board page does not list"
    );
    for (landed, documented) in code.iter().zip(&doc) {
        assert_eq!(landed.name, documented.name);
        assert_eq!(signature(landed), signature(documented), "{}", landed.name);
    }
    if code.len() == FINISHED_PIN_ENTRIES {
        assert_eq!(
            code.len(),
            doc.len(),
            "the vtable lists every pin entry on the board page"
        );
    }

    let names: Vec<_> = doc.iter().map(|entry| entry.name.clone()).collect();
    let wrapper_names: Vec<_> = wrappers.iter().map(|entry| entry.name.clone()).collect();
    assert_eq!(wrapper_names, names, "wrapper block");
    let landed: HashMap<_, _> = code
        .iter()
        .map(|entry| (entry.name.as_str(), entry))
        .collect();
    for wrapper in &wrappers {
        let Some(entry) = landed.get(wrapper.name.as_str()) else {
            continue;
        };
        assert_eq!(wrapper.args, value_args(&entry.args), "{}", wrapper.name);
    }

    for entry in &doc {
        assert_eq!(entry.abi, "C", "{}", entry.name);
        assert_eq!(entry.ret, "i32", "{}", entry.name);
        let values = value_args(&entry.args);
        assert!(
            values.first().is_some_and(|arg| arg.ends_with("u32")),
            "{} takes an index",
            entry.name
        );
    }

    let documented: HashSet<_> = names.into_iter().collect();
    assert!(calls.count > 0, "an example calls a pin entry");
    for (name, index_ok, catalog) in &calls.calls {
        assert!(
            documented.contains(name),
            "example calls {name}, which the board page does not list"
        );
        assert!(index_ok, "{name} does not pass an index");
        assert!(!catalog, "{name} passes a catalog id");
    }
}

#[test]
fn docs_omit_a_call_the_code_lacks() {
    let (_, fields) = vtable(LIB);
    let mut errors = Vec::new();
    for page in LISTED {
        let path = docs_dir().join(page);
        let text = fs::read_to_string(&path).unwrap_or_else(|err| panic!("read {page}: {err}"));
        if ident_present(&text, "pin_alloc") && !fields.contains("pin_alloc") {
            errors.push(format!("{page} names pin_alloc"));
        }
        if ident_present(&text, "config_row") && !fields.contains("config_row") {
            errors.push(format!("{page} names config_row"));
        }
        let lower = text.to_ascii_lowercase();
        for phrase in [
            "reads the config row",
            "read the config row",
            "reading the config row",
        ] {
            if lower.contains(phrase) {
                errors.push(format!("{page} says \"{phrase}\""));
            }
        }
        if role_argument(&text) {
            errors.push(format!("{page} passes role as an argument"));
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn docs_quote_the_board_page() {
    let mut errors = Vec::new();
    for page in LISTED {
        let path = docs_dir().join(page);
        let text = fs::read_to_string(&path).unwrap_or_else(|err| panic!("read {page}: {err}"));
        let prose = strip_fences(&text);
        if !links_to_board(&prose) {
            errors.push(format!("{page} does not point at the board page"));
        }
        let lower = text.to_ascii_lowercase();
        for phrase in ["binds a free pin", "binds free", "fills a waiter"] {
            if lower.contains(phrase) {
                errors.push(format!("{page} says \"{phrase}\""));
            }
        }
    }

    let root = repo_root();
    let mut files = Vec::new();
    markdown_files(&docs_dir(), &mut files);
    for path in files {
        let text = fs::read_to_string(&path).unwrap_or_else(|err| panic!("read {path:?}: {err}"));
        let prose = strip_fences(&text);
        let slugs = heading_slugs(&prose);
        for (line, dest) in markdown_links(&strip_inline_code(&prose)) {
            if let Some(error) = check_link(&root, &path, &slugs, &dest) {
                let shown = path.strip_prefix(&root).unwrap_or(&path).display();
                errors.push(format!("{shown}:{line}: {error}"));
            }
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

fn vtable(src: &str) -> (Vec<Entry>, HashSet<String>) {
    let file = syn::parse_file(src).expect("bereg-abi parses");
    let mut entries = Vec::new();
    let mut names = HashSet::new();
    let mut saw = false;
    for item in &file.items {
        let syn::Item::Struct(item) = item else {
            continue;
        };
        if item.ident != "Vtable" {
            continue;
        }
        saw = true;
        if let syn::Fields::Named(fields) = &item.fields {
            for field in &fields.named {
                if let Some(ident) = &field.ident {
                    names.insert(ident.to_string());
                }
            }
        }
        entries.extend(pin_entries(&item.fields, true));
    }
    assert!(saw, "Vtable");
    (entries, names)
}

fn pin_fields(file: &syn::File) -> Vec<Entry> {
    let mut entries = Vec::new();
    for item in &file.items {
        let syn::Item::Struct(item) = item else {
            continue;
        };
        entries.extend(pin_entries(&item.fields, false));
    }
    entries
}

fn pin_entries(fields: &syn::Fields, strict: bool) -> Vec<Entry> {
    let syn::Fields::Named(fields) = fields else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for field in &fields.named {
        let Some(ident) = &field.ident else {
            continue;
        };
        let name = ident.to_string();
        if !name.starts_with("pin_") {
            continue;
        }
        let Some(fun) = fn_ptr(&field.ty) else {
            if strict {
                panic!("{name} is not a function pointer");
            }
            continue;
        };
        entries.push(Entry {
            name,
            abi: abi_name(&fun.abi),
            args: fun.inputs.iter().map(named_arg).collect(),
            ret: ret_string(&fun.output),
        });
    }
    entries
}

fn wrapper_fns(file: &syn::File) -> Vec<Entry> {
    let mut entries = Vec::new();
    for item in &file.items {
        let syn::Item::Trait(item) = item else {
            continue;
        };
        for item in &item.items {
            let syn::TraitItem::Fn(fun) = item else {
                continue;
            };
            let name = fun.sig.ident.to_string();
            if !name.starts_with("pin_") {
                continue;
            }
            let args = fun
                .sig
                .inputs
                .iter()
                .map(|arg| match arg {
                    syn::FnArg::Typed(pat) => arg_string(pat_name(&pat.pat), &ty_string(&pat.ty)),
                    syn::FnArg::Receiver(_) => "self".to_string(),
                })
                .collect();
            entries.push(Entry {
                name,
                abi: String::new(),
                args,
                ret: String::new(),
            });
        }
    }
    entries
}

fn fn_ptr(ty: &syn::Type) -> Option<&syn::TypeFnPtr> {
    match ty {
        syn::Type::FnPtr(fun) => Some(fun),
        syn::Type::Paren(inner) => fn_ptr(&inner.elem),
        syn::Type::Group(inner) => fn_ptr(&inner.elem),
        syn::Type::Path(path) => {
            let seg = path.path.segments.last()?;
            if seg.ident != "Option" {
                return None;
            }
            let syn::PathArguments::AngleBracketed(args) = &seg.arguments else {
                return None;
            };
            let inner = args.args.iter().find_map(|arg| match arg {
                syn::GenericArgument::Type(ty) => Some(ty),
                _ => None,
            })?;
            fn_ptr(inner)
        }
        _ => None,
    }
}

fn named_arg(arg: &syn::NamedArg) -> String {
    let name = arg.name.as_ref().map(|(ident, _)| ident.to_string());
    arg_string(name, &ty_string(&arg.ty))
}

fn arg_string(name: Option<String>, ty: &str) -> String {
    match name {
        Some(name) => format!("{name}: {ty}"),
        None => ty.to_string(),
    }
}

fn pat_name(pat: &syn::Pat) -> Option<String> {
    match pat {
        syn::Pat::Ident(ident) => Some(ident.ident.to_string()),
        _ => None,
    }
}

fn abi_name(abi: &Option<syn::Abi>) -> String {
    match abi {
        Some(abi) => abi
            .name
            .as_ref()
            .map(|lit| lit.value())
            .unwrap_or_else(|| "C".to_string()),
        None => "Rust".to_string(),
    }
}

fn ret_string(ret: &syn::ReturnType) -> String {
    match ret {
        syn::ReturnType::Default => "()".to_string(),
        syn::ReturnType::Type(_, ty) => ty_string(ty),
    }
}

fn ty_string(ty: &syn::Type) -> String {
    match ty {
        syn::Type::Path(path) => path_string(&path.path),
        syn::Type::Ptr(ptr) => {
            let kind = match &ptr.mutability {
                syn::PointerMutability::Mut(_) => "mut",
                syn::PointerMutability::Const(_) => "const",
            };
            format!("*{kind} {}", ty_string(&ptr.elem))
        }
        syn::Type::Paren(inner) => ty_string(&inner.elem),
        syn::Type::Group(inner) => ty_string(&inner.elem),
        syn::Type::Tuple(tuple) => {
            let parts: Vec<_> = tuple.elems.iter().map(ty_string).collect();
            format!("({})", parts.join(", "))
        }
        syn::Type::Reference(reference) => {
            let mutable = if reference.mutability.is_some() {
                "mut "
            } else {
                ""
            };
            format!("&{mutable}{}", ty_string(&reference.elem))
        }
        other => panic!("uncompared type {other:?}"),
    }
}

fn path_string(path: &syn::Path) -> String {
    let mut out = String::new();
    if path.leading_colon.is_some() {
        out.push_str("::");
    }
    for (index, seg) in path.segments.iter().enumerate() {
        if index > 0 {
            out.push_str("::");
        }
        out.push_str(&seg.ident.to_string());
        if let syn::PathArguments::AngleBracketed(args) = &seg.arguments {
            let parts: Vec<_> = args
                .args
                .iter()
                .map(|arg| match arg {
                    syn::GenericArgument::Type(ty) => ty_string(ty),
                    _ => String::from("?"),
                })
                .collect();
            out.push('<');
            out.push_str(&parts.join(", "));
            out.push('>');
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    File,
    Struct,
    Trait,
    Body,
}

fn parse_block(block: &str) -> Result<(BlockKind, syn::File), String> {
    if let Ok(file) = syn::parse_file(block) {
        let real = file
            .items
            .iter()
            .any(|item| !matches!(item, syn::Item::Verbatim(_)));
        if real {
            return Ok((BlockKind::File, file));
        }
    }
    let wrapped = format!("struct Block {{\n{block}\n}}");
    if let Ok(file) = syn::parse_str::<syn::File>(&wrapped) {
        return Ok((BlockKind::Struct, file));
    }
    let wrapped = format!("trait Block {{\n{block}\n}}");
    if let Ok(file) = syn::parse_str::<syn::File>(&wrapped) {
        return Ok((BlockKind::Trait, file));
    }
    let wrapped = format!("fn block() -> Result<(), PinError> {{\n{block}\n    Ok(())\n}}");
    syn::parse_str::<syn::File>(&wrapped)
        .map(|file| (BlockKind::Body, file))
        .map_err(|err| err.to_string())
}

fn rust_blocks(markdown: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut lines = markdown.lines();
    while let Some(line) = lines.next() {
        if line.trim() != "```rust" {
            continue;
        }
        let mut body = String::new();
        for line in lines.by_ref() {
            if line.trim().starts_with("```") {
                break;
            }
            body.push_str(line);
            body.push('\n');
        }
        blocks.push(body);
    }
    blocks
}

#[derive(Default)]
struct PinCalls {
    calls: Vec<(String, bool, bool)>,
    count: usize,
}

impl<'ast> syn::visit::Visit<'ast> for PinCalls {
    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let Some(name) = call_name(&call.func) {
            if name.starts_with("pin_") {
                let index_ok = call.args.first().is_some_and(is_index);
                let catalog = call.args.iter().any(is_catalog_id);
                self.calls.push((name, index_ok, catalog));
                self.count += 1;
            }
        }
        syn::visit::visit_expr_call(self, call);
    }
}

fn call_name(expr: &syn::Expr) -> Option<String> {
    match expr {
        syn::Expr::Path(path) => path.path.get_ident().map(|ident| ident.to_string()),
        _ => None,
    }
}

fn is_index(expr: &syn::Expr) -> bool {
    match expr {
        syn::Expr::Lit(lit) => matches!(lit.lit, syn::Lit::Int(_)),
        syn::Expr::Path(_) => true,
        syn::Expr::Paren(inner) => is_index(&inner.expr),
        syn::Expr::Group(inner) => is_index(&inner.expr),
        _ => false,
    }
}

fn is_catalog_id(expr: &syn::Expr) -> bool {
    match expr {
        syn::Expr::Lit(lit) => matches!(lit.lit, syn::Lit::Str(_)),
        syn::Expr::Field(_) => true,
        syn::Expr::Paren(inner) => is_catalog_id(&inner.expr),
        syn::Expr::Group(inner) => is_catalog_id(&inner.expr),
        _ => false,
    }
}

fn ident_present(text: &str, ident: &str) -> bool {
    let bytes = text.as_bytes();
    let mut start = 0;
    while let Some(found) = text[start..].find(ident) {
        let at = start + found;
        let end = at + ident.len();
        let before = at == 0 || !is_ident_byte(bytes[at - 1]);
        let after = end >= bytes.len() || !is_ident_byte(bytes[end]);
        if before && after {
            return true;
        }
        start = end;
    }
    false
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn role_argument(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut start = 0;
    while let Some(found) = text[start..].find("role") {
        let at = start + found;
        let end = at + 4;
        let before = at == 0 || !is_ident_byte(bytes[at - 1]);
        let after = end >= bytes.len() || !is_ident_byte(bytes[end]);
        if before && after {
            let prev = text[..at].trim_end().chars().next_back();
            let next = text[end..].trim_start().chars().next();
            if matches!(prev, Some('(' | ',')) && matches!(next, Some(':' | ',' | ')')) {
                return true;
            }
        }
        start = end;
    }
    false
}

fn docs_dir() -> PathBuf {
    repo_root().join("docs")
}

fn repo_root() -> PathBuf {
    normalize(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
}

fn links_to_board(prose: &str) -> bool {
    markdown_links(&strip_inline_code(prose))
        .into_iter()
        .any(|(_, dest)| {
            let path = dest.split('#').next().unwrap_or(&dest);
            path.split_whitespace()
                .next()
                .unwrap_or(path)
                .ends_with("board.md")
        })
}

fn markdown_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("read {}: {err}", dir.display()))
        .map(|entry| entry.expect("dir entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            markdown_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("md") {
            out.push(path);
        }
    }
}

fn check_link(root: &Path, from: &Path, slugs: &HashSet<String>, dest: &str) -> Option<String> {
    let dest = dest.trim();
    let dest = dest.strip_prefix('<').unwrap_or(dest);
    let dest = dest.strip_suffix('>').unwrap_or(dest);
    let dest = dest
        .split_once(" \"")
        .or_else(|| dest.split_once(" '"))
        .map(|(path, _)| path)
        .unwrap_or(dest)
        .trim();
    if dest.is_empty()
        || dest.starts_with("http://")
        || dest.starts_with("https://")
        || dest.starts_with("mailto:")
    {
        return None;
    }
    let (path, anchor) = dest
        .split_once('#')
        .map(|(path, anchor)| (path, Some(anchor)))
        .unwrap_or((dest, None));
    let path = percent_decode(&path);
    let target = if path.is_empty() {
        from.to_path_buf()
    } else {
        let Some(parent) = from.parent() else {
            return Some(format!("no directory for {}", display(root, from)));
        };
        normalize(parent.join(path))
    };
    if !exists_exact(&target) {
        return Some(format!("missing {}", display(root, &target)));
    }
    let anchor = anchor.filter(|anchor| !anchor.is_empty())?;
    if target.extension().and_then(|ext| ext.to_str()) != Some("md") {
        return None;
    }
    let anchor = percent_decode(&anchor);
    let slugs = if target == from {
        slugs.clone()
    } else {
        match fs::read_to_string(&target) {
            Ok(text) => heading_slugs(&strip_fences(&text)),
            Err(err) => {
                return Some(format!("read {}: {err}", display(root, &target)));
            }
        }
    };
    if slugs.contains(&anchor) {
        None
    } else {
        Some(format!(
            "missing anchor #{anchor} in {}",
            display(root, &target)
        ))
    }
}

fn display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn exists_exact(path: &Path) -> bool {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    fs::read_dir(parent)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| entry.file_name() == name)
}

fn normalize(path: PathBuf) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&text[index + 1..index + 3], 16) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn markdown_links(text: &str) -> Vec<(usize, String)> {
    let mut links = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut line = 1;
    while index < bytes.len() {
        if bytes[index] == b'\n' {
            line += 1;
            index += 1;
            continue;
        }
        if bytes[index] == b']' && bytes.get(index + 1) == Some(&b'(') {
            if let Some(end) = text[index + 2..].find(')') {
                let dest = text[index + 2..index + 2 + end].trim().to_string();
                if !dest.is_empty() {
                    links.push((line, dest));
                }
                index += 2 + end + 1;
                continue;
            }
        }
        index += 1;
    }
    links
}

fn heading_slugs(prose: &str) -> HashSet<String> {
    let mut used = HashSet::new();
    for line in prose.lines() {
        let Some(base) = atx_slug(line) else {
            continue;
        };
        let mut candidate = base.clone();
        let mut suffix = 1;
        while !used.insert(candidate.clone()) {
            candidate = format!("{base}-{suffix}");
            suffix += 1;
        }
    }
    used
}

fn atx_slug(line: &str) -> Option<String> {
    let bytes = line.as_bytes();
    let mut index = 0;
    while index < bytes.len() && index < 3 && bytes[index] == b' ' {
        index += 1;
    }
    if index >= bytes.len() || bytes[index] != b'#' {
        return None;
    }
    let start = index;
    while index < bytes.len() && bytes[index] == b'#' {
        index += 1;
    }
    let level = index - start;
    if !(1..=6).contains(&level) {
        return None;
    }
    if index >= bytes.len() || (bytes[index] != b' ' && bytes[index] != b'\t') {
        return None;
    }
    let plain = heading_plain(strip_closing_hashes(line[index..].trim()));
    let slug = slug(&plain);
    if slug.is_empty() {
        None
    } else {
        Some(slug)
    }
}

fn strip_closing_hashes(text: &str) -> &str {
    let trimmed = text.trim_end();
    let hashes = trimmed.chars().rev().take_while(|c| *c == '#').count();
    if hashes == 0 {
        return trimmed;
    }
    let cut = trimmed.len() - hashes;
    let before = &trimmed[..cut];
    if before.ends_with(|c: char| c.is_whitespace()) {
        before.trim_end()
    } else {
        trimmed
    }
}

fn heading_plain(text: &str) -> String {
    let mut text = text.to_string();
    loop {
        let Some(open) = text.find('[') else {
            break;
        };
        let Some(label_end) = text[open + 1..].find(']') else {
            break;
        };
        let label_end = open + 1 + label_end;
        let after = &text[label_end + 1..];
        let close = if after.starts_with('(') {
            after.find(')').map(|end| end + 1)
        } else if after.starts_with('[') {
            after.find(']').map(|end| end + 1)
        } else {
            None
        };
        let Some(close) = close else {
            break;
        };
        let label = text[open + 1..label_end].to_string();
        let tail = text[label_end + 1 + close..].to_string();
        text = format!("{}{label}{tail}", &text[..open]);
    }
    text.replace('`', "")
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == '-' {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        } else if ch.is_whitespace() {
            out.push('-');
        }
    }
    out
}

fn strip_fences(src: &str) -> String {
    let mut out = String::new();
    let mut open: Option<(char, usize)> = None;
    for line in src.lines() {
        if let Some((marker, len)) = open {
            if fence_closes(line, marker, len) {
                open = None;
            }
            out.push('\n');
            continue;
        }
        if let Some(started) = fence_opens(line) {
            open = Some(started);
            out.push('\n');
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn fence_opens(line: &str) -> Option<(char, usize)> {
    let (marker, len, info) = fence_at(line)?;
    if marker == '`' && info.contains('`') {
        return None;
    }
    Some((marker, len))
}

fn fence_closes(line: &str, marker: char, len: usize) -> bool {
    let Some((got, got_len, info)) = fence_at(line) else {
        return false;
    };
    got == marker && got_len >= len && info.is_empty()
}

fn fence_at(line: &str) -> Option<(char, usize, &str)> {
    let trimmed = line.trim_start();
    if line.len() - trimmed.len() > 3 {
        return None;
    }
    let marker = trimmed.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }
    let len = trimmed.chars().take_while(|ch| *ch == marker).count();
    if len < 3 {
        return None;
    }
    Some((marker, len, trimmed[len..].trim()))
}

fn strip_inline_code(src: &str) -> String {
    let mut out = String::new();
    let mut rest = src;
    while let Some(start) = rest.find('`') {
        out.push_str(&rest[..start]);
        let ticks = rest[start..].chars().take_while(|ch| *ch == '`').count();
        let after = &rest[start + ticks..];
        let closer = "`".repeat(ticks);
        if let Some(end) = after.find(&closer) {
            rest = &after[end + ticks..];
        } else {
            out.push_str(&rest[start..start + ticks]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}
