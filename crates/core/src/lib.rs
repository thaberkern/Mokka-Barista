//! Shared domain models, events, and OpenCloud-compatible protocol types for Mokka Barista.

pub mod dav_path;
pub mod events;
pub mod health;
pub mod model;
pub mod notes;
pub mod protocol;
pub mod tasks;
pub mod wopi;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceInfo {
    pub name: &'static str,
    pub version: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_info_stores_fields() {
        let info = ServiceInfo {
            name: "mokkabarista-boiler",
            version: "0.2.0",
        };
        assert_eq!(info.name, "mokkabarista-boiler");
        assert_eq!(info.version, "0.2.0");
    }
}
