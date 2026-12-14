// things that used to make the whole process exit
mod common;
use common::*;

use std::time::Duration;

#[tokio::test]
async fn slow_receiver_carries_on() {
    let channels = Channels::new();
    let mut receiver = channels.from_mqtt.subscribe();
    for _ in 0..5000 {
        channels
            .from_mqtt
            .send(mqtt::ChannelData::Shutdown)
            .unwrap();
    }
    Channels::recv(&mut receiver, "test").await.unwrap();

    drop(channels);
    while Channels::recv(&mut receiver, "test").await.is_ok() {}
}

#[test]
fn non_utf8_mqtt_message_is_ignored() {
    let channels = Channels::new();
    let mqtt = Mqtt::new(Factory::example_config_wrapped(), channels.clone());
    let mut from_mqtt = channels.from_mqtt.subscribe();

    let publish = |payload: &[u8]| {
        rumqttc::Publish::new("lxp/cmd/all/read/hold/1", rumqttc::QoS::AtMostOnce, payload)
    };

    mqtt.handle_message(publish(&[0xff, 0xfe])).unwrap();
    assert_eq!(from_mqtt.try_recv(), Err(TryRecvError::Empty));

    mqtt.handle_message(publish(b"1")).unwrap();
    assert!(from_mqtt.try_recv().is_ok());
}

#[tokio::test(start_paused = true)]
async fn scheduler_survives_failed_timesync() {
    common_setup();

    let channels = Channels::new();
    let mut to_inverter = channels.to_inverter.subscribe();

    // scheduler is only settable through yaml
    let file = std::env::temp_dir().join(format!("lxp-bridge-test-{}.yaml", std::process::id()));
    let yaml = std::fs::read_to_string("config.yaml.example")
        .unwrap()
        .replace(
            "enabled: false\n  timesync_cron: \"0 0 * * *\"",
            "enabled: true\n  timesync_cron: \"* * * * *\"",
        );
    std::fs::write(&file, yaml).unwrap();
    let config = ConfigWrapper::new(file.to_str().unwrap().to_owned()).unwrap();
    std::fs::remove_file(&file).unwrap();

    let scheduler = Scheduler::new(config, channels.clone());

    tokio::select! {
        biased; // poll in order, so things are subscribed before they are needed
        r = scheduler.start() => panic!("scheduler exited: {:?}", r),
        _ = tokio::time::sleep(Duration::from_secs(300)) => {}
    }

    // never replied, but it kept trying
    assert!(to_inverter.try_recv().is_ok());
    assert!(to_inverter.try_recv().is_ok());
}

#[tokio::test]
async fn database_retries_until_available() {
    common_setup();

    let config = config::Database {
        enabled: true,
        url: "sqlite:///nonexistent/lxp.db".to_owned(),
    };
    let database = Database::new(config, Channels::new());
    let result = tokio::time::timeout(Duration::from_secs(1), database.start()).await;
    assert!(result.is_err(), "gave up: {:?}", result);

    // no point in retrying this though
    let config = config::Database {
        enabled: true,
        url: "nonsense://x".to_owned(),
    };
    assert!(Database::new(config, Channels::new())
        .start()
        .await
        .is_err());
}
