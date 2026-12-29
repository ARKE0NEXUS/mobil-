//! Logic shared by the Mobile OS apps and the settings service.
//! No UI toolkit and no D-Bus here, so everything is testable on any host.

pub mod alerts;
pub mod attempts;
pub mod blocked;
pub mod contacts;
pub mod desktop;
pub mod device;
pub mod emergency;
pub mod files;
pub mod history;
pub mod phone;
pub mod pin;
pub mod replies;
pub mod report;
pub mod sims;
pub mod sms;
pub mod sms_backup;
pub mod telephony;

/// Well-known bus name, object path and interface of the settings service.
pub const SERVICE_NAME: &str = "io.github.arke0nexus.mobil.Settings";
pub const SERVICE_PATH: &str = "/io/github/arke0nexus/mobil/Settings";
