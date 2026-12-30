//! Finds the city, region and country at a position, with place names from GeoNames that are part of the app.
//! `get-places.mjs` makes the file.

use flate2::read::GzDecoder;
use serde::Serialize;
use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

/// How far from the edge of a place a photo can be and still get its name, in kilometres.
const REACH: f64 = 30.0;
/// The largest radius that a place is taken to have. More would give the suburbs of one country
/// or state to the big city in the next.
const LARGEST: f64 = 10.0;
/// How many places to offer. The closest one of each country comes on top of these.
const OFFERED: usize = 8;
const KM_PER_DEGREE: f64 = 111.2;

/// A name in English and, if it differs, in German.
struct Name {
    en: &'static str,
    de: &'static str,
}

impl Name {
    fn new(en: &'static str, de: &'static str) -> Self {
        Self { en, de }
    }

    fn get(&self, language: &str) -> String {
        match language == "de" && !self.de.is_empty() {
            true => self.de.to_owned(),
            false => self.en.to_owned(),
        }
    }
}

struct City {
    lat: f64,
    lon: f64,
    /// Estimated from the population, in kilometres.
    radius: f64,
    /// Code of the country, a dot and the code of the region.
    region: &'static str,
    name: Name,
}

struct Country {
    /// Three letters, as IPTC asks for.
    code: &'static str,
    name: Name,
}

pub struct Places {
    countries: HashMap<&'static str, Country>,
    regions: HashMap<&'static str, Name>,
    /// Sorted by latitude.
    cities: Vec<City>,
}

/// The fields are those that `Texts` in the core uses.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Names {
    pub city: String,
    /// Not every country has regions.
    pub state: Option<String>,
    pub country: String,
    pub country_code: String,
}

impl Places {
    /// The places that are part of the app, unpacked at the first use.
    pub fn included() -> &'static Self {
        static PLACES: OnceLock<Places> = OnceLock::new();
        PLACES.get_or_init(|| {
            let packed = include_bytes!("../places.tsv.gz");
            let mut text = String::new();
            GzDecoder::new(&packed[..])
                .read_to_string(&mut text)
                .expect("the place names are damaged");
            Self::parse(text.leak())
        })
    }

    /// Reads countries, regions and cities, with an empty line between them.
    fn parse(text: &'static str) -> Self {
        let mut parts = text.split("\n\n").map(|part| {
            part.lines()
                .map(|line| line.split('\t').collect::<Vec<_>>())
        });
        let mut part = || parts.next().into_iter().flatten();
        let countries = part()
            .filter_map(|f| match f[..] {
                [id, code, en, de] => Some((
                    id,
                    Country {
                        code,
                        name: Name::new(en, de),
                    },
                )),
                _ => None,
            })
            .collect();
        let regions = part()
            .filter_map(|f| match f[..] {
                [id, en, de] => Some((id, Name::new(en, de))),
                _ => None,
            })
            .collect();
        let cities = part()
            .filter_map(|f| match f[..] {
                [lat, lon, people, region, en, de] => Some(City {
                    lat: lat.parse().ok()?,
                    lon: lon.parse().ok()?,
                    radius: radius(people.parse().ok()?),
                    region,
                    name: Name::new(en, de),
                }),
                _ => None,
            })
            .collect();
        Self {
            countries,
            regions,
            cities,
        }
    }

    /// The places whose edges are closest, the closest one first. Without borders of cities, it is a good
    /// guess, not more. So the others are there to choose from, with every country in reach.
    pub fn near(&self, (lat, lon): (f64, f64), language: &str) -> Vec<Names> {
        let span = (REACH + LARGEST) / KM_PER_DEGREE;
        let from = self.cities.partition_point(|c| c.lat < lat - span);
        let to = self.cities.partition_point(|c| c.lat <= lat + span);
        let mut close: Vec<_> = self.cities[from..to]
            .iter()
            .map(|c| (distance((lat, lon), (c.lat, c.lon)) - c.radius, c))
            .filter(|(edge, _)| *edge <= REACH)
            .collect();
        close.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut found: Vec<Names> = Vec::new();
        for (_, city) in close {
            let Some(names) = self.names(city, language) else {
                continue;
            };
            let country_known = found.iter().any(|f| f.country_code == names.country_code);
            if (found.len() < OFFERED || !country_known) && !found.contains(&names) {
                found.push(names);
            }
        }
        found
    }

    fn names(&self, city: &City, language: &str) -> Option<Names> {
        let country = self.countries.get(city.region.split('.').next()?)?;
        Some(Names {
            city: city.name.get(language),
            state: self.regions.get(city.region).map(|r| r.get(language)),
            country: country.name.get(language),
            country_code: country.code.to_owned(),
        })
    }
}

/// About 3 km for 100,000 people and 10 km for a million.
fn radius(people: f64) -> f64 {
    (0.01 * people.sqrt()).min(LARGEST)
}

/// In kilometres.
fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    let half = |x: f64, y: f64| ((y - x).to_radians() / 2.0).sin().powi(2);
    let h = half(a.0, b.0) + a.0.to_radians().cos() * b.0.to_radians().cos() * half(a.1, b.1);
    2.0 * KM_PER_DEGREE * h.sqrt().min(1.0).asin().to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(places: &Places, at: (f64, f64), language: &str) -> String {
        let first = places.near(at, language).into_iter().next();
        first.map_or_else(String::new, |n| {
            let state = n.state.unwrap_or_default();
            [n.city, state, n.country, n.country_code].join(", ")
        })
    }

    #[test]
    fn picks_the_place_with_the_closest_edge() {
        let places = Places::parse(
            "DE\tDEU\tGermany\tDeutschland\nFJ\tFJI\tFiji\t\n\nDE.07\tNRW\t\n\n\
            -17\t179.95\t900\tFJ.00\tDateline\t\n\
            50.9\t7\t1000000\tDE.07\tCologne\tKöln\n50.9\t7.12\t400\tDE.07\tVillage\t\n\
            50.9\t7.5\t400\tDE.07\tFar\t",
        );
        let at = |at| found(&places, at, "en");
        assert_eq!(at((50.9, 7.0)), "Cologne, NRW, Germany, DEU");
        // The village is closer to this point, but lies within the city.
        assert_eq!(at((50.9, 7.1)), "Cologne, NRW, Germany, DEU");
        assert_eq!(at((50.9, 7.45)), "Far, NRW, Germany, DEU");
        assert_eq!(
            found(&places, (50.9, 7.0), "de"),
            "Köln, NRW, Deutschland, DEU"
        );
        // A place without a region, on the other side of 180 degrees.
        assert_eq!(at((-17.0, -179.95)), "Dateline, , Fiji, FJI");
        assert_eq!(at((0.0, 0.0)), "");
    }

    #[test]
    fn offers_the_places_around() {
        let cities = |at| {
            let near = Places::included().near(at, "en");
            near.into_iter().map(|n| n.city).collect::<Vec<_>>()
        };
        // Kreuzlingen in Switzerland, right at the border to Konstanz in Germany.
        let border = cities((47.65, 9.175));
        assert_eq!(border[0], "Konstanz");
        assert!(border.contains(&"Kreuzlingen".to_owned()), "{border:?}");
        // Basel has many suburbs, but the other countries are there too.
        let near = Places::included().near((47.5596, 7.5886), "en");
        for code in ["CHE", "DEU", "FRA"] {
            assert!(near.iter().any(|n| n.country_code == code), "{near:?}");
        }
        assert!(cities((0.0, -30.0)).is_empty());
    }

    #[test]
    fn knows_the_world() {
        let places = Places::included();
        assert!(places.cities.len() > 100_000);
        assert!(places.cities.is_sorted_by(|a, b| a.lat <= b.lat));
        let countries = |c: &City| c.region.split('.').next().unwrap();
        assert!(places
            .cities
            .iter()
            .all(|c| places.countries.contains_key(countries(c))));
        for (at, en, de) in [
            (
                (48.137, 11.575),
                "Munich, Bavaria, Germany, DEU",
                "München, Bayern, Deutschland, DEU",
            ),
            (
                (50.9413, 6.9583),
                "Cologne, North Rhine-Westphalia, Germany, DEU",
                "Köln, Nordrhein-Westfalen, Deutschland, DEU",
            ),
            (
                (48.2085, 16.3731),
                "Vienna, Vienna, Austria, AUT",
                "Wien, Wien, Österreich, AUT",
            ),
            (
                (40.728, -74.078),
                "Jersey City, New Jersey, United States, USA",
                "Jersey City, New Jersey, Vereinigte Staaten, USA",
            ),
        ] {
            assert_eq!(found(places, at, "en"), en);
            assert_eq!(found(places, at, "de"), de);
        }
        assert_eq!(found(places, (0.0, -30.0), "en"), ""); // in the Atlantic
    }
}
