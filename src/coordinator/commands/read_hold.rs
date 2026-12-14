use crate::prelude::*;

use lxp::{
    packet::{DeviceFunction, TranslatedData},
    session::Session,
};

pub struct ReadHold {
    channels: Channels,
    inverter: config::Inverter,
    register: u16,
    count: u16,
}

impl ReadHold {
    pub fn new<U>(channels: Channels, inverter: config::Inverter, register: U, count: u16) -> Self
    where
        U: Into<u16>,
    {
        Self {
            channels,
            inverter,
            register: register.into(),
            count,
        }
    }

    // If we've only just read these registers, publish them again instead of asking the inverter.
    pub async fn run(&self) -> Result<Packet> {
        let session = Session::new(&self.channels, &self.inverter).await;

        if let Some(td) = session.cached_holdings(self.register, self.count) {
            for message in mqtt::Message::for_hold(td.clone())? {
                let channel_data = mqtt::ChannelData::Message(message);
                if self.channels.to_mqtt.send(channel_data).is_err() {
                    bail!("send(to_mqtt) failed - channel closed?");
                }
            }

            return Ok(Packet::TranslatedData(td));
        }

        self.request(session).await
    }

    // Always ask the inverter.
    pub async fn run_uncached(&self) -> Result<Packet> {
        self.request(Session::new(&self.channels, &self.inverter).await)
            .await
    }

    async fn request(&self, mut session: Session<'_>) -> Result<Packet> {
        let packet = Packet::TranslatedData(TranslatedData {
            datalog: self.inverter.datalog(),
            device_function: DeviceFunction::ReadHold,
            inverter: self.inverter.serial(),
            register: self.register,
            values: self.count.to_le_bytes().to_vec(),
        });

        session.request(&packet).await
    }
}
