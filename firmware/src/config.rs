pub use crate::constants::{MQTT_BROKER_HOST, MQTT_PORT};

pub const WIFI_SSID: &str = env!("WIFI_SSID");
pub const WIFI_PASSWORD: &str = env!("WIFI_PASSWORD");
pub const OTA_PASSWORD: &str = env!("MQTT_PASSWORD");
pub const OTA_PORT: u16 = 3232;

#[cfg(not(feature = "sim"))]
pub const MQTT_CLIENT_ID: &str = "energydisplay";
#[cfg(feature = "sim")]
pub const MQTT_CLIENT_ID: &str = "energydisplay-simulator";
pub const MQTT_USERNAME: &str = "iot";
pub const MQTT_PASSWORD: &str = env!("MQTT_PASSWORD");
pub const MQTT_KEEP_ALIVE_SECONDS: u16 = 180;
