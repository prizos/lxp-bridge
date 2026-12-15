mod common;
use common::*;

#[tokio::test]
async fn publishes_read_hold_mqtt() {
    common_setup();

    // setup config with only mqtt enabled
    let config = Factory::example_config_wrapped();
    config.influx_mut().enabled = false;
    config.databases_mut()[0].enabled = false;

    let inverter = &config.inverters()[0].clone();

    let channels = Channels::new();

    let coordinator = Coordinator::new(config, channels.clone());

    let tf = async {
        let mut to_influx = channels.to_influx.subscribe();
        let mut to_mqtt = channels.to_mqtt.subscribe();
        let mut to_db = channels.to_database.subscribe();

        // simulate ReadHold in from inverter
        let packet = Packet::TranslatedData(lxp::packet::TranslatedData {
            datalog: inverter.datalog(),
            device_function: lxp::packet::DeviceFunction::ReadHold,
            inverter: inverter.serial(),
            register: 12,
            values: vec![22, 6],
        });
        channels
            .from_inverter
            .send(lxp::inverter::ChannelData::Packet(packet.clone()))?;

        // verify MQTT output
        assert_eq!(
            to_mqtt.recv().await?,
            mqtt::ChannelData::Message(mqtt::Message {
                topic: format!("{}/hold/12", inverter.datalog()),
                retain: true,
                payload: "1558".to_owned()
            })
        );
        // verify nothing sent to influx or database
        assert_eq!(to_influx.try_recv(), Err(TryRecvError::Empty));
        assert_eq!(to_db.try_recv(), Err(TryRecvError::Empty));

        coordinator.stop();

        Ok::<(), anyhow::Error>(())
    };

    futures::try_join!(coordinator.start(), tf).unwrap();
}

#[tokio::test]
#[cfg_attr(not(feature = "mocks"), ignore)]
async fn handles_read_input_all() {
    common_setup();

    let config = Factory::example_config_wrapped();
    config.influx_mut().enabled = true;
    config.databases_mut()[0].enabled = true;
    let inverter = config.inverters()[0].clone();

    let channels = Channels::new();

    let coordinator = Coordinator::new(config, channels.clone());

    let tf = async {
        let mut to_influx = channels.to_influx.subscribe();
        let mut to_mqtt = channels.to_mqtt.subscribe();
        let mut to_database = channels.to_database.subscribe();

        // simulate ReadHold in from inverter
        let packet = Packet::TranslatedData(lxp::packet::TranslatedData {
            datalog: inverter.datalog(),
            device_function: lxp::packet::DeviceFunction::ReadInput,
            inverter: inverter.serial(),
            register: 0,
            values: vec![1; 254],
        });
        channels
            .from_inverter
            .send(lxp::inverter::ChannelData::Packet(packet.clone()))?;

        // the parsed status, warning and fault, which are always published
        for _ in 0..3 {
            if let mqtt::ChannelData::Message(m) = to_mqtt.recv().await? {
                assert!(m.topic.ends_with("/parsed"), "{:?}", m);
            }
        }

        // verify MQTT output. numbers look odd but they're just cos of all the 1's in the input
        assert_eq!(
            to_mqtt.recv().await?,
            mqtt::ChannelData::Message(mqtt::Message {
                topic: format!("{}/inputs/all", inverter.datalog()),
                retain: false,
                payload: "{\"status\":257,\"v_pv_1\":25.7,\"v_pv_2\":25.7,\"v_pv_3\":25.7,\"v_bat\":25.7,\"soc\":1,\"soh\":1,\"internal_fault\":257,\"p_pv\":771,\"p_pv_1\":257,\"p_pv_2\":257,\"p_pv_3\":257,\"p_battery\":0,\"p_charge\":257,\"p_discharge\":257,\"v_ac_r\":25.7,\"v_ac_s\":25.7,\"v_ac_t\":25.7,\"f_ac\":2.57,\"p_inv\":257,\"p_rec\":257,\"pf\":0.257,\"v_eps_r\":25.7,\"v_eps_s\":25.7,\"v_eps_t\":25.7,\"f_eps\":2.57,\"p_eps\":257,\"s_eps\":257,\"p_grid\":0,\"p_to_grid\":257,\"p_to_user\":257,\"e_pv_day\":77.1,\"e_pv_day_1\":25.7,\"e_pv_day_2\":25.7,\"e_pv_day_3\":25.7,\"e_inv_day\":25.7,\"e_rec_day\":25.7,\"e_chg_day\":25.7,\"e_dischg_day\":25.7,\"e_eps_day\":25.7,\"e_to_grid_day\":25.7,\"e_to_user_day\":25.7,\"v_bus_1\":25.7,\"v_bus_2\":25.7,\"e_pv_all\":5052902.7,\"e_pv_all_1\":1684300.9,\"e_pv_all_2\":1684300.9,\"e_pv_all_3\":1684300.9,\"e_inv_all\":1684300.9,\"e_rec_all\":1684300.9,\"e_chg_all\":1684300.9,\"e_dischg_all\":1684300.9,\"e_eps_all\":1684300.9,\"e_to_grid_all\":1684300.9,\"e_to_user_all\":1684300.9,\"fault_code\":16843009,\"warning_code\":16843009,\"t_inner\":257,\"t_rad_1\":257,\"t_rad_2\":257,\"t_bat\":257,\"runtime\":16843009,\"max_chg_curr\":2.57,\"max_dischg_curr\":2.57,\"charge_volt_ref\":25.7,\"dischg_cut_volt\":25.7,\"bat_status_0\":257,\"bat_status_1\":257,\"bat_status_2\":257,\"bat_status_3\":257,\"bat_status_4\":257,\"bat_status_5\":257,\"bat_status_6\":257,\"bat_status_7\":257,\"bat_status_8\":257,\"bat_status_9\":257,\"bat_status_inv\":257,\"bat_count\":257,\"bat_capacity\":257,\"bat_current\":2.57,\"bms_event_1\":257,\"bms_event_2\":257,\"max_cell_voltage\":0.257,\"min_cell_voltage\":0.257,\"max_cell_temp\":25.7,\"min_cell_temp\":25.7,\"bms_fw_update_state\":257,\"cycle_count\":257,\"vbat_inv\":25.7,\"time\":1646370367,\"datalog\":\"2222222222\"}".to_owned()
            })
        );

        // verify influx and database output
        let d = unwrap_influx_channeldata_input_data(to_influx.recv().await?);
        assert_eq!(d["soc"], 1);
        assert_eq!(d["v_pv_1"], 25.7);
        let d = unwrap_database_channeldata_read_input_all(to_database.recv().await?);
        assert_eq!(d.soc, 1);
        assert_eq!(d.v_pv_1, 25.7);

        coordinator.stop();

        Ok::<(), anyhow::Error>(())
    };

    futures::try_join!(coordinator.start(), tf).unwrap();
}

#[tokio::test]
async fn complete_path_read_hold_command() {
    common_setup();

    let config = Factory::example_config_wrapped();

    let inverter = config.inverters()[0].clone();

    let channels = Channels::new();

    let coordinator = Coordinator::new(config, channels.clone());

    let tf = async {
        let mut to_inverter = channels.to_inverter.subscribe();
        let mut to_mqtt = channels.to_mqtt.subscribe();

        // simulate:
        //   mqtt incoming "read this hold" command
        let message = mqtt::Message {
            topic: "cmd/all/read/hold/12".to_owned(),
            retain: false,
            payload: "".to_owned(),
        };
        channels
            .from_mqtt
            .send(mqtt::ChannelData::Message(message))
            .unwrap();

        //   wait for inverter to receive the right packet
        let packet = Packet::TranslatedData(lxp::packet::TranslatedData {
            datalog: inverter.datalog(),
            device_function: lxp::packet::DeviceFunction::ReadHold,
            inverter: inverter.serial(),
            register: 12,
            values: vec![1, 0],
        });
        assert_eq!(
            to_inverter.recv().await?,
            lxp::inverter::ChannelData::Packet(packet),
        );

        //   send the packet back from the inverter
        let reply = Packet::TranslatedData(lxp::packet::TranslatedData {
            datalog: inverter.datalog(),
            device_function: lxp::packet::DeviceFunction::ReadHold,
            inverter: inverter.serial(),
            register: 12,
            values: vec![22, 6],
        });
        channels
            .from_inverter
            .send(lxp::inverter::ChannelData::Packet(reply))
            .unwrap();

        //   wait for mqtt to get the right responses
        assert_eq!(
            to_mqtt.recv().await?,
            mqtt::ChannelData::Message(mqtt::Message {
                topic: "2222222222/hold/12".to_owned(),
                retain: true,
                payload: "1558".to_owned()
            })
        );
        assert_eq!(
            to_mqtt.recv().await?,
            mqtt::ChannelData::Message(mqtt::Message {
                topic: "result/2222222222/read/hold/12".to_owned(),
                retain: false,
                payload: "OK".to_owned()
            })
        );

        coordinator.stop();

        Ok::<(), anyhow::Error>(())
    };

    futures::try_join!(coordinator.start(), tf).unwrap();
}

fn connect_config() -> ConfigWrapper {
    let config = Factory::example_config_wrapped();
    config.influx_mut().enabled = false;
    config.set_inverters(vec![config::Inverter {
        publish_holdings_on_connect: Some(true),
        ..Factory::inverter()
    }]);
    config
}

fn drain(receiver: &mut broadcast::Receiver<mqtt::ChannelData>) -> Vec<mqtt::Message> {
    let mut r = Vec::new();
    while let Ok(mqtt::ChannelData::Message(message)) = receiver.try_recv() {
        r.push(message);
    }
    r
}

fn command(topic: &str, payload: &str) -> mqtt::ChannelData {
    mqtt::ChannelData::Message(mqtt::Message {
        topic: topic.to_owned(),
        retain: false,
        payload: payload.to_owned(),
    })
}

#[tokio::test(start_paused = true)]
async fn publishes_holdings_on_connect() {
    common_setup();

    let channels = Channels::new();
    let coordinator = Coordinator::new(connect_config(), channels.clone());
    let mut to_mqtt = channels.to_mqtt.subscribe();
    let requests = Default::default();

    // last block doesn't exist on this inverter
    tokio::select! {
        biased; // poll in order, so things are subscribed before they are needed
        _ = fake_inverter(&channels, 200, &requests) => {}
        r = coordinator.start() => panic!("coordinator exited: {:?}", r),
        _ = async {
            channels
                .from_inverter
                .send(lxp::inverter::ChannelData::Connected(Factory::inverter().datalog()))
                .unwrap();
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        } => {}
    }

    // one request per block and nothing else
    let registers: Vec<_> = requests.borrow().iter().map(|r| r.1.register).collect();
    assert_eq!(registers, vec![0, 40, 80, 120, 160, 200]);

    let messages = drain(&mut to_mqtt);
    for (topic, register) in [
        ("ac_charge", 68),
        ("charge_priority", 76),
        ("forced_discharge", 84),
        ("ac_first", 152),
    ] {
        for num in 1..=3 {
            let start = register + (num - 1) * 2;
            let message = messages
                .iter()
                .find(|m| m.topic == format!("2222222222/{}/{}", topic, num))
                .unwrap_or_else(|| panic!("no {}/{}", topic, num));
            assert_eq!(
                message.payload,
                format!(
                    "{{\"start\":\"{}:00\",\"end\":\"{}:00\"}}",
                    start,
                    start + 1
                )
            );
        }
    }
    assert!(messages.iter().any(|m| m.topic == "2222222222/hold/199"));
}

#[tokio::test(start_paused = true)]
async fn stops_reading_holdings_if_inverter_does_not_reply() {
    common_setup();

    let channels = Channels::new();
    let coordinator = Coordinator::new(connect_config(), channels.clone());
    let mut to_inverter = channels.to_inverter.subscribe();

    tokio::select! {
        biased; // poll in order, so things are subscribed before they are needed
        r = coordinator.start() => panic!("coordinator exited: {:?}", r),
        _ = async {
            channels
                .from_inverter
                .send(lxp::inverter::ChannelData::Connected(Factory::inverter().datalog()))
                .unwrap();
            tokio::time::sleep(std::time::Duration::from_secs(120)).await;
        } => {}
    }

    assert!(to_inverter.try_recv().is_ok());
    assert_eq!(to_inverter.try_recv(), Err(TryRecvError::Empty));
}

#[tokio::test(start_paused = true)]
async fn survives_unavailable_database() {
    common_setup();

    let config = connect_config();
    config.databases_mut()[0].enabled = true;

    let channels = Channels::new();
    let coordinator = Coordinator::new(config, channels.clone());
    let mut to_mqtt = channels.to_mqtt.subscribe();

    // nothing is subscribed to to_database
    tokio::select! {
        biased; // poll in order, so things are subscribed before they are needed
        r = coordinator.start() => panic!("coordinator exited: {:?}", r),
        _ = async {
            for _ in 0..2 {
                channels
                    .from_inverter
                    .send(lxp::inverter::ChannelData::Packet(Packet::TranslatedData(
                        translated_data(lxp::packet::DeviceFunction::ReadInput, 0, vec![1; 254]),
                    )))
                    .unwrap();
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        } => {}
    }

    let inputs_all: Vec<_> = drain(&mut to_mqtt)
        .into_iter()
        .filter(|m| m.topic.ends_with("inputs/all"))
        .collect();
    assert_eq!(inputs_all.len(), 2);
}

#[tokio::test(start_paused = true)]
async fn commands_are_paced_and_duplicate_reads_merged() {
    common_setup();

    let channels = Channels::new();
    let coordinator = Coordinator::new(connect_config(), channels.clone());
    let requests = Default::default();

    tokio::select! {
        biased; // poll in order, so things are subscribed before they are needed
        _ = fake_inverter(&channels, 1000, &requests) => {}
        r = coordinator.start() => panic!("coordinator exited: {:?}", r),
        _ = async {
            for _ in 0..100 {
                for n in 1..=3 {
                    let topic = format!("cmd/all/read/inputs/{}", n);
                    channels.from_mqtt.send(command(&topic, "")).unwrap();
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
        } => {}
    }

    let requests = requests.borrow();
    let registers: Vec<_> = requests.iter().map(|r| r.1.register).collect();
    assert_eq!(registers, vec![0, 40, 80]);
    for pair in requests.windows(2) {
        // fake inverter takes 100ms to reply, then there's a 250ms gap
        assert!(pair[1].0 - pair[0].0 >= std::time::Duration::from_millis(350));
    }
}

#[tokio::test(start_paused = true)]
async fn old_commands_fail_without_being_sent() {
    common_setup();

    let channels = Channels::new();
    let coordinator = Coordinator::new(connect_config(), channels.clone());
    let mut to_mqtt = channels.to_mqtt.subscribe();
    let inverter = Factory::inverter();
    let requests = Default::default();

    tokio::select! {
        biased; // poll in order, so things are subscribed before they are needed
        _ = fake_inverter(&channels, 1000, &requests) => {}
        r = coordinator.start() => panic!("coordinator exited: {:?}", r),
        _ = async {
            // keep the inverter busy. first command waits for this, the second is stuck behind it
            let session = lxp::session::Session::new(&channels, &inverter).await;
            channels.from_mqtt.send(command("cmd/all/read/inputs/1", "")).unwrap();
            channels.from_mqtt.send(command("cmd/all/set/charge_rate_pct", "50")).unwrap();
            tokio::time::sleep(std::time::Duration::from_secs(31)).await;
            drop(session);
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        } => {}
    }

    assert_eq!(requests.borrow().len(), 1);
    let failed: Vec<_> = drain(&mut to_mqtt)
        .into_iter()
        .filter(|m| m.payload == "FAIL")
        .map(|m| m.topic)
        .collect();
    assert_eq!(failed, vec!["result/2222222222/set/charge_rate_pct"]);
}

#[tokio::test(start_paused = true)]
async fn offline_inverter_does_not_delay_others() {
    common_setup();

    let offline = config::Inverter {
        host: "offline".to_owned(),
        datalog: Serial::from_str("3333333333").unwrap(),
        ..Factory::inverter()
    };
    let config = connect_config();
    config.set_inverters(vec![offline, Factory::inverter()]);

    let channels = Channels::new();
    let coordinator = Coordinator::new(config, channels.clone());
    let mut to_mqtt = channels.to_mqtt.subscribe();
    let requests = Default::default();

    tokio::select! {
        biased; // poll in order, so things are subscribed before they are needed
        _ = fake_inverter(&channels, 1000, &requests) => {}
        r = coordinator.start() => panic!("coordinator exited: {:?}", r),
        _ = async {
            for register in 1..=4 {
                let topic = format!("cmd/3333333333/read/hold/{}", register);
                channels.from_mqtt.send(command(&topic, "")).unwrap();
            }
            // one command that is for both of them, and one for just the working one
            channels.from_mqtt.send(command("cmd/all/set/discharge_rate_pct", "40")).unwrap();
            channels.from_mqtt.send(command("cmd/2222222222/set/charge_rate_pct", "50")).unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(900)).await;
        } => {}
    }

    let results: Vec<_> = drain(&mut to_mqtt)
        .into_iter()
        .filter(|m| m.topic.starts_with("result/2222222222"))
        .map(|m| (m.topic, m.payload))
        .collect();
    assert_eq!(
        results,
        vec![
            (
                "result/2222222222/set/discharge_rate_pct".to_owned(),
                "OK".to_owned()
            ),
            (
                "result/2222222222/set/charge_rate_pct".to_owned(),
                "OK".to_owned()
            ),
        ]
    );
}

#[tokio::test]
async fn retained_commands_are_ignored() {
    common_setup();

    let config = Factory::example_config_wrapped();
    let inverter = config.inverters()[0].clone();
    let channels = Channels::new();
    let coordinator = Coordinator::new(config, channels.clone());

    let tf = async {
        let mut to_inverter = channels.to_inverter.subscribe();
        let mut to_mqtt = channels.to_mqtt.subscribe();

        // the broker replays these every time we connect
        for (topic, payload) in [
            ("cmd/all/set/charge_rate_pct", "50"),
            ("cmd/2222222222/set/ac_charge", "true"),
            ("cmd/all/set/hold/64", "10"),
        ] {
            channels
                .from_mqtt
                .send(mqtt::ChannelData::Message(mqtt::Message {
                    topic: topic.to_owned(),
                    retain: true,
                    payload: payload.to_owned(),
                }))?;
        }

        // followed by something somebody asked for just now
        channels
            .from_mqtt
            .send(mqtt::ChannelData::Message(mqtt::Message {
                topic: "cmd/all/read/hold/12".to_owned(),
                retain: false,
                payload: "".to_owned(),
            }))?;

        // the first thing the inverter is asked for is the read
        assert_eq!(
            to_inverter.recv().await?,
            lxp::inverter::ChannelData::Packet(Packet::TranslatedData(
                lxp::packet::TranslatedData {
                    datalog: inverter.datalog(),
                    device_function: lxp::packet::DeviceFunction::ReadHold,
                    inverter: inverter.serial(),
                    register: 12,
                    values: vec![1, 0],
                }
            ))
        );

        channels
            .from_inverter
            .send(lxp::inverter::ChannelData::Packet(Packet::TranslatedData(
                lxp::packet::TranslatedData {
                    datalog: inverter.datalog(),
                    device_function: lxp::packet::DeviceFunction::ReadHold,
                    inverter: inverter.serial(),
                    register: 12,
                    values: vec![22, 6],
                },
            )))?;

        // and the only result published is for the read
        assert_eq!(
            to_mqtt.recv().await?,
            mqtt::ChannelData::Message(mqtt::Message {
                topic: "2222222222/hold/12".to_owned(),
                retain: true,
                payload: "1558".to_owned()
            })
        );
        assert_eq!(
            to_mqtt.recv().await?,
            mqtt::ChannelData::Message(mqtt::Message {
                topic: "result/2222222222/read/hold/12".to_owned(),
                retain: false,
                payload: "OK".to_owned()
            })
        );
        assert_eq!(to_mqtt.try_recv(), Err(TryRecvError::Empty));

        coordinator.stop();

        Ok::<(), anyhow::Error>(())
    };

    futures::try_join!(coordinator.start(), tf).unwrap();
}
