mod common;
use common::*;

// these tests are shonky, I need to work on how to test the inverter code reliably

#[allow(dead_code)]
//#[tokio::test]
async fn serials_fixed_in_outgoing_packets() {
    // in this test, we configure an inverter with serials of 0000000000, but make the fake
    // inverter talk to us using a serial of XXXXXXXXXX. We expect the final packet to be
    // sent to the inverter using the corrected serials.

    common_setup();

    let config = Factory::example_config_wrapped();
    let inverter = config::Inverter {
        enabled: true,
        host: "localhost".to_owned(),
        port: 1235,
        datalog: Serial::from_str("0000000000").unwrap(),
        serial: Serial::from_str("0000000000").unwrap(),
        heartbeats: None,
        publish_holdings_on_connect: None,
        read_timeout: None,
        reconnect_delay_seconds: None,
        request_interval_ms: None,
        hold_cache_seconds: None,
    };
    let channels = Channels::new();
    let inverter = lxp::inverter::Inverter::new(config, &inverter, channels.clone());

    let mut from_inverter = channels.from_inverter.subscribe();

    let tf = async {
        // pretend to be an inverter
        let listener = tokio::net::TcpListener::bind("localhost:1235")
            .await
            .unwrap();

        let (socket, _) = listener.accept().await?;

        // send a packet from inverter with the correct serials
        socket.writable().await?;
        socket
            .try_write(&[
                161, 26, 2, 0, 111, 0, 1, 194, 88, 88, 88, 88, 88, 88, 88, 88, 88, 88, 97, 0, 1, 4,
                88, 88, 88, 88, 88, 88, 88, 88, 88, 88, 0, 0, 80, 16, 0, 0, 0, 0, 0, 0, 0, 233, 1,
                44, 0, 0, 47, 0, 0, 0, 0, 0, 0, 0, 0, 89, 9, 124, 9, 0, 16, 0, 0, 134, 19, 105, 8,
                0, 0, 124, 3, 232, 3, 124, 9, 0, 10, 80, 112, 134, 19, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 75, 0, 3, 0, 3, 0, 95, 0, 0, 0, 1, 0, 26, 0, 98, 14, 33, 11, 151,
                62,
            ])
            .unwrap();

        assert_eq!(
            unwrap_inverter_channeldata_packet(from_inverter.recv().await.unwrap()),
            Packet::TranslatedData(lxp::packet::TranslatedData {
                datalog: Serial::from_str("XXXXXXXXXX").unwrap(),
                device_function: lxp::packet::DeviceFunction::ReadInput,
                inverter: Serial::from_str("XXXXXXXXXX").unwrap(),
                register: 0,
                values: vec![
                    16, 0, 0, 0, 0, 0, 0, 0, 233, 1, 44, 0, 0, 47, 0, 0, 0, 0, 0, 0, 0, 0, 89, 9,
                    124, 9, 0, 16, 0, 0, 134, 19, 105, 8, 0, 0, 124, 3, 232, 3, 124, 9, 0, 10, 80,
                    112, 134, 19, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 75, 0, 3, 0, 3, 0, 95,
                    0, 0, 0, 1, 0, 26, 0, 98, 14, 33, 11,
                ]
            })
        );

        let packet = Packet::TranslatedData(lxp::packet::TranslatedData {
            datalog: Serial::from_str("0000000000").unwrap(),
            device_function: lxp::packet::DeviceFunction::ReadInput,
            inverter: Serial::from_str("0000000000").unwrap(),
            register: 12,
            values: vec![1, 0],
        });
        channels
            .to_inverter
            .send(lxp::inverter::ChannelData::Packet(packet))
            .unwrap();

        // wait for inverter to receive the ReadHold and verify the serials have been replaced
        socket.readable().await?;
        let mut buf = [0; 38];
        assert_eq!(38, socket.try_read(&mut buf).unwrap());
        assert_eq!(
            buf.to_vec(),
            &[
                161, 26, 1, 0, 32, 0, 1, 194, 88, 88, 88, 88, 88, 88, 88, 88, 88, 88, 18, 0, 0, 4,
                88, 88, 88, 88, 88, 88, 88, 88, 88, 88, 12, 0, 1, 0, 220, 47
            ]
        );

        inverter.stop();

        Ok::<(), anyhow::Error>(())
    };

    futures::try_join!(tf, inverter.start()).unwrap();
}

#[allow(dead_code)]
//#[tokio::test]
async fn test_replies_to_heartbeats() {
    common_setup();

    let config = Factory::example_config_wrapped();
    let inverter = config::Inverter {
        enabled: true,
        host: "localhost".to_owned(),
        port: 1235,
        datalog: Serial::from_str("XXXXXXXXXX").unwrap(),
        serial: Serial::from_str("0000000000").unwrap(),
        heartbeats: Some(true),
        publish_holdings_on_connect: None,
        read_timeout: None,
        reconnect_delay_seconds: None,
        request_interval_ms: None,
        hold_cache_seconds: None,
    };
    let channels = Channels::new();
    let inverter = lxp::inverter::Inverter::new(config, &inverter, channels.clone());

    let from_inverter = channels.from_inverter.subscribe();

    let tf = async {
        // pretend to be an inverter
        let listener = tokio::net::TcpListener::bind("localhost:1235")
            .await
            .unwrap();

        let (socket, _) = listener.accept().await?;

        socket.writable().await?;
        socket
            .try_write(&[
                161, 26, 2, 0, 13, 0, 1, 193, 88, 88, 88, 88, 88, 88, 88, 88, 88, 88, 0,
            ])
            .unwrap();

        // wait for inverter to receive the ReadHold and verify the serials have been replaced
        socket.readable().await?;
        let mut buf = [0; 19];
        assert_eq!(19, socket.try_read(&mut buf).unwrap());
        assert_eq!(
            buf.to_vec(),
            &[161, 26, 2, 0, 13, 0, 1, 193, 88, 88, 88, 88, 88, 88, 88, 88, 88, 88, 0,]
        );

        debug!("stop");
        inverter.stop();

        Ok::<(), anyhow::Error>(())
    };

    futures::try_join!(tf, inverter.start()).unwrap();
}

// listen on a random port, and return an Inverter that will connect to it
async fn listen(channels: &Channels) -> (tokio::net::TcpListener, Inverter) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();

    let inverter = config::Inverter {
        host: "127.0.0.1".to_owned(),
        port: listener.local_addr().unwrap().port(),
        read_timeout: Some(1),
        reconnect_delay_seconds: Some(1),
        ..Factory::inverter()
    };
    let config = Factory::example_config_wrapped();
    // same host, but not the one we should be using
    let other = config::Inverter {
        port: 1,
        ..inverter.clone()
    };
    config.set_inverters(vec![other, inverter.clone()]);

    let inverter = Inverter::new(config, &inverter, channels.clone());

    (listener, inverter)
}

#[tokio::test]
async fn bad_packets_and_errors_do_not_drop_connection() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    common_setup();

    let channels = Channels::new();
    let (listener, inverter) = listen(&channels).await;
    let mut from_inverter = channels.from_inverter.subscribe();

    let test = async {
        let (mut socket, _) = listener.accept().await.unwrap();

        let mut bad = read_reply_frame(3, 0, &[1, 2]);
        *bad.last_mut().unwrap() ^= 0xff;
        socket.write_all(&bad).await.unwrap();
        socket.write_all(&[1, 2, 3, 4, 5, 6, 7]).await.unwrap();

        // now an error reply to a real command
        let read = coordinator::commands::read_hold::ReadHold::new(
            channels.clone(),
            Factory::inverter(),
            200_u16,
            40,
        );
        let (result, _) = futures::join!(read.run(), async {
            let mut buf = [0; 38];
            socket.read_exact(&mut buf).await.unwrap();
            socket
                .write_all(&error_reply_frame(3, 200, 2))
                .await
                .unwrap();
        });
        assert!(result.unwrap_err().is::<lxp::inverter::Rejected>());

        // and the same connection still works
        socket
            .write_all(&read_reply_frame(3, 12, &[22, 6]))
            .await
            .unwrap();
        loop {
            use lxp::inverter::ChannelData::*;
            match from_inverter.recv().await.unwrap() {
                Packet(p)
                    if p == lxp::packet::Packet::TranslatedData(translated_data(
                        lxp::packet::DeviceFunction::ReadHold,
                        12,
                        vec![22, 6],
                    )) =>
                {
                    break
                }
                Disconnect(_) => panic!("disconnected"),
                _ => {}
            }
        }
    };

    tokio::select! {
        biased; // poll in order, so things are subscribed before they are needed
        r = inverter.start() => panic!("inverter exited: {:?}", r),
        r = tokio::time::timeout(std::time::Duration::from_secs(5), test) => r.unwrap(),
    }
}

#[tokio::test]
async fn reconnects_even_if_nothing_is_subscribed() {
    common_setup();

    let channels = Channels::new(); // no receivers for from_inverter
    let (listener, inverter) = listen(&channels).await;

    let test = async {
        let start = std::time::Instant::now();
        drop(listener.accept().await.unwrap());
        drop(listener.accept().await.unwrap());
        assert!(start.elapsed() >= std::time::Duration::from_secs(1));
    };

    tokio::select! {
        biased; // poll in order, so things are subscribed before they are needed
        r = inverter.start() => panic!("inverter exited: {:?}", r),
        r = tokio::time::timeout(std::time::Duration::from_secs(10), test) => r.unwrap(),
    }
}

const HEARTBEAT: [u8; 19] = [
    161, 26, 2, 0, 13, 0, 1, 193, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 0,
];

// wait for the next connection state to be published
async fn next_state(to_mqtt: &mut broadcast::Receiver<mqtt::ChannelData>) -> String {
    loop {
        if let mqtt::ChannelData::Message(m) = to_mqtt.recv().await.unwrap() {
            if m.topic == "2222222222/connection" {
                assert!(m.retain);
                return m.payload;
            }
        }
    }
}

async fn assert_no_connection(listener: &tokio::net::TcpListener) {
    let wait = std::time::Duration::from_millis(2500); // longer than the reconnect delay
    let r = tokio::time::timeout(wait, listener.accept()).await;
    assert!(r.is_err(), "shouldn't have connected");
}

// Run test alongside an inverter and a coordinator
async fn with_bridge(
    channels: &Channels,
    inverter: Inverter,
    test: impl std::future::Future<Output = ()>,
) {
    let coordinator = Coordinator::new(Factory::example_config_wrapped(), channels.clone());
    tokio::select! {
        biased; // poll in order, so things are subscribed before they are needed
        r = coordinator.start() => panic!("coordinator exited: {:?}", r),
        r = inverter.start() => panic!("inverter exited: {:?}", r),
        r = tokio::time::timeout(std::time::Duration::from_secs(30), test) => r.unwrap(),
    }
}

#[tokio::test]
async fn reconnects_once_then_faults_until_reset() {
    common_setup();

    let channels = Channels::new();
    let (listener, inverter) = listen(&channels).await;
    let mut to_mqtt = channels.to_mqtt.subscribe();

    let send = |topic: &str, retain| {
        let message = mqtt::Message {
            topic: topic.to_owned(),
            retain,
            payload: "".to_owned(),
        };
        channels
            .from_mqtt
            .send(mqtt::ChannelData::Message(message))
            .unwrap();
    };

    let test = async {
        drop(listener.accept().await.unwrap());
        drop(listener.accept().await.unwrap());
        assert_eq!(next_state(&mut to_mqtt).await, "connecting");
        assert_eq!(next_state(&mut to_mqtt).await, "connecting");
        assert_eq!(next_state(&mut to_mqtt).await, "fault");
        assert_no_connection(&listener).await;

        // none of these are a human resetting this inverter
        send("cmd/2222222222/reset_fault", true);
        send("cmd/all/reset_fault", true);
        send("cmd/3333333333/reset_fault", false);
        send("cmd/2222222222/read/hold/1", false);
        assert_no_connection(&listener).await;

        for topic in ["cmd/2222222222/reset_fault", "cmd/all/reset_fault"] {
            // connects straight away, and again gets one reconnect
            send(topic, false);
            drop(listener.accept().await.unwrap());
            drop(listener.accept().await.unwrap());
            assert_eq!(next_state(&mut to_mqtt).await, "connecting");
            assert_eq!(next_state(&mut to_mqtt).await, "connecting");
            assert_eq!(next_state(&mut to_mqtt).await, "fault");
            assert_no_connection(&listener).await;
        }
    };

    with_bridge(&channels, inverter, test).await;
}

#[tokio::test]
async fn reconnecting_without_a_heartbeat_is_a_fault() {
    common_setup();

    let channels = Channels::new();
    let (listener, inverter) = listen(&channels).await;
    let mut to_mqtt = channels.to_mqtt.subscribe();

    let test = async {
        // accepts connections but never says anything
        let _first = listener.accept().await.unwrap();
        let _second = listener.accept().await.unwrap();
        assert_eq!(next_state(&mut to_mqtt).await, "connecting");
        assert_eq!(next_state(&mut to_mqtt).await, "connecting");
        assert_eq!(next_state(&mut to_mqtt).await, "fault");
        assert_no_connection(&listener).await;
    };

    with_bridge(&channels, inverter, test).await;
}

#[tokio::test]
async fn reconnecting_with_a_heartbeat_stays_connected() {
    use tokio::io::AsyncWriteExt;

    common_setup();

    let channels = Channels::new();
    let (listener, inverter) = listen(&channels).await;
    let mut to_mqtt = channels.to_mqtt.subscribe();

    let test = async {
        drop(listener.accept().await.unwrap());
        let (mut socket, _) = listener.accept().await.unwrap();
        assert_eq!(next_state(&mut to_mqtt).await, "connecting");
        assert_eq!(next_state(&mut to_mqtt).await, "connecting");

        // for longer than read_timeout
        for _ in 0..6 {
            socket.write_all(&HEARTBEAT).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        }
        assert_eq!(next_state(&mut to_mqtt).await, "connected");

        // it hasn't been healthy for long enough to be allowed another reconnect
        drop(socket);
        assert_eq!(next_state(&mut to_mqtt).await, "fault");
        assert_no_connection(&listener).await;
    };

    with_bridge(&channels, inverter, test).await;
}
