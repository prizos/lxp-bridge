use crate::prelude::*;

use lxp::{
    packet::{DeviceFunction, TranslatedData},
    session::Session,
};

pub struct SetHold {
    channels: Channels,
    inverter: config::Inverter,
    register: u16,
    value: u16,
}

impl SetHold {
    pub fn new<U>(channels: Channels, inverter: config::Inverter, register: U, value: u16) -> Self
    where
        U: Into<u16>,
    {
        Self {
            channels,
            inverter,
            register: register.into(),
            value,
        }
    }

    pub async fn run(&self) -> Result<Packet> {
        let packet = Packet::TranslatedData(TranslatedData {
            datalog: self.inverter.datalog(),
            device_function: DeviceFunction::WriteSingle,
            inverter: self.inverter.serial(),
            register: self.register,
            values: self.value.to_le_bytes().to_vec(),
        });

        let mut session = Session::new(&self.channels, &self.inverter).await;
        let packet = session.request(&packet).await?;
        if packet.value() != self.value {
            bail!(
                "failed to set register {}, got back value {} (wanted {})",
                self.register,
                packet.value(),
                self.value
            );
        }

        Ok(packet)
    }
}
