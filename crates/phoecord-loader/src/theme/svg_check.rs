//! Whether an SVG of an icon pack ([`super::icon_packs`]) may be handed to the client.
//!
//! The file is someone else's, and the client's SVG renderer follows links to files, takes entities
//! and repeats what a mask or a `use` names. An icon needs none of that, so what is allowed is a
//! list: shapes, groups, gradients and plain clips. Anything else, and anything that does not read
//! as XML, and the icon is refused; the client's own is drawn then.

/// The longest SVG taken, in bytes.
pub const MAX_SVG: usize = 64 * 1024;
const MAX_ELEMENTS: usize = 2000;
const MAX_DEPTH: usize = 32;
/// The most attributes one element may carry, and the longest value.
const MAX_ATTRIBUTES: usize = 64;
const MAX_VALUE: usize = 16 * 1024;
/// How far a gradient may link through other gradients (`href="#g2"`).
const MAX_GRADIENT_LINKS: usize = 8;
/// The largest coordinate, dimension or path number taken. An icon's
/// viewBox is tens or hundreds of units; a number orders of magnitude past
/// that is there to make the renderer allocate or rasterise at that size.
const MAX_COORD: f64 = 100_000.0;

const ELEMENTS: &[&str] = &[
    "svg",
    "g",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "defs",
    "clippath",
    "mask",
    "lineargradient",
    "radialgradient",
    "stop",
    "title",
    "desc",
];

/// Why an SVG is refused, in English: it goes to the log and to `phoecord theme icons`.
pub fn check(bytes: &[u8]) -> Result<(), &'static str> {
    if bytes.len() > MAX_SVG {
        return Err("larger than 64 KB");
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "not UTF-8 text")?;
    let mut rest = text.trim_start_matches('\u{feff}');
    let mut open: Vec<String> = Vec::new();
    let (mut elements, mut closed) = (0, false);
    // Every `id` seen, and each gradient's `href` target if it has one, so
    // the links between gradients can be followed once the file is read.
    let mut ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut gradients: std::collections::HashMap<String, Option<String>> =
        std::collections::HashMap::new();
    while let Some(at) = rest.find('<') {
        if rest[..at].contains('&') {
            return Err("an entity");
        }
        if open.is_empty() && !rest[..at].trim().is_empty() {
            return Err("text outside of <svg>");
        }
        rest = &rest[at..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = &comment[comment.find("-->").ok_or("an open comment")? + 3..];
            continue;
        }
        if let Some(prolog) = rest.strip_prefix("<?xml ") {
            rest = &prolog[prolog.find("?>").ok_or("an open declaration")? + 2..];
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            return Err("a declaration such as DOCTYPE");
        }
        let end = tag_end(rest).ok_or("an open tag")?;
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            if open.pop().as_deref() != Some(name.trim()) {
                return Err("tags that do not match");
            }
            closed = open.is_empty();
            continue;
        }
        if closed {
            return Err("more than one root");
        }
        elements += 1;
        if elements > MAX_ELEMENTS {
            return Err("too many elements");
        }
        let (tag, empty) = match tag.strip_suffix('/') {
            Some(tag) => (tag, true),
            None => (tag, false),
        };
        let name = tag.split_ascii_whitespace().next().unwrap_or_default();
        let kind = name.to_ascii_lowercase();
        if open.is_empty() != (kind == "svg") {
            return Err("<svg> is not the root");
        }
        if !ELEMENTS.contains(&kind.as_str()) {
            return Err("an element other than shapes, gradients and clips");
        }
        let clip = |name: &str| matches!(name.to_ascii_lowercase().as_str(), "clippath" | "mask");
        // What a clip draws may not be clipped in its turn: each step would double the work.
        let (id, href) = attributes(
            &tag[name.len()..],
            clip(name) || open.iter().any(|n| clip(n)),
            &kind,
        )?;
        if href.is_some() && id.is_none() {
            return Err("a gradient linked to something that is not a gradient");
        }
        if let Some(id) = id {
            if !ids.insert(id.clone()) {
                return Err("a repeated id");
            }
            if matches!(kind.as_str(), "lineargradient" | "radialgradient") {
                gradients.insert(id, href);
            }
        }
        if empty {
            closed = open.is_empty();
        } else {
            open.push(name.to_owned());
            if open.len() > MAX_DEPTH {
                return Err("elements nested too deep");
            }
        }
    }
    gradient_links(&gradients)?;
    match closed && rest.trim().is_empty() {
        true => Ok(()),
        false => Err("not an SVG"),
    }
}

/// Where the tag `text` opens with ends: its `>` outside of quotes.
fn tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    for (at, c) in text.char_indices() {
        match (quote, c) {
            (None, '>') => return Some(at),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            _ => {}
        }
    }
    None
}

/// The links between gradients: each `href` must name another gradient in
/// the file, the chain must end, and it must end soon. A renderer follows
/// these to build the gradient it paints, so a cycle or a long chain is
/// work (or a hang) the icon has no need of.
fn gradient_links(
    gradients: &std::collections::HashMap<String, Option<String>>,
) -> Result<(), &'static str> {
    for start in gradients.keys() {
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let mut at = start.as_str();
        let mut links = 0;
        while let Some(target) = gradients.get(at).and_then(Option::as_deref) {
            links += 1;
            if links > MAX_GRADIENT_LINKS {
                return Err("gradients linked too far");
            }
            if !gradients.contains_key(target) {
                return Err("a gradient linked to something that is not a gradient");
            }
            if !seen.insert(target) {
                return Err("gradients linked in a circle");
            }
            at = target;
        }
    }
    Ok(())
}

/// Every number written in `value` (`M0 0h24.5`, `matrix(1 0 0 1 -2 3)`,
/// `1e3`), each finite and no larger than `most` in magnitude.
fn numbers_within(value: &str, most: f64) -> Result<Vec<f64>, &'static str> {
    let bytes = value.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let starts = bytes[at].is_ascii_digit()
            || (bytes[at] == b'.' && bytes.get(at + 1).is_some_and(u8::is_ascii_digit))
            || (matches!(bytes[at], b'-' | b'+')
                && bytes
                    .get(at + 1)
                    .is_some_and(|b| b.is_ascii_digit() || *b == b'.'));
        if !starts {
            at += 1;
            continue;
        }
        let start = at;
        at += usize::from(matches!(bytes[at], b'-' | b'+'));
        while at < bytes.len() && (bytes[at].is_ascii_digit() || bytes[at] == b'.') {
            at += 1;
        }
        if at < bytes.len() && matches!(bytes[at], b'e' | b'E') {
            let mut end = at + 1;
            end += usize::from(matches!(bytes.get(end), Some(b'-' | b'+')));
            let digits = end;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end > digits {
                at = end;
            }
        }
        let number: f64 = value[start..at]
            .parse()
            .map_err(|_| "a number that does not read")?;
        if !number.is_finite() || number.abs() > most {
            return Err("a number too large");
        }
        found.push(number);
    }
    Ok(found)
}

/// One numeric attribute's value: a number (with a unit or `%` after it),
/// held to the range its name is painted in. Keywords an icon may carry
/// (`inherit`, `auto`) pass; anything else that is not a number does not.
fn numeric(name: &str, value: &str) -> Result<(), &'static str> {
    let value = value.trim();
    if matches!(value, "inherit" | "initial" | "unset" | "auto" | "none") {
        return Ok(());
    }
    let percent = value.ends_with('%');
    let numbers = numbers_within(value, MAX_COORD)?;
    let [number] = numbers[..] else {
        return Err("a number that does not read");
    };
    let held = match name {
        "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity" | "offset" => {
            if percent {
                (0.0..=100.0).contains(&number)
            } else {
                (0.0..=1.0).contains(&number)
            }
        }
        "stroke-miterlimit" => (1.0..=1000.0).contains(&number),
        "font-size" => (0.0..=1000.0).contains(&number),
        // A size or radius cannot be negative, and a percentage of the
        // viewport past a few times it is not an icon.
        "width" | "height" | "r" | "rx" | "ry" | "fr" | "stroke-width" => {
            number >= 0.0 && (!percent || number <= 1000.0)
        }
        _ => !percent || number.abs() <= 1000.0,
    };
    held.then_some(()).ok_or("a number out of range")
}

/// The attributes whose value is one number, by the name it is read under.
const NUMERIC: &[&str] = &[
    "x",
    "y",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "x1",
    "x2",
    "y1",
    "y2",
    "fx",
    "fy",
    "fr",
    "width",
    "height",
    "opacity",
    "fill-opacity",
    "stroke-opacity",
    "stop-opacity",
    "offset",
    "stroke-width",
    "stroke-dashoffset",
    "stroke-miterlimit",
    "font-size",
];

/// The `style` properties an icon may set. Anything else (`filter`,
/// `mask`, `clip-path`, `transform`, animation, positioning) can make the
/// renderer repeat, fetch or rasterise at a size of the file's choosing,
/// and a plain icon needs none of it.
const STYLE_PROPERTIES: &[&str] = &[
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-miterlimit",
    "opacity",
    "color",
    "visibility",
    "display",
    "clip-rule",
    "stop-color",
    "stop-opacity",
];

/// A `style` attribute: plain declarations of the properties above, with
/// the same number ranges as the attributes of the same name. `url(#…)`
/// is a paint server, so it is read only where a paint goes.
fn style(value: &str, in_clip: bool) -> Result<(), &'static str> {
    for declaration in value.split(';') {
        let declaration = declaration.trim();
        if declaration.is_empty() {
            continue;
        }
        let (name, said) = declaration
            .split_once(':')
            .ok_or("CSS other than plain properties")?;
        let (name, said) = (name.trim().to_ascii_lowercase(), said.trim());
        if !STYLE_PROPERTIES.contains(&name.as_str()) || said.is_empty() {
            return Err("CSS other than plain properties");
        }
        let lower = said.to_ascii_lowercase();
        if lower.contains("var(") || lower.contains("calc(") || lower.contains("expression(") {
            return Err("CSS other than plain properties");
        }
        if lower.contains("url(") {
            if !matches!(name.as_str(), "fill" | "stroke") || in_clip {
                return Err("a clip inside a clip");
            }
            let inside = lower
                .split_once("url(")
                .map(|(_, rest)| rest.trim_start_matches([' ', '"', '\'']))
                .unwrap_or_default();
            if !inside.starts_with('#') {
                return Err("a link to something outside");
            }
        } else if lower.contains('(')
            && !["rgb(", "rgba(", "hsl(", "hsla(", "oklch("]
                .iter()
                .any(|call| lower.starts_with(call))
        {
            return Err("CSS other than plain properties");
        }
        if lower.contains('(') {
            numbers_within(said, MAX_COORD)?;
        }
        if NUMERIC.contains(&name.as_str()) {
            numeric(&name, said)?;
        } else if name == "stroke-dasharray" {
            if numbers_within(said, MAX_COORD)?.len() > 64 {
                return Err("a number out of range");
            }
        }
    }
    Ok(())
}

/// The element's `id` and, for a gradient, the gradient its `href`
/// names.
fn attributes(
    mut rest: &str,
    in_clip: bool,
    kind: &str,
) -> Result<(Option<String>, Option<String>), &'static str> {
    let (mut id, mut href, mut count) = (None, None, 0);
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return Ok((id, href));
        }
        count += 1;
        if count > MAX_ATTRIBUTES {
            return Err("too many attributes");
        }
        let (name, after) = rest.split_once('=').ok_or("an attribute without a value")?;
        let name = name.trim().to_ascii_lowercase();
        let after = after.trim_start();
        let quote = after
            .chars()
            .next()
            .filter(|c| matches!(c, '"' | '\''))
            .ok_or("an attribute without quotes")?;
        let (value, next) = after[1..].split_once(quote).ok_or("an open attribute")?;
        rest = next;
        if value.len() > MAX_VALUE {
            return Err("an attribute too long");
        }
        if value.contains(['&', '<', '\\']) {
            return Err("an entity or an escape in an attribute");
        }
        let local = name.rsplit(':').next().unwrap_or_default();
        // An event handler is `on` and a word (`onload`, `onclick`); a plain attribute that
        // merely begins with those letters is not one, and the opacity family in particular
        // (`opacity`, `fill-opacity`, `stop-opacity`) is an ordinary icon attribute.
        let handler = local.len() > 2
            && local.starts_with("on")
            && local[2..].bytes().all(|b| b.is_ascii_alphabetic());
        if handler {
            return Err("a script");
        }
        if matches!(local, "src" | "base") {
            return Err("a link to something outside");
        }
        if local == "href" {
            // Only a gradient links, and only to another gradient in the
            // file; the chain is followed in `gradient_links`.
            let target = value.trim().strip_prefix('#').unwrap_or_default();
            if !matches!(kind, "lineargradient" | "radialgradient")
                || target.is_empty()
                || target.contains(char::is_whitespace)
            {
                return Err("a link to something outside");
            }
            href = Some(target.to_owned());
            continue;
        }
        if name.starts_with("xmlns") {
            continue;
        }
        if local == "id" {
            if value.is_empty() || value.contains(char::is_whitespace) {
                return Err("an id that does not read");
            }
            id = Some(value.to_owned());
            continue;
        }
        if local == "style" {
            style(value, in_clip)?;
            continue;
        }
        // Numbers the renderer paints at: a coordinate, a size, a path, a
        // transform. Each is held to a range an icon lives in.
        match local {
            "viewbox" => {
                let numbers = numbers_within(value, 1_000_000.0)?;
                let [_, _, width, height] = numbers[..] else {
                    return Err("a viewBox that does not read");
                };
                if width <= 0.0 || height <= 0.0 {
                    return Err("a viewBox that does not read");
                }
            }
            "d" | "points" => {
                numbers_within(value, MAX_COORD)?;
            }
            "transform" | "gradienttransform" => {
                let lower = value.to_ascii_lowercase();
                let named = lower.match_indices('(').all(|(at, _)| {
                    let word: String = lower[..at]
                        .chars()
                        .rev()
                        .take_while(|c| c.is_ascii_alphabetic())
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect();
                    matches!(
                        word.as_str(),
                        "matrix" | "translate" | "scale" | "rotate" | "skewx" | "skewy"
                    )
                });
                if !named {
                    return Err("a transform that does not read");
                }
                numbers_within(value, 10_000.0)?;
            }
            "stroke-dasharray" => {
                if numbers_within(value, MAX_COORD)?.len() > 64 {
                    return Err("a number out of range");
                }
            }
            _ if NUMERIC.contains(&local) => numeric(local, value)?,
            _ => {}
        }
        let value = value.to_ascii_lowercase();
        if value.contains("@import") || value.contains("/*") {
            return Err("CSS other than plain properties");
        }
        for (at, _) in value.match_indices("url(") {
            // A paint server or a clip, named where one goes; a `url(…)`
            // anywhere else (`filter`, `marker`, …) is a reference the
            // renderer would follow for no icon's need.
            if !matches!(local, "fill" | "stroke" | "clip-path" | "mask") {
                return Err("a link to something outside");
            }
            let inside = value[at + 4..].trim_start_matches([' ', '"', '\'']);
            if !inside.starts_with('#') {
                return Err("a link to something outside");
            }
            if in_clip {
                return Err("a clip inside a clip");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg(inside: &str) -> String {
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\">{inside}</svg>")
    }

    #[test]
    fn icons_as_packs_have_them_pass() {
        for inside in [
            "<path fill=\"currentColor\" d=\"M0 0h24v24z\"/>",
            "<g fill='none'><title>A > b</title><circle cx=\"1\" cy=\"1\" r=\"1\"></circle></g>",
            "<defs><clipPath id=\"a\"><path d=\"M0 0\"/></clipPath></defs><g clip-path=\"url(#a)\"/>",
            "<!-- made by <hand> --><rect width=\"1\" height=\"1\" style=\"fill:url(#g)\"/>",
            "<path opacity=\"0.5\" fill-opacity=\"0.5\" stroke-opacity='0.5' d=\"M0 0\"/>",
            "<g opacity=\"0.5\" style=\"opacity:0.5\"><path d=\"M0 0\"/></g>",
            "<defs><linearGradient id=\"g\"><stop offset=\"0\" stop-opacity=\"0.5\"/>\
             </linearGradient></defs><rect fill=\"url(#g)\" width=\"1\" height=\"1\"/>",
            "<defs><linearGradient id=\"a\" href=\"#b\"/><linearGradient id=\"b\">\
             <stop offset=\"0\"/></linearGradient></defs><rect fill=\"url(#a)\" width=\"1\" height=\"1\"/>",
            "<g transform=\"translate(1e1 2) scale(0.5)\" style=\"fill:rgb(1,2,3);stroke-width:2px\">\
             <path d=\"M0 0h24v24z\"/></g>",
        ] {
            assert_eq!(check(svg(inside).as_bytes()), Ok(()), "{inside}");
        }
        let whole = format!("\u{feff}<?xml version=\"1.0\"?>\n{}\n", svg(""));
        assert_eq!(check(whole.as_bytes()), Ok(()));
    }

    #[test]
    fn what_reaches_out_or_repeats_is_refused() {
        for inside in [
            "<image href=\"file:///c:/x.png\"/>",
            "<use href=\"#a\"/>",
            "<script>1</script>",
            "<style>@import url(x)</style>",
            "<foreignObject/>",
            "<path onload=\"x()\"/>",
            "<path onclick=\"x()\" opacity=\"0.5\"/>",
            "<path ONLOAD=\"x()\"/>",
            "<path fill=\"url(http://a/b#c)\"/>",
            "<path style=\"fill:URL( 'x.svg#a')\"/>",
            "<linearGradient xlink:href=\"x.svg#a\"/>",
            "<path d=\"&a;\"/>",
            "<title>&a;</title>",
            "<mask id=\"a\"><path mask=\"url(#b)\"/></mask>",
            "<clipPath id=\"a\" clip-path=\"url(#b)\"/>",
            "<path style=\"fill:u\\72l(x)\"/>",
            "<path style=\"filter:url(#f)\" d=\"M0 0\"/>",
            "<path style=\"mask:url(#m)\" d=\"M0 0\"/>",
            "<path style=\"transform:scale(9999)\" d=\"M0 0\"/>",
            "<path style=\"width:99999px\" d=\"M0 0\"/>",
            "<path style=\"opacity:2\" d=\"M0 0\"/>",
            "<path filter=\"url(#f)\" d=\"M0 0\"/>",
            "<defs><linearGradient id=\"a\" href=\"#a\"/></defs>",
            "<defs><linearGradient id=\"a\" href=\"#b\"/><linearGradient id=\"b\" href=\"#a\"/></defs>",
            "<defs><linearGradient id=\"a\" href=\"#missing\"/></defs>",
            "<defs><linearGradient id=\"a\"/><linearGradient id=\"a\"/></defs>",
            "<path href=\"#a\" d=\"M0 0\"/>",
            "<rect width=\"1e9\" height=\"1\"/>",
            "<rect width=\"-1\" height=\"1\"/>",
            "<circle cx=\"0\" cy=\"0\" r=\"1e9\"/>",
            "<path opacity=\"2\" d=\"M0 0\"/>",
            "<path d=\"M0 0L1e9 0\"/>",
            "<g transform=\"scale(1e9)\"><path d=\"M0 0\"/></g>",
            "<g>",
            "</g>",
            "<path d=M0/>",
            "<path d=\"M0/>",
        ] {
            assert!(check(svg(inside).as_bytes()).is_err(), "{inside}");
        }
        for whole in [
            "",
            "hello",
            "<path d=\"M0\"/>",
            "<!DOCTYPE svg [<!ENTITY a \"b\">]><svg/>",
            "<svg/><svg/>",
            "<svg/>tail",
            "<svg",
        ] {
            assert!(check(whole.as_bytes()).is_err(), "{whole}");
        }
        assert!(check(b"\xff\xfe<svg/>").is_err());
        assert!(check(svg(&"<g>".repeat(40)).as_bytes()).is_err());
        assert!(check(svg(&"<g/>".repeat(3000)).as_bytes()).is_err());
        assert!(check(&vec![b' '; MAX_SVG + 1]).is_err());
        let chain = (0..20)
            .map(|n| format!("<linearGradient id=\"g{n}\" href=\"#g{}\"/>", n + 1))
            .collect::<String>();
        let chain = format!("<defs>{chain}<linearGradient id=\"g20\"/></defs>");
        assert!(
            check(svg(&chain).as_bytes()).is_err(),
            "a long gradient chain"
        );
        assert!(check(b"<svg viewBox=\"0 0 1e9 24\"/>").is_err());
        assert!(check(b"<svg viewBox=\"0 0 0 24\"/>").is_err());
        assert_eq!(check(b"<svg viewBox=\"0 0 24 24\"/>"), Ok(()));
    }
}
