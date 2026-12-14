mod common;
use common::*;

use {
    coordinator::commands::{
        read_hold::ReadHold,
        set_hold::SetHold,
        time_register_ops::{Action, ReadTimeRegister},
        update_hold::UpdateHold,
    },
    lxp::packet::DeviceFunction,
    std::time::Duration,
};

// run the given future against a fake inverter, and return the requests that were made
macro_rules! requests_from {
    ($channels:expr, $future:expr) => {{
        let requests = Default::default();
        tokio::select! {
            biased; // poll in order, so things are subscribed before they are needed
            _ = fake_inverter(&$channels, 200, &requests) => unreachable!(),
            _ = $future => {}
        }
        requests.into_inner()
    }};
}

#[tokio::test(start_paused = true)]
async fn concurrent_requests_are_sent_one_at_a_time() {
    common_setup();
    let channels = Channels::new();
    let read = |register| ReadHold::new(channels.clone(), Factory::inverter(), register, 1);
    let (a, b, c) = (read(1_u16), read(2_u16), read(3_u16));

    let requests = requests_from!(channels, async {
        futures::try_join!(a.run(), b.run(), c.run()).unwrap()
    });

    assert_eq!(requests.len(), 3);
    for pair in requests.windows(2) {
        // 100ms to reply plus the default 250ms interval
        assert!(pair[1].0 - pair[0].0 >= Duration::from_millis(350));
    }
}

#[tokio::test(start_paused = true)]
async fn recent_holdings_are_reused() {
    common_setup();
    let channels = Channels::new();
    let inverter = Factory::inverter();
    let mut to_mqtt = channels.to_mqtt.subscribe();

    let requests = requests_from!(channels, async {
        let block = ReadHold::new(channels.clone(), inverter.clone(), 40_u16, 40);
        block.run().await.unwrap();

        // all within the block we just read
        let reply = ReadHold::new(channels.clone(), inverter.clone(), 79_u16, 1)
            .run()
            .await
            .unwrap();
        assert_eq!(reply.value(), 79);
        ReadTimeRegister::new(channels.clone(), inverter.clone(), Action::AcCharge(1))
            .run()
            .await
            .unwrap();

        // runs off the end of it
        ReadHold::new(channels.clone(), inverter.clone(), 79_u16, 2)
            .run()
            .await
            .unwrap();

        tokio::time::sleep(Duration::from_secs(6)).await;
        block.run().await.unwrap();
        block.run_uncached().await.unwrap();
    });

    let registers: Vec<_> = requests.iter().map(|r| r.1.register).collect();
    assert_eq!(registers, vec![40, 79, 40, 40]);

    // cached registers still get published
    for topic in ["2222222222/hold/79", "2222222222/ac_charge/1"] {
        match to_mqtt.recv().await.unwrap() {
            mqtt::ChannelData::Message(m) => assert_eq!(m.topic, topic),
            _ => panic!("unexpected message"),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn holdings_cache_can_be_disabled() {
    common_setup();
    let channels = Channels::new();
    let inverter = config::Inverter {
        hold_cache_seconds: Some(0),
        ..Factory::inverter()
    };
    let read = ReadHold::new(channels.clone(), inverter, 1_u16, 1);

    let requests = requests_from!(channels, async {
        read.run().await.unwrap();
        read.run().await.unwrap();
    });
    assert_eq!(requests.len(), 2);
}

#[tokio::test(start_paused = true)]
async fn writes_never_use_and_always_clear_cache() {
    common_setup();
    let channels = Channels::new();
    let inverter = Factory::inverter();
    let read = ReadHold::new(channels.clone(), inverter.clone(), 21_u16, 1);
    let update = UpdateHold::new(
        channels.clone(),
        inverter.clone(),
        21_u16,
        lxp::packet::RegisterBit::AcChargeEnable,
        true,
    );
    let set = SetHold::new(channels.clone(), inverter, 64_u16, 50);

    let requests = requests_from!(channels, async {
        read.run().await.unwrap();
        update.run().await.unwrap();
        read.run().await.unwrap();
        set.run().await.unwrap();
        read.run().await.unwrap();
    });

    let functions: Vec<_> = requests.iter().map(|r| r.1.device_function).collect();
    assert_eq!(
        functions,
        vec![
            DeviceFunction::ReadHold,
            DeviceFunction::ReadHold, // update has to read it again
            DeviceFunction::WriteSingle,
            DeviceFunction::ReadHold,
            DeviceFunction::WriteSingle,
            DeviceFunction::ReadHold
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn rejected_requests_fail_immediately() {
    common_setup();
    let channels = Channels::new();
    let read = ReadHold::new(channels.clone(), Factory::inverter(), 200_u16, 40);

    requests_from!(channels, async {
        let start = tokio::time::Instant::now();
        let err = read.run().await.unwrap_err();
        assert!(err.is::<lxp::inverter::Rejected>(), "{}", err);
        assert!(start.elapsed() < Duration::from_millis(200));
    });
}

#[tokio::test(start_paused = true)]
async fn holdings_are_not_shared_between_inverters_on_one_datalog() {
    common_setup();
    let channels = Channels::new();
    let other = config::Inverter {
        serial: Serial::from_str("6666666666").unwrap(),
        ..Factory::inverter()
    };
    let _to_mqtt = channels.to_mqtt.subscribe(); // cached registers are published here
    let a = ReadHold::new(channels.clone(), Factory::inverter(), 1_u16, 1);
    let b = ReadHold::new(channels.clone(), other.clone(), 1_u16, 1);

    let requests = requests_from!(channels, async {
        a.run().await.unwrap();
        b.run().await.unwrap();
        // both are now cached
        a.run().await.unwrap();
        b.run().await.unwrap();
    });

    let serials: Vec<_> = requests.iter().map(|r| r.1.inverter).collect();
    assert_eq!(serials, vec![Factory::inverter().serial(), other.serial()]);
}
