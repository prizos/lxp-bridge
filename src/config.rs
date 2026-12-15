use crate::prelude::*;

use serde::Deserialize;
use serde_with::serde_as; //, OneOrMany;

#[serde_as]
#[derive(Clone, Debug, Deserialize)]
pub struct Config {
    pub inverters: Vec<Inverter>,
    //#[serde_as(deserialize_as = "OneOrMany<_>")]
    pub mqtt: Mqtt,
    //#[serde_as(deserialize_as = "OneOrMany<_>")]
    pub influx: Influx,
    #[serde(default = "Vec::new")]
    pub databases: Vec<Database>,

    pub scheduler: Option<Scheduler>,

    #[serde(default = "Config::default_loglevel")]
    pub loglevel: String,
}

// Inverter {{{
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Inverter {
    #[serde(default = "Config::default_enabled")]
    pub enabled: bool,

    pub host: String,
    pub port: u16,
    #[serde(deserialize_with = "de_serial")]
    pub serial: Serial,
    #[serde(deserialize_with = "de_serial")]
    pub datalog: Serial,

    pub heartbeats: Option<bool>,
    pub publish_holdings_on_connect: Option<bool>,
    pub read_timeout: Option<u64>,
    pub reconnect_delay_seconds: Option<u64>,
    pub request_interval_ms: Option<u64>,
    pub hold_cache_seconds: Option<u64>,
}
impl Inverter {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn serial(&self) -> Serial {
        self.serial
    }

    pub fn datalog(&self) -> Serial {
        self.datalog
    }

    pub fn heartbeats(&self) -> bool {
        self.heartbeats == Some(true)
    }

    pub fn publish_holdings_on_connect(&self) -> bool {
        self.publish_holdings_on_connect == Some(true)
    }

    pub fn read_timeout(&self) -> u64 {
        self.read_timeout.unwrap_or(900) // 15 minutes
    }

    // how long to wait before our only attempt at reconnecting
    pub fn reconnect_delay(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.reconnect_delay_seconds.unwrap_or(60))
    }

    // minimum gap between a request finishing and the next one being sent
    pub fn request_interval(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.request_interval_ms.unwrap_or(250))
    }

    // how long a holding register we've read can be reused for. 0 always asks the inverter.
    pub fn hold_cache(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.hold_cache_seconds.unwrap_or(5))
    }
} // }}}

// HomeAssistant {{{
#[serde_as]
#[derive(Clone, Debug, Deserialize)]
pub struct HomeAssistant {
    #[serde(default = "Config::default_enabled")]
    pub enabled: bool,

    #[serde(default = "Config::default_mqtt_homeassistant_prefix")]
    pub prefix: String,
}

impl HomeAssistant {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn prefix(&self) -> &str {
        &self.prefix
    }
} // }}}

// Mqtt {{{
#[derive(Clone, Debug, Deserialize)]
pub struct Mqtt {
    #[serde(default = "Config::default_enabled")]
    pub enabled: bool,

    pub host: String,
    #[serde(default = "Config::default_mqtt_port")]
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,

    #[serde(default = "Config::default_mqtt_namespace")]
    pub namespace: String,

    #[serde(default = "Config::default_mqtt_homeassistant")]
    pub homeassistant: HomeAssistant,

    pub publish_individual_input: Option<bool>,

    // must be different for everything connected to the broker, or they disconnect each other
    pub client_id: Option<String>,
}
impl Mqtt {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn username(&self) -> &Option<String> {
        &self.username
    }

    pub fn password(&self) -> &Option<String> {
        &self.password
    }

    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    pub fn homeassistant(&self) -> &HomeAssistant {
        &self.homeassistant
    }

    pub fn publish_individual_input(&self) -> bool {
        self.publish_individual_input == Some(true)
    }

    // A random one unless configured, so two lxp-bridges on one broker don't keep kicking each
    // other off. Clean sessions mean nothing is lost by it changing.
    pub fn client_id(&self) -> String {
        match &self.client_id {
            Some(id) if !id.trim().is_empty() => id.clone(),
            _ => {
                use std::hash::{BuildHasher, Hasher};
                let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
                hasher.write_u32(std::process::id());
                format!("lxp-bridge-{:08x}", hasher.finish() as u32)
            }
        }
    }
} // }}}

// Influx {{{
#[derive(Clone, Debug, Deserialize)]
pub struct Influx {
    #[serde(default = "Config::default_enabled")]
    pub enabled: bool,

    pub url: String,
    pub username: Option<String>,
    pub password: Option<String>,

    pub database: String,
}
impl Influx {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn username(&self) -> &Option<String> {
        &self.username
    }

    pub fn password(&self) -> &Option<String> {
        &self.password
    }

    pub fn database(&self) -> &str {
        &self.database
    }
} // }}}

// Database {{{
#[derive(Clone, Debug, Deserialize)]
pub struct Database {
    #[serde(default = "Config::default_enabled")]
    pub enabled: bool,

    pub url: String,
}
impl Database {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn url(&self) -> &str {
        &self.url
    }
} // }}}

// Scheduler {{{
#[derive(Clone, Debug, Deserialize)]
pub struct Scheduler {
    #[serde(default = "Config::default_enabled")]
    pub enabled: bool,

    pub timesync_cron: Option<String>,
}
impl Scheduler {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn timesync_cron(&self) -> &Option<String> {
        &self.timesync_cron
    }
} // }}}

#[derive(Debug)]
pub struct ConfigWrapper {
    config: Rc<RefCell<Config>>,
}

impl Clone for ConfigWrapper {
    fn clone(&self) -> Self {
        Self {
            config: Rc::clone(&self.config),
        }
    }
}

impl ConfigWrapper {
    pub fn new(file: String) -> Result<Self> {
        let config = Rc::new(RefCell::new(Config::new(file)?));

        Ok(Self { config })
    }

    pub fn inverters(&self) -> Ref<Vec<Inverter>> {
        Ref::map(self.config.borrow(), |b| &b.inverters)
    }

    pub fn set_inverters(&self, new: Vec<Inverter>) {
        let mut c = self.config.borrow_mut();
        c.inverters = new;
    }

    pub fn enabled_inverters(&self) -> Vec<Inverter> {
        self.inverters()
            .iter()
            .filter(|inverter| inverter.enabled)
            .cloned()
            .collect()
    }

    pub fn enabled_inverter_at(&self, host: &str, port: u16) -> Option<Inverter> {
        self.enabled_inverters()
            .into_iter()
            .find(|inverter| inverter.host == host && inverter.port == port)
    }

    // The enabled inverters we should connect to; like enabled_inverters() but with only the first
    // for each host and port, so that we never open more than one connection to a datalogger.
    pub fn inverters_to_connect(&self) -> Vec<Inverter> {
        let mut r: Vec<Inverter> = Vec::new();

        for inverter in self.enabled_inverters() {
            if r.iter()
                .any(|i| i.host == inverter.host && i.port == inverter.port)
            {
                warn!(
                    "inverter {} (datalog {}) is also at {}:{}, sharing the connection",
                    inverter.serial, inverter.datalog, inverter.host, inverter.port
                );
            } else {
                r.push(inverter);
            }
        }

        r
    }

    pub fn enabled_inverter_with_datalog(&self, datalog: Serial) -> Option<Inverter> {
        self.enabled_inverters()
            .iter()
            .find(|inverter| inverter.datalog == datalog)
            .cloned()
    }

    pub fn inverters_for_message(&self, message: &mqtt::Message) -> Result<Vec<Inverter>> {
        use mqtt::TargetInverter::*;

        let (target_inverter, _) = message.split_cmd_topic()?;
        let inverters = self.enabled_inverters();

        let r = match target_inverter {
            All => inverters,
            Serial(datalog) => inverters
                .iter()
                .filter(|i| i.datalog == datalog)
                .cloned()
                .collect(),
        };

        Ok(r)
    }

    pub fn mqtt(&self) -> Ref<Mqtt> {
        Ref::map(self.config.borrow(), |b| &b.mqtt)
    }

    pub fn influx(&self) -> Ref<Influx> {
        Ref::map(self.config.borrow(), |b| &b.influx)
    }

    pub fn influx_mut(&self) -> RefMut<Influx> {
        RefMut::map(self.config.borrow_mut(), |b: &mut Config| &mut b.influx)
    }

    pub fn databases(&self) -> Ref<Vec<Database>> {
        Ref::map(self.config.borrow(), |b| &b.databases)
    }

    pub fn set_databases(&self, new: Vec<Database>) {
        let mut c = self.config.borrow_mut();
        c.databases = new;
    }

    pub fn databases_mut(&self) -> RefMut<Vec<Database>> {
        RefMut::map(self.config.borrow_mut(), |b: &mut Config| &mut b.databases)
    }

    pub fn have_enabled_database(&self) -> bool {
        self.databases().iter().any(|database| database.enabled)
    }

    pub fn enabled_databases(&self) -> Vec<Database> {
        self.databases()
            .iter()
            .filter(|database| database.enabled)
            .cloned()
            .collect()
    }

    pub fn scheduler(&self) -> Ref<Option<Scheduler>> {
        Ref::map(self.config.borrow(), |b| &b.scheduler)
    }

    pub fn loglevel(&self) -> String {
        self.config.borrow().loglevel.to_owned()
    }
}

impl Config {
    pub fn new(file: String) -> Result<Self> {
        let content = std::fs::read_to_string(&file)
            .map_err(|err| anyhow!("error reading {}: {}", file, err))?;

        Ok(serde_yaml::from_str(&content)?)
    }

    fn default_mqtt_port() -> u16 {
        1883
    }
    fn default_mqtt_namespace() -> String {
        "lxp".to_string()
    }

    fn default_mqtt_homeassistant() -> HomeAssistant {
        HomeAssistant {
            enabled: Self::default_enabled(),
            prefix: Self::default_mqtt_homeassistant_prefix(),
        }
    }

    fn default_mqtt_homeassistant_prefix() -> String {
        "homeassistant".to_string()
    }

    fn default_enabled() -> bool {
        true
    }

    fn default_loglevel() -> String {
        "debug".to_string()
    }
}

fn de_serial<'de, D>(deserializer: D) -> Result<Serial, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = String::deserialize(deserializer)?;
    raw.parse().map_err(serde::de::Error::custom)
}
