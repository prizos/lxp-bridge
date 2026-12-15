mod common;
use common::*;

#[tokio::test]
#[cfg_attr(not(feature = "mocks"), ignore)]
async fn update_time() {
    common_setup();

    let inverter = Factory::inverter();
    let channels = Channels::new();

    let subject =
        coordinator::commands::timesync::TimeSync::new(channels.clone(), inverter.clone(), true);

    let sf = async {
        subject.run().await?;
        Ok(())
    };

    let tf = async {
        // wait for packet to request time from inverter and verify it is correct
        assert_eq!(
            unwrap_inverter_channeldata_packet(channels.to_inverter.subscribe().recv().await?),
            Packet::TranslatedData(lxp::packet::TranslatedData {
                datalog: inverter.datalog(),
                device_function: lxp::packet::DeviceFunction::ReadHold,
                inverter: inverter.serial(),
                register: 12,
                values: vec![3, 0]
            })
        );

        // send reply with time of 2022-06-18 21:03:10
        let inverter_time_packet = Packet::TranslatedData(lxp::packet::TranslatedData {
            datalog: inverter.datalog(),
            device_function: lxp::packet::DeviceFunction::ReadHold,
            inverter: inverter.serial(),
            register: 12,
            values: vec![22, 6, 18, 21, 03, 10],
        });
        channels
            .from_inverter
            .send(lxp::inverter::ChannelData::Packet(inverter_time_packet))?;

        // wait for packet to set time
        assert_eq!(
            unwrap_inverter_channeldata_packet(channels.to_inverter.subscribe().recv().await?),
            Packet::TranslatedData(lxp::packet::TranslatedData {
                datalog: inverter.datalog(),
                device_function: lxp::packet::DeviceFunction::WriteMulti,
                inverter: inverter.serial(),
                register: 12,
                values: vec![22, 3, 4, 5, 6, 7] // hardcoded test time
            })
        );

        // send reply that we set the time
        let inverter_ok_packet = Packet::TranslatedData(lxp::packet::TranslatedData {
            datalog: inverter.datalog(),
            device_function: lxp::packet::DeviceFunction::WriteMulti,
            inverter: inverter.serial(),
            register: 12,
            values: vec![3, 0],
        });
        channels
            .from_inverter
            .send(lxp::inverter::ChannelData::Packet(inverter_ok_packet))?;

        Ok::<(), anyhow::Error>(())
    };

    futures::try_join!(tf, sf).unwrap();
}

#[tokio::test]
#[cfg_attr(not(feature = "mocks"), ignore)]
async fn time_already_correct() {
    common_setup();

    let inverter = Factory::inverter();
    let channels = Channels::new();

    let subject =
        coordinator::commands::timesync::TimeSync::new(channels.clone(), inverter.clone(), true);

    let sf = async {
        subject.run().await?;
        Ok(())
    };

    let tf = async {
        // wait for packet to request time from inverter and verify it is correct
        assert_eq!(
            unwrap_inverter_channeldata_packet(channels.to_inverter.subscribe().recv().await?),
            Packet::TranslatedData(lxp::packet::TranslatedData {
                datalog: inverter.datalog(),
                device_function: lxp::packet::DeviceFunction::ReadHold,
                inverter: inverter.serial(),
                register: 12,
                values: vec![3, 0]
            })
        );

        // send reply with hardcoded test time
        let inverter_time_packet = Packet::TranslatedData(lxp::packet::TranslatedData {
            datalog: inverter.datalog(),
            device_function: lxp::packet::DeviceFunction::ReadHold,
            inverter: inverter.serial(),
            register: 12,
            values: vec![22, 3, 4, 5, 6, 7], // hardcoded test time
        });
        channels
            .from_inverter
            .send(lxp::inverter::ChannelData::Packet(inverter_time_packet))?;

        Ok::<(), anyhow::Error>(())
    };

    futures::try_join!(tf, sf).unwrap();
}

// Reply to the time request with `inverter_time`, then return the result of the sync and every
// packet sent to the inverter.
async fn sync_without_timezone(inverter_time: Vec<u8>) -> (Result<()>, Vec<Packet>) {
    common_setup();

    let inverter = Factory::inverter();
    let channels = Channels::new();
    let mut to_inverter = channels.to_inverter.subscribe();
    let mut requests = channels.to_inverter.subscribe();

    let subject =
        coordinator::commands::timesync::TimeSync::new(channels.clone(), inverter.clone(), false);

    let tf = async {
        let mut sent = vec![unwrap_inverter_channeldata_packet(
            requests.recv().await.unwrap(),
        )];

        channels
            .from_inverter
            .send(lxp::inverter::ChannelData::Packet(Packet::TranslatedData(
                lxp::packet::TranslatedData {
                    datalog: inverter.datalog(),
                    device_function: lxp::packet::DeviceFunction::ReadHold,
                    inverter: inverter.serial(),
                    register: 12,
                    values: inverter_time,
                },
            )))
            .unwrap();

        // anything else it sends is a write; answer it so that run() can finish
        if let Ok(Ok(data)) =
            tokio::time::timeout(std::time::Duration::from_secs(1), requests.recv()).await
        {
            let packet = unwrap_inverter_channeldata_packet(data);
            channels
                .from_inverter
                .send(lxp::inverter::ChannelData::Packet(packet.clone()))
                .unwrap();
            sent.push(packet);
        }

        sent
    };

    let (result, _) = futures::join!(subject.run(), tf);

    let mut sent = Vec::new();
    while let Ok(data) = to_inverter.try_recv() {
        sent.push(unwrap_inverter_channeldata_packet(data));
    }

    (result, sent)
}

#[tokio::test]
#[cfg_attr(not(feature = "mocks"), ignore)]
async fn without_timezone_large_difference_is_not_changed() {
    // two hours ahead of the hardcoded test time; a container on UTC with an inverter on UTC+2
    let (result, sent) = sync_without_timezone(vec![22, 3, 4, 7, 6, 7]).await;

    let err = result.unwrap_err().to_string();
    assert!(err.contains("TZ"), "{}", err);
    assert_eq!(sent.len(), 1, "only the read: {:?}", sent);
}

#[tokio::test]
#[cfg_attr(not(feature = "mocks"), ignore)]
async fn without_timezone_invalid_time_is_not_changed() {
    let (result, sent) = sync_without_timezone(vec![22, 13, 40, 7, 6, 7]).await;

    assert!(result.is_err());
    assert_eq!(sent.len(), 1, "only the read: {:?}", sent);
}

#[tokio::test]
#[cfg_attr(not(feature = "mocks"), ignore)]
async fn without_timezone_small_drift_is_corrected() {
    // five minutes slow
    let (result, sent) = sync_without_timezone(vec![22, 3, 4, 5, 1, 7]).await;

    result.unwrap();
    assert_eq!(sent.len(), 2, "{:?}", sent);
    if let Packet::TranslatedData(td) = &sent[1] {
        assert_eq!(td.device_function, lxp::packet::DeviceFunction::WriteMulti);
        assert_eq!(td.values, vec![22, 3, 4, 5, 6, 7]);
    } else {
        panic!("not a write: {:?}", sent[1]);
    }
}
