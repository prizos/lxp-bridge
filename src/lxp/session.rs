use crate::prelude::*;

use {
    lxp::{
        inverter::WaitForReply,
        packet::{DeviceFunction, TranslatedData},
    },
    std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    },
    tokio::time::Instant,
};

#[derive(Debug, Default)]
pub struct State {
    last_request: Option<Instant>, // when the last request finished
    holdings: Vec<(Instant, TranslatedData)>, // recent ReadHold replies
}

// State for each datalog, shared by everything that can send requests.
#[derive(Clone, Debug, Default)]
pub struct Sessions(Arc<Mutex<HashMap<Serial, Arc<tokio::sync::Mutex<State>>>>>);

impl Sessions {
    async fn lock(&self, datalog: Serial) -> tokio::sync::OwnedMutexGuard<State> {
        let state = {
            let mut sessions = self.0.lock().unwrap_or_else(|e| e.into_inner());
            sessions.entry(datalog).or_default().clone()
        };

        state.lock_owned().await
    }
}

// Exclusive use of an inverter. While one of these exists nothing else can send it a request, so
// commands needing several requests (read-modify-write) should use one Session for all of them.
pub struct Session<'a> {
    channels: &'a Channels,
    inverter: &'a config::Inverter,
    state: tokio::sync::OwnedMutexGuard<State>,
}

impl<'a> Session<'a> {
    pub async fn new(channels: &'a Channels, inverter: &'a config::Inverter) -> Session<'a> {
        Session {
            channels,
            inverter,
            state: channels.sessions.lock(inverter.datalog()).await,
        }
    }

    // Send a packet to the inverter and wait for the reply. Always goes to the inverter, but not
    // until request_interval has elapsed since the previous request.
    pub async fn request(&mut self, packet: &Packet) -> Result<Packet> {
        if let Some(last_request) = self.state.last_request {
            tokio::time::sleep_until(last_request + self.inverter.request_interval()).await;
        }

        if !Self::is_read(packet) {
            // even if this fails or times out, the write might have happened
            self.state.holdings.clear();
        }

        let mut receiver = self.channels.from_inverter.subscribe();

        if self
            .channels
            .to_inverter
            .send(lxp::inverter::ChannelData::Packet(packet.clone()))
            .is_err()
        {
            bail!("send(to_inverter) failed - channel closed?");
        }

        let result = receiver.wait_for_reply(packet).await;
        let now = Instant::now();
        self.state.last_request = Some(now);

        if let Ok(Packet::TranslatedData(td)) = &result {
            if td.device_function == DeviceFunction::ReadHold {
                let ttl = self.inverter.hold_cache();
                self.state.holdings.retain(|(at, _)| now - *at < ttl);
                self.state.holdings.push((now, td.clone()));
            }
        }

        result
    }

    // Return holding registers if we read all of them within the last hold_cache_seconds.
    // There can be several inverters on one datalog, so make sure they came from the right one.
    pub fn cached_holdings(&self, register: u16, count: u16) -> Option<TranslatedData> {
        self.state
            .holdings
            .iter()
            .rev() // newest first
            .filter(|(at, _)| at.elapsed() < self.inverter.hold_cache())
            .filter(|(_, td)| td.inverter == self.inverter.serial())
            .find_map(|(_, td)| td.slice(register, count))
    }

    fn is_read(packet: &Packet) -> bool {
        match packet {
            Packet::TranslatedData(td) => matches!(
                td.device_function,
                DeviceFunction::ReadHold | DeviceFunction::ReadInput
            ),
            Packet::ReadParam(_) => true,
            _ => false,
        }
    }
}
