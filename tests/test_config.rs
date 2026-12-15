mod common;
use common::*;

pub fn example_serial() -> lxp::inverter::Serial {
    lxp::inverter::Serial::from_str("TESTSERIAL").unwrap()
}

#[test]
fn config_returns_err_on_nonexistent_file() {
    let config = Config::new("nonexistent".to_owned());

    assert!(config.is_err());
}

#[test]
fn config_returns_ok() {
    let config = Config::new("config.yaml.example".to_owned());

    assert!(config.is_ok());
}

#[test]
fn inverter_defaults() {
    let input =
        json!({ "host": "host", "port": 8000, "serial": "TESTSERIAL", "datalog": "TESTDATALO" });
    let inverter: config::Inverter = serde_json::from_value(input).unwrap();
    assert!(inverter.enabled());
    assert_eq!(inverter.heartbeats(), false);
    assert_eq!(inverter.publish_holdings_on_connect(), false);
}

#[test]
fn inverter_heartbeats() {
    let input = json!({ "host": "host", "port": 8000, "serial": "TESTSERIAL", "datalog": "TESTDATALO", "heartbeats": false });
    let inverter: config::Inverter = serde_json::from_value(input).unwrap();
    assert_eq!(inverter.heartbeats(), false);
    let input = json!({ "host": "host", "port": 8000, "serial": "TESTSERIAL", "datalog": "TESTDATALO", "heartbeats": true });
    let inverter: config::Inverter = serde_json::from_value(input).unwrap();
    assert_eq!(inverter.heartbeats(), true);
}

#[test]
fn inverter_publish_holdings_on_connect() {
    let input = json!({ "host": "host", "port": 8000, "serial": "TESTSERIAL", "datalog": "TESTDATALO", "publish_holdings_on_connect": false });
    let inverter: config::Inverter = serde_json::from_value(input).unwrap();
    assert_eq!(inverter.publish_holdings_on_connect(), false);
    let input = json!({ "host": "host", "port": 8000, "serial": "TESTSERIAL", "datalog": "TESTDATALO", "publish_holdings_on_connect": true });
    let inverter: config::Inverter = serde_json::from_value(input).unwrap();
    assert_eq!(inverter.publish_holdings_on_connect(), true);
}

#[test]
fn database_defaults() {
    let input = json!({ "url": "url" });
    let database: config::Database = serde_json::from_value(input).unwrap();
    assert!(database.enabled());
}

#[test]
fn mqtt_defaults() {
    let input = json!({ "host": "host" });
    let mqtt: config::Mqtt = serde_json::from_value(input).unwrap();
    assert!(mqtt.enabled());
    assert_eq!(mqtt.port(), 1883);
    assert_eq!(mqtt.namespace(), "lxp");
}

#[test]
fn mqtt_client_id() {
    // different for each lxp-bridge, so that two on one broker don't disconnect each other
    let mqtt: config::Mqtt = serde_json::from_value(json!({ "host": "host" })).unwrap();
    assert!(mqtt.client_id().starts_with("lxp-bridge-"));
    let other: config::Mqtt = serde_json::from_value(json!({ "host": "host" })).unwrap();
    assert_ne!(mqtt.client_id(), other.client_id());

    let mqtt: config::Mqtt =
        serde_json::from_value(json!({ "host": "host", "client_id": "mine" })).unwrap();
    assert_eq!(mqtt.client_id(), "mine");
}

#[test]
fn homeassistant_defaults() {
    let input = json!({});
    let ha: config::HomeAssistant = serde_json::from_value(input).unwrap();
    assert!(ha.enabled());
    assert_eq!(ha.prefix(), "homeassistant");
}

#[test]
fn enabled_inverters() {
    let config = Factory::example_config_wrapped();

    config.set_inverters(vec![
        config::Inverter {
            enabled: false,
            datalog: example_serial(),
            host: "localhost".to_owned(),
            port: 8000,
            serial: example_serial(),
            heartbeats: None,
            publish_holdings_on_connect: None,
            read_timeout: None,
            reconnect_delay_seconds: None,
            request_interval_ms: None,
            hold_cache_seconds: None,
        },
        config::Inverter {
            enabled: true,
            datalog: example_serial(),
            host: "localhost".to_owned(),
            port: 8000,
            serial: example_serial(),
            heartbeats: None,
            publish_holdings_on_connect: None,
            read_timeout: None,
            reconnect_delay_seconds: None,
            request_interval_ms: None,
            hold_cache_seconds: None,
        },
    ]);

    assert_eq!(config.enabled_inverters().len(), 1);
}

#[test]
fn inverters_for_message() {
    let config = Factory::example_config_wrapped();

    config.set_inverters(vec![
        config::Inverter {
            enabled: true,
            datalog: example_serial(),
            host: "localhost".to_owned(),
            port: 8000,
            serial: example_serial(),
            heartbeats: None,
            publish_holdings_on_connect: None,
            read_timeout: None,
            reconnect_delay_seconds: None,
            request_interval_ms: None,
            hold_cache_seconds: None,
        },
        config::Inverter {
            enabled: false,
            datalog: example_serial(),
            host: "localhost".to_owned(),
            port: 8000,
            serial: example_serial(),
            heartbeats: None,
            publish_holdings_on_connect: None,
            read_timeout: None,
            reconnect_delay_seconds: None,
            request_interval_ms: None,
            hold_cache_seconds: None,
        },
    ]);

    let message = mqtt::Message {
        topic: "cmd/all/foo".to_string(),
        retain: false,
        payload: "foo".to_string(),
    };

    let r = config.inverters_for_message(&message).unwrap();
    assert_eq!(r.len(), 1);

    let message = mqtt::Message {
        topic: "cmd/MISMATCHED/foo".to_string(),
        retain: false,
        payload: "foo".to_string(),
    };

    let r = config.inverters_for_message(&message).unwrap();
    assert_eq!(r.len(), 0);

    let message = mqtt::Message {
        topic: "cmd/TESTSERIAL/foo".to_string(),
        retain: false,
        payload: "foo".to_string(),
    };

    let r = config.inverters_for_message(&message).unwrap();
    assert_eq!(r.len(), 1);
}

#[test]
fn enabled_databases() {
    let config = Factory::example_config_wrapped();

    config.set_databases(vec![
        config::Database {
            enabled: false,
            url: "sqlite://test.db".to_owned(),
        },
        config::Database {
            enabled: true,
            url: "sqlite://test.db".to_owned(),
        },
    ]);

    assert_eq!(config.enabled_databases().len(), 1);
}

#[test]
fn inverter_request_defaults() {
    let inverter = Factory::inverter();
    assert_eq!(
        inverter.request_interval(),
        std::time::Duration::from_millis(250)
    );
    assert_eq!(inverter.hold_cache(), std::time::Duration::from_secs(5));
}

#[test]
fn inverters_to_connect() {
    let at = |enabled, host: &str, port| config::Inverter {
        enabled,
        host: host.to_owned(),
        port,
        ..Factory::inverter()
    };

    let config = Factory::example_config_wrapped();
    config.set_inverters(vec![
        at(false, "a", 8000),
        at(true, "a", 8000),
        at(true, "a", 8000), // duplicate
        at(true, "a", 8001),
        at(true, "b", 8000),
    ]);

    let r: Vec<_> = config
        .inverters_to_connect()
        .iter()
        .map(|i| (i.host().to_owned(), i.port()))
        .collect();

    assert_eq!(
        r,
        vec![
            ("a".to_owned(), 8000),
            ("a".to_owned(), 8001),
            ("b".to_owned(), 8000)
        ]
    );

    // each is found by port as well as host, and disabled ones are never used
    assert_eq!(config.enabled_inverter_at("a", 8001).unwrap().port(), 8001);
    assert!(config.enabled_inverter_at("a", 8000).unwrap().enabled());
    assert!(config.enabled_inverter_at("b", 8001).is_none());
}
