//! `#[vmtest(shell = [rachi, none])]`: a VM scenario written once runs once per
//! value of the axis it declares.
//!
//! The scenario is a function that takes the value, `fn name(shell: ShellKind)`.
//! The attribute keeps it and adds one test per value, `shell_<value>_<name>`,
//! ignored like every VM scenario: the scripts that have an image run them.
//! `scripts/ci-shards.py` reads the same attribute from the source, so each of
//! those tests has to be in a shard or be left out with a reason.
//!
//! Only the `shell` axis is taken. The firmware is the run's (`VMTEST_FIRMWARE`),
//! and `wm` and `fs` have one value each until v1.0.

mod expand;

use proc_macro::{Delimiter, TokenStream, TokenTree};

/// The words of `shell = [rachi, none]`, or what is wrong with the arguments.
fn axis_of(arguments: TokenStream) -> Result<(String, Vec<String>), String> {
    let usage = "expected `shell = [rachi, none]`";
    let mut tokens = arguments.into_iter();
    let Some(TokenTree::Ident(axis)) = tokens.next() else {
        return Err(usage.to_owned());
    };
    match tokens.next() {
        Some(TokenTree::Punct(sign)) if sign.as_char() == '=' => {}
        _ => return Err(usage.to_owned()),
    }
    let Some(TokenTree::Group(list)) = tokens.next() else {
        return Err(usage.to_owned());
    };
    if list.delimiter() != Delimiter::Bracket {
        return Err(usage.to_owned());
    }
    if tokens.next().is_some() {
        return Err("one axis only: `shell = [...]`".to_owned());
    }
    let mut values = Vec::new();
    for token in list.stream() {
        match token {
            TokenTree::Ident(value) => values.push(value.to_string()),
            TokenTree::Punct(comma) if comma.as_char() == ',' => {}
            other => return Err(format!("`{other}` is no value of an axis")),
        }
    }
    Ok((axis.to_string(), values))
}

/// The name of the function the attribute stands on.
fn function_of(item: &TokenStream) -> Result<String, String> {
    let mut tokens = item.clone().into_iter();
    while let Some(token) = tokens.next() {
        if matches!(&token, TokenTree::Ident(word) if word.to_string() == "fn")
            && let Some(TokenTree::Ident(name)) = tokens.next()
        {
            return Ok(name.to_string());
        }
    }
    Err("#[vmtest] stands on a function".to_owned())
}

/// Keeps the scenario and adds one ignored test per value of its axis.
#[proc_macro_attribute]
pub fn vmtest(arguments: TokenStream, item: TokenStream) -> TokenStream {
    let tests = axis_of(arguments).and_then(|(axis, values)| {
        let function = function_of(&item)?;
        expand::tests(&axis, &values, &function)
    });
    let added = match tests {
        Ok(source) => source,
        Err(problem) => format!("compile_error!({problem:?});"),
    };
    let mut output = item;
    output.extend(
        added
            .parse::<TokenStream>()
            .expect("the generated tests are Rust"),
    );
    output
}
