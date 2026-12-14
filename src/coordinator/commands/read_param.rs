use crate::prelude::*;

use lxp::session::Session;

pub struct ReadParam {
    channels: Channels,
    inverter: config::Inverter,
    register: u16,
}

impl ReadParam {
    pub fn new<U>(channels: Channels, inverter: config::Inverter, register: U) -> Self
    where
        U: Into<u16>,
    {
        Self {
            channels,
            inverter,
            register: register.into(),
        }
    }

    pub async fn run(&self) -> Result<Packet> {
        let packet = Packet::ReadParam(lxp::packet::ReadParam {
            datalog: self.inverter.datalog(),
            register: self.register,
            values: vec![], // unused
        });

        let mut session = Session::new(&self.channels, &self.inverter).await;
        session.request(&packet).await
    }
}
