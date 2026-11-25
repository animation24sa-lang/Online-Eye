//! Guest mode: public profile lookup via the t.me web page (no Telegram account).
//! Telegram does not expose online status to anonymous visitors, so guest
//! entries only carry name, photo and bio until the user signs in.

use std::io::Read;
use std::time::Duration;

pub struct Found {
    pub username: String,
    pub name: String,
    pub bio: Option<String>,
    pub avatar: Option<Vec<u8>>,
}

pub fn valid_username(u: &str) -> bool {
    (4..=32).contains(&u.len()) && u.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Stable synthetic id for a guest entry (negative so it never clashes with real ids).
pub fn guest_id(username: &str) -> i64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in username.to_ascii_lowercase().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    -(((h & 0x000F_FFFF_FFFF_FFFF) as i64) + 1)
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36")
        .build()
}

pub fn lookup(username: &str) -> Result<Found, String> {
    if !valid_username(username) {
        return Err("Юзернейм: 4–32 символа, латиница, цифры и _".into());
    }
    if username.to_ascii_lowercase().ends_with("bot") {
        return Err("Это бот — у ботов нет статуса «в сети»".into());
    }
    let html = agent()
        .get(&format!("https://t.me/{username}"))
        .call()
        .map_err(|_| "Не удалось открыть t.me — проверьте интернет".to_string())?
        .into_string()
        .map_err(|_| "Не удалось прочитать страницу t.me".to_string())?;

    let title = meta(&html, "og:title").unwrap_or_default();
    if !html.contains("tgme_page_title") || title.starts_with("Telegram: Contact @") {
        return Err("Пользователь с таким юзернеймом не найден".into());
    }
    let extra = between(&html, "tgme_page_extra\">", "</div>").map(strip_tags).unwrap_or_default().to_lowercase();
    let is_group = ["subscriber", "member", "online", "подписчик", "участник"].iter().any(|w| extra.contains(w))
        || html.contains("tgme_channel_info")
        || html.contains("Preview channel");
    if is_group {
        return Err("Это канал или группа, а не человек".into());
    }
    let bio = meta(&html, "og:description")
        .filter(|d| !d.is_empty() && !d.contains("right away") && !d.contains("можете написать"));
    let avatar = meta(&html, "og:image")
        .filter(|u| u.starts_with("https://") && !u.contains("telegram.org/img/"))
        .and_then(|u| download(&u));
    Ok(Found { username: username.to_string(), name: title, bio, avatar })
}

fn download(url: &str) -> Option<Vec<u8>> {
    let resp = agent().get(url).call().ok()?;
    let mut bytes = Vec::new();
    resp.into_reader().take(3_000_000).read_to_end(&mut bytes).ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

fn meta(html: &str, prop: &str) -> Option<String> {
    let key = format!("property=\"{prop}\" content=\"");
    let i = html.find(&key)? + key.len();
    let j = html[i..].find('"')? + i;
    Some(decode(&html[i..j]).trim().to_string())
}

fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let i = s.find(a)? + a.len();
    let j = s[i..].find(b)? + i;
    Some(&s[i..j])
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode(&out)
}

fn decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(j) = rest.find(';').filter(|j| *j < 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..j];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[j + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_entities() {
        assert_eq!(decode("A &amp; B &#33; &#x41; &quot;x&quot;"), "A & B ! A \"x\"");
    }

    #[test]
    fn reads_meta_tags() {
        let html = r#"<meta property="og:title" content="Anna &amp; Co"><div class="tgme_page_extra">@anna</div>"#;
        assert_eq!(meta(html, "og:title").as_deref(), Some("Anna & Co"));
        assert_eq!(between(html, "tgme_page_extra\">", "</div>"), Some("@anna"));
    }

    #[test]
    fn ids_are_negative_and_stable() {
        assert!(guest_id("durov") < 0);
        assert_eq!(guest_id("Durov"), guest_id("durov"));
        assert!(guest_id("durov").unsigned_abs() < (1u64 << 53));
    }
}
