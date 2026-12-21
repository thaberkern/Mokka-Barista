use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

const MAX_DISTANCE_KM: f64 = 35.0;

struct CityEntry {
    lat: f64,
    lon: f64,
    label: &'static str,
}

const BUILTIN_CITIES: &[CityEntry] = &[
    CityEntry { lat: 52.5200, lon: 13.4050, label: "Berlin Deutschland Germany" },
    CityEntry { lat: 48.1351, lon: 11.5820, label: "München Munich Deutschland Germany" },
    CityEntry { lat: 53.5511, lon: 9.9937, label: "Hamburg Deutschland Germany" },
    CityEntry { lat: 50.9375, lon: 6.9603, label: "Köln Cologne Deutschland Germany" },
    CityEntry { lat: 50.1109, lon: 8.6821, label: "Frankfurt Deutschland Germany" },
    CityEntry { lat: 48.7758, lon: 9.1829, label: "Stuttgart Deutschland Germany" },
    CityEntry { lat: 51.2277, lon: 6.7735, label: "Düsseldorf Deutschland Germany" },
    CityEntry { lat: 51.3397, lon: 12.3731, label: "Leipzig Deutschland Germany" },
    CityEntry { lat: 51.0504, lon: 13.7373, label: "Dresden Deutschland Germany" },
    CityEntry { lat: 49.4521, lon: 11.0767, label: "Nürnberg Nuremberg Deutschland Germany" },
    CityEntry { lat: 48.2082, lon: 16.3738, label: "Wien Vienna Österreich Austria" },
    CityEntry { lat: 47.0707, lon: 15.4395, label: "Graz Österreich Austria" },
    CityEntry { lat: 47.8095, lon: 13.0550, label: "Salzburg Österreich Austria" },
    CityEntry { lat: 47.2692, lon: 11.4041, label: "Innsbruck Österreich Austria" },
    CityEntry { lat: 47.3769, lon: 8.5417, label: "Zürich Zurich Schweiz Switzerland" },
    CityEntry { lat: 46.2044, lon: 6.1432, label: "Genf Geneva Schweiz Switzerland" },
    CityEntry { lat: 47.5596, lon: 7.5886, label: "Basel Schweiz Switzerland" },
    CityEntry { lat: 46.9480, lon: 7.4474, label: "Bern Schweiz Switzerland" },
    CityEntry { lat: 48.8566, lon: 2.3522, label: "Paris Frankreich France" },
    CityEntry { lat: 51.5074, lon: -0.1278, label: "London Vereinigtes Königreich UK" },
    CityEntry { lat: 40.4168, lon: -3.7038, label: "Madrid Spanien Spain" },
    CityEntry { lat: 41.3874, lon: 2.1686, label: "Barcelona Spanien Spain" },
    CityEntry { lat: 39.4699, lon: -0.3763, label: "Valencia Spanien Spain" },
    CityEntry { lat: 37.3891, lon: -5.9845, label: "Sevilla Spanien Spain" },
    CityEntry { lat: 41.9028, lon: 12.4964, label: "Rom Rome Italien Italy" },
    CityEntry { lat: 45.4642, lon: 9.1900, label: "Mailand Milan Italien Italy" },
    CityEntry { lat: 52.3676, lon: 4.9041, label: "Amsterdam Niederlande Netherlands" },
    CityEntry { lat: 50.8503, lon: 4.3517, label: "Brüssel Brussels Belgien Belgium" },
    CityEntry { lat: 50.0755, lon: 14.4378, label: "Prag Prague Tschechien Czechia" },
    CityEntry { lat: 52.2297, lon: 21.0122, label: "Warschau Warsaw Polen Poland" },
    CityEntry { lat: 38.7223, lon: -9.1393, label: "Lissabon Lisbon Portugal" },
    CityEntry { lat: 40.7128, lon: -74.0060, label: "New York USA" },
    CityEntry { lat: 37.7749, lon: -122.4194, label: "San Francisco USA" },
    CityEntry { lat: 35.6762, lon: 139.6503, label: "Tokio Tokyo Japan" },
];

/// Offline reverse geocoding: checks an optional GeoNames `cities15000.txt` file first,
/// then falls back to the built-in major-cities index.
pub fn reverse_geocode(lat: f64, lon: f64, geonames_path: Option<&Path>) -> Option<String> {
    if lat == 0.0 && lon == 0.0 {
        return None;
    }
    if let Some(path) = geonames_path {
        if let Some(found) = lookup_geonames(lat, lon, path) {
            return Some(found);
        }
    }
    let mut best: Option<(f64, &str)> = None;
    for c in BUILTIN_CITIES {
        let d = haversine_km(lat, lon, c.lat, c.lon);
        if d <= MAX_DISTANCE_KM && best.map(|(bd, _)| d < bd).unwrap_or(true) {
            best = Some((d, c.label));
        }
    }
    best.map(|(_, l)| l.to_string())
}

fn lookup_geonames(lat: f64, lon: f64, path: &Path) -> Option<String> {
    let f = File::open(path).ok()?;
    let reader = BufReader::new(f);
    let mut best: Option<(f64, String)> = None;
    for line in reader.lines().map_while(Result::ok) {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 9 {
            continue;
        }
        let Ok(clat) = cols[4].parse::<f64>() else { continue };
        let Ok(clon) = cols[5].parse::<f64>() else { continue };
        if (clat - lat).abs() > 0.5 || (clon - lon).abs() > 0.8 {
            continue;
        }
        let d = haversine_km(lat, lon, clat, clon);
        if d <= MAX_DISTANCE_KM && best.as_ref().map(|(bd, _)| d < *bd).unwrap_or(true) {
            let name = cols[1];
            let cc = cols[8];
            best = Some((d, format!("{name} {cc}")));
        }
    }
    best.map(|(_, s)| s)
}

fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = 6371.0_f64;
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let a = (dlat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlon / 2.0).sin().powi(2);
    2.0 * r * a.sqrt().asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_builtin_city_and_ignores_ocean() {
        let munich = reverse_geocode(48.137, 11.575, None).unwrap();
        assert!(munich.contains("München"));
        assert!(munich.contains("Munich"));
        assert_eq!(reverse_geocode(0.0, 0.0, None), None);
        assert_eq!(reverse_geocode(-30.0, -140.0, None), None);
    }
}
