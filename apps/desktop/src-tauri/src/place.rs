//! Finds coordinates, places and addresses.

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::Url;
use ureq::tls::{RootCerts, TlsConfig};

/// The usage policy of OpenStreetMap's server allows one request per second.
/// https://operations.osmfoundation.org/policies/nominatim/
const PAUSE: Duration = Duration::from_millis(1100);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Place {
    pub name: String,
    /// The full address; empty for coordinates.
    pub address: String,
    pub at: (f64, f64),
    /// South, north, west and east edge.
    pub area: Option<[f64; 4]>,
}

/// Remembers answers until the app closes, so that nothing is asked twice.
#[derive(Default)]
pub struct Finder(Mutex<Memory>);

#[derive(Default)]
struct Memory {
    last: Option<Instant>,
    answers: HashMap<String, Vec<Hit>>,
}

/// The fields of a Nominatim answer that are used here.
#[derive(Clone, Deserialize)]
struct Hit {
    lat: String,
    lon: String,
    #[serde(default)]
    name: Option<String>,
    display_name: String,
    #[serde(default)]
    boundingbox: Option<[String; 4]>,
    #[serde(default)]
    namedetails: Option<BTreeMap<String, String>>,
}

impl Finder {
    /// Coordinates are worked out here; only other text goes to the service.
    /// `language` picks among the names in the answer and is not sent.
    pub fn find(&self, text: &str, service: &str, language: &str) -> Result<Vec<Place>> {
        let text = text.trim();
        if let Some(at) = coordinates(text)? {
            return Ok(vec![Place {
                name: format!("{:.5}, {:.5}", at.0, at.1),
                address: String::new(),
                at,
                area: None,
            }]);
        }
        let url = address(service, text)?;
        // Kept locked while asking, so that there is never more than one request at a time.
        let mut memory = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if !memory.answers.contains_key(url.as_str()) {
            if let Some(last) = memory.last {
                std::thread::sleep(PAUSE.saturating_sub(last.elapsed()));
            }
            let answer = ask(&url);
            memory.last = Some(Instant::now());
            memory.answers.insert(url.to_string(), answer?);
        }
        let hits = &memory.answers[url.as_str()];
        Ok(hits.iter().filter_map(|h| place(h, language)).collect())
    }
}

fn address(service: &str, text: &str) -> Result<Url> {
    let base =
        Url::parse(service.trim()).context("the address of the search service is not valid")?;
    let local = matches!(base.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    ensure!(
        base.scheme() == "https" || (base.scheme() == "http" && local),
        "the address of the search service must start with https://"
    );
    let mut url = base.clone();
    url.set_path(&format!("{}/search", base.path().trim_end_matches('/')));
    url.set_fragment(None);
    url.query_pairs_mut()
        .append_pair("q", text)
        .append_pair("format", "jsonv2")
        .append_pair("limit", "8")
        .append_pair("namedetails", "1");
    Ok(url)
}

fn ask(url: &Url) -> Result<Vec<Hit>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent(concat!("geosetter-rs/", env!("CARGO_PKG_VERSION")))
        // The text goes only to the service that the app names.
        .max_redirects(0)
        .http_status_as_error(false)
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let host = url.host_str().unwrap_or_default();
    let mut answer = agent
        .get(url.as_str())
        .call()
        .with_context(|| format!("cannot reach {host}"))?;
    match answer.status().as_u16() {
        200 => {}
        403 | 429 => bail!(
            "{host} refuses searches at the moment; try again later or use another search service"
        ),
        code => bail!("{host} answered with error {code}"),
    }
    answer
        .body_mut()
        .read_json()
        .with_context(|| format!("{host} sent an answer that is not a list of places"))
}

fn place(hit: &Hit, language: &str) -> Option<Place> {
    let at = (hit.lat.parse().ok()?, hit.lon.parse().ok()?);
    let area = hit.boundingbox.as_ref().and_then(|b| {
        let edges: Vec<f64> = b.iter().filter_map(|e| e.parse().ok()).collect();
        <[f64; 4]>::try_from(edges).ok()
    });
    let short = language.split('-').next().unwrap_or_default();
    let name = hit
        .namedetails
        .as_ref()
        .and_then(|names| names.get(&format!("name:{short}")))
        .or(hit.name.as_ref())
        .filter(|n| !n.is_empty())
        .cloned()
        // Plain addresses have no name of their own.
        .unwrap_or_else(|| {
            hit.display_name
                .split(", ")
                .take(2)
                .collect::<Vec<_>>()
                .join(", ")
        });
    valid(at).then(|| Place {
        name,
        address: hit.display_name.clone(),
        at,
        area,
    })
}

fn valid((lat, lon): (f64, f64)) -> bool {
    (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
}

#[derive(Clone, Copy, PartialEq)]
enum Token {
    /// The number and whether it is written like a coordinate, with a fraction.
    Number(f64, bool),
    /// Degrees, minutes or seconds: 0, 1 or 2.
    Unit(usize),
    /// N, S, E or W.
    Side(char),
    Comma,
}

/// Reads decimal degrees or degrees, minutes and seconds. `None` if the text is something else,
/// an error if it can only be meant as coordinates but is out of range.
fn coordinates(text: &str) -> Result<Option<(f64, f64)>> {
    let Some(tokens) = tokens(text) else {
        return Ok(None);
    };
    let sided = tokens.iter().any(|t| matches!(t, Token::Side(_)));
    let marked = sided
        || tokens
            .iter()
            .any(|t| matches!(t, Token::Unit(_) | Token::Number(_, true)));
    let Some(at) = (if sided {
        with_sides(&tokens)
    } else {
        without_sides(&tokens)
    }) else {
        return Ok(None);
    };
    if valid(at) {
        return Ok(Some(at));
    }
    // Two whole numbers may just as well be a postcode and a house number.
    ensure!(
        !marked,
        "these coordinates are out of range; enter latitude first, then longitude"
    );
    Ok(None)
}

fn tokens(text: &str) -> Option<Vec<Token>> {
    let text = text.replace("''", "\"").replace('−', "-");
    let chars: Vec<char> = text.chars().collect();
    let digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    // "50,1 7,2" has decimal commas, "50.1,7.2" and "50,7" do not.
    let inner = (1..chars.len())
        .filter(|&i| chars[i] == ',' && digit(i - 1) && digit(i + 1))
        .count();
    let comma = !text.contains('.') && inner >= 2;
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = match c {
            c if c.is_whitespace() => {
                i += 1;
                continue;
            }
            '-' | '0'..='9' => {
                if c == '-'
                    && (!digit(i + 1)
                        || i > 0 && !chars[i - 1].is_whitespace() && chars[i - 1] != ',')
                {
                    return None;
                }
                let start = i;
                i += 1;
                while digit(i) {
                    i += 1;
                }
                let fraction = digit(i + 1)
                    && (chars.get(i) == Some(&'.') || comma && chars.get(i) == Some(&','));
                if fraction {
                    i += 1;
                    while digit(i) {
                        i += 1;
                    }
                }
                let number: String = chars[start..i].iter().collect();
                out.push(Token::Number(
                    number.replace(',', ".").parse().ok()?,
                    fraction,
                ));
                continue;
            }
            '°' | 'º' => Token::Unit(0),
            '\'' | '′' | '’' => Token::Unit(1),
            '"' | '″' | '”' => Token::Unit(2),
            'N' | 'S' | 'E' | 'W' | 'n' | 's' | 'e' | 'w' => Token::Side(c.to_ascii_uppercase()),
            ',' | ';' => Token::Comma,
            _ => return None,
        };
        out.push(next);
        i += 1;
    }
    Some(out)
}

/// One coordinate: degrees, then perhaps minutes and seconds.
fn angle(tokens: &[Token]) -> Option<f64> {
    let mut parts: Vec<f64> = Vec::new();
    let mut unit = false;
    for t in tokens {
        match *t {
            Token::Number(n, _)
                if parts.len() < 3 && (parts.is_empty() || (0.0..60.0).contains(&n)) =>
            {
                parts.push(n);
                unit = false;
            }
            Token::Unit(u) if !unit && u + 1 == parts.len() => unit = true,
            _ => return None,
        }
    }
    let size = parts
        .iter()
        .rev()
        .fold(0.0, |rest, part| part.abs() + rest / 60.0);
    Some(if parts.first()?.is_sign_negative() {
        -size
    } else {
        size
    })
}

fn without_sides(tokens: &[Token]) -> Option<(f64, f64)> {
    let numbers = || {
        tokens
            .iter()
            .enumerate()
            .filter(|(_, t)| matches!(t, Token::Number(..)))
    };
    // The second coordinate starts after a comma, at the second degree sign, or at the second of two numbers.
    let comma = tokens.iter().position(|t| *t == Token::Comma);
    let degrees = numbers()
        .filter(|(i, _)| tokens.get(i + 1) == Some(&Token::Unit(0)))
        .nth(1);
    let split = match (comma, degrees) {
        (Some(i), _) => i,
        (None, Some((i, _))) => i,
        _ if numbers().count() == 2 => numbers().nth(1)?.0,
        _ => return None,
    };
    let rest = &tokens[split + usize::from(comma.is_some())..];
    Some((angle(&tokens[..split])?, angle(rest)?))
}

fn with_sides(tokens: &[Token]) -> Option<(f64, f64)> {
    let tokens: Vec<Token> = tokens
        .iter()
        .copied()
        .filter(|t| *t != Token::Comma)
        .collect();
    let side = |t: &Token| match t {
        Token::Side(c) => Some(*c),
        _ => None,
    };
    let sides: Vec<usize> = (0..tokens.len())
        .filter(|&i| side(&tokens[i]).is_some())
        .collect();
    let [a, b] = sides[..] else { return None };
    // "N 50 E 7" or "50 N 7 E".
    let (first, second) = if a == 0 {
        (&tokens[1..b], &tokens[b + 1..])
    } else if b + 1 == tokens.len() {
        (&tokens[..a], &tokens[a + 1..b])
    } else {
        return None;
    };
    let (a, b) = (side(&tokens[a])?, side(&tokens[b])?);
    let (first, second) = (angle(first)?, angle(second)?);
    if first.is_sign_negative() || second.is_sign_negative() {
        return None;
    }
    let ((ns, lat), (ew, lon)) = match a {
        'N' | 'S' => ((a, first), (b, second)),
        _ => ((b, second), (a, first)),
    };
    if !matches!(ns, 'N' | 'S') || !matches!(ew, 'E' | 'W') {
        return None;
    }
    Some((
        if ns == 'S' { -lat } else { lat },
        if ew == 'W' { -lon } else { lon },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    #[test]
    fn reads_coordinates() {
        let same = [
            "50.2083, 7.5",
            "50.2083,7.5",
            "50.2083 7.5",
            "50,2083 7,5",
            "50,2083; 7,5",
            "50,2083, 7,5",
            "50.2083° 7.5°",
            "50.2083N 7.5E",
            "N 50.2083, E 7.5",
            "7.5 E, 50.2083 N",
            "50°12'29.88\"N 7°30'0\"E",
            "50° 12′ 29.88″, 7° 30′",
            "50 12 29.88 N 7 30 0 E",
            "50°12.498' N 7°30' E",
        ];
        for text in same {
            let (lat, lon) = coordinates(text).unwrap().expect(text);
            assert!(
                (lat - 50.2083).abs() < 1e-9 && (lon - 7.5).abs() < 1e-9,
                "{text}: {lat} {lon}"
            );
        }
        let at = |text| coordinates(text).unwrap();
        assert_eq!(at("-33.5, -70.25"), Some((-33.5, -70.25)));
        assert_eq!(at("−0°30', 7°"), Some((-0.5, 7.0)));
        assert_eq!(at("33°30'S 70°15'W"), Some((-33.5, -70.25)));
        assert_eq!(at("50,7"), Some((50.0, 7.0)));
    }

    #[test]
    fn leaves_other_text_to_the_service() {
        for text in [
            "Bonn",
            "Main St 5",
            "10115 5",
            "10115",
            "W 42",
            "1-3",
            "50 12 30",
            "N E",
            "5 N 7 S",
            "",
            "50°75' 7°",
        ] {
            assert_eq!(coordinates(text).unwrap(), None, "{text}");
        }
        assert!(coordinates("7.5, 200.1").is_err());
        assert!(coordinates("95.5 N 7 E").is_err());
    }

    #[test]
    fn asks_the_service_once_and_sends_only_the_text() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let service = format!("http://{}/geo/", server.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let lines: Vec<String> = BufReader::new(stream.try_clone().unwrap())
                .lines()
                .map(Result::unwrap)
                .take_while(|l| !l.is_empty())
                .collect();
            let body = r#"[{"lat":"48.1","lon":"11.5","name":"München","display_name":"München, Bayern, Deutschland",
                "boundingbox":["48.0","48.2","11.3","11.7"],"namedetails":{"name:en":"Munich"}},
                {"lat":"1","lon":"2","name":"","display_name":"5, Weg, Ort"}]"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            lines
        });
        let finder = Finder::default();
        let found = finder.find(" München & Co ", &service, "en-GB").unwrap();
        assert_eq!(
            (found[0].name.as_str(), found[0].at),
            ("Munich", (48.1, 11.5))
        );
        assert_eq!(found[0].area, Some([48.0, 48.2, 11.3, 11.7]));
        assert_eq!(found[1].name, "5, Weg");
        // The server is gone by now.
        let lines = asked.join().unwrap();
        assert_eq!(
            finder.find("München & Co", &service, "de").unwrap()[0].name,
            "München"
        );

        assert_eq!(
            lines[0],
            "GET /geo/search?q=M%C3%BCnchen+%26+Co&format=jsonv2&limit=8&namedetails=1 HTTP/1.1"
        );
        let mut headers: Vec<String> = lines[1..].iter().map(|l| l.to_lowercase()).collect();
        headers.retain(|h| !h.starts_with("host:") && !h.starts_with("accept"));
        assert_eq!(
            headers,
            [concat!(
                "user-agent: geosetter-rs/",
                env!("CARGO_PKG_VERSION")
            )]
        );
        assert!(!lines
            .iter()
            .any(|l| l.to_lowercase().starts_with("accept-language")));
    }

    #[test]
    fn needs_an_encrypted_connection() {
        assert!(address("http://example.org", "a").is_err());
        assert!(address("example.org", "a").is_err());
        assert!(address("https://example.org", "a").is_ok());
    }
}
