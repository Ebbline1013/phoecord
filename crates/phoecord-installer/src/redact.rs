//! Removes secrets and personal data from log text before a user sends it to someone else.
//!
//! It errs on the side of masking: a lost detail in a log costs a question, a leaked token costs
//! the account. Discord IDs become stable labels (`<id:1>`), so lines about the same server or
//! person can still be matched within one report.

use regex::{Captures, Regex};
use std::collections::HashMap;

/// Keys whose value is an identifier of the machine in a macOS crash report.
const CRASH_IDS: &str =
    "crashReporterKey|deviceIdentifierForVendor|sleepWakeUUID|bootSessionUUID|userID";

pub struct Redactor {
    rules: Vec<(Regex, &'static str)>,
    /// `(text, replacement)`: the home folder first, then names matched as whole words.
    home: Option<String>,
    names: Vec<(Regex, &'static str)>,
    snowflake: Regex,
    ids: HashMap<String, usize>,
}

fn rule(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

impl Redactor {
    /// `home`, `user` and `host`: this machine's home folder, account name and host name.
    pub fn new(home: Option<&str>, user: Option<&str>, host: Option<&str>) -> Redactor {
        let crash_ids = format!(r#""({CRASH_IDS})"(\s*:\s*)("[^"]*"|\d+)"#);
        let rules = vec![
            // A PEM block (a private key above all), whole. One cut off before its end line
            // is hidden to the end of the text: what is left of a key is still a key.
            (
                rule(r"(?s)-----BEGIN [A-Z0-9 ]*-----.*?(?:-----END [A-Z0-9 ]*-----|\z)"),
                "<hidden>",
            ),
            // A JWT, wherever it stands.
            (
                rule(r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b"),
                "<token>",
            ),
            // Discord tokens, wherever they stand.
            (rule(r"mfa\.[A-Za-z0-9_-]{20,}"), "<token>"),
            (
                rule(r"[A-Za-z0-9_-]{23,}\.[A-Za-z0-9_-]{6,7}\.[A-Za-z0-9_-]{25,}"),
                "<token>",
            ),
            // A bare `Bearer <token>` / `Basic <base64>` outside a header
            // line (a quoted request, a debug print) is a credential too.
            (
                rule(r"(?i)\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]{8,}"),
                "$1 <hidden>",
            ),
            // Headers: the rest of the line.
            (
                rule(
                    r#"(?i)\b(authorization|set-cookie|cookie|x-super-properties|x-fingerprint)\b("?\s*[:=]).*"#,
                ),
                "$1$2 <hidden>",
            ),
            (
                rule(
                    r#"(?i)\b([a-z_]*token|password|passwd|secret|api[_-]?key|session[_-]?id|ticket)\b(\\*"?\s*[:=]\s*\\*"?)[^\s"'\\,&;}<]+"#,
                ),
                "$1$2<hidden>",
            ),
            (rule(r"[\w.+-]+@[\w-]+(\.[\w-]+)*\.[A-Za-z]{2,}"), "<email>"),
            (
                rule(concat!(
                    r"\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-",
                    r"[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\b"
                )),
                "<uuid>",
            ),
            // Phone numbers: international, Japanese, and North American shapes. A date, a
            // version and a time of day match none of them.
            (rule(r"\+\d{1,3}(?:[\s().-]*\d){7,14}\b"), "<phone>"),
            (rule(r"\(\d{3}\)\s*\d{3}-\d{4}\b"), "<phone>"),
            (rule(r"\b0\d{1,4}-\d{2,4}-\d{4}\b"), "<phone>"),
            (rule(r"\b\d{3}-\d{3}-\d{4}\b"), "<phone>"),
            // `scheme://user:password@host`
            (rule(r#"([a-z][a-z0-9+.-]*://)[^/\s"@]+@"#), "$1<hidden>@"),
            // A URL fragment can carry a token: hidden whole.
            (
                rule(r#"((?:https?|wss?)://[^\s"'#]+)#[^\s"')]+"#),
                "$1#<fragment>",
            ),
            (
                rule(r#"((?:https?|wss?)://[^\s"'?]+)\?[^\s"')]+"#),
                "$1?<query>",
            ),
            (rule(r"(webhooks/\d+/)[A-Za-z0-9_-]+"), "$1<token>"),
            (
                rule(r"(discord\.gg/|discord\.com/invite/|/invites/)[A-Za-z0-9-]+"),
                "$1<invite>",
            ),
            // What the client's own UI sent: may quote what the user typed.
            (
                rule(
                    r"(loader (?:ui\.event \S+|modal_event not run|menu_action without its fields):).*",
                ),
                "$1 <payload>",
            ),
            // A replacement rule the user wrote, with the parser's quote of it.
            (
                rule(
                    r"(?s)(TextReplace: invalid regex )`.*?` skipped: (?:regex parse error:.*?\nerror: )?",
                ),
                "$1<rule> skipped: ",
            ),
            (rule(&crash_ids), r#""$1"$2"<hidden>""#),
            (
                rule(r"\b(?:[0-9a-fA-F]{1,4}:){5,7}[0-9a-fA-F]{1,4}\b"),
                "<ip>",
            ),
            (
                rule(r"\b(?:[23][0-9a-fA-F]{3}|fe80):[0-9a-fA-F]{0,4}:[0-9a-fA-F:]*"),
                "<ip>",
            ),
        ];
        let word = |s: Option<&str>, to: &'static str| {
            s.filter(|s| s.chars().count() >= 3)
                .map(|s| (rule(&format!(r"(?i)\b{}\b", regex::escape(s))), to))
        };
        Redactor {
            rules,
            home: home.filter(|h| h.len() > 1).map(str::to_string),
            names: [word(host, "<host>"), word(user, "<user>")]
                .into_iter()
                .flatten()
                .collect(),
            snowflake: rule(r"\b\d{17,20}\b"),
            ids: HashMap::new(),
        }
    }

    pub fn redact(&mut self, text: &str) -> String {
        let mut out = match &self.home {
            // In JSON (`install.log`) and debug output a Windows path has its `\` doubled,
            // and a Windows home is as often written with `/` (`C:/Users/...`) as with `\`.
            Some(h) => {
                let mut out = text.to_string();
                for variant in [
                    h.clone(),
                    h.replace('\\', r"\\"),
                    h.replace('\\', "/"),
                    h.replace('/', "\\"),
                ] {
                    if variant.len() > 1 {
                        out = out.replace(&variant, "~");
                    }
                }
                out
            }
            None => text.to_string(),
        };
        for (re, to) in &self.rules {
            out = re.replace_all(&out, *to).into_owned();
        }
        // Card numbers (13-19 digits, grouped or plain) that pass the Luhn
        // check: hidden before the snowflake rule can label one an id. A
        // number that fails Luhn is left to the other rules.
        out = rule(r"\b(?:\d(?:[ -]?\d){12,15}|\d{4}(?:[ -]\d{4}){3}(?:[ -]\d{1,3})?)\b")
            .replace_all(&out, |caps: &Captures| {
                let text = &caps[0];
                let digits: Vec<u32> = text.chars().filter_map(|c| c.to_digit(10)).collect();
                let luhn = digits.iter().rev().enumerate().fold(0u32, |sum, (i, d)| {
                    let d = if i % 2 == 1 { d * 2 } else { *d };
                    sum + if d > 9 { d - 9 } else { d }
                });
                if (13..=19).contains(&digits.len()) && luhn % 10 == 0 {
                    "<card>".to_string()
                } else {
                    text.to_string()
                }
            })
            .into_owned();
        // Someone else's home folder (a path from a build machine or another account).
        out = rule(r"(/Users/|/home/)[^/\s\x22']+")
            .replace_all(&out, "$1<user>")
            .into_owned();
        // The same on Windows, also with the doubled backslashes of JSON. A name may have spaces:
        // up to the next backslash when there is one, else one word.
        out = rule(r#"(?i)(\\+Users\\+)(?:[^\\/:*?"'<>|\r\n]+(\\)|[^\\/\s"'<]+)"#)
            .replace_all(&out, "$1<user>$2")
            .into_owned();
        // The same home folder written with forward slashes (`C:/Users/Bob Smith/...`).
        out = rule(r#"(?i)([a-z]:/+Users/+)(?:[^/\r\n"']+(/)|[^\s/"'<]+)"#)
            .replace_all(&out, "$1<user>$2")
            .into_owned();
        // A Discord handle (`@name`, `@name#1234`). `@everyone` and `@here` name nobody,
        // and a bare number is a mention the snowflake labels below already handle.
        out = rule(r"(^|[^\w.+-])@([A-Za-z0-9_](?:[A-Za-z0-9_.]{0,30}[A-Za-z0-9_])?)(#\d{4})?")
            .replace_all(&out, |c: &Captures| {
                // An address after `@` (`socks5://<hidden>@10.1.2.3:1080`) is a
                // host, not a handle: the IP rule below hides it as `<ip>`.
                let host =
                    c[2].contains('.') && c[2].bytes().all(|b| b.is_ascii_digit() || b == b'.');
                if host || matches!(&c[2], "everyone" | "here") {
                    c[0].to_string()
                } else {
                    format!("{}@<user>", &c[1])
                }
            })
            .into_owned();
        out = rule(r"\b(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})\b")
            .replace_all(&out, |c: &Captures| {
                let local = &c[1] == "127" || &c[0] == "0.0.0.0";
                let ip = (1..5).all(|i| c[i].parse::<u8>().is_ok());
                if ip && !local {
                    "<ip>".to_string()
                } else {
                    c[0].to_string()
                }
            })
            .into_owned();
        for (re, to) in &self.names {
            out = re.replace_all(&out, *to).into_owned();
        }
        let ids = &mut self.ids;
        self.snowflake
            .replace_all(&out, |c: &Captures| {
                let next = ids.len() + 1;
                let n = *ids.entry(c[0].to_string()).or_insert(next);
                format!("<id:{n}>")
            })
            .into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(s: &str) -> String {
        Redactor::new(Some("/Users/anna"), Some("anna"), Some("Annas-Mac")).redact(s)
    }

    /// Put together at run time, so no scanner takes the source for a real token.
    fn fake_token() -> String {
        [&"A".repeat(24), &"b".repeat(6), &"c".repeat(38)]
            .map(String::as_str)
            .join(".")
    }

    #[test]
    fn tokens_cookies_and_passwords_are_hidden() {
        let t = fake_token();
        assert_eq!(clean(&format!("sent {t} on")), "sent <token> on");
        assert_eq!(clean("mfa.abcdefghijklmnopqrstuvwxyz"), "<token>");
        assert_eq!(
            clean("Authorization: Bot abc def"),
            "Authorization: <hidden>"
        );
        assert_eq!(clean("cookie: a=1; b=2"), "cookie: <hidden>");
        assert_eq!(
            clean(r#"{"access_token":"abc123","x":1}"#),
            r#"{"access_token":"<hidden>","x":1}"#
        );
        assert_eq!(clean("password=hunter2 ok"), "password=<hidden> ok");
        assert_eq!(
            clean("upstream socks5://bob:pw@10.1.2.3:1080"),
            "upstream socks5://<hidden>@<ip>:1080"
        );
    }

    #[test]
    fn a_windows_home_folder_is_hidden_in_json_too() {
        // The account name need not be the folder's name.
        let mut r = Redactor::new(Some(r"C:\Users\anna_000"), Some("Anna K"), None);
        assert_eq!(r.redact(r"C:\Users\anna_000\x.log"), r"~\x.log");
        assert_eq!(
            r.redact(r#"{"path":"C:\\Users\\anna_000\\x.log"}"#),
            r#"{"path":"~\\x.log"}"#
        );
    }

    #[test]
    fn personal_data_is_hidden() {
        assert_eq!(clean("mail a.b+c@example.co.uk."), "mail <email>.");
        assert_eq!(
            clean("/Users/anna/Library/x and /Users/bob/y"),
            "~/Library/x and /Users/<user>/y"
        );
        assert_eq!(clean("Anna on Annas-Mac"), "<user> on <host>");
        assert_eq!(
            clean("https://cdn.discordapp.com/a.png?ex=1&hm=2 discord.gg/AbC12"),
            "https://cdn.discordapp.com/a.png?<query> discord.gg/<invite>"
        );
        assert_eq!(
            clean("loader ui.event modal_submit: {\"text\":\"hi\"}"),
            "loader ui.event modal_submit: <payload>"
        );
        assert_eq!(clean("2a02:6b8::feed:ff from 95.24.1.7"), "<ip> from <ip>");
        assert_eq!(
            clean(r#""crashReporterKey" : "AB-12", "userID" : 501"#),
            r#""crashReporterKey" : "<hidden>", "userID" : "<hidden>""#
        );
    }

    #[test]
    fn a_users_own_replacement_rule_is_hidden() {
        assert_eq!(
            clean(
                "TextReplace: invalid regex `(my name` skipped: regex parse error:\n    (my name\n    ^\nerror: unclosed group\nnext"
            ),
            "TextReplace: invalid regex <rule> skipped: unclosed group\nnext"
        );
        assert_eq!(
            clean("TextReplace: invalid regex `/a/x` skipped: flag `x` is not supported"),
            "TextReplace: invalid regex <rule> skipped: flag `x` is not supported"
        );
    }

    #[test]
    fn json_inside_json_is_masked_too() {
        assert_eq!(
            clean(r#"{"msg":"{\"token\":\"abc123\",\"session_id\":\"0f9e\"}"}"#),
            r#"{"msg":"{\"token\":\"<hidden>\",\"session_id\":\"<hidden>\"}"}"#
        );
    }

    #[test]
    fn a_windows_home_folder_is_hidden_however_it_is_written() {
        // The account's name is not always the folder's.
        let mut r = Redactor::new(Some(r"C:\Users\annap"), Some("Anna Petrova"), None);
        let mut clean = |s: &str| r.redact(s);
        assert_eq!(clean(r"C:\Users\annap\x.log"), r"~\x.log");
        assert_eq!(
            clean(r#"{"path":"C:\\Users\\annap\\x.log"}"#),
            r#"{"path":"~\\x.log"}"#
        );
        assert_eq!(
            clean(r"C:\Users\Bob Smith\y and D:\Users\bob"),
            r"C:\Users\<user>\y and D:\Users\<user>"
        );
    }

    #[test]
    fn ids_get_stable_labels() {
        let mut r = Redactor::new(None, None, None);
        assert_eq!(
            r.redact("pick:157550539830618535 in 157216407552838873"),
            "pick:<id:1> in <id:2>"
        );
        assert_eq!(r.redact("again 157216407552838873"), "again <id:2>");
    }

    #[test]
    fn what_a_fix_needs_stays() {
        for s in [
            "[1797366033.235] [pid 40571] proxy on 127.0.0.1:18463",
            "access_gate: patched (rva 0x36a9778) on 2.0.101321",
            "structural http_send: missed (core::fmt::Write) at 22:06:01",
            "client build: code sha256 870a9c31dce1a92f26b34d5484ad1177616762b20e27870493116172742aa0c4",
        ] {
            assert_eq!(clean(s), s);
        }
    }

    #[test]
    fn forward_slash_homes_jwts_pem_phones_uuids_handles_and_fragments_are_hidden() {
        let mut r = Redactor::new(Some(r"C:\Users\anna_000"), Some("Anna K"), None);
        assert_eq!(r.redact("C:/Users/anna_000/x.log"), "~/x.log");
        assert_eq!(
            r.redact("C:/Users/Bob Smith/y and D:/Users/bob"),
            "C:/Users/<user>/y and D:/Users/<user>"
        );
        let jwt = [
            "eyJhbGciOiJIUzI1NiJ9",
            "eyJzdWIiOiIxMjM0NTY3ODkwIn0",
            "SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c",
        ]
        .join(".");
        assert_eq!(clean(&format!("auth {jwt} ok")), "auth <token> ok");
        assert_eq!(
            clean("-----BEGIN PRIVATE KEY-----\nabc123\n-----END PRIVATE KEY-----\nafter"),
            "<hidden>\nafter"
        );
        assert_eq!(clean("-----BEGIN PRIVATE KEY-----\nabc123"), "<hidden>");
        assert_eq!(
            clean("call +81 90-1234-5678 or 090-1234-5678"),
            "call <phone> or <phone>"
        );
        assert_eq!(clean("call (415) 555-0132"), "call <phone>");
        assert_eq!(
            clean("id 550e8400-e29b-41d4-a716-446655440000 end"),
            "id <uuid> end"
        );
        assert_eq!(
            clean("hi @anna_dev and @bob#1234"),
            "hi @<user> and @<user>"
        );
        assert_eq!(clean("ping @everyone"), "ping @everyone");
        assert_eq!(
            clean("https://example.com/cb#access_token=abc123 end"),
            "https://example.com/cb#<fragment> end"
        );
        assert_eq!(
            clean("https://example.com/cb?x=1#frag"),
            "https://example.com/cb?<query>"
        );
    }

    #[test]
    fn bare_credentials_and_cards_are_hidden() {
        let out = clean("auth Bearer abcdefghijklmnopqrstuvwxyz0123456789 end");
        assert!(!out.contains("abcdefghijklmnopqrstuvwxyz"), "{out}");
        let out = clean("Basic dXNlcjpwYXNzd29yZA== end");
        assert!(!out.contains("dXNlcjpwYXNzd29yZA"), "{out}");
        let out = clean("card 4242 4242 4242 4242 end");
        assert!(out.contains("<card>"), "{out}");
        assert!(!out.contains("4242"), "{out}");
    }
}
